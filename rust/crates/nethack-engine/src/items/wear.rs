//! Wielding, wearing, and taking off (`src/wield.c`, `src/do_wear.c`).

use nethack_content::{ArmorCategory, MonFlag, ObjectClass};

use crate::entity::Buc;
use crate::game::{Act, Game};
use crate::ids::ObjectId;
use crate::naming::{an, capitalize};

impl Game {
    fn armor_category(&self, id: ObjectId) -> Option<ArmorCategory> {
        self.otyp(id).and_then(|k| self.cat.object(k).armor)
    }

    /// A cursed wielded weapon cannot be let go (`welded()`).
    pub(crate) fn welded(&self, id: ObjectId) -> bool {
        self.obj(id).is_some_and(|o| o.buc == Buc::Cursed && self.cat.object(o.kind).class == ObjectClass::Weapon)
    }

    /// Put on armor without a delay or messages (starting inventory).
    /// Returns false if the slot is taken or the armor cannot go on.
    pub(crate) fn equip_armor_silently(&mut self, id: ObjectId) -> bool {
        let Some(category) = self.armor_category(id) else { return false };
        let two_handed = self.w.hero.equipment.weapon.and_then(|w| self.otyp(w)).is_some_and(|k| self.cat.object(k).big);
        if category == ArmorCategory::Shield && two_handed {
            return false;
        }
        let slot = self.armor_slot(category);
        if slot.is_some() {
            return false;
        }
        *slot = Some(id);
        true
    }

    fn armor_slot(&mut self, category: ArmorCategory) -> &mut Option<ObjectId> {
        let eq = &mut self.w.hero.equipment;
        match category {
            ArmorCategory::Suit => &mut eq.suit,
            ArmorCategory::Shield => &mut eq.shield,
            ArmorCategory::Helm => &mut eq.helm,
            ArmorCategory::Gloves => &mut eq.gloves,
            ArmorCategory::Boots => &mut eq.boots,
            ArmorCategory::Cloak => &mut eq.cloak,
            ArmorCategory::Shirt => &mut eq.shirt,
        }
    }

    fn empty_handed_phrase(&self) -> &'static str {
        if self.w.hero.equipment.gloves.is_some() { "empty handed" } else { "bare handed" }
    }

    fn cant_wield(&self) -> bool {
        self.w.hero.polymorph.as_ref().is_some_and(|f| self.cat.monster(f.kind).has(MonFlag::NoHands))
    }

    /// `ready_weapon()`: put `wep` in the primary slot, or empty the hands.
    fn ready_weapon(&mut self, wep: Option<ObjectId>) -> bool {
        match wep {
            None => {
                if self.w.hero.equipment.weapon.is_some() {
                    self.w.hero.equipment.weapon = None;
                    self.msg(format!("You are {}.", self.empty_handed_phrase()));
                } else {
                    self.msg(format!("You are already {}.", self.empty_handed_phrase()));
                }
                true
            }
            Some(id) => {
                let big = self.otyp(id).is_some_and(|k| self.cat.object(k).big);
                if big && self.w.hero.equipment.shield.is_some() {
                    self.msg("You cannot wield a two-handed weapon while wearing a shield.");
                    return false;
                }
                if self.w.hero.equipment.quiver == Some(id) {
                    self.w.hero.equipment.quiver = None;
                }
                if self.w.hero.equipment.swap_weapon == Some(id) {
                    self.w.hero.equipment.swap_weapon = None;
                }
                if self.welded(id) {
                    if let Some(o) = self.obj_mut(id) {
                        o.buc_known = true;
                    }
                    let hands = if big { "hands" } else { "hand" };
                    self.msg(format!("{} welds itself to your {hands}!", capitalize(&self.the_obj(id))));
                    self.w.hero.equipment.weapon = Some(id);
                } else {
                    self.w.hero.equipment.weapon = Some(id);
                    self.print_inventory_line(id);
                }
                true
            }
        }
    }

    /// `x` / `#swap` (`doswapweapon()`).
    pub(crate) fn swap_weapons(&mut self) -> Act {
        if self.cant_wield() {
            self.msg("Don't be ridiculous!");
            return Act::Free;
        }
        if let Some(cur) = self.w.hero.equipment.weapon.filter(|w| self.welded(*w)) {
            self.msg(format!("{} is welded to your hand!", capitalize(&self.your_obj(cur))));
            if let Some(o) = self.obj_mut(cur) {
                o.buc_known = true;
            }
            return Act::Took;
        }
        let oldwep = self.w.hero.equipment.weapon;
        let oldswap = self.w.hero.equipment.swap_weapon;
        self.w.hero.equipment.swap_weapon = None;
        if !self.ready_weapon(oldswap) {
            self.w.hero.equipment.swap_weapon = oldswap;
            return Act::Free;
        }
        if self.w.hero.equipment.weapon == oldwep {
            self.w.hero.equipment.swap_weapon = oldswap;
        } else {
            self.w.hero.equipment.swap_weapon = oldwep;
            if let Some(s) = oldwep {
                self.print_inventory_line(s);
            } else {
                self.msg("You have no secondary weapon readied.");
            }
        }
        Act::Took
    }

    /// `w`.
    pub(crate) fn wield(&mut self, item: Option<ObjectId>) -> Act {
        let Some(id) = item else {
            return self.ask_item("What do you want to wield?", "wield", |g, id| {
                g.otyp(id).is_some_and(|k| {
                    let d = g.cat.object(k);
                    d.class == ObjectClass::Weapon || d.skill.is_some()
                }) && !g.w.hero.equipment.worn().contains(&id)
            });
        };
        if !self.carried(id) {
            return Act::Free;
        }
        let eq = self.w.hero.equipment.clone();
        if eq.weapon == Some(id) {
            self.msg("You are already wielding that!");
            return Act::Free;
        }
        if let Some(cur) = eq.weapon.filter(|w| self.welded(*w)) {
            self.msg(format!("{} is welded to your hand!", capitalize(&self.your_obj(cur))));
            if let Some(o) = self.obj_mut(cur) {
                o.buc_known = true;
            }
            return Act::Took;
        }
        if eq.swap_weapon == Some(id) {
            return self.swap_weapons();
        }
        if eq.worn().contains(&id) {
            self.msg("You cannot wield that while wearing it.");
            return Act::Free;
        }
        if self.ready_weapon(Some(id)) { Act::Took } else { Act::Free }
    }

    /// `W`. Vanilla `wear_ok()` also accepts a blindfold, towel, or lenses.
    pub(crate) fn wear(&mut self, item: Option<ObjectId>) -> Act {
        let Some(id) = item else {
            return self.ask_item("What do you want to wear?", "wear", |g, id| {
                !g.w.hero.equipment.is_equipped(id) && (g.armor_category(id).is_some() || g.is_eyewear(id))
            });
        };
        if !self.carried(id) {
            return Act::Free;
        }
        if self.is_eyewear(id) {
            return self.put_on(Some(id));
        }
        let Some(category) = self.armor_category(id) else {
            self.msg("You cannot wear that!");
            return Act::Free;
        };
        let eq = self.w.hero.equipment.clone();
        if eq.is_equipped(id) {
            self.msg("You are already wearing that!");
            return Act::Free;
        }
        let blocked = match category {
            ArmorCategory::Suit | ArmorCategory::Shirt if eq.cloak.is_some() => Some("You are wearing a cloak."),
            ArmorCategory::Shirt if eq.suit.is_some() => Some("You are wearing a suit."),
            ArmorCategory::Shield if eq.weapon.and_then(|w| self.otyp(w)).is_some_and(|k| self.cat.object(k).big) => {
                Some("You cannot wear a shield while wielding a two-handed weapon.")
            }
            _ => None,
        };
        if let Some(why) = blocked {
            self.msg(why);
            return Act::Free;
        }
        if let Some(on) = *self.armor_slot(category) {
            self.msg(format!("You are already wearing {}.", an(&self.xname(on))));
            return Act::Free;
        }
        *self.armor_slot(category) = Some(id);
        let delay = self.otyp(id).map_or(0, |k| self.cat.object(k).delay);
        self.msg(format!("You are now wearing {}.", an(&self.xname(id))));
        if delay > 1 {
            self.make_helpless(delay - 1, "You finish your dressing maneuver.");
        }
        Act::Took
    }

    /// `T`.
    pub(crate) fn take_off(&mut self, item: Option<ObjectId>) -> Act {
        let Some(id) = item else {
            return self.ask_item("What do you want to take off?", "take off", |g, id| {
                let eq = &g.w.hero.equipment;
                g.armor_category(id).is_some() && eq.worn().contains(&id)
            });
        };
        let Some(category) = self.armor_category(id).filter(|_| self.w.hero.equipment.worn().contains(&id)) else {
            self.msg("You are not wearing that.");
            return Act::Free;
        };
        let eq = self.w.hero.equipment.clone();
        let covered = match category {
            ArmorCategory::Suit if eq.cloak.is_some() => Some("cloak"),
            ArmorCategory::Shirt if eq.cloak.is_some() => Some("cloak"),
            ArmorCategory::Shirt if eq.suit.is_some() => Some("suit"),
            _ => None,
        };
        if let Some(over) = covered {
            self.msg(format!("You can't take that off while wearing a {over}."));
            return Act::Free;
        }
        if self.obj(id).is_some_and(|o| o.buc == Buc::Cursed) {
            if let Some(o) = self.obj_mut(id) {
                o.buc_known = true;
            }
            self.msg("You can't.  It is cursed.");
            return Act::Took;
        }
        *self.armor_slot(category) = None;
        self.msg(format!("You were wearing {}.", self.doname(id)));
        let delay = self.otyp(id).map_or(0, |k| self.cat.object(k).delay);
        if delay > 1 {
            self.make_helpless(delay - 1, "You finish taking off your armor.");
        }
        Act::Took
    }
}
