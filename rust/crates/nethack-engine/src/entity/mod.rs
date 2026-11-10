//! Monsters and objects as instances in the world.

pub mod monster;
pub mod object;

pub use monster::{Monster, MonsterRole, ShopkeeperState, SpeedMod};
pub use object::{Buc, ObjLoc, Object};
