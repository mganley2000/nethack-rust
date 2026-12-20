//! Punishment: the ball and chain (`src/ball.c`, `punish()` and
//! `unpunish()` in `src/read.c`).

use nethack_content::{MonFlag, MonsterClass};
use serde::{Deserialize, Serialize};

use crate::entity::ObjLoc;
use crate::game::Game;
use crate::geom::Pos;
use crate::ids::ObjectId;
use crate::world::{DoorState, Terrain, TrapKind};

/// `WT_IRON_BALL_INCR`.
const BALL_WEIGHT_INCR: i32 = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Punishment {
    pub ball: ObjectId,
    pub chain: ObjectId,
}

impl Game {
    pub(crate) fn punished(&self) -> Option<Punishment> {
        self.w.hero.punished.filter(|p| self.obj(p.ball).is_some() && self.obj(p.chain).is_some())
    }

    fn ball_carried(&self, p: Punishment) -> bool {
        self.obj(p.ball).is_some_and(|o| o.loc == ObjLoc::Hero)
    }

    fn floor_pos(&self, o: ObjectId) -> Option<Pos> {
        match self.obj(o)?.loc {
            ObjLoc::Floor { pos, .. } => Some(pos),
            _ => None,
        }
    }

    /// `punish()`.
    pub(crate) fn punish(&mut self, cursed: bool) {
        self.msg("You are being punished for your misbehavior!");
        if let Some(p) = self.punished() {
            self.msg("Your iron ball gets heavier.");
            if let Some(b) = self.obj_mut(p.ball) {
                b.weight_bonus += BALL_WEIGHT_INCR * (1 + cursed as i32);
            }
            return;
        }
        let here = self.w.hero.pos;
        let formless = self.w.hero.polymorph.as_ref().is_some_and(|f| {
            let d = self.cat.monster(f.kind);
            d.has(MonFlag::Amorphous) || d.has(MonFlag::Unsolid) || d.class == MonsterClass::Vortex
        });
        let ball_kind = self.kind_of("HEAVY_IRON_BALL");
        let ball = self.make_object(ball_kind, true);
        if formless {
            self.msg("A ball and chain appears, then falls away.");
            self.place_here(ball, here);
            return;
        }
        let chain_kind = self.kind_of("IRON_CHAIN");
        let chain = self.make_object(chain_kind, true);
        self.place_here(ball, here);
        self.place_here(chain, here);
        self.w.hero.punished = Some(Punishment { ball, chain });
    }

    /// `unpunish()`: the chain goes; the ball stays as an ordinary object.
    pub(crate) fn unpunish(&mut self) {
        if let Some(p) = self.w.hero.punished.take() {
            self.destroy_object(p.chain);
        }
    }

    /// The chain can't go into rock or closed doors (`IS_CHAIN_ROCK()`).
    fn chain_rock(&self, p: Pos) -> bool {
        let t = self.lvl().terrain(p);
        t.is_solid() || matches!(t, Terrain::Door(DoorState::Closed | DoorState::Locked))
    }

    /// `drag_ball()` before a step to `to`. Returns `None` if the ball
    /// holds the hero back, else whether dragging it costs extra time.
    pub(crate) fn drag_ball(&mut self, to: Pos) -> Option<bool> {
        let Some(p) = self.punished() else { return Some(false) };
        let from = self.w.hero.pos;
        let key = self.here();
        if self.ball_carried(p) {
            self.place_object(p.chain, key, to);
            return Some(false);
        }
        let (Some(ball), Some(chain)) = (self.floor_pos(p.ball), self.floor_pos(p.chain)) else { return Some(false) };
        let between = |c: Pos| c.dist(to) <= 1 && c.dist(ball) <= 1;
        if to.dist(ball) <= 2 {
            let new_chain = if between(chain) && !self.chain_rock(chain) {
                chain
            } else if between(from) && !self.chain_rock(from) {
                from
            } else {
                let mut spots: Vec<Pos> = to.neighbors().filter(|c| between(*c) && !self.chain_rock(*c)).collect();
                spots.sort_by_key(|c| c.dist2(chain));
                match spots.first() {
                    Some(c) => *c,
                    None => return self.really_drag(p, from, to, ball, chain),
                }
            };
            self.place_object(p.chain, key, new_chain);
            return Some(false);
        }
        self.really_drag(p, from, to, ball, chain)
    }

    fn really_drag(&mut self, p: Punishment, from: Pos, to: Pos, _ball: Pos, chain: Pos) -> Option<bool> {
        if self.encumbrance() > 1 {
            let all = if self.w.hero.inventory.is_empty() { "" } else { "carry all that and also " };
            self.msg(format!("You cannot {all}drag the heavy iron ball."));
            return None;
        }
        let trap = self.lvl().trap_at(chain).map(|t| t.kind);
        let pulls_down = self.lvl().terrain(chain).is_liquid()
            || matches!(trap, Some(crate::world::TrapKind::Pit | crate::world::TrapKind::SpikedPit | crate::world::TrapKind::Hole | crate::world::TrapKind::TrapDoor));
        let key = self.here();
        if pulls_down {
            if self.levitating() {
                self.msg("You feel a tug from the iron ball.");
            } else {
                self.msg("You are jerked back by the iron ball!");
                self.place_object(p.ball, key, chain);
                return None;
            }
        }
        let mut new_chain = from;
        if to.dist2(chain) == 4 {
            let mid = Pos::new((to.x + chain.x) / 2, (to.y + chain.y) / 2);
            if !self.chain_rock(mid) {
                new_chain = mid;
            }
        }
        self.place_object(p.ball, key, chain);
        self.place_object(p.chain, key, new_chain);
        Some(true)
    }

    /// The ball the hero is chained to.
    pub(crate) fn is_attached_ball(&self, o: ObjectId) -> bool {
        self.punished().is_some_and(|p| p.ball == o)
    }

    /// `drop_ball()`: a thrown ball landed at `at`, flying along `dir`.
    /// The chain pulls the hero out of any trap and up behind it, or into
    /// the water or pit it fell into.
    pub(crate) fn drop_ball(&mut self, at: Pos, dir: crate::geom::Dir) {
        let Some(p) = self.punished() else { return };
        let hero = self.w.hero.pos;
        if at == hero {
            return;
        }
        if let Some((kind, _)) = self.w.hero.trapped {
            let pull = "The ball pulls you out of the";
            match kind {
                TrapKind::Pit | TrapKind::SpikedPit => self.msg(format!("{pull} pit!")),
                TrapKind::Web => {
                    self.msg(format!("{pull} web!"));
                    self.msg("The web is destroyed!");
                    self.lvl_mut().remove_trap(hero);
                }
                TrapKind::BearTrap => {
                    self.msg(format!("{pull} bear trap!"));
                    let left = self.rng().rn2(3) != 0;
                    let side = if left { "left" } else { "right" };
                    let t = self.rng().rn1(1000, 500);
                    self.wound_legs(if left { crate::hero::LEFT_LEG } else { crate::hero::RIGHT_LEG }, t);
                    self.msg(format!("Your {side} leg is severely damaged."));
                    let d = if self.hero_has(nethack_content::Property::HalfPhdam) { 1 } else { 2 };
                    self.hurt_hero(d, "leg damage from being pulled out of a bear trap");
                }
                _ => {}
            }
            self.w.hero.trapped = None;
            if self.is_over() {
                return;
            }
        }
        let (dx, dy) = dir.delta();
        let sink = !self.levitating()
            && self.monster_at(at).is_none()
            && (matches!(self.lvl().terrain(at), Terrain::Pool | Terrain::Moat | Terrain::Water)
                || self.lvl().trap_at(at).is_some_and(|t| t.kind.is_pit() || t.kind.is_hole()));
        let behind = at.offset(-dx, -dy);
        let to = if sink {
            at
        } else if self.lvl().terrain(behind).is_walkable() && self.monster_at(behind).is_none() {
            behind
        } else {
            hero
        };
        let key = self.here();
        if to != hero {
            self.w.hero.pos = to;
            self.event(crate::event::GameEvent::HeroMoved { from: hero, to });
        }
        self.place_object(p.chain, key, to);
        self.update_vision();
        if to != hero {
            self.after_hero_moved(hero, to);
            if !self.is_over() {
                self.hero_in_liquid();
            }
        }
    }

    /// After teleporting or changing level, the ball and chain come along
    /// (`placebc()`).
    pub(crate) fn ball_follows(&mut self) {
        let Some(p) = self.punished() else { return };
        let key = self.here();
        let here = self.w.hero.pos;
        if !self.ball_carried(p) {
            self.place_object(p.ball, key, here);
        }
        self.place_object(p.chain, key, here);
    }

    /// `drag_down()`: going downstairs while punished.
    pub(crate) fn drag_down(&mut self) -> Vec<ObjectId> {
        let Some(p) = self.punished() else { return Vec::new() };
        let carried = self.ball_carried(p);
        let wielding_ball = self.w.hero.equipment.weapon == Some(p.ball);
        let forward = carried && (wielding_ball || self.w.hero.equipment.weapon.is_none() || self.rng().rn2(3) == 0);
        if carried {
            self.msg("You lose your grip on the iron ball.");
            let here = self.w.hero.pos;
            self.place_here(p.ball, here);
        }
        let half = |g: &Game, d: i32| if g.hero_has(nethack_content::Property::HalfPhdam) { (d + 1) / 2 } else { d };
        let mut dropped = Vec::new();
        if forward {
            if self.rng().rn2(6) != 0 {
                self.msg("The iron ball drags you downstairs!");
                let d = self.rng().rnd(6);
                let d = half(self, d);
                self.hurt_hero(d, "dragged downstairs by an iron ball");
                dropped = self.litter(p);
            }
        } else {
            let mut dragchance = 3;
            if self.rng().rn2(2) != 0 {
                self.msg("The iron ball smacks into you!");
                let d = self.rng().rnd(20);
                let d = half(self, d);
                self.hurt_hero(d, "an iron ball collision");
                dragchance -= 2;
            }
            if dragchance >= self.rng().rnd(6) {
                self.msg("The iron ball drags you downstairs!");
                let d = self.rng().rnd(3);
                let d = half(self, d);
                self.hurt_hero(d, "dragged downstairs by an iron ball");
                dropped = self.litter(p);
            }
        }
        dropped
    }

    /// `litter()`: heavy things slip out of the pack on the way down.
    fn litter(&mut self, p: Punishment) -> Vec<ObjectId> {
        let capacity = self.carry_capacity().max(1);
        let mut dropped = Vec::new();
        for o in self.w.hero.inventory.clone() {
            if o == p.ball || self.w.hero.equipment.worn().contains(&o) {
                continue;
            }
            let w = self.obj_weight(o);
            if self.rng().rnd(capacity) <= w {
                let it = if self.obj(o).is_some_and(|x| x.quantity == 1) { "it" } else { "they" };
                self.msg(format!("You drop {} and {it} fall down the stairs with you.", self.your_obj(o)));
                self.detach_object(o);
                dropped.push(o);
            }
        }
        dropped
    }
}
