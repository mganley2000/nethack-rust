//! Vanilla NetHack 5.0 saves for the Rust engine.
//!
//! Vanilla's own save files are raw C structs whose layout depends on the
//! compiler and platform. Its `sfctool` converts them to the portable
//! `exportascii` text form (`sfctool -c <savefile>`), which this crate
//! reads: [`VanillaImporter`] implements the engine's
//! [`nethack_engine::save::Importer`].
//!
//! Not carried over, because the engine has no counterpart or vanilla's
//! exportascii does not record it: timed and intrinsic properties beyond
//! the role's and race's (vanilla exports only the first `u.uprops`
//! entry), riding (a steed is set down beside the hero), punishment,
//! two-weapon and swap-weapon slots, vault guards' escort state, long
//! worm tails, gas clouds and other regions, Plane of Water bubbles,
//! objects and monsters migrating between levels, timers, light sources,
//! map memory of objects, and the Lua state.

mod convert;
mod restore;
mod sfdata;

use std::path::PathBuf;
use std::sync::Arc;

use nethack_content::Catalog;
use nethack_engine::save::Importer;
use nethack_engine::Game;

pub use restore::{VGameState, VLevel, VMon, VObj, VanillaSave};

#[derive(Debug)]
pub enum ImportError {
    /// Not an exportascii save, or one this layout does not match.
    Format(String),
    /// The save names something the catalogs or engine lack.
    Unsupported(String),
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImportError::Format(e) => write!(f, "not a readable vanilla save: {e}"),
            ImportError::Unsupported(e) => write!(f, "cannot import: {e}"),
        }
    }
}

impl std::error::Error for ImportError {}

/// Parse an exportascii save without building a game.
pub fn read_vanilla_save(text: &str, cat: &Catalog) -> Result<VanillaSave, ImportError> {
    restore::read_save(text, &sfdata::Schema::vanilla(), restore::Counts::from_catalog(cat))
}

/// Reads `sfctool -c` exports of vanilla NetHack 5.0 saves.
pub struct VanillaImporter {
    /// NetHack's `dat/` directory, for the dungeon description and the
    /// special levels not yet visited.
    pub data_dir: Option<PathBuf>,
}

impl Default for VanillaImporter {
    fn default() -> Self {
        VanillaImporter { data_dir: nethack_engine::game::default_data_dir() }
    }
}

impl Importer for VanillaImporter {
    type Error = ImportError;

    fn import(&self, data: &[u8], cat: Arc<Catalog>) -> Result<Game, ImportError> {
        let text = std::str::from_utf8(data).map_err(|e| ImportError::Format(e.to_string()))?;
        let save = read_vanilla_save(text, &cat)?;
        convert::build_game(&save, cat, self.data_dir.clone())
    }
}
