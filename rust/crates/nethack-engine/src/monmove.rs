//! Monster turns (`src/monmove.c`, `src/dogmove.c`): waking, approaching
//! or fleeing the hero, attacking, and pets following along.

use nethack_content::{MonFlag, MonsterClass, Property, Size};

use crate::event::GameEvent;
use crate::game::Game;
use crate::geom::Pos;
use crate::ids::MonsterId;
use crate::world::{DoorState, Terrain};

/// Which way a move should take the monster relative to its goal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Approach {
    Toward,
    Away,
    Random,
}

impl Game {
    pub(crate) fn wake_monster(&mut self, id: MonsterId) {
        if let Some(m) = self.mon_mut(id) {
            m.asleep = false;
        }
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
        let Some(m) = self.mon(id).cloned() else { return };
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
        if m.peaceful {
            if self.rng().rn2(3) == 0 {
                self.step_monster(id, None, Approach::Random);
            }
            return;
        }
        let scared = self.scared_by_elbereth(id) && self.rng().rn2(7) != 0;
        if scared {
            let t = self.rng().rnd(10);
            if let Some(mm) = self.mon_mut(id) {
                mm.flee = mm.flee.max(t);
            }
        }
        if adjacent && m.flee == 0 && !scared {
            self.monster_attacks_hero(id);
            return;
        }
        if !adjacent && !scared && self.monster_ranged(id) {
            return;
        }
        let def = self.cat.monster(m.kind);
        let hero_visible = !self.hero_has(Property::Invis) || def.has(MonFlag::SeeInvis);
        if hero_visible && self.clear_line(m.pos, hero) {
            if let Some(mm) = self.mon_mut(id) {
                mm.hero_seen_at = Some(hero);
            }
        }
        let fleeing = scared || self.mon(id).is_some_and(|mm| mm.flee > 0);
        let goal = self.mon(id).and_then(|mm| mm.hero_seen_at);
        let how = match (goal, fleeing) {
            _ if m.confused || m.stunned => Approach::Random,
            (Some(_), true) => Approach::Away,
            (Some(_), false) => Approach::Toward,
            (None, _) => Approach::Random,
        };
        let moved = self.step_monster(id, goal, how);
        if let Some(mm) = self.mon_mut(id) {
            if mm.hero_seen_at == Some(mm.pos) {
                mm.hero_seen_at = None;
            }
        }
        if !moved && adjacent && !scared {
            // Cornered while fleeing: fight back.
            self.monster_attacks_hero(id);
        }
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
