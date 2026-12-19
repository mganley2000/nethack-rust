//! `selection` objects for level scripts (`src/nhlsel.c`): sets of map
//! squares with set operators. Coordinates in and out are relative to the
//! current map or room, as in vanilla.

use std::cell::RefCell;
use std::rc::Rc;

use mlua::{AnyUserData, Function, Lua, MetaMethod, MultiValue, Table, UserData, UserDataMethods, Value};

use super::levels::{int_of, terrain_matches, State};
use crate::geom::{line, Pos, COLNO, ROWNO};

#[derive(Clone)]
pub(super) struct Sel {
    cells: Vec<bool>,
    st: Rc<RefCell<State>>,
}

impl Sel {
    pub fn new(st: &Rc<RefCell<State>>) -> Sel {
        Sel { cells: vec![false; (COLNO * ROWNO) as usize], st: st.clone() }
    }

    pub fn set(&mut self, p: Pos, v: bool) {
        if p.is_ok() {
            self.cells[p.index()] = v;
        }
    }

    pub fn get(&self, p: Pos) -> bool {
        p.is_ok() && self.cells[p.index()]
    }

    pub fn points(&self) -> Vec<Pos> {
        Pos::all().filter(|p| self.get(*p)).collect()
    }

    fn combine(&self, other: &Sel, f: impl Fn(bool, bool) -> bool) -> Sel {
        let mut out = Sel::new(&self.st);
        for (i, c) in out.cells.iter_mut().enumerate() {
            *c = f(self.cells[i], other.cells[i]);
        }
        out
    }

    fn negated(&self) -> Sel {
        let mut out = Sel::new(&self.st);
        for p in Pos::all() {
            out.set(p, !self.get(p));
        }
        out
    }
}

/// The `Sel` behind a Lua value, if it is one.
pub(super) fn as_sel(v: &Value) -> Option<Sel> {
    match v {
        Value::UserData(ud) => ud.borrow::<Sel>().ok().map(|s| s.clone()),
        _ => None,
    }
}

fn ints(args: &[Value], from: usize, n: usize) -> Option<Vec<i32>> {
    (from..from + n).map(|i| args.get(i).and_then(int_of)).collect()
}

fn rect_sel(st: &Rc<RefCell<State>>, c: &[i32], border_only: bool) -> Sel {
    let s = st.borrow();
    let (a, b) = (s.abs(c[0], c[1]), s.abs(c[2], c[3]));
    drop(s);
    let mut out = Sel::new(st);
    for y in a.y.min(b.y)..=a.y.max(b.y) {
        for x in a.x.min(b.x)..=a.x.max(b.x) {
            let edge = x == a.x || x == b.x || y == a.y || y == b.y;
            if !border_only || edge {
                out.set(Pos::new(x, y), true);
            }
        }
    }
    out
}

fn line_sel(st: &Rc<RefCell<State>>, c: &[i32]) -> Sel {
    let s = st.borrow();
    let (a, b) = (s.abs(c[0], c[1]), s.abs(c[2], c[3]));
    drop(s);
    let mut out = Sel::new(st);
    out.set(a, true);
    for p in line(a, b) {
        out.set(p, true);
    }
    out
}

/// A square of the level that matches every character of `pattern`,
/// centred on the pattern's middle (`selection.match()`).
fn match_sel(st: &Rc<RefCell<State>>, pattern: &str) -> Sel {
    let rows: Vec<Vec<char>> = pattern.trim_matches('\n').lines().map(|l| l.chars().collect()).collect();
    let h = rows.len() as i32;
    let w = rows.iter().map(|r| r.len()).max().unwrap_or(0) as i32;
    let (cx, cy) = (w / 2, h / 2);
    let s = st.borrow();
    let mut out = Sel::new(st);
    for p in Pos::all() {
        let ok = rows.iter().enumerate().all(|(dy, row)| {
            row.iter().enumerate().all(|(dx, ch)| {
                let q = p.offset(dx as i32 - cx, dy as i32 - cy);
                q.is_ok() && terrain_matches(*ch, s.level.terrain(q))
            })
        });
        if ok && w > 0 {
            out.cells[p.index()] = true;
        }
    }
    out
}

fn floodfill_sel(st: &Rc<RefCell<State>>, x: i32, y: i32) -> Sel {
    let s = st.borrow();
    let start = s.abs(x, y);
    let mut out = Sel::new(st);
    if !start.is_ok() {
        return out;
    }
    let t = s.level.terrain(start);
    let same = |p: Pos| {
        let u = s.level.terrain(p);
        u == t || (u.is_wall() && t.is_wall())
    };
    let mut stack = vec![start];
    while let Some(p) = stack.pop() {
        if !p.is_ok() || out.get(p) || !same(p) {
            continue;
        }
        out.set(p, true);
        for q in [p.offset(1, 0), p.offset(-1, 0), p.offset(0, 1), p.offset(0, -1)] {
            stack.push(q);
        }
    }
    out
}

fn random_point(st: &Rc<RefCell<State>>) -> Pos {
    let mut s = st.borrow_mut();
    let x = s.rng.rn1(COLNO - 3, 2);
    let y = s.rng.rn1(ROWNO - 2, 1);
    Pos::new(x, y)
}

fn sel_set(_: &Lua, (ud, args): (AnyUserData, MultiValue)) -> mlua::Result<AnyUserData> {
    let args: Vec<Value> = args.into_iter().collect();
    let st = ud.borrow::<Sel>()?.st.clone();
    let p = match (args.first().and_then(int_of), args.get(1).and_then(int_of)) {
        (Some(x), Some(y)) => st.borrow().abs(x, y),
        _ => match args.first() {
            Some(Value::Table(t)) => {
                let (x, y) = (t.get::<Option<i32>>("x")?.or(t.get::<Option<i32>>(1)?), t.get::<Option<i32>>("y")?.or(t.get::<Option<i32>>(2)?));
                match (x, y) {
                    (Some(x), Some(y)) => st.borrow().abs(x, y),
                    _ => random_point(&st),
                }
            }
            _ => random_point(&st),
        },
    };
    let value = !matches!(args.get(2), Some(Value::Integer(0)) | Some(Value::Boolean(false)));
    ud.borrow_mut::<Sel>()?.set(p, value);
    Ok(ud)
}

fn sel_get(_: &Lua, (ud, x, y): (AnyUserData, i32, i32)) -> mlua::Result<bool> {
    let s = ud.borrow::<Sel>()?;
    let p = s.st.borrow().abs(x, y);
    Ok(s.get(p))
}

fn sel_numpoints(_: &Lua, ud: AnyUserData) -> mlua::Result<i64> {
    Ok(ud.borrow::<Sel>()?.points().len() as i64)
}

fn sel_negate(lua: &Lua, ud: AnyUserData) -> mlua::Result<AnyUserData> {
    let n = ud.borrow::<Sel>()?.negated();
    lua.create_userdata(n)
}

fn sel_clone(lua: &Lua, ud: AnyUserData) -> mlua::Result<AnyUserData> {
    let c = ud.borrow::<Sel>()?.clone();
    lua.create_userdata(c)
}

fn sel_percentage(lua: &Lua, (ud, pct): (AnyUserData, i32)) -> mlua::Result<AnyUserData> {
    let src = ud.borrow::<Sel>()?.clone();
    let mut out = Sel::new(&src.st);
    for p in src.points() {
        if src.st.borrow_mut().rng.rn2(100) < pct {
            out.set(p, true);
        }
    }
    lua.create_userdata(out)
}

fn sel_rndcoord(lua: &Lua, (ud, remove): (AnyUserData, Option<Value>)) -> mlua::Result<Table> {
    let pts = ud.borrow::<Sel>()?.points();
    let st = ud.borrow::<Sel>()?.st.clone();
    let t = lua.create_table()?;
    if pts.is_empty() {
        t.set("x", -1)?;
        t.set("y", -1)?;
        return Ok(t);
    }
    let i = st.borrow_mut().rng.rn2(pts.len() as i32) as usize;
    let p = pts[i];
    if remove.is_some_and(|v| !matches!(v, Value::Nil | Value::Boolean(false) | Value::Integer(0))) {
        ud.borrow_mut::<Sel>()?.set(p, false);
    }
    let o = st.borrow().origin();
    t.set("x", p.x - o.x)?;
    t.set("y", p.y - o.y)?;
    Ok(t)
}

fn sel_grow(lua: &Lua, (ud, dir): (AnyUserData, Option<String>)) -> mlua::Result<AnyUserData> {
    let src = ud.borrow::<Sel>()?.clone();
    let mut dir = dir.unwrap_or_else(|| "all".into());
    if dir == "random" {
        let pick = src.st.borrow_mut().rng.rn2(4);
        dir = ["north", "south", "east", "west"][pick as usize].into();
    }
    let deltas: Vec<(i32, i32)> = match dir.as_str() {
        "north" => vec![(0, -1)],
        "south" => vec![(0, 1)],
        "east" => vec![(1, 0)],
        "west" => vec![(-1, 0)],
        "northeast" => vec![(1, -1)],
        "northwest" => vec![(-1, -1)],
        "southeast" => vec![(1, 1)],
        "southwest" => vec![(-1, 1)],
        _ => vec![(0, -1), (0, 1), (1, 0), (-1, 0), (1, 1), (1, -1), (-1, 1), (-1, -1)],
    };
    let mut out = src.clone();
    for p in src.points() {
        for (dx, dy) in &deltas {
            out.set(p.offset(*dx, *dy), true);
        }
    }
    lua.create_userdata(out)
}

fn sel_filter_mapchar(lua: &Lua, (ud, ch, _lit): (AnyUserData, String, Option<Value>)) -> mlua::Result<AnyUserData> {
    let src = ud.borrow::<Sel>()?.clone();
    let c = ch.chars().next().unwrap_or('.');
    let mut out = Sel::new(&src.st);
    {
        let s = src.st.borrow();
        for p in src.points() {
            if terrain_matches(c, s.level.terrain(p)) {
                out.set(p, true);
            }
        }
    }
    lua.create_userdata(out)
}

fn sel_iterate(_: &Lua, (ud, f): (AnyUserData, Function)) -> mlua::Result<()> {
    let src = ud.borrow::<Sel>()?.clone();
    let o = src.st.borrow().origin();
    for p in src.points() {
        f.call::<()>((p.x - o.x, p.y - o.y))?;
    }
    Ok(())
}

fn sel_bounds(lua: &Lua, ud: AnyUserData) -> mlua::Result<Table> {
    let src = ud.borrow::<Sel>()?.clone();
    let o = src.st.borrow().origin();
    let pts = src.points();
    let t = lua.create_table()?;
    if let (Some(lx), Some(hx), Some(ly), Some(hy)) =
        (pts.iter().map(|p| p.x).min(), pts.iter().map(|p| p.x).max(), pts.iter().map(|p| p.y).min(), pts.iter().map(|p| p.y).max())
    {
        t.set("lx", lx - o.x)?;
        t.set("hx", hx - o.x)?;
        t.set("ly", ly - o.y)?;
        t.set("hy", hy - o.y)?;
    }
    Ok(t)
}

fn set_op(lua: &Lua, a: &AnyUserData, b: &AnyUserData, f: impl Fn(bool, bool) -> bool) -> mlua::Result<AnyUserData> {
    let left = a.borrow::<Sel>()?.clone();
    let right = b.borrow::<Sel>()?.clone();
    lua.create_userdata(left.combine(&right, f))
}

impl UserData for Sel {
    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_function("set", sel_set);
        m.add_function("get", sel_get);
        m.add_function("numpoints", sel_numpoints);
        m.add_function("negate", sel_negate);
        m.add_function("clone", sel_clone);
        m.add_function("percentage", sel_percentage);
        m.add_function("rndcoord", sel_rndcoord);
        m.add_function("grow", sel_grow);
        m.add_function("filter_mapchar", sel_filter_mapchar);
        m.add_function("iterate", sel_iterate);
        m.add_function("bounds", sel_bounds);
        m.add_meta_function(MetaMethod::BOr, |lua, (a, b): (AnyUserData, AnyUserData)| set_op(lua, &a, &b, |x, y| x || y));
        m.add_meta_function(MetaMethod::Add, |lua, (a, b): (AnyUserData, AnyUserData)| set_op(lua, &a, &b, |x, y| x || y));
        m.add_meta_function(MetaMethod::BAnd, |lua, (a, b): (AnyUserData, AnyUserData)| set_op(lua, &a, &b, |x, y| x && y));
        m.add_meta_function(MetaMethod::BXor, |lua, (a, b): (AnyUserData, AnyUserData)| set_op(lua, &a, &b, |x, y| x != y));
        m.add_meta_function(MetaMethod::Sub, |lua, (a, b): (AnyUserData, AnyUserData)| set_op(lua, &a, &b, |x, y| x && !y));
        m.add_meta_function(MetaMethod::BNot, |lua, (a, _): (AnyUserData, Value)| {
            let s = a.borrow::<Sel>()?.negated();
            lua.create_userdata(s)
        });
    }
}

/// The global `selection` table.
pub(super) fn install(lua: &Lua, st: &Rc<RefCell<State>>) -> mlua::Result<()> {
    let t = lua.create_table()?;
    let s = st.clone();
    t.set("new", lua.create_function(move |lua, ()| lua.create_userdata(Sel::new(&s)))?)?;
    for (name, border) in [("area", false), ("fillrect", false), ("rect", true)] {
        let s = st.clone();
        t.set(
            name,
            lua.create_function(move |lua, args: MultiValue| {
                let v: Vec<Value> = args.into_iter().collect();
                // An optional selection may come first.
                let from = usize::from(as_sel(v.first().unwrap_or(&Value::Nil)).is_some());
                let c = ints(&v, from, 4).ok_or_else(|| mlua::Error::runtime(format!("selection.{name} needs x1,y1,x2,y2")))?;
                lua.create_userdata(rect_sel(&s, &c, border))
            })?,
        )?;
    }
    for name in ["line", "randline"] {
        let s = st.clone();
        t.set(
            name,
            lua.create_function(move |lua, args: MultiValue| {
                let v: Vec<Value> = args.into_iter().collect();
                let base = as_sel(v.first().unwrap_or(&Value::Nil));
                let from = usize::from(base.is_some());
                let c = ints(&v, from, 4).ok_or_else(|| mlua::Error::runtime("selection.line needs x1,y1,x2,y2"))?;
                let mut out = line_sel(&s, &c);
                if let Some(b) = base {
                    out = out.combine(&b, |x, y| x || y);
                }
                lua.create_userdata(out)
            })?,
        )?;
    }
    let s = st.clone();
    t.set(
        "room",
        lua.create_function(move |lua, ()| {
            let mut out = Sel::new(&s);
            let cells = s.borrow().room_cells();
            for p in cells {
                out.set(p, true);
            }
            lua.create_userdata(out)
        })?,
    )?;
    let s = st.clone();
    t.set("match", lua.create_function(move |lua, pattern: String| lua.create_userdata(match_sel(&s, &pattern)))?)?;
    let s = st.clone();
    t.set("floodfill", lua.create_function(move |lua, (x, y): (i32, i32)| lua.create_userdata(floodfill_sel(&s, x, y)))?)?;
    t.set("set", lua.create_function(sel_set)?)?;
    t.set("get", lua.create_function(sel_get)?)?;
    t.set("numpoints", lua.create_function(sel_numpoints)?)?;
    let s = st.clone();
    t.set(
        "negate",
        lua.create_function(move |lua, ud: Option<AnyUserData>| match ud {
            Some(ud) => sel_negate(lua, ud),
            None => lua.create_userdata(Sel::new(&s).negated()),
        })?,
    )?;
    t.set("clone", lua.create_function(sel_clone)?)?;
    t.set("percentage", lua.create_function(sel_percentage)?)?;
    t.set("rndcoord", lua.create_function(sel_rndcoord)?)?;
    t.set("grow", lua.create_function(sel_grow)?)?;
    t.set("filter_mapchar", lua.create_function(sel_filter_mapchar)?)?;
    t.set("iterate", lua.create_function(sel_iterate)?)?;
    t.set("bounds", lua.create_function(sel_bounds)?)?;
    lua.globals().set("selection", t)?;
    Ok(())
}
