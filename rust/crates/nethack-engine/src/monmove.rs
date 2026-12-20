//! Monster turns (`src/monmove.c`, `src/dogmove.c`): waking, approaching
//! or fleeing the hero, attacking, and pets following along.

use nethack_content::{MonFlag, MonsterClass, Property, Size};

use crate::event::GameEvent;
use crate::game::Game;
use crate::geom::Pos;
use crate::ids::MonsterId;
use crate::world::{DoorState, Terrain};

/// What `m_move()` did (`MMOVE_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MoveStatus {
    Nothing,
    Moved,
    Died,
    /// Did something else instead, such as picking up an item.
    Done,
    NoMoves,
}

/// Which way a move should take the monster relative to its goal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Approach {
    Toward,
    Away,
    Random,
    /// Stay between these squared distances from the goal (`appr == -2`).
    Keep { min: i32, max: i32 },
}

impl Game {
    /// Wake from sleep or from waiting for the hero, as noise does.
    pub(crate) fn wake_monster(&mut self, id: MonsterId) {
        if let Some(m) = self.mon_mut(id) {
            m.asleep = false;
            m.waiting = false;
        }
    }

    /// `wakeup()`: woken by being attacked, which also brings it out of
    /// hiding and drops a disguise.
    pub(crate) fn wakeup(&mut self, id: MonsterId) {
        self.wake_monster(id);
        if let Some(m) = self.mon_mut(id) {
            m.hidden = false;
        }
        self.seemimic(id);
    }

    /// `m_canseeu()`: the hero is in the monster's line of sight and not
    /// invisible to it.
    pub(crate) fn m_canseeu(&self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id) else { return false };
        let perceives = self.cat.monster(m.kind).has(MonFlag::SeeInvis);
        (!self.hero_has(Property::Invis) || perceives) && self.clear_line(m.pos, self.w.hero.pos)
    }

    /// `disturb()`: a sleeping monster may notice a nearby hero.
    fn maybe_wake(&mut self, id: MonsterId) {
        let Some(m) = self.mon(id).cloned() else { return };
        let def = self.cat.monster(m.kind).clone();
        let hero = self.w.hero.pos;
        if m.pos.dist2(hero) >= 100 || !self.clear_line(m.pos, hero) {
            return;
        }
        let stealthy = self.hero_has(Property::Stealth) && !(def.id == "ETTIN" && self.rng().rn2(10) != 0);
        let deep_sleeper = matches!(def.class, MonsterClass::Nymph | MonsterClass::Jabberwock | MonsterClass::Leprechaun | MonsterClass::Mimic);
        let light_sleeper = self.hero_has(Property::AggravateMonster) || matches!(def.class, MonsterClass::Dog | MonsterClass::Human);
        if !stealthy && (!deep_sleeper || self.rng().rn2(50) == 0) && (light_sleeper || self.rng().rn2(7) == 0) {
            self.wake_monster(id);
        }
    }

    /// One action for a monster with movement left (`dochug()`).
    pub(crate) fn monster_turn(&mut self, id: MonsterId) {
        if self.hider_turn(id) {
            return;
        }
        let Some(m) = self.mon(id).cloned() else { return };
        if m.waiting {
            if self.m_canseeu(id) || m.hp < m.hpmax {
                if let Some(mm) = self.mon_mut(id) {
                    mm.waiting = false;
                }
            } else {
                return;
            }
        }
        if m.asleep {
            self.maybe_wake(id);
            return;
        }
        if m.frozen > 0 {
            return;
        }
        self.wipe_engraving_at(m.pos, 1, false);
        let hero = self.w.hero.pos;
        let adjacent = m.pos.is_adjacent(hero);
        if m.trapped.is_some() {
            if self.rng().rn2(3) == 0 {
                if let Some(mm) = self.mon_mut(id) {
                    mm.trapped = None;
                }
            } else {
                if adjacent && !m.peaceful && !m.is_tame() {
                    self.monster_attacks_hero(id);
                }
                return;
            }
        }
        if m.is_tame() {
            self.pet_turn(id);
            return;
        }
        if m.is_shopkeeper() && !m.shopkeeper().is_some_and(|s| s.angry) {
            self.shopkeeper_turn(id);
            return;
        }
        if m.peaceful && matches!(m.role, crate::entity::MonsterRole::VaultGuard(_)) {
            self.vault_guard_turn(id);
            return;
        }
        if let crate::entity::MonsterRole::Priest { room, .. } = m.role {
            if self.lvl().rooms.get(room).is_some_and(|r| r.contains(m.pos)) {
                self.priest_turn(id);
                return;
            }
        }
        if m.check_gear {
            if let Some(mm) = self.mon_mut(id) {
                mm.check_gear = false;
            }
            self.m_dowear(id, false);
            if self.mon(id).is_some_and(|mm| mm.frozen > 0) {
                return;
            }
        }
        let def = self.cat.monster(m.kind).clone();
        let hero_visible = !self.hero_has(Property::Invis) || def.has(MonFlag::SeeInvis);
        if !m.peaceful && hero_visible && m.blinded == 0 && self.clear_line(m.pos, hero) {
            if let Some(mm) = self.mon_mut(id) {
                mm.hero_seen_at = Some(hero);
            }
        }
        let mut scared = !m.peaceful && self.scared_by_elbereth(id) && self.rng().rn2(7) != 0;
        if scared {
            let t = if self.rng().rn2(7) != 0 { self.rng().rnd(10) } else { self.rng().rnd(100) };
            if let Some(mm) = self.mon_mut(id) {
                mm.flee = mm.flee.max(t);
            }
        }
        if def.sound == "MS_BRIBE" && m.peaceful && !m.is_tame() && m.pos.is_adjacent(hero) && self.deferred.is_none() && self.demon_talk(id) {
            return;
        }
        if self.is_covetous(id) {
            self.tactics(id);
            if self.mon(id).is_none_or(|x| x.level != self.here()) {
                return;
            }
        }
        if self.monster_uses_items(id) || self.mon(id).is_none() {
            return;
        }
        let Some(m) = self.mon(id).cloned() else { return };
        let dist2 = m.pos.dist2(hero);
        let inrange = dist2 <= 64;
        if !m.peaceful && inrange && dist2 <= 8 && def.attack(nethack_content::AttackType::Weapon).is_some() && m.weapon_check == crate::monitems::WeaponCheck::NeedWeapon {
            let wields_pick = m.wielded.is_some_and(|w| self.is_kind(w, "PICK_AXE") || self.is_kind(w, "DWARVISH_MATTOCK"));
            if !(scared && wields_pick) {
                if let Some(mm) = self.mon_mut(id) {
                    mm.weapon_check = crate::monitems::WeaponCheck::NeedHth;
                }
                if self.mon_wield_item(id) {
                    return;
                }
            }
        }
        let mut nearby = m.pos.is_adjacent(hero);
        let mut status = MoveStatus::Nothing;
        let wanders = (m.invisible && self.rng().rn2(3) == 0) || (m.blinded > 0 && self.rng().rn2(4) == 0) || (def.has(MonFlag::Wander) && self.rng().rn2(4) == 0);
        if !nearby || m.flee > 0 || scared || m.confused || m.stunned || m.peaceful || wanders {
            if m.spec_cooldown == 0 && dist2 <= 49 && !m.peaceful && self.monster_casts_undirected(id) {
                status = MoveStatus::Done;
            } else {
                status = self.m_move(id);
            }
            let Some(after) = self.mon(id).cloned() else { return };
            if after.level != self.here() {
                return;
            }
            nearby = after.pos.is_adjacent(self.w.hero.pos);
            scared = scared && self.scared_by_elbereth(id);
            if status == MoveStatus::Moved {
                let ranged = self.ranged_attack_available(id) || def.attack(nethack_content::AttackType::Weapon).is_some();
                if nearby || !ranged {
                    return;
                }
            }
        }
        let panic = status == MoveStatus::NoMoves && scared;
        let Some(m) = self.mon(id).cloned() else { return };
        let inrange = m.pos.dist2(self.w.hero.pos) <= 64;
        if status != MoveStatus::Done && !m.peaceful && ((inrange && !scared) || panic) {
            if nearby {
                self.monster_attacks_hero(id);
            } else {
                self.monster_ranged_attack(id);
            }
        }
        let Some(m) = self.mon(id).cloned() else { return };
        let cusser = self.cat.monster(m.kind).sound == "MS_CUSS";
        if cusser && !m.peaceful && !m.invisible && m.pos.dist2(self.w.hero.pos) <= 64 && self.clear_line(m.pos, self.w.hero.pos) && self.rng().rn2(5) == 0 {
            self.cuss(id);
        }
    }

    /// `ranged_attk_available()`: breath, spit, gaze, or a ray spell.
    pub(crate) fn ranged_attack_available(&self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id) else { return false };
        self.cat.monster(m.kind).attacks.iter().any(|a| {
            matches!(a.at, nethack_content::AttackType::Breath | nethack_content::AttackType::Spit | nethack_content::AttackType::Gaze)
                || (a.at == nethack_content::AttackType::Magic && !matches!(a.ad, nethack_content::DamageType::MageSpell | nethack_content::DamageType::ClericSpell))
        })
    }

    /// The ranged half of `mattacku()`: attack items, missiles, ray spells,
    /// then breath, spit, and gaze.
    fn monster_ranged_attack(&mut self, id: MonsterId) {
        if self.hero_out_of_reach_underwater(id) {
            return;
        }
        if self.monster_attacks_with_item(id) {
            return;
        }
        let Some(m) = self.mon(id).cloned() else { return };
        let attacks = self.cat.monster(m.kind).attacks.clone();
        for a in &attacks {
            if self.is_over() || self.mon(id).is_none() {
                return;
            }
            match a.at {
                nethack_content::AttackType::Weapon => {
                    self.monster_throws(id);
                }
                nethack_content::AttackType::Magic => {
                    self.buzzmu(id, a);
                }
                _ => {}
            }
        }
        if self.mon(id).is_some() && !self.is_over() {
            self.monster_ranged(id);
        }
    }

    /// `m_move()` for ordinary hostile and peaceful monsters: approach,
    /// flee, keep a ranged distance, or go after wanted items.
    fn m_move(&mut self, id: MonsterId) -> MoveStatus {
        let Some(m) = self.mon(id).cloned() else { return MoveStatus::Died };
        if self.hides_under(m.kind) && self.can_hide_under_pile(m.pos) && self.rng().rn2(10) != 0 {
            return MoveStatus::Nothing;
        }
        let status = self.m_move_step(id);
        if matches!(status, MoveStatus::Moved | MoveStatus::Done) {
            self.hide_after_move(id);
        }
        status
    }

    fn m_move_step(&mut self, id: MonsterId) -> MoveStatus {
        let Some(m) = self.mon(id).cloned() else { return MoveStatus::Died };
        let def = self.cat.monster(m.kind).clone();
        let hero = self.w.hero.pos;
        let mut goal = m.hero_seen_at;
        let mut how = match goal {
            _ if m.confused || m.stunned || m.peaceful => Approach::Random,
            Some(_) if m.flee > 0 => Approach::Away,
            Some(_) => Approach::Toward,
            None => Approach::Random,
        };
        if let (Approach::Toward, Some(g)) = (how, goal) {
            how = self.balks_at_approaching(id, g).unwrap_or(how);
        }
        if !m.peaceful || self.rng().rn2(10) == 0 {
            let in_line = self.m_lined_up(id).is_some() && m.pos.dist(hero) <= self.str_score() / 2 + 1;
            if how != Approach::Toward || !in_line {
                if let Some(item) = self.item_goal(id) {
                    if item == m.pos {
                        return if self.monster_picks_up(id) { MoveStatus::Done } else { MoveStatus::Nothing };
                    }
                    goal = Some(item);
                    how = Approach::Toward;
                }
            }
        }
        let from = m.pos;
        let can_move = from.neighbors().any(|p| self.monster_can_enter(id, from, p));
        if !can_move {
            let unicorn = matches!(def.id.as_str(), "WHITE_UNICORN" | "GRAY_UNICORN" | "BLACK_UNICORN");
            if !unicorn && self.monster_escapes_if_cornered(id) {
                return MoveStatus::Done;
            }
            return MoveStatus::NoMoves;
        }
        let moved = self.step_monster(id, goal, how);
        let Some(after) = self.mon(id).cloned() else { return MoveStatus::Died };
        if let Some(mm) = self.mon_mut(id) {
            if mm.hero_seen_at == Some(mm.pos) {
                mm.hero_seen_at = None;
            }
        }
        if !moved {
            return MoveStatus::Nothing;
        }
        if after.level == self.here() && self.monster_picks_up(id) {
            return MoveStatus::Done;
        }
        MoveStatus::Moved
    }

    /// `m_balks_at_approaching()`: a hostile that can see the hero within
    /// 5 squares holds back if it can fight from where it is: launcher
    /// and ammunition, a polearm in reach, a breath or spell ready (or
    /// too hurt to close in); an aklys keeps to its throwing range.
    pub(crate) fn balks_at_approaching(&mut self, id: MonsterId, target: Pos) -> Option<Approach> {
        let m = self.mon(id)?.clone();
        let def = self.cat.monster(m.kind).clone();
        let edist = m.pos.dist2(target);
        let sees = (!self.hero_has(Property::Invis) || def.has(MonFlag::SeeInvis)) && self.clear_line(m.pos, self.w.hero.pos);
        if m.peaceful || edist >= 25 || !sees {
            return None;
        }
        if self.select_rwep(id).is_some_and(|(o, l)| l.is_some_and(|l| l != o)) {
            return Some(Approach::Away);
        }
        let wep = m.wielded.and_then(|w| self.otyp(w)).map(|k| self.cat.object(k).clone());
        let pole = wep.as_ref().is_some_and(|d| matches!(d.skill.as_deref(), Some("P_POLEARMS" | "P_LANCE")) && matches!(d.class, nethack_content::ObjectClass::Weapon | nethack_content::ObjectClass::Tool));
        if pole && edist <= 5 {
            return Some(Approach::Away);
        }
        if wep.as_ref().is_some_and(|d| d.id == "AKLYS") {
            return Some(Approach::Keep { min: 4, max: 16 });
        }
        if self.ranged_attack_available(id) && (m.hp < (m.hpmax + 1) / 3 || m.spec_cooldown == 0) {
            return Some(Approach::Away);
        }
        None
    }

    /// `dog_move()`: eat, fight hostiles next to the pet, else stay near
    /// the hero or walk to food.
    fn pet_turn(&mut self, id: MonsterId) {
        if self.pet_eats_here(id) {
            return;
        }
        let Some(m) = self.mon(id).cloned() else { return };
        let targets: Vec<MonsterId> = m
            .pos
            .neighbors()
            .filter_map(|q| self.monster_at(q))
            .filter(|t| *t != id)
            .filter(|t| self.mon(*t).is_some_and(|tm| !tm.is_tame() && !tm.peaceful && m.mlevel >= tm.mlevel - 2))
            .collect();
        if let Some(&t) = self.rng().choose(&targets) {
            if self.rng().rn2(4) != 0 {
                self.monster_attacks_monster(id, t);
                return;
            }
        }
        let hero = self.w.hero.pos;
        if let Some(food) = self.pet_food_goal(id) {
            self.step_monster(id, Some(food), Approach::Toward);
        } else if m.pos.dist2(hero) > 4 {
            self.step_monster(id, Some(hero), Approach::Toward);
        } else if self.rng().rn2(2) == 0 {
            self.step_monster(id, Some(hero), Approach::Random);
        }
    }

    /// Can monster `id` step from `from` onto `to` (`mfndpos()`)?
    pub(crate) fn monster_can_enter(&self, id: MonsterId, from: Pos, to: Pos) -> bool {
        let Some(m) = self.mon(id) else { return false };
        if !to.is_ok() || to == self.w.hero.pos || self.monster_at(to).is_some() || self.boulder_at(to).is_some() {
            return false;
        }
        let lvl = self.lvl();
        let def = self.cat.monster(m.kind);
        let diagonal = from.x != to.x && from.y != to.y;
        let doorway = |p: Pos| matches!(lvl.terrain(p), Terrain::Door(s) if s.has_door());
        if diagonal && (doorway(from) || doorway(to)) && !def.has(MonFlag::WallWalk) {
            return false;
        }
        if !m.is_tame() && !m.is_shopkeeper() && self.shop_forbids_entry(id, to) {
            return false;
        }
        match lvl.terrain(to) {
            Terrain::Door(DoorState::Closed) => {
                def.has(MonFlag::Amorphous) || def.has(MonFlag::WallWalk) || (!def.has(MonFlag::NoHands) && def.size > Size::Tiny)
            }
            Terrain::Door(DoorState::Locked) => def.has(MonFlag::Amorphous) || def.has(MonFlag::WallWalk),
            _ => self.can_monster_occupy(m.kind, to),
        }
    }

    /// `m_move()`: take one step chosen by `how`. Returns whether it moved.
    pub(crate) fn step_monster(&mut self, id: MonsterId, goal: Option<Pos>, how: Approach) -> bool {
        let Some(from) = self.mon(id).map(|m| m.pos) else { return false };
        let options: Vec<Pos> = from.neighbors().filter(|p| self.monster_can_enter(id, from, *p)).collect();
        if options.is_empty() {
            return false;
        }
        let to = match (how, goal) {
            (Approach::Random, _) | (_, None) => *self.rng().choose(&options).expect("options"),
            (Approach::Keep { min, max }, Some(g)) => {
                // `m_move()`'s choice for `appr == -2`: the first square,
                // replaced by any that backs off when too close or closes
                // in when too far.
                let mut best = options[0];
                let mut bdist = best.dist2(g);
                for &p in &options[1..] {
                    let nd = p.dist2(g);
                    let nearer = nd < bdist;
                    if (nd <= min && !nearer) || (nd >= max && nearer) {
                        best = p;
                        bdist = nd;
                    }
                }
                best
            }
            (Approach::Toward, Some(g)) | (Approach::Away, Some(g)) => {
                let score = |p: &Pos| if how == Approach::Toward { p.dist2(g) } else { -p.dist2(g) };
                let best = options.iter().map(score).min().expect("options");
                let here = if how == Approach::Toward { from.dist2(g) } else { -from.dist2(g) };
                if best >= here && how == Approach::Away {
                    return false;
                }
                let picks: Vec<Pos> = options.iter().copied().filter(|p| score(p) == best).collect();
                *self.rng().choose(&picks).expect("picks")
            }
        };
        if let Terrain::Door(DoorState::Closed) = self.lvl().terrain(to) {
            let flows = self.mon(id).is_some_and(|m| {
                let d = self.cat.monster(m.kind);
                d.has(MonFlag::Amorphous) || d.has(MonFlag::WallWalk)
            });
            if !flows {
                let t = Terrain::Door(DoorState::Open);
                self.lvl_mut().set_terrain(to, t);
                self.event(GameEvent::TerrainChanged { pos: to, terrain: t });
                if self.can_see(to) {
                    self.msg("You see a door open.");
                }
            }
        }
        let was_seen = self.can_see_monster(id);
        self.move_monster(id, to);
        if was_seen || self.can_see(to) {
            self.event(GameEvent::MonsterMoved { id, from, to });
        }
        if self.lvl().trap_at(to).is_some() {
            self.monster_trap(id);
        }
        true
    }
}
