//! Ordered results of a turn, for clients to narrate or animate.
//!
//! Events describe only what the hero could perceive; the engine filters
//! movement and combat it did not witness.

use serde::{Deserialize, Serialize};

use crate::geom::Pos;
use crate::ids::MonsterId;
use crate::world::{LevelKey, Terrain};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Actor {
    Hero,
    Monster(MonsterId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RayKind {
    MagicMissile,
    Fire,
    Cold,
    Sleep,
    Death,
    Lightning,
    PoisonGas,
    Acid,
    Digging,
    Disintegration,
}

/// What an explosion is made of (`explode()`'s damage type).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Blast {
    Magic,
    Fire,
    Cold,
    Disintegration,
    Lightning,
    Poison,
    Acid,
    /// A gas spore's.
    Physical,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum GameEvent {
    Message(String),
    HeroMoved { from: Pos, to: Pos },
    MonsterMoved { id: MonsterId, from: Pos, to: Pos },
    Attack { attacker: Actor, defender: Actor, hit: bool, damage: i32 },
    Killed { victim: Actor, pos: Pos },
    /// A thrown, fired, or kicked object in flight.
    Projectile { from: Pos, to: Pos, object: String },
    Ray { kind: RayKind, path: Vec<Pos> },
    /// A seen explosion filling the 3x3 squares around `center`.
    Explosion { center: Pos, blast: Blast },
    TerrainChanged { pos: Pos, terrain: Terrain },
    LevelChanged { from: LevelKey, to: LevelKey },
    Sound(String),
    HeroDied { cause: String },
    /// A level was built from bones; the client may delete that bones file.
    BonesLoaded { key: LevelKey },
}
