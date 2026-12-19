//! Looting containers on the floor (`doloot()` in `src/pickup.c`).

use crate::command::{MenuOption, Prompt, PromptKind};
use crate::game::{Act, Game};
use crate::ids::ObjectId;
use crate::naming::capitalize;

impl Game {
    /// `#loot`: take things out of a box or bag on the hero's square.
    pub(crate) fn loot(&mut self, chosen: Option<Vec<ObjectId>>) -> Act {
        let here = self.lvl().objects_at(self.w.hero.pos).to_vec();
        let Some(&box_id) = here.iter().find(|o| self.otyp(**o).is_some_and(|k| self.cat.object(k).container)) else {
            self.msg("You don't find anything here to loot.");
            return Act::Free;
        };
        let name = self.the_obj(box_id);
        if self.obj(box_id).is_some_and(|o| o.locked) {
            self.msg("Hmmm, it turns out to be locked.");
            return Act::Took;
        }
        let contents = self.obj(box_id).map(|o| o.contents.clone()).unwrap_or_default();
        if contents.is_empty() {
            self.msg(format!("{} is empty.", capitalize(&name)));
            return Act::Took;
        }
        let Some(chosen) = chosen else {
            let options = contents
                .iter()
                .enumerate()
                .map(|(index, id)| MenuOption { index, object: Some(*id), label: self.doname(*id) })
                .collect();
            return Act::Ask(Prompt { text: format!("Take out what from {name}?"), kind: PromptKind::Menu { options, multiple: true } });
        };
        for id in chosen.into_iter().filter(|id| contents.contains(id)) {
            let before = self.encumbrance();
            let held = self.give_hero(id);
            self.print_inventory_line(held);
            self.encumbrance_message(before);
        }
        Act::Took
    }
}
