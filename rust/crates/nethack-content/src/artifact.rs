//! Artifacts (`include/artilist.h`, `include/artifact.h`).

use serde::{Deserialize, Serialize};

use crate::c_enum;
use crate::common::Color;
use crate::monster::DamageType;

c_enum! {
    pub enum ArtifactFlag {
        NoGen = "SPFX_NOGEN", Restricted = "SPFX_RESTR", Intelligent = "SPFX_INTEL",
        Speaks = "SPFX_SPEAK", Seek = "SPFX_SEEK", Warn = "SPFX_WARN", Attack = "SPFX_ATTK",
        Defend = "SPFX_DEFN", DrainLife = "SPFX_DRLI", Search = "SPFX_SEARCH",
        Behead = "SPFX_BEHEAD", HallucRes = "SPFX_HALRES", Esp = "SPFX_ESP",
        Stealth = "SPFX_STLTH", Regen = "SPFX_REGEN", EnergyRegen = "SPFX_EREGEN",
        HalfSpellDamage = "SPFX_HSPDAM", HalfPhysDamage = "SPFX_HPHDAM",
        TeleportControl = "SPFX_TCTRL", Luck = "SPFX_LUCK", BonusMonster = "SPFX_DMONS",
        BonusClass = "SPFX_DCLAS", BonusFlag1 = "SPFX_DFLAG1", BonusFlag2 = "SPFX_DFLAG2",
        BonusAlign = "SPFX_DALIGN", Xray = "SPFX_XRAY", Reflect = "SPFX_REFLECT",
        Protect = "SPFX_PROTECT",
    }
}

/// `{0, AD_xxx, dice, sides}` attack/defense/carry slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactEffect {
    pub ad: DamageType,
    pub dice: u8,
    pub sides: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtifactDef {
    /// C enum name without `ART_` (`EXCALIBUR`).
    pub id: String,
    pub name: String,
    /// Base object id (`LONG_SWORD`).
    pub base: String,
    pub flags: Vec<ArtifactFlag>,
    pub carried_flags: Vec<ArtifactFlag>,
    /// Target of the damage bonus: a monster id, a class (`S_DRAGON`), or a flag
    /// (`M2_ORC`), as written in the C table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack: Option<ArtifactEffect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defense: Option<ArtifactEffect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carried: Option<ArtifactEffect>,
    /// Property or power granted by #invoke (`LEVITATION`, `FLING_POISON`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invoke: Option<String>,
    /// -1, 0, 1, or None for `A_NONE`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alignment: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub race: Option<String>,
    pub gen_spe: i32,
    pub gift_value: i32,
    pub cost: i64,
    pub color: Color,
}

impl ArtifactDef {
    pub fn has(&self, f: ArtifactFlag) -> bool {
        self.flags.contains(&f)
    }

    pub fn is_quest_artifact(&self) -> bool {
        self.has(ArtifactFlag::NoGen) && self.role.is_some() && self.has(ArtifactFlag::Intelligent)
    }
}
