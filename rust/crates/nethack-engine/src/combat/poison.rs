//! Poison: `poisoned()` for the hero (`src/attrib.c`) and poisoned weapons
//! (`hmon_hitmon_poison()` in `src/uhitm.c`, `is_poisonable()`).

use nethack_content::{Attribute, GenFlag, Property};

use crate::game::Game;
use crate::ids::{MonsterId, ObjectId};
use crate::naming::an;

/// What a poisoned weapon did on a hit, for the messages that follow the
/// hit message.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct WeaponPoison {
    /// "The poison doesn't seem to affect ..."
    pub resisted: bool,
    /// "The poison was deadly..."
    pub deadly: bool,
    /// The coating wore off.
    pub wore_off: bool,
}

/// `poiseff[]`: how losing each attribute to poison feels.
fn poison_tell(attr: Attribute) -> &'static str {
    match attr {
        Attribute::Str => "You feel weaker!",
        Attribute::Int => "Your brain is on fire!",
        Attribute::Wis => "Your judgement is impaired!",
        Attribute::Dex => "Your muscles won't obey you!",
        Attribute::Con => "You feel very sick!",
        Attribute::Cha => "You break out in hives!",
    }
}

impl Game {
    /// `permapoisoned()`: Grimtooth's blade is always poisoned.
    pub(crate) fn permapoisoned(&self, id: ObjectId) -> bool {
        self.obj(id).and_then(|o| o.artifact).is_some_and(|a| self.cat.artifact(a).id == "GRIMTOOTH")
    }

    /// `is_poisonable()`.
    pub(crate) fn is_poisonable(&self, id: ObjectId) -> bool {
        self.otyp(id).is_some_and(|k| self.cat.object(k).is_poisonable()) || self.permapoisoned(id)
    }

    /// The object is coated with poison that works when it hits.
    pub(crate) fn is_poisoned(&self, id: ObjectId) -> bool {
        (self.obj(id).is_some_and(|o| o.poisoned) && self.is_poisonable(id)) || self.permapoisoned(id)
    }

    /// `adjattrib()` for a loss, without messages. Returns whether the
    /// attribute went down.
    pub(crate) fn lose_attribute(&mut self, attr: Attribute, amount: i32) -> bool {
        let min = self.cat.races[self.w.hero.race].attr_min[attr as usize].max(3);
        let h = &mut self.w.hero;
        let cur = h.attrs[attr as usize];
        if cur <= min {
            h.attrs[attr as usize] = min;
            return false;
        }
        let new = cur - amount;
        if new < min {
            let max = &mut h.attr_max[attr as usize];
            *max = (*max - (min - new)).max(min);
        }
        h.attrs[attr as usize] = new.max(min);
        true
    }

    fn poison_tell(&mut self, attr: Attribute) {
        let a = self.w.hero.attr(attr);
        let text = match attr {
            Attribute::Str if a == 125 => "You feel innately weaker!",
            Attribute::Con if a == 25 => "You feel sick inside!",
            _ => poison_tell(attr),
        };
        self.msg(text);
    }

    /// `poisoned()`: `reason` names what was poisoned ("dart", "The
    /// kobold's sting"), `killer` what gets the blame. `fatal` is the 1 in
    /// N chance of a deadly dose (0 limits the damage to attributes);
    /// thrown weapons are less deadly.
    pub(crate) fn poisoned(&mut self, reason: &str, attr: Attribute, killer: &str, fatal: i32, thrown: bool) {
        let blast = reason == "blast";
        if !blast && !reason.contains("poison") {
            let the = if reason.starts_with(|c: char| c.is_ascii_uppercase()) { "" } else { "The " };
            let was = if reason.ends_with('s') { "were" } else { "was" };
            self.msg(format!("{the}{reason} {was} poisoned!"));
        }
        if self.hero_has(Property::PoisonRes) {
            self.msg("The poison doesn't seem to affect you.");
            return;
        }
        let unique = self.cat.monster_named(killer).is_some_and(|k| self.cat.monster(k).generated(GenFlag::Unique));
        let prefixed = unique || ["the ", "an ", "a "].iter().any(|p| killer.to_lowercase().starts_with(p));
        let killer = if prefixed { killer.to_string() } else { an(killer) };
        let cause = if killer.contains("poison") { format!("killed by {killer}") } else { format!("poisoned by {killer}") };

        let roll = if fatal == 0 { 1 } else { self.rng().rn2(fatal + if thrown { 20 } else { 0 }) };
        if roll == 0 && attr != Attribute::Cha {
            let mut loss = 6 + self.rng().d(4, 6);
            if self.w.hero.hp <= loss {
                self.msg("The poison was deadly...");
                self.w.hero.hp = -1;
                self.hero_dies(&cause, crate::command::EndKind::Died);
                return;
            }
            let floor = self.w.hero.xlevel.max(3);
            let h = &mut self.w.hero;
            h.hpmax = (h.hpmax - loss / 2).max(floor);
            if h.hp > h.hpmax {
                loss -= h.hp - h.hpmax;
                h.hp = h.hpmax;
            }
            self.hurt_hero_as(loss, &cause);
            if self.is_over() {
                return;
            }
            if self.lose_attribute(Attribute::Con, if attr != Attribute::Con { 1 } else { 3 }) {
                self.poison_tell(Attribute::Con);
            }
            if attr != Attribute::Con && self.lose_attribute(attr, 3) {
                self.poison_tell(attr);
            }
        } else if roll > 5 {
            let loss = if thrown { self.rng().rnd(6) } else { self.rng().rn1(10, 6) };
            self.hurt_hero_as(loss, &cause);
        } else {
            let loss = if thrown || fatal == 0 { 1 } else { self.rng().d(2, 2) };
            if self.lose_attribute(attr, loss) {
                self.poison_tell(attr);
            }
        }
    }

    /// `hmon_hitmon_poison()`: the hero hits `target` with poisoned `obj`.
    /// Adds the poison's damage to `dmg`; the caller gives the hit
    /// message and then [`Game::weapon_poison_messages`].
    pub(crate) fn hero_weapon_poison(&mut self, obj: ObjectId, target: MonsterId, dmg: &mut i32) -> WeaponPoison {
        let mut out = WeaponPoison::default();
        let nopoison = (10 - self.obj_weight(obj) / 10).max(2);
        let role = self.cat.roles[self.w.hero.role].name.clone();
        if role == "Samurai" {
            self.msg("You dishonorably use a poisoned weapon!");
            self.w.hero.alignment_record -= self.w.hero.alignment.value().signum();
        } else if self.w.hero.alignment == crate::hero::Alignment::Lawful && self.w.hero.alignment_record > -10 {
            self.msg("You feel like an evil coward for using a poisoned weapon.");
            self.w.hero.alignment_record -= 1;
        }
        if !self.permapoisoned(obj) && self.rng().rn2(nopoison) == 0 {
            if let Some(o) = self.obj_mut(obj) {
                o.poisoned = false;
            }
            out.wore_off = true;
        }
        let resists = self.mon(target).is_some_and(|m| self.cat.monster(m.kind).resists(nethack_content::Resist::Poison));
        if resists {
            out.resisted = true;
        } else if self.rng().rn2(10) != 0 {
            *dmg += self.rng().rnd(6);
        } else {
            out.deadly = true;
        }
        out
    }

    /// The poison messages after the hit message. Returns true if the
    /// poison killed `target`.
    pub(crate) fn weapon_poison_messages(&mut self, p: WeaponPoison, obj: ObjectId, target: MonsterId) -> bool {
        let name = self.xname(obj);
        if p.resisted && self.mon(target).is_some() {
            self.msg(format!("The poison doesn't seem to affect {}.", self.mon_nam(target)));
        }
        let mut killed = false;
        if p.deadly && self.mon(target).is_some() {
            self.msg("The poison was deadly...");
            self.monster_dies_msg(target, super::Killer::Hero, false);
            killed = true;
        }
        if p.wore_off && self.obj(obj).is_some() {
            let are = if self.obj(obj).is_some_and(|o| o.quantity > 1) { "are" } else { "is" };
            self.msg(format!("Your {name} {are} no longer poisoned."));
        }
        killed
    }
}
