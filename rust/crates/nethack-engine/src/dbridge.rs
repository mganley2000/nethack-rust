//! Drawbridges (`src/dbridge.c`): opening, closing, and destroying them,
//! and what happens to whoever stands on the span or in the portcullis.
//! Also falling into water or lava when the floor gives way.

use nethack_content::{MonFlag, MonsterClass, Property, Resist};

use crate::command::EndKind;
use crate::event::{Actor, GameEvent};
use crate::game::Game;
use crate::geom::Pos;
use crate::ids::MonsterId;
use crate::naming::capitalize;
use crate::world::{DoorState, Drawbridge, Terrain};

/// Who is on a drawbridge square (`struct entity`).
#[derive(Clone, Copy, PartialEq)]
enum Occupant {
    Hero,
    Mon(MonsterId),
}

impl Game {
    fn occupant(&self, p: Pos) -> Option<Occupant> {
        if self.w.hero.pos == p {
            return Some(Occupant::Hero);
        }
        self.monster_at(p).map(Occupant::Mon)
    }

    fn occ_flag(&self, e: Occupant, f: MonFlag) -> bool {
        match e {
            Occupant::Hero => self.w.hero.polymorph.as_ref().is_some_and(|p| self.cat.monster(p.kind).has(f)),
            Occupant::Mon(id) => self.mon(id).is_some_and(|m| self.cat.monster(m.kind).has(f)),
        }
    }

    fn occ_name(&self, e: Occupant) -> String {
        match e {
            Occupant::Hero => "you".into(),
            Occupant::Mon(id) => self.mon_nam(id),
        }
    }

    /// "You are" / "The jackal is".
    fn occ_phrase(&self, e: Occupant, verb_you: &str, verb_it: &str) -> String {
        match e {
            Occupant::Hero => format!("You {verb_you}"),
            Occupant::Mon(id) => format!("{} {verb_it}", capitalize(&self.mon_nam(id))),
        }
    }

    fn occ_pos(&self, e: Occupant) -> Option<Pos> {
        match e {
            Occupant::Hero => Some(self.w.hero.pos),
            Occupant::Mon(id) => self.mon(id).map(|m| m.pos),
        }
    }

    fn occ_seen(&self, e: Occupant) -> bool {
        match e {
            Occupant::Hero => true,
            Occupant::Mon(id) => self.can_see_monster(id),
        }
    }

    fn occ_phases(&self, e: Occupant) -> bool {
        match e {
            Occupant::Hero => self.hero_has(Property::PassesWalls),
            Occupant::Mon(_) => self.occ_flag(e, MonFlag::WallWalk),
        }
    }

    /// `automiss()`.
    fn automiss(&self, e: Occupant) -> bool {
        self.occ_phases(e) || self.occ_flag(e, MonFlag::Unsolid)
    }

    fn occ_flies(&self, e: Occupant) -> bool {
        match e {
            Occupant::Hero => self.flying(),
            Occupant::Mon(_) => self.occ_flag(e, MonFlag::Fly),
        }
    }

    /// `is_floater()`: eyes and lights hover.
    fn occ_floats(&self, e: Occupant) -> bool {
        match e {
            Occupant::Hero => self.levitating(),
            Occupant::Mon(id) => self.mon(id).is_some_and(|m| matches!(self.cat.monster(m.kind).class, MonsterClass::Eye | MonsterClass::Light)),
        }
    }

    /// `e_survives_at()`.
    fn survives_at(&self, e: Occupant, p: Pos) -> bool {
        if self.occ_flag(e, MonFlag::Unsolid) {
            return true;
        }
        let t = self.lvl().terrain(p);
        if matches!(t, Terrain::Pool | Terrain::Moat | Terrain::Water) {
            return match e {
                Occupant::Hero => self.levitating() || self.flying() || self.hero_has(Property::Swimming) || self.hero_has(Property::MagicalBreathing),
                Occupant::Mon(_) => self.occ_flag(e, MonFlag::Swim) || self.occ_flag(e, MonFlag::Fly) || self.occ_flag(e, MonFlag::Amphibious),
            };
        }
        if t == Terrain::Lava {
            return match e {
                Occupant::Hero => self.levitating() || self.flying(),
                Occupant::Mon(id) => self.occ_flag(e, MonFlag::Fly) || self.mon(id).is_some_and(|m| self.cat.monster(m.kind).resists(Resist::Fire)),
            };
        }
        if t == Terrain::DrawbridgeWall {
            return self.occ_phases(e);
        }
        true
    }

    /// `e_missed()`: does the falling bridge or portcullis miss?
    fn bridge_misses(&mut self, e: Occupant, chunks: bool) -> bool {
        if self.automiss(e) {
            return true;
        }
        let Some(p) = self.occ_pos(e) else { return true };
        let mut misses = if self.occ_flies(e) {
            5
        } else if self.occ_floats(e) {
            3
        } else if chunks && self.lvl().terrain(p).is_liquid() {
            2
        } else {
            0
        };
        if self.lvl().terrain(p) == Terrain::DrawbridgeWall {
            misses -= 3;
        }
        misses >= self.rng().rnd(8)
    }

    /// `e_jumps()`.
    fn bridge_jump(&mut self, e: Occupant) -> bool {
        let mut chance = 4;
        match e {
            Occupant::Hero => {
                if self.hero_has(Property::Fumbling) {
                    return false;
                }
                if self.hero_has(Property::Confusion) {
                    chance -= 2;
                }
                if self.hero_has(Property::Stunned) {
                    chance -= 3;
                }
            }
            Occupant::Mon(id) => {
                let Some(m) = self.mon(id) else { return false };
                if !m.can_act() || self.cat.monster(m.kind).speed == 0 {
                    return false;
                }
                if m.confused {
                    chance -= 2;
                }
                if m.stunned {
                    chance -= 3;
                }
            }
        }
        if self.occ_pos(e).is_some_and(|p| self.lvl().terrain(p) == Terrain::DrawbridgeWall) {
            chance -= 2;
        }
        chance >= self.rng().rnd(10)
    }

    /// `e_died()`: crushed, drowned, or burned by a drawbridge.
    fn bridge_kills(&mut self, e: Occupant, killer: &str) {
        match e {
            Occupant::Hero => {
                let p = self.w.hero.pos;
                let t = self.lvl().terrain(p);
                if matches!(t, Terrain::Pool | Terrain::Moat | Terrain::Water | Terrain::Lava) {
                    self.hero_in_liquid();
                } else {
                    self.hero_dies(killer, EndKind::Died);
                }
                if self.is_over() || self.survives_at(e, self.w.hero.pos) {
                    return;
                }
                if let Some(q) = self.free_spot_near(self.w.hero.pos) {
                    self.msg("A strange force teleports you away...");
                    self.teleport_hero_to(q);
                }
            }
            Occupant::Mon(id) => self.kill_without_corpse(id),
        }
    }

    /// `mondead()` without a corpse: drowned, crushed, or burned up.
    pub(crate) fn kill_without_corpse(&mut self, id: MonsterId) {
        if self.monster_life_saved(id) {
            return;
        }
        let Some(pos) = self.mon(id).map(|m| m.pos) else { return };
        self.event(GameEvent::Killed { victim: Actor::Monster(id), pos });
        self.delete_monster(id, true);
    }

    fn teleport_hero_to(&mut self, to: Pos) {
        let from = self.w.hero.pos;
        self.w.hero.pos = to;
        self.ball_follows();
        self.event(GameEvent::HeroMoved { from, to });
        self.update_vision();
    }

    /// `do_entity()`: the bridge comes down or the portcullis falls on
    /// whoever is at `p`.
    fn bridge_hits(&mut self, d: &Drawbridge, p: Pos) {
        let Some(e) = self.occupant(p) else { return };
        let at_portcullis = p == d.wall;
        let seen = self.occ_seen(e);
        if self.automiss(e) && self.survives_at(e, p) {
            if seen {
                let what = if at_portcullis { "portcullis" } else { "drawbridge" };
                self.msg(format!("The {what} passes through {}!", self.occ_name(e)));
            }
            return;
        }
        let mut must_jump = false;
        let mut relocates = false;
        if self.bridge_misses(e, false) {
            if at_portcullis {
                self.msg(format!("The portcullis misses {}!", self.occ_name(e)));
            }
            if self.survives_at(e, p) {
                return;
            }
            if at_portcullis {
                must_jump = true;
            } else {
                relocates = true;
            }
        } else {
            if self.lvl().terrain(p) == Terrain::Drawbridge {
                self.msg(format!("{} crushed underneath the drawbridge.", self.occ_phrase(e, "are", "is")));
                self.bridge_kills(e, "crushed to death underneath a drawbridge");
                return;
            }
            must_jump = true;
        }
        if must_jump {
            if at_portcullis {
                if self.bridge_jump(e) {
                    relocates = true;
                } else {
                    if seen {
                        self.msg(format!("{} crushed by the falling portcullis!", self.occ_phrase(e, "are", "is")));
                    } else {
                        self.msg("You hear a crushing sound.");
                    }
                    self.bridge_kills(e, "killed by a closing drawbridge");
                    return;
                }
            } else {
                relocates = !self.bridge_jump(e);
            }
        }
        let other = if p == d.span { d.wall } else { d.span };
        if relocates && self.occupant(other).is_none() {
            match e {
                Occupant::Hero => self.teleport_hero_to(other),
                Occupant::Mon(id) => self.move_monster(id, other),
            }
        }
        let Some(now) = self.occ_pos(e) else { return };
        if now == d.wall && self.lvl().terrain(now) == Terrain::DrawbridgeWall {
            if seen {
                match e {
                    Occupant::Hero => {
                        self.msg("You tumble towards the closed portcullis!");
                        self.msg(if self.automiss(e) { "You pass through it!" } else { "The drawbridge closes in..." });
                    }
                    Occupant::Mon(_) => self.msg(format!("{} behind the drawbridge.", self.occ_phrase(e, "disappear", "disappears"))),
                }
            }
            if !self.survives_at(e, now) {
                self.bridge_kills(e, "killed by a closing drawbridge");
            }
            return;
        }
        let liquid = self.lvl().terrain(now).is_liquid();
        if liquid && !seen {
            self.msg("You hear a splash.");
        }
        if self.survives_at(e, now) {
            if seen && !self.occ_flies(e) && !self.occ_floats(e) {
                self.msg(format!("{} from the bridge.", self.occ_phrase(e, "fall", "falls")));
            }
            return;
        }
        if liquid && seen && e != Occupant::Hero {
            let what = if self.lvl().terrain(now) == Terrain::Lava { "lava" } else { "moat" };
            self.msg(format!("{} into the {what}.", self.occ_phrase(e, "fall", "falls")));
        }
        self.bridge_kills(e, "fell from a drawbridge");
    }

    fn bridge_seen(&self, d: &Drawbridge) -> bool {
        self.can_see(d.span) || self.can_see(d.wall)
    }

    fn clear_bridge_squares(&mut self, squares: &[Pos], objects: bool) {
        for &p in squares {
            if objects {
                for o in self.lvl().objects_at(p).to_vec() {
                    self.destroy_object(o);
                }
            }
            self.lvl_mut().remove_trap(p);
            self.lvl_mut().engravings.retain(|e| e.pos != p);
        }
    }

    fn set_bridge_terrain(&mut self, p: Pos, t: Terrain) {
        self.lvl_mut().set_terrain(p, t);
        self.event(GameEvent::TerrainChanged { pos: p, terrain: t });
        let key = self.here();
        if self.can_see(p) {
            if let Some(l) = self.level_mut(key) {
                l.memory[p].terrain = Some(t);
            }
        }
    }

    /// `open_drawbridge()`: lower it.
    pub(crate) fn open_drawbridge(&mut self, d: Drawbridge) {
        if self.lvl().terrain(d.span) == Terrain::Drawbridge {
            return;
        }
        if self.bridge_seen(&d) {
            let going = self.w.hero.pos.dist2(d.wall) < self.w.hero.pos.dist2(d.span);
            self.msg(format!("You see a drawbridge {} down!", if going { "going" } else { "coming" }));
        } else {
            self.msg("You hear gears turning and chains rattling.");
        }
        self.set_bridge_terrain(d.span, Terrain::Drawbridge);
        self.set_bridge_terrain(d.wall, Terrain::Door(DoorState::NoDoor));
        self.bridge_hits(&d, d.span);
        self.bridge_hits(&d, d.wall);
        self.clear_bridge_squares(&[d.span], true);
        self.clear_bridge_squares(&[d.wall], false);
        if self.lvl().special.as_deref() == Some("castle") {
            self.w.flags.opened_drawbridge = true;
        }
        self.update_vision();
    }

    /// `close_drawbridge()`: raise it.
    pub(crate) fn close_drawbridge(&mut self, d: Drawbridge) {
        if self.lvl().terrain(d.span) != Terrain::Drawbridge {
            return;
        }
        if self.bridge_seen(&d) {
            let h = self.w.hero.pos;
            let coming = h.x == d.span.x || h.y == d.span.y || h.dist2(d.wall) < h.dist2(d.span);
            self.msg(format!("You see a drawbridge {} up!", if coming { "coming" } else { "going" }));
        } else {
            self.msg("You hear chains rattling and gears turning.");
        }
        self.set_bridge_terrain(d.span, d.under);
        self.set_bridge_terrain(d.wall, Terrain::DrawbridgeWall);
        self.bridge_hits(&d, d.span);
        self.bridge_hits(&d, d.wall);
        if !self.lvl().objects_at(d.span).is_empty() {
            self.msg("You hear smashing and crushing.");
        }
        self.clear_bridge_squares(&[d.span, d.wall], true);
        self.update_vision();
    }

    /// `destroy_drawbridge()`: knocked into the moat by force.
    pub(crate) fn destroy_drawbridge(&mut self, d: Drawbridge) {
        let lowered = self.lvl().terrain(d.span) == Terrain::Drawbridge;
        let lava = d.under == Terrain::Lava;
        let liquid = if lava { "lava" } else { "moat" };
        if d.under == Terrain::Ice {
            if self.can_see(d.span) || self.w.hero.pos == d.span {
                self.msg("The drawbridge disintegrates!");
            } else {
                self.msg("You hear a loud *CRASH*!");
            }
        } else if !lowered {
            if self.can_see(d.wall) || self.w.hero.pos == d.wall {
                self.msg(format!("The portcullis of the drawbridge falls into the {liquid}!"));
            } else {
                self.msg("You hear a loud *SPLASH*!");
            }
        } else if self.can_see(d.span) || self.w.hero.pos == d.span {
            self.msg(format!("The drawbridge collapses into the {liquid}!"));
        } else {
            self.msg("You hear a loud *SPLASH*!");
        }
        self.set_bridge_terrain(d.span, d.under);
        self.set_bridge_terrain(d.wall, Terrain::Door(DoorState::NoDoor));
        self.lvl_mut().drawbridges.retain(|x| x.span != d.span);
        self.clear_bridge_squares(&[d.span, d.wall], false);
        for m in self.monsters_here() {
            if self.mon(m).is_some_and(|mm| mm.pos.dist2(d.span) < 500) {
                self.wake_monster(m);
            }
        }
        for p in [d.span, d.wall] {
            if let Some(e) = self.occupant(p) {
                if p == d.wall && !self.bridge_misses(e, true) {
                    if self.occ_seen(e) {
                        self.msg(format!("{} crushed by the falling portcullis!", self.occ_phrase(e, "are", "is")));
                    }
                    self.bridge_kills(e, "crushed by a falling portcullis");
                } else if !self.survives_at(e, p) {
                    if self.occ_seen(e) && e != Occupant::Hero {
                        self.msg(format!("{} into the {liquid}.", self.occ_phrase(e, "fall", "falls")));
                    }
                    self.bridge_kills(e, "fell from a drawbridge");
                }
            }
        }
        if self.lvl().special.as_deref() == Some("castle") {
            self.w.flags.opened_drawbridge = true;
            self.w.flags.heard_tune = 3;
        }
        self.update_vision();
    }

    /// `drown()` and `lava_effects()`, simplified: the hero is in water or
    /// lava without a way to stay up. Crawls out if there is room.
    pub(crate) fn hero_in_liquid(&mut self) {
        let p = self.w.hero.pos;
        let t = self.lvl().terrain(p);
        if !t.is_liquid() || self.levitating() || self.flying() {
            return;
        }
        if t == Terrain::Lava {
            if self.hero_has(Property::FireRes) {
                self.msg("You fall into the lava!  This burns!");
                let d = self.rng().d(6, 6);
                self.hurt_hero(d, "molten lava");
            } else {
                self.msg("You fall into the lava!");
                self.msg("You burn to a crisp...");
                self.hero_dies("burned by molten lava", EndKind::Died);
            }
        } else {
            let swims = self.hero_has(Property::Swimming) || self.hero_has(Property::MagicalBreathing);
            self.msg(format!("You fall into the water{}", if swims { "." } else { "!" }));
            if swims {
                return;
            }
            self.msg("You sink like a rock.");
        }
        if self.is_over() {
            return;
        }
        let out = p.neighbors().find(|q| {
            let lvl = self.lvl();
            q.is_ok() && lvl.terrain(*q).is_walkable() && !lvl.terrain(*q).is_liquid() && lvl.monster_at(*q).is_none()
        });
        match out {
            Some(q) => {
                self.msg("You try to crawl out of the water.");
                self.msg("Pheew!  That was close.");
                self.teleport_hero_to(q);
            }
            None if t != Terrain::Lava => {
                self.msg("You drown.");
                self.hero_dies("drowned", EndKind::Died);
            }
            None => {}
        }
    }

    /// `minliquid()`, simplified: a monster now in water or lava drowns or
    /// burns unless it can live there.
    pub(crate) fn monster_in_liquid(&mut self, id: MonsterId) {
        let Some(m) = self.mon(id).cloned() else { return };
        let t = self.lvl().terrain(m.pos);
        if !t.is_liquid() || self.survives_at(Occupant::Mon(id), m.pos) {
            return;
        }
        if self.can_see_monster(id) {
            let what = if t == Terrain::Lava { "burns to a crisp" } else { "drowns" };
            self.msg(format!("{} {what}.", capitalize(&self.mon_nam(id))));
        }
        self.kill_without_corpse(id);
    }
}
