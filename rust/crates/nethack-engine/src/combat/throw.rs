//! Throwing and firing (`src/dothrow.c`).

use nethack_content::{Attribute, ObjectClass, Property, Size};

use super::Killer;
use crate::action::direction_prompt;
use crate::entity::Buc;
use crate::event::GameEvent;
use crate::game::{Act, Game};
use crate::geom::Dir;
use crate::ids::{MonsterId, ObjectId};
use crate::skills::{EXPERT, SKILLED};

/// `BOLT_LIM`.
const BOLT_LIM: i32 = 8;

impl Game {
    /// `t`.
    pub(crate) fn throw(&mut self, item: Option<ObjectId>, dir: Option<Dir>) -> Act {
        let Some(id) = item else {
            return self.ask_item("What do you want to throw?", "throw", |g, id| !g.w.hero.equipment.worn().contains(&id));
        };
        if !self.carried(id) {
            return Act::Free;
        }
        if self.w.hero.equipment.worn().contains(&id) {
            self.msg("You cannot throw something you are wearing.");
            return Act::Free;
        }
        if self.w.hero.equipment.weapon == Some(id) && self.welded(id) {
            self.msg(format!("{} is welded to your hand!", crate::naming::capitalize(&self.your_obj(id))));
            return Act::Free;
        }
        let Some(dir) = dir else { return Act::Ask(direction_prompt("In what direction?")) };
        self.throw_object(id, dir);
        Act::Took
    }

    /// `f`: throw from the quiver.
    pub(crate) fn fire(&mut self, dir: Option<Dir>) -> Act {
        let Some(q) = self.w.hero.equipment.quiver.filter(|q| self.carried(*q)) else {
            self.msg("You have no ammunition readied.");
            return Act::Free;
        };
        let Some(dir) = dir else { return Act::Ask(direction_prompt("In what direction?")) };
        self.throw_object(q, dir);
        Act::Took
    }

    /// The wielded launcher fires this ammunition (`ammo_and_launcher()`).
    fn launched(&self, ammo: ObjectId) -> bool {
        let (Some(a), Some(l)) = (self.otyp(ammo), self.w.hero.equipment.weapon.and_then(|w| self.otyp(w))) else { return false };
        let (a, l) = (self.cat.object(a), self.cat.object(l));
        a.is_ammo() && !l.ammo && a.skill.is_some() && a.skill == l.skill
    }

    fn is_missile(&self, id: ObjectId) -> bool {
        self.otyp(id).is_some_and(|k| {
            let d = self.cat.object(k);
            d.skill.as_deref().is_some_and(|s| matches!(s, "P_DART" | "P_SHURIKEN" | "P_DAGGER" | "P_KNIFE"))
        })
    }

    /// `throw_obj()`: one or more shots from the stack at `id`.
    fn throw_object(&mut self, id: ObjectId, dir: Dir) {
        self.wipe_engraving_here(2);
        let launched = self.launched(id);
        let qty = self.obj(id).map_or(1, |o| o.quantity);
        let mut shots = 1;
        let def = self.cat.object(self.otyp(id).expect("thrown object")).clone();
        let dazed = self.hero_has(Property::Confusion) || self.hero_has(Property::Stunned);
        if qty > 1 && (if def.is_ammo() { launched } else { def.class == ObjectClass::Weapon }) && !dazed {
            shots = self.multishot(&def, launched).min(qty);
        }
        for _ in 0..shots {
            if !self.carried(id) {
                break;
            }
            let shot = if self.obj(id).is_some_and(|o| o.quantity > 1) { self.split_object(id, 1) } else { id };
            if shot == id {
                self.w.hero.equipment.unequip(id);
            }
            self.detach_object(shot);
            self.fly(shot, dir, launched);
            if self.is_over() {
                break;
            }
        }
    }

    /// Volley size (`throw_obj()` multishot): skill, role and race gear.
    fn multishot(&mut self, def: &nethack_content::ObjectDef, launched: bool) -> i32 {
        let role = self.cat.roles[self.w.hero.role].clone();
        let race = self.cat.races[self.w.hero.race].noun.clone();
        let skill = def.skill.clone().unwrap_or_default();
        let launcher = self.w.hero.equipment.weapon;
        let wielding = |g: &Game, kind: &str| launcher.is_some_and(|w| g.is_kind(w, kind));
        let weak = matches!(role.name.as_str(), "Wizard" | "Priest")
            || (role.name == "Healer" && skill != "P_KNIFE")
            || (role.name == "Tourist" && skill != "P_DART")
            || self.hero_has(Property::Fumbling)
            || self.w.hero.attr(Attribute::Dex) <= 6;
        let mut multishot = 1;
        let level = self.w.hero.skills.level(&skill);
        if level == EXPERT {
            multishot += 1;
        }
        if (level == EXPERT || level == SKILLED) && !weak {
            multishot += 1;
        }
        multishot += match role.name.as_str() {
            "Caveman" if (def.is_ammo() && skill == "P_SLING") || skill == "P_SPEAR" => 1,
            "Monk" if skill == "P_SHURIKEN" => 1,
            "Ranger" if skill != "P_DAGGER" => 1,
            "Rogue" if skill == "P_DAGGER" => 1,
            "Samurai" if def.id == "YA" && wielding(self, "YUMI") => 1,
            _ => 0,
        };
        if !weak {
            multishot += match race.as_str() {
                "elf" if def.id == "ELVEN_ARROW" && wielding(self, "ELVEN_BOW") => 1,
                "orc" if def.id == "ORCISH_ARROW" && wielding(self, "ORCISH_BOW") => 1,
                "gnome" if def.is_ammo() && skill == "P_CROSSBOW" => 1,
                _ => 0,
            };
            let quest_launcher = launcher.and_then(|w| self.obj(w)).and_then(|o| o.artifact).is_some_and(|a| self.cat.artifact(a).id == role.quest_artifact);
            if quest_launcher && launched {
                multishot += 1;
            }
        }
        let strength = self.str_score();
        if multishot > 1 && def.is_ammo() && skill == "P_CROSSBOW" && launched && strength < if race == "gnome" { 16 } else { 18 } {
            multishot = self.rng().rnd(multishot);
        }
        self.rng().rnd(multishot)
    }

    /// Range in squares (`throwit()`).
    fn throw_range(&self, obj: ObjectId, launched: bool) -> i32 {
        let def = self.otyp(obj).map(|k| self.cat.object(k).clone()).expect("thrown object");
        if def.id == "BOULDER" {
            return 20;
        }
        let per = if def.id == "HEAVY_IRON_BALL" { 100 } else { 40 };
        let mut range = self.str_score() / 2 - self.obj_weight(obj) / per;
        if self.is_attached_ball(obj) {
            range = if self.w.hero.held_by.is_some() { 1 } else { range.min(5) };
        }
        if def.is_ammo() {
            if launched {
                if self.w.hero.equipment.weapon.is_some_and(|w| self.is_kind(w, "CROSSBOW")) {
                    range = BOLT_LIM;
                } else {
                    range += 1;
                }
            } else if def.class != ObjectClass::Gem {
                range /= 2;
            }
        }
        if self.w.hero.in_water {
            range = 1;
        }
        range.clamp(1, 20)
    }

    fn fly(&mut self, obj: ObjectId, dir: Dir, launched: bool) {
        let ball = self.is_attached_ball(obj);
        let range = self.throw_range(obj, launched);
        let from = self.w.hero.pos;
        let mut land = from;
        let name = self.xname(obj);
        for _ in 0..range {
            let next = land.step(dir);
            if !next.is_ok() || !self.lvl().terrain(next).is_clear() || self.lvl().terrain(next) == crate::world::Terrain::IronBars {
                break;
            }
            land = next;
            if let Some(m) = self.monster_at(land) {
                self.event(GameEvent::Projectile { from, to: land, object: name.clone() });
                if !self.thrown_hits(obj, m, launched) {
                    return;
                }
                if self.obj(obj).is_some() {
                    self.place_here(obj, land);
                    if ball {
                        self.drop_ball(land, dir);
                    } else {
                        self.stack_object(obj);
                    }
                }
                return;
            }
        }
        self.event(GameEvent::Projectile { from, to: land, object: name });
        if self.object_is_class(obj, ObjectClass::Potion) {
            self.msg("Crash!");
            self.destroy_object(obj);
            return;
        }
        self.place_here(obj, land);
        if ball {
            self.drop_ball(land, dir);
        } else {
            self.stack_object(obj);
        }
    }

    /// `thitmonst()`. Returns false if the object was used up.
    fn thrown_hits(&mut self, obj: ObjectId, id: MonsterId, launched: bool) -> bool {
        let Some(m) = self.mon(id).cloned() else { return true };
        let def = self.cat.object(self.otyp(obj).expect("thrown")).clone();
        let mdef = self.cat.monster(m.kind).clone();
        let name = self.mon_nam(id);
        let what = self.xname(obj);
        let mut tmp = -1 + self.luck() + self.monster_ac(id) + self.w.hero.xlevel;
        tmp += match self.w.hero.attr(Attribute::Dex) {
            d if d < 4 => -3,
            d if d < 6 => -2,
            d if d < 8 => -1,
            d if d >= 14 => d - 14,
            _ => 0,
        };
        if mdef.size >= Size::Large {
            tmp += 1;
        } else if mdef.size == Size::Tiny {
            tmp -= 1;
        }
        if m.asleep {
            tmp += 2;
        }
        if m.frozen > 0 {
            tmp += 4;
        }
        let o = self.obj(obj).cloned().expect("thrown");
        let launcher = self.w.hero.equipment.weapon;
        if def.is_ammo() {
            if launched {
                if let Some(l) = launcher.and_then(|w| self.obj(w)) {
                    tmp += l.spe + self.cat.object(l.kind).oc1;
                }
                tmp += self.weapon_hit_bonus(launcher);
            } else {
                tmp -= 4;
            }
        } else if matches!(def.class, ObjectClass::Weapon | ObjectClass::Gem) || def.skill.is_some() {
            tmp += if def.id == "BOOMERANG" {
                4
            } else if self.is_missile(obj) || def.skill.as_deref() == Some("P_SPEAR") || matches!(def.id.as_str(), "WAR_HAMMER" | "AKLYS") {
                2
            } else {
                -2
            };
            tmp += self.weapon_hit_bonus(Some(obj));
        }
        if def.class == ObjectClass::Weapon || def.skill.is_some() {
            tmp += o.spe + def.oc1;
        }
        if self.object_is_class(obj, ObjectClass::Food) && self.tame_with_food(id, obj) {
            return false;
        }
        self.wakeup(id);
        if m.peaceful && !m.is_tame() {
            self.anger(id);
        }
        if self.object_is_class(obj, ObjectClass::Potion) {
            self.msg(format!("The {what} crashes on {name}'s head and breaks into shards."));
            self.destroy_object(obj);
            self.damage_monster(id, 1, Killer::Hero);
            return false;
        }
        if tmp < self.rng().rnd(20) {
            self.msg(format!("The {what} misses {name}."));
            return true;
        }
        let mut dmg = if def.is_ammo() && !launched { self.rng().rnd(2) } else { self.weapon_damage(obj, m.kind) };
        let wep = if launched { launcher } else { Some(obj) };
        if dmg > 1 && !(def.is_ammo() && !launched) {
            if let Some(skill) = self.weapon_skill(wep) {
                dmg += self.weapon_dam_bonus(wep);
                self.use_skill(&skill, 1);
            }
        }
        if !launched || launcher.is_some_and(|w| self.is_kind(w, "SLING")) {
            dmg += self.damage_bonus_from_str();
        }
        let poison = self.is_poisoned(obj).then(|| self.hero_weapon_poison(obj, id, &mut dmg));
        self.msg(format!("The {what} hits {name}{}", if dmg > 6 { "!" } else { "." }));
        let dead = self.damage_monster(id, dmg.max(1), Killer::Hero);
        self.exercise(Attribute::Dex, true);
        if let Some(p) = poison {
            let p = if dead { super::poison::WeaponPoison { wore_off: p.wore_off, ..Default::default() } } else { p };
            self.weapon_poison_messages(p, obj, id);
        }
        if def.ammo && def.skill.as_deref() != Some("P_BOOMERANG") && !def.magic {
            let chance = 3 + o.eroded as i32 - o.spe;
            let mut broken = if chance > 1 { self.rng().rn2(chance) != 0 } else { self.rng().rn2(4) == 0 };
            if o.buc == Buc::Blessed && self.w.rng.rnl(4, self.luck()) == 0 {
                broken = false;
            }
            if broken {
                self.destroy_object(obj);
                return false;
            }
        }
        true
    }
}
