//! Item verbs. Wearing is here so far; pickup, drop, and the rest follow.

use nethack_content::ArmorCategory;

use crate::game::Game;
use crate::ids::ObjectId;

impl Game {
    /// Put on armor without a delay or messages (starting inventory).
    /// Returns false if the slot is taken or the armor cannot go on.
    pub(crate) fn equip_armor_silently(&mut self, id: ObjectId) -> bool {
        let Some(category) = self.otyp(id).and_then(|k| self.cat.object(k).armor) else { return false };
        let two_handed = self.w.hero.equipment.weapon.and_then(|w| self.otyp(w)).is_some_and(|k| self.cat.object(k).big);
        let eq = &mut self.w.hero.equipment;
        if category == ArmorCategory::Shield && two_handed {
            return false;
        }
        let slot = match category {
            ArmorCategory::Suit => &mut eq.suit,
            ArmorCategory::Shield => &mut eq.shield,
            ArmorCategory::Helm => &mut eq.helm,
            ArmorCategory::Gloves => &mut eq.gloves,
            ArmorCategory::Boots => &mut eq.boots,
            ArmorCategory::Cloak => &mut eq.cloak,
            ArmorCategory::Shirt => &mut eq.shirt,
        };
        if slot.is_some() {
            return false;
        }
        *slot = Some(id);
        true
    }
}
