//! Running special-level scripts (`dat/*.lua`) through the `des.*` API of
//! `src/sp_lev.c`, limited to the calls the vanilla scripts make.
//!
//! Terrain, rooms, stairs, and traps go straight into the [`Level`] being
//! built, since selections read the map as it changes. Monsters, objects,
//! and gold need the whole game, so they are recorded as specs and made
//! afterwards. Unknown `des`/`nh` functions are no-ops.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use mlua::{Function, Lua, MultiValue, Table, Value};

use super::selection::{self, as_sel};
use crate::geom::{Pos, COLNO, ROWNO};
use crate::mapgen::{cave, maze, rooms};
use crate::rng::Rng;
use crate::world::{DoorState, EngraveKind, Engraving, Level, LevelKey, Room, RoomKind, ShopKind, Stairway, Terrain, TrapKind, WallKind};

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
    pub name: Option<String>,
    pub female: Option<bool>,
    pub invisible: bool,
    pub inventory: Vec<ObjectSpec>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ObjectSpec {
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
}

/// A room that needs stocking once the game can make monsters.
#[derive(Debug, Clone)]
pub(crate) struct SpecialRoom {
    /// Top-left of the interior, which identifies the room after sorting.
    pub at: Pos,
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
}

/// The hero as scripts see it through `u`.
#[derive(Debug, Clone)]
pub(crate) struct HeroInfo {
    pub role: String,
    pub race: String,
    pub female: bool,
    pub alignment: i32,
    pub level: i32,
    pub turn: u64,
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
    let lines: Vec<Vec<char>> = text.trim_start_matches('\n').trim_end_matches('\n').lines().map(|l| l.chars().collect()).collect();
    let h = lines.len() as i32;
    let w = lines.iter().map(|l| l.len()).max().unwrap_or(0) as i32;
    let (xmax, ymax) = (COLNO - 2, ROWNO - 1);
    let given = t.as_ref().and_then(table_coord);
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
    {
        let mut s = st.borrow_mut();
        for (dy, row) in lines.iter().enumerate() {
            for (dx, ch) in row.iter().enumerate() {
                let p = Pos::new(xs + dx as i32, ys + dy as i32);
                s.set_terrain(p, *ch, None);
            }
        }
        s.map_origin = Pos::new(xs, ys);
        s.frame = Some(Rect { lo: Pos::new(xs, ys), hi: Pos::new(xs + w - 1, ys + h - 1) });
    }
    if let Some(f) = t.as_ref().and_then(|t| tfunc(t, "contents")) {
        f.call::<()>(())?;
    }
    let mut area = selection::Sel::new(st);
    for y in ys..ys + h {
        for x in xs..xs + w {
            area.set(Pos::new(x, y), true);
        }
    }
    Ok(Value::UserData(lua.create_userdata(area)?))
}

fn des_room(lua: &Lua, st: &St, v: Vec<Value>) -> mlua::Result<bool> {
    let t = match v.first() {
        Some(Value::Table(t)) => t.clone(),
        _ => lua.create_table()?,
    };
    let mut kind = room_kind(&tstr(&t, "type").unwrap_or_else(|| "ordinary".into()));
    let idx = {
        let mut s = st.borrow_mut();
        let s = &mut *s;
        if let Some(chance) = tint(&t, "chance") {
            if s.rng.rn2(100) >= chance {
                kind = RoomKind::Ordinary;
            }
        }
        let (rx, ry) = (s.rng.rn2(3) - 1, s.rng.rn2(3) - 1);
        let align = |a: Option<String>, random: i32| match a.as_deref() {
            Some("left" | "top") => -1,
            Some("right" | "bottom") => 1,
            Some("random") => random,
            _ => 0,
        };
        let parent = s.room_stack.last().copied();
        let spec = rooms::RoomSpec {
            x: tint(&t, "x").filter(|x| *x >= 0),
            y: tint(&t, "y").filter(|y| *y >= 0),
            w: tint(&t, "w").filter(|w| *w > 0),
            h: tint(&t, "h").filter(|h| *h > 0),
            xalign: align(tstr(&t, "xalign"), rx),
            yalign: align(tstr(&t, "yalign"), ry),
            lit: tint(&t, "lit").filter(|l| *l >= 0).map(|l| l != 0),
            kind: Some(kind),
            absolute: false,
            parent,
        };
        let Some(idx) = rooms::create_room(&mut s.level, &mut s.rng, &spec, s.depth) else { return Ok(false) };
        if parent.is_some() {
            s.subrooms.push(idx);
        }
        if kind != RoomKind::Ordinary {
            let r = &s.level.rooms[idx];
            s.out.special_rooms.push(SpecialRoom { at: Pos::new(r.lx, r.ly), kind, filled: tbool(&t, "filled").unwrap_or(true) });
        }
        idx
    };
    if let Some(f) = tfunc(&t, "contents") {
        let room_table = lua.create_table()?;
        {
            let s = st.borrow();
            let r = &s.level.rooms[idx];
            room_table.set("width", r.hx - r.lx + 1)?;
            room_table.set("height", r.hy - r.ly + 1)?;
        }
        st.borrow_mut().room_stack.push(idx);
        let result = f.call::<()>(room_table);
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
    let islev = tbool(t, "region_islev").unwrap_or(false);
    let Some(area) = region_rect(&s, t, "region", islev) else { return };
    let exclude = region_rect(&s, t, "exclude", islev);
    let kind = tstr(t, "type").unwrap_or_else(|| "stair-up".into());
    s.out.regions.push(LevRegion { kind, area, exclude });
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
        _ => st.borrow_mut().rng.rn2(2) == 0,
    };
    let kind = room_kind(&tstr(&t, "type").unwrap_or_else(|| "ordinary".into()));
    let contents = tfunc(&t, "contents");
    light(&mut st.borrow_mut(), &rect.cells().collect::<Vec<_>>(), lit);
    if kind == RoomKind::Ordinary && contents.is_none() {
        return Ok(());
    }
    let idx = {
        let mut s = st.borrow_mut();
        let idx = s.level.rooms.len();
        let doors: Vec<Pos> = Rect { lo: rect.lo.offset(-1, -1), hi: rect.hi.offset(1, 1) }
            .cells()
            .filter(|p| !rect.contains(*p) && s.level.terrain(*p).is_door())
            .collect();
        s.level.rooms.push(Room { lx: rect.lo.x, ly: rect.lo.y, hx: rect.hi.x, hy: rect.hi.y, lit, kind, doors, keeper: None });
        for p in rect.cells() {
            if let Some(c) = s.level.cells.get_mut(p) {
                if c.terrain.is_floor() || matches!(c.terrain, Terrain::Altar | Terrain::Fountain | Terrain::Throne | Terrain::Sink) {
                    c.room = Some(idx as u8);
                }
            }
        }
        s.subrooms.push(idx);
        if kind != RoomKind::Ordinary {
            let filled = tbool(&t, "filled").unwrap_or(false);
            s.out.special_rooms.push(SpecialRoom { at: rect.lo, kind, filled });
        }
        idx
    };
    if let Some(f) = contents {
        st.borrow_mut().room_stack.push(idx);
        let r = f.call::<()>(lua.create_table()?);
        st.borrow_mut().room_stack.pop();
        r?;
    }
    Ok(())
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
    let (pos, align) = match v.first() {
        Some(Value::Table(t)) => (table_coord(t), tstr(t, "align")),
        _ => (None, None),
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

fn des_drawbridge(st: &St, v: Vec<Value>) {
    let Some(Value::Table(t)) = v.first() else { return };
    let mut s = st.borrow_mut();
    let Some((x, y)) = table_coord(t) else { return };
    let p = s.abs(x, y);
    let open = tstr(t, "state").as_deref() == Some("open");
    // A raised drawbridge is a locked gate across the moat.
    s.level.set_terrain(p, if open { Terrain::Drawbridge } else { Terrain::Door(DoorState::Locked) });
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
            spec.name = tstr(t, "name");
            spec.female = tbool(t, "female");
            spec.invisible = tbool(t, "invisible").unwrap_or(false);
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

fn object_spec(st: &St, v: Vec<Value>) -> mlua::Result<()> {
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
            spec.locked = tbool(t, "locked");
            spec.buried = tbool(t, "buried").unwrap_or(false);
            contents = tfunc(t, "contents");
        }
        _ => {}
    }
    if let Some(f) = contents {
        st.borrow_mut().collect.push(Vec::new());
        let r = f.call::<()>(());
        spec.contents = Some(st.borrow_mut().collect.pop().unwrap_or_default());
        r?;
    }
    st.borrow_mut().push_object(spec);
    Ok(())
}

fn trap_spec(st: &St, v: Vec<Value>) {
    let mut s = st.borrow_mut();
    let (kind, pos) = match v.first() {
        Some(Value::String(k)) => (Some(k.to_string_lossy().to_string()), trailing_pos(&v, 1)),
        Some(Value::Table(t)) => (tstr(t, "type"), table_coord(t)),
        _ => (None, None),
    };
    let pos = pos.map(|(x, y)| s.abs(x, y));
    let area = s.area();
    if let (Some(k), Some(p)) = (kind.as_deref().and_then(TrapKind::from_name), pos) {
        s.level.add_trap(k, p);
        return;
    }
    s.out.traps.push(TrapSpec { kind, pos, area });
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
    des_fn!("monster", |_: &Lua, s: &St, v| monster_spec(s, v));
    des_fn!("object", |_: &Lua, s: &St, v| object_spec(s, v));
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
    nh.set("debug_themerm", lua.create_function(|_, _: MultiValue| Ok(false))?)?;
    nh.set("eckey", lua.create_function(|_, _: MultiValue| Ok(String::new()))?)?;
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
    u.set("invocation_level", false)?;
    let align = lua.create_table()?;
    align.set("type", hero.alignment)?;
    u.set("ualign", align)?;
    let base = lua.create_table()?;
    base.set(1, hero.alignment)?;
    base.set(2, hero.alignment)?;
    u.set("ualignbase", base)?;
    lua.globals().set("u", u)?;

    lua.globals().set("obj", noop_table(lua)?)?;
    selection::install(lua, st)
}

/// Run `dat/<name>.lua` for level `key`. On success returns the level, the
/// deferred requests, and the advanced random generator.
pub(crate) fn build(dat: &Path, name: &str, key: LevelKey, depth: i32, rng: Rng, hero: &HeroInfo) -> Result<(Level, Built, Rng), String> {
    let path = dat.join(format!("{name}.lua"));
    let source = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let lib = std::fs::read_to_string(dat.join("nhlib.lua")).unwrap_or_default();
    let st: St = Rc::new(RefCell::new(State {
        level: Level::new(key),
        rng,
        depth,
        map_origin: Pos::new(0, 0),
        frame: None,
        room_stack: Vec::new(),
        subrooms: Vec::new(),
        collect: Vec::new(),
        out: Built::default(),
    }));
    let lua = Lua::new();
    install(&lua, &st, hero, key).map_err(|e| e.to_string())?;
    lua.load(&lib).set_name("nhlib.lua").exec().map_err(|e| format!("nhlib.lua: {e}"))?;
    lua.load(&source).set_name(format!("{name}.lua")).exec().map_err(|e| format!("{name}.lua: {e}"))?;
    drop(lua);
    let state = Rc::try_unwrap(st).map_err(|_| "level script state still shared".to_string())?.into_inner();
    let mut level = state.level;
    level.special = Some(name.to_string());
    Ok((level, state.out, state.rng))
}
