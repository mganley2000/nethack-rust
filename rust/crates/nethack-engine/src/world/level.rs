//! One dungeon level: terrain, rooms, stairs, traps, and what is where.

use serde::{Deserialize, Serialize};

use super::terrain::{DoorState, Terrain, WallKind};
use super::trap::{Trap, TrapKind};
use crate::geom::{Grid, Pos, COLNO, ROWNO};
use crate::ids::{MonsterId, ObjectId};
use crate::rng::Rng;
use crate::view::Remembered;

/// Dungeon branch index and 1-based level within it (`d_level`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LevelKey {
    pub dungeon: u8,
    pub level: u8,
}

impl LevelKey {
    pub const fn new(dungeon: u8, level: u8) -> LevelKey {
        LevelKey { dungeon, level }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShopKind {
    General,
    Armor,
    Scrolls,
    Potions,
    Weapons,
    Food,
    Rings,
    Wands,
    Tools,
    Books,
    HealthFood,
    Candles,
}

impl ShopKind {
    /// `shtypes[]` probabilities for random shops (percent).
    pub const RANDOM: [(ShopKind, i32); 10] = [
        (ShopKind::General, 42),
        (ShopKind::Armor, 14),
        (ShopKind::Scrolls, 10),
        (ShopKind::Potions, 10),
        (ShopKind::Weapons, 5),
        (ShopKind::Food, 5),
        (ShopKind::Rings, 3),
        (ShopKind::Wands, 3),
        (ShopKind::Tools, 3),
        (ShopKind::Books, 5),
    ];

    pub fn name(self) -> &'static str {
        match self {
            ShopKind::General => "general store",
            ShopKind::Armor => "used armor dealership",
            ShopKind::Scrolls => "second-hand bookstore",
            ShopKind::Potions => "liquor emporium",
            ShopKind::Weapons => "antique weapons outlet",
            ShopKind::Food => "delicatessen",
            ShopKind::Rings => "jewelers",
            ShopKind::Wands => "quality apparel and accessories",
            ShopKind::Tools => "hardware store",
            ShopKind::Books => "rare books",
            ShopKind::HealthFood => "health food store",
            ShopKind::Candles => "lighting store",
        }
    }

    pub fn from_lua_name(name: &str) -> Option<ShopKind> {
        Some(match name {
            "shop" | "general store" => ShopKind::General,
            "armor shop" => ShopKind::Armor,
            "scroll shop" => ShopKind::Scrolls,
            "potion shop" => ShopKind::Potions,
            "weapon shop" => ShopKind::Weapons,
            "food shop" => ShopKind::Food,
            "ring shop" => ShopKind::Rings,
            "wand shop" => ShopKind::Wands,
            "tool shop" => ShopKind::Tools,
            "book shop" => ShopKind::Books,
            "health food shop" => ShopKind::HealthFood,
            "candle shop" => ShopKind::Candles,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RoomKind {
    Ordinary,
    Shop(ShopKind),
    Zoo,
    Court,
    Morgue,
    Barracks,
    Beehive,
    Temple,
    Delphi,
    Vault,
    LeprechaunHall,
    AntHole,
    CockatriceNest,
    Swamp,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Room {
    /// Interior bounds, inclusive.
    pub lx: i32,
    pub ly: i32,
    pub hx: i32,
    pub hy: i32,
    pub lit: bool,
    pub kind: RoomKind,
    pub doors: Vec<Pos>,
    #[serde(default)]
    pub keeper: Option<MonsterId>,
}

impl Room {
    pub fn contains(&self, p: Pos) -> bool {
        p.x >= self.lx && p.x <= self.hx && p.y >= self.ly && p.y <= self.hy
    }

    /// Interior plus walls.
    pub fn contains_with_walls(&self, p: Pos) -> bool {
        p.x >= self.lx - 1 && p.x <= self.hx + 1 && p.y >= self.ly - 1 && p.y <= self.hy + 1
    }

    pub fn random_spot(&self, rng: &mut Rng) -> Pos {
        Pos::new(rng.rn1(self.hx - self.lx + 1, self.lx), rng.rn1(self.hy - self.ly + 1, self.ly))
    }

    pub fn cells(&self) -> impl Iterator<Item = Pos> + '_ {
        (self.ly..=self.hy).flat_map(move |y| (self.lx..=self.hx).map(move |x| Pos::new(x, y)))
    }

    pub fn area(&self) -> i32 {
        (self.hx - self.lx + 1) * (self.hy - self.ly + 1)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stairway {
    pub pos: Pos,
    pub up: bool,
    pub ladder: bool,
    /// Where it leads; None until the destination is decided.
    pub dest: Option<LevelKey>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LevelFlags {
    pub no_teleport: bool,
    pub hard_floor: bool,
    pub no_dig_walls: bool,
    pub sokoban: bool,
    pub maze_like: bool,
    pub town: bool,
    pub graveyard: bool,
    pub premapped: bool,
    pub no_monster_generation: bool,
    /// A wand of stasis keeps teleportation from working until this turn.
    #[serde(default)]
    pub stasis_until: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Altar {
    pub pos: Pos,
    /// 1 lawful, 0 neutral, -1 chaotic, -128 unaligned (Moloch).
    pub alignment: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Engraving {
    pub pos: Pos,
    pub text: String,
    #[serde(default)]
    pub kind: EngraveKind,
}

/// How an engraving was made (`DUST` .. `HEADSTONE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EngraveKind {
    #[default]
    Dust,
    Engrave,
    Burn,
    Mark,
    Blood,
    Headstone,
}

impl EngraveKind {
    /// The names level scripts use.
    pub fn from_script(s: &str) -> Option<EngraveKind> {
        Some(match s {
            "dust" => EngraveKind::Dust,
            "engrave" => EngraveKind::Engrave,
            "burn" => EngraveKind::Burn,
            "mark" => EngraveKind::Mark,
            "blood" => EngraveKind::Blood,
            "headstone" => EngraveKind::Headstone,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub terrain: Terrain,
    pub lit: bool,
    pub room: Option<u8>,
    pub nondiggable: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Cell { terrain: Terrain::Stone, lit: false, room: None, nondiggable: false }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Level {
    pub key: LevelKey,
    /// Special level name (`oracle`, `minetn-1`), if generated from a script.
    pub special: Option<String>,
    pub cells: Grid<Cell>,
    pub monsters: Grid<Option<MonsterId>>,
    pub objects: Grid<Vec<ObjectId>>,
    /// What the hero remembers seeing.
    pub memory: Grid<Remembered>,
    pub rooms: Vec<Room>,
    pub stairs: Vec<Stairway>,
    pub traps: Vec<Trap>,
    pub engravings: Vec<Engraving>,
    pub altars: Vec<Altar>,
    pub flags: LevelFlags,
    /// Where arriving from above (`up_region`) or below may land, if constrained.
    pub arrival_regions: Vec<(bool, Pos, Pos)>,
    /// Shown once on first arrival (`des.message`).
    pub arrival_message: Option<String>,
    /// Branch entry (e.g. the Mines staircase) leads here.
    pub branch: Option<(Pos, LevelKey)>,
    pub visited: bool,
    #[serde(default)]
    pub clouds: Vec<crate::region::GasCloud>,
}

impl Level {
    pub fn new(key: LevelKey) -> Level {
        Level {
            key,
            special: None,
            cells: Grid::new(Cell::default()),
            monsters: Grid::new(None),
            objects: Grid::new(Vec::new()),
            memory: Grid::new(Remembered::default()),
            rooms: Vec::new(),
            stairs: Vec::new(),
            traps: Vec::new(),
            engravings: Vec::new(),
            altars: Vec::new(),
            flags: LevelFlags::default(),
            arrival_regions: Vec::new(),
            arrival_message: None,
            branch: None,
            visited: false,
            clouds: Vec::new(),
        }
    }

    pub fn terrain(&self, p: Pos) -> Terrain {
        self.cells.get(p).map_or(Terrain::Stone, |c| c.terrain)
    }

    pub fn set_terrain(&mut self, p: Pos, t: Terrain) {
        if let Some(c) = self.cells.get_mut(p) {
            c.terrain = t;
        }
    }

    pub fn monster_at(&self, p: Pos) -> Option<MonsterId> {
        self.monsters.get(p).copied().flatten()
    }

    pub fn objects_at(&self, p: Pos) -> &[ObjectId] {
        self.objects.get(p).map_or(&[], |v| v.as_slice())
    }

    pub fn trap_at(&self, p: Pos) -> Option<&Trap> {
        self.traps.iter().find(|t| t.pos == p)
    }

    pub fn trap_at_mut(&mut self, p: Pos) -> Option<&mut Trap> {
        self.traps.iter_mut().find(|t| t.pos == p)
    }

    pub fn remove_trap(&mut self, p: Pos) -> Option<Trap> {
        let i = self.traps.iter().position(|t| t.pos == p)?;
        Some(self.traps.remove(i))
    }

    pub fn add_trap(&mut self, kind: TrapKind, p: Pos) {
        self.remove_trap(p);
        self.traps.push(Trap::new(kind, p));
    }

    pub fn room_at(&self, p: Pos) -> Option<usize> {
        self.cells.get(p).and_then(|c| c.room).map(|r| r as usize)
    }

    pub fn is_lit(&self, p: Pos) -> bool {
        self.cells.get(p).is_some_and(|c| c.lit)
    }

    pub fn altar_at(&self, p: Pos) -> Option<&Altar> {
        self.altars.iter().find(|a| a.pos == p)
    }

    pub fn add_altar(&mut self, p: Pos, alignment: i32) {
        self.altars.retain(|a| a.pos != p);
        self.altars.push(Altar { pos: p, alignment });
        self.set_terrain(p, Terrain::Altar);
    }

    pub fn engraving_at(&self, p: Pos) -> Option<&Engraving> {
        self.engravings.iter().find(|e| e.pos == p)
    }

    pub fn stair(&self, up: bool) -> Option<&Stairway> {
        self.stairs.iter().find(|s| s.up == up)
    }

    pub fn stair_at(&self, p: Pos) -> Option<&Stairway> {
        self.stairs.iter().find(|s| s.pos == p)
    }

    /// A random position matching `ok`, trying random spots before scanning.
    pub fn random_pos(&self, rng: &mut Rng, ok: impl Fn(Pos) -> bool) -> Option<Pos> {
        for _ in 0..400 {
            let p = Pos::new(rng.rn1(COLNO - 2, 1), rng.rn2(ROWNO));
            if ok(p) {
                return Some(p);
            }
        }
        let all: Vec<Pos> = Pos::all().filter(|p| ok(*p)).collect();
        rng.choose(&all).copied()
    }

    /// Empty floor suitable for placing a creature.
    pub fn is_empty_floor(&self, p: Pos) -> bool {
        p.is_ok() && self.terrain(p).is_walkable() && self.monster_at(p).is_none() && !matches!(self.terrain(p), Terrain::Door(_))
    }

    /// Recompute wall shapes from their neighbors (`wallification()`).
    pub fn fix_walls(&mut self) {
        let is_wallish = |lvl: &Level, p: Pos| {
            matches!(lvl.terrain(p), Terrain::Wall(_) | Terrain::Door(_) | Terrain::SecretDoor)
        };
        let mut updates = Vec::new();
        for p in Pos::all() {
            if !self.terrain(p).is_wall() {
                continue;
            }
            let n = is_wallish(self, p.offset(0, -1));
            let s = is_wallish(self, p.offset(0, 1));
            let e = is_wallish(self, p.offset(1, 0));
            let w = is_wallish(self, p.offset(-1, 0));
            let kind = match (n, s, e, w) {
                (true, true, true, true) => WallKind::Cross,
                (true, true, true, false) => WallKind::TeeRight,
                (true, true, false, true) => WallKind::TeeLeft,
                (true, false, true, true) => WallKind::TeeUp,
                (false, true, true, true) => WallKind::TeeDown,
                (false, true, true, false) => WallKind::TopLeft,
                (false, true, false, true) => WallKind::TopRight,
                (true, false, true, false) => WallKind::BottomLeft,
                (true, false, false, true) => WallKind::BottomRight,
                (true, _, false, false) | (_, true, false, false) => WallKind::Vertical,
                _ => WallKind::Horizontal,
            };
            updates.push((p, kind));
        }
        for (p, k) in updates {
            self.set_terrain(p, Terrain::Wall(k));
        }
    }

    /// Surround open floor with walls where it touches solid rock (`wallify`).
    pub fn wallify(&mut self) {
        let mut walls = Vec::new();
        for p in Pos::all() {
            if self.terrain(p) != Terrain::Stone {
                continue;
            }
            let touches_floor = p
                .neighbors()
                .any(|q| !matches!(self.terrain(q), Terrain::Stone | Terrain::Wall(_)));
            if touches_floor {
                walls.push(p);
            }
        }
        for p in walls {
            self.set_terrain(p, Terrain::Wall(WallKind::Horizontal));
        }
        self.fix_walls();
    }

    pub fn door_state(&self, p: Pos) -> Option<DoorState> {
        match self.terrain(p) {
            Terrain::Door(d) => Some(d),
            _ => None,
        }
    }
}
