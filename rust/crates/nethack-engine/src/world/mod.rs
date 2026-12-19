//! Places: terrain, levels, traps, and the dungeon layout.

pub mod dungeon;
pub mod level;
pub mod terrain;
pub mod trap;

pub use dungeon::{Branch, Dungeon, DungeonSpec, LinkKind};
pub use level::{
    Altar, Bubble, Cell, Drawbridge, EngraveKind, Engraving, Exclusion, ExclusionKind, Level, LevelFlags, LevelKey, LevelTimer, LevelTimerKind, Room, RoomKind,
    ShopDamage, ShopKind, Stairway, TeleRegion,
};
pub use terrain::{DoorState, Terrain, WallKind};
pub use trap::{Trap, TrapKind};
