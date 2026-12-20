//! The hero and water (`swim_move_danger()`, `water_turbulence()`, and
//! `pooleffects()` in `src/hack.c`; `drown()`, `emergency_disrobe()`, and
//! `back_on_ground()` in `src/trap.c`; `water_friction()` in
//! `src/mkmaze.c`): wading in on purpose or by accident, swimming under the
//! surface, crawling out, and drowning.

use nethack_content::{MonFlag, Property};

use crate::command::EndKind;
use crate::game::{Act, Game};
use crate::geom::{Dir, Pos};
use crate::ids::ObjectId;
use crate::world::Terrain;

impl Game {
    fn hero_form_has(&self, f: MonFlag) -> bool {
        self.w.hero.polymorph.as_ref().is_some_and(|p| self.cat.monster(p.kind).has(f))
    }

    /// `Amphibious`: magical breathing or an amphibious form.
    pub(crate) fn amphibious(&self) -> bool {
        self.hero_has(Property::MagicalBreathing) || self.hero_form_has(MonFlag::Amphibious)
    }

    /// `Breathless`: magical breathing or a form that doesn't breathe.
    pub(crate) fn breathless(&self) -> bool {
        self.hero_has(Property::MagicalBreathing) || self.hero_form_has(MonFlag::Breathless)
    }

    fn water_walking(&self) -> bool {
        self.hero_has(Property::Wwalking)
    }

    /// `Known_wwalking`: wearing water walking boots the hero knows are.
    fn known_water_walking(&self) -> bool {
        self.w.hero.equipment.boots.is_some_and(|b| self.is_kind(b, "WATER_WALKING_BOOTS") && self.w.discoveries.is_known(&self.cat, self.kind_of("WATER_WALKING_BOOTS")))
    }

    pub(crate) fn is_pool_at(&self, p: Pos) -> bool {
        matches!(self.lvl().terrain(p), Terrain::Pool | Terrain::Moat | Terrain::Water)
    }

    /// `waterbody_name()`.
    pub(crate) fn waterbody_name(&self, p: Pos) -> &'static str {
        let special = self.lvl().special.as_deref().unwrap_or("");
        match self.lvl().terrain(p) {
            Terrain::Lava => "molten lava",
            Terrain::Ice => "ice",
            Terrain::Pool => "pool of water",
            Terrain::Moat if special.starts_with("medusa") => "shallow sea",
            Terrain::Moat if special == "juiblex" => "swamp",
            Terrain::Moat if special == "Sam-strt" => "pond",
            Terrain::Moat => "moat",
            Terrain::Water if special == "water" => "limitless water",
            Terrain::Water => "wall of water",
            _ => "water",
        }
    }

    /// `swim_move_danger()`: stepping into water or lava the hero can see
    /// is refused unless it is done on purpose (`m` prefix). True if the
    /// move is refused.
    pub(crate) fn swim_move_danger(&mut self, to: Pos, on_purpose: bool) -> bool {
        let here = self.lvl().terrain(self.w.hero.pos);
        let there = self.lvl().terrain(to);
        if self.w.hero.in_water && there.is_liquid() && there != Terrain::Lava {
            return false;
        }
        let seen = self.lvl().memory[to].terrain.is_some();
        if there == here || self.stunned() || self.confused() || !seen || !there.is_liquid() {
            return false;
        }
        let wall = there == Terrain::Water;
        let danger = (matches!(there, Terrain::Pool | Terrain::Moat) && !self.known_water_walking()) || there == Terrain::Lava || wall;
        if !danger || on_purpose {
            return false;
        }
        let verb = if self.flying() { "flying" } else if self.levitating() { "floating" } else { "stepping" };
        self.msg(format!("You avoid {verb} into the {}.", self.waterbody_name(to)));
        true
    }

    /// `water_turbulence()`: currents push a hero who is in the water off
    /// course, and a heavy load keeps the hero from climbing out. `Err`
    /// ends the move; `Ok` is the direction actually taken.
    pub(crate) fn water_turbulence(&mut self, dir: Dir) -> Result<Dir, Act> {
        if !self.w.hero.in_water {
            return Ok(dir);
        }
        let Some(dir) = self.water_friction(dir) else { return Err(Act::Took) };
        let to = self.w.hero.pos.step(dir);
        let limit = if self.hero_has(Property::Swimming) { 2 } else { 1 };
        if to.is_ok() && !self.is_pool_at(to) && self.lvl().special.as_deref() != Some("water") && self.encumbrance() > limit {
            self.msg("You are carrying too much to climb out of the water.");
            return Err(Act::Took);
        }
        Ok(dir)
    }

    /// `water_friction()`: `None` if the current cancels the move.
    fn water_friction(&mut self, dir: Dir) -> Option<Dir> {
        if self.hero_has(Property::Swimming) && self.rng().rn2(4) != 0 {
            return Some(dir);
        }
        let (dx, dy) = dir.delta();
        let here = self.w.hero.pos;
        let (mut ndx, mut ndy) = (dx, dy);
        let mut changed = false;
        if dx != 0 && self.rng().rn2(if dy == 0 { 3 } else { 6 }) == 0 {
            loop {
                ndy = self.rng().rn2(3) - 1;
                let p = here.offset(0, ndy);
                if ndy == 0 || (p.is_ok() && self.is_pool_at(p)) {
                    break;
                }
            }
            ndx = 0;
            changed = true;
        } else if dy != 0 && self.rng().rn2(if dx == 0 { 3 } else { 5 }) == 0 {
            loop {
                ndx = self.rng().rn2(3) - 1;
                let p = here.offset(ndx, 0);
                if ndx == 0 || (p.is_ok() && self.is_pool_at(p)) {
                    break;
                }
            }
            ndy = 0;
            changed = true;
        }
        if changed {
            self.msg("Water turbulence affects your movements.");
        }
        Dir::ALL.into_iter().find(|d| d.delta() == (ndx, ndy))
    }

    /// `pooleffects()`: leaving the water, or going into water or lava on
    /// arriving at (`new_spot`) or staying on the hero's square. True if
    /// the hero ended up somewhere else.
    pub(crate) fn pool_effects(&mut self, new_spot: bool, from: Option<Pos>) -> bool {
        let p = self.w.hero.pos;
        if self.w.hero.in_water {
            let mut still = false;
            if !self.is_pool_at(p) {
                if self.lvl().special.as_deref() == Some("water") {
                    self.msg("You pop into an air bubble.");
                } else if self.lvl().terrain(p) == Terrain::Lava {
                    self.msg("You leave the water...");
                } else {
                    self.back_on_ground(false);
                }
            } else if self.lvl().special.as_deref() == Some("water") {
                still = true;
            } else if self.levitating() {
                self.msg("You pop out of the water like a cork!");
            } else if self.flying() {
                self.msg("You fly out of the water.");
            } else if self.water_walking() {
                self.msg("You slowly rise above the surface.");
            } else {
                still = true;
            }
            if !still {
                self.w.hero.in_water = false;
                self.update_vision();
            }
        }
        let t = self.lvl().terrain(p);
        if self.w.hero.held_by.is_some() || self.levitating() || self.flying() || !t.is_liquid() {
            return false;
        }
        if t == Terrain::Lava {
            return self.lava_effects();
        }
        let wall = t == Terrain::Water;
        let swims = self.hero_has(Property::Swimming) || self.amphibious() || self.breathless();
        if (!self.water_walking() || wall) && (new_spot || !self.w.hero.in_water || !swims) {
            return self.drown(from);
        }
        false
    }

    /// `back_on_ground()`.
    fn back_on_ground(&mut self, rescued: bool) {
        let p = self.w.hero.pos;
        let prep = if self.levitating() || self.flying() { "over" } else { "on" };
        let surface = match self.lvl().terrain(p) {
            Terrain::Ice => "on ice".to_string(),
            Terrain::Room | Terrain::Corridor => format!("{prep} solid ground"),
            Terrain::Drawbridge => format!("{prep} a bridge"),
            Terrain::Altar => format!("{prep} an altar"),
            Terrain::Grave => format!("{prep} a headstone"),
            Terrain::Stairs { .. } => format!("{prep} the stairs"),
            Terrain::Lava => format!("{prep} the lava"),
            Terrain::Air => "in the air".to_string(),
            Terrain::Cloud => "in a cloud".to_string(),
            Terrain::Fountain => "in a fountain".to_string(),
            Terrain::Door(_) => "in a doorway".to_string(),
            _ => format!("{prep} solid ground"),
        };
        let lead = if rescued { "You find yourself" } else { "You are back" };
        self.msg(format!("{lead} {surface}."));
    }

    /// `drown()`: the hero is in water. True if the hero got out somewhere
    /// else (crawling out, teleporting, or saved from drowning).
    pub(crate) fn drown(&mut self, from: Option<Pos>) -> bool {
        let p = self.w.hero.pos;
        let wall = self.lvl().terrain(p) == Terrain::Water;
        let swims = self.hero_has(Property::Swimming);
        let survives = self.amphibious() || self.breathless() || swims;
        let wading = self.w.hero.in_water && from.is_some_and(|f| self.is_pool_at(f)) && survives;
        if wading && self.rng().rn2(5) != 0 {
            return false;
        }
        if !self.w.hero.in_water {
            let verb = if wall { "plunge" } else { "fall" };
            self.msg(format!("You {verb} into the {}{}", self.waterbody_name(p), if survives { "." } else { "!" }));
            if !swims && !wall {
                self.msg("You sink like a rock.");
            }
        }
        for o in self.w.hero.inventory.clone() {
            self.water_damage(o, false);
            if self.is_over() {
                return false;
            }
        }
        if self.w.hero.polymorph.as_ref().is_some_and(|f| self.cat.monster(f.kind).id == "IRON_GOLEM") {
            self.msg("You rust!");
            let mut d = self.rng().d(2, 6);
            if self.hero_has(Property::HalfPhdam) {
                d = (d + 1) / 2;
            }
            if let Some(f) = self.w.hero.polymorph.as_mut() {
                if f.hpmax > d {
                    f.hpmax -= d;
                }
            }
            self.hurt_hero(d, "rusting away");
        }
        if wading || self.is_over() {
            return false;
        }
        if survives {
            if self.amphibious() || self.breathless() {
                self.msg("But you aren't drowning.");
                if self.lvl().special.as_deref() != Some("water") {
                    self.msg(if self.hero_has(Property::Halluc) { "Your keel hits the bottom." } else { "You touch bottom." });
                }
            }
            self.w.hero.in_water = true;
            self.update_vision();
            return false;
        }
        let teleports = self.hero_has(Property::Teleport) || self.hero_form_has(MonFlag::Tport);
        let luck = self.luck();
        if teleports && self.w.helpless == 0 && (self.hero_has(Property::TeleportControl) || self.rng().rn2(3) < luck + 2) {
            self.msg("You attempt a teleport spell.");
            if !self.teleport_blocked() {
                self.teleport_hero();
                if !self.is_pool_at(self.w.hero.pos) {
                    return true;
                }
            } else {
                self.msg("The attempted teleport spell fails.");
            }
        }
        let can_move = self.w.helpless == 0 && self.w.hero.polymorph.as_ref().is_none_or(|f| self.cat.monster(f.kind).speed > 0);
        if can_move {
            if let Some(out) = self.crawl_spot() {
                let mut lost = false;
                let ok = self.lvl().special.as_deref() == Some("water") || self.emergency_disrobe(&mut lost);
                self.msg("You try to crawl out of the water.");
                if lost {
                    self.msg("You dump some of your gear to lose weight...");
                }
                if ok {
                    self.msg("Pheew!  That was close.");
                    self.teleport_hero_fixed(out);
                    return true;
                }
                self.msg("But in vain.");
            }
        }
        self.w.hero.in_water = true;
        self.msg("You drown.");
        let what = self.waterbody_name(p);
        let cause = match what {
            "limitless water" => "drowned in limitless water".to_string(),
            "water" => "drowned in deep water".to_string(),
            w => format!("drowned in {}", crate::naming::an(w)),
        };
        self.hero_dies(&cause, EndKind::Died);
        if self.is_over() {
            return true;
        }
        self.w.hero.in_water = false;
        self.teleport_hero_anywhere();
        if self.is_pool_at(self.w.hero.pos) {
            self.msg("You find yourself on top of the water.");
        } else {
            self.back_on_ground(true);
        }
        self.update_vision();
        true
    }

    /// `rnd_nextto_goodpos()` with `crawl_destination()`: a random dry
    /// square next to the hero that can be crawled onto.
    fn crawl_spot(&mut self) -> Option<Pos> {
        let here = self.w.hero.pos;
        let mut dirs: Vec<Dir> = Dir::ALL.to_vec();
        for i in (1..=dirs.len()).rev() {
            let j = self.rng().rn2(i as i32) as usize;
            dirs.swap(j, i - 1);
        }
        let phasing = self.hero_has(Property::PassesWalls);
        dirs.into_iter().map(|d| here.step(d)).find(|&q| {
            let lvl = self.lvl();
            let t = lvl.terrain(q);
            if !q.is_ok() || !t.is_walkable() || t.is_liquid() || lvl.monster_at(q).is_some() || self.boulder_at(q).is_some() {
                return false;
            }
            if q.x == here.x || q.y == here.y || phasing {
                return true;
            }
            if matches!(t, Terrain::Door(s) if s.has_door()) {
                return false;
            }
            let squeeze = lvl.terrain(Pos::new(here.x, q.y)).is_solid() && lvl.terrain(Pos::new(q.x, here.y)).is_solid();
            !(squeeze && self.inventory_weight() > 600)
        })
    }

    /// `emergency_disrobe()`: drop random things (not worn armor and
    /// accessories, nor anything cursed and stuck) until light enough to
    /// crawl. False if that is impossible.
    fn emergency_disrobe(&mut self, lost: &mut bool) -> bool {
        let limit = if self.w.hero.punished.is_some() { 0 } else { 1 };
        while self.encumbrance() > limit {
            let eq = self.w.hero.equipment.clone();
            let droppable: Vec<ObjectId> = self
                .w
                .hero
                .inventory
                .iter()
                .copied()
                .filter(|&o| {
                    let cursed = self.obj(o).is_some_and(|x| x.buc == crate::entity::Buc::Cursed);
                    let fixed = [eq.amulet, eq.left_ring, eq.right_ring, eq.blindfold, eq.suit, eq.cloak, eq.gloves, eq.boots, eq.shirt].contains(&Some(o));
                    let cursed_worn = cursed && (eq.helm == Some(o) || eq.shield == Some(o));
                    let loadstone = cursed && self.is_kind(o, "LOADSTONE");
                    !(fixed || cursed_worn || loadstone || (eq.weapon == Some(o) && self.welded(o)))
                })
                .collect();
            if droppable.is_empty() {
                return false;
            }
            let i = self.rng().rn2(droppable.len() as i32) as usize;
            let o = droppable[i];
            self.w.hero.equipment.unequip(o);
            *lost = true;
            let here = self.w.hero.pos;
            self.place_here(o, here);
        }
        true
    }

    /// `lava_effects()`, as before: fire resistance only means burns.
    fn lava_effects(&mut self) -> bool {
        if self.hero_has(Property::FireRes) {
            self.msg("You fall into the lava!  This burns!");
            let d = self.rng().d(6, 6);
            self.hurt_hero(d, "molten lava");
        } else {
            self.msg("You fall into the lava!");
            self.msg("You burn to a crisp...");
            self.hero_dies("burned by molten lava", EndKind::Died);
        }
        if self.is_over() {
            return true;
        }
        if let Some(out) = self.crawl_spot() {
            self.teleport_hero_fixed(out);
            return true;
        }
        false
    }

    /// Underwater, only the hero's square and the water next to it can be
    /// seen (`vision_recalc()` for `Underwater`).
    pub(crate) fn underwater_vision(&self) -> Option<Vec<Pos>> {
        if !self.w.hero.in_water || self.lvl().special.as_deref() == Some("water") {
            return None;
        }
        let here = self.w.hero.pos;
        Some(std::iter::once(here).chain(here.neighbors().filter(|q| q.is_ok() && self.is_pool_at(*q))).collect())
    }
}
