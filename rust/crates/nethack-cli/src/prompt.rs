//! Answering the engine's `NeedChoice` prompts from the keyboard.

use std::io;

use crossterm::event::KeyCode;
use nethack_engine::command::{MenuOption, Prompt, PromptKind};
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
    }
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
