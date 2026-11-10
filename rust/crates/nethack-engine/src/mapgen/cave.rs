//! Cave levels (`src/mkmap.c`): random fill, smoothing, joining regions.

use crate::geom::{Grid, Pos, COLNO, ROWNO};
use crate::rng::Rng;
use crate::world::{Level, Terrain};

fn interior(p: Pos) -> bool {
    p.x >= 2 && p.x < COLNO - 2 && p.y >= 1 && p.y < ROWNO - 1
}

/// Fill the level with a joined cave. `lit` lights every open cell.
pub fn make_cave(level: &mut Level, rng: &mut Rng, lit: bool, walled: bool) {
    let mut open = Grid::new(false);
    for p in Pos::all().filter(|p| interior(*p)) {
        open[p] = rng.rn2(100) < 40;
    }
    // Smoothing passes, like pass_one..pass_three.
    for pass in 0..4 {
        let mut next = open.clone();
        for p in Pos::all().filter(|p| interior(*p)) {
            let n = p.neighbors().filter(|q| open.get(*q).copied().unwrap_or(false)).count();
            next[p] = match pass {
                0 | 1 => n >= 5 || (open[p] && n >= 4),
                _ => n >= 4 || (open[p] && n >= 3),
            };
        }
        open = next;
    }
    // Find regions; drop tiny ones and connect the rest.
    let mut region = Grid::new(0usize);
    let mut regions: Vec<Vec<Pos>> = Vec::new();
    for p in Pos::all() {
        if !open[p] || region[p] != 0 {
            continue;
        }
        let id = regions.len() + 1;
        let mut stack = vec![p];
        let mut cells = Vec::new();
        region[p] = id;
        while let Some(c) = stack.pop() {
            cells.push(c);
            for q in [c.offset(1, 0), c.offset(-1, 0), c.offset(0, 1), c.offset(0, -1)] {
                if open.get(q).copied().unwrap_or(false) && region[q] == 0 {
                    region[q] = id;
                    stack.push(q);
                }
            }
        }
        regions.push(cells);
    }
    for r in regions.iter().filter(|r| r.len() < 4) {
        for p in r {
            open[*p] = false;
        }
    }
    regions.retain(|r| r.len() >= 4);
    regions.sort_by_key(|r| std::cmp::Reverse(r.len()));
    for i in 1..regions.len() {
        let a = regions[i][rng.rn2(regions[i].len() as i32) as usize];
        let b = regions[0][rng.rn2(regions[0].len() as i32) as usize];
        let mut p = a;
        while p != b {
            open[p] = true;
            if p.x != b.x && (p.y == b.y || rng.rn2(2) == 0) {
                p.x += (b.x - p.x).signum();
            } else {
                p.y += (b.y - p.y).signum();
            }
        }
    }
    if regions.is_empty() {
        for x in 10..20 {
            open[Pos::new(x, 10)] = true;
        }
    }
    for p in Pos::all() {
        if open[p] {
            level.set_terrain(p, Terrain::Room);
            if let Some(c) = level.cells.get_mut(p) {
                c.lit = lit;
            }
        }
    }
    if walled {
        level.wallify();
        if lit {
            for p in Pos::all() {
                if level.terrain(p).is_wall() {
                    if let Some(c) = level.cells.get_mut(p) {
                        c.lit = true;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::LevelKey;

    #[test]
    fn cave_is_connected() {
        let mut rng = Rng::new(11);
        let mut level = Level::new(LevelKey::new(1, 1));
        make_cave(&mut level, &mut rng, true, true);
        let floor: Vec<Pos> = Pos::all().filter(|p| level.terrain(*p) == Terrain::Room).collect();
        assert!(floor.len() > 200);
        let mut seen = std::collections::HashSet::new();
        let mut stack = vec![floor[0]];
        while let Some(p) = stack.pop() {
            if !seen.insert(p) {
                continue;
            }
            for q in [p.offset(1, 0), p.offset(-1, 0), p.offset(0, 1), p.offset(0, -1)] {
                if level.terrain(q) == Terrain::Room {
                    stack.push(q);
                }
            }
        }
        assert_eq!(seen.len(), floor.len());
    }
}
