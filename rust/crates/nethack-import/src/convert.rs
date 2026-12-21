//! Vanilla records to engine state.
//!
//! The engine starts a game for the same character, for everything the
//! save does not carry (data directory, catalog defaults), then the
//! dungeon layout, levels, monsters, objects, hero, and discoveries are
//! replaced with the save's.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use nethack_content::{ArtifactKind, Catalog, GenFlag, MonsterKind, ObjectKind};
use nethack_engine::entity::{Buc, Disguise, Monster, MonsterRole, ObjLoc, Object, ShopkeeperState, SpeedMod};
use nethack_engine::hero::{Alignment, Gender, KnownSpell, PolyForm, QuestStatus};
use nethack_engine::ids::Store;
use nethack_engine::skills::{Skill, SKILLS};
use nethack_engine::view::Remembered;
use nethack_engine::world::dungeon::DungeonInfo;
use nethack_engine::world::{
    Altar, Branch, DoorState, Drawbridge, Dungeon, EngraveKind, Engraving, Exclusion, ExclusionKind, Level, LevelKey, LinkKind, Room,
    RoomKind, ShopKind, Stairway, TeleRegion, Terrain, Trap, TrapKind, WallKind,
};
use nethack_engine::{Game, MonsterId, NewGame, ObjectId, Pos, World};

use crate::restore::{VLevel, VMon, VObj, VRoom, VanillaSave, COLNO, ROWNO};
use crate::sfdata::{Record, Value};
use crate::ImportError;

const ROOMOFFSET: i64 = 3;

/// `mstrategy` bit for a monster waiting for the hero (`monst.h`).
const STRAT_WAITFORU: i64 = 0x2000_0000;
// `m_ap_type` values.
const M_AP_FURNITURE: i64 = 1;
const M_AP_OBJECT: i64 = 2;
const M_AP_MONSTER: i64 = 3;

// `owornmask` bits (`prop.h`).
const W_ARM: i64 = 0x1;
const W_ARMC: i64 = 0x2;
const W_ARMH: i64 = 0x4;
const W_ARMS: i64 = 0x8;
const W_ARMG: i64 = 0x10;
const W_ARMF: i64 = 0x20;
const W_ARMU: i64 = 0x40;
const W_WEP: i64 = 0x100;
const W_QUIVER: i64 = 0x200;
const W_SWAPWEP: i64 = 0x400;
const W_AMUL: i64 = 0x10000;
const W_RINGL: i64 = 0x20000;
const W_RINGR: i64 = 0x40000;
const W_TOOL: i64 = 0x80000;
const W_WORN: i64 = W_ARM | W_ARMC | W_ARMH | W_ARMS | W_ARMG | W_ARMF | W_ARMU | W_AMUL;

fn key_of(d: &Record) -> LevelKey {
    LevelKey::new(d.n("dnum") as u8, d.n("dlevel") as u8)
}

fn pos(x: i64, y: i64) -> Pos {
    Pos::new(x as i32, y as i32)
}

fn nums(v: &[Value]) -> Vec<i64> {
    v.iter().map(Value::num).collect()
}

/// `levl[x][y].typ` and its flags as engine terrain.
fn terrain(typ: i64, flags: i64) -> Terrain {
    let door = || {
        if flags & 0x08 != 0 {
            DoorState::Locked
        } else if flags & 0x04 != 0 {
            DoorState::Closed
        } else if flags & 0x02 != 0 {
            DoorState::Open
        } else if flags & 0x01 != 0 {
            DoorState::Broken
        } else {
            DoorState::NoDoor
        }
    };
    match typ {
        1 => Terrain::Wall(WallKind::Vertical),
        2 => Terrain::Wall(WallKind::Horizontal),
        3 => Terrain::Wall(WallKind::TopLeft),
        4 => Terrain::Wall(WallKind::TopRight),
        5 => Terrain::Wall(WallKind::BottomLeft),
        6 => Terrain::Wall(WallKind::BottomRight),
        7 => Terrain::Wall(WallKind::Cross),
        8 => Terrain::Wall(WallKind::TeeUp),
        9 => Terrain::Wall(WallKind::TeeDown),
        10 => Terrain::Wall(WallKind::TeeLeft),
        11 => Terrain::Wall(WallKind::TeeRight),
        12 => Terrain::DrawbridgeWall,
        13 => Terrain::Tree,
        14 => Terrain::SecretDoor,
        15 => Terrain::SecretCorridor,
        16 => Terrain::Pool,
        17 => Terrain::Moat,
        18 => Terrain::Water,
        19 => drawbridge_under(flags),
        // The engine has no lava walls; they become lava.
        20 | 21 => Terrain::Lava,
        22 => Terrain::IronBars,
        23 => Terrain::Door(door()),
        24 => Terrain::Corridor,
        25 => Terrain::Room,
        26 => Terrain::Stairs { up: flags & 1 != 0 },
        27 => Terrain::Ladder { up: flags & 1 != 0 },
        28 => Terrain::Fountain,
        29 => Terrain::Throne,
        30 => Terrain::Sink,
        31 => Terrain::Grave,
        32 => Terrain::Altar,
        33 => Terrain::Ice,
        34 => Terrain::Drawbridge,
        35 => Terrain::Air,
        36 => Terrain::Cloud,
        _ => Terrain::Stone,
    }
}

/// What a drawbridge spans (`DB_UNDER`).
fn drawbridge_under(flags: i64) -> Terrain {
    match flags & 28 {
        4 => Terrain::Lava,
        8 => Terrain::Ice,
        16 => Terrain::Room,
        _ => Terrain::Moat,
    }
}

fn trap_kind(ttyp: i64) -> Option<TrapKind> {
    Some(match ttyp {
        1 => TrapKind::Arrow,
        2 => TrapKind::Dart,
        3 => TrapKind::FallingRock,
        4 => TrapKind::SqueakyBoard,
        5 => TrapKind::BearTrap,
        6 => TrapKind::LandMine,
        7 => TrapKind::RollingBoulder,
        8 => TrapKind::SleepingGas,
        9 => TrapKind::Rust,
        10 => TrapKind::Fire,
        11 => TrapKind::Pit,
        12 => TrapKind::SpikedPit,
        13 => TrapKind::Hole,
        14 => TrapKind::TrapDoor,
        15 => TrapKind::Teleport,
        16 => TrapKind::LevelTeleport,
        17 => TrapKind::MagicPortal,
        18 => TrapKind::Web,
        19 => TrapKind::Statue,
        20 => TrapKind::Magic,
        21 => TrapKind::AntiMagic,
        22 => TrapKind::Polymorph,
        23 => TrapKind::VibratingSquare,
        _ => return None,
    })
}

fn room_kind(rtype: i64) -> RoomKind {
    match rtype {
        2 => RoomKind::Court,
        3 => RoomKind::Swamp,
        4 => RoomKind::Vault,
        5 => RoomKind::Beehive,
        6 => RoomKind::Morgue,
        7 => RoomKind::Barracks,
        8 => RoomKind::Zoo,
        9 => RoomKind::Delphi,
        10 => RoomKind::Temple,
        11 => RoomKind::LeprechaunHall,
        12 => RoomKind::CockatriceNest,
        13 => RoomKind::AntHole,
        14 => RoomKind::Shop(ShopKind::General),
        15 => RoomKind::Shop(ShopKind::Armor),
        16 => RoomKind::Shop(ShopKind::Scrolls),
        17 => RoomKind::Shop(ShopKind::Potions),
        18 => RoomKind::Shop(ShopKind::Weapons),
        19 => RoomKind::Shop(ShopKind::Food),
        20 => RoomKind::Shop(ShopKind::Rings),
        21 => RoomKind::Shop(ShopKind::Wands),
        22 => RoomKind::Shop(ShopKind::Tools),
        23 => RoomKind::Shop(ShopKind::Books),
        24 => RoomKind::Shop(ShopKind::HealthFood),
        25 => RoomKind::Shop(ShopKind::Candles),
        _ => RoomKind::Ordinary,
    }
}

fn engrave_kind(t: i64) -> EngraveKind {
    match t {
        2 => EngraveKind::Engrave,
        3 => EngraveKind::Burn,
        4 => EngraveKind::Mark,
        5 => EngraveKind::Blood,
        6 => EngraveKind::Headstone,
        _ => EngraveKind::Dust,
    }
}

/// `M_SEEN_*` bits as the engine's [`nethack_engine::entity::monster::seen`].
fn seen_resistances(v: i64) -> u16 {
    use nethack_engine::entity::monster::seen;
    let map = [(0x1, seen::MAGR), (0x2, seen::FIRE), (0x4, seen::COLD), (0x8, seen::SLEEP), (0x20, seen::ELEC), (0x80, seen::ACID), (0x100, seen::REFL)];
    map.iter().filter(|(bit, _)| v & bit != 0).fold(0, |acc, (_, s)| acc | s)
}

/// `m_ap_type` and `mappearance` as a [`Disguise`]; furniture is a
/// `defsym.h` map symbol.
fn disguise(cat: &Catalog, ap: i64, appearance: i64) -> Option<Disguise> {
    match ap {
        M_AP_FURNITURE => Some(Disguise::Furniture(match appearance {
            12 => Terrain::Door(DoorState::NoDoor),
            13 | 14 => Terrain::Door(DoorState::Open),
            15 | 16 => Terrain::Door(DoorState::Closed),
            25 | 29 => Terrain::Stairs { up: true },
            26 | 30 => Terrain::Stairs { up: false },
            27 | 31 => Terrain::Ladder { up: true },
            28 | 32 => Terrain::Ladder { up: false },
            33 => Terrain::Altar,
            34 => Terrain::Grave,
            35 => Terrain::Throne,
            36 => Terrain::Sink,
            37 => Terrain::Fountain,
            _ => return None,
        })),
        M_AP_OBJECT if (0..cat.objects.len() as i64).contains(&appearance) => Some(Disguise::Object { kind: ObjectKind(appearance as u16), species: None }),
        M_AP_MONSTER if (0..cat.monsters.len() as i64).contains(&appearance) => Some(Disguise::Monster(MonsterKind(appearance as u16))),
        _ => None,
    }
}

/// `Agent\0Mon-Hum-Fem-Law`: the name and the character it was made for.
struct Character {
    name: String,
    role: usize,
    race: usize,
    gender: Gender,
    alignment: Alignment,
}

fn character(save: &VanillaSave, cat: &Catalog) -> Result<Character, ImportError> {
    let mut parts = save.plname.split('\0').filter(|s| !s.is_empty());
    let name = parts.next().unwrap_or("Agent").to_string();
    let suffix = parts.next().ok_or_else(|| ImportError::Format("player name lacks the role suffix".into()))?;
    let codes: Vec<&str> = suffix.split('-').collect();
    let [role, race, gender, align, ..] = codes[..] else {
        return Err(ImportError::Format(format!("unexpected role suffix {suffix:?}")));
    };
    let role = cat.roles.iter().position(|r| r.filecode.eq_ignore_ascii_case(role)).ok_or_else(|| ImportError::Unsupported(format!("role {role}")))?;
    let race = cat.races.iter().position(|r| r.filecode.eq_ignore_ascii_case(race)).ok_or_else(|| ImportError::Unsupported(format!("race {race}")))?;
    let gender = if gender.eq_ignore_ascii_case("fem") { Gender::Female } else { Gender::Male };
    let alignment = match align.to_ascii_lowercase().as_str() {
        "law" => Alignment::Lawful,
        "cha" => Alignment::Chaotic,
        _ => Alignment::Neutral,
    };
    Ok(Character { name, role, race, gender, alignment })
}

pub(crate) fn build_game(save: &VanillaSave, cat: Arc<Catalog>, data_dir: Option<PathBuf>) -> Result<Game, ImportError> {
    let ch = character(save, &cat)?;
    let seed = save.state.ubirthday.bytes().fold(save.state.moves as u64, |h, b| h.wrapping_mul(31).wrapping_add(b as u64));
    let cfg = NewGame {
        seed,
        name: ch.name.clone(),
        role: Some(cat.roles[ch.role].filecode.clone()),
        race: Some(cat.races[ch.race].filecode.clone()),
        gender: Some(ch.gender),
        alignment: Some(ch.alignment),
        data_dir,
        pet: false,
        bones: Vec::new(),
    };
    let (base, _) = Game::new(cfg, cat.clone()).map_err(|e| ImportError::Unsupported(e.to_string()))?;
    let mut w = base.world().clone();
    w.levels.clear();
    w.monsters = Store::default();
    w.objects = Store::default();
    let mut b = Builder { cat: &cat, save, w, monster_ids: HashMap::new() };
    b.dungeon(&ch);
    b.levels()?;
    b.hero(&ch)?;
    b.knowledge();
    Ok(Game::from_imported_world(b.w, cat))
}

struct Builder<'a> {
    cat: &'a Catalog,
    save: &'a VanillaSave,
    w: World,
    /// Vanilla `m_id` to engine id.
    monster_ids: HashMap<i64, MonsterId>,
}

impl Builder<'_> {
    fn you(&self) -> &Record {
        &self.save.state.you
    }

    // ----- dungeon -----

    fn dungeon(&mut self, ch: &Character) {
        let save = self.save;
        let s = &save.state;
        let base = self.w.dungeon.clone();
        let dungeons = s
            .dungeons
            .iter()
            .map(|d| {
                let name = d.text("dname");
                let levels = d.n("num_dunlevs").clamp(1, 255) as u8;
                let flags = d.rec("flags");
                let mut info = base.dungeons.iter().find(|x| x.name == name).cloned().unwrap_or(DungeonInfo {
                    name: name.clone(),
                    levels,
                    depth_start: 1,
                    entry: 1,
                    maze_like: false,
                    hellish: false,
                    fill: None,
                    protofile: None,
                    themerooms: None,
                    boneid: None,
                });
                info.levels = levels;
                info.depth_start = d.n("depth_start") as i32;
                info.entry = d.n("entry_lev").clamp(1, levels as i64) as u8;
                info.maze_like = flags.flag("maze_like");
                info.hellish = flags.flag("hellish");
                info
            })
            .collect();
        let code = &self.cat.roles[ch.role].filecode;
        let mut specials = Vec::new();
        for l in &s.special_levels {
            let mut name = l.text("proto").replace("x-", &format!("{code}-"));
            let variants = l.n("rndlevs");
            if variants > 1 {
                name = format!("{name}-{}", self.w.rng.rnd(variants as i32));
            }
            specials.push((key_of(l.rec("dlevel")), name));
        }
        let branches = s
            .branches
            .iter()
            .map(|br| Branch {
                from: key_of(br.rec("end1")),
                to: key_of(br.rec("end2")),
                kind: match br.n("type") {
                    3 => LinkKind::Portal,
                    1 | 2 => LinkKind::NoDown,
                    _ => LinkKind::Stairs,
                },
                up: br.flag("end1_up"),
            })
            .collect();
        self.w.dungeon = Dungeon { dungeons, specials, special_boneids: base.special_boneids, branches };
        self.w.deepest = s
            .dungeons
            .iter()
            .filter(|d| d.n("dunlev_ureached") > 0)
            .map(|d| (d.n("depth_start") + d.n("dunlev_ureached") - 1) as i32)
            .max()
            .unwrap_or(1);
    }

    /// The level a ledger number names (`ledger_to_dnum()`).
    fn ledger_key(&self, ledger: i64) -> Option<LevelKey> {
        self.save.state.dungeons.iter().enumerate().find_map(|(i, d)| {
            let start = d.n("ledger_start");
            (ledger > start && ledger <= start + d.n("num_dunlevs")).then(|| LevelKey::new(i as u8, (ledger - start) as u8))
        })
    }

    // ----- levels -----

    fn levels(&mut self) -> Result<(), ImportError> {
        let save = self.save;
        let here = key_of(save.state.you.rec("uz"));
        self.level(here, &save.current)?;
        for (ledger, lev) in &save.levels {
            let key = self.ledger_key(*ledger).ok_or_else(|| ImportError::Format(format!("level with unknown ledger number {ledger}")))?;
            self.level(key, lev)?;
        }
        Ok(())
    }

    fn level(&mut self, key: LevelKey, v: &VLevel) -> Result<(), ImportError> {
        let mut lvl = Level::new(key);
        lvl.special = self.w.dungeon.special(key).map(String::from);
        lvl.visited = true;

        let (rooms, room_index) = rooms(v);
        lvl.rooms = rooms;
        for x in 0..COLNO {
            for y in 0..ROWNO {
                let p = pos(x as i64, y as i64);
                let loc = v.loc(x, y);
                let (typ, flags) = (loc.n("typ"), loc.n("flags"));
                let t = terrain(typ, flags);
                if let Some(c) = lvl.cells.get_mut(p) {
                    c.terrain = t;
                    c.lit = loc.flag("lit");
                    c.room = room_index.get(&(loc.n("roomno") - ROOMOFFSET)).map(|i| *i as u8);
                    if typ <= 13 {
                        c.nondiggable = flags & 0x08 != 0;
                        c.nopasswall = flags & 0x10 != 0;
                    }
                    // `looted`, `blessedftn`, `emptygrave`, and `disturbed`
                    // overlay `flags` and `horizontal`.
                    match t {
                        Terrain::Fountain => {
                            c.looted = (flags & 3) as u8;
                            c.magic_fountain = loc.flag("horizontal");
                        }
                        Terrain::Sink | Terrain::Throne => c.looted = (flags & 7) as u8,
                        Terrain::Grave => {
                            c.empty_grave = flags & 1 != 0;
                            c.disturbed = loc.flag("horizontal");
                        }
                        _ => {}
                    }
                }
                if loc.n("seenv") != 0 {
                    if let Some(m) = lvl.memory.get_mut(p) {
                        *m = Remembered { terrain: Some(t), ..Default::default() };
                    }
                }
                if typ == 32 {
                    let alignment = match flags & 7 {
                        1 => -1,
                        2 => 0,
                        4 => 1,
                        _ => -128,
                    };
                    lvl.altars.push(Altar { pos: p, alignment, high: flags & 0x10 != 0 });
                }
                if typ == 19 || typ == 34 {
                    let (dx, dy) = [(0, -1), (0, 1), (1, 0), (-1, 0)][(flags & 3) as usize];
                    let wall = p.offset(dx, dy);
                    let under = match drawbridge_under(flags) {
                        Terrain::Room => Terrain::Moat,
                        u => u,
                    };
                    lvl.drawbridges.push(Drawbridge { span: p, wall, under });
                }
            }
        }
        for d in &lvl.drawbridges.clone() {
            if let Some(c) = lvl.cells.get_mut(d.wall) {
                c.nondiggable = true;
            }
        }
        for (i, r) in lvl.rooms.iter_mut().enumerate() {
            let src = room_record(v, i);
            let first = src.n("fdoor").max(0) as usize;
            let n = src.n("doorct").max(0) as usize;
            r.doors = v.doors.iter().skip(first).take(n).map(|d| pos(d.n("x"), d.n("y"))).collect();
        }

        for s in &v.stairs {
            let p = pos(s.n("sx"), s.n("sy"));
            let to = s.rec("tolev");
            // `savestairs()` writes a same-dungeon destination relative to this level.
            let mut dest = key_of(to);
            if dest.dungeon == key.dungeon {
                dest.level = (to.n("dlevel") + key.level as i64) as u8;
            }
            let leaves = self.w.dungeon.branches.iter().any(|b| b.kind == LinkKind::NoDown && b.from == key && b.to == dest);
            let dest = (dest.level > 0 && !leaves).then_some(dest);
            if dest.is_some_and(|k| k.dungeon != key.dungeon) {
                lvl.branch = dest.map(|k| (p, k));
            }
            lvl.stairs.push(Stairway { pos: p, up: s.flag("up"), ladder: s.flag("isladder"), dest });
        }

        for t in &v.traps {
            let Some(kind) = trap_kind(t.n("ttyp")) else { continue };
            let p = pos(t.n("tx"), t.n("ty"));
            let launch = t.rec("launch");
            let mut trap = Trap::new(kind, p);
            trap.seen = t.flag("tseen");
            trap.once = t.flag("once");
            if kind == TrapKind::SqueakyBoard {
                trap.note = t.rec("vl").n("v_tnote").rem_euclid(12) as u8;
            }
            if kind == TrapKind::Teleport && launch.n("x") > 0 {
                trap.dest = Some(pos(launch.n("x"), launch.n("y")));
            }
            if kind.is_hole() {
                let dst = key_of(t.rec("dst"));
                if dst.level > 0 {
                    trap.fall_to = Some(dst);
                }
            }
            if kind == TrapKind::MagicPortal {
                let dst = key_of(t.rec("dst"));
                if dst.dungeon != key.dungeon || self.w.dungeon.branches.iter().any(|b| b.from == key || b.to == key) {
                    lvl.branch = Some((p, dst));
                } else {
                    lvl.portals.push((p, dst));
                }
            }
            if trap.seen {
                if let Some(m) = lvl.memory.get_mut(p) {
                    m.trap = Some(kind);
                }
            }
            lvl.traps.push(trap);
        }

        for e in &v.engravings {
            lvl.engravings.push(Engraving {
                pos: pos(e.rec.n("engr_x"), e.rec.n("engr_y")),
                text: e.text[0].clone(),
                kind: engrave_kind(e.rec.n("engr_type")),
            });
        }

        let f = &v.flags;
        lvl.flags.no_teleport = f.flag("noteleport");
        lvl.flags.hard_floor = f.flag("hardfloor");
        lvl.flags.sokoban = f.flag("sokoban_rules");
        lvl.flags.maze_like = f.flag("is_maze_lev");
        lvl.flags.town = f.flag("has_town");
        lvl.flags.graveyard = f.flag("graveyard");
        lvl.flags.fumaroles = f.flag("fumaroles");
        lvl.flags.no_magic_map = f.flag("nommap");
        lvl.flags.stasis_until = f.n("stasis_until").max(0) as u64;

        for z in &v.exclusions {
            let kind = match z[0] {
                4 => ExclusionKind::Teleport,
                5 => ExclusionKind::TeleportUp,
                6 => ExclusionKind::TeleportDown,
                7 => ExclusionKind::MonsterGeneration,
                _ => continue,
            };
            lvl.exclusions.push(Exclusion { kind, lo: pos(z[1], z[2]), hi: pos(z[3], z[4]) });
        }
        for (dest, up) in [(&v.updest, true), (&v.dndest, false)] {
            if dest.n("lx") == 0 {
                continue;
            }
            let exclude = (dest.n("nlx") != 0).then(|| (pos(dest.n("nlx"), dest.n("nly")), pos(dest.n("nhx"), dest.n("nhy"))));
            lvl.tele_regions.push(TeleRegion { up: Some(up), lo: pos(dest.n("lx"), dest.n("ly")), hi: pos(dest.n("hx"), dest.n("hy")), exclude });
        }

        self.w.levels.push(lvl);
        let li = self.w.levels.len() - 1;

        for o in &v.objects {
            let p = pos(o.rec.n("ox"), o.rec.n("oy"));
            let id = self.object(o, ObjLoc::Floor { level: key, pos: p })?;
            if let Some(pile) = self.w.levels[li].objects.get_mut(p) {
                pile.push(id);
            }
        }
        for o in &v.buried {
            self.object(o, ObjLoc::Buried { level: key, pos: pos(o.rec.n("ox"), o.rec.n("oy")) })?;
        }

        let hero_here = key_of(self.you().rec("uz")) == key;
        let hero_at = pos(self.you().n("ux"), self.you().n("uy"));
        let steed = self.you().n("usteed_mid");
        for m in &v.monsters {
            let mut p = pos(m.rec.n("mx"), m.rec.n("my"));
            // The engine has no riding: a steed stands beside the hero.
            if hero_here && (p == hero_at || (steed != 0 && m.rec.n("m_id") == steed)) {
                let lvl = &self.w.levels[li];
                match hero_at.neighbors().find(|q| lvl.is_empty_floor(*q)) {
                    Some(q) => p = q,
                    None => continue,
                }
            }
            if self.w.levels[li].monster_at(p).is_some() {
                continue;
            }
            let id = self.monster(m, key, p, &room_index)?;
            if let Some(slot) = self.w.levels[li].monsters.get_mut(p) {
                *slot = Some(id);
            }
            let room = match self.w.monsters.get(id).map(|m| &m.role) {
                Some(MonsterRole::Shopkeeper(s)) => Some(s.room),
                Some(MonsterRole::Priest { room, .. }) => Some(*room),
                _ => None,
            };
            if let Some(r) = room.and_then(|r| self.w.levels[li].rooms.get_mut(r)) {
                r.keeper = Some(id);
            }
        }
        Ok(())
    }

    // ----- objects and monsters -----

    fn object(&mut self, v: &VObj, loc: ObjLoc) -> Result<ObjectId, ImportError> {
        let r = &v.rec;
        let otyp = r.n("otyp");
        if otyp < 0 || otyp as usize >= self.cat.objects.len() {
            return Err(ImportError::Unsupported(format!("object type {otyp}")));
        }
        let kind = ObjectKind(otyp as u16);
        let def = self.cat.object(kind);
        let mut o = Object::new(kind);
        o.quantity = r.n("quan").clamp(1, i32::MAX as i64) as i32;
        o.buc = if r.flag("blessed") {
            Buc::Blessed
        } else if r.flag("cursed") {
            Buc::Cursed
        } else {
            Buc::Uncursed
        };
        o.spe = r.n("spe") as i32;
        if self.cat.object(kind).class == nethack_content::ObjectClass::Spbook {
            o.studied = r.n("usecount") as i32;
        }
        o.known = r.flag("known");
        o.buc_known = r.flag("bknown");
        o.desc_known = r.flag("dknown");
        if def.class == nethack_content::ObjectClass::Potion {
            o.eroded = r.n("oeroded").clamp(0, 3) as u8;
            o.diluted = r.flag("oeroded2");
        } else {
            o.eroded = r.n("oeroded").max(r.n("oeroded2")).clamp(0, 3) as u8;
        }
        o.poisoned = r.flag("otrapped") && def.is_poisonable();
        if matches!(def.id.as_str(), "OIL_LAMP" | "BRASS_LANTERN" | "WAX_CANDLE" | "TALLOW_CANDLE" | "CANDELABRUM_OF_INVOCATION" | "POT_OIL") {
            o.fuel = r.n("age").clamp(0, i32::MAX as i64) as i32;
        }
        o.erode_proof = r.flag("oerodeproof");
        let corpsenm = r.n("corpsenm");
        if matches!(def.id.as_str(), "CORPSE" | "STATUE" | "FIGURINE" | "EGG" | "TIN") && corpsenm >= 0 && (corpsenm as usize) < self.cat.monsters.len() {
            o.corpse_of = Some(MonsterKind(corpsenm as u16));
        }
        o.age = if o.fuel > 0 { 0 } else { r.n("age").max(0) as u64 };
        o.name = v.name.clone().filter(|n| !n.is_empty());
        let art = r.text("oartifact").bytes().next().unwrap_or(0) as i64;
        if art > 0 && (art as usize) <= self.cat.artifacts.len() {
            o.artifact = Some(ArtifactKind(art as u16 - 1));
        }
        o.locked = r.flag("olocked");
        o.lit = r.flag("lamplit");
        o.unpaid = r.flag("unpaid");
        o.no_charge = r.flag("no_charge");
        o.recharged = r.n("recharged") as u8;
        o.inv_letter = r.text("invlet").chars().next();
        let oeaten = r.n("oeaten");
        if oeaten > 0 && def.nutrition > oeaten as i32 {
            o.eaten = def.nutrition - oeaten as i32;
        }
        if def.id == "HEAVY_IRON_BALL" {
            o.weight_bonus = (r.n("owt") as i32 - def.weight).max(0);
        }
        o.loc = loc;
        let id = self.w.objects.insert(o);
        let mut contents = Vec::new();
        for c in &v.contents {
            contents.push(self.object(c, ObjLoc::Contained(id))?);
        }
        if let Some(o) = self.w.objects.get_mut(id) {
            o.contents = contents;
        }
        Ok(id)
    }

    fn monster(&mut self, v: &VMon, key: LevelKey, p: Pos, room_index: &HashMap<i64, usize>) -> Result<MonsterId, ImportError> {
        let r = &v.rec;
        let mnum = r.n("mnum");
        if mnum < 0 || mnum as usize >= self.cat.monsters.len() {
            return Err(ImportError::Unsupported(format!("monster type {mnum}")));
        }
        let kind = MonsterKind(mnum as u16);
        let mut m = Monster::new(kind, key, p);
        m.hp = r.n("mhp") as i32;
        m.hpmax = r.n("mhpmax") as i32;
        m.mlevel = r.n("m_lev") as i32;
        m.movement = r.n("movement") as i32;
        m.speed_mod = match r.n("mspeed") {
            1 => SpeedMod::Slow,
            2 => SpeedMod::Fast,
            _ => SpeedMod::Normal,
        };
        m.peaceful = r.flag("mpeaceful");
        let tame = r.n("mtame");
        if tame > 0 {
            m.tame = Some(tame as i32);
        }
        if let Some(edog) = &v.edog {
            m.pet_food_turn = (self.save.state.moves + edog.n("hungrytime")).max(0) as u64;
        }
        m.asleep = r.flag("msleeping");
        if !r.flag("mcanmove") {
            m.frozen = r.n("mfrozen").max(1) as i32;
        }
        if r.flag("mflee") {
            // A flight with no timeout lasts until something ends it.
            let t = r.n("mfleetim");
            m.flee = if t > 0 { t as i32 } else { 1000 };
        }
        m.confused = r.flag("mconf");
        m.stunned = r.flag("mstun");
        if !r.flag("mcansee") {
            m.blinded = r.n("mblinded").max(1) as i32;
        }
        m.invisible = r.flag("minvis");
        m.cancelled = r.flag("mcan");
        m.female = r.flag("female");
        m.name = v.name.clone().filter(|n| !n.is_empty());
        m.spec_cooldown = r.n("mspec_used") as i32;
        m.wand_exp = r.flag("mwandexp");
        m.seen_res = seen_resistances(r.n("seen_resistance"));
        if r.flag("isminion") {
            m.minion_align = v.emin.as_ref().map(|e| e.n("min_align") as i32);
        }
        m.hidden = r.flag("mundetected");
        m.waiting = r.n("mstrategy") & STRAT_WAITFORU != 0;
        m.disguise = disguise(&self.cat, r.n("m_ap_type") & 7, r.n("mappearance"));
        m.role = self.monster_role(v, kind, room_index);
        let id = self.w.monsters.insert(m);
        self.monster_ids.insert(r.n("m_id"), id);

        let lvl = self.w.levels.iter().find(|l| l.key == key);
        let trapped = r.flag("mtrapped").then(|| lvl.and_then(|l| l.trap_at(p)).map(|t| t.kind)).flatten();
        let mut inventory = Vec::new();
        let mut worn = Vec::new();
        let mut wielded = None;
        for o in &v.inventory {
            let oid = self.object(o, ObjLoc::Monster(id))?;
            let mask = o.rec.n("owornmask");
            if mask & W_WEP != 0 {
                wielded = Some(oid);
            }
            if mask & W_WORN != 0 {
                worn.push(oid);
            }
            inventory.push(oid);
        }
        if let Some(m) = self.w.monsters.get_mut(id) {
            m.trapped = trapped;
            m.inventory = inventory;
            m.worn = worn;
            m.wielded = wielded;
        }
        Ok(id)
    }

    fn monster_role(&self, v: &VMon, kind: MonsterKind, room_index: &HashMap<i64, usize>) -> MonsterRole {
        let r = &v.rec;
        let room = |vanilla: i64| room_index.get(&vanilla).copied().unwrap_or(0);
        if let (true, Some(e)) = (r.flag("isshk"), &v.eshk) {
            return MonsterRole::Shopkeeper(ShopkeeperState {
                room: room(e.n("shoproom")),
                door: pos(e.rec("shd").n("x"), e.rec("shd").n("y")),
                post: pos(e.rec("shk").n("x"), e.rec("shk").n("y")),
                angry: !r.flag("mpeaceful"),
                debit: e.n("debit"),
                credit: e.n("credit"),
                following: e.flag("following"),
                follow_msg_turn: 0,
                visits: e.n("visitct").max(0) as u32,
            });
        }
        if let (true, Some(e)) = (r.flag("ispriest"), &v.epri) {
            return MonsterRole::Priest { room: room(e.n("shroom")), alignment: e.n("shralign") as i32 };
        }
        let id = self.cat.monster(kind).id.as_str();
        let role = &self.cat.roles[self.w.hero.role];
        match id {
            "ORACLE" => MonsterRole::Oracle,
            "WATCHMAN" | "WATCH_CAPTAIN" => MonsterRole::Watchman,
            _ if id == role.quest_leader => MonsterRole::QuestLeader,
            _ if id == role.quest_guardian => MonsterRole::QuestGuardian,
            _ if id == role.quest_nemesis => MonsterRole::QuestNemesis,
            _ => MonsterRole::None,
        }
    }

    // ----- hero -----

    fn hero(&mut self, ch: &Character) -> Result<(), ImportError> {
        let save = self.save;
        let s = &save.state;
        let u = &s.you;
        let mut inventory = Vec::new();
        let mut eq = nethack_engine::hero::Equipment::default();
        for o in &s.invent {
            let id = self.object(o, ObjLoc::Hero)?;
            let mask = o.rec.n("owornmask");
            for (bit, slot) in [
                (W_WEP, &mut eq.weapon),
                (W_SWAPWEP, &mut eq.swap_weapon),
                (W_QUIVER, &mut eq.quiver),
                (W_ARM, &mut eq.suit),
                (W_ARMC, &mut eq.cloak),
                (W_ARMU, &mut eq.shirt),
                (W_ARMH, &mut eq.helm),
                (W_ARMG, &mut eq.gloves),
                (W_ARMF, &mut eq.boots),
                (W_ARMS, &mut eq.shield),
                (W_RINGL, &mut eq.left_ring),
                (W_RINGR, &mut eq.right_ring),
                (W_AMUL, &mut eq.amulet),
                (W_TOOL, &mut eq.blindfold),
            ] {
                if mask & bit != 0 {
                    *slot = Some(id);
                }
            }
            inventory.push(id);
        }

        let attrs = |name: &str| -> [i32; 6] {
            let a = nums(u.rec(name).list("a"));
            std::array::from_fn(|i| a.get(i).copied().unwrap_or(10) as i32)
        };
        let ualign = u.rec("ualign");
        let held = self.monster_ids.get(&u.n("ustuck_mid")).copied().filter(|_| u.n("ustuck_mid") != 0);
        if let Some(m) = held.and_then(|id| self.w.monsters.get_mut(id)) {
            m.holding_hero = true;
        }
        let here = key_of(u.rec("uz"));
        let hero_pos = pos(u.n("ux"), u.n("uy"));
        let trap_here = self.w.levels.iter().find(|l| l.key == here).and_then(|l| l.trap_at(hero_pos)).map(|t| t.kind);
        let trapped = match u.n("utraptype") {
            _ if u.n("utrap") <= 0 => None,
            1 => Some(TrapKind::BearTrap),
            2 => Some(trap_here.filter(|k| k.is_pit()).unwrap_or(TrapKind::Pit)),
            3 => Some(TrapKind::Web),
            _ => None,
        }
        .map(|k| (k, u.n("utrap") as i32));

        let mut skills = self.w.hero.skills.clone();
        skills.table.clear();
        for (i, sk) in u.list("weapon_skills").iter().enumerate().skip(1) {
            let Value::Rec(sk) = sk else { continue };
            let Some((name, _)) = SKILLS.get(i - 1) else { continue };
            if sk.n("max_skill") > 0 {
                skills.table.insert(name.to_string(), Skill { level: sk.n("skill") as u8, max: sk.n("max_skill") as u8, advance: sk.n("advance") as i32 });
            }
        }
        skills.slots = u.n("weapon_slots") as i32;
        skills.record.clear();

        let spells = s
            .spells
            .iter()
            .take_while(|sp| sp.n("sp_id") > 0)
            .filter(|sp| (sp.n("sp_id") as usize) < self.cat.objects.len())
            .map(|sp| KnownSpell { book: ObjectKind(sp.n("sp_id") as u16), retention: sp.n("sp_know") as i32 })
            .collect();

        let q = &s.quest_status;
        let ev = u.rec("uevent");
        let quest = if ev.flag("qcompleted") {
            QuestStatus::Completed
        } else if u.rec("uhave").flag("questart") {
            QuestStatus::ArtifactHeld
        } else if q.flag("got_quest") {
            QuestStatus::Assigned
        } else if q.flag("pissed_off") || ev.flag("qexpelled") {
            QuestStatus::Expelled
        } else if q.flag("not_ready") {
            QuestStatus::Rejected
        } else {
            QuestStatus::NotStarted
        };

        let (umonnum, umonster) = (u.n("umonnum"), u.n("umonster"));
        let polymorph = (umonnum != umonster && umonnum >= 0 && (umonnum as usize) < self.cat.monsters.len()).then(|| PolyForm {
            kind: MonsterKind(umonnum as u16),
            hp: u.n("mh") as i32,
            hpmax: u.n("mhmax") as i32,
            turns_left: u.n("mtimedone") as i32,
        });

        let pantheon = s.flags.n("pantheon");
        let h = &mut self.w.hero;
        h.name = ch.name.clone();
        h.role = ch.role;
        h.race = ch.race;
        h.gender = ch.gender;
        h.alignment = Alignment::from_value(ualign.n("type") as i32);
        h.alignment_record = ualign.n("record") as i32;
        h.level = here;
        h.pos = hero_pos;
        h.attrs = attrs("acurr");
        h.attr_max = attrs("amax");
        let aexe = nums(u.rec("aexe").list("a"));
        h.exercise = std::array::from_fn(|i| aexe.get(i).copied().unwrap_or(0) as i32);
        h.hp = u.n("uhp") as i32;
        h.hpmax = u.n("uhpmax") as i32;
        h.pw = u.n("uen") as i32;
        h.pwmax = u.n("uenmax") as i32;
        h.xlevel = u.n("ulevel") as i32;
        h.exp = u.n("uexp");
        h.nutrition = u.n("uhunger") as i32;
        h.luck = u.n("uluck") as i32;
        h.god_anger = u.n("ugangr") as i32;
        h.prayer_timeout = u.n("ublesscnt") as i32;
        h.movement = u.n("umovement") as i32;
        h.inventory = inventory;
        h.equipment = eq;
        h.polymorph = polymorph;
        h.spells = spells;
        h.trapped = trapped;
        h.held_by = held;
        h.in_water = u.flag("uinwater");
        // `TT_LAVA`: the low byte of `utrap` is struggling left, the next
        // byte how far there is left to sink.
        let utrap = u.n("utrap");
        h.stuck_in_lava = (u.n("utraptype") == 4 && utrap > 0).then(|| ((utrap & 0xff) as i32, ((utrap >> 8) & 0xff) as i32));
        h.quest = quest;
        h.protection = u.n("uspellprot") as i32;
        h.spell_prot_time = u.n("usptime") as i32;
        h.spell_prot_interval = u.n("uspmtime") as i32;
        h.blessed_ac = u.n("ublessed") as i32;
        h.encumbrance_warned = 0;
        h.kills = s.mvitals.iter().map(|v| v.n("died").max(0) as u32).sum();
        if pantheon >= 0 && (pantheon as usize) < self.cat.roles.len() {
            h.pantheon = pantheon as usize;
        }
        h.artifact_gifts = u.n("ugifts").max(0) as u32;
        h.skills = skills;
        h.punished = None;
        Ok(())
    }

    // ----- what the hero knows -----

    fn knowledge(&mut self) {
        let save = self.save;
        let s = &save.state;
        let d = &mut self.w.discoveries;
        d.known.clear();
        for (i, oc) in s.objects.iter().enumerate().take(self.cat.objects.len()) {
            let descr = oc.n("oc_descr_idx");
            if descr >= 0 && (descr as usize) < self.cat.objects.len() {
                d.descriptions[i] = self.cat.objects[descr as usize].description.clone();
            }
            if oc.flag("oc_name_known") {
                d.known.insert(ObjectKind(i as u16));
            }
        }
        d.called = s.called.iter().map(|(i, n)| (ObjectKind(*i as u16), n.clone())).collect();

        self.w.genocided = (0..s.mvitals.len()).filter(|i| s.mvitals[*i].n("mvflags") & 0x02 != 0).map(|i| MonsterKind(i as u16)).collect();
        self.w.uniques_made = (0..s.mvitals.len().min(self.cat.monsters.len()))
            .filter(|i| s.mvitals[*i].n("born") > 0 && self.cat.monsters[*i].generation.contains(&GenFlag::Unique))
            .map(|i| MonsterKind(i as u16))
            .collect();

        let u = &s.you;
        let ev = u.rec("uevent");
        let f = &mut self.w.flags;
        f.tune = s.tune.clone();
        f.heard_tune = ev.n("uheard_tune") as u8;
        f.opened_drawbridge = ev.flag("uopened_dbridge");
        f.oracle_minor = ev.flag("minor_oracle");
        f.oracle_major = ev.flag("major_oracle");
        f.quest_met_leader = s.quest_status.flag("met_leader");
        f.quest_rejections = s.quest_status.flag("not_ready") as u8;
        f.quest_artifact_given = u.rec("uhave").flag("questart") || ev.flag("qcompleted");
        f.made_amulet = s.context.flag("made_amulet");
        f.amulet_wish = ev.flag("amulet_wish");
        f.demigod = ev.flag("udemigod");
        f.invoked = ev.flag("invoked");
        f.mystery_force = s.context.n("mysteryforce") as i32;
        f.next_attrib_check = s.context.n("next_attrib_check").max(0) as u64;
        f.vault_turns = u.n("uinvault").max(0) as u32;

        self.w.turn = s.moves.max(1) as u64;
        self.w.message_log = s.messages.clone();
    }
}

/// Rooms with subrooms after the top-level ones, and the engine index for
/// each vanilla `roomno` index (`roomnoidx`).
fn rooms(v: &VLevel) -> (Vec<Room>, HashMap<i64, usize>) {
    let mut out = Vec::new();
    let mut index = HashMap::new();
    let convert = |r: &VRoom, parent: Option<usize>| Room {
        lx: r.rec.n("lx") as i32,
        ly: r.rec.n("ly") as i32,
        hx: r.rec.n("hx") as i32,
        hy: r.rec.n("hy") as i32,
        lit: r.rec.n("rlit") > 0,
        kind: room_kind(r.rec.n("rtype")),
        doors: Vec::new(),
        keeper: None,
        themed: r.rec.n("rtype") == 1,
        unfilled: r.rec.n("needfill") != 1,
        unjoined: !r.rec.flag("needjoining"),
        parent,
        irregular: r.rec.flag("irregular"),
    };
    for r in &v.rooms {
        index.insert(r.rec.n("roomnoidx"), out.len());
        out.push(convert(r, None));
    }
    for (i, r) in v.rooms.iter().enumerate() {
        for sub in &r.subrooms {
            index.insert(sub.rec.n("roomnoidx"), out.len());
            out.push(convert(sub, Some(i)));
        }
    }
    (out, index)
}

/// The vanilla room record behind engine room `i` (see [`rooms`]).
fn room_record(v: &VLevel, i: usize) -> &Record {
    if let Some(r) = v.rooms.get(i) {
        return &r.rec;
    }
    v.rooms.iter().flat_map(|r| r.subrooms.iter()).nth(i - v.rooms.len()).map(|r| &r.rec).expect("room index in range")
}
