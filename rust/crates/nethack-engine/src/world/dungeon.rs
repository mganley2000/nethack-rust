//! Dungeon layout: branches, their depths, and where special levels go
//! (`src/dungeon.c`, driven by `dat/dungeon.lua`).

use serde::{Deserialize, Serialize};

use super::level::LevelKey;
use crate::rng::Rng;

/// One `levels = { ... }` entry of `dat/dungeon.lua`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LevelSpec {
    pub name: String,
    pub base: i32,
    pub range: i32,
    pub chance: i32,
    pub nlevels: i32,
    pub chainlevel: Option<String>,
    /// `bonetag` on a special level (`O` for the Oracle). None means no bones.
    #[serde(default)]
    pub boneid: Option<String>,
}

/// One `branches = { ... }` entry.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BranchSpec {
    pub name: String,
    pub base: i32,
    pub range: i32,
    pub chainlevel: Option<String>,
    /// `stairs` (default), `portal`, or `no_down`.
    pub branchtype: String,
    pub up: bool,
}

/// One dungeon of `dat/dungeon.lua`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DungeonSpec {
    pub name: String,
    pub base: i32,
    pub range: i32,
    /// Level the hero arrives on; negative counts from the bottom.
    pub entry: i32,
    pub flags: Vec<String>,
    pub lvlfill: Option<String>,
    pub protofile: Option<String>,
    /// Script whose `themerooms_generate()` makes this dungeon's rooms.
    #[serde(default)]
    pub themerooms: Option<String>,
    /// Dungeon `bonetag` (`D`, `G`, `M`, ...).
    #[serde(default)]
    pub boneid: Option<String>,
    pub levels: Vec<LevelSpec>,
    pub branches: Vec<BranchSpec>,
}

impl DungeonSpec {
    /// Layout used when no `dat/` directory is available: the Dungeons of
    /// Doom and the Gnomish Mines, without special levels.
    pub fn builtin() -> Vec<DungeonSpec> {
        vec![
            DungeonSpec {
                name: "The Dungeons of Doom".into(),
                base: 25,
                range: 5,
                boneid: Some("D".into()),
                branches: vec![BranchSpec {
                    name: "The Gnomish Mines".into(),
                    base: 2,
                    range: 3,
                    branchtype: "stairs".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            DungeonSpec {
                name: "The Gnomish Mines".into(),
                base: 8,
                range: 2,
                flags: vec!["mazelike".into()],
                boneid: Some("M".into()),
                ..Default::default()
            },
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkKind {
    Stairs,
    Portal,
    /// Reached only by falling (castle trap doors into Gehennom).
    NoDown,
}

/// A connection from one dungeon into another.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Branch {
    pub from: LevelKey,
    pub to: LevelKey,
    pub kind: LinkKind,
    /// Leads upward from `from` (Sokoban, Vlad's Tower).
    pub up: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DungeonInfo {
    pub name: String,
    pub levels: u8,
    /// Depth of level 1.
    pub depth_start: i32,
    /// Levels are numbered downward from 1 but entered at `entry`.
    pub entry: u8,
    pub maze_like: bool,
    pub hellish: bool,
    pub fill: Option<String>,
    pub protofile: Option<String>,
    #[serde(default)]
    pub themerooms: Option<String>,
    /// Dungeon bones tag; empty means this dungeon never leaves bones.
    #[serde(default)]
    pub boneid: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dungeon {
    pub dungeons: Vec<DungeonInfo>,
    /// Special level script chosen for a level (`oracle`, `bigrm-3`, `Arc-strt`).
    pub specials: Vec<(LevelKey, String)>,
    /// Bones letter for a special, if that special is allowed to leave bones.
    #[serde(default)]
    pub special_boneids: Vec<(LevelKey, Option<String>)>,
    pub branches: Vec<Branch>,
}

impl Dungeon {
    /// Lay out the dungeons the way `init_dungeons()` does: pick each
    /// dungeon's length, then place special levels and branch points.
    /// `role_code` replaces the `x` in quest level names.
    pub fn generate(specs: &[DungeonSpec], rng: &mut Rng, role_code: &str) -> Dungeon {
        let mut dungeons: Vec<DungeonInfo> = specs
            .iter()
            .map(|s| {
                let levels = if s.range > 0 { rng.rn1(s.range, s.base) } else { s.base }.clamp(1, 60);
                let entry = if s.entry < 0 { levels + s.entry + 1 } else { s.entry.max(1) };
                DungeonInfo {
                    name: s.name.clone(),
                    levels: levels as u8,
                    depth_start: 1,
                    entry: entry.clamp(1, levels) as u8,
                    maze_like: s.flags.iter().any(|f| f == "mazelike"),
                    hellish: s.flags.iter().any(|f| f == "hellish"),
                    fill: s.lvlfill.clone(),
                    protofile: s.protofile.clone(),
                    themerooms: s.themerooms.clone(),
                    boneid: s.boneid.clone(),
                }
            })
            .collect();

        let mut specials: Vec<(LevelKey, String)> = Vec::new();
        let mut special_boneids: Vec<(LevelKey, Option<String>)> = Vec::new();
        for (d, spec) in specs.iter().enumerate() {
            let n = dungeons[d].levels as i32;
            // `init_level()`: which of the dungeon's special levels this
            // game has.
            let made: Vec<bool> = spec.levels.iter().map(|l| !(l.chance > 0 && rng.rn2(100) >= l.chance)).collect();
            let mut placed: Vec<Option<i32>> = vec![None; spec.levels.len()];
            if !place_level(&spec.levels, &made, 0, n, &mut placed, rng) {
                place_nearest(&spec.levels, &made, n, &mut placed, rng);
            }
            for (i, l) in spec.levels.iter().enumerate() {
                let Some(at) = placed[i] else { continue };
                let mut name = l.name.replace("x-", &format!("{role_code}-"));
                if l.nlevels > 1 {
                    name = format!("{name}-{}", rng.rnd(l.nlevels));
                }
                let key = LevelKey::new(d as u8, at as u8);
                specials.push((key, name));
                special_boneids.push((key, l.boneid.clone()));
            }
        }

        let mut branches = Vec::new();
        for (d, spec) in specs.iter().enumerate() {
            let n = dungeons[d].levels as i32;
            for b in &spec.branches {
                let Some(target) = specs.iter().position(|s| s.name == b.name) else { continue };
                let chain = b.chainlevel.as_ref().and_then(|c| {
                    specials.iter().find(|(k, s)| k.dungeon == d as u8 && base_name(s) == c.as_str()).map(|(k, _)| k.level as i32)
                });
                let (base, num) = level_range(b.base, b.range, chain, n);
                // `parent_dlevel()`: try for a level without a branch yet.
                let start = rng.rn2(num);
                let mut i = start;
                loop {
                    i += 1;
                    if i >= num {
                        i = 0;
                    }
                    let lvl = base + i;
                    let busy = branches.iter().any(|br: &Branch| (br.from.dungeon == d as u8 && br.from.level as i32 == lvl) || (br.to.dungeon == d as u8 && br.to.level as i32 == lvl));
                    if !busy || i == start {
                        break;
                    }
                }
                let at = (base + i).clamp(1, n);
                let kind = match b.branchtype.as_str() {
                    "portal" => LinkKind::Portal,
                    "no_down" => LinkKind::NoDown,
                    _ => LinkKind::Stairs,
                };
                let to_level = dungeons[target].entry;
                branches.push(Branch {
                    from: LevelKey::new(d as u8, at as u8),
                    to: LevelKey::new(target as u8, to_level),
                    kind,
                    up: b.up,
                });
            }
        }

        // Depths follow the branch points: a dungeon below its parent starts
        // one deeper than the branch level; one above ends just over it.
        for _ in 0..dungeons.len() {
            for br in &branches {
                let parent_depth = dungeons[br.from.dungeon as usize].depth_start + br.from.level as i32 - 1;
                let child = &mut dungeons[br.to.dungeon as usize];
                child.depth_start = if br.up {
                    parent_depth - child.levels as i32
                } else if br.kind == LinkKind::NoDown {
                    parent_depth + 1
                } else {
                    parent_depth + 1 - (child.entry as i32 - 1)
                };
            }
        }

        Dungeon { dungeons, specials, special_boneids, branches }
    }

    pub fn depth(&self, k: LevelKey) -> i32 {
        self.dungeons.get(k.dungeon as usize).map_or(k.level as i32, |d| d.depth_start + k.level as i32 - 1)
    }

    pub fn info(&self, dungeon: u8) -> Option<&DungeonInfo> {
        self.dungeons.get(dungeon as usize)
    }

    pub fn special(&self, k: LevelKey) -> Option<&str> {
        self.specials.iter().find(|(lk, _)| *lk == k).map(|(_, s)| s.as_str())
    }

    /// Bones tag for a special level; `None` if the special has no `bonetag`.
    pub fn special_boneid(&self, k: LevelKey) -> Option<&str> {
        self.special_boneids.iter().find(|(lk, _)| *lk == k).and_then(|(_, b)| b.as_deref())
    }

    pub fn find_special(&self, base: &str) -> Option<LevelKey> {
        self.specials.iter().find(|(_, s)| base_name(s) == base || s == base).map(|(k, _)| *k)
    }

    pub fn dungeon_named(&self, name: &str) -> Option<u8> {
        self.dungeons.iter().position(|d| d.name == name).map(|i| i as u8)
    }

    /// Valley of the Dead (`find_hell()`).
    pub fn find_hell(&self) -> Option<LevelKey> {
        Some(LevelKey::new(self.dungeon_named("Gehennom")?, 1))
    }

    /// `get_level()`: the dungeon/level whose logical depth is `levnum`,
    /// walking up to a parent dungeon if `levnum` is shallower than this one.
    /// Past this dungeon's bottom stays on its last level (the caller may
    /// send a hop out of Doom into Gehennom before calling this).
    pub fn get_level(&self, from: LevelKey, levnum: i32) -> Option<LevelKey> {
        let mut dgn = from.dungeon;
        let info = self.info(dgn)?;
        if levnum <= 0 {
            return Some(from);
        }
        if levnum > info.depth_start + info.levels as i32 - 1 {
            return Some(LevelKey::new(dgn, info.levels));
        }
        while levnum < self.info(dgn)?.depth_start {
            let parent = self.branches.iter().find(|b| b.to.dungeon == dgn)?;
            dgn = parent.from.dungeon;
        }
        let start = self.info(dgn)?.depth_start;
        let n = self.info(dgn)?.levels as i32;
        let level = (levnum - start + 1).clamp(1, n);
        Some(LevelKey::new(dgn, level as u8))
    }

    pub fn branch_from(&self, k: LevelKey) -> Option<&Branch> {
        self.branches.iter().find(|b| b.from == k)
    }

    /// The level reached by ordinary stairs from `k`.
    pub fn stairs_dest(&self, k: LevelKey, up: bool) -> Option<LevelKey> {
        let info = self.info(k.dungeon)?;
        if up {
            if k.level > 1 {
                return Some(LevelKey::new(k.dungeon, k.level - 1));
            }
            // Top of a branch dungeon leads back to the parent level.
            self.branches.iter().find(|b| b.to.dungeon == k.dungeon && !b.up && b.kind == LinkKind::Stairs).map(|b| b.from)
        } else if k.level < info.levels {
            Some(LevelKey::new(k.dungeon, k.level + 1))
        } else {
            self.branches.iter().find(|b| b.to.dungeon == k.dungeon && b.up && b.kind == LinkKind::Stairs).map(|b| b.from)
        }
    }

    /// Where falling through a hole on `k` lands.
    pub fn below(&self, k: LevelKey) -> Option<LevelKey> {
        let info = self.info(k.dungeon)?;
        if k.level < info.levels {
            return Some(LevelKey::new(k.dungeon, k.level + 1));
        }
        self.branches.iter().find(|b| b.from == k && b.kind == LinkKind::NoDown).map(|b| b.to)
    }

    /// The level whose down stairs lead here; `None` above the top.
    pub fn above(&self, k: LevelKey) -> Option<LevelKey> {
        if k.level > 1 {
            return Some(LevelKey::new(k.dungeon, k.level - 1));
        }
        self.branches.iter().find(|b| b.to == k).map(|b| b.from)
    }

    pub fn level_name(&self, k: LevelKey) -> String {
        let d = self.info(k.dungeon).map_or("the dungeon", |d| d.name.as_str());
        format!("{d}, level {}", k.level)
    }
}

/// `bigrm-3` -> `bigrm`.
pub fn base_name(s: &str) -> &str {
    match s.rsplit_once('-') {
        Some((b, n)) if n.chars().all(|c| c.is_ascii_digit()) => b,
        _ => s,
    }
}

/// `level_range()`: the first allowed level (relative to `chain` when
/// given, else from the top, or from the bottom if negative) and how many
/// levels from there; a `range` of -1 runs to the bottom.
fn level_range(base: i32, range: i32, chain: Option<i32>, n: i32) -> (i32, i32) {
    let base = match chain {
        Some(c) => c + base,
        None if base < 0 => n + base + 1,
        None => base,
    }
    .clamp(1, n.max(1));
    let count = if range == -1 {
        n - base + 1
    } else if range > 0 {
        if base + range - 1 > n { n - base + 1 } else { range }
    } else {
        1
    };
    (base, count.max(1))
}

/// Where `levels[i]`'s chain level ended up, if it has one.
fn chain_of(levels: &[LevelSpec], i: usize, placed: &[Option<i32>]) -> Option<i32> {
    let c = levels[i].chainlevel.as_deref()?;
    (0..i).find(|j| levels[*j].name == c).and_then(|j| placed[j])
}

/// `place_level()`: put each special level on a free level in its range,
/// backing up to try other choices for earlier ones when a later one has
/// nowhere to go.
fn place_level(levels: &[LevelSpec], made: &[bool], i: usize, n: i32, placed: &mut [Option<i32>], rng: &mut Rng) -> bool {
    if i == levels.len() {
        return true;
    }
    if !made[i] {
        return place_level(levels, made, i + 1, n, placed, rng);
    }
    let (start, count) = level_range(levels[i].base, levels[i].range, chain_of(levels, i, placed), n);
    let mut map: Vec<i32> = (start..start + count).filter(|a| !placed[..i].contains(&Some(*a))).collect();
    while !map.is_empty() {
        let pick = map[rng.rn2(map.len() as i32) as usize];
        placed[i] = Some(pick);
        if place_level(levels, made, i + 1, n, placed, rng) {
            return true;
        }
        map.retain(|a| *a != pick);
    }
    placed[i] = None;
    false
}

/// When no arrangement fits (vanilla panics), each level takes the nearest
/// free level to its range instead.
fn place_nearest(levels: &[LevelSpec], made: &[bool], n: i32, placed: &mut [Option<i32>], rng: &mut Rng) {
    placed.iter_mut().for_each(|p| *p = None);
    for i in 0..levels.len() {
        if !made[i] {
            continue;
        }
        let (lo, span) = level_range(levels[i].base, levels[i].range, chain_of(levels, i, placed), n);
        let taken = |at: i32, placed: &[Option<i32>]| placed.contains(&Some(at));
        let free: Vec<i32> = (lo..lo + span).filter(|a| !taken(*a, placed)).collect();
        placed[i] = Some(if free.is_empty() {
            (1..n).flat_map(|step| [lo - step, lo + span - 1 + step]).find(|a| (1..=n).contains(a) && !taken(*a, placed)).unwrap_or(lo)
        } else {
            free[rng.rn2(free.len() as i32) as usize]
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_layout_places_mines_branch() {
        let mut rng = Rng::new(3);
        let d = Dungeon::generate(&DungeonSpec::builtin(), &mut rng, "Val");
        assert!((25..30).contains(&(d.dungeons[0].levels as i32)));
        let mines = &d.branches[0];
        assert!((2..=4).contains(&mines.from.level));
        assert_eq!(d.dungeons[1].depth_start, mines.from.level as i32 + 1);
        assert_eq!(d.stairs_dest(LevelKey::new(1, 1), true), Some(mines.from));
    }

    #[test]
    fn placement_backs_up_when_a_later_level_has_no_room() {
        // "a" may go on 2 or 3, but "b" fits only on 2: whenever "a" takes
        // 2 first, placement must back up and move it to 3.
        let level = |name: &str, base, range| LevelSpec { name: name.into(), base, range, chance: 0, nlevels: 0, chainlevel: None, boneid: None };
        let levels = vec![level("a", 2, 2), level("b", 2, 0)];
        let made = vec![true, true];
        for seed in 0..40 {
            let mut rng = Rng::new(seed);
            let mut placed = vec![None; 2];
            assert!(place_level(&levels, &made, 0, 10, &mut placed, &mut rng));
            assert_eq!(placed, vec![Some(3), Some(2)]);
        }
        let chained = vec![level("a", 4, 0), LevelSpec { chainlevel: Some("a".into()), ..level("c", 1, 0) }];
        let mut placed = vec![None; 2];
        assert!(place_level(&chained, &made, 0, 10, &mut placed, &mut Rng::new(1)));
        assert_eq!(placed, vec![Some(4), Some(5)], "chained one below its parent");
    }
}
