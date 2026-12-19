//! Shops (`src/shk.c`). Pricing is in place; shopkeepers arrive with the
//! world-systems step.

use nethack_content::Attribute;

use crate::game::Game;
use crate::ids::ObjectId;

impl Game {
    /// `get_cost()` for one unit: base price adjusted for the hero.
    pub(crate) fn unit_price(&self, id: ObjectId) -> i64 {
        let Some(o) = self.obj(id) else { return 0 };
        let mut price = self.cat.object(o.kind).cost.max(0) as i64;
        if price == 0 {
            return 5;
        }
        // Unidentified goods: one object id in four carries a surcharge.
        if !self.w.discoveries.is_known(&self.cat, o.kind) && id.0 % 4 == 0 {
            price += price / 3;
        }
        let dunce = self.w.hero.equipment.helm.is_some_and(|h| self.is_kind(h, "DUNCE_CAP"));
        let tourist = self.cat.roles[self.w.hero.role].name == "Tourist" && self.w.hero.xlevel < 15;
        if dunce || tourist {
            price += price / 3;
        }
        let cha = self.w.hero.attr(Attribute::Cha);
        price = match cha {
            c if c > 18 => price / 2,
            18 => price * 2 / 3,
            16 | 17 => price * 3 / 4,
            c if c <= 5 => price * 2,
            6 | 7 => price * 3 / 2,
            8..=10 => price * 4 / 3,
            _ => price,
        };
        price.max(1)
    }

    /// Charge the shopkeeper of the hero's room for a used-up unpaid item.
    pub(crate) fn add_shop_debit(&mut self, amount: i64) {
        let Some(room) = self.lvl().room_at(self.w.hero.pos) else { return };
        let Some(keeper) = self.lvl().rooms.get(room).and_then(|r| r.keeper) else { return };
        if let Some(s) = self.mon_mut(keeper).and_then(|m| m.shopkeeper_mut()) {
            s.debit += amount;
        }
    }

    /// Per-turn shopkeeper bookkeeping. No shopkeepers exist yet.
    pub(crate) fn shop_upkeep(&mut self) {}
}
