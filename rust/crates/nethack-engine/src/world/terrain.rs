//! Map cell types (`include/rm.h`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WallKind {
    Vertical,
    Horizontal,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Cross,
    TeeUp,
    TeeDown,
    TeeLeft,
    TeeRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DoorState {
    /// Empty doorway.
    NoDoor,
    Broken,
    Open,
    Closed,
    Locked,
}

impl DoorState {
    pub fn blocks(self) -> bool {
        matches!(self, DoorState::Closed | DoorState::Locked)
    }

    /// Doorways with a door (open or not) forbid diagonal movement.
    pub fn has_door(self) -> bool {
        !matches!(self, DoorState::NoDoor | DoorState::Broken)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Terrain {
    Stone,
    Wall(WallKind),
    Tree,
    SecretDoor,
    SecretCorridor,
    Pool,
    Moat,
    Water,
    Lava,
    IronBars,
    Door(DoorState),
    Corridor,
    Room,
    Stairs { up: bool },
    Ladder { up: bool },
    Fountain,
    Throne,
    Sink,
    Grave,
    Altar,
    Ice,
    /// Open drawbridge span; treated as floor.
    Drawbridge,
    /// The raised drawbridge itself, standing in the castle wall (`DBWALL`).
    DrawbridgeWall,
    Air,
    Cloud,
}

impl Terrain {
    pub fn is_wall(self) -> bool {
        matches!(self, Terrain::Wall(_))
    }

    /// Rock or wall: nothing passes without digging or phasing.
    pub fn is_solid(self) -> bool {
        matches!(self, Terrain::Stone | Terrain::Wall(_) | Terrain::SecretDoor | Terrain::SecretCorridor | Terrain::Tree | Terrain::DrawbridgeWall)
    }

    pub fn is_liquid(self) -> bool {
        matches!(self, Terrain::Pool | Terrain::Moat | Terrain::Water | Terrain::Lava)
    }

    pub fn is_door(self) -> bool {
        matches!(self, Terrain::Door(_))
    }

    /// Light and sight pass through (`does_block()` is false).
    pub fn is_clear(self) -> bool {
        match self {
            t if t.is_solid() => false,
            Terrain::Door(d) => !d.blocks(),
            Terrain::Cloud | Terrain::Water => false,
            _ => true,
        }
    }

    /// Can be walked on by an ordinary land creature.
    pub fn is_walkable(self) -> bool {
        match self {
            t if t.is_solid() || t.is_liquid() => false,
            Terrain::Door(d) => !d.blocks(),
            Terrain::IronBars | Terrain::Air | Terrain::Cloud => false,
            _ => true,
        }
    }

    /// Room-like floor that random placement may use (`goodpos` floor).
    pub fn is_floor(self) -> bool {
        matches!(self, Terrain::Room | Terrain::Corridor | Terrain::Ice | Terrain::Drawbridge)
    }

    pub fn description(self) -> &'static str {
        match self {
            Terrain::Stone => "stone",
            Terrain::Wall(_) => "wall",
            Terrain::Tree => "tree",
            Terrain::SecretDoor => "wall",
            Terrain::SecretCorridor => "stone",
            Terrain::Pool => "pool of water",
            Terrain::Moat => "moat",
            Terrain::Water => "water",
            Terrain::Lava => "molten lava",
            Terrain::IronBars => "iron bars",
            Terrain::Door(DoorState::NoDoor) => "doorway",
            Terrain::Door(DoorState::Broken) => "broken door",
            Terrain::Door(DoorState::Open) => "open door",
            Terrain::Door(_) => "closed door",
            Terrain::Corridor => "corridor",
            Terrain::Room => "floor of a room",
            Terrain::Stairs { up: true } => "staircase up",
            Terrain::Stairs { up: false } => "staircase down",
            Terrain::Ladder { up: true } => "ladder up",
            Terrain::Ladder { up: false } => "ladder down",
            Terrain::Fountain => "fountain",
            Terrain::Throne => "opulent throne",
            Terrain::Sink => "sink",
            Terrain::Grave => "grave",
            Terrain::Altar => "altar",
            Terrain::Ice => "ice",
            Terrain::Drawbridge => "lowered drawbridge",
            Terrain::DrawbridgeWall => "raised drawbridge",
            Terrain::Air => "air",
            Terrain::Cloud => "cloud",
        }
    }
}
