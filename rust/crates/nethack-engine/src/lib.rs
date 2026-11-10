//! NetHack rules as a turn-based library.
//!
//! A client creates a [`Game`], sends [`Command`]s, and draws the
//! [`PlayerView`] and [`GameEvent`]s in each [`TurnOutcome`]. When an action
//! needs more input the game enters [`TurnState::NeedChoice`] and waits for
//! [`Command::Choose`] or [`Command::Cancel`]. The engine never reads input
//! or renders anything itself.

pub mod command;
pub mod entity;
pub mod event;
pub mod game;
pub mod gen;
pub mod geom;
pub mod hero;
pub mod identify;
pub mod ids;
pub mod lua;
pub mod mapgen;
pub mod naming;
pub mod props;
pub mod rng;
pub mod save;
pub mod view;
pub mod vision;
pub mod world;

pub use command::{Choice, Command, CommandError, EndKind, Ending, ItemOption, MenuOption, Prompt, PromptKind, TurnState};
pub use event::{Actor, GameEvent, RayKind};
pub use game::{Game, GameError, NewGame, TurnOutcome, World};
pub use geom::{Aim, Dir, Pos, COLNO, ROWNO};
pub use ids::{MonsterId, ObjectId};
pub use nethack_content::Catalog;
pub use view::PlayerView;
pub use world::LevelKey;
