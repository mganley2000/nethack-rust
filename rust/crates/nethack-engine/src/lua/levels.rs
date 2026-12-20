//! Running special-level scripts (`dat/*.lua`) through the `des.*` API of
//! `src/sp_lev.c`, limited to the calls the vanilla scripts make.
//!
//! Terrain, rooms, stairs, and traps go straight into the [`Level`] being
//! built, since selections read the map as it changes. Monsters, objects,
//! and gold need the whole game, so they are recorded as specs and made
//! afterwards. Unknown `des`/`nh` functions are no-ops.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use mlua::{Function, Lua, MultiValue, Table, Value};

use super::selection::{self, as_sel};
use crate::geom::{Dir, Pos, COLNO, ROWNO};
use crate::mapgen::{cave, maze, rooms};
use crate::rng::Rng;
use crate::region::GasCloud;
use crate::world::{
    DoorState, Drawbridge, EngraveKind, Engraving, Exclusion, ExclusionKind, Level, LevelKey, Room, RoomKind, ShopKind, Stairway, TeleRegion, Terrain, TrapKind,
    WallKind,
};

/// An inclusive rectangle of absolute map squares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rect {
    pub lo: Pos,
    pub hi: Pos,
}

impl Rect {
    pub fn contains(&self, p: Pos) -> bool {
        p.x >= self.lo.x && p.x <= self.hi.x && p.y >= self.lo.y && p.y <= self.hi.y
    }

    pub fn cells(&self) -> impl Iterator<Item = Pos> + '_ {
        (self.lo.y..=self.hi.y).flat_map(move |y| (self.lo.x..=self.hi.x).map(move |x| Pos::new(x, y)))
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct MonsterSpec {
    /// Species name or class symbol; None for random.
    pub what: Option<String>,
    pub pos: Option<Pos>,
    pub area: Option<Rect>,
    pub peaceful: Option<bool>,
    pub asleep: Option<bool>,
    /// Waits for the hero to come into view (`waiting`).
    pub waiting: bool,
    pub name: Option<String>,
    pub female: Option<bool>,
    pub invisible: bool,
    pub inventory: Vec<ObjectSpec>,
    /// A minion's god (`align`).
    pub align: Option<i32>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ObjectSpec {
    /// Turns until a buried corpse rises as a zombie (`zombify-mon`).
    pub zombify: Option<i32>,
    /// Added to a container's own contents (`obj:addcontent()`).
    pub extra: Vec<ObjectSpec>,
    pub lit: Option<bool>,
    /// Object name or class symbol; None for random.
    pub what: Option<String>,
    pub pos: Option<Pos>,
    pub area: Option<Rect>,
    pub buc: Option<String>,
    pub spe: Option<i32>,
    pub quantity: Option<i32>,
    pub montype: Option<String>,
    pub name: Option<String>,
    pub locked: Option<bool>,
    pub contents: Option<Vec<ObjectSpec>>,
    pub buried: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct TrapSpec {
    pub kind: Option<String>,
    pub pos: Option<Pos>,
    pub area: Option<Rect>,
    pub seen: bool,
    pub dest: Option<Pos>,
    pub spider: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct GoldSpec {
    pub amount: Option<i32>,
    pub pos: Option<Pos>,
    pub area: Option<Rect>,
}

/// `des.levregion()`: where stairs or a branch go.
#[derive(Debug, Clone)]
pub(crate) struct LevRegion {
    pub kind: String,
    pub area: Rect,
    pub exclude: Option<Rect>,
    /// The level a `portal` region leads to.
    pub name: Option<String>,
}

/// A room that needs stocking once the game can make monsters.
#[derive(Debug, Clone)]
pub(crate) struct SpecialRoom {
    /// Corners of the interior, which identify the room after sorting (a
    /// subroom may share its parent's top-left).
    pub at: Pos,
    pub hi: Pos,
    pub kind: RoomKind,
    pub filled: bool,
}

/// What a script asked for beyond terrain.
#[derive(Debug, Clone, Default)]
pub(crate) struct Built {
    pub monsters: Vec<MonsterSpec>,
    pub objects: Vec<ObjectSpec>,
    pub traps: Vec<TrapSpec>,
    pub gold: Vec<GoldSpec>,
    pub special_rooms: Vec<SpecialRoom>,
    pub regions: Vec<LevRegion>,
    pub premapped: bool,
    pub solidify: bool,
    pub messages: Vec<String>,
    /// `nh.start_timer_at(x, y, "melt-ice", t)`: squares and delays.
    pub ice_timers: Vec<(Pos, i32)>,
}

/// The hero as scripts see it through `u`, plus catalog facts scripts
/// ask about objects.
#[derive(Debug, Clone)]
pub(crate) struct HeroInfo {
    pub role: String,
    pub race: String,
    pub female: bool,
    pub alignment: i32,
    pub level: i32,
    pub turn: u64,
    /// Object name to material name, for `obj:class()`.
    pub materials: Rc<HashMap<String, String>>,
    /// Wizard mode's forced themed room and fill (`THEMERM`, `THEMERMFILL`).
    pub theme_room: Option<String>,
    pub theme_fill: Option<String>,
    /// The level being made is the one above the Sanctum.
    pub invocation_level: bool,
}

pub(super) struct State {
    pub level: Level,
    pub rng: Rng,
    pub depth: i32,
    map_origin: Pos,
    frame: Option<Rect>,
    room_stack: Vec<usize>,
    subrooms: Vec<usize>,
    collect: Vec<Vec<ObjectSpec>>,
    out: Built,
    /// Making the rooms of an ordinary level (`in_mk_themerooms`).
    themed: bool,
    /// The current themed room could not be placed (`themeroom_failed`).
    failed: bool,
    rects: rooms::Rects,
    materials: Rc<HashMap<String, String>>,
}

impl State {
    pub fn origin(&self) -> Pos {
        match self.room_stack.last().and_then(|r| self.level.rooms.get(*r)) {
            Some(r) => Pos::new(r.lx, r.ly),
            None => self.map_origin,
        }
    }

    pub fn abs(&self, x: i32, y: i32) -> Pos {
        let o = self.origin();
        Pos::new(o.x + x, o.y + y)
    }

    /// `selection_from_mkroom()`: the current room's own squares.
    pub fn room_cells(&self) -> Vec<Pos> {
        let Some(&idx) = self.room_stack.last() else { return Vec::new() };
        let Some(r) = self.level.rooms.get(idx) else { return Vec::new() };
        r.cells().filter(|p| self.level.room_at(*p) == Some(idx)).collect()
    }

    pub fn room_rect(&self) -> Option<(Pos, Pos)> {
        let r = self.level.rooms.get(*self.room_stack.last()?)?;
        Some((Pos::new(r.lx, r.ly), Pos::new(r.hx, r.hy)))
    }

    /// Where an unplaced thing may go: the current room, map, or level.
    fn area(&self) -> Option<Rect> {
        self.room_rect().map(|(lo, hi)| Rect { lo, hi }).or(self.frame)
    }

    /// A random square in the current area satisfying `ok`.
    fn random_spot(&mut self, area: Option<Rect>, ok: impl Fn(&Level, Pos) -> bool) -> Option<Pos> {
        let r = area.unwrap_or(Rect { lo: Pos::new(1, 0), hi: Pos::new(COLNO - 1, ROWNO - 1) });
        for _ in 0..200 {
            let p = Pos::new(self.rng.rn1(r.hi.x - r.lo.x + 1, r.lo.x), self.rng.rn1(r.hi.y - r.lo.y + 1, r.lo.y));
            if p.is_ok() && ok(&self.level, p) {
                return Some(p);
            }
        }
        let all: Vec<Pos> = r.cells().filter(|p| p.is_ok() && ok(&self.level, *p)).collect();
        self.rng.choose(&all).copied()
    }

    fn set_terrain(&mut self, p: Pos, ch: char, lit: Option<bool>) {
        if let Some(Some(t)) = map_terrain(ch) {
            if let Some(c) = self.level.cells.get_mut(p) {
                c.terrain = t;
                if let Some(l) = lit {
                    c.lit = l;
                }
            }
        }
    }

    fn push_object(&mut self, o: ObjectSpec) {
        match self.collect.last_mut() {
            Some(c) => c.push(o),
            None => self.out.objects.push(o),
        }
    }
}

// ----- value helpers -----

pub(super) fn int_of(v: &Value) -> Option<i32> {
    match v {
        Value::Integer(i) => Some(*i as i32),
        Value::Number(n) => Some(*n as i32),
        Value::Boolean(b) => Some(*b as i32),
        _ => None,
    }
}

fn str_of(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.to_string_lossy().to_string()),
        _ => None,
    }
}

fn tint(t: &Table, k: &str) -> Option<i32> {
    t.get::<Value>(k).ok().as_ref().and_then(int_of)
}

fn tstr(t: &Table, k: &str) -> Option<String> {
    t.get::<Value>(k).ok().as_ref().and_then(str_of)
}

fn tbool(t: &Table, k: &str) -> Option<bool> {
    match t.get::<Value>(k).ok()? {
        Value::Boolean(b) => Some(b),
        Value::Integer(i) => Some(i != 0),
        Value::Number(n) => Some(n != 0.0),
        _ => None,
    }
}

fn tfunc(t: &Table, k: &str) -> Option<Function> {
    match t.get::<Value>(k).ok()? {
        Value::Function(f) => Some(f),
        _ => None,
    }
}

/// `{x, y}` or `{x = .., y = ..}`.
fn coord_of(v: &Value) -> Option<(i32, i32)> {
    let Value::Table(t) = v else { return None };
    let x = tint(t, "x").or_else(|| t.get::<Value>(1).ok().as_ref().and_then(int_of))?;
    let y = tint(t, "y").or_else(|| t.get::<Value>(2).ok().as_ref().and_then(int_of))?;
    Some((x, y))
}

/// `x`/`y` fields or a `coord` field.
fn table_coord(t: &Table) -> Option<(i32, i32)> {
    match (tint(t, "x"), tint(t, "y")) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => t.get::<Value>("coord").ok().as_ref().and_then(coord_of),
    }
}

fn table_rect(t: &Table, k: &str) -> Option<[i32; 4]> {
    let Ok(Value::Table(r)) = t.get::<Value>(k) else { return None };
    let v: Vec<i32> = (1..=4).filter_map(|i| r.get::<Value>(i).ok().as_ref().and_then(int_of)).collect();
    (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
}

/// A position from trailing `x, y` numbers or a coordinate table.
fn trailing_pos(v: &[Value], from: usize) -> Option<(i32, i32)> {
    match (v.get(from).and_then(int_of), v.get(from + 1).and_then(int_of)) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => v.get(from).and_then(coord_of),
    }
}

// ----- map characters -----

/// Map character to terrain; `Some(None)` is transparent (`x`).
pub(super) fn map_terrain(c: char) -> Option<Option<Terrain>> {
    Some(Some(match c {
        ' ' => Terrain::Stone,
        '#' => Terrain::Corridor,
        '.' => Terrain::Room,
        '-' => Terrain::Wall(WallKind::Horizontal),
        '|' => Terrain::Wall(WallKind::Vertical),
        'B' => Terrain::Wall(WallKind::Cross),
        '+' => Terrain::Door(DoorState::Closed),
        'S' => Terrain::SecretDoor,
        'H' => Terrain::SecretCorridor,
        '{' => Terrain::Fountain,
        '\\' => Terrain::Throne,
        'K' => Terrain::Sink,
        '}' => Terrain::Moat,
        'P' => Terrain::Pool,
        'L' => Terrain::Lava,
        'I' => Terrain::Ice,
        'W' => Terrain::Water,
        'T' => Terrain::Tree,
        'F' => Terrain::IronBars,
        'C' => Terrain::Cloud,
        'A' => Terrain::Air,
        'x' => return Some(None),
        _ => return None,
    }))
}

/// Does terrain `t` match map character `c` (`w` is any wall)?
pub(super) fn terrain_matches(c: char, t: Terrain) -> bool {
    match c {
        'w' | '-' | '|' | 'B' => t.is_wall(),
        'x' => true,
        '+' => t.is_door(),
        _ => map_terrain(c).flatten() == Some(t),
    }
}

fn door_terrain(state: &str, rng: &mut Rng) -> Terrain {
    match state {
        "open" => Terrain::Door(DoorState::Open),
        "closed" => Terrain::Door(DoorState::Closed),
        "locked" => Terrain::Door(DoorState::Locked),
        "nodoor" => Terrain::Door(DoorState::NoDoor),
        "broken" => Terrain::Door(DoorState::Broken),
        "secret" => Terrain::SecretDoor,
        _ => Terrain::Door([DoorState::NoDoor, DoorState::Broken, DoorState::Open, DoorState::Closed, DoorState::Locked][rng.rn2(5) as usize]),
    }
}

pub(crate) fn room_kind(name: &str) -> RoomKind {
    if let Some(s) = ShopKind::from_lua_name(name) {
        return RoomKind::Shop(s);
    }
    match name {
        "temple" => RoomKind::Temple,
        "zoo" => RoomKind::Zoo,
        "court" | "throne" => RoomKind::Court,
        "morgue" => RoomKind::Morgue,
        "barracks" => RoomKind::Barracks,
        "beehive" => RoomKind::Beehive,
        "delphi" => RoomKind::Delphi,
        "vault" => RoomKind::Vault,
        "leprechaun hall" | "leprehall" => RoomKind::LeprechaunHall,
        "anthole" => RoomKind::AntHole,
        "cocknest" => RoomKind::CockatriceNest,
        "swamp" => RoomKind::Swamp,
        _ => RoomKind::Ordinary,
    }
}

fn align_of(s: Option<&str>, rng: &mut Rng) -> i32 {
    match s {
        Some("law" | "lawful") => 1,
        Some("neutral") => 0,
        Some("chaos" | "chaotic") => -1,
        Some("noalign" | "unaligned") => -128,
        _ => rng.rn2(3) - 1,
    }
}

// ----- the des API -----

type St = Rc<RefCell<State>>;

fn args(m: MultiValue) -> Vec<Value> {
    m.into_iter().collect()
}

fn level_init(st: &St, v: Vec<Value>) {
    let Some(Value::Table(t)) = v.first() else { return };
    let style = tstr(t, "style").unwrap_or_else(|| "solidfill".into());
    let mut s = st.borrow_mut();
    let s = &mut *s;
    match style.as_str() {
        "mazegrid" => maze::maze_grid(&mut s.level),
        "maze" => maze::make_maze(&mut s.level, &mut s.rng),
        "mines" => {
            let lit = match tint(t, "lit") {
                Some(l) if l >= 0 => l != 0,
                _ => rooms::random_lit(&mut s.rng, s.depth),
            };
            let walled = tbool(t, "walled").unwrap_or(true);
            cave::make_cave(&mut s.level, &mut s.rng, lit, walled);
        }
        _ => {
            let fg = tstr(t, "fg").and_then(|f| f.chars().next()).unwrap_or(' ');
            let lit = tint(t, "lit").map(|l| l > 0);
            for p in Pos::all() {
                s.set_terrain(p, fg, lit);
            }
            if style == "swamp" {
                for p in Pos::all() {
                    if s.rng.rn2(4) == 0 {
                        s.set_terrain(p, 'P', None);
                    }
                }
            }
        }
    }
}

fn level_flags(st: &St, v: Vec<Value>) {
    let mut s = st.borrow_mut();
    for f in v.iter().filter_map(str_of) {
        let flags = &mut s.level.flags;
        match f.trim() {
            "mazelevel" => flags.maze_like = true,
            "noteleport" => flags.no_teleport = true,
            "hardfloor" => flags.hard_floor = true,
            "sokoban" => flags.sokoban = true,
            "graveyard" => flags.graveyard = true,
            "nomongen" => flags.no_monster_generation = true,
            "premapped" => s.out.premapped = true,
            "solidify" => s.out.solidify = true,
            "fumaroles" => s.level.flags.fumaroles = true,
            "nommap" => s.level.flags.no_magic_map = true,
            _ => {}
        }
    }
}

/// `des.map()`. Returns a selection of the map's area.
fn des_map(lua: &Lua, st: &St, v: Vec<Value>) -> mlua::Result<Value> {
    let (text, t) = match v.first() {
        Some(Value::String(s)) => (s.to_string_lossy().to_string(), None),
        Some(Value::Table(t)) => (tstr(t, "map").unwrap_or_default(), Some(t.clone())),
        _ => return Ok(Value::Nil),
    };
    if st.borrow().themed && st.borrow().failed {
        return Ok(Value::Nil);
    }
    let lines: Vec<Vec<char>> = text.trim_start_matches('\n').trim_end_matches('\n').lines().map(|l| l.chars().collect()).collect();
    let h = lines.len() as i32;
    let w = lines.iter().map(|l| l.len()).max().unwrap_or(0) as i32;
    let (xmax, ymax) = (COLNO - 2, ROWNO - 1);
    let given = t.as_ref().and_then(table_coord);
    let aligned = t.as_ref().is_some_and(|t| tstr(t, "halign").is_some() || tstr(t, "valign").is_some());
    if st.borrow().themed && given.is_none() && !aligned {
        let Some((xs, ys)) = themed_map_spot(&mut st.borrow_mut(), &lines, w, h) else {
            st.borrow_mut().failed = true;
            return Ok(Value::Nil);
        };
        return load_map(lua, st, &lines, xs, ys, w, h, t.as_ref().and_then(|t| tfunc(t, "contents")), true);
    }
    let (mut xs, mut ys) = match given {
        Some((x, y)) => (x, y),
        None => {
            let ha = t.as_ref().and_then(|t| tstr(t, "halign")).unwrap_or_else(|| "center".into());
            let va = t.as_ref().and_then(|t| tstr(t, "valign")).unwrap_or_else(|| "center".into());
            let x = match ha.as_str() {
                "left" => 1,
                "half-left" => 2 + (xmax - 2 - w) / 4,
                "half-right" => 2 + (xmax - 2 - w) * 3 / 4,
                "right" => xmax - w - 1,
                _ => 2 + (xmax - 2 - w) / 2,
            };
            let y = match va.as_str() {
                "top" => 1,
                "bottom" => ymax - h,
                _ => 1 + (ymax - 1 - h) / 2,
            };
            (x, y)
        }
    };
    xs = xs.clamp(1, (COLNO - w).max(1));
    ys = ys.clamp(0, (ROWNO - h).max(0));
    load_map(lua, st, &lines, xs, ys, w, h, t.as_ref().and_then(|t| tfunc(t, "contents")), false)
}

/// `lspo_map()` for a themed room: a random spot where the map overwrites
/// nothing but rock, trying 100 times.
fn themed_map_spot(s: &mut State, lines: &[Vec<char>], w: i32, h: i32) -> Option<(i32, i32)> {
    for _ in 0..=100 {
        let xs = 1 + s.rng.rn2((COLNO - 1 - w).max(1));
        let ys = s.rng.rn2((ROWNO - h).max(1));
        if ys < 0 || ys + h > ROWNO {
            return None;
        }
        let mut ok = true;
        'scan: for y in ys - 1..(ys + h).min(ROWNO) + 1 {
            for x in xs - 1..(xs + w).min(COLNO) + 1 {
                let p = Pos::new(x, y);
                if !p.is_ok() {
                    ok = false;
                    break 'scan;
                }
                let inside = y >= ys && y < ys + h && x >= xs && x < xs + w;
                let t = s.level.terrain(p);
                let roomless = s.level.room_at(p).is_none();
                if !inside {
                    if t != Terrain::Stone || !roomless {
                        ok = false;
                        break 'scan;
                    }
                    continue;
                }
                let ch = lines.get((y - ys) as usize).and_then(|r| r.get((x - xs) as usize)).copied().unwrap_or(' ');
                let Some(Some(want)) = map_terrain(ch) else { continue };
                if (t != Terrain::Stone && t != want) || !roomless {
                    ok = false;
                    break 'scan;
                }
            }
        }
        if ok {
            return Some((xs, ys));
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn load_map(lua: &Lua, st: &St, lines: &[Vec<char>], xs: i32, ys: i32, w: i32, h: i32, contents: Option<Function>, themed: bool) -> mlua::Result<Value> {
    let saved = {
        let mut s = st.borrow_mut();
        for (dy, row) in lines.iter().enumerate() {
            for (dx, ch) in row.iter().enumerate() {
                let p = Pos::new(xs + dx as i32, ys + dy as i32);
                s.set_terrain(p, *ch, themed.then_some(false));
            }
        }
        let saved = (s.map_origin, s.frame);
        s.map_origin = Pos::new(xs, ys);
        s.frame = Some(Rect { lo: Pos::new(xs, ys), hi: Pos::new(xs + w - 1, ys + h - 1) });
        saved
    };
    if let Some(f) = contents {
        let size = lua.create_table()?;
        size.set("width", w)?;
        size.set("height", h)?;
        f.call::<()>(size)?;
    }
    if themed {
        let mut s = st.borrow_mut();
        (s.map_origin, s.frame) = saved;
    }
    let mut area = selection::Sel::new(st);
    for y in ys..ys + h {
        for x in xs..xs + w {
            area.set(Pos::new(x, y), true);
        }
    }
    Ok(Value::UserData(lua.create_userdata(area)?))
}

/// `l_push_mkroom_table()`: what a room's `contents` function sees.
fn room_table(lua: &Lua, st: &St, idx: usize) -> mlua::Result<Table> {
    let s = st.borrow();
    let r = &s.level.rooms[idx];
    let t = lua.create_table()?;
    t.set("width", r.hx - r.lx + 1)?;
    t.set("height", r.hy - r.ly + 1)?;
    let region = lua.create_table()?;
    region.set("x1", r.lx)?;
    region.set("y1", r.ly)?;
    region.set("x2", r.hx)?;
    region.set("y2", r.hy)?;
    t.set("region", region)?;
    t.set("lit", r.lit)?;
    t.set("irregular", r.irregular)?;
    t.set("needjoining", !r.unjoined)?;
    t.set("needfill", i32::from(!r.unfilled))?;
    t.set("type", if r.themed { "themed" } else { "ordinary" })?;
    Ok(t)
}

fn des_room(lua: &Lua, st: &St, v: Vec<Value>) -> mlua::Result<bool> {
    let t = match v.first() {
        Some(Value::Table(t)) => t.clone(),
        _ => lua.create_table()?,
    };
    if st.borrow().themed && st.borrow().failed {
        return Ok(false);
    }
    let type_name = tstr(&t, "type").unwrap_or_else(|| "ordinary".into());
    let mut kind = room_kind(&type_name);
    let idx = {
        let mut s = st.borrow_mut();
        let s = &mut *s;
        let chance = tint(&t, "chance").unwrap_or(100);
        if chance != 0 && s.rng.rn2(100) >= chance {
            kind = RoomKind::Ordinary;
        }
        let xalign = match tstr(&t, "xalign").as_deref() {
            Some("left") => 1,
            Some("half-left") => 2,
            Some("center") => 3,
            Some("half-right") => 4,
            Some("right") => 5,
            _ => -1,
        };
        let yalign = match tstr(&t, "yalign").as_deref() {
            Some("top") => 1,
            Some("center") => 3,
            Some("bottom") => 5,
            _ => -1,
        };
        let (x, y) = table_coord(&t).unwrap_or((-1, -1));
        let spec = rooms::VRoom {
            x,
            y,
            w: tint(&t, "w").unwrap_or(-1),
            h: tint(&t, "h").unwrap_or(-1),
            xalign,
            yalign,
            lit: tint(&t, "lit").filter(|l| *l >= 0).map(|l| l != 0),
            kind,
        };
        let parent = s.room_stack.last().copied();
        let made = match parent {
            Some(p) => rooms::create_subroom(&mut s.level, &mut s.rng, p, &spec, s.depth),
            None => rooms::create_room_in(&mut s.level, &mut s.rng, &mut s.rects, &spec, s.depth, s.themed),
        };
        let Some(idx) = made else {
            if s.themed {
                s.failed = true;
            }
            return Ok(false);
        };
        let filled = tint(&t, "filled").map_or(!s.themed, |f| f != 0);
        let r = &mut s.level.rooms[idx];
        r.themed = type_name == "themed";
        r.unfilled = !filled;
        r.unjoined = !tbool(&t, "joined").unwrap_or(true);
        if parent.is_some() {
            s.subrooms.push(idx);
        }
        if kind != RoomKind::Ordinary {
            let r = &s.level.rooms[idx];
            s.out.special_rooms.push(SpecialRoom { at: Pos::new(r.lx, r.ly), hi: Pos::new(r.hx, r.hy), kind, filled: tint(&t, "filled").is_none_or(|f| f != 0) });
        }
        idx
    };
    if let Some(f) = tfunc(&t, "contents") {
        let table = room_table(lua, st, idx)?;
        st.borrow_mut().room_stack.push(idx);
        let result = f.call::<()>(table);
        st.borrow_mut().room_stack.pop();
        result?;
    }
    Ok(true)
}

/// `des.random_corridors()`: join the top-level rooms, leaving subrooms alone.
fn random_corridors(st: &St) {
    let mut s = st.borrow_mut();
    let s = &mut *s;
    let top: Vec<usize> = (0..s.level.rooms.len()).filter(|r| !s.subrooms.contains(r)).collect();
    rooms::join_room_list(&mut s.level, &mut s.rng, s.depth, &top);
}

/// `des.corridor({ srcroom, srcdoor, srcwall, destroom, destdoor, destwall })`
/// (`create_corridor()`): dig from one room's door to another's; a
/// `srcroom` of -1 joins all the rooms instead.
fn des_corridor(st: &St, v: Vec<Value>) {
    let Some(Value::Table(t)) = v.first() else { return };
    let src_room = tint(t, "srcroom").unwrap_or(-1);
    if src_room == -1 {
        random_corridors(st);
        return;
    }
    let wall = |key: &str| match tstr(t, key).as_deref().unwrap_or("all") {
        "north" => Some(Dir::N),
        "south" => Some(Dir::S),
        "west" => Some(Dir::W),
        "east" => Some(Dir::E),
        _ => None,
    };
    let (Some(src_wall), Some(dest_wall)) = (wall("srcwall"), wall("destwall")) else { return };
    let (src_door, dest_room, dest_door) = (tint(t, "srcdoor").unwrap_or(0), tint(t, "destroom").unwrap_or(-1), tint(t, "destdoor").unwrap_or(0));
    let mut s = st.borrow_mut();
    let s = &mut *s;
    let top: Vec<usize> = (0..s.level.rooms.len()).filter(|r| !s.subrooms.contains(r)).collect();
    let room = |i: i32| usize::try_from(i).ok().and_then(|i| top.get(i).copied());
    let Some(org) = room(src_room).and_then(|r| search_door(&s.level, r, src_wall, src_door)) else { return };
    let Some(dest) = room(dest_room).and_then(|r| search_door(&s.level, r, dest_wall, dest_door)) else { return };
    let (sx, sy) = src_wall.delta();
    let (dx, dy) = dest_wall.delta();
    rooms::dig_corridor(&mut s.level, &mut s.rng, org.offset(sx, sy), dest.offset(dx, dy), false);
}

/// `search_door()`: the `cnt`th door (from 0) along a room's wall.
fn search_door(level: &Level, room: usize, wall: Dir, mut cnt: i32) -> Option<Pos> {
    let r = level.rooms.get(room)?;
    let (mut p, step) = match wall {
        Dir::S => (Pos::new(r.lx, r.hy + 1), (1, 0)),
        Dir::N => (Pos::new(r.lx, r.ly - 1), (1, 0)),
        Dir::E => (Pos::new(r.hx + 1, r.ly), (0, 1)),
        _ => (Pos::new(r.lx - 1, r.ly), (0, 1)),
    };
    while p.x <= r.hx + 1 && p.y <= r.hy + 1 {
        if matches!(level.terrain(p), Terrain::Door(_) | Terrain::SecretDoor) {
            if cnt <= 0 {
                return Some(p);
            }
            cnt -= 1;
        }
        p = p.offset(step.0, step.1);
    }
    None
}

fn des_door(st: &St, v: Vec<Value>) {
    let mut s = st.borrow_mut();
    let s = &mut *s;
    let (state, pos, wall) = match v.first() {
        Some(Value::Table(t)) => (tstr(t, "state").unwrap_or_else(|| "random".into()), table_coord(t), tstr(t, "wall")),
        Some(Value::String(st_)) => (st_.to_string_lossy().to_string(), trailing_pos(&v, 1), None),
        _ => ("random".into(), None, None),
    };
    if let Some((x, y)) = pos {
        let p = s.abs(x, y);
        let t = door_terrain(&state, &mut s.rng);
        s.level.set_terrain(p, t);
        for r in s.level.rooms.iter_mut() {
            if r.contains_with_walls(p) && !r.contains(p) && !r.doors.contains(&p) {
                r.doors.push(p);
            }
        }
        return;
    }
    let Some(&room) = s.room_stack.last() else { return };
    let r = s.level.rooms[room].clone();
    let walls: Vec<&str> = match wall.as_deref() {
        Some("all") => vec!["north", "south", "east", "west"],
        Some(w @ ("north" | "south" | "east" | "west")) => vec![w],
        _ => vec![["north", "south", "east", "west"][s.rng.rn2(4) as usize]],
    };
    for w in walls {
        let p = match w {
            "north" => Pos::new(s.rng.rn1(r.hx - r.lx + 1, r.lx), r.ly - 1),
            "south" => Pos::new(s.rng.rn1(r.hx - r.lx + 1, r.lx), r.hy + 1),
            "west" => Pos::new(r.lx - 1, s.rng.rn1(r.hy - r.ly + 1, r.ly)),
            _ => Pos::new(r.hx + 1, s.rng.rn1(r.hy - r.ly + 1, r.ly)),
        };
        let t = door_terrain(&state, &mut s.rng);
        s.level.set_terrain(p, t);
        s.level.rooms[room].doors.push(p);
    }
}

fn des_stair(st: &St, v: Vec<Value>, ladder: bool) {
    let mut s = st.borrow_mut();
    let (dir, pos) = match v.first() {
        Some(Value::Table(t)) => (tstr(t, "dir").unwrap_or_else(|| "down".into()), table_coord(t)),
        Some(Value::String(d)) => (d.to_string_lossy().to_string(), trailing_pos(&v, 1)),
        _ => ("down".into(), None),
    };
    let up = dir == "up";
    let p = match pos {
        Some((x, y)) => Some(s.abs(x, y)),
        None => {
            let area = s.area();
            s.random_spot(area, |l, p| l.terrain(p).is_floor() && l.stair_at(p).is_none())
        }
    };
    let Some(p) = p else { return };
    s.level.set_terrain(p, if ladder { Terrain::Ladder { up } } else { Terrain::Stairs { up } });
    s.level.stairs.retain(|x| x.pos != p);
    s.level.stairs.push(Stairway { pos: p, up, ladder, dest: None });
}

fn region_rect(s: &State, t: &Table, key: &str, islev: bool) -> Option<Rect> {
    let r = table_rect(t, key)?;
    let (a, b) = if islev { (Pos::new(r[0], r[1]), Pos::new(r[2], r[3])) } else { (s.abs(r[0], r[1]), s.abs(r[2], r[3])) };
    Some(Rect { lo: Pos::new(a.x.min(b.x), a.y.min(b.y)), hi: Pos::new(a.x.max(b.x), a.y.max(b.y)) })
}

fn des_levregion(st: &St, v: Vec<Value>) {
    let Some(Value::Table(t)) = v.first() else { return };
    let mut s = st.borrow_mut();
    let Some((area, exclude)) = lregion_boxes(&s, t) else { return };
    let kind = tstr(t, "type").unwrap_or_else(|| "stair-up".into());
    let name = tstr(t, "name");
    s.out.regions.push(LevRegion { kind, area, exclude, name });
}

fn light(s: &mut State, cells: &[Pos], lit: bool) {
    for p in cells {
        for q in std::iter::once(*p).chain(p.neighbors()) {
            if let Some(c) = s.level.cells.get_mut(q) {
                if q == *p || c.terrain.is_wall() || c.terrain.is_door() {
                    c.lit = lit;
                }
            }
        }
    }
}

fn des_region(lua: &Lua, st: &St, v: Vec<Value>) -> mlua::Result<()> {
    if let Some(sel) = v.first().and_then(as_sel) {
        let lit = v.get(1).and_then(str_of).as_deref() != Some("unlit");
        light(&mut st.borrow_mut(), &sel.points(), lit);
        return Ok(());
    }
    let Some(Value::Table(t)) = v.first().cloned() else { return Ok(()) };
    let rect = {
        let s = st.borrow();
        match t.get::<Value>("region").ok().as_ref().and_then(as_sel) {
            Some(sel) => {
                let pts = sel.points();
                let lo = Pos::new(pts.iter().map(|p| p.x).min().unwrap_or(1), pts.iter().map(|p| p.y).min().unwrap_or(1));
                let hi = Pos::new(pts.iter().map(|p| p.x).max().unwrap_or(1), pts.iter().map(|p| p.y).max().unwrap_or(1));
                Some(Rect { lo, hi })
            }
            None => region_rect(&s, &t, "region", tbool(&t, "region_islev").unwrap_or(false)),
        }
    };
    let Some(rect) = rect else { return Ok(()) };
    let lit = match tint(&t, "lit") {
        Some(l) if l >= 0 => l != 0,
        _ => {
            let mut s = st.borrow_mut();
            let depth = s.depth;
            rooms::random_lit(&mut s.rng, depth)
        }
    };
    let type_name = tstr(&t, "type").unwrap_or_else(|| "ordinary".into());
    let kind = room_kind(&type_name);
    let contents = tfunc(&t, "contents");
    let irregular = tbool(&t, "irregular").unwrap_or(false);
    let themed_mode = st.borrow().themed;
    if !irregular {
        light(&mut st.borrow_mut(), &rect.cells().collect::<Vec<_>>(), lit);
    }
    if kind == RoomKind::Ordinary && contents.is_none() && !irregular && !themed_mode {
        return Ok(());
    }
    let idx = {
        let mut s = st.borrow_mut();
        let idx = s.level.rooms.len();
        let cells: Vec<Pos> = if irregular { flood_room(&mut s, rect.lo, lit) } else { rect.cells().collect() };
        let (lo, hi) = bounds(&cells).unwrap_or((rect.lo, rect.hi));
        let doors: Vec<Pos> = Rect { lo: lo.offset(-1, -1), hi: hi.offset(1, 1) }
            .cells()
            .filter(|p| s.level.terrain(*p).is_door() && p.neighbors().any(|q| cells.contains(&q)))
            .collect();
        s.level.rooms.push(Room {
            lx: lo.x,
            ly: lo.y,
            hx: hi.x,
            hy: hi.y,
            lit,
            kind,
            doors,
            themed: type_name == "themed",
            unfilled: !tint(&t, "filled").is_some_and(|f| f != 0),
            unjoined: !tbool(&t, "joined").unwrap_or(true),
            irregular,
            ..Default::default()
        });
        for p in &cells {
            if let Some(c) = s.level.cells.get_mut(*p) {
                if irregular || c.terrain.is_floor() || matches!(c.terrain, Terrain::Altar | Terrain::Fountain | Terrain::Throne | Terrain::Sink) {
                    c.room = Some(idx as u8);
                }
            }
        }
        if !themed_mode {
            s.subrooms.push(idx);
        }
        if kind != RoomKind::Ordinary {
            let filled = tbool(&t, "filled").unwrap_or(false);
            s.out.special_rooms.push(SpecialRoom { at: lo, hi, kind, filled });
        }
        idx
    };
    if let Some(f) = contents {
        let table = room_table(lua, st, idx)?;
        st.borrow_mut().room_stack.push(idx);
        let r = f.call::<()>(table);
        st.borrow_mut().room_stack.pop();
        r?;
    }
    Ok(())
}

fn bounds(cells: &[Pos]) -> Option<(Pos, Pos)> {
    let lo = Pos::new(cells.iter().map(|p| p.x).min()?, cells.iter().map(|p| p.y).min()?);
    let hi = Pos::new(cells.iter().map(|p| p.x).max()?, cells.iter().map(|p| p.y).max()?);
    Some((lo, hi))
}

/// `flood_fill_rm()` with `anyroom`: the floor connected to `start`, lit
/// along with the walls around it.
fn flood_room(s: &mut State, start: Pos, lit: bool) -> Vec<Pos> {
    let fg = s.level.terrain(start);
    let mut out = Vec::new();
    let mut seen = vec![start];
    let mut stack = vec![start];
    while let Some(p) = stack.pop() {
        if !p.is_ok() || s.level.terrain(p) != fg {
            continue;
        }
        out.push(p);
        if let Some(c) = s.level.cells.get_mut(p) {
            c.lit = lit;
        }
        for q in p.neighbors() {
            let t = s.level.terrain(q);
            if lit && (t.is_wall() || t.is_door() || t == Terrain::SecretDoor) {
                if let Some(c) = s.level.cells.get_mut(q) {
                    c.lit = true;
                }
            }
        }
        for q in [p.offset(1, 0), p.offset(-1, 0), p.offset(0, 1), p.offset(0, -1)] {
            if !seen.contains(&q) {
                seen.push(q);
                stack.push(q);
            }
        }
    }
    out
}

fn des_terrain(st: &St, v: Vec<Value>) {
    let mut s = st.borrow_mut();
    let s = &mut *s;
    let ch = v.iter().rev().find_map(str_of).and_then(|c| c.chars().next());
    if let Some(sel) = v.first().and_then(as_sel) {
        if let Some(c) = ch {
            for p in sel.points() {
                s.set_terrain(p, c, None);
            }
        }
        return;
    }
    match v.first() {
        Some(Value::Table(t)) => {
            let typ = tstr(t, "typ").and_then(|c| c.chars().next()).or(ch);
            let lit = tint(t, "lit").map(|l| l > 0);
            if let Some(sel) = t.get::<Value>("selection").ok().as_ref().and_then(as_sel) {
                if let Some(c) = typ {
                    for p in sel.points() {
                        s.set_terrain(p, c, lit);
                    }
                }
            } else if let (Some((x, y)), Some(c)) = (table_coord(t).or_else(|| coord_of(&Value::Table(t.clone()))), typ) {
                let p = s.abs(x, y);
                s.set_terrain(p, c, lit);
            }
        }
        _ => {
            if let (Some((x, y)), Some(c)) = (trailing_pos(&v, 0), ch) {
                let p = s.abs(x, y);
                s.set_terrain(p, c, None);
            }
        }
    }
}

fn des_replace_terrain(st: &St, v: Vec<Value>) {
    let Some(Value::Table(t)) = v.first() else { return };
    let mut s = st.borrow_mut();
    let s = &mut *s;
    let cells: Vec<Pos> = match t.get::<Value>("selection").ok().as_ref().and_then(as_sel) {
        Some(sel) => sel.points(),
        None => match region_rect(s, t, "region", false) {
            Some(r) => r.cells().collect(),
            None => Pos::all().collect(),
        },
    };
    let from = tstr(t, "fromterrain").and_then(|c| c.chars().next()).unwrap_or('.');
    let to = tstr(t, "toterrain").and_then(|c| c.chars().next()).unwrap_or('.');
    let chance = tint(t, "chance").unwrap_or(100);
    for p in cells {
        if terrain_matches(from, s.level.terrain(p)) && s.rng.rn2(100) < chance {
            if to == 'A' && s.level.terrain(p) == Terrain::SecretDoor {
                continue;
            }
            s.set_terrain(p, to, None);
        }
    }
}

fn des_feature(st: &St, v: Vec<Value>) {
    let mut s = st.borrow_mut();
    let (name, pos) = match v.first() {
        Some(Value::Table(t)) => (tstr(t, "type").unwrap_or_else(|| "fountain".into()), table_coord(t)),
        Some(Value::String(n)) => (n.to_string_lossy().to_string(), trailing_pos(&v, 1)),
        _ => return,
    };
    let t = match name.as_str() {
        "fountain" => Terrain::Fountain,
        "sink" => Terrain::Sink,
        "throne" => Terrain::Throne,
        "tree" => Terrain::Tree,
        "pool" => Terrain::Pool,
        "ice" => Terrain::Ice,
        _ => return,
    };
    let p = match pos {
        Some((x, y)) => Some(s.abs(x, y)),
        None => {
            let area = s.area();
            s.random_spot(area, |l, p| l.terrain(p) == Terrain::Room)
        }
    };
    if let Some(p) = p {
        s.level.set_terrain(p, t);
    }
}

fn des_altar(st: &St, v: Vec<Value>) {
    let mut s = st.borrow_mut();
    let s = &mut *s;
    let (pos, align, high) = match v.first() {
        Some(Value::Table(t)) => (table_coord(t), tstr(t, "align"), tstr(t, "type").as_deref() == Some("sanctum")),
        _ => (None, None, false),
    };
    let align = align_of(align.as_deref(), &mut s.rng);
    let p = match pos {
        Some((x, y)) => Some(s.abs(x, y)),
        None => {
            let area = s.area();
            s.random_spot(area, |l, p| l.terrain(p) == Terrain::Room)
        }
    };
    if let Some(p) = p {
        s.level.add_altar(p, align);
        if let Some(a) = s.level.altars.iter_mut().find(|a| a.pos == p) {
            a.high = high;
        }
    }
}

fn des_engraving(st: &St, v: Vec<Value>) {
    let mut s = st.borrow_mut();
    let (pos, text, kind) = match v.first() {
        Some(Value::Table(t)) if tstr(t, "text").is_some() => {
            (table_coord(t), tstr(t, "text"), tstr(t, "type").and_then(|k| EngraveKind::from_script(&k)))
        }
        _ => {
            let strings: Vec<String> = v.iter().filter_map(str_of).collect();
            let kind = if strings.len() > 1 { EngraveKind::from_script(&strings[0]) } else { None };
            (trailing_pos(&v, 0), strings.last().cloned(), kind)
        }
    };
    let Some(text) = text else { return };
    let kind = kind.unwrap_or_default();
    let p = match pos {
        Some((x, y)) => Some(s.abs(x, y)),
        None => {
            let area = s.area();
            s.random_spot(area, |l, p| l.terrain(p).is_floor())
        }
    };
    if let Some(p) = p {
        s.level.engravings.retain(|e| e.pos != p);
        s.level.engravings.push(Engraving { pos: p, text, kind });
    }
}

fn des_grave(st: &St, v: Vec<Value>) {
    let mut s = st.borrow_mut();
    let (pos, text) = match v.first() {
        Some(Value::Table(t)) => (table_coord(t), tstr(t, "text")),
        _ => (trailing_pos(&v, 0), None),
    };
    let p = match pos {
        Some((x, y)) => Some(s.abs(x, y)),
        None => {
            let area = s.area();
            s.random_spot(area, |l, p| l.terrain(p) == Terrain::Room)
        }
    };
    if let Some(p) = p {
        s.level.set_terrain(p, Terrain::Grave);
        if let Some(text) = text {
            s.level.engravings.push(Engraving { pos: p, text, kind: EngraveKind::Headstone });
        }
    }
}

fn des_non_diggable(st: &St, v: Vec<Value>) {
    let mut s = st.borrow_mut();
    let cells: Vec<Pos> = match v.first() {
        Some(val) if as_sel(val).is_some() => as_sel(val).expect("selection").points(),
        Some(Value::Table(t)) => match table_rect(t, "region").or_else(|| {
            let v: Vec<i32> = (1..=4).filter_map(|i| t.get::<Value>(i).ok().as_ref().and_then(int_of)).collect();
            (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
        }) {
            Some(r) => {
                let (a, b) = (s.abs(r[0], r[1]), s.abs(r[2], r[3]));
                Rect { lo: a, hi: b }.cells().collect()
            }
            None => Vec::new(),
        },
        _ => Pos::all().collect(),
    };
    for p in cells {
        if let Some(c) = s.level.cells.get_mut(p) {
            c.nondiggable = true;
        }
    }
}

fn des_mazewalk(st: &St, v: Vec<Value>) {
    let mut s = st.borrow_mut();
    let s = &mut *s;
    let pos = match v.first() {
        Some(Value::Table(t)) => table_coord(t),
        _ => trailing_pos(&v, 0),
    };
    let Some((x, y)) = pos else { return };
    let mut p = s.abs(x, y);
    let dir = v.iter().filter_map(str_of).next().or_else(|| match v.first() {
        Some(Value::Table(t)) => tstr(t, "dir"),
        _ => None,
    });
    // The walk starts one step into the maze from the given square.
    p = match dir.as_deref() {
        Some("north") => p.offset(0, -1),
        Some("south") => p.offset(0, 1),
        Some("east") => p.offset(1, 0),
        Some("west") => p.offset(-1, 0),
        _ => p,
    };
    s.level.set_terrain(p, Terrain::Corridor);
    maze::maze_walk(&mut s.level, &mut s.rng, p);
}

/// `create_drawbridge()`: the span at `x,y` over the moat, its portcullis
/// in the wall one step toward `dir`.
fn des_drawbridge(st: &St, v: Vec<Value>) {
    let Some(Value::Table(t)) = v.first() else { return };
    let mut s = st.borrow_mut();
    let s = &mut *s;
    let Some((x, y)) = table_coord(t) else { return };
    let span = s.abs(x, y);
    let dir = match tstr(t, "dir").as_deref() {
        Some("north") => (0, -1),
        Some("south") => (0, 1),
        Some("east") => (1, 0),
        Some("west") => (-1, 0),
        _ => [(0, -1), (0, 1), (1, 0), (-1, 0)][s.rng.rn2(4) as usize],
    };
    let wall = span.offset(dir.0, dir.1);
    if !s.level.terrain(wall).is_wall() {
        return;
    }
    let open = match tstr(t, "state").as_deref() {
        Some("open") => true,
        Some("closed") => false,
        _ => s.rng.rn2(2) == 0,
    };
    let under = match s.level.terrain(span) {
        Terrain::Lava => Terrain::Lava,
        Terrain::Ice => Terrain::Ice,
        _ => Terrain::Moat,
    };
    s.level.set_terrain(span, if open { Terrain::Drawbridge } else { under });
    s.level.set_terrain(wall, if open { Terrain::Door(DoorState::NoDoor) } else { Terrain::DrawbridgeWall });
    if let Some(c) = s.level.cells.get_mut(wall) {
        c.nondiggable = true;
    }
    s.level.drawbridges.retain(|d| d.span != span);
    s.level.drawbridges.push(Drawbridge { span, wall, under });
}

/// The `region` and `exclude` boxes of a level region, each absolute when
/// its `_islev` flag is set.
fn lregion_boxes(s: &State, t: &Table) -> Option<(Rect, Option<Rect>)> {
    let area = region_rect(s, t, "region", tbool(t, "region_islev").unwrap_or(false))?;
    let exclude = region_rect(s, t, "exclude", tbool(t, "exclude_islev").unwrap_or(false));
    Some((area, exclude))
}

/// `des.teleport_region()`: where level teleports and falls arrive.
fn des_teleport_region(st: &St, v: Vec<Value>) {
    let Some(Value::Table(t)) = v.first() else { return };
    let mut s = st.borrow_mut();
    let Some((area, exclude)) = lregion_boxes(&s, t) else { return };
    let up = match tstr(t, "dir").as_deref() {
        Some("up") => Some(true),
        Some("down") => Some(false),
        _ => None,
    };
    s.level.tele_regions.push(TeleRegion { up, lo: area.lo, hi: area.hi, exclude: exclude.map(|r| (r.lo, r.hi)) });
}

/// `des.exclusion()`.
fn des_exclusion(st: &St, v: Vec<Value>) {
    let Some(Value::Table(t)) = v.first() else { return };
    let mut s = st.borrow_mut();
    let kind = match tstr(t, "type").as_deref() {
        Some("teleport-up") => ExclusionKind::TeleportUp,
        Some("teleport-down") => ExclusionKind::TeleportDown,
        Some("monster-generation") => ExclusionKind::MonsterGeneration,
        _ => ExclusionKind::Teleport,
    };
    let Some(r) = region_rect(&s, t, "region", false) else { return };
    s.level.exclusions.push(Exclusion { kind, lo: r.lo, hi: r.hi });
}

/// `des.non_passwall()`: squares phasing creatures cannot enter.
fn des_non_passwall(st: &St, v: Vec<Value>) {
    let mut s = st.borrow_mut();
    let cells: Vec<Pos> = match v.first() {
        Some(val) if as_sel(val).is_some() => as_sel(val).expect("selection").points(),
        Some(Value::Table(t)) => match region_rect(&s, t, "region", false) {
            Some(r) => r.cells().collect(),
            None => Vec::new(),
        },
        _ => Pos::all().collect(),
    };
    for p in cells {
        if let Some(c) = s.level.cells.get_mut(p) {
            c.nopasswall = true;
        }
    }
}

/// `des.gas_cloud()`: a selection of fog lasts until dispersed; a single
/// square of gas thins out like a scroll's.
fn des_gas_cloud(st: &St, v: Vec<Value>) {
    let Some(Value::Table(t)) = v.first() else { return };
    let mut s = st.borrow_mut();
    let damage = tint(t, "damage").unwrap_or(0);
    let ttl = tint(t, "ttl").filter(|t| *t > -2);
    let (cells, default_ttl) = match t.get::<Value>("selection").ok().as_ref().and_then(as_sel) {
        Some(sel) => (sel.points(), -1),
        None => {
            let Some((x, y)) = table_coord(t) else { return };
            let p = s.abs(x, y);
            let ttl = s.rng.rn1(3, 4);
            (vec![p], ttl)
        }
    };
    if cells.is_empty() {
        return;
    }
    s.level.clouds.push(GasCloud { cells, ttl: ttl.unwrap_or(default_ttl), damage, by_hero: false });
}

fn monster_spec(st: &St, v: Vec<Value>) -> mlua::Result<()> {
    let mut spec = MonsterSpec { area: st.borrow().area(), ..Default::default() };
    let mut inventory = None;
    match v.first() {
        Some(Value::String(s)) => {
            spec.what = Some(s.to_string_lossy().to_string());
            spec.pos = trailing_pos(&v, 1).map(|(x, y)| st.borrow().abs(x, y));
        }
        Some(Value::Table(t)) => {
            spec.what = tstr(t, "id").or_else(|| tstr(t, "class"));
            spec.pos = table_coord(t).map(|(x, y)| st.borrow().abs(x, y));
            spec.peaceful = tbool(t, "peaceful");
            spec.asleep = tbool(t, "asleep");
            spec.waiting = tbool(t, "waiting").unwrap_or(false);
            spec.name = tstr(t, "name");
            spec.female = tbool(t, "female");
            spec.invisible = tbool(t, "invisible").unwrap_or(false);
            spec.align = tstr(t, "align").filter(|a| a != "random").map(|a| align_of(Some(&a), &mut st.borrow_mut().rng));
            inventory = tfunc(t, "inventory");
        }
        _ => {}
    }
    if let Some(f) = inventory {
        st.borrow_mut().collect.push(Vec::new());
        let r = f.call::<()>(());
        spec.inventory = st.borrow_mut().collect.pop().unwrap_or_default();
        r?;
    }
    st.borrow_mut().out.monsters.push(spec);
    Ok(())
}

fn object_spec(lua: &Lua, st: &St, v: Vec<Value>) -> mlua::Result<Value> {
    let mut spec = ObjectSpec { area: st.borrow().area(), ..Default::default() };
    let mut contents = None;
    match v.first() {
        Some(Value::String(s)) => {
            spec.what = Some(s.to_string_lossy().to_string());
            spec.pos = trailing_pos(&v, 1).map(|(x, y)| st.borrow().abs(x, y));
        }
        Some(Value::Table(t)) => {
            spec.what = tstr(t, "id").or_else(|| tstr(t, "class"));
            spec.pos = table_coord(t).map(|(x, y)| st.borrow().abs(x, y));
            spec.buc = tstr(t, "buc");
            spec.spe = tint(t, "spe");
            spec.quantity = tint(t, "quantity");
            spec.montype = tstr(t, "montype");
            spec.name = tstr(t, "name");
            spec.locked = tbool(t, "locked").or(match tstr(t, "olocked").as_deref() {
                Some("yes") => Some(true),
                Some("no") => Some(false),
                _ => None,
            });
            spec.buried = tbool(t, "buried").unwrap_or(false);
            spec.lit = tbool(t, "lit");
            contents = tfunc(t, "contents");
        }
        _ => {}
    }
    if spec.pos.is_none() && (spec.buried || contents.is_some()) {
        let mut s = st.borrow_mut();
        spec.pos = s.random_spot(spec.area, |l, p| l.terrain(p).is_walkable() && !l.terrain(p).is_liquid());
    }
    if let Some(f) = contents {
        let me = lua.create_userdata(ObjRef { st: st.clone(), at: ObjAt::Own(RefCell::new(spec.clone())) })?;
        st.borrow_mut().collect.push(Vec::new());
        let r = f.call::<()>(me);
        spec.contents = Some(st.borrow_mut().collect.pop().unwrap_or_default());
        r?;
    }
    let at = {
        let mut s = st.borrow_mut();
        let top = s.collect.is_empty();
        s.push_object(spec.clone());
        if top {
            ObjAt::Top(s.out.objects.len() - 1)
        } else {
            ObjAt::Own(RefCell::new(spec))
        }
    };
    Ok(Value::UserData(lua.create_userdata(ObjRef { st: st.clone(), at })?))
}

/// Where an object handle's spec lives.
enum ObjAt {
    /// A level object, by index in the script's object list.
    Top(usize),
    /// Not on the level (yet): `obj.new()`, or a container's contents.
    Own(RefCell<ObjectSpec>),
}

/// The object values `des.object()` and `obj.new()` hand to scripts.
struct ObjRef {
    st: St,
    at: ObjAt,
}

impl ObjRef {
    fn with<R>(&self, f: impl FnOnce(&mut ObjectSpec) -> R) -> R {
        match &self.at {
            ObjAt::Top(i) => f(&mut self.st.borrow_mut().out.objects[*i]),
            ObjAt::Own(spec) => f(&mut spec.borrow_mut()),
        }
    }
}

impl mlua::UserData for ObjRef {
    fn add_methods<M: mlua::UserDataMethods<Self>>(m: &mut M) {
        m.add_method("totable", |lua, this, ()| {
            let t = lua.create_table()?;
            let (pos, what) = this.with(|s| (s.pos, s.what.clone()));
            let p = pos.unwrap_or(Pos::new(0, 0));
            t.set("ox", p.x)?;
            t.set("oy", p.y)?;
            if let Some(w) = what {
                t.set("otyp_name", w)?;
            }
            Ok(t)
        });
        m.add_method("class", |lua, this, ()| {
            let t = lua.create_table()?;
            let what = this.with(|s| s.what.clone()).unwrap_or_default().to_lowercase();
            if let Some(m) = this.st.borrow().materials.get(&what) {
                t.set("material", m.clone())?;
            }
            Ok(t)
        });
        m.add_method("addcontent", |_, this, other: mlua::AnyUserData| {
            let item = other.borrow::<ObjRef>()?.with(|s| s.clone());
            this.with(|s| s.extra.push(item));
            Ok(())
        });
        m.add_method("start_timer", |_, this, (name, when): (String, i32)| {
            if name == "zombify-mon" {
                this.with(|s| s.zombify = Some(when));
            }
            Ok(())
        });
        m.add_method("stop_timer", |_, _, _: MultiValue| Ok(()));
    }
}

fn trap_spec(st: &St, v: Vec<Value>) {
    let mut s = st.borrow_mut();
    let (kind, pos) = match v.first() {
        Some(Value::String(k)) => (Some(k.to_string_lossy().to_string()), trailing_pos(&v, 1)),
        Some(Value::Table(t)) => (tstr(t, "type"), table_coord(t)),
        _ => (None, None),
    };
    let (seen, spider, dest) = match v.first() {
        Some(Value::Table(t)) => (
            tbool(t, "seen").unwrap_or(false),
            tbool(t, "spider_on_web").unwrap_or(false),
            t.get::<Value>("teledest").ok().as_ref().and_then(coord_of).map(|(x, y)| s.abs(x, y)),
        ),
        _ => (false, false, None),
    };
    let pos = pos.map(|(x, y)| s.abs(x, y));
    let area = s.area();
    if let (Some(k), Some(p)) = (kind.as_deref().and_then(TrapKind::from_name), pos) {
        let mut rng = s.rng.clone();
        s.level.add_trap_rng(k, p, &mut rng);
        s.rng = rng;
        if let Some(t) = s.level.trap_at_mut(p) {
            t.seen |= seen;
            t.dest = dest;
        }
        if spider && k == TrapKind::Web {
            s.out.monsters.push(MonsterSpec { what: Some("giant spider".into()), pos: Some(p), ..Default::default() });
        }
        return;
    }
    s.out.traps.push(TrapSpec { kind, pos, area, seen, dest, spider });
}

fn gold_spec(st: &St, v: Vec<Value>) {
    let mut s = st.borrow_mut();
    let (amount, pos) = match v.first() {
        Some(Value::Table(t)) => (tint(t, "amount"), table_coord(t)),
        Some(val) => (int_of(val), trailing_pos(&v, 1)),
        None => (None, None),
    };
    let pos = pos.map(|(x, y)| s.abs(x, y));
    let area = s.area();
    s.out.gold.push(GoldSpec { amount, pos, area });
}

fn noop_table(lua: &Lua) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    let mt = lua.create_table()?;
    mt.set("__index", lua.create_function(|lua, (_t, _k): (Table, Value)| lua.create_function(|_, _: MultiValue| Ok(())))?)?;
    let _ = t.set_metatable(Some(mt));
    Ok(t)
}

fn install(lua: &Lua, st: &St, hero: &HeroInfo, key: LevelKey) -> mlua::Result<()> {
    let des = noop_table(lua)?;
    macro_rules! des_fn {
        ($name:literal, $body:expr) => {{
            let s = st.clone();
            let f = $body;
            des.set($name, lua.create_function(move |lua, a: MultiValue| f(lua, &s, args(a)))?)?;
        }};
    }
    des_fn!("level_init", |_: &Lua, s: &St, v| -> mlua::Result<()> { level_init(s, v); Ok(()) });
    des_fn!("level_flags", |_: &Lua, s: &St, v| -> mlua::Result<()> { level_flags(s, v); Ok(()) });
    des_fn!("map", |lua: &Lua, s: &St, v| des_map(lua, s, v));
    des_fn!("room", |lua: &Lua, s: &St, v| des_room(lua, s, v));
    des_fn!("random_corridors", |_: &Lua, s: &St, _v| -> mlua::Result<()> { random_corridors(s); Ok(()) });
    des_fn!("corridor", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_corridor(s, v); Ok(()) });
    des_fn!("door", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_door(s, v); Ok(()) });
    des_fn!("stair", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_stair(s, v, false); Ok(()) });
    des_fn!("ladder", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_stair(s, v, true); Ok(()) });
    des_fn!("levregion", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_levregion(s, v); Ok(()) });
    des_fn!("region", |lua: &Lua, s: &St, v| des_region(lua, s, v));
    des_fn!("terrain", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_terrain(s, v); Ok(()) });
    des_fn!("replace_terrain", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_replace_terrain(s, v); Ok(()) });
    des_fn!("feature", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_feature(s, v); Ok(()) });
    des_fn!("altar", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_altar(s, v); Ok(()) });
    des_fn!("engraving", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_engraving(s, v); Ok(()) });
    des_fn!("grave", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_grave(s, v); Ok(()) });
    des_fn!("non_diggable", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_non_diggable(s, v); Ok(()) });
    des_fn!("wallify", |_: &Lua, s: &St, _v| -> mlua::Result<()> { s.borrow_mut().level.fix_walls(); Ok(()) });
    des_fn!("mazewalk", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_mazewalk(s, v); Ok(()) });
    des_fn!("drawbridge", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_drawbridge(s, v); Ok(()) });
    des_fn!("teleport_region", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_teleport_region(s, v); Ok(()) });
    des_fn!("exclusion", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_exclusion(s, v); Ok(()) });
    des_fn!("non_passwall", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_non_passwall(s, v); Ok(()) });
    des_fn!("gas_cloud", |_: &Lua, s: &St, v| -> mlua::Result<()> { des_gas_cloud(s, v); Ok(()) });
    des_fn!("monster", |_: &Lua, s: &St, v| monster_spec(s, v));
    des_fn!("object", |lua: &Lua, s: &St, v| object_spec(lua, s, v));
    des_fn!("trap", |_: &Lua, s: &St, v| -> mlua::Result<()> { trap_spec(s, v); Ok(()) });
    des_fn!("gold", |_: &Lua, s: &St, v| -> mlua::Result<()> { gold_spec(s, v); Ok(()) });
    des_fn!("message", |_: &Lua, s: &St, v: Vec<Value>| -> mlua::Result<()> {
        if let Some(m) = v.first().and_then(str_of) {
            s.borrow_mut().out.messages.push(m);
        }
        Ok(())
    });
    lua.globals().set("des", des)?;

    let nh = noop_table(lua)?;
    let s = st.clone();
    nh.set("rn2", lua.create_function(move |_, n: i32| Ok(s.borrow_mut().rng.rn2(n)))?)?;
    let s = st.clone();
    nh.set(
        "random",
        lua.create_function(move |_, (a, b): (i32, Option<i32>)| {
            let mut s = s.borrow_mut();
            Ok(match b {
                Some(range) => a + s.rng.rn2(range),
                None => s.rng.rn2(a),
            })
        })?,
    )?;
    let depth = st.borrow().depth;
    nh.set("level_difficulty", lua.create_function(move |_, ()| Ok(depth))?)?;
    nh.set("is_genocided", lua.create_function(|_, _: Value| Ok(false))?)?;
    let (room, fill) = (hero.theme_room.clone(), hero.theme_fill.clone());
    nh.set("debug_themerm", lua.create_function(move |_, fill_wanted: Option<bool>| Ok(if fill_wanted.unwrap_or(false) { fill.clone() } else { room.clone() }))?)?;
    nh.set("eckey", lua.create_function(|_, _: MultiValue| Ok(String::new()))?)?;
    let s = st.clone();
    nh.set(
        "start_timer_at",
        lua.create_function(move |_, (x, y, name, when): (i32, i32, String, i32)| {
            let mut s = s.borrow_mut();
            if name == "melt-ice" {
                let p = s.abs(x, y);
                s.out.ice_timers.push((p, when));
            }
            Ok(())
        })?,
    )?;
    let s = st.clone();
    nh.set(
        "pline",
        lua.create_function(move |_, m: Value| {
            if let Some(m) = str_of(&m) {
                s.borrow_mut().out.messages.push(m);
            }
            Ok(())
        })?,
    )?;
    lua.globals().set("nh", nh)?;

    let nhc = lua.create_table()?;
    nhc.set("COLNO", COLNO)?;
    nhc.set("ROWNO", ROWNO)?;
    lua.globals().set("nhc", nhc)?;

    let u = lua.create_table()?;
    u.set("role", hero.role.clone())?;
    u.set("race", hero.race.clone())?;
    u.set("gender", if hero.female { "female" } else { "male" })?;
    u.set("depth", depth)?;
    u.set("dlevel", key.level as i32)?;
    u.set("dnum", key.dungeon as i32)?;
    u.set("ux", 0)?;
    u.set("uy", 0)?;
    u.set("moves", hero.turn as i64)?;
    u.set("ulevel", hero.level)?;
    u.set("uhunger", 900)?;
    u.set("uenmax", 0)?;
    u.set("uhave_amulet", false)?;
    u.set("invocation_level", hero.invocation_level)?;
    let align = lua.create_table()?;
    align.set("type", hero.alignment)?;
    u.set("ualign", align)?;
    let base = lua.create_table()?;
    base.set(1, hero.alignment)?;
    base.set(2, hero.alignment)?;
    u.set("ualignbase", base)?;
    lua.globals().set("u", u)?;

    let obj = noop_table(lua)?;
    let s = st.clone();
    obj.set(
        "new",
        lua.create_function(move |lua, name: String| {
            let spec = ObjectSpec { what: Some(name), ..Default::default() };
            lua.create_userdata(ObjRef { st: s.clone(), at: ObjAt::Own(RefCell::new(spec)) })
        })?,
    )?;
    lua.globals().set("obj", obj)?;
    selection::install(lua, st)
}

/// Run `dat/<name>.lua` for level `key`. On success returns the level, the
/// deferred requests, and the advanced random generator.
pub(crate) fn build(dat: &Path, name: &str, key: LevelKey, depth: i32, rng: Rng, hero: &HeroInfo) -> Result<(Level, Built, Rng), String> {
    let path = dat.join(format!("{name}.lua"));
    let source = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (lua, st) = new_session(dat, key, depth, rng, hero, false)?;
    lua.load(&source).set_name(format!("{name}.lua")).exec().map_err(|e| format!("{name}.lua: {e}"))?;
    drop(lua);
    let state = Rc::try_unwrap(st).map_err(|_| "level script state still shared".to_string())?.into_inner();
    let mut level = state.level;
    level.special = Some(name.to_string());
    Ok((level, state.out, state.rng))
}

fn new_session(dat: &Path, key: LevelKey, depth: i32, rng: Rng, hero: &HeroInfo, themed: bool) -> Result<(Lua, St), String> {
    let lib = std::fs::read_to_string(dat.join("nhlib.lua")).unwrap_or_default();
    let st: St = Rc::new(RefCell::new(State {
        level: Level::new(key),
        rng,
        depth,
        // Unanchored coordinates start one column in (`reset_xystart_size()`).
        map_origin: Pos::new(i32::from(themed), 0),
        frame: None,
        room_stack: Vec::new(),
        subrooms: Vec::new(),
        collect: Vec::new(),
        out: Built::default(),
        themed,
        failed: false,
        rects: rooms::Rects::default(),
        materials: hero.materials.clone(),
    }));
    let lua = Lua::new();
    install(&lua, &st, hero, key).map_err(|e| e.to_string())?;
    lua.load(&lib).set_name("nhlib.lua").exec().map_err(|e| format!("nhlib.lua: {e}"))?;
    Ok((lua, st))
}

/// A dungeon's themed-room script (`dat/themerms.lua`), kept loaded while
/// one ordinary level is made: it makes the rooms, then gets a last look
/// once the level is stocked (`post_level_generate()`).
pub(crate) struct Themes {
    lua: Lua,
    st: St,
}

impl Themes {
    pub fn load(dat: &Path, file: &str, key: LevelKey, depth: i32, rng: Rng, hero: &HeroInfo) -> Result<Themes, String> {
        let source = std::fs::read_to_string(dat.join(file)).map_err(|e| format!("{file}: {e}"))?;
        let (lua, st) = new_session(dat, key, depth, rng, hero, true)?;
        lua.load(&source).set_name(file).exec().map_err(|e| format!("{file}: {e}"))?;
        Ok(Themes { lua, st })
    }

    fn call(&self, name: &str) -> Result<(), String> {
        self.st.borrow_mut().failed = false;
        match self.lua.globals().get::<Value>(name) {
            Ok(Value::Function(f)) => f.call::<()>(()).map_err(|e| format!("{name}: {e}")),
            _ => Ok(()),
        }
    }

    /// `makerooms()`: themed rooms until the free rectangles run out or
    /// placing them keeps failing.
    pub fn make_rooms(&self) -> Result<(), String> {
        self.call("pre_themerooms_generate")?;
        let mut tries = 0;
        for _ in 0..500 {
            let (rooms, any_left) = {
                let s = self.st.borrow();
                (s.level.rooms.iter().filter(|r| r.parent.is_none()).count(), s.rects.any_left())
            };
            if rooms >= rooms::MAX_ROOMS - 1 || !any_left {
                break;
            }
            self.call("themerooms_generate")?;
            if self.st.borrow().failed {
                tries += 1;
                if tries > 10 || rooms >= rooms::MAX_ROOMS / 6 {
                    break;
                }
            }
        }
        self.call("post_themerooms_generate")
    }

    /// The rooms made so far, with what the scripts asked for, and the
    /// random generator to carry on with.
    pub fn take(&self) -> (Level, Built, Rng) {
        let mut s = self.st.borrow_mut();
        let key = s.level.key;
        let level = std::mem::replace(&mut s.level, Level::new(key));
        let rng = std::mem::replace(&mut s.rng, Rng::new(0));
        (level, std::mem::take(&mut s.out), rng)
    }

    /// `post_level_generate()` on the finished level.
    pub fn post_level_generate(&self, level: Level, rng: Rng) -> Result<(Level, Built, Rng), String> {
        {
            let mut s = self.st.borrow_mut();
            s.level = level;
            s.rng = rng;
            s.map_origin = Pos::new(1, 0);
            s.frame = None;
            s.room_stack.clear();
        }
        let r = self.call("post_level_generate");
        let out = self.take();
        r.map(|_| out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn des_corridor_digs_between_two_doors() {
        let hero = HeroInfo {
            role: "Valkyrie".into(),
            race: "human".into(),
            female: true,
            alignment: 1,
            level: 1,
            turn: 1,
            materials: Rc::new(HashMap::new()),
            theme_room: None,
            theme_fill: None,
            invocation_level: false,
        };
        let dat = std::env::temp_dir();
        let (lua, st) = new_session(&dat, LevelKey::new(0, 3), 3, Rng::new(9), &hero, false).unwrap();
        {
            let mut s = st.borrow_mut();
            let a = rooms::carve_room(&mut s.level, 5, 5, 8, 8, true, RoomKind::Ordinary);
            let b = rooms::carve_room(&mut s.level, 30, 5, 33, 8, true, RoomKind::Ordinary);
            s.level.set_terrain(Pos::new(9, 6), Terrain::Door(DoorState::NoDoor));
            s.level.set_terrain(Pos::new(29, 7), Terrain::Door(DoorState::NoDoor));
            s.level.rooms[a].doors.push(Pos::new(9, 6));
            s.level.rooms[b].doors.push(Pos::new(29, 7));
        }
        let t = lua.create_table().unwrap();
        for (k, v) in [("srcroom", 0), ("srcdoor", 0), ("destroom", 1), ("destdoor", 0)] {
            t.set(k, v).unwrap();
        }
        t.set("srcwall", "east").unwrap();
        t.set("destwall", "west").unwrap();
        des_corridor(&st, vec![Value::Table(t)]);
        let s = st.borrow();
        assert_eq!(s.level.terrain(Pos::new(10, 6)), Terrain::Corridor, "starts outside the source door");
        assert_eq!(s.level.terrain(Pos::new(28, 7)), Terrain::Corridor, "ends outside the destination door");
        let dug = (10..=28).flat_map(|x| (4..=9).map(move |y| Pos::new(x, y))).filter(|p| s.level.terrain(*p) == Terrain::Corridor).count();
        assert!(dug >= 19, "a connected passage: {dug}");
    }
}