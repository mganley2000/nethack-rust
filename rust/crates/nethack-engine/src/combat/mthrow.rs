//! Monsters throwing and firing at the hero (`thrwmu()`, `monshoot()`,
//! `monmulti()`, `m_throw()`, `thitu()` in `src/mthrowu.c`).

use nethack_content::{MonFlag, ObjectClass, Property, Size};

use super::Killer;
use crate::entity::Buc;
use crate::event::GameEvent;
use crate::game::Game;
use crate::geom::{Dir, Pos};
use crate::ids::{MonsterId, ObjectId};
use crate::monitems::WeaponCheck;
use crate::naming::{an, capitalize};

/// `MON_POLE_DIST`.
const MON_POLE_DIST: i32 = 5;
/// Aklys range squared (`AKLYS_LIM * AKLYS_LIM`).
const AKLYS_RANGE: i32 = 16;

impl Game {
    fn is_polearm(&self, o: ObjectId) -> bool {
        self.otyp(o).is_some_and(|k| {
            let d = self.cat.object(k);
            d.skill.as_deref() == Some("P_POLEARMS") || d.skill.as_deref() == Some("P_LANCE")
        })
    }

    /// `is_multigen()`: ammunition, darts, and shuriken.
    fn is_multigen(&self, o: ObjectId) -> bool {
        self.otyp(o).is_some_and(|k| {
            let d = self.cat.object(k);
            d.class == ObjectClass::Weapon && (d.ammo || matches!(d.skill.as_deref(), Some("P_DART" | "P_SHURIKEN")))
        })
    }

    /// `thrwmu()`: a ranged weapon attack. Returns true if it used the move.
    pub(crate) fn monster_throws(&mut self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id).cloned() else { return false };
        if m.weapon_check == WeaponCheck::NeedWeapon || m.wielded.is_none() {
            if let Some(mm) = self.mon_mut(id) {
                mm.weapon_check = WeaponCheck::NeedRanged;
            }
            if self.mon_wield_item(id) {
                return true;
            }
        }
        let Some((missile, launcher)) = self.select_rwep(id) else { return false };
        let m = self.mon(id).cloned().expect("thrower");
        let target = m.hero_seen_at.unwrap_or(self.w.hero.pos);
        if self.is_polearm(missile) {
            if m.wielded != Some(missile) {
                return false;
            }
            let rang = m.pos.dist2(target);
            if rang > MON_POLE_DIST || !self.clear_line(m.pos, target) {
                return false;
            }
            if self.can_see_monster(id) {
                let verb = if rang <= 2 { "bashes with" } else { "thrusts" };
                self.msg(format!("{} {verb} {}.", capitalize(&self.mon_nam(id)), an(&self.xname(missile))));
            }
            let kind = self.hero_species();
            let dam = self.weapon_damage(missile, kind).max(1);
            let mut hitv = (3 - self.w.hero.pos.dist(m.pos)).max(-4);
            if self.hero_big() {
                hitv += 1;
            }
            hitv += 8 + self.obj(missile).map_or(0, |x| x.spe);
            let name = self.xname(missile);
            let dam = self.half_physical(dam);
            let killer = format!("{}'s {name}", self.killer_name(id));
            self.thitu(hitv, dam, &an(&name), &killer);
            self.stop_occupation();
            return true;
        }
        let aklys = self.is_kind(missile, "AKLYS");
        if aklys && (m.pos.dist2(target) > AKLYS_RANGE || !self.clear_line(m.pos, target)) {
            return false;
        }
        let Some(dir) = self.m_lined_up(id) else { return false };
        self.monshoot(id, missile, launcher, dir);
        true
    }

    fn hero_big(&self) -> bool {
        self.w.hero.polymorph.as_ref().is_some_and(|f| self.cat.monster(f.kind).size >= Size::Large)
    }

    fn half_physical(&self, dam: i32) -> i32 {
        if self.hero_has(Property::HalfPhdam) {
            (dam + 1) / 2
        } else {
            dam
        }
    }

    /// `monmulti()`.
    fn monmulti(&mut self, id: MonsterId, o: ObjectId, launcher: Option<ObjectId>) -> i32 {
        let Some(m) = self.mon(id).cloned() else { return 1 };
        let d = self.cat.monster(m.kind).clone();
        let Some(x) = self.obj(o).cloned() else { return 1 };
        let od = self.cat.object(x.kind).clone();
        let fired = launcher.is_some_and(|l| l != o);
        let lspe = launcher.and_then(|l| self.obj(l)).map_or(0, |l| l.spe);
        let mut multishot = 1;
        if x.quantity > 1 && (if od.is_ammo() { fired } else { od.class == ObjectClass::Weapon }) && !m.confused {
            if d.has(MonFlag::Prince) {
                multishot += 2;
            } else if d.has(MonFlag::Lord) {
                multishot += 1;
            }
            if od.id == "ELVEN_ARROW" && x.buc != Buc::Cursed {
                multishot += 1;
            }
            let launcher_is = |g: &Game, k: &str| launcher.is_some_and(|l| g.is_kind(l, k));
            if fired && launcher_is(self, "ELVEN_BOW") && launcher.and_then(|l| self.obj(l)).is_some_and(|l| l.buc != Buc::Cursed) {
                multishot += 1;
            }
            if fired && lspe > 1 {
                multishot += (lspe + 1) / 3;
            }
            multishot = self.rng().rnd(multishot);
            multishot += match d.id.as_str() {
                "CAVE_DWELLER" if (od.is_ammo() && od.skill.as_deref() == Some("P_SLING")) || od.skill.as_deref() == Some("P_SPEAR") => 1,
                "MONK" if od.skill.as_deref() == Some("P_SHURIKEN") => 1,
                "RANGER" if od.skill.as_deref() != Some("P_DAGGER") => 1,
                "ROGUE" if od.skill.as_deref() == Some("P_DAGGER") => 1,
                "NINJA" if matches!(od.skill.as_deref(), Some("P_SHURIKEN" | "P_DART")) => 1,
                "NINJA" | "SAMURAI" if od.id == "YA" && launcher_is(self, "YUMI") => 1,
                _ => 0,
            };
            let racial = (d.has(MonFlag::Elf) && od.id == "ELVEN_ARROW" && launcher_is(self, "ELVEN_BOW"))
                || (d.has(MonFlag::Orc) && od.id == "ORCISH_ARROW" && launcher_is(self, "ORCISH_BOW"))
                || (d.has(MonFlag::Gnome) && od.id == "CROSSBOW_BOLT" && launcher_is(self, "CROSSBOW"));
            if racial {
                multishot += 1;
            }
        }
        multishot.min(x.quantity).max(1)
    }

    /// `monshoot()`: a volley at the hero.
    fn monshoot(&mut self, id: MonsterId, o: ObjectId, launcher: Option<ObjectId>, dir: Dir) {
        let Some(m) = self.mon(id).cloned() else { return };
        let target = m.hero_seen_at.unwrap_or(self.w.hero.pos);
        let range = target.dist(m.pos);
        let multishot = self.monmulti(id, o, launcher);
        let fired = launcher.is_some_and(|l| l != o);
        if self.can_see_monster(id) {
            let what = if multishot > 1 { format!("{multishot} {}", crate::naming::plural(&self.xname(o))) } else { an(&self.xname(o)) };
            self.msg(format!("{} {} {what}!", capitalize(&self.mon_nam(id)), if fired { "shoots" } else { "throws" }));
        }
        for _ in 0..multishot {
            if self.mon(id).is_none() || self.obj(o).is_none() || self.is_over() {
                break;
            }
            self.monster_throws_one(id, o, dir, range, launcher.filter(|l| *l != o));
        }
    }

    /// `m_throw()`: one missile from the monster's stack `obj`.
    pub(crate) fn monster_throws_one(&mut self, id: MonsterId, obj: ObjectId, dir: Dir, range: i32, launcher: Option<ObjectId>) {
        let Some(m) = self.mon(id).cloned() else { return };
        let single = if self.obj(obj).is_some_and(|x| x.quantity > 1) { self.split_object(obj, 1) } else { obj };
        let tethered = self.is_kind(single, "AKLYS") && m.wielded == Some(single);
        if single == obj {
            self.detach_object(single);
        }
        let mut dir = Some(dir);
        let slips = self.obj(single).is_some_and(|x| x.buc == Buc::Cursed) && self.rng().rn2(7) == 0;
        if slips {
            if self.can_see_monster(id) {
                if self.otyp(single).is_some_and(|k| self.cat.object(k).is_ammo()) {
                    self.msg(format!("{} misfires!", capitalize(&self.mon_nam(id))));
                } else {
                    self.msg(format!("The {} slips as {} throws it!", self.xname(single), self.mon_nam(id)));
                }
            }
            let (dx, dy) = (self.rng().rn2(3) - 1, self.rng().rn2(3) - 1);
            dir = Dir::from_delta(dx, dy);
        }
        let Some(dir) = dir else {
            self.place_here(single, m.pos);
            return;
        };
        let name = self.xname(single);
        let from = m.pos;
        let mut pos = m.pos;
        let mut hit_something = false;
        for _ in 0..range.max(1) {
            let next = pos.step(dir);
            if !next.is_ok() || !self.lvl().terrain(next).is_clear() || self.lvl().terrain(next) == crate::world::Terrain::IronBars {
                break;
            }
            pos = next;
            if let Some(victim) = self.monster_at(pos).filter(|v| *v != id) {
                self.event(GameEvent::Projectile { from, to: pos, object: name.clone() });
                self.missile_hits_monster(id, single, victim);
                hit_something = true;
                break;
            }
            if pos == self.w.hero.pos {
                self.event(GameEvent::Projectile { from, to: pos, object: name.clone() });
                self.stop_occupation();
                if self.object_is_class(single, ObjectClass::Potion) {
                    self.potion_hits_hero(single, id);
                    return;
                }
                let hit = self.missile_hits_hero(id, single, launcher);
                if hit && tethered {
                    self.aklys_returns(id, single);
                    return;
                }
                if hit {
                    self.drop_missile(single, true, pos);
                    return;
                }
            }
        }
        if !hit_something {
            self.event(GameEvent::Projectile { from, to: pos, object: name });
        }
        if self.obj(single).is_none() {
            return;
        }
        if tethered {
            self.aklys_returns(id, single);
        } else if self.object_is_class(single, ObjectClass::Potion) {
            if self.can_see(pos) {
                self.msg("Crash!");
            }
            self.destroy_object(single);
        } else {
            self.drop_missile(single, false, pos);
        }
    }

    /// `return_from_mtoss()` for a tethered aklys.
    fn aklys_returns(&mut self, id: MonsterId, o: ObjectId) {
        if self.mon(id).is_none() {
            return;
        }
        let impaired = self.mon(id).is_some_and(|m| m.confused || m.stunned || m.blinded > 0);
        if self.rng().rn2(100) != 0 && !impaired {
            if self.can_see_monster(id) {
                self.msg(format!("The {} returns to {}'s hand!", self.xname(o), self.mon_nam(id)));
            }
            let held = self.give_monster_merged(o, id);
            if let Some(m) = self.mon_mut(id) {
                m.wielded = Some(held);
            }
        } else {
            let pos = self.mon(id).map_or(self.w.hero.pos, |m| m.pos);
            self.place_here(o, pos);
        }
    }

    /// `drop_throw()`: what is left lands; pies, eggs, and some missiles
    /// that hit are used up.
    fn drop_missile(&mut self, o: ObjectId, hit: bool, pos: Pos) {
        let k = self.kind_id(o);
        let gone = k == "CREAM_PIE" || (hit && k == "EGG") || (hit && (self.is_multigen(o) || k == "ROCK") && self.rng().rn2(3) != 0);
        if gone {
            self.destroy_object(o);
        } else {
            self.place_here(o, pos);
        }
    }

    /// The default case of `m_throw()` reaching the hero. Returns true on a
    /// hit.
    fn missile_hits_hero(&mut self, id: MonsterId, o: ObjectId, launcher: Option<ObjectId>) -> bool {
        let Some(m) = self.mon(id).cloned() else { return false };
        let k = self.kind_id(o);
        let name = an(&self.xname(o));
        let killer = format!("{} from {}", name, self.killer_name(id));
        if matches!(k.as_str(), "CREAM_PIE" | "EGG") {
            let hit = self.thitu(8, 0, &name, &killer);
            if hit && k == "CREAM_PIE" {
                if !self.blind() {
                    self.msg("Yecch!  You've been creamed.");
                } else {
                    self.msg("There's something sticky all over your face.");
                }
                let t = self.rng().rnd(25);
                self.w.hero.props.add_timeout(Property::Blinded, t);
            }
            if hit && k == "EGG" && !self.hero_has(Property::StoneRes) && self.obj(o).and_then(|x| x.corpse_of).is_some_and(|c| matches!(self.cat.monster(c).id.as_str(), "COCKATRICE" | "CHICKATRICE")) {
                self.w.hero.props.set_timeout(Property::Stoned, 5);
            }
            return hit;
        }
        let kind = self.hero_species();
        let mut dam = self.weapon_damage(o, kind);
        let mut hitv = (3 - self.w.hero.pos.dist(m.pos)).max(-4);
        let d = self.cat.monster(m.kind).clone();
        let bow_ammo = self.otyp(o).is_some_and(|k| self.cat.object(k).ammo && self.cat.object(k).skill.as_deref() == Some("P_BOW"));
        if d.has(MonFlag::Elf) && bow_ammo {
            hitv += 1;
            if launcher.is_some_and(|l| self.is_kind(l, "ELVEN_BOW")) {
                hitv += 1;
            }
            if k == "ELVEN_ARROW" {
                dam += 1;
            }
        }
        if self.hero_big() {
            hitv += 1;
        }
        hitv += 8 + self.obj(o).map_or(0, |x| x.spe);
        let dam = self.half_physical(dam.max(1));
        let hit = self.thitu(hitv, dam, &name, &killer);
        if hit && !self.is_over() && self.is_poisoned(o) {
            let what = self.xname(o);
            let plain = what.strip_prefix("poisoned ").unwrap_or(&what).to_string();
            self.poisoned(&what, nethack_content::Attribute::Str, &plain, 10, true);
        }
        hit
    }

    /// `ohitmon()`: a missile meets a monster in its path.
    fn missile_hits_monster(&mut self, thrower: MonsterId, o: ObjectId, victim: MonsterId) {
        let name = self.xname(o);
        if self.object_is_class(o, ObjectClass::Potion) {
            self.potion_hits_monster(o, victim, Killer::Monster(thrower));
            return;
        }
        let ac = self.monster_ac(victim);
        let tmp = 5 + ac + self.obj(o).map_or(0, |x| x.spe);
        let seen = self.can_see_monster(victim);
        let pos = self.mon(victim).map_or(self.w.hero.pos, |m| m.pos);
        if tmp < self.rng().rnd(20) {
            if seen {
                self.msg(format!("The {name} misses {}.", self.mon_nam(victim)));
            }
            self.drop_missile(o, false, pos);
            return;
        }
        let kind = self.mon(victim).map(|m| m.kind).expect("victim");
        let mut dam = self.weapon_damage(o, kind).max(1);
        if seen {
            self.msg(format!("The {name} hits {}!", self.mon_nam(victim)));
        }
        if self.is_poisoned(o) {
            if self.cat.monster(kind).resists(nethack_content::Resist::Poison) {
                if seen {
                    self.msg(format!("The poison doesn't seem to affect {}.", self.mon_nam(victim)));
                }
            } else if self.rng().rn2(30) != 0 {
                dam += self.rng().rnd(6);
            } else {
                if seen {
                    self.msg("The poison was deadly...");
                }
                dam = self.mon(victim).map_or(dam, |m| m.hp.max(dam));
            }
        }
        self.damage_monster(victim, dam, Killer::Monster(thrower));
        if self.obj(o).is_some() {
            self.drop_missile(o, true, pos);
        }
    }

    /// `thitu()`: does a missile of strength `tlev` hit the hero?
    pub(crate) fn thitu(&mut self, tlev: i32, dam: i32, name: &str, killer: &str) -> bool {
        let ac = self.hero_ac();
        let roll = self.rng().rnd(20);
        if ac + tlev <= roll {
            if self.blind() {
                self.msg("It misses.");
            } else if ac + tlev <= roll - 2 {
                self.msg(format!("{} misses you.", capitalize(name)));
            } else {
                self.msg(format!("You are almost hit by {name}."));
            }
            return false;
        }
        let bang = if dam > 6 { "!" } else { "." };
        if self.blind() {
            self.msg(format!("You are hit{bang}"));
        } else {
            self.msg(format!("You are hit by {name}{bang}"));
        }
        if dam > 0 {
            self.hurt_hero(dam, killer);
        }
        true
    }
}
