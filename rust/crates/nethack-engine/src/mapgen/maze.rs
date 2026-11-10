//! Maze levels (`src/mkmaze.c`): a wall grid carved by a random walk.

use crate::geom::{Pos, COLNO, ROWNO};
use crate::rng::Rng;
use crate::world::{Level, Terrain, WallKind};

/// Fill with walls, leaving maze cells at odd coordinates (`mazegrid`).
pub fn maze_grid(level: &mut Level) {
    for p in Pos::all() {
        let inside = p.x >= 2 && p.x <= COLNO - 3 && p.y >= 1 && p.y <= ROWNO - 2;
        level.set_terrain(p, if inside { Terrain::Wall(WallKind::Horizontal) } else { Terrain::Stone });
    }
}

fn is_maze_cell(p: Pos) -> bool {
    p.x >= 3 && p.x <= COLNO - 4 && p.y >= 2 && p.y <= ROWNO - 3 && p.x % 2 == 1 && p.y % 2 == 0
}

/// `walkfrom()`: depth-first carve starting at `start`.
pub fn maze_walk(level: &mut Level, rng: &mut Rng, start: Pos) {
    let start = Pos::new(start.x | 1, start.y & !1);
    if !is_maze_cell(start) {
        return;
    }
    let mut stack = vec![start];
    level.set_terrain(start, Terrain::Corridor);
    while let Some(&cur) = stack.last() {
        let mut dirs = [(2, 0), (-2, 0), (0, 2), (0, -2)];
        rng.shuffle(&mut dirs);
        let next = dirs.iter().map(|(dx, dy)| (cur.offset(*dx, *dy), cur.offset(dx / 2, dy / 2))).find(|(n, _)| {
            is_maze_cell(*n) && level.terrain(*n).is_wall()
        });
        match next {
            Some((n, mid)) => {
                level.set_terrain(mid, Terrain::Corridor);
                level.set_terrain(n, Terrain::Corridor);
                stack.push(n);
            }
            None => {
                stack.pop();
            }
        }
    }
}

/// A complete maze level.
pub fn make_maze(level: &mut Level, rng: &mut Rng) {
    maze_grid(level);
    let start = Pos::new(rng.rn1((COLNO - 8) / 2, 2) * 2 + 1, rng.rn1((ROWNO - 6) / 2, 1) * 2);
    maze_walk(level, rng, start);
    level.flags.maze_like = true;
    level.fix_walls();
}
