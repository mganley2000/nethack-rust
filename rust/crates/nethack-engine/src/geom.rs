//! Map coordinates and directions.

use serde::{Deserialize, Serialize};

/// Map width (`COLNO`). Column 0 is never part of the playable map.
pub const COLNO: i32 = 80;
/// Map height (`ROWNO`).
pub const ROWNO: i32 = 21;
/// How far beams and most "nearby" effects reach (`BOLT_LIM`).
pub const BOLT_LIM: i32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Pos {
    pub x: i32,
    pub y: i32,
}

impl Pos {
    pub const fn new(x: i32, y: i32) -> Pos {
        Pos { x, y }
    }

    /// Inside the playable map (`isok()`).
    pub fn is_ok(self) -> bool {
        self.x >= 1 && self.x < COLNO && self.y >= 0 && self.y < ROWNO
    }

    pub fn step(self, d: Dir) -> Pos {
        let (dx, dy) = d.delta();
        Pos::new(self.x + dx, self.y + dy)
    }

    pub fn offset(self, dx: i32, dy: i32) -> Pos {
        Pos::new(self.x + dx, self.y + dy)
    }

    /// Chebyshev distance (king moves).
    pub fn dist(self, o: Pos) -> i32 {
        (self.x - o.x).abs().max((self.y - o.y).abs())
    }

    /// Squared Euclidean distance (`dist2()`).
    pub fn dist2(self, o: Pos) -> i32 {
        let dx = self.x - o.x;
        let dy = self.y - o.y;
        dx * dx + dy * dy
    }

    pub fn is_adjacent(self, o: Pos) -> bool {
        self != o && self.dist(o) == 1
    }

    /// Direction of a single step from `self` toward `o`, if any.
    pub fn dir_to(self, o: Pos) -> Option<Dir> {
        Dir::from_delta((o.x - self.x).signum(), (o.y - self.y).signum())
    }

    pub fn neighbors(self) -> impl Iterator<Item = Pos> {
        Dir::ALL.into_iter().map(move |d| self.step(d)).filter(|p| p.is_ok())
    }

    /// Index into a `COLNO * ROWNO` grid.
    pub fn index(self) -> usize {
        (self.y * COLNO + self.x) as usize
    }

    pub fn all() -> impl Iterator<Item = Pos> {
        (0..ROWNO).flat_map(|y| (1..COLNO).map(move |x| Pos::new(x, y)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Dir {
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
    NW,
}

impl Dir {
    pub const ALL: [Dir; 8] = [Dir::N, Dir::NE, Dir::E, Dir::SE, Dir::S, Dir::SW, Dir::W, Dir::NW];

    pub fn delta(self) -> (i32, i32) {
        match self {
            Dir::N => (0, -1),
            Dir::NE => (1, -1),
            Dir::E => (1, 0),
            Dir::SE => (1, 1),
            Dir::S => (0, 1),
            Dir::SW => (-1, 1),
            Dir::W => (-1, 0),
            Dir::NW => (-1, -1),
        }
    }

    pub fn from_delta(dx: i32, dy: i32) -> Option<Dir> {
        Dir::ALL.into_iter().find(|d| d.delta() == (dx, dy))
    }

    pub fn is_diagonal(self) -> bool {
        let (dx, dy) = self.delta();
        dx != 0 && dy != 0
    }

    pub fn opposite(self) -> Dir {
        let (dx, dy) = self.delta();
        Dir::from_delta(-dx, -dy).unwrap_or(self)
    }
}

/// Where a wand, spell, or thrown object is aimed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Aim {
    Dir(Dir),
    Up,
    Down,
    Myself,
}

/// A `COLNO * ROWNO` array addressed by [`Pos`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Grid<T> {
    cells: Vec<T>,
}

impl<T: Clone> Grid<T> {
    pub fn new(fill: T) -> Grid<T> {
        Grid { cells: vec![fill; (COLNO * ROWNO) as usize] }
    }
}

impl<T> Grid<T> {
    pub fn get(&self, p: Pos) -> Option<&T> {
        if p.x >= 0 && p.x < COLNO && p.y >= 0 && p.y < ROWNO {
            self.cells.get(p.index())
        } else {
            None
        }
    }

    pub fn get_mut(&mut self, p: Pos) -> Option<&mut T> {
        if p.x >= 0 && p.x < COLNO && p.y >= 0 && p.y < ROWNO {
            self.cells.get_mut(p.index())
        } else {
            None
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (Pos, &T)> {
        self.cells.iter().enumerate().map(|(i, c)| (Pos::new(i as i32 % COLNO, i as i32 / COLNO), c))
    }
}

impl<T> std::ops::Index<Pos> for Grid<T> {
    type Output = T;
    fn index(&self, p: Pos) -> &T {
        &self.cells[p.index()]
    }
}

impl<T> std::ops::IndexMut<Pos> for Grid<T> {
    fn index_mut(&mut self, p: Pos) -> &mut T {
        &mut self.cells[p.index()]
    }
}

/// `walk_path()` in `src/dothrow.c`: step from `a` toward `b`, stopping
/// before the first square `ok` rejects. Returns where the walk ended.
pub fn walk_path(a: Pos, b: Pos, mut ok: impl FnMut(Pos) -> bool) -> Pos {
    let (mut dx, mut dy) = (b.x - a.x, b.y - a.y);
    let (xc, yc) = (if dx < 0 { -1 } else { 1 }, if dy < 0 { -1 } else { 1 });
    dx = dx.abs();
    dy = dy.abs();
    let (mut x, mut y) = (a.x, a.y);
    let mut err = 0;
    let (long, short) = if dx < dy { (dy, dx) } else { (dx, dy) };
    for _ in 0..long {
        let prev = Pos::new(x, y);
        if dx < dy {
            y += yc;
        } else {
            x += xc;
        }
        err += short << 1;
        if err > long {
            if dx < dy {
                x += xc;
            } else {
                y += yc;
            }
            err -= long << 1;
        }
        if !ok(Pos::new(x, y)) {
            return prev;
        }
    }
    b
}

/// Points on the line from `a` to `b`, excluding `a`, including `b`
/// (Bresenham, as `clear_path` in `src/vision.c` walks it).
pub fn line(a: Pos, b: Pos) -> Vec<Pos> {
    let mut out = Vec::new();
    let (dx, dy) = ((b.x - a.x).abs(), -(b.y - a.y).abs());
    let (sx, sy) = ((b.x - a.x).signum(), (b.y - a.y).signum());
    let mut err = dx + dy;
    let (mut x, mut y) = (a.x, a.y);
    while (x, y) != (b.x, b.y) {
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
        out.push(Pos::new(x, y));
    }
    out
}
