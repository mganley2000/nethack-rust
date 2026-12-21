//! Rings, amulets, and blindfolds (`Ring_on()`, `Amulet_on()`,
//! `Blindf_on()` in `src/do_wear.c`).

use nethack_content::{Attribute, ObjectClass, Property};

use crate::entity::Buc;
use crate::game::{Act, Game};
use crate::hero::Gender;
use crate::ids::ObjectId;
use crate::naming::an;

/// Eyewear that fills the blindfold slot.
const EYEWEAR: &[&str] = &["BLINDFOLD", "TOWEL", "LENSES"];

/// Rings that adjust an attribute by their enchantment.
fn ring_attribute(id: &str) -> Option<Attribute> {
    match id {
        "RIN_GAIN_STRENGTH" => Some(Attribute::Str),
        "RIN_GAIN_CONSTITUTION" => Some(Attribute::Con),
        "RIN_ADORNMENT" => Some(Attribute::Cha),
        _ => None,
    }
}

impl Game {
    fn accessory(&self, id: ObjectId) -> bool {
        self.otyp(id).is_some_and(|k| {
            let d = self.cat.object(k);
            matches!(d.class, ObjectClass::Ring | ObjectClass::Amulet) || EYEWEAR.contains(&d.id.as_str())
        })
    }

    /// Blindfold, towel, or lenses (`ublindf`).
    pub(crate) fn is_eyewear(&self, id: ObjectId) -> bool {
        self.otyp(id).is_some_and(|k| EYEWEAR.contains(&self.cat.object(k).id.as_str()))
    }

    fn accessory_worn(&self, id: ObjectId) -> bool {
        let e = &self.w.hero.equipment;
        [e.left_ring, e.right_ring, e.amulet, e.blindfold].contains(&Some(id))
    }

    /// `P`.
    pub(crate) fn put_on(&mut self, item: Option<ObjectId>) -> Act {
        let Some(id) = item else {
            return self.ask_item("What do you want to put on?", "put on", |g, id| g.accessory(id) && !g.accessory_worn(id));
        };
        if !self.carried(id) {
            return Act::Free;
        }
        if !self.accessory(id) {
            self.msg("You cannot put that on.");
            return Act::Free;
        }
        if self.accessory_worn(id) {
            self.msg("You are already wearing that!");
            return Act::Free;
        }
        let def = self.otyp(id).map(|k| self.cat.object(k).clone()).expect("accessory");
        let eq = self.w.hero.equipment.clone();
        match def.class {
            ObjectClass::Ring => {
                if eq.left_ring.is_some() && eq.right_ring.is_some() {
                    self.msg("You're already wearing two rings.");
                    return Act::Free;
                }
                if eq.left_ring.is_some() {
                    self.w.hero.equipment.right_ring = Some(id);
                } else if eq.right_ring.is_some() {
                    self.w.hero.equipment.left_ring = Some(id);
                } else {
                    self.ask(
                        crate::command::Prompt {
                            text: "Which ring-finger, Right or Left?".into(),
                            kind: crate::command::PromptKind::Text,
                        },
                        crate::asks::PendingEffect::RingFinger { item: id },
                    );
                    return Act::Free;
                }
            }
            ObjectClass::Amulet => {
                if eq.amulet.is_some() {
                    self.msg("You are already wearing an amulet.");
                    return Act::Free;
                }
                self.w.hero.equipment.amulet = Some(id);
            }
            _ => {
                if eq.blindfold.is_some() {
                    self.msg("You are already wearing something over your eyes.");
                    return Act::Free;
                }
                self.w.hero.equipment.blindfold = Some(id);
            }
        }
        self.print_inventory_line(id);
        self.accessory_on(id, &def.id);
        Act::Took
    }

    /// After the hero picks left or right for a ring (`Ring_on()`).
    pub(crate) fn finish_put_on_ring(&mut self, id: ObjectId, left: bool) {
        if !self.carried(id) || self.accessory_worn(id) {
            return;
        }
        if left {
            if self.w.hero.equipment.left_ring.is_some() {
                self.msg("You are already wearing a ring on that finger.");
                return;
            }
            self.w.hero.equipment.left_ring = Some(id);
        } else {
            if self.w.hero.equipment.right_ring.is_some() {
                self.msg("You are already wearing a ring on that finger.");
                return;
            }
            self.w.hero.equipment.right_ring = Some(id);
        }
        if let Some(kind) = self.otyp(id).map(|k| self.cat.object(k).id.clone()) {
            self.print_inventory_line(id);
            self.accessory_on(id, &kind);
        }
        self.effect_took = true;
    }

    fn accessory_on(&mut self, id: ObjectId, kind: &str) {
        let spe = self.obj(id).map_or(0, |o| o.spe);
        match kind {
            "RIN_LEVITATION" => {
                self.msg("You start to float in the air!");
                self.learn_type(id);
            }
            "AMULET_OF_FLYING" => {
                self.msg("You are now in flight.");
                self.learn_type(id);
            }
            "RIN_INVISIBILITY" if !self.blind() => {
                self.msg("Suddenly you cannot see yourself.");
                self.learn_type(id);
            }
            "AMULET_OF_STRANGULATION" => {
                self.msg("It constricts your throat!");
                self.w.hero.props.set_timeout(Property::Strangled, 6);
                self.learn_type(id);
            }
            "AMULET_OF_CHANGE" => {
                let female = self.w.hero.gender == Gender::Male;
                self.w.hero.gender = if female { Gender::Female } else { Gender::Male };
                self.msg(format!("You are suddenly very {}!", if female { "feminine" } else { "masculine" }));
                self.msg("The amulet disintegrates.");
                self.learn_type(id);
                self.destroy_object(id);
            }
            "BLINDFOLD" | "TOWEL" => self.msg("You can't see any more."),
            k => {
                if let Some(a) = ring_attribute(k) {
                    *self.w.hero.attr_mut(a) += spe;
                    if spe != 0 {
                        self.learn_type(id);
                        self.msg(match (a, spe > 0) {
                            (Attribute::Str, true) => "You feel stronger!",
                            (Attribute::Str, false) => "You feel weaker!",
                            (Attribute::Con, true) => "You feel tougher!",
                            (Attribute::Con, false) => "You feel fragile!",
                            (_, true) => "You feel more attractive!",
                            (_, false) => "You feel less attractive!",
                        });
                    }
                }
            }
        }
    }

    /// `R`.
    pub(crate) fn remove_accessory(&mut self, item: Option<ObjectId>) -> Act {
        let Some(id) = item else {
            return self.ask_item("What do you want to remove?", "remove", |g, id| g.accessory_worn(id));
        };
        if !self.accessory_worn(id) {
            self.msg("You are not wearing that.");
            return Act::Free;
        }
        if self.obj(id).is_some_and(|o| o.buc == Buc::Cursed) {
            if let Some(o) = self.obj_mut(id) {
                o.buc_known = true;
            }
            self.msg("You can't.  It is cursed.");
            return Act::Took;
        }
        let kind = self.otyp(id).map(|k| self.cat.object(k).id.clone()).unwrap_or_default();
        let spe = self.obj(id).map_or(0, |o| o.spe);
        self.w.hero.equipment.unequip(id);
        self.msg(format!("You were wearing {}.", an(&self.xname(id))));
        match kind.as_str() {
            "RIN_LEVITATION" | "AMULET_OF_FLYING" if !self.levitating() && !self.flying() => {
                self.msg("You float gently to the floor.");
            }
            "AMULET_OF_STRANGULATION" => {
                self.w.hero.props.set_timeout(Property::Strangled, 0);
                self.msg("You can breathe more easily!");
            }
            "AMULET_OF_MAGICAL_BREATHING" if self.w.hero.in_water && !self.cant_drown() => {
                self.msg("You suddenly inhale an unhealthy amount of water!");
                self.drown(None);
            }
            "BLINDFOLD" | "TOWEL" if !self.blind() => self.msg("You can see again."),
            k => {
                if let Some(a) = ring_attribute(k) {
                    *self.w.hero.attr_mut(a) -= spe;
                }
            }
        }
        Act::Took
    }
}
