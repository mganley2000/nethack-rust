//! Monsters and objects as instances in the world.

pub mod monster;
pub mod object;

pub use monster::{Disguise, Monster, MonsterRole, ShopkeeperState, SpeedMod};
pub use object::{Buc, ObjLoc, Object};
