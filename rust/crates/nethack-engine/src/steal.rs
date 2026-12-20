//! Nymphs, monkeys, and leprechauns robbing the hero (`src/steal.c`,
//! `mhitm_ad_sgld()` and `mhitm_ad_sedu()` in `src/uhitm.c`).

use nethack_content::{MonFlag, ObjectClass};

use crate::entity::{Buc, ObjLoc};
use crate::game::Game;
use crate::hero::Gender;
use crate::ids::{MonsterId, ObjectId};
use crate::naming::capitalize;

/// A monster that just stole something runs away until it is hurt or
/// healed (`monflee(mtmp, 0, ...)`).
const FLEE_LONG: i32 = 1000;

/// `somegold()`: a proportional share of `money`.
pub(crate) fn some_gold(g: &mut Game, money: i64) -> i64 {
    let m = money.min(i32::MAX as i64) as i32;
    let n = match m {
        ..=49 => m,
        50..=99 => g.rng().rn1(m - 25 + 1, 25),
        100..=499 => g.rng().rn1(m - 50 + 1, 50),
        500..=999 => g.rng().rn1(m - 100 + 1, 100),
        1000..=4999 => g.rng().rn1(m - 500 + 1, 500),
        5000..=9999 => g.rng().rn1(m - 1000 + 1, 1000),
        _ => g.rng().rn1(m - 5000 + 1, 5000),
    };
    n as i64
}

impl Game {
    fn thief_flees(&mut self, id: MonsterId) {
        if !self.teleport_blocked() {
            self.teleport_monster(id);
        }
        if let Some(m) = self.mon_mut(id) {
            m.flee = m.flee.max(FLEE_LONG);
        }
    }

    /// `stealgold()`: a leprechaun takes gold from the floor under the hero
    /// or from the hero's purse, then vanishes.
    pub(crate) fn steal_gold(&mut self, id: MonsterId) {
        let hero = self.w.hero.pos;
        let floor = self.lvl().objects_at(hero).iter().copied().find(|o| self.is_kind(*o, "GOLD_PIECE"));
        let purse = self.w.hero.inventory.iter().copied().find(|o| self.is_kind(*o, "GOLD_PIECE"));
        let qty = |g: &Game, o: Option<ObjectId>| o.and_then(|o| g.obj(o)).map_or(0, |x| x.quantity);
        if let Some(f) = floor.filter(|_| purse.is_none() || qty(self, floor) > qty(self, purse) || self.rng().rn2(5) == 0) {
            self.detach_object(f);
            self.give_monster(f, id);
            let above = self.levitating() || self.flying();
            self.msg(format!("{} quickly snatches some gold from {} your feet!", capitalize(&self.mon_nam(id)), if above { "beneath" } else { "between" }));
            if purse.is_none() || self.rng().rn2(5) == 0 {
                self.thief_flees(id);
            }
        } else if let Some(p) = purse {
            let have = self.hero_gold();
            let take = some_gold(self, have).min(qty(self, Some(p)) as i64).max(1);
            let taken = if (take as i32) < qty(self, Some(p)) { self.split_object(p, take as i32) } else { p };
            self.detach_object(taken);
            self.give_monster(taken, id);
            self.msg("Your purse feels lighter.");
            self.thief_flees(id);
        }
    }

    /// Items a thief can see: everything but gold, and not the cloak over
    /// body armor (`steal()`'s pick loop).
    fn stealable(&self, o: ObjectId) -> bool {
        let eq = &self.w.hero.equipment;
        !(eq.suit.is_some() && eq.cloak == Some(o)) && !self.object_is_class(o, ObjectClass::Coin)
    }

    /// `remove_worn_item()` with its "The nymph takes off your cloak."
    fn thief_removes(&mut self, id: MonsterId, o: ObjectId) {
        let eq = &self.w.hero.equipment;
        let verb = if eq.weapon == Some(o) || eq.swap_weapon == Some(o) || eq.quiver == Some(o) {
            "disarms"
        } else if [eq.left_ring, eq.right_ring, eq.amulet, eq.blindfold].contains(&Some(o)) {
            "removes"
        } else {
            "takes off"
        };
        self.msg(format!("{} {verb} {}.", capitalize(&self.mon_nam(id)), self.your_obj(o)));
        self.w.hero.equipment.unequip(o);
    }

    /// `steal()`: a nymph or monkey takes one item. Returns 1 if the thief
    /// should now flee, 0 if it should stay, -1 if it died.
    pub(crate) fn steal_item(&mut self, id: MonsterId) -> (i32, Option<String>) {
        let Some(m) = self.mon(id).cloned() else { return (0, None) };
        if !m.pos.is_adjacent(self.w.hero.pos) {
            return (0, None);
        }
        let monkey = self.cat.monster(m.kind).has(MonFlag::Animal);
        let name = capitalize(&self.mon_nam(id));
        let items: Vec<ObjectId> = self.w.hero.inventory.iter().copied().filter(|o| !self.object_is_class(*o, ObjectClass::Coin)).collect();
        if items.is_empty() {
            if self.blind() {
                self.msg("Somebody tries to rob you, but finds nothing to steal.");
            } else if self.hero_gold() > 0 {
                self.msg(format!("{name} tries to rob you, but isn't interested in gold."));
            } else {
                self.msg(format!("{name} tries to rob you, but there is nothing to steal!"));
            }
            return (1, None);
        }
        let eq = self.w.hero.equipment.clone();
        let adornment = [eq.left_ring, eq.right_ring].into_iter().flatten().find(|r| self.is_kind(*r, "RIN_ADORNMENT"));
        let mut retried = false;
        let pick = match adornment.filter(|_| !monkey && eq.gloves.is_none()) {
            Some(r) => r,
            None => loop {
                let weight = |g: &Game, o: ObjectId| if g.w.hero.equipment.worn().contains(&o) { 5 } else { 1 };
                let total: i32 = items.iter().filter(|o| self.stealable(**o)).map(|o| weight(self, *o)).sum();
                if total == 0 {
                    self.msg(format!("{name} tries to rob you, but there is nothing to steal!"));
                    return (1, None);
                }
                let mut roll = self.rng().rn2(total);
                let mut chosen = items[0];
                for &o in items.iter().filter(|o| self.stealable(**o)) {
                    roll -= weight(self, o);
                    if roll < 0 {
                        chosen = o;
                        break;
                    }
                }
                if [eq.left_ring, eq.right_ring].contains(&Some(chosen)) && eq.gloves.is_some() {
                    chosen = eq.gloves.expect("gloves");
                }
                if eq.gloves == Some(chosen) && eq.weapon.is_some() {
                    chosen = eq.weapon.expect("weapon");
                } else if eq.suit == Some(chosen) && eq.cloak.is_some() {
                    chosen = eq.cloak.expect("cloak");
                } else if eq.shirt == Some(chosen) {
                    chosen = eq.cloak.or(eq.suit).unwrap_or(chosen);
                }
                let rock_thrower = self.cat.monster(m.kind).has(MonFlag::RockThrow);
                if self.is_kind(chosen, "BOULDER") && !rock_thrower {
                    if !retried {
                        retried = true;
                        continue;
                    }
                    return self.thief_gives_up(id, chosen);
                }
                break chosen;
            },
        };
        if Some(pick) == self.w.flags.theft.map(|t| t.1) {
            return (0, None);
        }
        if monkey {
            let eq = &self.w.hero.equipment;
            let worn = eq.worn().contains(&pick) || eq.weapon == Some(pick);
            let stuck = self.obj(pick).is_some_and(|o| o.buc == Buc::Cursed) && worn && eq.quiver != Some(pick);
            if stuck {
                return self.thief_gives_up(id, pick);
            }
        }
        self.stop_occupation();
        let eq = self.w.hero.equipment.clone();
        let armor = [eq.suit, eq.cloak, eq.shirt, eq.helm, eq.gloves, eq.boots, eq.shield].contains(&Some(pick));
        let accessory = [eq.left_ring, eq.right_ring, eq.amulet, eq.blindfold].contains(&Some(pick));
        let mut named = false;
        if accessory {
            self.thief_removes(id, pick);
        } else if armor {
            let delay = self.otyp(pick).map_or(0, |k| self.cat.object(k).delay);
            if monkey || self.w.helpless > 0 {
                if delay >= 1 && self.rng().rn2(10) != 0 {
                    return self.thief_gives_up(id, pick);
                }
                self.thief_removes(id, pick);
            } else {
                let cursed = self.obj(pick).is_some_and(|o| o.buc == Buc::Cursed);
                let slowly = delay >= 1;
                let what = self.armor_simple_name(pick);
                if self.hero_gender() == Gender::Female {
                    let how = if cursed { "let her take" } else if !slowly { "hand over" } else { "start removing" };
                    self.msg(format!("{name} charms you.  You gladly {how} your {what}."));
                } else {
                    let how = if cursed { "helps you to take" } else if !slowly { "you take" } else { "you start taking" };
                    self.msg(format!("{} seduces you and {how} off your {what}.", capitalize(&self.beautiful(id))));
                }
                named = true;
                self.w.hero.equipment.unequip(pick);
                if slowly {
                    self.make_helpless(delay, "You finish taking off your armor.");
                    self.w.flags.theft = Some((id, pick));
                    return (0, None);
                }
            }
        } else if eq.weapon == Some(pick) || eq.swap_weapon == Some(pick) || eq.quiver == Some(pick) {
            self.thief_removes(id, pick);
        }
        let what = self.your_obj(pick);
        self.detach_object(pick);
        let stolen = self.doname(pick);
        self.give_monster(pick, id);
        self.msg(format!("{} stole {stolen}.", if named { "She".to_string() } else { name }));
        (1, Some(what))
    }

    fn thief_gives_up(&mut self, id: MonsterId, o: ObjectId) -> (i32, Option<String>) {
        let how = ["steal", "snatch", "grab", "take"][self.rng().rn2(4) as usize];
        let armor = self.w.hero.equipment.worn().contains(&o) && self.object_is_class(o, ObjectClass::Armor);
        let what = if armor { format!("your {}", self.armor_simple_name(o)) } else { self.your_obj(o) };
        self.msg(format!("{} tries to {how} {what} but gives up.", capitalize(&self.mon_nam(id))));
        let n = self.w.hero.inventory.len() as i32;
        let flee = self.rng().rn2(n / 5 + 2) == 0;
        (flee as i32, None)
    }

    /// "the beautiful water nymph" (`Adjmonnam()`).
    fn beautiful(&self, id: MonsterId) -> String {
        let n = self.mon_nam(id);
        match n.strip_prefix("the ") {
            Some(rest) => format!("the beautiful {rest}"),
            None => n,
        }
    }

    /// `armor_simple_name()`.
    pub(crate) fn armor_simple_name(&self, o: ObjectId) -> String {
        let eq = &self.w.hero.equipment;
        if eq.cloak == Some(o) {
            return "cloak".into();
        }
        if eq.boots == Some(o) {
            return "boots".into();
        }
        if eq.gloves == Some(o) {
            return "gloves".into();
        }
        if eq.helm == Some(o) {
            return "helmet".into();
        }
        if eq.shield == Some(o) {
            return "shield".into();
        }
        if eq.shirt == Some(o) {
            return "shirt".into();
        }
        if eq.suit == Some(o) {
            return "suit".into();
        }
        self.xname(o)
    }

    /// `stealarm()`: the hero finished taking off the armor a nymph asked
    /// for; she takes it and leaves if she is still there.
    pub(crate) fn finish_armor_theft(&mut self) {
        let Some((id, o)) = self.w.flags.theft.take() else { return };
        let Some(m) = self.mon(id).cloned() else { return };
        let thief = self.cat.monster(m.kind).attacks.iter().any(|a| matches!(a.ad, nethack_content::DamageType::Seduce | nethack_content::DamageType::StealItem));
        if !thief || m.pos.dist2(self.w.hero.pos) > 2 || self.obj(o).is_none_or(|x| x.loc != ObjLoc::Hero) {
            return;
        }
        self.detach_object(o);
        let what = self.doname(o);
        self.give_monster(o, id);
        self.msg(format!("{} steals {what}!", capitalize(&self.mon_nam(id))));
        self.thief_flees(id);
    }

    /// `mhitm_ad_sedu()` against the hero. Returns true if the attack
    /// sequence is over.
    pub(crate) fn seduce_attack(&mut self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id).cloned() else { return true };
        let animal = self.cat.monster(m.kind).has(MonFlag::Animal);
        if !animal && m.cancelled {
            if !self.blind() {
                let female = self.hero_gender() == Gender::Female;
                let n = self.mon_nam(id);
                let plain = n.strip_prefix("the ").map_or(n.clone(), |r| format!("the plain {r}"));
                self.msg(format!(
                    "{} tries to {} you, but you seem {}.",
                    capitalize(&plain),
                    if female { "charm" } else { "seduce" },
                    if female { "unaffected" } else { "uninterested" }
                ));
            }
            if self.rng().rn2(3) != 0 {
                if !self.teleport_blocked() {
                    self.teleport_monster(id);
                }
                return true;
            }
            return false;
        }
        if animal && m.cancelled {
            return false;
        }
        let (result, what) = self.steal_item(id);
        if result == 0 || self.mon(id).is_none() {
            return result != 0;
        }
        if !animal && !self.teleport_blocked() {
            self.teleport_monster(id);
        }
        if animal {
            if let Some(w) = what.filter(|_| self.can_see_monster(id)) {
                self.msg(format!("{} tries to run away with {w}.", capitalize(&self.mon_nam(id))));
            }
        }
        if let Some(mm) = self.mon_mut(id) {
            mm.flee = mm.flee.max(FLEE_LONG);
        }
        true
    }
}
