//! The hero and water (`swim_move_danger()`, `water_turbulence()`, and
//! `pooleffects()` in `src/hack.c`; `drown()`, `emergency_disrobe()`, and
//! `back_on_ground()` in `src/trap.c`; `water_friction()` in
//! `src/mkmaze.c`): wading in on purpose or by accident, swimming under the
//! surface, crawling out, and drowning.

use nethack_content::{Material, MonFlag, ObjectClass, Property};

use crate::command::EndKind;
use crate::game::{Act, Game};
use crate::geom::{Dir, Pos};
use crate::ids::ObjectId;
use crate::naming::capitalize;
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

    /// `cant_drown()`: swims, breathes water, or doesn't breathe at all.
    pub(crate) fn cant_drown(&self) -> bool {
        self.hero_has(Property::Swimming) || self.amphibious() || self.breathless()
    }

    /// `mattacku()`: only swimmers can reach a hero under the water.
    pub(crate) fn hero_out_of_reach_underwater(&self, attacker: crate::ids::MonsterId) -> bool {
        self.w.hero.in_water && self.mon(attacker).is_some_and(|m| !self.cat.monster(m.kind).has(MonFlag::Swim))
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
        let form = self.w.hero.polymorph.as_ref().map(|f| self.cat.monster(f.kind).id.clone());
        if form.as_deref() == Some("GREMLIN") && self.rng().rn2(3) != 0 {
            self.hero_multiplies();
        } else if form.as_deref() == Some("IRON_GOLEM") {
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
                if self.deferred.is_some() || !self.is_pool_at(self.w.hero.pos) {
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

    /// `split_mon()` on the hero (`cloneu()`): a gremlin hero in water
    /// splits off a tame copy that takes half the hit points.
    fn hero_multiplies(&mut self) {
        let Some(f) = self.w.hero.polymorph.clone() else { return };
        let hp = f.hp.min(f.hpmax);
        if hp <= 1 || self.w.genocided.contains(&f.kind) {
            return;
        }
        let Some(spot) = self.free_spot_near(self.w.hero.pos) else { return };
        let opts = crate::gen::MakeOpts { peaceful: Some(true), asleep: Some(false), group: false, no_items: true, no_wait: true };
        let Some(clone) = self.make_monster(f.kind, spot, opts) else { return };
        let level = self.cat.monster(f.kind).level;
        let domestic = self.cat.monster(f.kind).has(MonFlag::Domestic);
        let name = self.w.hero.name.clone();
        let turn = self.w.turn;
        let (half_hp, half_max) = (hp / 2, f.hpmax / 2);
        if let Some(m) = self.mon_mut(clone) {
            m.name = Some(name);
            m.tame = Some(if domestic { 10 } else { 5 });
            m.pet_food_turn = turn + 1000;
            m.mlevel = level;
            m.hpmax = half_max.max(1);
            m.hp = half_hp.max(1);
        }
        if let Some(p) = self.w.hero.polymorph.as_mut() {
            p.hp = hp - half_hp;
            p.hpmax -= half_max;
        }
        self.msg("You multiply!");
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

    /// Burns up in lava: organic things and potions that aren't fireproof.
    fn burns_in_lava(&mut self, o: ObjectId) -> bool {
        let Some(x) = self.obj(o).cloned() else { return false };
        let def = self.cat.object(x.kind).clone();
        let organic = matches!(
            def.material,
            Material::Liquid | Material::Wax | Material::Veggy | Material::Flesh | Material::Paper | Material::Cloth | Material::Leather | Material::Wood
        );
        (organic || def.class == ObjectClass::Potion)
            && !x.erode_proof
            && def.property != Some(Property::FireRes)
            && !matches!(def.id.as_str(), "SCR_FIRE" | "SPE_FIREBALL")
            && !self.obj_resists(o, 0, 0)
    }

    /// `lava_effects()`: without fire resistance the hero burns to death
    /// (or is scorched, walking on it); with it, sinks in.
    fn lava_effects(&mut self) -> bool {
        if self.w.hero.polymorph.as_ref().is_some_and(|f| matches!(self.cat.monster(f.kind).id.as_str(), "FIRE_ELEMENTAL" | "SALAMANDER")) {
            return false;
        }
        let dmg = self.rng().d(6, 6);
        let fire_res = self.hero_has(Property::FireRes);
        let walks = self.water_walking();
        let (hp, _) = self.w.hero.current_hp();
        let survive = fire_res || (walks && dmg < hp);
        let doomed: Vec<ObjectId> = if survive { Vec::new() } else { self.w.hero.inventory.clone().into_iter().filter(|o| self.burns_in_lava(*o)).collect() };
        if let Some(b) = self.w.hero.equipment.boots {
            let organic_boots = self.obj(b).is_some_and(|x| !x.erode_proof && matches!(self.cat.object(x.kind).material, Material::Leather | Material::Cloth | Material::Wood));
            if doomed.contains(&b) || organic_boots {
                self.msg(format!("{} burst into flame!", capitalize(&self.your_obj(b))));
                self.w.hero.equipment.unequip(b);
                self.destroy_object(b);
            }
        }
        if !fire_res {
            let walks = self.water_walking();
            if walks {
                self.msg("The lava here burns you!");
                if survive {
                    self.hurt_hero(dmg, "molten lava");
                    self.destroy_items(None, crate::destroy::Element::Fire, dmg);
                    return false;
                }
            } else {
                self.msg("You fall into the molten lava!");
            }
            for o in doomed {
                if self.obj(o).is_some() && self.w.hero.inventory.contains(&o) {
                    self.w.hero.equipment.unequip(o);
                    self.destroy_object(o);
                }
            }
            self.msg("You burn to a crisp...");
            self.hero_dies("burned by molten lava", EndKind::Died);
            if self.is_over() {
                return true;
            }
            self.w.hero.stuck_in_lava = None;
            self.teleport_hero_anywhere();
            self.rescued_from_lava();
            return true;
        } else if !walks && self.w.hero.stuck_in_lava.is_none() {
            let escape = self.rng().rn1(4, 4);
            let depth = self.rng().rn1(4, 12);
            self.w.hero.stuck_in_lava = Some((escape, depth));
            self.msg("You sink into the molten lava, but it only burns slightly!");
            self.monsters_see_resist(crate::entity::monster::seen::FIRE, true);
            if hp > 1 {
                self.hurt_hero(1, "molten lava");
            }
        }
        self.destroy_items(None, crate::destroy::Element::Fire, dmg);
        false
    }

    /// `rescued_from_terrain()` after lava.
    pub(crate) fn rescued_from_lava(&mut self) {
        let p = self.w.hero.pos;
        if self.is_pool_at(p) {
            self.msg("You find yourself on water.");
        } else if self.lvl().terrain(p) == Terrain::Lava {
            self.msg("You find yourself on top of molten lava.");
        } else {
            self.back_on_ground(true);
        }
    }

    /// `trapmove()` for `TT_LAVA`: struggling toward dry ground. Always
    /// uses the move.
    pub(crate) fn struggle_in_lava(&mut self, to: Pos) -> Act {
        let Some((escape, depth)) = self.w.hero.stuck_in_lava else { return Act::Free };
        self.msg("You are stuck in the lava.");
        if self.lvl().terrain(to) != Terrain::Lava {
            if escape <= 1 {
                self.w.hero.stuck_in_lava = None;
                self.msg("You pull yourself to the edge of the lava.");
            } else {
                self.w.hero.stuck_in_lava = Some((escape - 1, depth));
            }
        }
        Act::Took
    }

    /// `sink_into_lava()`, once per hero move while stuck: fire resistance
    /// or not, it goes deeper until it kills; standing still sinks faster.
    pub(crate) fn sink_into_lava(&mut self, struggled: bool) {
        let Some((escape, depth)) = self.w.hero.stuck_in_lava else { return };
        if self.lvl().terrain(self.w.hero.pos) != Terrain::Lava {
            self.w.hero.stuck_in_lava = None;
            return;
        }
        if !self.hero_has(Property::FireRes) {
            let h = &mut self.w.hero;
            match h.polymorph.as_mut() {
                Some(f) => f.hp = (f.hp + 2) / 3,
                None => h.hp = (h.hp + 2) / 3,
            }
        }
        let depth = depth - 1;
        if depth < 1 {
            self.msg("You sink below the surface and die.");
            self.hero_dies("dissolved in molten lava", EndKind::Died);
            if self.is_over() {
                return;
            }
            self.w.hero.stuck_in_lava = None;
            if !self.levitating() && !self.flying() {
                self.teleport_hero_anywhere();
                self.rescued_from_lava();
            }
            return;
        }
        let mut escape = escape;
        if !struggled {
            self.msg("You sink deeper into the lava.");
            escape += self.rng().rnd(4);
        }
        self.w.hero.stuck_in_lava = Some((escape, depth));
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
