//! Hero actions: one entry point that routes each [`Command`] to the verb
//! family that implements it.

mod movement;

use crate::command::{Command, Prompt, PromptKind};
use crate::game::{Act, Game, OccupationKind};

impl Game {
    pub(crate) fn perform(&mut self, cmd: Command) -> Act {
        use Command::*;
        match cmd {
            Move(d) => self.do_move(d, false),
            Fight(d) => self.do_move(d, true),
            Rest => Act::Took,
            Search => {
                self.search();
                Act::Took
            }
            Open(None) | Close(None) | Kick(None) | Chat(None) => Act::Ask(direction_prompt("In what direction?")),
            Open(Some(d)) => self.open_door(d),
            Close(Some(d)) => self.close_door(d),
            GoUp => self.climb(true),
            GoDown => self.climb(false),
            PickUp(chosen) => self.pick_up(chosen),
            Drop(item) => self.drop_item(item),
            Wield(item) => self.wield(item),
            Wear(item) => self.wear(item),
            TakeOff(item) => self.take_off(item),
            Choose(_) | Cancel => Act::Free,
            _ => {
                self.msg("That command is not available yet.");
                Act::Free
            }
        }
    }

    /// One move of a multi-turn action.
    pub(crate) fn continue_occupation(&mut self) {
        let Some(occ) = self.w.occupation.as_mut() else { return };
        occ.turns_left -= 1;
        let kind = occ.kind.clone();
        let done = occ.turns_left <= 0;
        if let OccupationKind::Searching = kind {
            self.search();
        }
        if done {
            self.w.occupation = None;
        }
    }
}

pub(crate) fn direction_prompt(text: &str) -> Prompt {
    Prompt { text: text.to_string(), kind: PromptKind::Direction { vertical: false } }
}
