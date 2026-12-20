//! Monster instances (`struct monst`).

use nethack_content::{MonsterKind, ObjectKind};
use serde::{Deserialize, Serialize};

use crate::geom::Pos;
use crate::ids::ObjectId;
use crate::world::{LevelKey, Terrain, TrapKind};

/// Jobs that give a monster behavior beyond its species.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MonsterRole {
    None,
    Shopkeeper(ShopkeeperState),
    Priest { room: usize, alignment: i32 },
    Oracle,
    QuestLeader,
    QuestGuardian,
    QuestNemesis,
    Watchman,
    VaultGuard(crate::vault::GuardState),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShopkeeperState {
    pub room: usize,
    pub door: Pos,
    /// Where the shopkeeper stands to block the door.
    pub post: Pos,
    pub angry: bool,
    /// Gold owed for used-up unpaid items.
    pub debit: i64,
    /// Gold the hero has as store credit.
    pub credit: i64,
    /// Chasing a customer who left without paying (`following`).
    #[serde(default)]
    pub following: bool,
    /// Turn of the last "Didn't you forget to pay?" (`followmsg`).
    #[serde(default)]
    pub follow_msg_turn: u64,
    /// Times the hero has entered (`visitct`).
    #[serde(default)]
    pub visits: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpeedMod {
    Normal,
    Slow,
    Fast,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Monster {
    pub kind: MonsterKind,
    pub level: LevelKey,
    pub pos: Pos,
    pub hp: i32,
    pub hpmax: i32,
    /// Experience level (`m_lev`).
    pub mlevel: i32,
    pub movement: i32,
    pub speed_mod: SpeedMod,
    pub peaceful: bool,
    /// Tameness 1..=20 when tame.
    pub tame: Option<i32>,
    /// Turn the pet last ate (`edog->hungrytime`).
    pub pet_food_turn: u64,
    pub asleep: bool,
    /// Turns it cannot move (paralysis, `mfrozen`).
    pub frozen: i32,
    /// Turns it will keep fleeing; 0 is not fleeing.
    pub flee: i32,
    pub confused: bool,
    pub stunned: bool,
    pub blinded: i32,
    pub invisible: bool,
    pub cancelled: bool,
    pub female: bool,
    pub name: Option<String>,
    pub inventory: Vec<ObjectId>,
    pub wielded: Option<ObjectId>,
    pub worn: Vec<ObjectId>,
    pub role: MonsterRole,
    /// Where it last noticed the hero.
    pub hero_seen_at: Option<Pos>,
    /// Cooldown for breath weapons and spells (`mspec_used`).
    pub spec_cooldown: i32,
    pub trapped: Option<TrapKind>,
    /// Stuck to the hero (mimics, eels).
    pub holding_hero: bool,
    /// Peaceful monster that has seen the hero do something hostile.
    pub angered: bool,
    #[serde(default)]
    pub weapon_check: crate::monitems::WeaponCheck,
    /// Picked something up; try wearing it next turn (`I_SPECIAL`).
    #[serde(default)]
    pub check_gear: bool,
    /// Has zapped an attack wand before (`mwandexp`); the first shot misses.
    #[serde(default)]
    pub wand_exp: bool,
    /// Resistances it has seen the hero show (`mseenres`, `M_SEEN_*`).
    #[serde(default)]
    pub seen_res: u16,
    /// The god a minion serves (`EMIN(mon)->min_align`).
    #[serde(default)]
    pub minion_align: Option<i32>,
    /// Hiding under an object, under water, or on the ceiling
    /// (`mundetected`).
    #[serde(default)]
    pub hidden: bool,
    /// What a mimic (or the Wizard's clone) looks like (`m_ap_type`,
    /// `mappearance`).
    #[serde(default)]
    pub disguise: Option<Disguise>,
    /// Stays put until it sees the hero or is hurt (`STRAT_WAITFORU`).
    #[serde(default)]
    pub waiting: bool,
    /// Times the hero has hit this pet (`edog->abuse`).
    #[serde(default)]
    pub abuse: i32,
    /// A pet the hero killed (`edog->killed_by_u`).
    #[serde(default)]
    pub killed_by_hero: bool,
}

/// A mimic's or a disguised monster's appearance (`M_AP_*`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Disguise {
    /// An object, with the species of a fake corpse or statue.
    Object { kind: ObjectKind, species: Option<MonsterKind> },
    /// A door, stairs, altar, or other dungeon feature.
    Furniture(Terrain),
    /// Another monster.
    Monster(MonsterKind),
}

/// `M_SEEN_*` bits for [`Monster::seen_res`].
pub mod seen {
    pub const MAGR: u16 = 1;
    pub const REFL: u16 = 2;
    pub const FIRE: u16 = 4;
    pub const COLD: u16 = 8;
    pub const SLEEP: u16 = 16;
    pub const ELEC: u16 = 32;
    pub const ACID: u16 = 64;
}

impl Monster {
    pub fn new(kind: MonsterKind, level: LevelKey, pos: Pos) -> Monster {
        Monster {
            kind,
            level,
            pos,
            hp: 1,
            hpmax: 1,
            mlevel: 0,
            movement: 0,
            speed_mod: SpeedMod::Normal,
            peaceful: false,
            tame: None,
            pet_food_turn: 0,
            asleep: false,
            frozen: 0,
            flee: 0,
            confused: false,
            stunned: false,
            blinded: 0,
            invisible: false,
            cancelled: false,
            female: false,
            name: None,
            inventory: Vec::new(),
            wielded: None,
            worn: Vec::new(),
            role: MonsterRole::None,
            hero_seen_at: None,
            spec_cooldown: 0,
            trapped: None,
            holding_hero: false,
            angered: false,
            weapon_check: Default::default(),
            check_gear: false,
            wand_exp: false,
            seen_res: 0,
            minion_align: None,
            hidden: false,
            disguise: None,
            waiting: false,
            abuse: 0,
            killed_by_hero: false,
        }
    }

    pub fn is_tame(&self) -> bool {
        self.tame.is_some()
    }

    pub fn can_act(&self) -> bool {
        !self.asleep && self.frozen == 0
    }

    pub fn is_shopkeeper(&self) -> bool {
        matches!(self.role, MonsterRole::Shopkeeper(_))
    }

    pub fn shopkeeper(&self) -> Option<&ShopkeeperState> {
        match &self.role {
            MonsterRole::Shopkeeper(s) => Some(s),
            _ => None,
        }
    }

    pub fn shopkeeper_mut(&mut self) -> Option<&mut ShopkeeperState> {
        match &mut self.role {
            MonsterRole::Shopkeeper(s) => Some(s),
            _ => None,
        }
    }
}
