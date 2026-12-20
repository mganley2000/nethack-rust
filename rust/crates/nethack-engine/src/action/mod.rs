//! Hero actions: one entry point that routes each [`Command`] to the verb
//! family that implements it.

mod kick;
mod movement;

use crate::command::{Command, Prompt, PromptKind};
use crate::game::{Act, Game, OccupationKind};

pub(crate) use movement::Arrival;

impl Game {
    pub(crate) fn perform(&mut self, cmd: Command) -> Act {
        use Command::*;
        match cmd {
            Move(d) => self.do_move(d, false, false),
            Fight(d) => self.do_move(d, true, false),
            MoveOnly(d) => self.do_move(d, false, true),
            Rest => Act::Took,
            Search => {
                self.search();
                Act::Took
            }
            Chat(None) if self.quote_floor_prices() => Act::Took,
            Chat(None) if self.w.hero.in_water => self.chat(crate::geom::Dir::N),
            Chat(None) => Act::Ask(direction_prompt("Talk to whom? (in what direction)")),
            Open(None) | Close(None) | Kick(None) => Act::Ask(direction_prompt("In what direction?")),
            Open(Some(d)) => self.open_door(d),
            Close(Some(d)) => self.close_door(d),
            GoUp => self.climb(true),
            GoDown => self.climb(false),
            PickUp(chosen) => self.pick_up(chosen),
            Drop(item) => self.drop_item(item),
            Wield(item) => self.wield(item),
            SwapWeapons => self.swap_weapons(),
            Wear(item) => self.wear(item),
            TakeOff(item) => self.take_off(item),
            PutOn(item) => self.put_on(item),
            Remove(item) => self.remove_accessory(item),
            Eat(item) => self.eat(item),
            Quaff(None) => match self.drink_here() {
                Some(act) => act,
                None => self.quaff(None),
            },
            Quaff(item) => self.quaff(item),
            Dip { item, into } => self.dip(item, into),
            Read { item, target, text } => self.read(item, target, text),
            Zap { item, aim, text } => self.zap(item, aim, text),
            Throw { item, dir } => self.throw(item, dir),
            Fire(dir) => self.fire(dir),
            Cast { spell, aim } => self.cast(spell, aim),
            Apply { item, aim, target } => self.apply(item, aim, target),
            Loot(chosen) => self.loot(chosen),
            Pray => self.pray(),
            Kick(Some(d)) => self.kick(d),
            Chat(Some(d)) => self.chat(d),
            Offer(item) => self.offer(item),
            Pay => self.pay(),
            Sit => self.sit(),
            Engrave { with, text } => self.engrave(with, text),
            Enhance(pick) => self.enhance(pick),
            Choose(_) | Cancel => Act::Free,
        }
    }

    /// One move of a multi-turn action.
    pub(crate) fn continue_occupation(&mut self) {
        let Some(occ) = self.w.occupation.clone() else { return };
        let left = occ.turns_left - 1;
        let done = match occ.kind {
            OccupationKind::Searching => {
                self.search();
                left <= 0
            }
            OccupationKind::Eating { food, .. } => self.eat_bite(food, left <= 0),
            OccupationKind::Studying { book } => {
                if left <= 0 {
                    self.finish_study(book);
                }
                left <= 0
            }
            OccupationKind::Digging { .. } => self.dig_tick() || left <= 0,
            OccupationKind::PickingLock { target, lock, chance } => self.pick_lock_tick(target, lock, chance) || left <= 0,
            OccupationKind::Praying { outcome } => {
                if left <= 0 {
                    self.finish_prayer(outcome);
                }
                left <= 0
            }
            OccupationKind::Wearing { .. } | OccupationKind::TakingOff { .. } => left <= 0,
            OccupationKind::Engraving { .. } => self.engrave_tick(),
            OccupationKind::OpeningTin { tin, give_up } => {
                if left <= 0 {
                    self.open_tin_done(tin, give_up);
                }
                left <= 0
            }
        };
        if done {
            self.w.occupation = None;
        } else if let Some(o) = self.w.occupation.as_mut() {
            o.turns_left = left;
        }
    }
}

pub(crate) fn direction_prompt(text: &str) -> Prompt {
    Prompt { text: text.to_string(), kind: PromptKind::Direction { vertical: false } }
}
