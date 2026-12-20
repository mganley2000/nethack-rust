//! The player character (`struct you`).

use std::collections::{BTreeMap, BTreeSet};

use nethack_content::{Attribute, MonsterKind, ObjectKind, Property};
use serde::{Deserialize, Serialize};

use crate::geom::Pos;
use crate::ids::{MonsterId, ObjectId};
use crate::world::{LevelKey, TrapKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Gender {
    Male,
    Female,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Alignment {
    Lawful,
    Neutral,
    Chaotic,
}

impl Alignment {
    pub fn value(self) -> i32 {
        match self {
            Alignment::Lawful => 1,
            Alignment::Neutral => 0,
            Alignment::Chaotic => -1,
        }
    }

    pub fn from_value(v: i32) -> Alignment {
        match v.signum() {
            1 => Alignment::Lawful,
            -1 => Alignment::Chaotic,
            _ => Alignment::Neutral,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Alignment::Lawful => "lawful",
            Alignment::Neutral => "neutral",
            Alignment::Chaotic => "chaotic",
        }
    }

    pub fn from_name(s: &str) -> Option<Alignment> {
        match s.to_lowercase().as_str() {
            "lawful" | "law" => Some(Alignment::Lawful),
            "neutral" => Some(Alignment::Neutral),
            "chaotic" | "chaos" => Some(Alignment::Chaotic),
            _ => None,
        }
    }
}

/// Worn and wielded items (`uwep`, `uarm`, `uleft`, ...).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Equipment {
    pub weapon: Option<ObjectId>,
    /// Secondary weapon (`uswapwep`), exchanged with `x`.
    #[serde(default)]
    pub swap_weapon: Option<ObjectId>,
    pub quiver: Option<ObjectId>,
    pub suit: Option<ObjectId>,
    pub cloak: Option<ObjectId>,
    pub shirt: Option<ObjectId>,
    pub helm: Option<ObjectId>,
    pub gloves: Option<ObjectId>,
    pub boots: Option<ObjectId>,
    pub shield: Option<ObjectId>,
    pub left_ring: Option<ObjectId>,
    pub right_ring: Option<ObjectId>,
    pub amulet: Option<ObjectId>,
    pub blindfold: Option<ObjectId>,
}

impl Equipment {
    pub fn all(&self) -> Vec<ObjectId> {
        [
            self.weapon,
            self.swap_weapon,
            self.quiver,
            self.suit,
            self.cloak,
            self.shirt,
            self.helm,
            self.gloves,
            self.boots,
            self.shield,
            self.left_ring,
            self.right_ring,
            self.amulet,
            self.blindfold,
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Items that change AC or grant properties (not weapon, swap, or quiver).
    pub fn worn(&self) -> Vec<ObjectId> {
        self.all().into_iter().filter(|o| Some(*o) != self.quiver && Some(*o) != self.weapon && Some(*o) != self.swap_weapon).collect()
    }

    pub fn is_equipped(&self, o: ObjectId) -> bool {
        self.all().contains(&o)
    }

    pub fn unequip(&mut self, o: ObjectId) {
        for slot in [
            &mut self.weapon,
            &mut self.swap_weapon,
            &mut self.quiver,
            &mut self.suit,
            &mut self.cloak,
            &mut self.shirt,
            &mut self.helm,
            &mut self.gloves,
            &mut self.boots,
            &mut self.shield,
            &mut self.left_ring,
            &mut self.right_ring,
            &mut self.amulet,
            &mut self.blindfold,
        ] {
            if *slot == Some(o) {
                *slot = None;
            }
        }
    }
}

/// Intrinsics and timed effects (`u.uprops[]`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Properties {
    /// Permanent intrinsics.
    pub intrinsic: BTreeSet<Property>,
    /// Remaining turns for timed properties.
    pub timeouts: BTreeMap<Property, i32>,
}

impl Properties {
    pub fn timed(&self, p: Property) -> i32 {
        self.timeouts.get(&p).copied().unwrap_or(0)
    }

    pub fn add_timeout(&mut self, p: Property, turns: i32) {
        let e = self.timeouts.entry(p).or_insert(0);
        *e = (*e + turns).max(0);
        if *e == 0 {
            self.timeouts.remove(&p);
        }
    }

    pub fn set_timeout(&mut self, p: Property, turns: i32) {
        if turns <= 0 {
            self.timeouts.remove(&p);
        } else {
            self.timeouts.insert(p, turns);
        }
    }
}

/// Hero polymorphed into a monster form (`u.umonnum`, `u.mh`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolyForm {
    pub kind: MonsterKind,
    pub hp: i32,
    pub hpmax: i32,
    pub turns_left: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnownSpell {
    /// The spellbook object type.
    pub book: ObjectKind,
    /// Turns until forgotten (`sp_know`).
    pub retention: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum QuestStatus {
    #[default]
    NotStarted,
    /// Leader said come back later.
    Rejected,
    Expelled,
    /// Leader assigned the quest.
    Assigned,
    /// Quest artifact obtained.
    ArtifactHeld,
    Completed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HungerState {
    Satiated,
    NotHungry,
    Hungry,
    Weak,
    Fainting,
    Starved,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hero {
    pub name: String,
    /// Index into `Catalog::roles`.
    pub role: usize,
    /// Index into `Catalog::races`.
    pub race: usize,
    pub gender: Gender,
    pub alignment: Alignment,
    pub alignment_record: i32,
    pub level: LevelKey,
    pub pos: Pos,
    /// Current attributes, Str uses the `STR18(x)` encoding.
    pub attrs: [i32; 6],
    pub attr_max: [i32; 6],
    pub hp: i32,
    pub hpmax: i32,
    pub pw: i32,
    pub pwmax: i32,
    /// Experience level (`u.ulevel`).
    pub xlevel: i32,
    pub exp: i64,
    pub nutrition: i32,
    pub luck: i32,
    pub god_anger: i32,
    pub prayer_timeout: i32,
    pub movement: i32,
    pub inventory: Vec<ObjectId>,
    pub equipment: Equipment,
    pub props: Properties,
    pub polymorph: Option<PolyForm>,
    pub spells: Vec<KnownSpell>,
    pub trapped: Option<(TrapKind, i32)>,
    pub held_by: Option<MonsterId>,
    pub quest: QuestStatus,
    /// Extra AC from the spell of protection (`u.uspellprot`).
    pub protection: i32,
    /// Turns until it fades by a point (`u.usptime`), and the interval
    /// between points (`u.uspmtime`).
    #[serde(default)]
    pub spell_prot_time: i32,
    #[serde(default)]
    pub spell_prot_interval: i32,
    /// Divine protection bought from priests (`u.ublessed`).
    pub blessed_ac: i32,
    pub encumbrance_warned: i32,
    /// Monsters killed per species (for the "you hear the shrieks" checks and scoring).
    pub kills: u32,
    /// Role whose gods the hero worships; Priests borrow another role's.
    #[serde(default)]
    pub pantheon: usize,
    /// Artifacts received from sacrificing (`u.ugifts`).
    #[serde(default)]
    pub artifact_gifts: u32,
    #[serde(default)]
    pub skills: crate::skills::Skills,
    /// Ball and chain (`Punished`).
    #[serde(default)]
    pub punished: Option<crate::ball::Punishment>,
    /// Exercise (positive) or abuse built up per attribute (`AEXE()`).
    #[serde(default)]
    pub exercise: [i32; 6],
    /// Swimming or wading under the surface of a pool (`u.uinwater`).
    #[serde(default)]
    pub in_water: bool,
    /// Sinking in lava (`TT_LAVA`): moves of struggling left to reach the
    /// edge, and how far there is left to sink.
    #[serde(default)]
    pub stuck_in_lava: Option<(i32, i32)>,
    /// Which legs are wounded (`EWounded_legs`): [`LEFT_LEG`], [`RIGHT_LEG`], or both.
    #[serde(default)]
    pub wounded_legs: u8,
    /// What the hero is sick from (`u.usick_type`): [`SICK_VOMITABLE`],
    /// [`SICK_NONVOMITABLE`], or both.
    #[serde(default)]
    pub sick_type: u8,
    /// Delayed killer name for sickness (`find_delayed_killer(SICK)`).
    #[serde(default)]
    pub sick_cause: Option<String>,
}

pub const SICK_VOMITABLE: u8 = 1;
pub const SICK_NONVOMITABLE: u8 = 2;

pub const LEFT_LEG: u8 = 1;
pub const RIGHT_LEG: u8 = 2;

impl Hero {
    pub fn attr(&self, a: Attribute) -> i32 {
        self.attrs[a as usize]
    }

    pub fn attr_mut(&mut self, a: Attribute) -> &mut i32 {
        &mut self.attrs[a as usize]
    }

    /// Strength as NetHack displays it ("18/50", "19").
    pub fn strength_text(&self) -> String {
        let s = self.attrs[Attribute::Str as usize];
        match s {
            ..=18 => s.to_string(),
            19..=117 => format!("18/{:02}", s - 18),
            118 => "18/**".to_string(),
            _ => (s - 100).to_string(),
        }
    }

    pub fn has_intrinsic(&self, p: Property) -> bool {
        self.props.intrinsic.contains(&p) || self.props.timed(p) > 0
    }

    pub fn current_hp(&self) -> (i32, i32) {
        match &self.polymorph {
            Some(f) => (f.hp, f.hpmax),
            None => (self.hp, self.hpmax),
        }
    }
}

/// Experience needed for each level (`newuexp()`).
pub fn exp_for_level(lev: i32) -> i64 {
    match lev {
        ..=0 => 0,
        1..=9 => 10 * (1i64 << lev),
        10..=19 => 10_000 * (1i64 << (lev - 10)),
        _ => 10_000_000 * (lev as i64 - 19),
    }
}
