//! Level assembly (`mklev()`): pick a layout, place stairs and branch
//! connections, then stock rooms with monsters, objects, and features.
//!
//! Special levels named in `dungeon.lua` fall back to ordinary generation
//! until the Lua level builder exists.

pub mod cave;
pub mod maze;
pub mod rooms;
mod scripted;
mod special_rooms;

use crate::game::Game;
use crate::gen::MakeOpts;
use crate::geom::Pos;
use crate::lua::levels::Themes;
use crate::rng::Rng;
use crate::world::level::within;
use crate::world::{ExclusionKind, Level, LevelKey, LinkKind, Stairway, Terrain, TrapKind};

/// Overall shape of a generated level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Rooms,
    Cave,
    Maze,
}

impl Game {
    /// Generate `key` if it does not exist yet.
    pub(crate) fn ensure_level(&mut self, key: LevelKey) {
        if self.level_index(key).is_some() {
            return;
        }
        let outer = std::mem::replace(&mut self.in_mklev, true);
        self.make_level(key);
        self.fill_hole_destinations(key);
        self.in_mklev = outer;
    }

    fn make_level(&mut self, key: LevelKey) {
        if self.try_bones_level(key) || self.try_scripted_level(key) {
            return;
        }
        let depth = self.w.dungeon.depth(key);
        let layout = self.layout_for(key);
        if layout == Layout::Rooms {
            if let Some(themes) = self.load_themes(key, depth) {
                match themes.make_rooms() {
                    Ok(()) => {
                        self.finish_themed_level(key, depth, themes);
                        return;
                    }
                    Err(e) => self.w.flags.script_errors.push(e),
                }
            }
        }
        let mut level = Level::new(key);
        level.special = self.w.dungeon.special(key).map(str::to_string);
        let rng = &mut self.w.rng;
        match layout {
            Layout::Rooms => {
                rooms::make_rooms(&mut level, rng, depth);
                rooms::join_rooms(&mut level, rng, depth);
                level.fix_walls();
            }
            Layout::Cave => {
                let lit = rooms::random_lit(rng, depth);
                cave::make_cave(&mut level, rng, lit, true);
            }
            Layout::Maze => maze::make_maze(&mut level, rng),
        }
        self.place_stairs(&mut level);
        self.w.levels.push(level);

        // Creation helpers work on the hero's level; point them here.
        let (saved_level, saved_pos) = (self.w.hero.level, self.w.hero.pos);
        self.w.hero.level = key;
        self.w.hero.pos = Pos::new(0, 0);
        match layout {
            Layout::Rooms => {
                self.make_niches();
                self.make_vault();
                self.make_special_room();
                self.stock_rooms();
            }
            Layout::Cave | Layout::Maze => self.stock_open_level(layout),
        }
        self.w.hero.level = saved_level;
        self.w.hero.pos = saved_pos;
    }

    /// The dungeon's themed-room script, ready to make a level's rooms.
    fn load_themes(&mut self, key: LevelKey, depth: i32) -> Option<Themes> {
        let dat = self.data_dir()?;
        let file = self.w.dungeon.info(key.dungeon)?.themerooms.clone()?;
        if !dat.join(&file).exists() {
            return None;
        }
        let hero = self.script_hero(key);
        match Themes::load(&dat, &file, key, depth, self.w.rng.clone(), &hero) {
            Ok(t) => Some(t),
            Err(e) => {
                self.w.flags.script_errors.push(e);
                None
            }
        }
    }

    /// The rest of `makelevel()` once themed rooms exist: corridors,
    /// stairs, niches, vault, a special room, contents, and the script's
    /// last pass (`post_level_generate()`).
    fn finish_themed_level(&mut self, key: LevelKey, depth: i32, themes: Themes) {
        let (mut level, built, rng) = themes.take();
        self.w.rng = rng;
        level.special = self.w.dungeon.special(key).map(str::to_string);
        rooms::sort_rooms(&mut level);
        rooms::join_rooms(&mut level, &mut self.w.rng, depth);
        level.fix_walls();
        self.place_stairs(&mut level);
        self.w.levels.push(level);

        let (saved_level, saved_pos) = (self.w.hero.level, self.w.hero.pos);
        self.w.hero.level = key;
        self.w.hero.pos = Pos::new(0, 0);
        self.make_niches();
        self.make_vault();
        self.make_special_room();
        self.apply_built(&built);
        self.stock_rooms();
        let snapshot = self.lvl().clone();
        match themes.post_level_generate(snapshot, self.w.rng.clone()) {
            Ok((level, built, rng)) => {
                *self.lvl_mut() = level;
                self.w.rng = rng;
                self.apply_built(&built);
            }
            Err(e) => self.w.flags.script_errors.push(e),
        }
        self.w.hero.level = saved_level;
        self.w.hero.pos = saved_pos;
    }

    fn layout_for(&self, key: LevelKey) -> Layout {
        let Some(info) = self.w.dungeon.info(key.dungeon) else { return Layout::Rooms };
        match info.fill.as_deref() {
            Some("minefill") => Layout::Cave,
            Some("hellfill") => Layout::Maze,
            _ if info.hellish => Layout::Maze,
            _ => Layout::Rooms,
        }
    }

    /// Up and down stairs, plus the branch staircase or portal if this
    /// level has one.
    fn place_stairs(&mut self, level: &mut Level) {
        let key = level.key;
        let knox_waits = self.knox_unplaced(key);
        let mut rng = self.w.rng.clone();
        let d = &self.w.dungeon;
        let up_dest = d.stairs_dest(key, true);
        // Level 1 of the main dungeon has stairs up out of the dungeon.
        let has_up = up_dest.is_some() || key == LevelKey::new(0, 1);
        let down_dest = d.stairs_dest(key, false);
        let branch = d.branch_from(key).cloned().filter(|_| !knox_waits);
        let arriving_portal = d.branches.iter().find(|b| b.to == key && b.kind == LinkKind::Portal).cloned();

        let mut wanted: Vec<(bool, Option<LevelKey>, bool)> = Vec::new();
        if has_up {
            wanted.push((true, up_dest, false));
        }
        if down_dest.is_some() {
            wanted.push((false, down_dest, false));
        }
        if let Some(b) = &branch {
            if b.kind == LinkKind::Stairs {
                wanted.push((b.up, Some(b.to), true));
            }
        }

        let mut used_rooms: Vec<usize> = Vec::new();
        for (up, dest, is_branch) in wanted {
            let Some(pos) = stair_spot(level, &mut rng, &mut used_rooms) else { continue };
            level.set_terrain(pos, Terrain::Stairs { up });
            level.stairs.push(Stairway { pos, up, ladder: false, dest });
            if is_branch {
                level.branch = dest.map(|k| (pos, k));
            }
        }
        let portal = match (&branch, &arriving_portal) {
            (Some(b), _) if b.kind == LinkKind::Portal => Some(b.to),
            (_, Some(b)) => Some(b.from),
            _ => None,
        };
        if let Some(dest) = portal {
            if let Some(pos) = stair_spot(level, &mut rng, &mut used_rooms) {
                level.add_trap(TrapKind::MagicPortal, pos);
                level.branch = Some((pos, dest));
            }
        }
        self.w.rng = rng;
    }

    /// `fill_ordinary_room()` for every room of a room-and-corridor level.
    fn stock_rooms(&mut self) {
        let depth = self.depth();
        let n = self.lvl().rooms.len();
        for r in 0..n {
            let room = &self.lvl().rooms[r];
            if room.kind != crate::world::RoomKind::Ordinary || room.unfilled {
                continue;
            }
            if self.rng().rn2(3) == 0 {
                if let Some(p) = self.free_room_spot(r) {
                    self.spawn_at(p);
                }
            }
            let mut traps = 0;
            while self.rng().rn2(8 + depth / 6) == 0 && traps < 3 {
                traps += 1;
                if let Some(p) = self.free_room_spot(r) {
                    self.make_random_trap(p);
                }
            }
            if self.rng().rn2(3) == 0 {
                if let Some(p) = self.free_room_spot(r) {
                    let amount = self.random_gold_amount();
                    self.make_gold_at(p, amount);
                }
            }
            if self.rng().rn2(10) == 0 {
                self.room_feature(r, Terrain::Fountain);
            }
            if self.rng().rn2(60) == 0 {
                self.room_feature(r, Terrain::Sink);
            }
            if self.rng().rn2(60) == 0 {
                if let Some(p) = self.free_room_spot(r) {
                    let align = self.rng().rn2(3) - 1;
                    self.lvl_mut().add_altar(p, align);
                }
            }
            if self.rng().rn2(80) == 0 {
                self.room_feature(r, Terrain::Grave);
            }
            if self.rng().rn2(3) == 0 {
                self.random_object_in_room(r);
                while self.rng().rn2(5) == 0 {
                    self.random_object_in_room(r);
                }
            }
        }
    }

    /// Caves and mazes have no rooms; scatter the same kinds of things.
    fn stock_open_level(&mut self, layout: Layout) {
        let mines = layout == Layout::Cave;
        let monsters = self.rng().rn1(4, 3);
        for _ in 0..monsters {
            if let Some(p) = self.free_open_spot() {
                if mines && self.rng().rn2(2) == 0 {
                    self.spawn_mines_dweller(p);
                } else {
                    self.spawn_at(p);
                }
            }
        }
        for _ in 0..self.rng().rn1(5, 4) {
            if let Some(p) = self.free_open_spot() {
                if let Some(o) = self.make_random_object(if mines { Some(nethack_content::ObjectClass::Gem) } else { None }) {
                    self.place_here(o, p);
                }
            }
        }
        for _ in 0..self.rng().rn1(4, 2) {
            if let Some(p) = self.free_open_spot() {
                self.make_random_trap(p);
            }
        }
    }

    fn spawn_at(&mut self, p: Pos) {
        let in_hell = self.w.dungeon.info(self.here().dungeon).is_some_and(|d| d.hellish);
        if let Some(kind) = self.random_monster_kind(in_hell) {
            self.make_monster(kind, p, MakeOpts::random());
        }
    }

    /// Gnomes, dwarves, and hobbits of the Mines filler (`minefill.lua`).
    fn spawn_mines_dweller(&mut self, p: Pos) {
        const DWELLERS: [&str; 5] = ["GNOME", "GNOME", "GNOME_LEADER", "DWARF", "HOBBIT"];
        let pick = DWELLERS[self.rng().rn2(DWELLERS.len() as i32) as usize];
        if let Some(kind) = self.cat.monster_id(pick) {
            self.make_monster(kind, p, MakeOpts::random());
        }
    }

    fn random_object_in_room(&mut self, r: usize) {
        let Some(p) = self.free_room_spot(r) else { return };
        if let Some(o) = self.make_random_object(None) {
            self.place_here(o, p);
        }
    }

    fn room_feature(&mut self, r: usize, t: Terrain) {
        if let Some(p) = self.free_room_spot(r) {
            self.lvl_mut().set_terrain(p, t);
            if t == Terrain::Fountain && self.rng().rn2(7) == 0 {
                if let Some(c) = self.lvl_mut().cells.get_mut(p) {
                    c.magic_fountain = true;
                }
            }
        }
    }

    /// Plain room floor with nothing on it.
    fn free_room_spot(&mut self, r: usize) -> Option<Pos> {
        let level = self.lvl().clone();
        let room = level.rooms.get(r)?.clone();
        for _ in 0..30 {
            let p = room.random_spot(self.rng());
            if is_free(&level, p) {
                return Some(p);
            }
        }
        None
    }

    fn free_open_spot(&mut self) -> Option<Pos> {
        let level = self.lvl().clone();
        let mut rng = self.w.rng.clone();
        let p = level.random_pos(&mut rng, |p| is_free(&level, p));
        self.w.rng = rng;
        p
    }

    /// `mktrap()` with a kind allowed at this difficulty.
    pub(crate) fn make_random_trap(&mut self, p: Pos) {
        let diff = self.difficulty();
        let can_fall = self.w.dungeon.below(self.here()).is_some();
        let no_tele = self.lvl().flags.no_teleport;
        let kinds: Vec<TrapKind> = TrapKind::RANDOM
            .iter()
            .filter(|(k, min)| {
                *min <= diff
                    && (can_fall || !k.is_hole())
                    && !(no_tele && matches!(k, TrapKind::Teleport | TrapKind::LevelTeleport))
            })
            .map(|(k, _)| *k)
            .collect();
        if let Some(&k) = self.rng().choose(&kinds) {
            self.place_trap(k, p);
        }
    }

    /// Where the hero lands arriving on `key`: on the up stairs when coming
    /// from above, the down stairs from below, else any free spot.
    pub(crate) fn arrival_pos(&mut self, key: LevelKey, from_above: bool) -> Pos {
        self.ensure_level(key);
        let level = self.level(key).expect("level exists").clone();
        if let Some(s) = level.stair(from_above) {
            return s.pos;
        }
        self.random_arrival(key, !from_above)
    }

    /// Arrival from level `from` by falling or level teleport.
    pub(crate) fn random_arrival_from(&mut self, key: LevelKey, from: LevelKey) -> Pos {
        let up = self.w.dungeon.depth(key) < self.w.dungeon.depth(from);
        self.random_arrival(key, up)
    }

    /// `u_on_rndspot()`: a free spot in the level's teleport region for
    /// arrivals going `up` (or down), outside its excluded box and any
    /// matching exclusion zone.
    pub(crate) fn random_arrival(&mut self, key: LevelKey, up: bool) -> Pos {
        self.ensure_level(key);
        let level = self.level(key).expect("level exists").clone();
        let region = level.tele_regions.iter().find(|r| r.up.is_none_or(|u| u == up)).copied();
        let zone = if up { ExclusionKind::TeleportUp } else { ExclusionKind::TeleportDown };
        let ok = |p: Pos| {
            level.is_empty_floor(p)
                && level.trap_at(p).is_none()
                && !level.is_excluded(zone, p)
                && !region.and_then(|r| r.exclude).is_some_and(|(lo, hi)| within(p, lo, hi))
        };
        let mut rng = self.w.rng.clone();
        let mut spot = None;
        if let Some(r) = region {
            for _ in 0..200 {
                let p = Pos::new(rng.rn1(r.hi.x - r.lo.x + 1, r.lo.x), rng.rn1(r.hi.y - r.lo.y + 1, r.lo.y));
                if p.is_ok() && ok(p) {
                    spot = Some(p);
                    break;
                }
            }
            if spot.is_none() {
                spot = (r.lo.y..=r.hi.y).flat_map(|y| (r.lo.x..=r.hi.x).map(move |x| Pos::new(x, y))).find(|p| p.is_ok() && ok(*p));
            }
        }
        let p = spot.or_else(|| level.random_pos(&mut rng, ok)).or_else(|| level.random_pos(&mut rng, |p| level.is_empty_floor(p)));
        self.w.rng = rng;
        p.unwrap_or(Pos::new(1, 1))
    }

    /// A spot for a teleport within the level (`safe_teleds()`), which
    /// may not cross into or out of a teleport region's excluded box.
    pub(crate) fn teleport_spot(&mut self, from: Pos, ok: impl Fn(&Level, Pos) -> bool) -> Option<Pos> {
        let level = self.lvl().clone();
        let mut rng = self.w.rng.clone();
        let p = level.random_pos(&mut rng, |p| ok(&level, p) && level.tele_jump_ok(from, p));
        self.w.rng = rng;
        p
    }

    /// Where a portal on the hero's square leads.
    pub(crate) fn portal_dest(&self, p: Pos) -> Option<LevelKey> {
        let lvl = self.lvl();
        lvl.branch.filter(|(bp, _)| *bp == p).map(|(_, k)| k).or_else(|| lvl.portals.iter().find(|(q, _)| *q == p).map(|(_, k)| *k))
    }
}

fn is_free(level: &Level, p: Pos) -> bool {
    level.terrain(p).is_floor()
        && level.monster_at(p).is_none()
        && level.objects_at(p).is_empty()
        && level.trap_at(p).is_none()
        && level.stair_at(p).is_none()
}

/// A stair spot (`generate_stairs_find_room()`, then `somexy()`): an
/// ordinary joined room without stairs, else a themed one, else any
/// joined room; any free floor on room-less levels.
fn stair_spot(level: &Level, rng: &mut Rng, used_rooms: &mut Vec<usize>) -> Option<Pos> {
    let good = |r: usize, phase: i32| {
        let room = &level.rooms[r];
        room.parent.is_none()
            && !room.unjoined
            && (phase < 1 || !used_rooms.contains(&r))
            && room.kind == crate::world::RoomKind::Ordinary
            && (!room.themed || phase < 2)
    };
    let mut pick = None;
    for phase in (0..=2).rev() {
        let fresh: Vec<usize> = (0..level.rooms.len()).filter(|r| good(*r, phase)).collect();
        if let Some(&r) = rng.choose(&fresh) {
            pick = Some(r);
            break;
        }
    }
    if let Some(r) = pick {
        if let Some(p) = rooms::room_floor_spot(level, rng, r) {
            if is_free(level, p) {
                used_rooms.push(r);
                return Some(p);
            }
        }
    }
    level.random_pos(rng, |p| is_free(level, p))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::game::NewGame;

    fn game(seed: u64) -> Game {
        let cfg = NewGame { seed, data_dir: None, ..Default::default() };
        Game::new(cfg, Arc::new(nethack_content::Catalog::builtin())).unwrap().0
    }

    #[test]
    fn first_level_has_both_stairs_and_hero_on_up_stairs() {
        for seed in 1..8 {
            let g = game(seed);
            let lvl = g.lvl();
            let up = lvl.stair(true).expect("up stairs");
            assert!(lvl.stair(false).is_some(), "seed {seed}: down stairs");
            assert_eq!(g.hero().pos, up.pos, "seed {seed}");
        }
    }

    #[test]
    fn mines_branch_level_has_branch_stairs() {
        let mut g = game(5);
        let br = g.w.dungeon.branches.iter().find(|b| b.to.dungeon == 1).unwrap().clone();
        g.ensure_level(br.from);
        let lvl = g.level(br.from).unwrap();
        let (pos, dest) = lvl.branch.expect("branch stairs");
        assert_eq!(dest, br.to);
        assert_eq!(lvl.terrain(pos), Terrain::Stairs { up: false });
        g.ensure_level(br.to);
        let mines = g.level(br.to).unwrap();
        assert_eq!(mines.stair(true).and_then(|s| s.dest), Some(br.from));
    }

    #[test]
    fn same_seed_same_level() {
        let a = game(9);
        let b = game(9);
        let ta: Vec<Terrain> = Pos::all().map(|p| a.lvl().terrain(p)).collect();
        let tb: Vec<Terrain> = Pos::all().map(|p| b.lvl().terrain(p)).collect();
        assert_eq!(ta, tb);
    }
}
