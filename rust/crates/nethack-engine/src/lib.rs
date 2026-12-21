//! NetHack rules as a turn-based library.
//!
//! A client creates a [`Game`], sends [`Command`]s, and draws the
//! [`PlayerView`] and [`GameEvent`]s in each [`TurnOutcome`]. When an action
//! needs more input the game enters [`TurnState::NeedChoice`] and waits for
//! [`Command::Choose`] or [`Command::Cancel`]. The engine never reads input
//! or renders anything itself.

mod action;
pub mod asks;
mod attrib;
pub mod ball;
mod combat;
pub mod command;
mod dbridge;
mod destroy;
mod effects;
mod endgame;
pub mod engrave;
mod explode;
pub mod entity;
pub mod event;
mod features;
mod fountain;
pub mod game;
pub mod gen;
pub mod geom;
mod grave;
pub mod hero;
mod hiding;
pub mod identify;
pub mod ids;
mod invocation;
mod items;
mod light;
pub mod lua;
mod magic;
pub mod mapgen;
pub mod monitems;
mod monmove;
mod muse;
pub mod naming;
mod npc;
mod pets;
mod polyobj;
mod polyself;
pub mod props;
mod quest;
pub mod region;
mod revive;
pub mod rng;
pub mod save;
mod shop;
mod shopdmg;
pub mod skills;
mod steal;
mod timeout;
mod timers;
mod traps;
pub mod vault;
pub mod view;
pub mod vision;
mod water;
mod wizard;
pub mod world;

#[cfg(test)]
mod tests;

pub use command::{Choice, Command, CommandError, EndKind, Ending, ItemOption, MenuOption, Prompt, PromptKind, TurnState};
pub use event::{Actor, Blast, GameEvent, RayKind};
pub use game::{data_dir_if_valid, default_data_dir, resolve_data_dir, Game, GameError, NewGame, TurnOutcome, World};
pub use geom::{Aim, Dir, Pos, COLNO, ROWNO};
pub use ids::{MonsterId, ObjectId};
pub use nethack_content::Catalog;
pub use view::PlayerView;
pub use world::LevelKey;
