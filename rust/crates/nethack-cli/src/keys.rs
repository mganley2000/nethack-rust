//! Default NetHack key bindings (`src/cmd.c`) mapped to engine commands.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use nethack_engine::{Aim, Command, Dir};

/// What a key asks the client to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Cmd(Command),
    /// Fight in a direction still to be read (`F`).
    FightPrefix,
    /// Move without fighting in a direction still to be read (`m`).
    MovePrefix,
    /// Read an extended command name (`#`).
    Extended,
    Inventory,
    Help,
    Redraw,
    /// Save and leave (`S`).
    Save,
    Quit,
    Nothing,
}

/// Vi keys, arrows, and the number pad.
pub fn direction(key: &KeyEvent) -> Option<Dir> {
    Some(match key.code {
        KeyCode::Char('h' | '4') | KeyCode::Left => Dir::W,
        KeyCode::Char('j' | '2') | KeyCode::Down => Dir::S,
        KeyCode::Char('k' | '8') | KeyCode::Up => Dir::N,
        KeyCode::Char('l' | '6') | KeyCode::Right => Dir::E,
        KeyCode::Char('y' | '7') | KeyCode::Home => Dir::NW,
        KeyCode::Char('u' | '9') | KeyCode::PageUp => Dir::NE,
        KeyCode::Char('b' | '1') | KeyCode::End => Dir::SW,
        KeyCode::Char('n' | '3') | KeyCode::PageDown => Dir::SE,
        _ => return None,
    })
}

/// A direction, or up/down/self where the prompt allows it.
pub fn aim(key: &KeyEvent) -> Option<Aim> {
    if let Some(d) = direction(key) {
        return Some(Aim::Dir(d));
    }
    match key.code {
        KeyCode::Char('<') => Some(Aim::Up),
        KeyCode::Char('>') => Some(Aim::Down),
        KeyCode::Char('.' | 's' | '5') => Some(Aim::Myself),
        _ => None,
    }
}

pub fn input(key: &KeyEvent) -> Input {
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return match key.code {
            KeyCode::Char('d') => Input::Cmd(Command::Kick(None)),
            KeyCode::Char('r') => Input::Redraw,
            KeyCode::Char('c') => Input::Quit,
            _ => Input::Nothing,
        };
    }
    if let Some(d) = direction(key) {
        return Input::Cmd(Command::Move(d));
    }
    let KeyCode::Char(c) = key.code else { return Input::Nothing };
    Input::Cmd(match c {
        '.' | '5' => Command::Rest,
        's' => Command::Search,
        'o' => Command::Open(None),
        'c' => Command::Close(None),
        '<' => Command::GoUp,
        '>' => Command::GoDown,
        ',' => Command::PickUp(None),
        'd' => Command::Drop(None),
        'w' => Command::Wield(None),
        'x' => Command::SwapWeapons,
        'W' => Command::Wear(None),
        'T' => Command::TakeOff(None),
        'P' => Command::PutOn(None),
        'R' => Command::Remove(None),
        'e' => Command::Eat(None),
        'q' => Command::Quaff(None),
        'r' => Command::Read { item: None, target: None, text: None },
        'z' => Command::Zap { item: None, aim: None, text: None },
        't' => Command::Throw { item: None, dir: None },
        'f' => Command::Fire(None),
        'Z' => Command::Cast { spell: None, aim: None },
        'a' => Command::Apply { item: None, aim: None, target: None },
        'p' => Command::Pay,
        'E' => Command::Engrave { with: None, text: None },
        'F' => return Input::FightPrefix,
        'm' => return Input::MovePrefix,
        '#' => return Input::Extended,
        'i' => return Input::Inventory,
        '?' => return Input::Help,
        'S' => return Input::Save,
        'Q' => return Input::Quit,
        _ => return Input::Nothing,
    })
}

/// `#name` commands.
pub fn extended(name: &str) -> Option<Command> {
    Some(match name.trim().to_lowercase().as_str() {
        "pray" => Command::Pray,
        "sit" => Command::Sit,
        "chat" => Command::Chat(None),
        "loot" => Command::Loot(None),
        "offer" => Command::Offer(None),
        "kick" => Command::Kick(None),
        "pay" => Command::Pay,
        "enhance" => Command::Enhance(None),
        "dip" => Command::Dip { item: None, into: None },
        "swap" => Command::SwapWeapons,
        "search" => Command::Search,
        "up" => Command::GoUp,
        "down" => Command::GoDown,
        _ => return None,
    })
}

pub const HELP: &[&str] = &[
    "Movement: hjklyubn, arrow keys, or the number pad.  F<dir> fights.",
    ". rest   s search   o open   c close   < up   > down   ^D kick",
    ", pick up   d drop   w wield   x swap   W wear   T take off   P put on   R remove",
    "e eat   q quaff   r read   z zap   t throw   f fire   Z cast   a apply",
    "i inventory   # extended command (pray, sit, chat, loot, offer, pay, dip, swap)",
    "^R redraw   S save and quit   Q quit without saving",
];

#[cfg(test)]
mod tests {
    use crossterm::event::KeyEventKind;

    use super::*;

    fn key(c: char) -> KeyEvent {
        KeyEvent::new_with_kind(KeyCode::Char(c), KeyModifiers::NONE, KeyEventKind::Press)
    }

    #[test]
    fn vi_keys_move() {
        assert_eq!(input(&key('l')), Input::Cmd(Command::Move(Dir::E)));
        assert_eq!(input(&key('y')), Input::Cmd(Command::Move(Dir::NW)));
        assert_eq!(input(&key('>')), Input::Cmd(Command::GoDown));
        assert_eq!(aim(&key('<')), Some(Aim::Up));
        assert_eq!(extended("Pray"), Some(Command::Pray));
        assert_eq!(input(&key('x')), Input::Cmd(Command::SwapWeapons));
        assert_eq!(extended("swap"), Some(Command::SwapWeapons));
    }
}
