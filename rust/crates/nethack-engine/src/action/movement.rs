//! Walking, doors, boulders, searching, and stairs (`src/hack.c`,
//! `src/lock.c`, `src/do.c`, `src/detect.c`).

use nethack_content::{Attribute, Property};

use crate::command::EndKind;
use crate::event::GameEvent;
use crate::game::{Act, Confirm, Game};
use crate::geom::{Dir, Pos};
use crate::ids::MonsterId;
use crate::world::{DoorState, LevelKey, Terrain, TrapKind};

/// How the hero reaches a new level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Arrival {
    /// By stairs from `from`, climbing up if `up`.
    Stairs { from: LevelKey, up: bool },
    Portal { from: LevelKey },
    /// Level teleport, cursed gain-level, and other non-stair arrivals:
    /// anywhere free. No fall damage.
    Random,
    /// Trap door, hole, or digging through the floor (`falling` in
    /// `goto_level()`): anywhere free, then `d(dist, 6)` HP.
    Falling,
}

impl Game {
    /// `ACURRSTR`: strength folded onto a 3..25 scale.
    pub(crate) fn str_score(&self) -> i32 {
        match self.w.hero.attr(Attribute::Str) {
            s if s <= 18 => s,
            s if s <= 121 => 19 + s / 50,
            s => s - 100,
        }
    }

    /// `domove()`.
    pub(super) fn do_move(&mut self, dir: Dir, force_fight: bool, nopick: bool) -> Act {
        if let Some((kind, turns)) = self.w.hero.trapped {
            let (stuck, free) = match kind {
                TrapKind::Pit | TrapKind::SpikedPit => ("You are still in a pit.", "You crawl to the edge of the pit."),
                TrapKind::Web => ("You are stuck to the web.", "You disentangle yourself."),
                _ => ("You cannot pull your foot out of the bear trap.", "You pull free from the bear trap."),
            };
            if turns > 1 {
                self.w.hero.trapped = Some((kind, turns - 1));
                self.msg(stuck);
            } else {
                self.w.hero.trapped = None;
                self.msg(free);
            }
            return Act::Took;
        }
        let dir = self.confused_direction(dir);
        if self.w.hero.stuck_in_lava.is_some() {
            let to = self.w.hero.pos.step(dir);
            return self.struggle_in_lava(to);
        }
        let dir = match self.water_turbulence(dir) {
            Ok(d) => d,
            Err(act) => return act,
        };
        let from = self.w.hero.pos;
        let to = from.step(dir);
        if !to.is_ok() {
            return Act::Free;
        }
        if let Some(act) = self.held_hero_moves(to) {
            return act;
        }
        let overhead = self.monster_at(to).filter(|m| !force_fight && self.walks_under_hider(*m));
        if let Some(m) = self.monster_at(to).filter(|_| overhead.is_none()) {
            if nopick && self.can_see_monster(m) {
                if self.mon(m).is_some_and(|x| x.peaceful || x.is_tame()) && !self.hero_has(nethack_content::Property::Halluc) {
                    self.msg(format!("Pardon me, {}.", self.m_monnam(m)));
                } else {
                    self.msg(format!("You move right into {}.", self.mon_nam(m)));
                }
                return Act::Took;
            }
            return self.move_into_monster(m, dir, force_fight);
        }
        if force_fight {
            let what = if self.boulder_at(to).is_some() { "the boulder" } else { "thin air" };
            self.msg(format!("You harmlessly attack {what}."));
            return Act::Took;
        }
        if let Err(act) = self.test_move(from, to, dir) {
            return act;
        }
        if self.swim_move_danger(to, nopick) {
            return Act::Free;
        }
        if self.boulder_at(to).is_some() && !self.push_boulder(to, dir) {
            return Act::Free;
        }
        let Some(dragging) = self.drag_ball(to) else { return Act::Free };
        self.w.hero.pos = to;
        self.event(GameEvent::HeroMoved { from, to });
        self.adjust_hero_bubble(dir);
        self.after_hero_moved(from, to);
        if let Some(m) = overhead.filter(|m| self.w.hero.pos == to && self.mon(*m).is_some_and(|x| x.pos == to && x.level == self.here())) {
            self.hider_drops_on_hero(m);
        }
        if dragging {
            self.make_helpless(2, "");
        }
        Act::Took
    }

    /// Stunned always, and confused one time in five, stagger at random.
    fn confused_direction(&mut self, dir: Dir) -> Dir {
        if self.stunned() || (self.confused() && self.rng().rn2(5) == 0) {
            Dir::ALL[self.rng().rn2(8) as usize]
        } else {
            dir
        }
    }

    /// `test_move()`: can the hero step from `from` to `to`? `Err` carries
    /// what happened instead (an auto-opened door, or nothing at all).
    fn test_move(&mut self, from: Pos, to: Pos, dir: Dir) -> Result<(), Act> {
        let lvl = self.lvl();
        let t = lvl.terrain(to);
        let phasing = self.hero_has(nethack_content::Property::PassesWalls);
        if t.is_solid() && (!phasing || lvl.cells.get(to).is_some_and(|c| c.nondiggable || c.nopasswall)) {
            return Err(Act::Free);
        }
        if let Terrain::Door(state) = t {
            if state.blocks() {
                if dir.is_diagonal() {
                    return Err(Act::Free);
                }
                // autoopen
                return Err(self.open_door(dir));
            }
            if state.has_door() && dir.is_diagonal() {
                return Err(Act::Free);
            }
        }
        if let Terrain::Door(state) = lvl.terrain(from) {
            if state.has_door() && dir.is_diagonal() {
                return Err(Act::Free);
            }
        }
        if t == Terrain::IronBars && !phasing {
            return Err(Act::Free);
        }
        if dir.is_diagonal() {
            let (dx, dy) = dir.delta();
            let squeeze = lvl.terrain(from.offset(dx, 0)).is_solid() && lvl.terrain(from.offset(0, dy)).is_solid();
            if squeeze && !phasing {
                if lvl.flags.sokoban {
                    self.msg("You cannot pass that way.");
                    return Err(Act::Free);
                }
                if self.inventory_weight() > 600 {
                    self.msg("You are carrying too much to get through.");
                    return Err(Act::Free);
                }
            }
        }
        Ok(())
    }

    /// `moverock()`: shove the boulder at `at` one step along `dir`.
    fn push_boulder(&mut self, at: Pos, dir: Dir) -> bool {
        let Some(boulder) = self.boulder_at(at) else { return true };
        if self.levitating() {
            self.msg("You don't have enough leverage to push the boulder.");
            return false;
        }
        let beyond = at.step(dir);
        let lvl = self.lvl();
        let t = lvl.terrain(beyond);
        let door_blocks = matches!(t, Terrain::Door(s) if s.blocks() || (s.has_door() && dir.is_diagonal()));
        let blocked = !beyond.is_ok()
            || !t.is_walkable() && !t.is_liquid()
            || door_blocks
            || lvl.monster_at(beyond).is_some()
            || self.boulder_at(beyond).is_some();
        if blocked {
            self.msg("You try to move the boulder, but in vain.");
            return false;
        }
        let key = self.here();
        let trap = self.lvl().trap_at(beyond).map(|t| t.kind);
        match trap {
            Some(k) if k.is_pit() => {
                self.destroy_object(boulder);
                self.lvl_mut().remove_trap(beyond);
                self.msg("The boulder fills a pit.");
            }
            Some(k) if k.is_hole() => {
                self.destroy_object(boulder);
                self.msg("The boulder falls into and plugs a hole in the floor!");
                self.lvl_mut().remove_trap(beyond);
            }
            _ if t.is_liquid() => {
                self.destroy_object(boulder);
                if t == Terrain::Lava {
                    self.msg("The boulder sinks into the lava.");
                } else {
                    self.lvl_mut().set_terrain(beyond, Terrain::Room);
                    self.event(GameEvent::TerrainChanged { pos: beyond, terrain: Terrain::Room });
                    self.msg("There is a large splash as the boulder fills the pool.");
                }
            }
            _ => {
                self.place_object(boulder, key, beyond);
                self.msg("With great effort you move the boulder.");
                self.exercise(nethack_content::Attribute::Str, true);
            }
        }
        true
    }

    fn move_into_monster(&mut self, id: MonsterId, dir: Dir, force_fight: bool) -> Act {
        if let Some(act) = self.bump_hidden_monster(id) {
            return act;
        }
        let Some(m) = self.mon(id).cloned() else { return Act::Free };
        let from = self.w.hero.pos;
        if m.is_tame() && !force_fight {
            let pet_ok = self.can_monster_occupy(m.kind, from)
                && !(dir.is_diagonal() && matches!(self.lvl().terrain(from), Terrain::Door(s) if s.has_door()))
                && m.trapped.is_none();
            if !pet_ok || self.test_move(from, m.pos, dir).is_err() {
                self.msg(format!("You stop.  {} is in your way.", crate::naming::capitalize(&self.y_monnam(id))));
                return Act::Free;
            }
            let to = m.pos;
            self.unplace_monster(id);
            self.w.hero.pos = to;
            self.place_monster(id, self.here(), from);
            self.event(GameEvent::HeroMoved { from, to });
            self.event(GameEvent::MonsterMoved { id, from: to, to: from });
            self.msg(format!("You swap places with {}.", self.y_monnam(id)));
            self.after_hero_moved(from, to);
            return Act::Took;
        }
        if m.peaceful && !force_fight && !self.confirmed(Confirm::AttackPeaceful) && self.can_see_monster(id) {
            return Act::Confirm(Confirm::AttackPeaceful, format!("Really attack {}?", self.mon_nam(id)));
        }
        self.hero_melee(id);
        Act::Took
    }

    /// Arrival effects of a step: shops and temples, traps, and noticing
    /// what lies here.
    pub(crate) fn after_hero_moved(&mut self, from: Pos, at: Pos) {
        self.update_vision();
        self.smudge_engravings(from, at);
        self.hero_crossed(from, at);
        let level = self.here();
        if self.pool_effects(true, Some(from)) || self.is_over() {
            return;
        }
        if self.lvl().trap_at(at).is_some() {
            self.hero_trap(at);
            if self.here() != level || self.w.hero.pos != at || self.is_over() {
                return;
            }
        }
        self.read_engraving_here();
        self.look_here(at);
    }

    /// The short form of `look_here()` that runs after each step.
    fn look_here(&mut self, at: Pos) {
        let objs = self.lvl().objects_at(at).to_vec();
        if objs.is_empty() {
            return;
        }
        let t = self.lvl().terrain(at);
        if !t.is_floor() && !t.is_door() {
            self.msg(format!("There is {} here.", crate::naming::an(t.description())));
        }
        let blind = self.blind();
        if !blind {
            for o in &objs {
                if let Some(x) = self.obj_mut(*o) {
                    x.desc_known = true;
                }
            }
        }
        let verb = if blind { "feel" } else { "see" };
        // `pile_limit` defaults to 5.
        if objs.len() >= 5 {
            self.msg(format!("There are {} objects here.", if objs.len() < 10 { "several" } else { "many" }));
        } else if objs.len() == 1 {
            let name = self.doname(objs[0]);
            self.msg(format!("You {verb} here {name}."));
        } else {
            self.msg(format!("Things that {} here:", if blind { "you feel" } else { "are" }));
            for o in objs {
                let name = self.doname(o);
                self.msg(name);
            }
        }
    }

    /// `dosearch0()`: look for hidden doors, passages, and traps nearby.
    pub(crate) fn search(&mut self) {
        let luck = self.luck();
        let lenses = !self.blind() && self.w.hero.equipment.blindfold.is_some_and(|b| self.is_kind(b, "LENSES"));
        let bonus = if lenses { 2 } else { 0 };
        let around: Vec<Pos> = self.w.hero.pos.neighbors().collect();
        for p in around {
            match self.lvl().terrain(p) {
                Terrain::SecretDoor if self.w.rng.rnl(7 - bonus, luck) == 0 => {
                    let t = Terrain::Door(DoorState::Closed);
                    self.lvl_mut().set_terrain(p, t);
                    self.event(GameEvent::TerrainChanged { pos: p, terrain: t });
                    self.msg("You find a hidden door.");
                    self.exercise(nethack_content::Attribute::Wis, true);
                    self.interrupt();
                }
                Terrain::SecretCorridor if self.w.rng.rnl(7 - bonus, luck) == 0 => {
                    self.lvl_mut().set_terrain(p, Terrain::Corridor);
                    self.event(GameEvent::TerrainChanged { pos: p, terrain: Terrain::Corridor });
                    self.msg("You find a hidden passage.");
                    self.exercise(nethack_content::Attribute::Wis, true);
                    self.interrupt();
                }
                Terrain::SecretDoor | Terrain::SecretCorridor => {}
                _ => {
                    if self.search_finds_monster(p) {
                        return;
                    }
                }
            }
            let hidden = self.lvl().trap_at(p).filter(|t| !t.seen).map(|t| t.kind);
            if let Some(kind) = hidden {
                if self.w.rng.rnl(8, luck) == 0 {
                    if let Some(t) = self.lvl_mut().trap_at_mut(p) {
                        t.seen = true;
                    }
                    self.msg(format!("You find {}.", crate::naming::an(kind.name())));
                    self.exercise(nethack_content::Attribute::Wis, true);
                    self.interrupt();
                }
            }
        }
    }

    /// `doopen()` toward `dir`.
    pub(super) fn open_door(&mut self, dir: Dir) -> Act {
        let p = self.w.hero.pos.step(dir);
        if self.lvl().terrain(p) == Terrain::DrawbridgeWall {
            self.msg("There is no obvious way to open the drawbridge.");
            return Act::Free;
        }
        let Terrain::Door(state) = self.lvl().terrain(p) else {
            self.msg("You see no door there.");
            return Act::Free;
        };
        match state {
            DoorState::NoDoor => self.msg("This doorway has no door."),
            DoorState::Broken => self.msg("This door is broken."),
            DoorState::Open => self.msg("This door is already open."),
            DoorState::Locked => self.msg("This door is locked."),
            DoorState::Closed => {
                let score = (self.str_score() + self.w.hero.attr(Attribute::Dex) + self.w.hero.attr(Attribute::Con)) / 3;
                let luck = self.luck();
                if self.w.rng.rnl(20, luck) < score {
                    self.set_door(p, DoorState::Open);
                    self.msg("The door opens.");
                    self.remember_terrain(p);
                } else {
                    self.exercise(Attribute::Str, true);
                    self.msg("The door resists!");
                }
                return Act::Took;
            }
        }
        Act::Free
    }

    /// `doclose()` toward `dir`.
    pub(super) fn close_door(&mut self, dir: Dir) -> Act {
        let p = self.w.hero.pos.step(dir);
        if self.lvl().drawbridge_at(p).is_some_and(|d| self.lvl().terrain(d.span) == Terrain::Drawbridge) {
            self.msg("There is no obvious way to close the drawbridge.");
            return Act::Free;
        }
        let Terrain::Door(state) = self.lvl().terrain(p) else {
            self.msg("You see no door there.");
            return Act::Free;
        };
        match state {
            DoorState::NoDoor => self.msg("This doorway has no door."),
            DoorState::Broken => self.msg("This door is broken."),
            DoorState::Closed | DoorState::Locked => self.msg("This door is already closed."),
            DoorState::Open => {
                if let Some(m) = self.monster_at(p) {
                    let name = crate::naming::capitalize(&self.mon_nam(m));
                    self.msg(format!("{name} stands in the way!"));
                    return Act::Free;
                }
                if !self.lvl().objects_at(p).is_empty() {
                    self.msg("Something's in the way.");
                    return Act::Free;
                }
                let score = (self.str_score() + self.w.hero.attr(Attribute::Dex) + self.w.hero.attr(Attribute::Con)) / 3;
                if self.rng().rn2(25) < score {
                    self.set_door(p, DoorState::Closed);
                    self.msg("The door closes.");
                    self.remember_terrain(p);
                } else {
                    self.msg("The door resists!");
                }
                return Act::Took;
            }
        }
        Act::Free
    }

    fn set_door(&mut self, p: Pos, state: DoorState) {
        let t = Terrain::Door(state);
        self.lvl_mut().set_terrain(p, t);
        self.event(GameEvent::TerrainChanged { pos: p, terrain: t });
    }

    /// `doup()` / `dodown()`.
    pub(super) fn climb(&mut self, up: bool) -> Act {
        let here = self.w.hero.pos;
        let stair = self.lvl().stair_at(here).filter(|s| s.up == up).cloned();
        let Some(stair) = stair else {
            if !up {
                if let Some(trap) = self.lvl().trap_at(here).cloned() {
                    if trap.kind.is_hole() && trap.seen {
                        self.hero_plunge(here);
                        return Act::Took;
                    }
                }
            }
            self.msg(if up { "You can't go up here." } else { "You can't go down here." });
            return Act::Free;
        };
        if !up && self.levitating() {
            self.msg("You are floating high above the stairs.");
            return Act::Free;
        }
        if !up && self.quest_blocks_descent() {
            self.msg("A mysterious force prevents you from descending.");
            return Act::Free;
        }
        if up && self.encumbrance() > 2 {
            self.msg("Your load is too heavy to climb the stairs.");
            return Act::Free;
        }
        let from = self.here();
        match stair.dest {
            Some(dest) => {
                let dropped = if up { Vec::new() } else { self.drag_down() };
                if self.is_over() {
                    return Act::Took;
                }
                if up && dest.dungeon == from.dungeon && self.mysterious_force() {
                    return Act::Took;
                }
                let what = if stair.ladder { "ladder" } else { "stairs" };
                let mut tumble = false;
                if up {
                    let great = self.punished().is_some() && !self.levitating();
                    let how = if self.levitating() { "float" } else if self.flying() { "fly" } else { "climb" };
                    let along = if self.flying() && stair.ladder { " along" } else { "" };
                    self.msg(format!("{} {how} up{along} the {what}.", if great { "With great effort, you" } else { "You" }));
                } else if self.flying() {
                    self.msg(format!("You fly down {}.", if stair.ladder { "along the ladder" } else { "the stairs" }));
                } else if self.encumbrance() > 0 || self.punished().is_some() || self.hero_has(nethack_content::Property::Fumbling) {
                    self.msg(format!("You fall down the {what}."));
                    tumble = true;
                } else {
                    self.msg(if stair.ladder { "You climb down the ladder." } else { "You descend the stairs." });
                }
                self.change_level(dest, Arrival::Stairs { from, up });
                if tumble {
                    let mut d = self.rng().rnd(3);
                    if self.hero_has(nethack_content::Property::HalfPhdam) {
                        d = (d + 1) / 2;
                    }
                    self.hurt_hero(d, if stair.ladder { "falling off a ladder" } else { "tumbling down a flight of stairs" });
                }
                let here = self.w.hero.pos;
                for o in dropped {
                    self.place_here(o, here);
                }
                Act::Took
            }
            None if up => {
                if !self.confirmed(Confirm::LeaveDungeon) {
                    return Act::Confirm(Confirm::LeaveDungeon, "Beware, there will be no return!  Still climb?".into());
                }
                let planes = self.w.dungeon.dungeon_named("The Elemental Planes").and_then(|d| self.w.dungeon.info(d).map(|i| LevelKey::new(d, i.entry)));
                match planes.filter(|_| self.hero_has_amulet() && from == LevelKey::new(0, 1)) {
                    Some(earth) => {
                        self.change_level(earth, Arrival::Random);
                        Act::Took
                    }
                    None => {
                        self.hero_dies("escaped the dungeon", EndKind::Escaped);
                        Act::Free
                    }
                }
            }
            None => {
                self.msg("You can't go down here.");
                Act::Free
            }
        }
    }

    /// `goto_level()`: move the hero, and adjacent pets (`keepdogs()`), to
    /// `dest`.
    pub(crate) fn change_level(&mut self, dest: LevelKey, how: Arrival) {
        self.leaving_level_with_goods();
        let from = self.here();
        let hero = self.w.hero.pos;
        let amulet = self.hero_has_amulet();
        let followers: Vec<MonsterId> = self
            .monsters_here()
            .into_iter()
            .filter(|id| {
                let near = self.mon(*id).is_some_and(|m| m.pos.is_adjacent(hero));
                ((near && self.follows_hero(*id)) || (amulet && self.is_wizard(*id))) && self.mon(*id).is_some_and(|m| m.can_act())
            })
            .collect();
        for f in &followers {
            self.unplace_monster(*f);
        }
        let turn = self.w.turn;
        if let Some(l) = self.level_mut(from) {
            l.left_at = turn;
        }
        let returning = self.level(dest).is_some_and(|l| l.visited);
        self.ensure_level(dest);
        let pos = match how {
            Arrival::Stairs { from, up } => {
                let back = self.level(dest).and_then(|l| l.stairs.iter().find(|s| s.dest == Some(from) && s.up != up)).map(|s| s.pos);
                match back {
                    Some(p) => p,
                    None => self.arrival_pos(dest, !up),
                }
            }
            Arrival::Portal { from } => {
                let back = self.level(dest).and_then(|l| {
                    l.branch.filter(|(_, k)| *k == from).map(|(p, _)| p).or_else(|| l.portals.iter().find(|(_, k)| *k == from).map(|(p, _)| *p))
                });
                match back {
                    Some(p) => p,
                    None => self.random_arrival_from(dest, from),
                }
            }
            Arrival::Random | Arrival::Falling => self.random_arrival_from(dest, from),
        };
        self.w.hero.level = dest;
        self.w.hero.pos = pos;
        self.ball_follows();
        self.w.hero.trapped = None;
        self.w.hero.held_by = None;
        self.w.hero.in_water = false;
        self.w.hero.stuck_in_lava = None;
        self.w.occupation = None;
        if let Some(m) = self.monster_at(pos) {
            match self.free_spot_near(pos) {
                Some(p) => self.move_monster(m, p),
                None => self.unplace_monster(m),
            }
        }
        for f in followers {
            match self.free_spot_near(pos) {
                Some(p) => self.place_monster(f, dest, p),
                None => {
                    let back = self.mon(f).map(|m| m.pos).unwrap_or(hero);
                    self.place_monster(f, from, back);
                }
            }
        }
        self.move_object_timers(from);
        self.event(GameEvent::LevelChanged { from, to: dest });
        if returning {
            let away = turn.saturating_sub(self.level(dest).map_or(turn, |l| l.left_at));
            self.burn_while_away(away);
            self.fix_shop_damage();
            self.hide_monsters_on_return();
        }
        let first_visit = self.level(dest).is_some_and(|l| !l.visited);
        if first_visit {
            let message = self.level_mut(dest).and_then(|l| {
                l.visited = true;
                l.arrival_message.clone()
            });
            if let Some(m) = message {
                self.msg(m);
            }
        }
        if let Some(special) = self.level(dest).and_then(|l| l.special.clone()) {
            self.quest_level_arrival(&special, first_visit);
        }
        self.w.deepest = self.w.deepest.max(self.depth());
        self.update_vision();
        self.endgame_arrival(from, first_visit);
        if how == Arrival::Falling {
            // `do_fall_dmg` in `goto_level()`: `d(max(dist, 1), 6)` then
            // `Maybe_Half_Phys`, killer "falling down a mine shaft".
            let dist = (self.w.dungeon.depth(dest) - self.w.dungeon.depth(from)).max(1);
            let mut dmg = self.rng().d(dist, 6);
            if self.hero_has(Property::HalfPhdam) {
                dmg = (dmg + 1) / 2;
            }
            self.hurt_hero(dmg, "falling down a mine shaft");
        }
    }

    /// `goto_level()` refusing a hero with the Amulet who climbs out of
    /// Gehennom: sometimes he is thrown back down instead. True if that
    /// happened.
    fn mysterious_force(&mut self) -> bool {
        let here = self.here();
        let Some(info) = self.w.dungeon.info(here.dungeon).cloned() else { return false };
        if !info.hellish || !self.hero_has_amulet() || here.level as i32 >= info.levels as i32 - 3 {
            return false;
        }
        let resistance = 4 + self.w.flags.mystery_force;
        if self.rng().rn2(resistance) != 0 {
            return false;
        }
        let odds = 3 + self.w.hero.alignment.value();
        let mut diff = if odds <= 1 { 0 } else { self.rng().rn2(odds) };
        let mut target = here;
        if diff != 0 {
            let down = self.rng().rnd(diff);
            target.level = (here.level as i32 + down).min(info.levels as i32) as u8;
            diff = target.level as i32 - here.level as i32;
            let tower = |s: Option<&str>| matches!(s, Some("wizard1" | "wizard2" | "wizard3"));
            if self.in_wizard_tower(self.w.hero.pos) && !tower(self.w.dungeon.special(target)) {
                diff = 0;
            }
        }
        if diff == 0 {
            target = here;
        }
        self.msg("A mysterious force momentarily surrounds you...");
        let more = self.rng().rn2(diff + 2);
        self.w.flags.mystery_force += more;
        if target == here {
            self.teleport_hero_anywhere();
        } else {
            self.change_level(target, Arrival::Stairs { from: here, up: false });
        }
        true
    }

    /// `enexto()`: nearest empty floor around `p`, not the hero's square.
    pub(crate) fn free_spot_near(&self, p: Pos) -> Option<Pos> {
        let lvl = self.lvl();
        for r in 1..8i32 {
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs() != r && dy.abs() != r {
                        continue;
                    }
                    let q = p.offset(dx, dy);
                    if lvl.is_empty_floor(q) && q != self.w.hero.pos {
                        return Some(q);
                    }
                }
            }
        }
        None
    }
}
