//! Item verbs: picking up, dropping, wearing, eating, drinking, reading,
//! applying, and looting.

mod accessory;
mod apply;
mod container;
mod dip;
mod eat;
pub(crate) mod music;
mod pickup;
mod potion;
mod scroll;
mod tin;
mod tools;
mod wear;

use crate::command::{ItemOption, Prompt, PromptKind};
use crate::game::{Act, Game};
use crate::ids::ObjectId;

impl Game {
    /// Ask which inventory item to use, offering those that pass `fits`.
    /// With nothing suitable, says "You don't have anything to {verb}."
    pub(crate) fn ask_item(&mut self, question: &str, verb: &str, fits: impl Fn(&Game, ObjectId) -> bool) -> Act {
        let options: Vec<ItemOption> = self
            .w
            .hero
            .inventory
            .iter()
            .copied()
            .filter(|id| fits(self, *id))
            .filter_map(|id| Some(ItemOption { id, letter: self.obj(id)?.inv_letter?, label: self.doname(id) }))
            .collect();
        if options.is_empty() {
            self.msg(format!("You don't have anything to {verb}."));
            return Act::Free;
        }
        Act::Ask(Prompt { text: question.to_string(), kind: PromptKind::Item { options } })
    }

    /// The item is still in the hero's pack (an answer may be stale).
    pub(crate) fn carried(&self, id: ObjectId) -> bool {
        self.w.hero.inventory.contains(&id)
    }

    /// "a - a dagger." after an item changes hands (`prinv()`).
    pub(crate) fn print_inventory_line(&mut self, id: ObjectId) {
        let Some(letter) = self.obj(id).and_then(|o| o.inv_letter) else { return };
        let line = format!("{letter} - {}.", self.doname(id));
        self.msg(line);
    }

    /// `encumber_msg()`: report a change in how burdened the hero is.
    pub(crate) fn encumbrance_message(&mut self, before: i32) {
        let now = self.encumbrance();
        if now == before {
            return;
        }
        let text = if now > before {
            match now {
                1 => "Your movements are slowed slightly because of your load.",
                2 => "You rebalance your load.  Movement is difficult.",
                3 => "You stagger under your heavy load.  Movement is very hard.",
                4 => "You can barely move a handspan with this load!",
                _ => "You can't even move a handspan with this load!",
            }
        } else {
            match now {
                0 => "Your movements are now unencumbered.",
                1 => "Your movements are only slowed slightly by your load.",
                2 => "You rebalance your load.  Movement is still difficult.",
                _ => "You stagger under your load.  Movement is still very hard.",
            }
        };
        self.msg(text);
    }
}
