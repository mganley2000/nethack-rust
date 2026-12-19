//! Turning a [`PlayerView`] into colored characters. Nothing here touches
//! the terminal, so it can be tested directly.

use nethack_content::Color;
use nethack_engine::view::terrain_symbol;
use nethack_engine::world::{DoorState, Terrain};
use nethack_engine::{PlayerView, Pos};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Glyph {
    pub ch: char,
    pub color: Color,
    /// Remembered rather than in view.
    pub dim: bool,
}

impl Glyph {
    const BLANK: Glyph = Glyph { ch: ' ', color: Color::Gray, dim: false };
}

fn terrain_color(t: Terrain) -> Color {
    match t {
        Terrain::Door(DoorState::Open | DoorState::Closed | DoorState::Locked) => Color::Brown,
        Terrain::Tree => Color::Green,
        Terrain::Pool | Terrain::Moat | Terrain::Water | Terrain::Fountain => Color::Blue,
        Terrain::Lava => Color::Red,
        Terrain::IronBars => Color::Cyan,
        Terrain::Ice => Color::Cyan,
        Terrain::Throne => Color::Yellow,
        Terrain::Drawbridge | Terrain::DrawbridgeWall => Color::Brown,
        _ => Color::Gray,
    }
}

/// One glyph per map cell, row-major, with monsters and the hero on top.
pub fn map_glyphs(view: &PlayerView) -> Vec<Vec<Glyph>> {
    let mut rows = vec![vec![Glyph::BLANK; view.width as usize]; view.height as usize];
    for y in 0..view.height {
        for x in 0..view.width {
            let p = Pos::new(x, y);
            let Some(c) = view.cell(p) else { continue };
            let dim = !c.visible;
            let g = if c.gas {
                Glyph { ch: '#', color: Color::Magenta, dim }
            } else if let Some(o) = &c.object {
                Glyph { ch: o.class.symbol(), color: o.color, dim }
            } else if c.trap.is_some() {
                Glyph { ch: '^', color: Color::Magenta, dim }
            } else if let Some(t) = c.terrain {
                // Remembered floor of a dark room is blank, as in the tty port.
                let dark_floor = dim && !c.lit && t == Terrain::Room;
                let ch = if dark_floor { ' ' } else { terrain_symbol(t) };
                Glyph { ch, color: terrain_color(t), dim }
            } else {
                Glyph::BLANK
            };
            rows[y as usize][x as usize] = g;
        }
    }
    for m in &view.monsters {
        if let Some(cell) = rows.get_mut(m.pos.y as usize).and_then(|r| r.get_mut(m.pos.x as usize)) {
            *cell = Glyph { ch: if m.sensed { 'I' } else { m.symbol }, color: m.color, dim: false };
        }
    }
    if let Some(cell) = rows.get_mut(view.hero.y as usize).and_then(|r| r.get_mut(view.hero.x as usize)) {
        *cell = Glyph { ch: '@', color: Color::White, dim: false };
    }
    rows
}

/// The two bottom status lines (`bot()`).
pub fn status_lines(view: &PlayerView) -> [String; 2] {
    let s = &view.status;
    let first = format!(
        "{} the {}  St:{} Dx:{} Co:{} In:{} Wi:{} Ch:{}  {}",
        s.name,
        s.title,
        s.strength,
        s.dexterity,
        s.constitution,
        s.intelligence,
        s.wisdom,
        s.charisma,
        capitalize(&s.alignment)
    );
    let mut second = format!(
        "Dlvl:{} $:{} HP:{}({}) Pw:{}({}) AC:{} Xp:{}/{} T:{}",
        s.depth, s.gold, s.hp, s.hpmax, s.pw, s.pwmax, s.ac, s.xlevel, s.exp, s.turn
    );
    for extra in s.hunger.iter().chain(s.encumbrance.iter()).chain(s.conditions.iter()) {
        second.push(' ');
        second.push_str(extra);
    }
    [first, second]
}

/// Messages packed onto lines no wider than `width`, leaving room for
/// `--More--` after every line but the last.
pub fn message_pages(messages: &[String], width: usize) -> Vec<String> {
    const MORE: usize = "--More--".len() + 1;
    let mut pages = Vec::new();
    let mut line = String::new();
    for m in messages {
        if line.is_empty() {
            line = m.clone();
        } else if line.len() + 2 + m.len() + MORE <= width {
            line.push_str("  ");
            line.push_str(m);
        } else {
            pages.push(std::mem::take(&mut line));
            line = m.clone();
        }
    }
    if !line.is_empty() {
        pages.push(line);
    }
    pages
}

pub fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use nethack_engine::{Catalog, Game, NewGame};

    use super::*;

    #[test]
    fn hero_is_drawn_at_view_position() {
        let cfg = NewGame { seed: 3, data_dir: None, ..Default::default() };
        let (_, out) = Game::new(cfg, Arc::new(Catalog::builtin())).unwrap();
        let rows = map_glyphs(&out.view);
        assert_eq!(rows[out.view.hero.y as usize][out.view.hero.x as usize].ch, '@');
        assert_eq!(rows.len(), out.view.height as usize);
        let [a, b] = status_lines(&out.view);
        assert!(a.starts_with("Agent the "));
        assert!(b.starts_with("Dlvl:1 "));
    }

    #[test]
    fn messages_pack_and_page() {
        let msgs: Vec<String> = ["You see here a dagger.", "The door opens.", "You find a hidden passage."]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(message_pages(&msgs, 80).len(), 1);
        let pages = message_pages(&msgs, 50);
        assert_eq!(pages, vec!["You see here a dagger.  The door opens.", "You find a hidden passage."]);
    }
}
