//! Trap kinds (`include/trap.h`).

use serde::{Deserialize, Serialize};

use crate::geom::Pos;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TrapKind {
    Arrow,
    Dart,
    FallingRock,
    SqueakyBoard,
    BearTrap,
    LandMine,
    RollingBoulder,
    SleepingGas,
    Rust,
    Fire,
    Pit,
    SpikedPit,
    Hole,
    TrapDoor,
    Teleport,
    LevelTeleport,
    MagicPortal,
    Web,
    Statue,
    Magic,
    AntiMagic,
    Polymorph,
    VibratingSquare,
}

impl TrapKind {
    /// Kinds `mktrap()` picks at random, with the minimum level difficulty.
    pub const RANDOM: [(TrapKind, i32); 20] = [
        (TrapKind::Arrow, 1),
        (TrapKind::Dart, 1),
        (TrapKind::FallingRock, 1),
        (TrapKind::SqueakyBoard, 1),
        (TrapKind::BearTrap, 1),
        (TrapKind::LandMine, 6),
        (TrapKind::RollingBoulder, 2),
        (TrapKind::SleepingGas, 2),
        (TrapKind::Rust, 1),
        (TrapKind::Fire, 25),
        (TrapKind::Pit, 1),
        (TrapKind::SpikedPit, 5),
        (TrapKind::Hole, 1),
        (TrapKind::TrapDoor, 1),
        (TrapKind::Teleport, 1),
        (TrapKind::LevelTeleport, 5),
        (TrapKind::Web, 7),
        (TrapKind::Magic, 1),
        (TrapKind::AntiMagic, 1),
        (TrapKind::Polymorph, 8),
    ];

    pub fn name(self) -> &'static str {
        match self {
            TrapKind::Arrow => "arrow trap",
            TrapKind::Dart => "dart trap",
            TrapKind::FallingRock => "falling rock trap",
            TrapKind::SqueakyBoard => "squeaky board",
            TrapKind::BearTrap => "bear trap",
            TrapKind::LandMine => "land mine",
            TrapKind::RollingBoulder => "rolling boulder trap",
            TrapKind::SleepingGas => "sleeping gas trap",
            TrapKind::Rust => "rust trap",
            TrapKind::Fire => "fire trap",
            TrapKind::Pit => "pit",
            TrapKind::SpikedPit => "spiked pit",
            TrapKind::Hole => "hole",
            TrapKind::TrapDoor => "trap door",
            TrapKind::Teleport => "teleportation trap",
            TrapKind::LevelTeleport => "level teleporter",
            TrapKind::MagicPortal => "magic portal",
            TrapKind::Web => "web",
            TrapKind::Statue => "statue trap",
            TrapKind::Magic => "magic trap",
            TrapKind::AntiMagic => "anti-magic field",
            TrapKind::Polymorph => "polymorph trap",
            TrapKind::VibratingSquare => "vibrating square",
        }
    }

    pub fn from_name(name: &str) -> Option<TrapKind> {
        let n = name.trim().to_lowercase();
        let all = TrapKind::RANDOM.iter().map(|t| t.0).chain([
            TrapKind::MagicPortal,
            TrapKind::Statue,
            TrapKind::VibratingSquare,
        ]);
        let found = all.into_iter().find(|t| t.name() == n || t.name().trim_end_matches(" trap") == n);
        found.or(match n.as_str() {
            "teleport" | "teleportation" => Some(TrapKind::Teleport),
            "level teleport" => Some(TrapKind::LevelTeleport),
            "anti magic" => Some(TrapKind::AntiMagic),
            "sleep gas" => Some(TrapKind::SleepingGas),
            "board" => Some(TrapKind::SqueakyBoard),
            "falling rock" => Some(TrapKind::FallingRock),
            _ => None,
        })
    }

    pub fn is_pit(self) -> bool {
        matches!(self, TrapKind::Pit | TrapKind::SpikedPit)
    }

    pub fn is_hole(self) -> bool {
        matches!(self, TrapKind::Hole | TrapKind::TrapDoor)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trap {
    pub kind: TrapKind,
    pub pos: Pos,
    /// The hero has seen it (`tseen`).
    pub seen: bool,
    /// Arrow/dart traps run out eventually.
    pub ammo: i32,
    /// Works one time (`once`); a niche's teleporter leads into the vault.
    #[serde(default)]
    pub once: bool,
    /// A teleportation trap that always leads here (`teledest`).
    #[serde(default)]
    pub dest: Option<Pos>,
    /// Where a hole or trap door drops (`t->dst`), rolled when the trap is made.
    #[serde(default)]
    pub fall_to: Option<crate::world::LevelKey>,
    /// A squeaky board's pitch, 0..12 (`tnote`).
    #[serde(default)]
    pub note: u8,
}

impl Trap {
    pub fn new(kind: TrapKind, pos: Pos) -> Trap {
        let seen = matches!(kind, TrapKind::Hole | TrapKind::MagicPortal | TrapKind::VibratingSquare);
        Trap { kind, pos, seen, ammo: 50, once: false, dest: None, fall_to: None, note: 0 }
    }

    /// `trapnote()`: "a C note", "an E flat".
    pub fn note_name(&self) -> String {
        const NAMES: [&str; 12] = [
            "C note", "D flat", "D note", "E flat", "E note", "F note", "F sharp", "G note", "G sharp", "A note", "B flat", "B note",
        ];
        let n = NAMES[(self.note % 12) as usize];
        if n.starts_with(['A', 'E', 'F']) {
            format!("an {n}")
        } else {
            format!("a {n}")
        }
    }
}
