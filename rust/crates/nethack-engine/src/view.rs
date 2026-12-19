//! What the hero perceives, in a form any client can draw.
//!
//! Nothing here exposes hidden state: unexplored cells are `None`, objects
//! carry the hero's name for them, and only monsters the hero can currently
//! perceive are listed.

use nethack_content::{Color, ObjectClass};
use serde::{Deserialize, Serialize};

use crate::geom::{Pos, COLNO, ROWNO};
use crate::ids::{MonsterId, ObjectId};
use crate::world::{LevelKey, Terrain, TrapKind};

/// An object as the hero sees it on the map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectGlyph {
    pub class: ObjectClass,
    /// Short perceived name ("potion", "bubbly potion", "long sword").
    pub name: String,
    pub color: Color,
    /// Monster species for corpses and statues, by catalog id.
    pub species: Option<String>,
}

/// Per-cell hero memory (`levl[x][y].glyph` plus remembered objects).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Remembered {
    pub terrain: Option<Terrain>,
    pub object: Option<ObjectGlyph>,
    pub trap: Option<TrapKind>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CellView {
    /// None for cells the hero has never seen.
    pub terrain: Option<Terrain>,
    pub object: Option<ObjectGlyph>,
    pub trap: Option<TrapKind>,
    /// In view right now (as opposed to remembered).
    pub visible: bool,
    pub lit: bool,
    /// A gas cloud is visible here.
    #[serde(default)]
    pub gas: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonsterView {
    pub id: MonsterId,
    pub pos: Pos,
    /// Catalog id of the species (`GIANT_ANT`).
    pub species: String,
    /// Name as the hero would say it ("jackal", "Hachi").
    pub name: String,
    pub symbol: char,
    pub color: Color,
    pub peaceful: bool,
    pub tame: bool,
    /// Sensed (telepathy, detection) rather than seen.
    pub sensed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InventoryEntry {
    pub id: ObjectId,
    pub letter: char,
    pub class: ObjectClass,
    /// Full description (`doname()`).
    pub name: String,
    pub quantity: i32,
    pub weight: i32,
    /// "weapon in hand", "being worn", "on left hand", ...
    pub equipped: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpellView {
    pub index: usize,
    pub name: String,
    pub level: i32,
    pub school: String,
    pub failure_percent: i32,
    pub retention_percent: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatusView {
    pub name: String,
    pub title: String,
    pub role: String,
    pub race: String,
    pub alignment: String,
    pub strength: String,
    pub intelligence: i32,
    pub wisdom: i32,
    pub dexterity: i32,
    pub constitution: i32,
    pub charisma: i32,
    pub dungeon: String,
    pub depth: i32,
    pub gold: i64,
    pub hp: i32,
    pub hpmax: i32,
    pub pw: i32,
    pub pwmax: i32,
    pub ac: i32,
    pub xlevel: i32,
    pub exp: i64,
    pub turn: u64,
    pub hunger: Option<String>,
    pub encumbrance: Option<String>,
    /// "Blind", "Conf", "Stun", "Hallu", "Lev", ...
    pub conditions: Vec<String>,
    /// Name of the polymorphed form, if any.
    pub form: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerView {
    pub level: LevelKey,
    pub level_name: String,
    pub width: i32,
    pub height: i32,
    /// Row-major, `width * height`, index with [`PlayerView::cell`].
    pub cells: Vec<CellView>,
    pub hero: Pos,
    pub monsters: Vec<MonsterView>,
    pub status: StatusView,
    pub inventory: Vec<InventoryEntry>,
    pub spells: Vec<SpellView>,
}

impl PlayerView {
    pub fn cell(&self, p: Pos) -> Option<&CellView> {
        if p.x < 0 || p.x >= self.width || p.y < 0 || p.y >= self.height {
            return None;
        }
        self.cells.get((p.y * self.width + p.x) as usize)
    }

    pub fn monster_at(&self, p: Pos) -> Option<&MonsterView> {
        self.monsters.iter().find(|m| m.pos == p)
    }

    pub fn inventory_letter(&self, letter: char) -> Option<&InventoryEntry> {
        self.inventory.iter().find(|e| e.letter == letter)
    }

    /// Classic ASCII symbol for a cell, ignoring monsters and the hero.
    pub fn ascii(&self, p: Pos) -> char {
        let Some(c) = self.cell(p) else { return ' ' };
        if let Some(o) = &c.object {
            return o.class.symbol();
        }
        if let Some(_t) = c.trap {
            return '^';
        }
        c.terrain.map_or(' ', terrain_symbol)
    }

    pub fn dims() -> (i32, i32) {
        (COLNO, ROWNO)
    }
}

pub fn terrain_symbol(t: Terrain) -> char {
    use crate::world::{DoorState, WallKind};
    match t {
        Terrain::Stone | Terrain::SecretCorridor | Terrain::Air => ' ',
        Terrain::Wall(WallKind::Vertical | WallKind::TeeLeft | WallKind::TeeRight) => '|',
        Terrain::Wall(_) | Terrain::SecretDoor => '-',
        Terrain::Tree => '#',
        Terrain::Pool | Terrain::Moat | Terrain::Water | Terrain::Lava => '}',
        Terrain::IronBars => '#',
        Terrain::Door(DoorState::NoDoor | DoorState::Broken) => '.',
        Terrain::Door(DoorState::Open) => '|',
        Terrain::Door(_) => '+',
        Terrain::Corridor => '#',
        Terrain::Room | Terrain::Ice => '.',
        Terrain::Drawbridge | Terrain::DrawbridgeWall => '#',
        Terrain::Stairs { up: true } | Terrain::Ladder { up: true } => '<',
        Terrain::Stairs { up: false } | Terrain::Ladder { up: false } => '>',
        Terrain::Fountain | Terrain::Sink => '{',
        Terrain::Throne => '\\',
        Terrain::Grave => '|',
        Terrain::Altar => '_',
        Terrain::Cloud => '#',
    }
}
