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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dungeon {
    pub dungeons: Vec<DungeonInfo>,
    /// Special level script chosen for a level (`oracle`, `bigrm-3`, `Arc-strt`).
    pub specials: Vec<(LevelKey, String)>,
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
                }
            })
            .collect();

        let mut specials: Vec<(LevelKey, String)> = Vec::new();
        for (d, spec) in specs.iter().enumerate() {
            let n = dungeons[d].levels as i32;
            for l in &spec.levels {
                if l.chance > 0 && rng.rn2(100) >= l.chance {
                    continue;
                }
                let chain = l.chainlevel.as_ref().and_then(|c| {
                    specials.iter().find(|(k, s)| k.dungeon == d as u8 && base_name(s) == c.as_str()).map(|(k, _)| k.level as i32)
                });
                let lo = match chain {
                    Some(c) => c + l.base,
                    None if l.base < 0 => n + l.base + 1,
                    None => l.base,
                };
                // `place_level()`: a free level within the allowed range.
                let taken = |at: i32| specials.iter().any(|(k, _)| k.dungeon == d as u8 && k.level as i32 == at);
                let span = l.range.max(1);
                let free: Vec<i32> = (lo..lo + span).map(|a| a.clamp(1, n)).filter(|a| !taken(*a)).collect();
                let at = if free.is_empty() {
                    // The range is full: the nearest free level, trying
                    // shallower first so the bottom levels stay as laid out.
                    (1..n)
                        .flat_map(|step| [lo - step, lo + span - 1 + step])
                        .find(|a| (1..=n).contains(a) && !taken(*a))
                        .unwrap_or_else(|| lo.clamp(1, n))
                } else {
                    free[rng.rn2(free.len() as i32) as usize]
                };
                let mut name = l.name.replace("x-", &format!("{role_code}-"));
                if l.nlevels > 1 {
                    name = format!("{name}-{}", rng.rnd(l.nlevels));
                }
                specials.push((LevelKey::new(d as u8, at as u8), name));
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
                let mut at = match chain {
                    Some(c) => c + b.base,
                    None if b.base < 0 => n + b.base + 1,
                    None => b.base,
                };
                if b.range > 0 {
                    at += rng.rn2(b.range);
                }
                at = at.clamp(1, n);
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

        Dungeon { dungeons, specials, branches }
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

    pub fn find_special(&self, base: &str) -> Option<LevelKey> {
        self.specials.iter().find(|(_, s)| base_name(s) == base || s == base).map(|(k, _)| *k)
    }

    pub fn dungeon_named(&self, name: &str) -> Option<u8> {
        self.dungeons.iter().position(|d| d.name == name).map(|i| i as u8)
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
}
