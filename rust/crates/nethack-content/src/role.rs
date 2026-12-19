//! Roles, races, and starting inventory (`src/role.c`, `src/u_init.c`).

use serde::{Deserialize, Serialize};

use crate::common::Attribute;
use crate::object::ObjectClass;

/// `struct RoleAdvance`: fixed + random gains at creation, below `xlev`,
/// and at or above `xlev`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Advance {
    pub init_fix: i32,
    pub init_rnd: i32,
    pub low_fix: i32,
    pub low_rnd: i32,
    pub high_fix: i32,
    pub high_rnd: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankTitle {
    pub male: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub female: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Blessing {
    Uncursed,
    Blessed,
    Cursed,
    /// `UNDEF_BLESS`: whatever random generation produces, then uncursed.
    Random,
}

/// `struct trobj`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartingItem {
    /// Object id, or None for "random item of `class`" (`UNDEF_TYP`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<String>,
    pub class: ObjectClass,
    /// Enchantment or charges; None is `UNDEF_SPE`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spe: Option<i32>,
    pub quantity_min: i32,
    pub quantity_max: i32,
    pub blessing: Blessing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoleDef {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub female_name: Option<String>,
    pub ranks: Vec<RankTitle>,
    /// Lawful, neutral, chaotic. A leading `_` marks a goddess.
    pub gods: [String; 3],
    pub filecode: String,
    pub homebase: String,
    pub intermediate: String,
    pub monster: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pet: Option<String>,
    pub quest_leader: String,
    pub quest_guardian: String,
    pub quest_nemesis: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quest_enemy1: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quest_enemy2: Option<String>,
    pub quest_enemy1_class: String,
    pub quest_enemy2_class: String,
    pub quest_artifact: String,
    pub allowed_races: Vec<String>,
    pub allowed_genders: Vec<String>,
    /// Subset of `lawful`, `neutral`, `chaotic`.
    pub allowed_alignments: Vec<String>,
    pub attr_base: [i32; 6],
    pub attr_dist: [i32; 6],
    pub hp: Advance,
    pub energy: Advance,
    pub xlev: i32,
    pub initial_alignment_record: i32,
    pub spell_base: i32,
    pub spell_heal: i32,
    pub spell_shield: i32,
    pub spell_armor: i32,
    pub spell_stat: Attribute,
    pub special_spell: String,
    pub special_spell_bonus: i32,
    pub starting_inventory: Vec<StartingItem>,
    /// Skills the role can advance and how far (`Skill_*[]` in
    /// `src/u_init.c`): skill name (`P_DAGGER`) and maximum level
    /// (1 unskilled .. 6 grand master).
    #[serde(default)]
    pub skills: Vec<(String, u8)>,
}

impl RoleDef {
    pub fn allows_race(&self, race: &str) -> bool {
        self.allowed_races.iter().any(|r| r == race)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaceDef {
    pub noun: String,
    pub adjective: String,
    pub collective: String,
    pub filecode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub individual_male: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub individual_female: Option<String>,
    pub monster: String,
    pub mummy: String,
    pub zombie: String,
    pub allowed_genders: Vec<String>,
    pub allowed_alignments: Vec<String>,
    /// Race names this race is always peaceful toward.
    pub loves: Vec<String>,
    /// Race names this race is always hostile toward.
    pub hates: Vec<String>,
    pub attr_min: [i32; 6],
    pub attr_max: [i32; 6],
    pub hp: Advance,
    pub energy: Advance,
}
