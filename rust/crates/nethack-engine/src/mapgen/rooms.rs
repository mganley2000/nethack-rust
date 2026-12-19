//! Rooms, doors, and corridors (`src/mklev.c`, `src/sp_lev.c` rooms).
//!
//! These functions shape terrain only and need no game state, so the Lua
//! level builder and ordinary generation share them.

use crate::geom::{Pos, COLNO, ROWNO};
use crate::rng::Rng;
use crate::world::{DoorState, Level, Room, RoomKind, Terrain, WallKind};

/// Placement request for one room. Unset fields are random.
#[derive(Debug, Clone, Default)]
pub struct RoomSpec {
    /// Grid column 1..=5 (as in `des.room`), or absolute when `absolute`.
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub w: Option<i32>,
    pub h: Option<i32>,
    /// -1 left/top, 0 center, 1 right/bottom.
    pub xalign: i32,
    pub yalign: i32,
    pub lit: Option<bool>,
    pub kind: Option<RoomKind>,
    pub absolute: bool,
    /// Create inside this room (coordinates relative to its interior).
    pub parent: Option<usize>,
}

/// `litstate_rnd()`: deeper levels are darker.
pub fn random_lit(rng: &mut Rng, depth: i32) -> bool {
    rng.rnd(1 + depth.abs()) < 11 && rng.rn2(77) != 0
}

pub fn area_is_stone(level: &Level, lx: i32, ly: i32, hx: i32, hy: i32) -> bool {
    for y in ly..=hy {
        for x in lx..=hx {
            let p = Pos::new(x, y);
            if !p.is_ok() || level.terrain(p) != Terrain::Stone || level.room_at(p).is_some() {
                return false;
            }
        }
    }
    true
}

/// Carve a room with walls. Interior `lx..=hx, ly..=hy`.
pub fn carve_room(level: &mut Level, lx: i32, ly: i32, hx: i32, hy: i32, lit: bool, kind: RoomKind) -> usize {
    let idx = level.rooms.len();
    for y in ly - 1..=hy + 1 {
        for x in lx - 1..=hx + 1 {
            let p = Pos::new(x, y);
            let Some(cell) = level.cells.get_mut(p) else { continue };
            let edge_x = x == lx - 1 || x == hx + 1;
            let edge_y = y == ly - 1 || y == hy + 1;
            if edge_x || edge_y {
                if !cell.terrain.is_door() {
                    cell.terrain = Terrain::Wall(if edge_x && !edge_y { WallKind::Vertical } else { WallKind::Horizontal });
                }
            } else {
                cell.terrain = Terrain::Room;
                cell.room = Some(idx as u8);
            }
            cell.lit = lit;
        }
    }
    level.rooms.push(Room { lx, ly, hx, hy, lit, kind, doors: Vec::new(), keeper: None });
    idx
}

/// `create_room()`: place a room as requested, or randomly.
pub fn create_room(level: &mut Level, rng: &mut Rng, spec: &RoomSpec, depth: i32) -> Option<usize> {
    let lit = spec.lit.unwrap_or_else(|| random_lit(rng, depth));
    let kind = spec.kind.unwrap_or(RoomKind::Ordinary);
    for _ in 0..100 {
        let w = spec.w.unwrap_or_else(|| rng.rn1(12, 3)).max(1);
        let h = spec.h.unwrap_or_else(|| rng.rn1(4, 2)).max(1);
        let (lx, ly) = if let Some(parent) = spec.parent.and_then(|p| level.rooms.get(p)).cloned() {
            let x = spec.x.unwrap_or_else(|| rng.rn2((parent.hx - parent.lx - w).max(1)));
            let y = spec.y.unwrap_or_else(|| rng.rn2((parent.hy - parent.ly - h).max(1)));
            (parent.lx + x + 1, parent.ly + y + 1)
        } else if spec.absolute {
            match (spec.x, spec.y) {
                (Some(x), Some(y)) => (x, y),
                _ => (rng.rn1(COLNO - w - 6, 3), rng.rn1(ROWNO - h - 4, 2)),
            }
        } else {
            match (spec.x, spec.y) {
                (Some(gx), Some(gy)) => {
                    let cw = COLNO / 5;
                    let ch = ROWNO / 5;
                    let mut x = (gx - 1) * cw + 1;
                    let mut y = (gy - 1) * ch + 1;
                    x += match spec.xalign {
                        -1 => 1,
                        1 => (cw - w - 1).max(1),
                        _ => ((cw - w) / 2).max(1),
                    };
                    y += match spec.yalign {
                        -1 => 1,
                        1 => (ch - h - 1).max(1),
                        _ => ((ch - h) / 2).max(1),
                    };
                    (x, y)
                }
                _ => (rng.rn1((COLNO - w - 6).max(1), 3), rng.rn1((ROWNO - h - 4).max(1), 2)),
            }
        };
        let (hx, hy) = (lx + w - 1, ly + h - 1);
        if lx < 2 || ly < 1 || hx > COLNO - 3 || hy > ROWNO - 2 {
            if spec.x.is_some() && spec.w.is_some() {
                // Fixed request that cannot fit: clamp instead of retrying forever.
                let lx = lx.clamp(2, COLNO - 3 - w + 1);
                let ly = ly.clamp(1, ROWNO - 2 - h + 1);
                return Some(carve_room(level, lx, ly, lx + w - 1, ly + h - 1, lit, kind));
            }
            continue;
        }
        if spec.parent.is_some() {
            let idx = carve_room(level, lx, ly, hx, hy, lit, kind);
            return Some(idx);
        }
        if !area_is_stone(level, lx - 2, ly - 2, hx + 2, hy + 2) {
            if spec.x.is_some() && spec.w.is_some() {
                return Some(carve_room(level, lx, ly, hx, hy, lit, kind));
            }
            continue;
        }
        return Some(carve_room(level, lx, ly, hx, hy, lit, kind));
    }
    None
}

/// `makerooms()`: random rooms until the map is reasonably full.
pub fn make_rooms(level: &mut Level, rng: &mut Rng, depth: i32) {
    let target = rng.rn1(5, 6) as usize;
    let mut failures = 0;
    while level.rooms.len() < target && failures < 60 {
        let spec = RoomSpec { absolute: true, ..Default::default() };
        if create_room(level, rng, &spec, depth).is_none() {
            failures += 1;
        }
    }
    sort_rooms(level);
}

/// Rooms ordered left to right, as `sort_rooms()` does before joining.
pub fn sort_rooms(level: &mut Level) {
    let mut order: Vec<usize> = (0..level.rooms.len()).collect();
    order.sort_by_key(|i| level.rooms[*i].lx);
    let rooms: Vec<Room> = order.iter().map(|i| level.rooms[*i].clone()).collect();
    let remap: Vec<usize> = {
        let mut r = vec![0; order.len()];
        for (new, old) in order.iter().enumerate() {
            r[*old] = new;
        }
        r
    };
    level.rooms = rooms;
    for p in Pos::all() {
        if let Some(cell) = level.cells.get_mut(p) {
            if let Some(r) = cell.room {
                cell.room = remap.get(r as usize).map(|n| *n as u8);
            }
        }
    }
}

fn is_door_or_secret(t: Terrain) -> bool {
    matches!(t, Terrain::Door(_) | Terrain::SecretDoor)
}

/// A door already orthogonally adjacent (`bydoor()`).
fn by_door(level: &Level, p: Pos) -> bool {
    [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| is_door_or_secret(level.terrain(p.offset(*dx, *dy))))
}

fn ok_door(level: &Level, p: Pos) -> bool {
    level.terrain(p).is_wall() && !by_door(level, p)
}

/// `finddpos()`: a spot for a door on a wall segment.
fn find_door_pos(level: &Level, rng: &mut Rng, xl: i32, yl: i32, xh: i32, yh: i32) -> Pos {
    let p = Pos::new(rng.rn1(xh - xl + 1, xl), rng.rn1(yh - yl + 1, yl));
    if ok_door(level, p) {
        return p;
    }
    for x in xl..=xh {
        for y in yl..=yh {
            if ok_door(level, Pos::new(x, y)) {
                return Pos::new(x, y);
            }
        }
    }
    for x in xl..=xh {
        for y in yl..=yh {
            if is_door_or_secret(level.terrain(Pos::new(x, y))) {
                return Pos::new(x, y);
            }
        }
    }
    Pos::new(xl, yh)
}

/// `dosdoor()`/`dodoor()`: put a (possibly secret, locked, or open) door here.
pub fn add_door(level: &mut Level, rng: &mut Rng, p: Pos, room: Option<usize>, _depth: i32) {
    let secret = rng.rn2(8) == 0;
    let t = if !level.terrain(p).is_wall() || !secret {
        let state = if rng.rn2(3) == 0 {
            if rng.rn2(5) == 0 {
                DoorState::Open
            } else if rng.rn2(6) == 0 {
                DoorState::Locked
            } else {
                DoorState::Closed
            }
        } else {
            DoorState::NoDoor
        };
        Terrain::Door(state)
    } else {
        Terrain::SecretDoor
    };
    level.set_terrain(p, t);
    if let Some(r) = room.and_then(|r| level.rooms.get_mut(r)) {
        if !r.doors.contains(&p) {
            r.doors.push(p);
        }
    }
}

/// `dig_corridor()`: wiggle from `org` toward `dest` through stone.
pub fn dig_corridor(level: &mut Level, rng: &mut Rng, org: Pos, dest: Pos, nxcor: bool) -> bool {
    let (mut xx, mut yy) = (org.x, org.y);
    let (tx, ty) = (dest.x, dest.y);
    if xx <= 0 || yy <= 0 || tx <= 0 || ty <= 0 || xx > COLNO - 1 || tx > COLNO - 1 || yy > ROWNO - 1 || ty > ROWNO - 1 {
        return false;
    }
    let (mut dx, mut dy) = if tx > xx {
        (1, 0)
    } else if ty > yy {
        (0, 1)
    } else if tx < xx {
        (-1, 0)
    } else {
        (0, -1)
    };
    xx -= dx;
    yy -= dy;
    let mut cct = 0;
    let passable = |t: Terrain| matches!(t, Terrain::Stone | Terrain::Corridor | Terrain::SecretCorridor);
    while xx != tx || yy != ty {
        cct += 1;
        if cct > 500 || (nxcor && rng.rn2(35) == 0) {
            return false;
        }
        xx += dx;
        yy += dy;
        if xx >= COLNO - 1 || xx <= 0 || yy <= 0 || yy >= ROWNO - 1 {
            return false;
        }
        let p = Pos::new(xx, yy);
        match level.terrain(p) {
            Terrain::Stone => {
                if rng.rn2(100) != 0 {
                    level.set_terrain(p, Terrain::Corridor);
                } else {
                    level.set_terrain(p, Terrain::SecretCorridor);
                }
            }
            Terrain::Corridor | Terrain::SecretCorridor => {}
            _ => return false,
        }
        let mut dix = (xx - tx).abs();
        let mut diy = (yy - ty).abs();
        if dix > diy && diy != 0 && rng.rn2(dix - diy + 1) == 0 {
            dix = 0;
        } else if diy > dix && dix != 0 && rng.rn2(diy - dix + 1) == 0 {
            diy = 0;
        }
        if dy != 0 && dix > diy {
            let ddx = if xx > tx { -1 } else { 1 };
            if passable(level.terrain(Pos::new(xx + ddx, yy))) {
                dx = ddx;
                dy = 0;
                continue;
            }
        } else if dx != 0 && diy > dix {
            let ddy = if yy > ty { -1 } else { 1 };
            if passable(level.terrain(Pos::new(xx, yy + ddy))) {
                dy = ddy;
                dx = 0;
                continue;
            }
        }
        if passable(level.terrain(Pos::new(xx + dx, yy + dy))) {
            continue;
        }
        if dx != 0 {
            dx = 0;
            dy = if ty < yy { -1 } else { 1 };
        } else {
            dy = 0;
            dx = if tx < xx { -1 } else { 1 };
        }
        if passable(level.terrain(Pos::new(xx + dx, yy + dy))) {
            continue;
        }
        dy = -dy;
        dx = -dx;
    }
    true
}

/// `join()`: connect rooms `a` and `b` with doors and a corridor. `ia` and
/// `ib` are their positions in `smeq`, which tracks connected groups.
#[allow(clippy::too_many_arguments)]
fn join(level: &mut Level, rng: &mut Rng, a: usize, b: usize, ia: usize, ib: usize, nxcor: bool, depth: i32, smeq: &mut [usize]) {
    let (c, t) = (level.rooms[a].clone(), level.rooms[b].clone());
    let (dd, tt, dx, dy);
    if t.lx > c.hx {
        dx = 1;
        dy = 0;
        dd = find_door_pos(level, rng, c.hx + 1, c.ly, c.hx + 1, c.hy);
        tt = find_door_pos(level, rng, t.lx - 1, t.ly, t.lx - 1, t.hy);
    } else if t.hy < c.ly {
        dy = -1;
        dx = 0;
        dd = find_door_pos(level, rng, c.lx, c.ly - 1, c.hx, c.ly - 1);
        tt = find_door_pos(level, rng, t.lx, t.hy + 1, t.hx, t.hy + 1);
    } else if t.hx < c.lx {
        dx = -1;
        dy = 0;
        dd = find_door_pos(level, rng, c.lx - 1, c.ly, c.lx - 1, c.hy);
        tt = find_door_pos(level, rng, t.hx + 1, t.ly, t.hx + 1, t.hy);
    } else {
        dy = 1;
        dx = 0;
        dd = find_door_pos(level, rng, c.lx, c.hy + 1, c.hx, c.hy + 1);
        tt = find_door_pos(level, rng, t.lx, t.ly - 1, t.hx, t.ly - 1);
    }
    let org = Pos::new(dd.x + dx, dd.y + dy);
    let dest = Pos::new(tt.x - dx, tt.y - dy);
    if nxcor && level.terrain(org) != Terrain::Stone {
        return;
    }
    if ok_door(level, dd) || !nxcor {
        add_door(level, rng, dd, Some(a), depth);
    }
    if !dig_corridor(level, rng, org, dest, nxcor) {
        return;
    }
    if ok_door(level, tt) || !nxcor {
        add_door(level, rng, tt, Some(b), depth);
    }
    let (ma, mb) = (smeq[ia], smeq[ib]);
    let keep = ma.min(mb);
    for s in smeq.iter_mut() {
        if *s == ma || *s == mb {
            *s = keep;
        }
    }
}

/// `makecorridors()`.
pub fn join_rooms(level: &mut Level, rng: &mut Rng, depth: i32) {
    let all: Vec<usize> = (0..level.rooms.len()).collect();
    join_room_list(level, rng, depth, &all);
}

/// `makecorridors()` over some of the rooms, in left-to-right order.
pub fn join_room_list(level: &mut Level, rng: &mut Rng, depth: i32, list: &[usize]) {
    let mut order = list.to_vec();
    order.sort_by_key(|i| level.rooms[*i].lx);
    let n = order.len();
    if n < 2 {
        return;
    }
    let mut smeq: Vec<usize> = (0..n).collect();
    let link = |level: &mut Level, rng: &mut Rng, a: usize, b: usize, nxcor: bool, smeq: &mut Vec<usize>| {
        join(level, rng, order[a], order[b], a, b, nxcor, depth, smeq);
    };
    for a in 0..n - 1 {
        link(level, rng, a, a + 1, false, &mut smeq);
        if rng.rn2(50) == 0 {
            break;
        }
    }
    for a in 0..n.saturating_sub(2) {
        if smeq[a] != smeq[a + 2] {
            link(level, rng, a, a + 2, false, &mut smeq);
        }
    }
    let mut any = true;
    let mut a = 0;
    while any && a < n {
        any = false;
        for b in 0..n {
            if smeq[a] != smeq[b] {
                link(level, rng, a, b, false, &mut smeq);
                any = true;
            }
        }
        a += 1;
    }
    if n > 2 {
        for _ in 0..rng.rn2(n as i32) + 4 {
            let a = rng.rn2(n as i32) as usize;
            let mut b = rng.rn2(n as i32 - 2) as usize;
            if b >= a {
                b += 2;
            }
            if b < n {
                link(level, rng, a, b, true, &mut smeq);
            }
        }
    }
}

/// A random interior spot of a room that is plain floor.
pub fn room_floor_spot(level: &Level, rng: &mut Rng, room: usize) -> Option<Pos> {
    let r = level.rooms.get(room)?.clone();
    for _ in 0..50 {
        let p = r.random_spot(rng);
        if level.terrain(p) == Terrain::Room && level.room_at(p) == Some(room) {
            return Some(p);
        }
    }
    let fallback = r.cells().find(|p| level.terrain(*p) == Terrain::Room);
    fallback
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::LevelKey;

    #[test]
    fn rooms_connect() {
        for seed in 1..20 {
            let mut rng = Rng::new(seed);
            let mut level = Level::new(LevelKey::new(0, 1));
            make_rooms(&mut level, &mut rng, 1);
            join_rooms(&mut level, &mut rng, 1);
            assert!(level.rooms.len() >= 2, "seed {seed}");
            let doors = Pos::all().filter(|p| matches!(level.terrain(*p), Terrain::Door(_) | Terrain::SecretDoor)).count();
            assert!(doors >= level.rooms.len() - 1, "seed {seed}: {doors} doors");
        }
    }
}
