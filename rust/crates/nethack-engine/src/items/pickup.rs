//! Picking up and dropping (`src/pickup.c`, `src/do.c`).

use nethack_content::ObjectClass;

use crate::command::{MenuOption, Prompt, PromptKind};
use crate::game::{Act, Game};
use crate::ids::ObjectId;

impl Game {
    /// `,` with no selection yet: take a lone object, or offer a menu.
    pub(crate) fn pick_up(&mut self, chosen: Option<Vec<ObjectId>>) -> Act {
        let here = self.lvl().objects_at(self.w.hero.pos).to_vec();
        if here.is_empty() {
            self.msg("There is nothing here to pick up.");
            return Act::Free;
        }
        if self.levitating() {
            self.msg("You cannot reach the floor.");
            return Act::Free;
        }
        let chosen = match chosen {
            Some(c) => c,
            None if here.len() == 1 => here.clone(),
            None => {
                let options = here
                    .iter()
                    .enumerate()
                    .map(|(index, id)| MenuOption { index, object: Some(*id), label: self.doname(*id) })
                    .collect();
                return Act::Ask(Prompt { text: "Pick up what?".into(), kind: PromptKind::Menu { options, multiple: true } });
            }
        };
        let mut took = false;
        for id in chosen.into_iter().filter(|id| here.contains(id)) {
            if self.is_kind(id, "BOULDER") {
                self.msg("You cannot lift the boulder.");
                continue;
            }
            if self.punished().is_some_and(|p| p.chain == id) {
                continue;
            }
            let is_gold = self.otyp(id).is_some_and(|k| self.cat.object(k).class == ObjectClass::Coin);
            if !is_gold && self.inventory_full() {
                self.msg(format!("You have no room for {}.", self.the_obj(id)));
                break;
            }
            let before = self.encumbrance();
            let price = self.sale_price(id);
            self.picked_up_in_shop(id, price);
            if is_gold {
                let amount = self.obj(id).map_or(0, |o| o.quantity as i64);
                self.picked_up_shop_gold(amount);
            }
            let held = self.give_hero(id);
            self.print_inventory_line(held);
            self.encumbrance_message(before);
            self.quest_event_artifact();
            took = true;
        }
        if took {
            Act::Took
        } else {
            Act::Free
        }
    }

    /// `d`.
    pub(crate) fn drop_item(&mut self, item: Option<ObjectId>) -> Act {
        let Some(id) = item else {
            return self.ask_item("What do you want to drop?", "drop", |_, _| true);
        };
        if !self.carried(id) {
            return Act::Free;
        }
        let eq = self.w.hero.equipment.clone();
        if eq.worn().contains(&id) {
            self.msg("You cannot drop something you are wearing.");
            return Act::Free;
        }
        if eq.weapon == Some(id) && self.welded(id) {
            self.msg(format!("{} is welded to your hand!", crate::naming::capitalize(&self.your_obj(id))));
            return Act::Free;
        }
        if let Some(act) = self.drop_in_shop(id) {
            return act;
        }
        let before = self.encumbrance();
        let name = self.doname(id);
        let pos = self.w.hero.pos;
        self.place_here(id, pos);
        self.msg(format!("You drop {name}."));
        if self.lvl().terrain(pos) == crate::world::Terrain::Altar {
            self.drop_on_altar(id);
        }
        if self.obj(id).is_some_and(|o| matches!(o.loc, crate::entity::ObjLoc::Floor { .. })) {
            self.stack_object(id);
        }
        self.encumbrance_message(before);
        Act::Took
    }
}
