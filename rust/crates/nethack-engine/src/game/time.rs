//! The movement-point clock from `moveloop()` in `src/allmain.c`.

use nethack_content::Property;

use super::{Game, OccupationKind, NORMAL_SPEED};
use crate::entity::SpeedMod;

impl Game {
    /// The hero used a move; let monsters act until the hero may act again.
    pub(crate) fn end_hero_action(&mut self) {
        self.w.hero.movement -= NORMAL_SPEED;
        self.run_until_hero_ready();
    }

    pub(crate) fn run_until_hero_ready(&mut self) {
        let mut guard = 0;
        loop {
            guard += 1;
            if self.is_over() || guard > 100_000 {
                return;
            }
            let monsters_left = self.movemon();
            if self.is_over() {
                return;
            }
            if self.w.hero.movement >= NORMAL_SPEED {
                if self.w.helpless > 0 {
                    self.w.helpless -= 1;
                    self.w.hero.movement -= NORMAL_SPEED;
                    if self.w.helpless == 0 {
                        let m = self.w.helpless_end_message.take().unwrap_or_else(|| "You can move again.".into());
                        self.msg(m);
                        self.finish_armor_theft();
                    }
                    continue;
                }
                if self.w.occupation.is_some() {
                    if self.interrupted {
                        self.stop_occupation();
                        return;
                    }
                    self.continue_occupation();
                    self.w.hero.movement -= NORMAL_SPEED;
                    if let Some((_, crate::asks::PendingEffect::ContinueEating { resume, .. })) = self.deferred.as_mut() {
                        *resume = true;
                    }
                    if self.deferred.is_some() {
                        return;
                    }
                    continue;
                }
                self.update_vision();
                return;
            }
            if !monsters_left {
                self.new_turn();
                if self.deferred.is_some() {
                    return;
                }
            }
        }
    }

    /// One pass over monsters that have a move (`movemon()`). Returns true if
    /// any monster can still move afterwards.
    fn movemon(&mut self) -> bool {
        let mut any_left = false;
        for id in self.monsters_here() {
            let Some(m) = self.mon(id) else { continue };
            if m.movement < NORMAL_SPEED {
                continue;
            }
            if let Some(m) = self.mon_mut(id) {
                m.movement -= NORMAL_SPEED;
            }
            self.monster_turn(id);
            if self.is_over() {
                return false;
            }
            if self.mon(id).is_some_and(|m| m.movement >= NORMAL_SPEED) {
                any_left = true;
            }
        }
        any_left
    }

    /// `mcalcmove()`: speed with random rounding to whole moves.
    pub(crate) fn monster_move_amount(&mut self, id: crate::ids::MonsterId) -> i32 {
        let Some(m) = self.mon(id) else { return 0 };
        let mut mmove = self.cat.monster(m.kind).speed;
        match m.speed_mod {
            SpeedMod::Slow => mmove = (2 * mmove + 1) / 3,
            SpeedMod::Fast => mmove = (4 * mmove + 2) / 3,
            SpeedMod::Normal => {}
        }
        let adj = mmove % NORMAL_SPEED;
        mmove -= adj;
        if self.rng().rn2(NORMAL_SPEED) < adj {
            mmove += NORMAL_SPEED;
        }
        mmove
    }

    /// `u_calc_moveamt()`.
    fn hero_move_amount(&mut self) -> i32 {
        let mut amt = match &self.w.hero.polymorph {
            Some(f) => self.cat.monster(f.kind).speed,
            None => NORMAL_SPEED,
        };
        if self.w.hero.polymorph.is_none() {
            if self.very_fast() {
                if self.rng().rn2(3) != 0 {
                    amt += NORMAL_SPEED;
                }
            } else if self.hero_has(Property::Fast) && self.rng().rn2(3) == 0 {
                amt += NORMAL_SPEED;
            }
        }
        amt -= match self.encumbrance() {
            0 => 0,
            1 => amt / 4,
            2 => amt / 2,
            3 => amt * 3 / 4,
            _ => amt * 7 / 8,
        };
        amt
    }

    fn new_turn(&mut self) {
        self.w.turn += 1;
        for id in self.monsters_here() {
            let add = self.monster_move_amount(id);
            if let Some(m) = self.mon_mut(id) {
                m.movement += add;
            }
        }
        let add = self.hero_move_amount();
        self.w.hero.movement += add;
        self.once_per_turn();
    }

    /// Upkeep done once per game turn.
    fn once_per_turn(&mut self) {
        self.gas_cloud_tick();
        if self.is_over() {
            return;
        }
        self.run_level_timers();
        if self.is_over() {
            return;
        }
        self.endgame_tick();
        if self.is_over() {
            return;
        }
        self.vault_tick();
        self.maybe_spawn_random_monster();
        self.monster_upkeep();
        self.hero_regeneration();
        self.hunger_tick();
        if self.is_over() {
            return;
        }
        self.timeout_tick();
        if self.is_over() {
            return;
        }
        if self.hero_has(Property::Polymorph) && self.rng().rn2(100) == 0 {
            self.polyself();
            if self.is_over() {
                return;
            }
        }
        self.polymorph_tick();
        if self.w.hero.prayer_timeout > 0 {
            self.w.hero.prayer_timeout -= 1;
        }
        self.luck_tick();
        self.burn_tick();
        self.exercise_check();
        for i in 0..self.w.hero.spells.len() {
            if self.w.hero.spells[i].retention > 0 {
                self.w.hero.spells[i].retention -= 1;
            }
        }
        let dex = self.w.hero.attr(nethack_content::Attribute::Dex);
        if self.rng().rn2(40 + dex * 3) == 0 {
            let n = self.rng().rnd(3);
            self.wipe_engraving_here(n);
        }
        self.shop_upkeep();
    }

    fn monster_upkeep(&mut self) {
        let turn = self.w.turn;
        for id in self.monsters_here() {
            let regen = self.mon(id).is_some_and(|m| self.cat.monster(m.kind).has(nethack_content::MonFlag::Regen));
            if let Some(m) = self.mon_mut(id) {
                if m.frozen > 0 {
                    m.frozen -= 1;
                }
                if m.flee > 0 {
                    m.flee -= 1;
                }
                if m.blinded > 0 {
                    m.blinded -= 1;
                }
                if m.spec_cooldown > 0 {
                    m.spec_cooldown -= 1;
                }
                if m.hp < m.hpmax && (turn % 20 == 0 || regen) {
                    m.hp += 1;
                }
            }
        }
        self.pet_hunger_tick();
    }

    /// `regen_hp()` and `regen_pw()`.
    fn hero_regeneration(&mut self) {
        let turn = self.w.turn as i64;
        let con = self.w.hero.attr(nethack_content::Attribute::Con);
        let lvl = self.w.hero.xlevel;
        let regen = self.hero_has(Property::Regeneration);
        if let Some(f) = &mut self.w.hero.polymorph {
            if f.hp < f.hpmax && (turn % 20 == 0 || regen) {
                f.hp += 1;
            }
        } else if self.w.hero.hp < self.w.hero.hpmax && (self.encumbrance() < 2 || regen) {
            let mut heal = 0;
            if lvl > 9 && turn % 3 == 0 {
                heal = if con <= 12 { 1 } else { self.rng().rnd(con - 12) };
                heal = heal.min(lvl);
            } else if turn % ((42 / (lvl + 2)) as i64 + 1) == 0 {
                heal = 1;
            }
            if regen {
                heal += 1;
            }
            self.w.hero.hp = (self.w.hero.hp + heal).min(self.w.hero.hpmax);
        }
        if self.w.hero.pw < self.w.hero.pwmax {
            let wizard = self.cat.roles[self.w.hero.role].name == "Wizard";
            let period = ((30 + 8 - lvl) * if wizard { 3 } else { 4 } / 6).max(1) as i64;
            if (self.encumbrance() < 2 && turn % period == 0) || self.hero_has(Property::EnergyRegeneration) {
                let ws = self.w.hero.attr(nethack_content::Attribute::Wis) + self.w.hero.attr(nethack_content::Attribute::Int);
                let gain = self.rng().rn1(ws / 15 + 1, 1);
                self.w.hero.pw = (self.w.hero.pw + gain).min(self.w.hero.pwmax);
            }
        }
    }

    pub(crate) fn stop_occupation(&mut self) {
        if let Some(occ) = self.w.occupation.take() {
            let what = match occ.kind {
                OccupationKind::Eating { food, .. } => {
                    // A bite taken from a stack was split off; put it back.
                    if self.obj(food).is_some_and(|o| o.loc == crate::entity::ObjLoc::Limbo) {
                        self.give_hero(food);
                    }
                    "eating"
                }
                OccupationKind::Digging { .. } => "digging",
                OccupationKind::Searching => "searching",
                OccupationKind::Studying { .. } => "studying",
                OccupationKind::PickingLock { .. } => "picking the lock",
                OccupationKind::Engraving { .. } => "engraving",
                OccupationKind::Wearing { .. } | OccupationKind::TakingOff { .. } => "dressing",
                OccupationKind::OpeningTin { tin, .. } => {
                    if self.obj(tin).is_some_and(|o| o.loc == crate::entity::ObjLoc::Limbo) {
                        self.give_hero(tin);
                    }
                    "opening the tin"
                }
                OccupationKind::Praying { .. } => return,
            };
            self.msg(format!("You stop {what}."));
        }
        self.interrupted = false;
    }

    /// Something threatening happened to the hero.
    pub(crate) fn interrupt(&mut self) {
        if self.praying() {
            return;
        }
        if self.w.occupation.is_some() {
            self.interrupted = true;
        }
    }

    /// Make the hero helpless for `turns` moves (`nomul(-turns)`).
    pub(crate) fn make_helpless(&mut self, turns: i32, end_message: &str) {
        if turns <= 0 {
            return;
        }
        self.w.helpless = self.w.helpless.max(turns);
        self.w.helpless_end_message = Some(end_message.to_string());
        self.w.occupation = None;
    }
}
