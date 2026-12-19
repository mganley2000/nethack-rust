//! Answering the engine's `NeedChoice` prompts from the keyboard.

use std::io;

use crossterm::event::{KeyCode, KeyEvent};
use nethack_engine::command::{MenuOption, Prompt, PromptKind};
use nethack_engine::geom::Pos;
use nethack_engine::Choice;

use crate::keys;
use crate::term::Term;

/// Read an answer to `prompt`. `None` means the player cancelled.
pub fn answer(term: &mut Term, prompt: &Prompt) -> io::Result<Option<Choice>> {
    match &prompt.kind {
        PromptKind::Direction { vertical } => {
            term.top_line(&prompt.text)?;
            loop {
                let k = term.key()?;
                if k.code == KeyCode::Esc {
                    return Ok(None);
                }
                if *vertical {
                    if let Some(a) = keys::aim(&k) {
                        return Ok(Some(Choice::Aim(a)));
                    }
                } else if let Some(d) = keys::direction(&k) {
                    return Ok(Some(Choice::Dir(d)));
                }
            }
        }
        PromptKind::YesNo => {
            term.top_line(&format!("{} [yn] (n)", prompt.text))?;
            let k = term.key()?;
            Ok(Some(if matches!(k.code, KeyCode::Char('y' | 'Y')) { Choice::Yes } else { Choice::No }))
        }
        PromptKind::Item { options } => {
            let letters: String = options.iter().map(|o| o.letter).collect();
            term.top_line(&format!("{} [{letters} or ?] ", prompt.text))?;
            loop {
                let k = term.key()?;
                match k.code {
                    KeyCode::Esc => return Ok(None),
                    KeyCode::Char('?' | '*') => {
                        let lines: Vec<String> = options.iter().map(|o| format!("{} - {}", o.letter, o.label)).collect();
                        term.overlay(&prompt.text, &lines)?;
                        term.top_line(&format!("{} [{letters} or ?] ", prompt.text))?;
                    }
                    KeyCode::Char(c) => {
                        if let Some(o) = options.iter().find(|o| o.letter == c) {
                            return Ok(Some(Choice::Item(o.id)));
                        }
                    }
                    _ => {}
                }
            }
        }
        PromptKind::Menu { options, multiple } => menu(term, &prompt.text, options, *multiple),
        PromptKind::Text => Ok(term.read_line(&format!("{} ", prompt.text))?.map(Choice::Text)),
        PromptKind::Position { start } => position(term, &prompt.text, *start),
    }
}

/// `getpos()`: move a cursor with the direction keys (capitals move 8),
/// then `.`, `,`, `;`, `:` or Enter to pick.
fn position(term: &mut Term, text: &str, start: Pos) -> io::Result<Option<Choice>> {
    let mut p = start;
    term.top_line(&format!("{text} (move the cursor, then . to pick)"))?;
    let picked = loop {
        term.cursor_at(p.x as u16, p.y as u16)?;
        let k = term.key()?;
        match k.code {
            KeyCode::Esc => break None,
            KeyCode::Enter | KeyCode::Char('.' | ',' | ';' | ':') => break Some(Choice::Pos(p)),
            KeyCode::Char(c) if c.is_ascii_uppercase() => {
                let lower = KeyEvent::new(KeyCode::Char(c.to_ascii_lowercase()), k.modifiers);
                if let Some(d) = keys::direction(&lower) {
                    for _ in 0..8 {
                        let next = p.step(d);
                        if next.is_ok() {
                            p = next;
                        }
                    }
                }
            }
            _ => {
                if let Some(d) = keys::direction(&k) {
                    let next = p.step(d);
                    if next.is_ok() {
                        p = next;
                    }
                }
            }
        }
    };
    term.hide_cursor()?;
    Ok(picked)
}

fn menu_letter(i: usize) -> char {
    const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    LETTERS.get(i).map_or('?', |b| *b as char)
}

fn menu(term: &mut Term, title: &str, options: &[MenuOption], multiple: bool) -> io::Result<Option<Choice>> {
    let mut picked = vec![false; options.len()];
    loop {
        let lines: Vec<String> = options
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let mark = if picked[i] { '+' } else { '-' };
                format!("{} {mark} {}", menu_letter(i), o.label)
            })
            .collect();
        term.draw_overlay(title, &lines)?;
        let k = term.key()?;
        match k.code {
            KeyCode::Esc => return Ok(None),
            KeyCode::Enter if multiple => {
                let ids = options.iter().zip(&picked).filter(|(_, p)| **p).filter_map(|(o, _)| o.object).collect();
                return Ok(Some(Choice::Items(ids)));
            }
            KeyCode::Char(c) => {
                if let Some(i) = (0..options.len()).find(|i| menu_letter(*i) == c) {
                    if multiple {
                        picked[i] = !picked[i];
                    } else {
                        return Ok(Some(Choice::Index(options[i].index)));
                    }
                }
            }
            _ => {}
        }
    }
}
