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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RoomKind {
    #[default]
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

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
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
    /// `THEMEROOM`: never turned into a shop or other special room.
    #[serde(default)]
    pub themed: bool,
    /// Gets no random contents (`needfill != FILL_NORMAL`).
    #[serde(default)]
    pub unfilled: bool,
    /// Left out of the corridors (`!needjoining`).
    #[serde(default)]
    pub unjoined: bool,
    /// Lies inside this other room.
    #[serde(default)]
    pub parent: Option<usize>,
    /// Shaped by a flood fill, so only squares marked with the room belong.
    #[serde(default)]
    pub irregular: bool,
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
    /// Lava vents puffs of poison gas (`fumaroles`, the Plane of Fire).
    #[serde(default)]
    pub fumaroles: bool,
    /// Magic mapping shows nothing (`nommap`).
    #[serde(default)]
    pub no_magic_map: bool,
}

/// An air bubble on the Plane of Water or a cloud on the Plane of Air
/// (`struct bubble`): rows of a bit mask, drifting by `dx`, `dy`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bubble {
    pub x: i32,
    pub y: i32,
    pub dx: i32,
    pub dy: i32,
    pub width: i32,
    pub rows: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Altar {
    pub pos: Pos,
    /// 1 lawful, 0 neutral, -1 chaotic, -128 unaligned (Moloch).
    pub alignment: i32,
    /// A high altar of the Sanctum or the Astral Plane (`AM_SANCTUM`).
    #[serde(default)]
    pub high: bool,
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
    /// Phasing creatures cannot pass (`W_NONPASSWALL`).
    #[serde(default)]
    pub nopasswall: bool,
    /// What a fountain or sink has given up already (`looted`, the
    /// [`looted`] bits).
    #[serde(default)]
    pub looted: u8,
    /// A magic fountain that raises attributes (`blessedftn`).
    #[serde(default)]
    pub magic_fountain: bool,
    /// A grave whose ghoul has been roused (`disturbed`).
    #[serde(default)]
    pub disturbed: bool,
    /// A grave with nobody in it (`emptygrave`).
    #[serde(default)]
    pub empty_grave: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Cell {
            terrain: Terrain::Stone,
            lit: false,
            room: None,
            nondiggable: false,
            nopasswall: false,
            looted: 0,
            magic_fountain: false,
            disturbed: false,
            empty_grave: false,
        }
    }
}

/// [`Cell::looted`] bits (`rm.h`).
pub mod looted {
    /// A fountain's gem or coins were found (`F_LOOTED`).
    pub const F_LOOTED: u8 = 1;
    /// Minetown's watch warned about this fountain (`F_WARNED`).
    pub const F_WARNED: u8 = 2;
    /// A sink's black pudding came up (`S_LPUDDING`).
    pub const S_LPUDDING: u8 = 1;
    /// A sink's dish washer came back (`S_LDWASHER`).
    pub const S_LDWASHER: u8 = 2;
    /// A sink's ring was found (`S_LRING`).
    pub const S_LRING: u8 = 4;
}

/// A drawbridge: the span over the moat and the portcullis square in the
/// wall behind it (`DRAWBRIDGE_UP`/`DOWN` and `DBWALL`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Drawbridge {
    pub span: Pos,
    pub wall: Pos,
    /// What the raised span leaves exposed: moat, lava, or ice.
    pub under: Terrain,
}

/// `des.exclusion()` zone kinds (`LR_TELE` .. `LR_MONGEN`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExclusionKind {
    Teleport,
    TeleportUp,
    TeleportDown,
    MonsterGeneration,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Exclusion {
    pub kind: ExclusionKind,
    pub lo: Pos,
    pub hi: Pos,
}

/// `des.teleport_region()`: where arrivals land (`updest`/`dndest`), and
/// the box teleports may not cross.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TeleRegion {
    /// Arrivals from above (`Some(false)`, "down"), below (`Some(true)`),
    /// or either.
    pub up: Option<bool>,
    pub lo: Pos,
    pub hi: Pos,
    pub exclude: Option<(Pos, Pos)>,
}

/// Timed changes attached to a level square or object.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum LevelTimerKind {
    /// `MELT_ICE_AWAY`.
    MeltIce(Pos),
    /// `ZOMBIFY_MON`: a buried corpse rises as a zombie.
    Zombify(ObjectId),
    /// `REVIVE_MON`: a Rider gets up again.
    Revive(ObjectId),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LevelTimer {
    pub turn: u64,
    pub kind: LevelTimerKind,
}

pub(crate) fn within(p: Pos, lo: Pos, hi: Pos) -> bool {
    p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y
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
    #[serde(default)]
    pub tele_regions: Vec<TeleRegion>,
    #[serde(default)]
    pub exclusions: Vec<Exclusion>,
    /// Shown once on first arrival (`des.message`).
    pub arrival_message: Option<String>,
    /// Branch entry (e.g. the Mines staircase) leads here.
    pub branch: Option<(Pos, LevelKey)>,
    /// Portals a script placed by level name (the fake Wizard's Towers).
    #[serde(default)]
    pub portals: Vec<(Pos, LevelKey)>,
    pub visited: bool,
    #[serde(default)]
    pub clouds: Vec<crate::region::GasCloud>,
    #[serde(default)]
    pub drawbridges: Vec<Drawbridge>,
    #[serde(default)]
    pub timers: Vec<LevelTimer>,
    #[serde(default)]
    pub bubbles: Vec<Bubble>,
    /// Bubbles move front to back on alternate turns.
    #[serde(default)]
    pub bubbles_up: bool,
    /// The turn the hero last left, so time can catch up on return.
    #[serde(default)]
    pub left_at: u64,
    /// Shop walls and doors the hero broke, awaiting repair
    /// (`level.damagelist`).
    #[serde(default)]
    pub damage: Vec<ShopDamage>,
    /// A vault guard's dug passage left behind when the guard went, with
    /// what each square was; it closes from the vault end as the hero
    /// stops seeing it (`egd->fakecorr` of a parked guard).
    #[serde(default)]
    pub fake_corridor: Vec<(Pos, Terrain)>,
}

/// One broken spot of a shop (`struct damage`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShopDamage {
    pub pos: Pos,
    /// What it was before.
    pub terrain: Terrain,
    pub when: u64,
    pub cost: i64,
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
            tele_regions: Vec::new(),
            exclusions: Vec::new(),
            arrival_message: None,
            branch: None,
            portals: Vec::new(),
            visited: false,
            clouds: Vec::new(),
            drawbridges: Vec::new(),
            timers: Vec::new(),
            bubbles: Vec::new(),
            bubbles_up: false,
            left_at: 0,
            damage: Vec::new(),
            fake_corridor: Vec::new(),
        }
    }

    /// `is_exclusion_zone()`: teleport kinds also match the general zone.
    pub fn is_excluded(&self, kind: ExclusionKind, p: Pos) -> bool {
        self.exclusions.iter().any(|z| {
            let matches = z.kind == kind
                || (z.kind == ExclusionKind::Teleport && matches!(kind, ExclusionKind::TeleportUp | ExclusionKind::TeleportDown));
            matches && within(p, z.lo, z.hi)
        })
    }

    /// `tele_jump_ok()`: a teleport may not cross into or out of a
    /// teleport region's excluded box.
    pub fn tele_jump_ok(&self, from: Pos, to: Pos) -> bool {
        to.is_ok()
            && self.tele_regions.iter().all(|r| match r.exclude {
                Some((lo, hi)) => within(from, lo, hi) == within(to, lo, hi),
                None => true,
            })
    }

    /// `find_drawbridge()`: the drawbridge whose span or portcullis is `p`.
    pub fn drawbridge_at(&self, p: Pos) -> Option<Drawbridge> {
        self.drawbridges.iter().find(|d| d.span == p || d.wall == p).copied()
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

    /// `choose_trapnote()`: an unused squeaky-board pitch, or a random
    /// one if every note is already taken. `except` is a board being
    /// replaced, so its old pitch can be reused.
    pub fn choose_trap_note(&self, rng: &mut Rng, except: Option<Pos>) -> u8 {
        let mut used = [false; 12];
        for t in &self.traps {
            if t.kind == TrapKind::SqueakyBoard && Some(t.pos) != except {
                used[(t.note % 12) as usize] = true;
            }
        }
        let free: Vec<u8> = (0..12).filter(|&n| !used[n as usize]).collect();
        if free.is_empty() {
            rng.rn2(12) as u8
        } else {
            free[rng.rn2(free.len() as i32) as usize]
        }
    }

    /// Place a trap, rolling a squeaky board's note when the trap is made.
    pub fn add_trap_rng(&mut self, kind: TrapKind, p: Pos, rng: &mut Rng) {
        let note = if kind == TrapKind::SqueakyBoard { self.choose_trap_note(rng, Some(p)) } else { 0 };
        self.remove_trap(p);
        let mut trap = Trap::new(kind, p);
        trap.note = note;
        self.traps.push(trap);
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
        self.altars.push(Altar { pos: p, alignment, high: false });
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
