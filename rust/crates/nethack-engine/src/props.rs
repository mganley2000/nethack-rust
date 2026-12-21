//! Derived hero state: properties from all sources, AC, encumbrance, and
//! hunger (`src/attrib.c`, `src/do_wear.c`, `src/hack.c`, `src/eat.c`).

use nethack_content::{ArtifactFlag, Attribute, ObjectClass, Property, Resist};

use crate::game::Game;
use crate::hero::HungerState;

impl Game {
    /// Has the property from intrinsics, timeouts, worn items, artifacts,
    /// or a polymorphed form.
    pub(crate) fn hero_has(&self, p: Property) -> bool {
        let h = &self.w.hero;
        if h.has_intrinsic(p) {
            return true;
        }
        for o in h.equipment.worn().into_iter().chain(h.equipment.weapon) {
            if let Some(obj) = self.obj(o) {
                if self.cat.object(obj.kind).property == Some(p) {
                    return true;
                }
            }
        }
        for o in &h.inventory {
            let Some(obj) = self.obj(*o) else { continue };
            if let Some(a) = obj.artifact {
                let art = self.cat.artifact(a);
                let carried = |f: ArtifactFlag| art.carried_flags.contains(&f) || (h.equipment.is_equipped(*o) && art.has(f));
                let grants = match p {
                    Property::Telepat => carried(ArtifactFlag::Esp),
                    Property::Stealth => carried(ArtifactFlag::Stealth),
                    Property::Regeneration => carried(ArtifactFlag::Regen),
                    Property::EnergyRegeneration => carried(ArtifactFlag::EnergyRegen),
                    Property::HalfSpdam => carried(ArtifactFlag::HalfSpellDamage),
                    Property::HalfPhdam => carried(ArtifactFlag::HalfPhysDamage),
                    Property::TeleportControl => carried(ArtifactFlag::TeleportControl),
                    Property::Reflecting => carried(ArtifactFlag::Reflect),
                    Property::HallucRes => carried(ArtifactFlag::HallucRes),
                    Property::Searching => carried(ArtifactFlag::Search),
                    Property::Antimagic => art.carried.is_some_and(|c| c.ad == nethack_content::DamageType::MagicMissile),
                    _ => false,
                };
                if grants {
                    return true;
                }
            }
        }
        if let Some(f) = &h.polymorph {
            let def = self.cat.monster(f.kind);
            let r = match p {
                Property::FireRes => Some(Resist::Fire),
                Property::ColdRes => Some(Resist::Cold),
                Property::SleepRes => Some(Resist::Sleep),
                Property::DisintRes => Some(Resist::Disint),
                Property::ShockRes => Some(Resist::Elec),
                Property::PoisonRes => Some(Resist::Poison),
                Property::AcidRes => Some(Resist::Acid),
                Property::StoneRes => Some(Resist::Stone),
                _ => None,
            };
            if r.is_some_and(|r| def.resists(r)) {
                return true;
            }
            let flag = match p {
                Property::Flying => Some(nethack_content::MonFlag::Fly),
                Property::Swimming => Some(nethack_content::MonFlag::Swim),
                Property::SeeInvis => Some(nethack_content::MonFlag::SeeInvis),
                Property::Regeneration => Some(nethack_content::MonFlag::Regen),
                Property::PassesWalls => Some(nethack_content::MonFlag::WallWalk),
                Property::Infravision => Some(nethack_content::MonFlag::Infravision),
                _ => None,
            };
            if flag.is_some_and(|f| def.has(f)) {
                return true;
            }
        }
        false
    }

    /// Speed boots or a potion/spell of speed (`Very_fast`).
    pub(crate) fn very_fast(&self) -> bool {
        self.w.hero.props.timed(Property::Fast) > 0
            || self.w.hero.equipment.boots.is_some_and(|b| self.is_kind(b, "SPEED_BOOTS"))
    }

    pub(crate) fn blind(&self) -> bool {
        self.hero_has(Property::Blinded)
            || self.w.hero.equipment.blindfold.is_some_and(|b| self.is_kind(b, "BLINDFOLD") || self.is_kind(b, "TOWEL"))
    }

    pub(crate) fn confused(&self) -> bool {
        self.hero_has(Property::Confusion)
    }

    pub(crate) fn stunned(&self) -> bool {
        self.hero_has(Property::Stunned)
    }

    pub(crate) fn levitating(&self) -> bool {
        self.hero_has(Property::Levitation)
    }

    pub(crate) fn flying(&self) -> bool {
        self.hero_has(Property::Flying)
    }

    pub(crate) fn carrying_luckstone(&self) -> bool {
        self.w.hero.inventory.iter().any(|o| self.is_kind(*o, "LUCKSTONE"))
    }

    /// `stone_luck()`: the sign of blessed minus cursed luck-conferring
    /// items (luckstones and luck artifacts), counting uncursed ones as
    /// blessed if `with_uncursed`.
    pub(crate) fn stone_luck(&self, with_uncursed: bool) -> i32 {
        let mut n = 0;
        for &o in &self.w.hero.inventory {
            let Some(x) = self.obj(o) else { continue };
            let confers = self.is_kind(o, "LUCKSTONE") || x.artifact.is_some_and(|a| self.cat.artifact(a).has(ArtifactFlag::Luck));
            if !confers {
                continue;
            }
            n += match x.buc {
                crate::entity::Buc::Cursed => -x.quantity,
                crate::entity::Buc::Blessed => x.quantity,
                crate::entity::Buc::Uncursed if with_uncursed => x.quantity,
                crate::entity::Buc::Uncursed => 0,
            };
        }
        n.signum()
    }

    /// Luck including the luckstone bonus (`Luck`, `set_moreluck()`).
    pub(crate) fn luck(&self) -> i32 {
        let bon = self.stone_luck(true);
        let more = if bon == 0 && !self.carrying_luckstone() {
            0
        } else if bon >= 0 {
            3
        } else {
            -3
        };
        (self.w.hero.luck + more).clamp(-13, 13)
    }

    /// `nh_timeout()`'s luck: drifts back toward zero every 600 turns (300
    /// with the Amulet or an angry god) unless a luckstone holds it.
    pub(crate) fn luck_tick(&mut self) {
        let period = if self.hero_has_amulet() || self.w.hero.god_anger > 0 { 300 } else { 600 };
        let luck = self.w.hero.luck;
        if luck == 0 || self.w.turn % period != 0 {
            return;
        }
        let time_luck = self.stone_luck(false);
        let nostone = !self.carrying_luckstone() && self.stone_luck(true) == 0;
        if luck > 0 && (nostone || time_luck < 0) {
            self.w.hero.luck -= 1;
        } else if luck < 0 && (nostone || time_luck > 0) {
            self.w.hero.luck += 1;
        }
    }

    pub(crate) fn hero_ac(&self) -> i32 {
        let h = &self.w.hero;
        let mut ac = match &h.polymorph {
            Some(f) => self.cat.monster(f.kind).ac,
            None => 10,
        };
        for o in h.equipment.worn() {
            let Some(obj) = self.obj(o) else { continue };
            let def = self.cat.object(obj.kind);
            if def.class == ObjectClass::Armor {
                ac -= def.armor_class() + obj.spe - (obj.eroded as i32).min(def.armor_class());
            } else if def.id == "RIN_PROTECTION" {
                ac -= obj.spe;
            } else if def.id == "AMULET_OF_GUARDING" {
                ac -= 2;
            }
        }
        ac -= h.protection + h.blessed_ac;
        ac
    }

    /// `weight_cap()`.
    pub(crate) fn carry_capacity(&self) -> i32 {
        let h = &self.w.hero;
        let str_val = match h.attr(Attribute::Str) {
            s if s > 18 => 25,
            s => s,
        };
        let mut cap = 25 * (str_val + h.attr(Attribute::Con)) + 50;
        if self.levitating() || self.flying() {
            cap = 1000;
        }
        cap.clamp(1, 1000)
    }

    /// 0 unencumbered .. 5 overloaded (`near_capacity()`).
    pub(crate) fn encumbrance(&self) -> i32 {
        let wt = self.inventory_weight();
        let cap = self.carry_capacity();
        if wt <= cap {
            return 0;
        }
        let excess = wt - cap;
        ((excess * 2 / cap) + 1).min(5)
    }

    pub(crate) fn hunger_state(&self) -> HungerState {
        match self.w.hero.nutrition {
            n if n > 1000 => HungerState::Satiated,
            n if n > 150 => HungerState::NotHungry,
            n if n > 50 => HungerState::Hungry,
            n if n > 0 => HungerState::Weak,
            _ => HungerState::Fainting,
        }
    }

    /// `gethungry()` once per turn, and starvation.
    pub(crate) fn hunger_tick(&mut self) {
        if self.w.hero.polymorph.is_some() && self.w.hero.polymorph.as_ref().is_some_and(|f| self.cat.monster(f.kind).nutrition == 0) {
            return;
        }
        let before = self.hunger_state();
        let mut cost = if self.hero_has(Property::SlowDigestion) { 0 } else { 1 };
        if self.w.turn % 20 == 0 {
            if self.hero_has(Property::Regeneration) {
                cost += 1;
            }
            if self.hero_has(Property::Hunger) {
                cost += 1;
            }
            let rings = [self.w.hero.equipment.left_ring, self.w.hero.equipment.right_ring];
            cost += rings.iter().flatten().count() as i32;
            if self.w.hero.equipment.amulet.is_some() {
                cost += 1;
            }
        }
        self.w.hero.nutrition -= cost;
        let after = self.hunger_state();
        if after != before {
            match after {
                HungerState::Hungry => self.msg("You are beginning to feel hungry."),
                HungerState::Weak => self.msg("You are beginning to feel weak."),
                _ => {}
            }
            self.interrupt();
        }
        let con = self.w.hero.attr(Attribute::Con);
        if self.w.hero.nutrition < -(100 + 10 * con) {
            self.msg("You die from starvation.");
            self.hero_dies_after_message("starvation", crate::command::EndKind::Died);
        } else if self.w.hero.nutrition <= 0 && self.w.helpless == 0 {
            let n = self.w.hero.nutrition;
            if self.rng().rn2(20 - n / 10) >= 19 {
                self.msg("You faint from lack of food.");
                self.make_helpless(10 - n / 10, "You regain consciousness.");
            }
        }
    }
}
