//! Object instances (`struct obj`).

use nethack_content::{ArtifactKind, MonsterKind, ObjectKind};
use serde::{Deserialize, Serialize};

use crate::geom::Pos;
use crate::ids::{MonsterId, ObjectId};
use crate::world::LevelKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Buc {
    Uncursed,
    Blessed,
    Cursed,
}

impl Buc {
    /// +1 blessed, 0 uncursed, -1 cursed.
    pub fn sign(self) -> i32 {
        match self {
            Buc::Blessed => 1,
            Buc::Uncursed => 0,
            Buc::Cursed => -1,
        }
    }
}

/// Where an object is (`obj->where`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObjLoc {
    Floor { level: LevelKey, pos: Pos },
    Hero,
    Monster(MonsterId),
    Contained(ObjectId),
    Buried { level: LevelKey, pos: Pos },
    /// Detached while moving between places, or consumed.
    Limbo,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Object {
    pub kind: ObjectKind,
    pub quantity: i32,
    pub buc: Buc,
    /// Enchantment or charges.
    pub spe: i32,
    /// `known`: enchantment/charges are known.
    pub known: bool,
    pub buc_known: bool,
    /// `dknown`: the hero has seen it closely enough to know its appearance.
    pub desc_known: bool,
    /// 0..=3 levels of rust/burn/rot/corrosion.
    pub eroded: u8,
    pub erode_proof: bool,
    /// Species for corpses, statues, figurines, eggs, and tins.
    pub corpse_of: Option<MonsterKind>,
    /// Turn created; corpses rot relative to this.
    pub age: u64,
    pub name: Option<String>,
    pub artifact: Option<ArtifactKind>,
    pub contents: Vec<ObjectId>,
    pub locked: bool,
    pub lit: bool,
    /// On a shop bill.
    pub unpaid: bool,
    /// Wand recharge count.
    pub recharged: u8,
    pub inv_letter: Option<char>,
    pub loc: ObjLoc,
    /// Nutrition already eaten from this food (C's `oeaten` counts the rest).
    #[serde(default)]
    pub eaten: i32,
    /// Left in a shop by the hero without selling it (`no_charge`).
    #[serde(default)]
    pub no_charge: bool,
    /// Extra weight beyond the catalog's (a punishment ball grown heavier).
    #[serde(default)]
    pub weight_bonus: i32,
    /// Coated with poison (`opoisoned`); only poisonable weapons use it.
    #[serde(default)]
    pub poisoned: bool,
    /// Turns of light left in a lamp, candle, candelabrum, or potion of
    /// oil (vanilla keeps this in `age`).
    #[serde(default)]
    pub fuel: i32,
    /// A watered-down potion (`odiluted`).
    #[serde(default)]
    pub diluted: bool,
    /// The monster a corpse came from, as it was when it died (`OMONST`).
    #[serde(default)]
    pub traits: Option<Box<crate::entity::Monster>>,
    /// Times a spellbook has been studied (`spestudied`); it fades out
    /// after [`MAX_SPELL_STUDY`] readings.
    #[serde(default)]
    pub studied: i32,
}

/// Readings a spellbook takes before fading (`MAX_SPELL_STUDY`).
pub const MAX_SPELL_STUDY: i32 = 3;

impl Object {
    pub fn new(kind: ObjectKind) -> Object {
        Object {
            kind,
            quantity: 1,
            buc: Buc::Uncursed,
            spe: 0,
            known: false,
            buc_known: false,
            desc_known: false,
            eroded: 0,
            erode_proof: false,
            corpse_of: None,
            age: 0,
            name: None,
            artifact: None,
            contents: Vec::new(),
            locked: false,
            lit: false,
            unpaid: false,
            recharged: 0,
            inv_letter: None,
            loc: ObjLoc::Limbo,
            eaten: 0,
            no_charge: false,
            weight_bonus: 0,
            poisoned: false,
            fuel: 0,
            diluted: false,
            traits: None,
            studied: 0,
        }
    }

    pub fn floor_pos(&self) -> Option<(LevelKey, Pos)> {
        match self.loc {
            ObjLoc::Floor { level, pos } => Some((level, pos)),
            _ => None,
        }
    }
}
