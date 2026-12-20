//! The three melee paths and what they share: armor class, weapon damage,
//! deaths, and experience (`src/uhitm.c`, `src/mhitu.c`, `src/mhitm.c`,
//! `src/weapon.c`, `src/exper.c`, `src/mon.c`).

mod mcastu;
mod mhitm;
mod mhitu;
mod mthrow;
mod poison;
mod ranged;
mod throw;
mod uhitm;

use nethack_content::{Attack, AttackType, Attribute, DamageType, GenFlag, MonFlag, MonsterClass, MonsterKind, ObjectClass, Size};

use crate::event::{Actor, GameEvent};
use crate::game::Game;
use crate::hero::exp_for_level;
use crate::ids::{MonsterId, ObjectId};
use crate::naming::an;

/// Who gets the credit for a kill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Killer {
    Hero,
    Monster(MonsterId),
    /// Traps, explosions, and the like: nobody gets the credit.
    Trap,
}

impl Game {
    /// `find_mac()`: species AC less worn armor.
    pub(crate) fn monster_ac(&self, id: MonsterId) -> i32 {
        let Some(m) = self.mon(id) else { return 10 };
        let mut ac = self.cat.monster(m.kind).ac;
        for o in &m.worn {
            if let Some(obj) = self.obj(*o) {
                let def = self.cat.object(obj.kind);
                ac -= def.armor_class() + obj.spe;
            }
        }
        ac
    }

    /// `dmgval()`: damage of a weapon (or anything swung) against a target
    /// of `size` and species `target`.
    pub(crate) fn weapon_damage(&mut self, weapon: ObjectId, target: MonsterKind) -> i32 {
        let Some(o) = self.obj(weapon).cloned() else { return 0 };
        let def = self.cat.object(o.kind).clone();
        let tdef = self.cat.monster(target).clone();
        let is_weapon = def.class == ObjectClass::Weapon || def.skill.is_some();
        let sides = if !is_weapon {
            2
        } else if tdef.size >= Size::Large {
            def.large_damage
        } else {
            def.small_damage
        };
        let mut dmg = if sides > 0 { self.rng().rnd(sides) } else { 0 };
        if is_weapon {
            dmg += o.spe;
        }
        if o.buc == crate::entity::Buc::Blessed && (tdef.has(MonFlag::Undead) || tdef.has(MonFlag::Demon)) {
            dmg += self.rng().rnd(4);
        }
        if def.material == nethack_content::Material::Silver && (tdef.has(MonFlag::Demon) || tdef.has(MonFlag::Were)) {
            dmg += self.rng().rnd(20);
        }
        dmg.max(1)
    }

    /// `abon()`: to-hit bonus from strength and dexterity.
    pub(crate) fn hit_bonus_from_stats(&self) -> i32 {
        let h = &self.w.hero;
        let str = h.attr(Attribute::Str);
        let mut sbon = if h.xlevel < 3 { 1 } else { 0 };
        sbon += match str {
            s if s < 6 => -2,
            s if s < 8 => -1,
            s if s < 17 => 0,
            s if s <= 68 => 1,
            s if s < 118 => 2,
            _ => 3,
        };
        match h.attr(Attribute::Dex) {
            d if d < 4 => sbon - 3,
            d if d < 6 => sbon - 2,
            d if d < 8 => sbon - 1,
            d if d < 14 => sbon,
            d => sbon + d - 14,
        }
    }

    /// `dbon()`: damage bonus from strength.
    pub(crate) fn damage_bonus_from_str(&self) -> i32 {
        if self.w.hero.polymorph.is_some() {
            return 0;
        }
        match self.w.hero.attr(Attribute::Str) {
            s if s < 6 => -1,
            s if s < 16 => 0,
            s if s < 18 => 1,
            18 => 2,
            s if s <= 93 => 3,
            s if s <= 108 => 4,
            s if s < 118 => 5,
            _ => 6,
        }
    }

    /// Dice for one attack; zero dice means "monster level plus one".
    pub(crate) fn attack_damage(&mut self, attacker_level: i32, a: &Attack) -> i32 {
        let dice = if a.dice == 0 { attacker_level + 1 } else { a.dice as i32 };
        self.rng().d(dice, a.sides as i32)
    }

    /// `experience()`: points for killing a monster.
    pub(crate) fn experience_for(&self, id: MonsterId) -> i64 {
        let Some(m) = self.mon(id) else { return 0 };
        let def = self.cat.monster(m.kind);
        let lvl = m.mlevel as i64;
        let mut tmp = 1 + lvl * lvl;
        let ac = def.ac as i64;
        if ac < 3 {
            tmp += (7 - ac) * if ac < 0 { 2 } else { 1 };
        }
        tmp += match def.speed {
            s if s >= 18 => 5,
            s if s >= 12 => 3,
            _ => 0,
        };
        for a in &def.attacks {
            tmp += match a.at {
                AttackType::Magic => 10,
                AttackType::Weapon => 5,
                t if (t as u8) > (AttackType::Butt as u8) => 3,
                _ => 0,
            };
            tmp += match a.ad {
                DamageType::DrainLife | DamageType::Stone | DamageType::Slime => 50,
                d if (d as u8) > (DamageType::Phys as u8) && (d as u8) < (DamageType::Blind as u8) => 2 * lvl,
                DamageType::Phys => 0,
                _ => lvl,
            };
            if (a.dice as i64) * (a.sides as i64) > 23 {
                tmp += lvl;
            }
        }
        if def.has(MonFlag::Nasty) {
            tmp += 7 * lvl;
        }
        if lvl > 8 {
            tmp += 50;
        }
        tmp
    }

    /// `more_experienced()` and `pluslvl()`.
    pub(crate) fn gain_experience(&mut self, exp: i64) {
        self.w.hero.exp += exp;
        while self.w.hero.xlevel < 30 && self.w.hero.exp >= exp_for_level(self.w.hero.xlevel) {
            self.level_up();
        }
    }

    fn level_up(&mut self) {
        let role = self.cat.roles[self.w.hero.role].clone();
        let race = self.cat.races[self.w.hero.race].clone();
        let low = self.w.hero.xlevel < role.xlev;
        let roll = |g: &mut Game, fix: i32, rnd: i32| fix + if rnd > 0 { g.rng().rnd(rnd) } else { 0 };
        let (rf, rr, af, ar) = if low {
            (role.hp.low_fix, role.hp.low_rnd, race.hp.low_fix, race.hp.low_rnd)
        } else {
            (role.hp.high_fix, role.hp.high_rnd, race.hp.high_fix, race.hp.high_rnd)
        };
        let con = self.w.hero.attr(Attribute::Con);
        let con_bonus = match con {
            c if c <= 3 => -2,
            c if c <= 6 => -1,
            c if c <= 14 => 0,
            c if c <= 16 => 1,
            17 => 2,
            18 => 3,
            _ => 4,
        };
        let hp = (roll(self, rf, rr) + roll(self, af, ar) + con_bonus).max(1);
        let (ef, er, bf, br) = if low {
            (role.energy.low_fix, role.energy.low_rnd, race.energy.low_fix, race.energy.low_rnd)
        } else {
            (role.energy.high_fix, role.energy.high_rnd, race.energy.high_fix, race.energy.high_rnd)
        };
        let wis = self.w.hero.attr(Attribute::Wis);
        let pw = (roll(self, ef, er) + roll(self, bf, br) + wis / 2 - 3).max(1);
        let h = &mut self.w.hero;
        h.xlevel += 1;
        h.hpmax += hp;
        h.hp += hp;
        h.pwmax += pw;
        h.pw += pw;
        let lvl = h.xlevel;
        self.msg(format!("Welcome to experience level {lvl}."));
        self.add_skill_slots(1);
        self.quest_calls();
    }

    /// `corpse_chance()`.
    fn leaves_corpse(&mut self, kind: MonsterKind) -> bool {
        let def = self.cat.monster(kind).clone();
        if def.generated(GenFlag::NoCorpse) {
            return false;
        }
        let mplayer = self.cat.roles.iter().any(|r| r.monster == def.id);
        if def.size >= Size::Large || def.id == "LIZARD" || self.is_rider(kind) || mplayer {
            return true;
        }
        let odds = 2 + (def.frequency < 2) as i32 + (def.size == Size::Tiny) as i32;
        self.rng().rn2(odds) == 0
    }

    /// A monster's hit points ran out (`xkilled()` / `monkilled()`).
    pub(crate) fn monster_dies(&mut self, id: MonsterId, by: Killer) {
        self.monster_dies_msg(id, by, true);
    }

    /// [`Game::monster_dies`]; without `tell` the hero's kill goes
    /// unannounced (`XKILL_NOMSG`), as after "The poison was deadly...".
    pub(crate) fn monster_dies_msg(&mut self, id: MonsterId, by: Killer, tell: bool) {
        let Some(m) = self.mon(id).cloned() else { return };
        let seen = self.can_see_monster(id);
        let name = self.mon_nam(id);
        if by == Killer::Hero && tell {
            let d = self.cat.monster(m.kind);
            let nonliving = d.has(MonFlag::Undead) || matches!(d.class, MonsterClass::Golem | MonsterClass::Vortex) || d.id == "MANES";
            let verb = if nonliving { "destroy" } else { "kill" };
            let who = match (&m.name, m.is_tame() && seen) {
                (_, false) => name.clone(),
                (Some(n), true) => format!("poor {n}"),
                (None, true) => format!("the poor {}", self.species_name(id)),
            };
            self.msg(format!("You {verb} {who}!"));
        }
        if self.monster_life_saved(id) {
            return;
        }
        match by {
            Killer::Hero => {
                let exp = self.experience_for(id);
                self.w.hero.kills += 1;
                if m.is_tame() {
                    self.w.hero.alignment_record -= 15;
                    self.msg(if self.hero_has(nethack_content::Property::Halluc) {
                        "You hear the studio audience applaud!"
                    } else {
                        "You hear the rumble of distant thunder..."
                    });
                } else if m.peaceful {
                    self.w.hero.alignment_record -= 5;
                    let def = self.cat.monster(m.kind);
                    if def.has(MonFlag::Human) && self.cat.races[self.w.hero.race].noun == "human" {
                        self.w.hero.luck -= 2;
                        self.msg("You murderer!");
                    }
                } else {
                    self.w.hero.alignment_record = (self.w.hero.alignment_record + 1).min(100);
                }
                self.gain_experience(exp);
            }
            Killer::Monster(_) | Killer::Trap if seen && tell => self.msg(format!("{} is killed!", crate::naming::capitalize(&name))),
            Killer::Monster(_) | Killer::Trap => {}
        }
        if let Killer::Monster(k) = by {
            self.pet_grows_from_kill(k, id);
        }
        self.event(GameEvent::Killed { victim: Actor::Monster(id), pos: m.pos });
        self.delete_monster(id, true);
        if matches!(m.role, crate::entity::MonsterRole::QuestNemesis) {
            self.quest_event_nemesis_killed();
        }
        if self.cat.monster(m.kind).id == "WIZARD_OF_YENDOR" {
            self.wizard_gone();
        }
        let (key, pos) = (m.level, m.pos);
        let boom = self.cat.monster(m.kind).attacks.iter().copied().find(|a| a.at == AttackType::Boom);
        if key == self.here() {
            if let Some(a) = boom {
                let def = self.cat.monster(m.kind).clone();
                let by = if by == Killer::Hero { Killer::Hero } else { Killer::Trap };
                self.monster_bursts(&def.name, pos, def.level, &a, by);
            } else if self.leaves_corpse(m.kind) {
                let corpse = self.make_corpse(m.kind, pos);
                let mut traits = self.save_mtraits(&m);
                traits.killed_by_hero |= by == Killer::Hero && m.is_tame();
                let named = m.name.clone().filter(|_| matches!(m.role, crate::entity::MonsterRole::None));
                if let Some(o) = self.obj_mut(corpse) {
                    o.traits = Some(Box::new(traits));
                    if named.is_some() {
                        o.name = named;
                    }
                }
                if self.is_rider(m.kind) {
                    self.start_rider_revival(corpse);
                }
            } else if by == Killer::Hero && self.rng().rn2(6) == 0 {
                if let Some(o) = self.make_random_object(None) {
                    self.place_here(o, pos);
                }
            }
        }
    }

    /// Non-melee damage to a monster (rays, explosions, missiles). Returns
    /// true if it died.
    pub(crate) fn damage_monster(&mut self, id: MonsterId, dmg: i32, by: Killer) -> bool {
        self.wakeup(id);
        if by == Killer::Hero && self.mon(id).is_some_and(|m| m.peaceful && !m.is_tame()) {
            self.anger(id);
        }
        let dead = match self.mon_mut(id) {
            Some(m) => {
                m.hp -= dmg;
                m.hp < 1
            }
            None => return false,
        };
        if dead {
            self.monster_dies(id, by);
        }
        dead
    }

    /// Damage to the hero from any source, ending the game at zero.
    pub(crate) fn hurt_hero(&mut self, dmg: i32, killer: &str) {
        self.hurt_hero_as(dmg, &format!("killed by {killer}"));
    }

    /// [`Game::hurt_hero`] with the whole cause of death ("poisoned by a
    /// dart", "caught herself in her own fireball").
    pub(crate) fn hurt_hero_as(&mut self, dmg: i32, cause: &str) {
        if dmg <= 0 {
            return;
        }
        if self.praying() {
            self.msg("You are unharmed.");
            return;
        }
        self.interrupt();
        if let Some(f) = self.w.hero.polymorph.as_mut() {
            f.hp -= dmg;
            if f.hp < 1 {
                self.rehumanize();
            }
            return;
        }
        self.w.hero.hp -= dmg;
        if self.w.hero.hp < 1 {
            self.hero_dies(cause, crate::command::EndKind::Died);
        }
    }

    /// "a jackal", "Medusa", "an invisible stalker": how a killer is named.
    pub(crate) fn killer_name(&self, id: MonsterId) -> String {
        let Some(m) = self.mon(id) else { return "a monster".into() };
        let def = self.cat.monster(m.kind);
        let species = self.species_name(id);
        if def.has(MonFlag::Pname) || def.generated(GenFlag::Unique) {
            return species;
        }
        if m.invisible {
            return an(&format!("invisible {species}"));
        }
        an(&species)
    }
}
