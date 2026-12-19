//! Monster gear: what monsters are made with (`m_initweap()`,
//! `m_initinv()`, `mongets()` in `src/makemon.c`), what they wield and wear
//! (`select_hwep()`, `select_rwep()`, `mon_wield_item()` in `src/weapon.c`,
//! `m_dowear()` in `src/worn.c`), and what they pick up (`mpickstuff()` in
//! `src/mon.c`, `m_search_items()` in `src/monmove.c`).

use nethack_content::{ArmorCategory, AttackType, Material, MonFlag, MonsterClass, ObjectClass, Size};
use serde::{Deserialize, Serialize};

use crate::entity::Buc;
use crate::game::Game;
use crate::geom::Pos;
use crate::ids::{MonsterId, ObjectId};
use crate::naming::capitalize;

/// `mtmp->weapon_check`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WeaponCheck {
    /// Will look for a weapon when it next fights.
    #[default]
    NeedWeapon,
    NoWeaponWanted,
    NeedHth,
    NeedRanged,
}

/// Melee weapons in order of preference (`hwep[]`).
const HWEP: &[&str] = &[
    "CORPSE", "TSURUGI", "RUNESWORD", "DWARVISH_MATTOCK", "TWO_HANDED_SWORD", "BATTLE_AXE", "KATANA", "UNICORN_HORN", "CRYSKNIFE",
    "TRIDENT", "LONG_SWORD", "ELVEN_BROADSWORD", "BROADSWORD", "SCIMITAR", "SILVER_SABER", "MORNING_STAR", "ELVEN_SHORT_SWORD",
    "DWARVISH_SHORT_SWORD", "SHORT_SWORD", "ORCISH_SHORT_SWORD", "SILVER_MACE", "MACE", "AXE", "DWARVISH_SPEAR", "SILVER_SPEAR",
    "ELVEN_SPEAR", "SPEAR", "ORCISH_SPEAR", "FLAIL", "BULLWHIP", "QUARTERSTAFF", "JAVELIN", "AKLYS", "CLUB", "PICK_AXE",
    "RUBBER_HOSE", "WAR_HAMMER", "SILVER_DAGGER", "ELVEN_DAGGER", "DAGGER", "ORCISH_DAGGER", "ATHAME", "SCALPEL", "KNIFE",
    "WORM_TOOTH",
];

/// Missiles in order of preference (`rwep[]`).
pub(crate) const RWEP: &[&str] = &[
    "DWARVISH_SPEAR", "SILVER_SPEAR", "ELVEN_SPEAR", "SPEAR", "ORCISH_SPEAR", "JAVELIN", "SHURIKEN", "YA", "SILVER_ARROW",
    "ELVEN_ARROW", "ARROW", "ORCISH_ARROW", "CROSSBOW_BOLT", "SILVER_DAGGER", "ELVEN_DAGGER", "DAGGER", "ORCISH_DAGGER", "KNIFE",
    "FLINT", "ROCK", "LOADSTONE", "LUCKSTONE", "DART", "CREAM_PIE",
];

/// Polearms (`pwep[]`).
const PWEP: &[&str] = &[
    "HALBERD", "BARDICHE", "SPETUM", "BILL_GUISARME", "VOULGE", "RANSEUR", "GUISARME", "GLAIVE", "LUCERN_HAMMER", "BEC_DE_CORBIN",
    "FAUCHARD", "PARTISAN", "LANCE",
];

/// `practical[]` and `magical[]` in `src/monmove.c`.
const PRACTICAL: &[ObjectClass] = &[ObjectClass::Weapon, ObjectClass::Armor, ObjectClass::Gem, ObjectClass::Food];
const MAGICAL: &[ObjectClass] =
    &[ObjectClass::Amulet, ObjectClass::Potion, ObjectClass::Scroll, ObjectClass::Wand, ObjectClass::Ring, ObjectClass::Spbook];

/// `MAX_CARR_CAP` and `WT_HUMAN`.
const MAX_CARR_CAP: i32 = 1000;
const WT_HUMAN: i32 = 1450;

/// How far a monster looks for items it wants (`SQSRCHRADIUS`).
const SEARCH_RADIUS: i32 = 5;

impl Game {
    fn mdef(&self, id: MonsterId) -> Option<&nethack_content::MonsterDef> {
        self.mon(id).map(|m| self.cat.monster(m.kind))
    }

    /// `hates_silver()`.
    pub(crate) fn hates_silver(&self, id: MonsterId) -> bool {
        self.mdef(id).is_some_and(|d| {
            d.has(MonFlag::Were)
                || d.class == MonsterClass::Vampire
                || d.has(MonFlag::Demon)
                || d.id == "SHADE"
                || (d.class == MonsterClass::Imp && d.id != "TENGU")
        })
    }

    /// `m_carrying()`.
    pub(crate) fn m_carrying(&self, id: MonsterId, kind: &str) -> Option<ObjectId> {
        self.mon(id)?.inventory.iter().copied().find(|o| self.is_kind(*o, kind))
    }

    /// `which_armor()` for one category.
    pub(crate) fn monster_armor(&self, id: MonsterId, cat: ArmorCategory) -> Option<ObjectId> {
        self.mon(id)?.worn.iter().copied().find(|o| self.otyp(*o).is_some_and(|k| self.cat.object(k).armor == Some(cat)))
    }

    fn monster_amulet(&self, id: MonsterId) -> Option<ObjectId> {
        self.mon(id)?.worn.iter().copied().find(|o| self.object_is_class(*o, ObjectClass::Amulet))
    }

    /// `mongets()`: make an object for a monster.
    pub(crate) fn mongets(&mut self, id: MonsterId, kind: &str) -> Option<ObjectId> {
        let k = self.cat.object_id(kind)?;
        let o = self.make_object(k, true);
        let def = self.mdef(id)?.clone();
        let class = self.cat.object(k).class;
        let lawful_minion = def.has(MonFlag::Minion) && def.alignment > 0;
        if let Some(x) = self.obj_mut(o) {
            if def.class == MonsterClass::Demon {
                if x.buc == Buc::Blessed {
                    x.buc = Buc::Cursed;
                }
            } else if lawful_minion {
                if x.buc == Buc::Cursed {
                    x.buc = Buc::Uncursed;
                }
                x.spe = x.spe.max(0);
                x.erode_proof = true;
                x.eroded = 0;
            }
            if def.has(MonFlag::Prince) {
                if class == ObjectClass::Weapon && x.spe < 1 {
                    x.spe = 1;
                } else if class == ObjectClass::Armor && x.spe < 0 {
                    x.spe = 0;
                }
            }
        }
        Some(self.give_monster_merged(o, id))
    }

    /// `m_initthrow()`.
    pub(crate) fn m_initthrow(&mut self, id: MonsterId, kind: &str, n: i32) {
        let Some(k) = self.cat.object_id(kind) else { return };
        let o = self.make_object(k, true);
        let q = self.rng().rn1(n, 3);
        if let Some(x) = self.obj_mut(o) {
            x.quantity = q;
            if kind == "ORCISH_ARROW" {
                x.poisoned = true;
            }
        }
        self.give_monster_merged(o, id);
    }

    /// `mpickobj()`: add to a monster's inventory, merging stacks.
    pub(crate) fn give_monster_merged(&mut self, o: ObjectId, id: MonsterId) -> ObjectId {
        let existing = self.mon(id).map(|m| m.inventory.clone()).unwrap_or_default();
        for other in existing {
            if self.mergeable(other, o) {
                let q = self.obj(o).map_or(0, |x| x.quantity);
                self.detach_object(o);
                if let Some(x) = self.obj_mut(other) {
                    x.quantity += q;
                }
                self.w.objects.remove(o);
                return other;
            }
        }
        self.give_monster(o, id);
        o
    }

    /// Whole-inventory creation: weapons for armed monsters, then the rest,
    /// then put on armor (`makemon()`).
    pub(crate) fn monster_gear(&mut self, id: MonsterId) {
        let Some(def) = self.mdef(id).cloned() else { return };
        if def.attack(AttackType::Weapon).is_some() {
            self.m_initweap(id);
        }
        self.m_initinv(id);
        self.m_dowear(id, true);
        let earth = self.lvl().special.as_deref() == Some("earth");
        let kind = self.mon(id).map(|m| m.kind);
        let only_one = self.w.monsters.iter().filter(|(_, m)| Some(m.kind) == kind).count() == 1;
        let extra = match def.id.as_str() {
            "VLAD_THE_IMPALER" => Some("CANDELABRUM_OF_INVOCATION"),
            "WIZARD_OF_YENDOR" if earth && only_one => Some("SPE_DIG"),
            "PESTILENCE" => Some("POT_SICKNESS"),
            _ if def.sound == "MS_NEMESIS" => Some("BELL_OF_OPENING"),
            _ => None,
        };
        if let Some(item) = extra {
            self.mongets(id, item);
        }
    }

    fn m_initweap(&mut self, id: MonsterId) {
        let Some(def) = self.mdef(id).cloned() else { return };
        let mm = def.id.as_str();
        let strong = def.has(MonFlag::Strong);
        match def.class {
            MonsterClass::Giant => {
                if self.rng().rn2(2) != 0 {
                    self.mongets(id, if mm != "ETTIN" { "BOULDER" } else { "CLUB" });
                }
                if mm != "ETTIN" && self.rng().rn2(5) == 0 {
                    let w = if self.rng().rn2(2) != 0 { "TWO_HANDED_SWORD" } else { "BATTLE_AXE" };
                    self.mongets(id, w);
                }
            }
            MonsterClass::Human if def.has(MonFlag::Merc) => {
                let mut w1: Option<&str> = None;
                let mut w2: Option<&str> = None;
                match mm {
                    "WATCHMAN" | "SOLDIER" => {
                        if self.rng().rn2(3) == 0 {
                            const POLEARMS: &[&str] = &[
                                "PARTISAN", "RANSEUR", "SPETUM", "GLAIVE", "HALBERD", "BARDICHE", "VOULGE", "FAUCHARD", "GUISARME",
                                "BILL_GUISARME", "LUCERN_HAMMER", "BEC_DE_CORBIN",
                            ];
                            w1 = Some(POLEARMS[self.rng().rn2(POLEARMS.len() as i32) as usize]);
                            w2 = Some(if self.rng().rn2(2) != 0 { "DAGGER" } else { "KNIFE" });
                        } else {
                            w1 = Some(if self.rng().rn2(2) != 0 { "SPEAR" } else { "SHORT_SWORD" });
                        }
                    }
                    "SERGEANT" => w1 = Some(if self.rng().rn2(2) != 0 { "FLAIL" } else { "MACE" }),
                    "LIEUTENANT" => w1 = Some(if self.rng().rn2(2) != 0 { "BROADSWORD" } else { "LONG_SWORD" }),
                    "CAPTAIN" | "WATCH_CAPTAIN" => w1 = Some(if self.rng().rn2(2) != 0 { "LONG_SWORD" } else { "SILVER_SABER" }),
                    _ => {
                        if self.rng().rn2(4) == 0 {
                            w1 = Some("DAGGER");
                        }
                        if self.rng().rn2(7) == 0 {
                            w2 = Some("SPEAR");
                        }
                    }
                }
                if let Some(w) = w1 {
                    self.mongets(id, w);
                }
                if w2.is_none() && w1 != Some("DAGGER") && self.rng().rn2(4) == 0 {
                    w2 = Some("KNIFE");
                }
                if let Some(w) = w2 {
                    self.mongets(id, w);
                }
            }
            MonsterClass::Human if def.has(MonFlag::Elf) => {
                if self.rng().rn2(2) != 0 {
                    let a = if self.rng().rn2(2) != 0 { "ELVEN_MITHRIL_COAT" } else { "ELVEN_CLOAK" };
                    self.mongets(id, a);
                }
                if self.rng().rn2(2) != 0 {
                    self.mongets(id, "ELVEN_LEATHER_HELM");
                } else if self.rng().rn2(4) == 0 {
                    self.mongets(id, "ELVEN_BOOTS");
                }
                if self.rng().rn2(2) != 0 {
                    self.mongets(id, "ELVEN_DAGGER");
                }
                match self.rng().rn2(3) {
                    0 => {
                        if self.rng().rn2(4) == 0 {
                            self.mongets(id, "ELVEN_SHIELD");
                        }
                        if self.rng().rn2(3) != 0 {
                            self.mongets(id, "ELVEN_SHORT_SWORD");
                        }
                        self.mongets(id, "ELVEN_BOW");
                        self.m_initthrow(id, "ELVEN_ARROW", 12);
                    }
                    1 => {
                        self.mongets(id, "ELVEN_BROADSWORD");
                        if self.rng().rn2(2) != 0 {
                            self.mongets(id, "ELVEN_SHIELD");
                        }
                    }
                    _ => {
                        if self.rng().rn2(2) != 0 {
                            self.mongets(id, "ELVEN_SPEAR");
                            self.mongets(id, "ELVEN_SHIELD");
                        }
                    }
                }
                if mm == "ELVEN_MONARCH" {
                    if self.rng().rn2(3) != 0 {
                        self.mongets(id, "PICK_AXE");
                    }
                    if self.rng().rn2(50) == 0 {
                        self.mongets(id, "CRYSTAL_BALL");
                    }
                }
            }
            MonsterClass::Human if def.sound == "MS_PRIEST" || mm == "ALIGNED_CLERIC" => {
                if let Some(k) = self.cat.object_id("MACE") {
                    let o = self.make_object(k, false);
                    let spe = self.rng().rnd(3);
                    let cursed = self.rng().rn2(2) == 0;
                    if let Some(x) = self.obj_mut(o) {
                        x.spe = spe;
                        if cursed {
                            x.buc = Buc::Cursed;
                        }
                    }
                    self.give_monster_merged(o, id);
                }
            }
            MonsterClass::Human if mm == "NINJA" => {
                let a = if self.rng().rn2(4) != 0 { "SHURIKEN" } else { "DART" };
                self.mongets(id, a);
                let b = if self.rng().rn2(4) != 0 { "SHORT_SWORD" } else { "AXE" };
                self.mongets(id, b);
            }
            MonsterClass::Human if def.sound == "MS_GUARDIAN" => self.guardian_gear(id, mm),
            MonsterClass::Human => {}
            MonsterClass::Angel if def.has(MonFlag::Humanoid) => {
                let sword = self.rng().rn2(3) != 0;
                let kind = if sword { "LONG_SWORD" } else { "SILVER_MACE" };
                if let Some(k) = self.cat.object_id(kind) {
                    let o = self.make_object(k, false);
                    let lawful = def.alignment > 0;
                    let promote = (self.rng().rn2(20) == 0 || def.has(MonFlag::Lord)) && lawful;
                    let spe = self.rng().rn2(4) + if sword { 0 } else { 3 };
                    let art = if promote { self.cat.artifact_id(if sword { "SUNSWORD" } else { "DEMONBANE" }) } else { None };
                    let free = art.filter(|a| !self.w.objects.iter().any(|(_, x)| x.artifact == Some(*a)));
                    if let Some(x) = self.obj_mut(o) {
                        x.buc = Buc::Blessed;
                        x.erode_proof = true;
                        x.spe = spe;
                        x.artifact = free;
                    }
                    self.give_monster_merged(o, id);
                }
                let reflect = self.rng().rn2(4) == 0 || def.has(MonFlag::Lord);
                if let Some(k) = self.cat.object_id(if reflect { "SHIELD_OF_REFLECTION" } else { "LARGE_SHIELD" }) {
                    let o = self.make_object(k, false);
                    if let Some(x) = self.obj_mut(o) {
                        x.erode_proof = true;
                        x.spe = 0;
                    }
                    self.give_monster_merged(o, id);
                }
            }
            MonsterClass::Humanoid if mm == "HOBBIT" => {
                match self.rng().rn2(3) {
                    0 => {
                        self.mongets(id, "DAGGER");
                    }
                    1 => {
                        self.mongets(id, "ELVEN_DAGGER");
                    }
                    _ => {
                        self.mongets(id, "SLING");
                        let ammo = if self.rng().rn2(4) == 0 { "FLINT" } else { "ROCK" };
                        self.m_initthrow(id, ammo, 6);
                    }
                }
                if self.rng().rn2(10) == 0 {
                    self.mongets(id, "ELVEN_MITHRIL_COAT");
                }
                if self.rng().rn2(10) == 0 {
                    self.mongets(id, "DWARVISH_CLOAK");
                }
            }
            MonsterClass::Humanoid if def.has(MonFlag::Dwarf) => {
                if self.rng().rn2(7) != 0 {
                    self.mongets(id, "DWARVISH_CLOAK");
                }
                if self.rng().rn2(7) != 0 {
                    self.mongets(id, "IRON_SHOES");
                }
                if self.rng().rn2(4) == 0 {
                    self.mongets(id, "DWARVISH_SHORT_SWORD");
                    if self.rng().rn2(2) != 0 {
                        self.mongets(id, "DWARVISH_MATTOCK");
                    } else {
                        let w = if self.rng().rn2(2) != 0 { "AXE" } else { "DWARVISH_SPEAR" };
                        self.mongets(id, w);
                        self.mongets(id, "DWARVISH_ROUNDSHIELD");
                    }
                    self.mongets(id, "DWARVISH_IRON_HELM");
                    if self.rng().rn2(3) == 0 {
                        self.mongets(id, "DWARVISH_MITHRIL_COAT");
                    }
                } else {
                    let w = if self.rng().rn2(3) == 0 { "PICK_AXE" } else { "DAGGER" };
                    self.mongets(id, w);
                }
            }
            MonsterClass::Humanoid => {}
            MonsterClass::Kop => {
                if self.rng().rn2(4) == 0 {
                    self.m_initthrow(id, "CREAM_PIE", 2);
                }
                if self.rng().rn2(3) == 0 {
                    let w = if self.rng().rn2(2) != 0 { "CLUB" } else { "RUBBER_HOSE" };
                    self.mongets(id, w);
                }
            }
            MonsterClass::Orc => {
                if self.rng().rn2(2) != 0 {
                    self.mongets(id, "ORCISH_HELM");
                }
                let which = if mm == "ORC_CAPTAIN" { if self.rng().rn2(2) != 0 { "MORDOR_ORC" } else { "URUK_HAI" } } else { mm };
                match which {
                    "MORDOR_ORC" => {
                        for item in ["SCIMITAR", "ORCISH_SHIELD", "KNIFE", "ORCISH_CHAIN_MAIL"] {
                            if self.rng().rn2(3) == 0 {
                                self.mongets(id, item);
                            }
                        }
                    }
                    "URUK_HAI" => {
                        for item in ["ORCISH_CLOAK", "ORCISH_SHORT_SWORD", "IRON_SHOES"] {
                            if self.rng().rn2(3) == 0 {
                                self.mongets(id, item);
                            }
                        }
                        if self.rng().rn2(3) == 0 {
                            self.mongets(id, "ORCISH_BOW");
                            self.m_initthrow(id, "ORCISH_ARROW", 12);
                        }
                        if self.rng().rn2(3) == 0 {
                            self.mongets(id, "URUK_HAI_SHIELD");
                        }
                    }
                    _ => {
                        if mm != "ORC_SHAMAN" && self.rng().rn2(2) != 0 {
                            let w = if mm == "GOBLIN" || self.rng().rn2(2) == 0 { "ORCISH_DAGGER" } else { "SCIMITAR" };
                            self.mongets(id, w);
                        }
                    }
                }
            }
            MonsterClass::Ogre => {
                let odds = match mm {
                    "OGRE_TYRANT" => 3,
                    "OGRE_LEADER" => 6,
                    _ => 12,
                };
                let w = if self.rng().rn2(odds) == 0 { "BATTLE_AXE" } else { "CLUB" };
                self.mongets(id, w);
            }
            MonsterClass::Troll => {
                if self.rng().rn2(2) == 0 {
                    let w = ["RANSEUR", "PARTISAN", "GLAIVE", "SPETUM"][self.rng().rn2(4) as usize];
                    self.mongets(id, w);
                }
            }
            MonsterClass::Kobold => {
                if self.rng().rn2(4) == 0 {
                    self.m_initthrow(id, "DART", 12);
                }
            }
            MonsterClass::Centaur => {
                if self.rng().rn2(2) != 0 {
                    if mm == "FOREST_CENTAUR" {
                        self.mongets(id, "BOW");
                        self.m_initthrow(id, "ARROW", 12);
                    } else {
                        self.mongets(id, "CROSSBOW");
                        self.m_initthrow(id, "CROSSBOW_BOLT", 12);
                    }
                }
            }
            MonsterClass::Wraith => {
                self.mongets(id, "KNIFE");
                self.mongets(id, "LONG_SWORD");
            }
            MonsterClass::Zombie => {
                if self.rng().rn2(4) == 0 {
                    self.mongets(id, "LEATHER_ARMOR");
                }
                if self.rng().rn2(4) == 0 {
                    let w = if self.rng().rn2(3) != 0 { "KNIFE" } else { "SHORT_SWORD" };
                    self.mongets(id, w);
                }
            }
            MonsterClass::Lizard => {
                if mm == "SALAMANDER" {
                    let w = if self.rng().rn2(7) != 0 {
                        "SPEAR"
                    } else if self.rng().rn2(3) != 0 {
                        "TRIDENT"
                    } else {
                        "STILETTO"
                    };
                    self.mongets(id, w);
                }
            }
            MonsterClass::Demon => {
                match mm {
                    "BALROG" => {
                        self.mongets(id, "BULLWHIP");
                        self.mongets(id, "BROADSWORD");
                    }
                    "ORCUS" => {
                        self.mongets(id, "WAN_DEATH");
                    }
                    "HORNED_DEVIL" => {
                        let w = if self.rng().rn2(4) != 0 { "TRIDENT" } else { "BULLWHIP" };
                        self.mongets(id, w);
                    }
                    "DISPATER" => {
                        self.mongets(id, "WAN_STRIKING");
                    }
                    "YEENOGHU" => {
                        self.mongets(id, "FLAIL");
                    }
                    _ => {}
                }
                if def.has(MonFlag::Demon) {
                    self.general_weapon(id, &def, strong);
                }
            }
            _ => self.general_weapon(id, &def, strong),
        }
        let lvl = self.mon(id).map_or(0, |m| m.mlevel);
        if lvl > self.rng().rn2(75) {
            if let Some(item) = self.rnd_offensive_item(id) {
                self.mongets(id, item);
            }
        }
    }

    /// The default case of `m_initweap()`.
    fn general_weapon(&mut self, id: MonsterId, def: &nethack_content::MonsterDef, strong: bool) {
        let bias = def.has(MonFlag::Lord) as i32 + def.has(MonFlag::Prince) as i32 * 2 + def.has(MonFlag::Nasty) as i32;
        match self.rng().rnd(14 - 2 * bias) {
            1 => {
                if strong {
                    self.mongets(id, "BATTLE_AXE");
                } else {
                    self.m_initthrow(id, "DART", 12);
                }
            }
            2 => {
                if strong {
                    self.mongets(id, "TWO_HANDED_SWORD");
                } else {
                    self.mongets(id, "CROSSBOW");
                    self.m_initthrow(id, "CROSSBOW_BOLT", 12);
                }
            }
            3 => {
                self.mongets(id, "BOW");
                self.m_initthrow(id, "ARROW", 12);
            }
            4 => {
                if strong {
                    self.mongets(id, "LONG_SWORD");
                } else {
                    self.m_initthrow(id, "DAGGER", 3);
                }
            }
            5 => {
                self.mongets(id, if strong { "LUCERN_HAMMER" } else { "AKLYS" });
            }
            _ => {}
        }
    }

    /// Quest guardians (`MS_GUARDIAN` case of `m_initweap()`).
    fn guardian_gear(&mut self, id: MonsterId, mm: &str) {
        match mm {
            "STUDENT" | "ATTENDANT" | "ABBOT" | "ACOLYTE" | "GUIDE" | "APPRENTICE" => {
                if self.rng().rn2(2) != 0 {
                    let w = if self.rng().rn2(3) != 0 { "DAGGER" } else { "KNIFE" };
                    self.mongets(id, w);
                }
                if self.rng().rn2(5) != 0 {
                    let a = if self.rng().rn2(3) != 0 { "LEATHER_JACKET" } else { "LEATHER_CLOAK" };
                    self.mongets(id, a);
                }
                if self.rng().rn2(3) != 0 {
                    let b = if self.rng().rn2(3) != 0 { "LOW_BOOTS" } else { "HIGH_BOOTS" };
                    self.mongets(id, b);
                }
                if self.rng().rn2(3) != 0 {
                    self.mongets(id, "POT_HEALING");
                }
            }
            "CHIEFTAIN" | "PAGE" | "ROSHI" | "WARRIOR" => {
                let w = if self.rng().rn2(3) != 0 { "LONG_SWORD" } else { "SHORT_SWORD" };
                self.mongets(id, w);
                let a = if self.rng().rn2(3) != 0 { "CHAIN_MAIL" } else { "LEATHER_ARMOR" };
                self.mongets(id, a);
                if self.rng().rn2(2) != 0 {
                    let b = if self.rng().rn2(2) != 0 { "LOW_BOOTS" } else { "HIGH_BOOTS" };
                    self.mongets(id, b);
                }
                if self.rng().rn2(3) == 0 {
                    self.mongets(id, "LEATHER_CLOAK");
                }
                if self.rng().rn2(3) == 0 {
                    self.mongets(id, "BOW");
                    self.m_initthrow(id, "ARROW", 12);
                }
            }
            "HUNTER" => {
                let w = if self.rng().rn2(3) != 0 { "SHORT_SWORD" } else { "DAGGER" };
                self.mongets(id, w);
                if self.rng().rn2(2) != 0 {
                    let a = if self.rng().rn2(2) != 0 { "LEATHER_JACKET" } else { "LEATHER_ARMOR" };
                    self.mongets(id, a);
                }
                self.mongets(id, "BOW");
                self.m_initthrow(id, "ARROW", 12);
            }
            "THUG" => {
                self.mongets(id, "CLUB");
                let w = if self.rng().rn2(3) != 0 { "DAGGER" } else { "KNIFE" };
                self.mongets(id, w);
                if self.rng().rn2(2) != 0 {
                    self.mongets(id, "LEATHER_GLOVES");
                }
                let a = if self.rng().rn2(2) != 0 { "LEATHER_JACKET" } else { "LEATHER_ARMOR" };
                self.mongets(id, a);
            }
            "NEANDERTHAL" => {
                self.mongets(id, "CLUB");
                self.mongets(id, "LEATHER_ARMOR");
            }
            _ => {}
        }
    }

    fn m_initinv(&mut self, id: MonsterId) {
        let Some(def) = self.mdef(id).cloned() else { return };
        let mm = def.id.as_str();
        match def.class {
            MonsterClass::Human if def.has(MonFlag::Merc) => {
                let mut mac = match mm {
                    "GUARD" => -1,
                    "SOLDIER" | "WATCHMAN" => 3,
                    "SERGEANT" => 0,
                    "LIEUTENANT" | "WATCH_CAPTAIN" => -2,
                    "CAPTAIN" => -3,
                    _ => 0,
                };
                let bonus = |g: &Game, o: Option<ObjectId>| o.and_then(|o| g.obj(o)).map_or(0, |x| g.cat.object(x.kind).armor_class() + x.spe);
                let body = if mac < -1 && self.rng().rn2(5) != 0 {
                    if self.rng().rn2(5) != 0 { "PLATE_MAIL" } else { "CRYSTAL_PLATE_MAIL" }
                } else if mac < 3 && self.rng().rn2(5) != 0 {
                    if self.rng().rn2(3) != 0 { "SPLINT_MAIL" } else { "BANDED_MAIL" }
                } else if self.rng().rn2(5) != 0 {
                    if self.rng().rn2(3) != 0 { "RING_MAIL" } else { "STUDDED_LEATHER_ARMOR" }
                } else {
                    "LEATHER_ARMOR"
                };
                let o = self.mongets(id, body);
                mac += bonus(self, o);
                for (a, b) in [("HELMET", "DENTED_POT"), ("SMALL_SHIELD", "LARGE_SHIELD"), ("LOW_BOOTS", "HIGH_BOOTS"), ("LEATHER_GLOVES", "LEATHER_CLOAK")] {
                    let o = if mac < 10 && self.rng().rn2(3) != 0 {
                        self.mongets(id, a)
                    } else if mac < 10 && self.rng().rn2(2) != 0 {
                        self.mongets(id, b)
                    } else {
                        None
                    };
                    mac += bonus(self, o);
                }
                match mm {
                    "WATCH_CAPTAIN" => {}
                    "WATCHMAN" => {
                        if self.rng().rn2(3) != 0 {
                            self.mongets(id, "TIN_WHISTLE");
                        }
                    }
                    "GUARD" => {
                        if let Some(o) = self.mongets(id, "TIN_WHISTLE") {
                            if let Some(x) = self.obj_mut(o) {
                                x.buc = Buc::Cursed;
                            }
                        }
                    }
                    _ => {
                        if self.rng().rn2(3) == 0 {
                            self.mongets(id, "K_RATION");
                        }
                        if self.rng().rn2(2) == 0 {
                            self.mongets(id, "C_RATION");
                        }
                        if mm != "SOLDIER" && self.rng().rn2(3) == 0 {
                            self.mongets(id, "BUGLE");
                        }
                    }
                }
            }
            MonsterClass::Human if mm == "SHOPKEEPER" => {
                self.mongets(id, "SKELETON_KEY");
                let start = self.rng().rn2(4);
                for (i, item) in ["WAN_MAGIC_MISSILE", "POT_EXTRA_HEALING", "POT_HEALING", "WAN_STRIKING"].iter().enumerate() {
                    if i as i32 >= start {
                        self.mongets(id, item);
                    }
                }
            }
            MonsterClass::Human if def.sound == "MS_PRIEST" || mm == "ALIGNED_CLERIC" => {
                let cloak = if self.rng().rn2(7) != 0 {
                    "ROBE"
                } else if self.rng().rn2(3) != 0 {
                    "CLOAK_OF_PROTECTION"
                } else {
                    "CLOAK_OF_MAGIC_RESISTANCE"
                };
                self.mongets(id, cloak);
                self.mongets(id, "SMALL_SHIELD");
                let gold = self.rng().rn1(10, 20);
                self.monster_money(id, gold);
            }
            MonsterClass::Nymph => {
                if self.rng().rn2(2) == 0 {
                    self.mongets(id, "MIRROR");
                }
                if self.rng().rn2(2) == 0 {
                    self.mongets(id, "POT_OBJECT_DETECTION");
                }
            }
            MonsterClass::Giant => {
                if mm == "MINOTAUR" {
                    if self.rng().rn2(8) == 0 {
                        self.mongets(id, "WAN_DIGGING");
                    }
                } else if def.has(MonFlag::Giant) {
                    let lvl = self.mon(id).map_or(0, |m| m.mlevel);
                    let n = self.rng().rn2((lvl / 2).max(1));
                    for _ in 0..n {
                        if let Some(o) = self.make_random_object(Some(ObjectClass::Gem)) {
                            if self.obj(o).is_some_and(|x| self.cat.object(x.kind).material == Material::Gemstone) {
                                let q = self.rng().rn1(2, 3);
                                if let Some(x) = self.obj_mut(o) {
                                    x.quantity = q;
                                }
                                self.give_monster_merged(o, id);
                            } else {
                                self.destroy_object(o);
                            }
                        }
                    }
                }
            }
            MonsterClass::Wraith if mm == "NAZGUL" => {
                if let Some(o) = self.mongets(id, "RIN_INVISIBILITY") {
                    if let Some(x) = self.obj_mut(o) {
                        x.buc = Buc::Cursed;
                    }
                }
            }
            MonsterClass::Lich => {
                if mm == "MASTER_LICH" && self.rng().rn2(13) == 0 {
                    let w = if self.rng().rn2(7) != 0 { "ATHAME" } else { "WAN_NOTHING" };
                    self.mongets(id, w);
                } else if mm == "ARCH_LICH" && self.rng().rn2(3) == 0 {
                    let w = if self.rng().rn2(3) != 0 { "ATHAME" } else { "QUARTERSTAFF" };
                    if let Some(o) = self.mongets(id, w) {
                        let spe = self.rng().rnd(3);
                        let proof = self.rng().rn2(4) == 0;
                        if let Some(x) = self.obj_mut(o) {
                            if x.spe < 2 {
                                x.spe = spe;
                            }
                            x.erode_proof |= proof;
                        }
                    }
                }
            }
            MonsterClass::Mummy => {
                if self.rng().rn2(7) != 0 {
                    self.mongets(id, "MUMMY_WRAPPING");
                }
            }
            MonsterClass::Leprechaun => {
                let diff = self.difficulty();
                let amount = self.rng().d(diff, 30);
                self.monster_money(id, amount);
            }
            MonsterClass::Demon => {
                if mm == "ICE_DEVIL" && self.rng().rn2(4) == 0 {
                    self.mongets(id, "SPEAR");
                } else if mm == "ASMODEUS" {
                    self.mongets(id, "WAN_COLD");
                    self.mongets(id, "WAN_FIRE");
                }
            }
            MonsterClass::Gnome => {
                let in_mines = self.w.dungeon.info(self.here().dungeon).is_some_and(|d| d.name.contains("Mines"));
                if self.rng().rn2(if in_mines { 20 } else { 60 }) == 0 {
                    let c = if self.rng().rn2(4) != 0 { "TALLOW_CANDLE" } else { "WAX_CANDLE" };
                    if let Some(o) = self.mongets(id, c) {
                        if let Some(x) = self.obj_mut(o) {
                            x.quantity = 1;
                        }
                    }
                }
            }
            _ => {}
        }
        if mm == "SOLDIER" && self.rng().rn2(13) != 0 {
            return;
        }
        let lvl = self.mon(id).map_or(0, |m| m.mlevel);
        if lvl > self.rng().rn2(50) {
            if let Some(item) = self.rnd_defensive_item(id) {
                self.mongets(id, item);
            }
        }
        if lvl > self.rng().rn2(100) {
            if let Some(item) = self.rnd_misc_item(id) {
                self.mongets(id, item);
            }
        }
        let has_gold = self.m_carrying(id, "GOLD_PIECE").is_some();
        if def.has(MonFlag::Greedy) && !has_gold && self.rng().rn2(5) == 0 {
            let empty = self.mon(id).is_some_and(|m| m.inventory.is_empty());
            let diff = self.difficulty();
            let amount = self.rng().d(diff, if empty { 10 } else { 5 });
            self.monster_money(id, amount);
        }
    }

    /// `mkmonmoney()`.
    pub(crate) fn monster_money(&mut self, id: MonsterId, amount: i32) {
        if amount <= 0 {
            return;
        }
        let k = self.kind_of("GOLD_PIECE");
        let o = self.make_object(k, false);
        if let Some(x) = self.obj_mut(o) {
            x.quantity = amount;
        }
        self.give_monster_merged(o, id);
    }

    /// Animals, exploders, the mindless, ghosts, and Kops get no magic.
    fn no_magic_items(&self, id: MonsterId) -> bool {
        self.mdef(id).is_none_or(|d| {
            d.has(MonFlag::Animal)
                || d.attack(AttackType::Explode).is_some()
                || d.has(MonFlag::Mindless)
                || d.class == MonsterClass::Ghost
                || d.class == MonsterClass::Kop
        })
    }

    /// `rnd_defensive_item()`.
    pub(crate) fn rnd_defensive_item(&mut self, id: MonsterId) -> Option<&'static str> {
        if self.no_magic_items(id) {
            return None;
        }
        let d = self.mdef(id)?.clone();
        let diff = d.difficulty;
        let noteleport = self.teleport_blocked();
        let mut tries = 0;
        loop {
            let roll = self.rng().rn2(8 + (diff > 3) as i32 + (diff > 6) as i32 + (diff > 8) as i32);
            return Some(match roll {
                6 | 9 => {
                    if noteleport {
                        tries += 1;
                        if tries < 2 {
                            continue;
                        }
                    }
                    if self.rng().rn2(3) == 0 {
                        "WAN_TELEPORTATION"
                    } else {
                        "SCR_TELEPORTATION"
                    }
                }
                0 | 1 => "SCR_TELEPORTATION",
                8 | 10 => {
                    if self.rng().rn2(3) == 0 {
                        "WAN_CREATE_MONSTER"
                    } else {
                        "SCR_CREATE_MONSTER"
                    }
                }
                2 => "SCR_CREATE_MONSTER",
                3 => "POT_HEALING",
                4 => "POT_EXTRA_HEALING",
                5 => {
                    if d.id != "PESTILENCE" {
                        "POT_FULL_HEALING"
                    } else {
                        "POT_SICKNESS"
                    }
                }
                _ => {
                    if self.in_sokoban() && self.rng().rn2(4) != 0 {
                        continue;
                    }
                    let m = self.mon(id)?;
                    if d.has(MonFlag::Fly) || m.is_shopkeeper() || matches!(m.role, crate::entity::MonsterRole::Priest { .. }) {
                        return None;
                    }
                    "WAN_DIGGING"
                }
            });
        }
    }

    /// `rnd_offensive_item()`.
    pub(crate) fn rnd_offensive_item(&mut self, id: MonsterId) -> Option<&'static str> {
        if self.no_magic_items(id) {
            return None;
        }
        let d = self.mdef(id)?.clone();
        let diff = d.difficulty;
        if diff > 7 && self.rng().rn2(35) == 0 {
            return Some("WAN_DEATH");
        }
        let roll = self.rng().rn2(9 - (diff < 4) as i32 + 4 * (diff > 6) as i32);
        Some(match roll {
            0 => {
                let hard_helmet = self.monster_armor(id, ArmorCategory::Helm).is_some_and(|h| self.otyp(h).is_some_and(|k| self.cat.object(k).material.is_metallic()));
                if hard_helmet || d.has(MonFlag::Amorphous) || d.has(MonFlag::WallWalk) || d.class == MonsterClass::Ghost || d.has(MonFlag::Unsolid) {
                    "SCR_EARTH"
                } else {
                    "WAN_STRIKING"
                }
            }
            1 => "WAN_STRIKING",
            2 => "POT_ACID",
            3 => "POT_CONFUSION",
            4 => "POT_BLINDNESS",
            5 => "POT_SLEEPING",
            6 => "POT_PARALYSIS",
            7 | 8 => "WAN_MAGIC_MISSILE",
            9 => "WAN_SLEEP",
            10 => "WAN_FIRE",
            11 => "WAN_COLD",
            _ => "WAN_LIGHTNING",
        })
    }

    /// `rnd_misc_item()`: only weak monsters get these.
    pub(crate) fn rnd_misc_item(&mut self, id: MonsterId) -> Option<&'static str> {
        if self.no_magic_items(id) {
            return None;
        }
        let d = self.mdef(id)?.clone();
        if d.difficulty < 6 && self.rng().rn2(30) == 0 {
            return Some(if self.rng().rn2(6) != 0 { "POT_POLYMORPH" } else { "WAN_POLYMORPH" });
        }
        let nonliving = d.has(MonFlag::Undead) || d.class == MonsterClass::Golem || d.class == MonsterClass::Vortex;
        if self.rng().rn2(40) == 0 && !nonliving {
            return Some("AMULET_OF_LIFE_SAVING");
        }
        match self.rng().rn2(3) {
            0 => Some(if self.rng().rn2(6) != 0 { "POT_SPEED" } else { "WAN_SPEED_MONSTER" }),
            1 => {
                if self.mon(id).is_some_and(|m| m.peaceful) && !self.hero_has(nethack_content::Property::SeeInvis) {
                    return None;
                }
                Some(if self.rng().rn2(6) != 0 { "POT_INVISIBILITY" } else { "WAN_MAKE_INVISIBLE" })
            }
            _ => Some("POT_GAIN_LEVEL"),
        }
    }

    pub(crate) fn in_sokoban(&self) -> bool {
        self.w.dungeon.info(self.here().dungeon).is_some_and(|d| d.name == "Sokoban")
    }

    // ----- wielding -----

    fn can_touch_safely(&self, id: MonsterId, o: ObjectId) -> bool {
        let Some(x) = self.obj(o) else { return false };
        let def = self.cat.object(x.kind);
        if def.id == "CORPSE" {
            if let Some(m) = x.corpse_of {
                let cd = self.cat.monster(m);
                let gloved = self.monster_armor(id, ArmorCategory::Gloves).is_some();
                let stone_res = self.mdef(id).is_some_and(|d| d.resists(nethack_content::Resist::Stone));
                if matches!(cd.id.as_str(), "COCKATRICE" | "CHICKATRICE") && !gloved && !stone_res {
                    return false;
                }
                if matches!(cd.id.as_str(), "DEATH" | "PESTILENCE" | "FAMINE") {
                    return false;
                }
            }
        }
        !(def.material == Material::Silver && self.hates_silver(id))
    }

    /// `oselect()`: the first carried object of `kind` the monster can hold.
    fn oselect(&self, id: MonsterId, kind: &str) -> Option<ObjectId> {
        let m = self.mon(id)?;
        m.inventory.iter().copied().find(|o| {
            self.is_kind(*o, kind)
                && (kind != "CORPSE" && kind != "EGG"
                    || self.obj(*o).and_then(|x| x.corpse_of).is_some_and(|c| matches!(self.cat.monster(c).id.as_str(), "COCKATRICE" | "CHICKATRICE")))
                && self.can_touch_safely(id, *o)
        })
    }

    fn wields_cursed(&self, id: MonsterId) -> bool {
        self.mon(id).and_then(|m| m.wielded).and_then(|w| self.obj(w)).is_some_and(|x| x.buc == Buc::Cursed && self.cat.object(x.kind).class == ObjectClass::Weapon)
    }

    /// `select_hwep()`.
    pub(crate) fn select_hwep(&self, id: MonsterId) -> Option<ObjectId> {
        let d = self.mdef(id)?;
        let strong = d.has(MonFlag::Strong);
        let shield = self.monster_armor(id, ArmorCategory::Shield).is_some();
        let m = self.mon(id)?;
        for &o in &m.inventory {
            let Some(x) = self.obj(o) else { continue };
            let od = self.cat.object(x.kind);
            if od.class == ObjectClass::Weapon && x.artifact.is_some() && ((strong && !shield) || !od.big) {
                return Some(o);
            }
        }
        if d.has(MonFlag::Giant) {
            if let Some(o) = self.oselect(id, "CLUB") {
                return Some(o);
            }
        } else if d.id == "BALROG" && self.w.hero.equipment.weapon.is_some() {
            if let Some(o) = self.oselect(id, "BULLWHIP") {
                return Some(o);
            }
        }
        let stone_res = d.resists(nethack_content::Resist::Stone);
        let gloved = self.monster_armor(id, ArmorCategory::Gloves).is_some();
        for kind in HWEP {
            if *kind == "CORPSE" && !gloved && !stone_res {
                continue;
            }
            let Some(k) = self.cat.object_id(kind) else { continue };
            let od = self.cat.object(k);
            if ((strong && !shield) || !od.big) && (od.material != Material::Silver || !self.hates_silver(id)) {
                if let Some(o) = self.oselect(id, kind) {
                    return Some(o);
                }
            }
        }
        None
    }

    /// `select_rwep()`: the missile to throw and the launcher it needs
    /// (`None` launcher means thrown by hand).
    pub(crate) fn select_rwep(&self, id: MonsterId) -> Option<(ObjectId, Option<ObjectId>)> {
        let m = self.mon(id)?;
        let d = self.cat.monster(m.kind);
        if let Some(o) = self.oselect(id, "EGG") {
            return Some((o, None));
        }
        if d.class == MonsterClass::Kop {
            if let Some(o) = self.oselect(id, "CREAM_PIE") {
                return Some((o, None));
            }
        }
        if d.has(MonFlag::RockThrow) {
            if let Some(o) = self.oselect(id, "BOULDER") {
                return Some((o, None));
            }
        }
        let welded_only = self.wields_cursed(id) && m.weapon_check == WeaponCheck::NoWeaponWanted;
        let target = m.hero_seen_at.unwrap_or(self.w.hero.pos);
        if m.pos.dist2(target) <= 13 && self.clear_line(m.pos, target) {
            let strong = d.has(MonFlag::Strong);
            let shield = self.monster_armor(id, ArmorCategory::Shield).is_some();
            for kind in PWEP {
                let Some(k) = self.cat.object_id(kind) else { continue };
                let od = self.cat.object(k);
                if ((strong && !shield) || !od.big) && (od.material != Material::Silver || !self.hates_silver(id)) {
                    if let Some(o) = self.oselect(id, kind) {
                        if Some(o) == m.wielded || !welded_only {
                            return Some((o, Some(o)));
                        }
                    }
                }
            }
        }
        if !d.has(MonFlag::Mindless) && !d.has(MonFlag::Animal) && !welded_only && m.pos.dist2(target) <= 16 && self.clear_line(m.pos, target) {
            if let Some(o) = self.oselect(id, "AKLYS") {
                return Some((o, Some(o)));
            }
        }
        for kind in RWEP {
            if *kind == "DART" && !d.has(MonFlag::Jewels) {
                if let Some(sling) = self.m_carrying(id, "SLING") {
                    let gem = m.inventory.iter().copied().find(|o| {
                        self.object_is_class(*o, ObjectClass::Gem) && !(self.is_kind(*o, "LOADSTONE") && self.obj(*o).is_some_and(|x| x.buc == Buc::Cursed))
                    });
                    if let Some(g) = gem {
                        return Some((g, Some(sling)));
                    }
                }
            }
            let Some(k) = self.cat.object_id(kind) else { continue };
            let od = self.cat.object(k);
            let launcher = if od.is_ammo() {
                let l = match od.skill.as_deref() {
                    Some("P_BOW") => ["YUMI", "ELVEN_BOW", "BOW", "ORCISH_BOW"].iter().find_map(|b| self.oselect(id, b)),
                    Some("P_SLING") => self.oselect(id, "SLING"),
                    Some("P_CROSSBOW") => self.oselect(id, "CROSSBOW"),
                    _ => None,
                };
                let blocked = self.wields_cursed(id) && m.wielded != l && m.weapon_check == WeaponCheck::NoWeaponWanted;
                match l {
                    Some(l) if !blocked => Some(Some(l)),
                    _ => None,
                }
            } else {
                Some(None)
            };
            let Some(launcher) = launcher else { continue };
            if *kind == "LOADSTONE" {
                if let Some(o) = m.inventory.iter().copied().find(|o| self.is_kind(*o, "LOADSTONE") && self.obj(*o).is_some_and(|x| x.buc != Buc::Cursed)) {
                    return Some((o, launcher));
                }
                continue;
            }
            if let Some(o) = self.oselect(id, kind) {
                let art = self.obj(o).is_some_and(|x| x.artifact.is_some());
                if !art && !(Some(o) == m.wielded && self.wields_cursed(id)) {
                    return Some((o, launcher));
                }
            }
        }
        None
    }

    /// `mon_wield_item()`: returns true if wielding took the monster's move.
    pub(crate) fn mon_wield_item(&mut self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id).cloned() else { return false };
        let pick = match m.weapon_check {
            WeaponCheck::NoWeaponWanted | WeaponCheck::NeedWeapon => return false,
            WeaponCheck::NeedHth => self.select_hwep(id),
            WeaponCheck::NeedRanged => self.select_rwep(id).and_then(|(_, l)| l),
        };
        let Some(obj) = pick else {
            if let Some(mm) = self.mon_mut(id) {
                mm.weapon_check = WeaponCheck::NeedWeapon;
            }
            return false;
        };
        if let Some(w) = m.wielded {
            if self.otyp(w) == self.otyp(obj) {
                if let Some(mm) = self.mon_mut(id) {
                    mm.weapon_check = WeaponCheck::NeedWeapon;
                }
                return false;
            }
            if self.wields_cursed(id) {
                if self.can_see_monster(id) {
                    let name = capitalize(&self.mon_nam(id));
                    self.msg(format!("{name} tries to wield {}.", self.doname(obj)));
                    self.msg(format!("{} is welded to {} hand!", capitalize(&self.xname(w)), self.his(id)));
                }
                if let Some(mm) = self.mon_mut(id) {
                    mm.weapon_check = WeaponCheck::NoWeaponWanted;
                }
                return true;
            }
        }
        if let Some(mm) = self.mon_mut(id) {
            mm.wielded = Some(obj);
            mm.weapon_check = WeaponCheck::NeedWeapon;
        }
        if self.can_see_monster(id) {
            let name = capitalize(&self.mon_nam(id));
            self.msg(format!("{name} wields {}!", self.doname(obj)));
            if self.obj(obj).is_some_and(|x| x.buc == Buc::Cursed && self.cat.object(x.kind).class == ObjectClass::Weapon) {
                self.msg(format!("{} welds itself to {} hand!", capitalize(&self.xname(obj)), self.his(id)));
                if let Some(x) = self.obj_mut(obj) {
                    x.buc_known = true;
                }
            }
        }
        true
    }

    fn his(&self, id: MonsterId) -> &'static str {
        match self.pronoun(id) {
            "she" => "her",
            "he" => "his",
            _ => "its",
        }
    }

    // ----- wearing -----

    /// `ARM_BONUS()`.
    fn arm_bonus(&self, o: ObjectId) -> i32 {
        self.obj(o).map_or(0, |x| {
            let ac = self.cat.object(x.kind).armor_class();
            ac + x.spe - (x.eroded as i32).min(ac)
        })
    }

    /// `m_dowear()`: put on the best armor and amulet carried.
    pub(crate) fn m_dowear(&mut self, id: MonsterId, creation: bool) {
        let Some(d) = self.mdef(id).cloned() else { return };
        if d.size < Size::Small || d.has(MonFlag::NoHands) || d.has(MonFlag::Animal) {
            return;
        }
        if d.has(MonFlag::Mindless) && (!creation || (d.class != MonsterClass::Mummy && d.id != "SKELETON")) {
            return;
        }
        let cant_wear_armor = d.size > Size::Medium && d.class != MonsterClass::Human || d.size < Size::Small || d.has(MonFlag::Unsolid);
        self.m_dowear_amulet(id, creation);
        if !cant_wear_armor && self.monster_armor(id, ArmorCategory::Suit).is_none() {
            self.m_dowear_type(id, ArmorCategory::Shirt, creation);
        }
        if !cant_wear_armor || (d.size >= Size::Small && d.size <= Size::Huge) {
            self.m_dowear_type(id, ArmorCategory::Cloak, creation);
        }
        self.m_dowear_type(id, ArmorCategory::Helm, creation);
        let two_handed = self.mon(id).and_then(|m| m.wielded).and_then(|w| self.otyp(w)).is_some_and(|k| self.cat.object(k).big);
        if !two_handed {
            self.m_dowear_type(id, ArmorCategory::Shield, creation);
        }
        self.m_dowear_type(id, ArmorCategory::Gloves, creation);
        if !d.has(MonFlag::Slithy) && d.class != MonsterClass::Centaur {
            self.m_dowear_type(id, ArmorCategory::Boots, creation);
        }
        if !cant_wear_armor || d.size == Size::Small {
            self.m_dowear_type(id, ArmorCategory::Suit, creation);
        }
    }

    fn m_dowear_amulet(&mut self, id: MonsterId, creation: bool) {
        let old = self.monster_amulet(id);
        if old.is_some_and(|o| !self.is_kind(o, "AMULET_OF_GUARDING")) {
            return;
        }
        let Some(m) = self.mon(id) else { return };
        let mut best = old;
        for &o in &m.inventory {
            if m.worn.contains(&o) {
                continue;
            }
            let k = self.kind_id(o);
            if !matches!(k.as_str(), "AMULET_OF_LIFE_SAVING" | "AMULET_OF_REFLECTION" | "AMULET_OF_GUARDING") {
                continue;
            }
            if best.is_none() || k != "AMULET_OF_GUARDING" {
                best = Some(o);
                if k != "AMULET_OF_GUARDING" {
                    break;
                }
            }
        }
        if let Some(b) = best.filter(|b| Some(*b) != old) {
            self.monster_puts_on(id, b, old, creation);
        }
    }

    fn m_dowear_type(&mut self, id: MonsterId, cat: ArmorCategory, creation: bool) {
        let Some(m) = self.mon(id).cloned() else { return };
        if m.frozen > 0 {
            return;
        }
        let old = self.monster_armor(id, cat);
        if old.is_some_and(|o| self.obj(o).is_some_and(|x| x.buc == Buc::Cursed)) {
            return;
        }
        let horns = self.mdef(id).is_some_and(|d| matches!(d.id.as_str(), "HORNED_DEVIL" | "MINOTAUR" | "BALROG" | "WHITE_UNICORN" | "GRAY_UNICORN" | "BLACK_UNICORN" | "KI_RIN"));
        let mut best = old;
        for &o in &m.inventory {
            if m.worn.contains(&o) {
                continue;
            }
            let Some(k) = self.otyp(o) else { continue };
            let od = self.cat.object(k);
            if od.armor != Some(cat) {
                continue;
            }
            if cat == ArmorCategory::Cloak && self.mdef(id).is_some_and(|d| d.size > Size::Medium) && od.id != "MUMMY_WRAPPING" {
                continue;
            }
            if cat == ArmorCategory::Helm && horns && od.material.is_metallic() {
                continue;
            }
            if cat == ArmorCategory::Helm && od.id == "HELM_OF_OPPOSITE_ALIGNMENT" && matches!(m.role, crate::entity::MonsterRole::Priest { .. }) {
                continue;
            }
            if let Some(b) = best {
                if self.arm_bonus(b) >= self.arm_bonus(o) {
                    continue;
                }
            }
            best = Some(o);
        }
        if let Some(b) = best.filter(|b| Some(*b) != old) {
            self.monster_puts_on(id, b, old, creation);
        }
    }

    fn monster_puts_on(&mut self, id: MonsterId, new: ObjectId, old: Option<ObjectId>, creation: bool) {
        if !creation && self.can_see_monster(id) {
            let name = capitalize(&self.mon_nam(id));
            let removes = old.map(|o| format!(" removes {} and", self.doname(o))).unwrap_or_default();
            self.msg(format!("{name}{removes} puts on {}.", self.doname(new)));
        }
        let delay = old.and_then(|o| self.otyp(o)).map_or(0, |k| self.cat.object(k).delay) + self.otyp(new).map_or(0, |k| self.cat.object(k).delay);
        if let Some(m) = self.mon_mut(id) {
            if let Some(o) = old {
                m.worn.retain(|x| *x != o);
            }
            m.worn.push(new);
            if !creation && delay > 0 {
                m.frozen = m.frozen.max(delay);
            }
        }
        if self.is_kind(new, "HELM_OF_OPPOSITE_ALIGNMENT") || self.is_kind(new, "DUNCE_CAP") {
            if let Some(x) = self.obj_mut(new) {
                x.buc = Buc::Cursed;
            }
        }
    }

    /// `mon_reflects()`: shield, amulet, silver scales, or silver dragon.
    pub(crate) fn monster_reflects(&self, id: MonsterId) -> Option<&'static str> {
        let m = self.mon(id)?;
        if self.monster_armor(id, ArmorCategory::Shield).is_some_and(|s| self.is_kind(s, "SHIELD_OF_REFLECTION")) {
            return Some("shield");
        }
        if m.wielded.and_then(|w| self.obj(w)).and_then(|x| x.artifact).is_some_and(|a| self.cat.artifact(a).has(nethack_content::ArtifactFlag::Reflect)) {
            return Some("weapon");
        }
        if self.monster_amulet(id).is_some_and(|a| self.is_kind(a, "AMULET_OF_REFLECTION")) {
            return Some("amulet");
        }
        if self.monster_armor(id, ArmorCategory::Suit).is_some_and(|s| self.is_kind(s, "SILVER_DRAGON_SCALES") || self.is_kind(s, "SILVER_DRAGON_SCALE_MAIL")) {
            return Some("armor");
        }
        if matches!(self.cat.monster(m.kind).id.as_str(), "SILVER_DRAGON" | "CHROMATIC_DRAGON") {
            return Some("scales");
        }
        None
    }

    // ----- picking things up -----

    fn curr_mon_load(&self, id: MonsterId) -> i32 {
        let Some(m) = self.mon(id) else { return 0 };
        let rocks = self.cat.monster(m.kind).has(MonFlag::RockThrow);
        m.inventory.iter().filter(|o| !(rocks && self.is_kind(**o, "BOULDER"))).map(|o| self.obj_weight(*o)).sum()
    }

    fn max_mon_load(&self, id: MonsterId) -> i32 {
        let Some(d) = self.mdef(id) else { return 1 };
        let strong = d.has(MonFlag::Strong);
        let cwt = d.weight as i32;
        let mut max = if cwt == 0 {
            MAX_CARR_CAP * d.size as i32 / Size::Medium as i32
        } else if !strong || cwt > WT_HUMAN {
            MAX_CARR_CAP * cwt / WT_HUMAN
        } else {
            MAX_CARR_CAP
        };
        if !strong {
            max /= 2;
        }
        max.max(1)
    }

    /// `can_carry()`: how many of the stack the monster can take.
    pub(crate) fn can_carry(&mut self, id: MonsterId, o: ObjectId) -> i32 {
        let Some(m) = self.mon(id).cloned() else { return 0 };
        let d = self.cat.monster(m.kind).clone();
        if d.has(MonFlag::NoTake) || !self.can_touch_safely(id, o) {
            return 0;
        }
        let Some(x) = self.obj(o).cloned() else { return 0 };
        let od = self.cat.object(x.kind).clone();
        let iquan = x.quantity;
        if iquan > 1 {
            let glomper = (d.class == MonsterClass::Dragon && matches!(od.class, ObjectClass::Coin | ObjectClass::Gem))
                || d.attack(AttackType::Engulf).is_some();
            if d.has(MonFlag::NoHands) && !glomper {
                return 1;
            }
        }
        if m.is_shopkeeper() {
            return iquan;
        }
        if m.peaceful && !m.is_tame() {
            return 0;
        }
        if d.has(MonFlag::RockThrow) && od.id == "BOULDER" {
            return iquan;
        }
        if d.class == MonsterClass::Nymph {
            return if od.class == ObjectClass::Rock { 0 } else { iquan };
        }
        if self.curr_mon_load(id) + self.obj_weight(o) > self.max_mon_load(id) {
            return 0;
        }
        iquan
    }

    /// `searches_for_item()`: magic items a monster knows how to use.
    pub(crate) fn searches_for_item(&self, id: MonsterId, o: ObjectId) -> bool {
        let Some(m) = self.mon(id) else { return false };
        let d = self.cat.monster(m.kind);
        if d.has(MonFlag::Animal) || d.has(MonFlag::Mindless) || d.id == "GHOST" {
            return false;
        }
        let Some(x) = self.obj(o) else { return false };
        let od = self.cat.object(x.kind);
        let typ = od.id.as_str();
        let gazer = d.attack(AttackType::Gaze).is_some();
        if matches!(typ, "WAN_MAKE_INVISIBLE" | "POT_INVISIBILITY") {
            return !m.invisible && !gazer;
        }
        if matches!(typ, "WAN_SPEED_MONSTER" | "POT_SPEED") {
            return m.speed_mod != crate::entity::SpeedMod::Fast;
        }
        match od.class {
            ObjectClass::Wand => {
                if x.spe <= 0 {
                    return false;
                }
                match typ {
                    "WAN_DIGGING" => !d.has(MonFlag::Fly),
                    "WAN_POLYMORPH" => d.difficulty < 6,
                    "WAN_STRIKING" | "WAN_UNDEAD_TURNING" | "WAN_TELEPORTATION" | "WAN_CREATE_MONSTER" => true,
                    _ => od.zap_style() == Some(nethack_content::ZapStyle::Ray),
                }
            }
            ObjectClass::Potion => {
                matches!(
                    typ,
                    "POT_HEALING" | "POT_EXTRA_HEALING" | "POT_FULL_HEALING" | "POT_POLYMORPH" | "POT_GAIN_LEVEL" | "POT_PARALYSIS" | "POT_SLEEPING" | "POT_ACID" | "POT_CONFUSION"
                ) || (typ == "POT_BLINDNESS" && !gazer)
            }
            ObjectClass::Scroll => matches!(typ, "SCR_TELEPORTATION" | "SCR_CREATE_MONSTER" | "SCR_EARTH" | "SCR_FIRE"),
            ObjectClass::Amulet => match typ {
                "AMULET_OF_LIFE_SAVING" => !(d.has(MonFlag::Undead) || d.class == MonsterClass::Golem || d.class == MonsterClass::Vortex),
                "AMULET_OF_REFLECTION" | "AMULET_OF_GUARDING" => true,
                _ => false,
            },
            ObjectClass::Tool => match typ {
                "PICK_AXE" => d.has(MonFlag::NeedPick),
                "UNICORN_HORN" => x.buc != Buc::Cursed && !matches!(d.id.as_str(), "WHITE_UNICORN" | "GRAY_UNICORN" | "BLACK_UNICORN" | "KI_RIN"),
                "FROST_HORN" | "FIRE_HORN" => x.spe > 0 && !d.has(MonFlag::NoHead),
                "EXPENSIVE_CAMERA" => x.spe > 0,
                _ => od.container && !x.locked,
            },
            ObjectClass::Food => {
                typ == "CORPSE"
                    && x.corpse_of.is_some_and(|c| matches!(self.cat.monster(c).id.as_str(), "COCKATRICE" | "CHICKATRICE"))
                    && self.monster_armor(id, ArmorCategory::Gloves).is_some()
            }
            _ => false,
        }
    }

    /// `mon_would_take_item()`.
    pub(crate) fn mon_would_take_item(&self, id: MonsterId, o: ObjectId) -> bool {
        let Some(m) = self.mon(id) else { return false };
        let d = self.cat.monster(m.kind);
        let Some(x) = self.obj(o) else { return false };
        let od = self.cat.object(x.kind);
        let pct = self.curr_mon_load(id) * 100 / self.max_mon_load(id);
        if m.is_tame() && x.buc == Buc::Cursed {
            return false;
        }
        let unicorn = matches!(d.id.as_str(), "WHITE_UNICORN" | "GRAY_UNICORN" | "BLACK_UNICORN");
        if unicorn && od.material != Material::Gemstone {
            return false;
        }
        let armed = d.attack(AttackType::Weapon).is_some();
        (!d.has(MonFlag::Mindless) && !d.has(MonFlag::Animal) && pct < 75 && self.searches_for_item(id, o))
            || (d.has(MonFlag::Greedy) && od.class == ObjectClass::Coin && pct < 95)
            || (d.has(MonFlag::Jewels) && od.class == ObjectClass::Gem && od.material != Material::Mineral && pct < 85)
            || ((d.has(MonFlag::Collect) || armed) && PRACTICAL.contains(&od.class) && pct < 75)
            || (d.has(MonFlag::Magic) && MAGICAL.contains(&od.class) && pct < 85)
            || (d.has(MonFlag::RockThrow) && od.id == "BOULDER" && pct < 50 && !self.in_sokoban())
            || (d.id == "GELATINOUS_CUBE" && !matches!(od.class, ObjectClass::Rock | ObjectClass::Ball))
    }

    /// `mpickstuff()`: pick up one stack from the monster's square.
    /// Returns true if it did.
    pub(crate) fn monster_picks_up(&mut self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id).cloned() else { return false };
        if m.is_shopkeeper() {
            return false;
        }
        if !m.is_tame() && self.shop_at(m.pos).is_some() && self.rng().rn2(25) != 0 {
            return false;
        }
        if self.lvl().terrain(m.pos).is_liquid() {
            return false;
        }
        let pile = self.lvl().objects_at(m.pos).to_vec();
        for o in pile {
            if !self.mon_would_take_item(id, o) {
                continue;
            }
            let Some(x) = self.obj(o).cloned() else { continue };
            if self.is_kind(o, "CORPSE") && self.cat.monster(m.kind).class != MonsterClass::Nymph {
                let c = x.corpse_of.map(|c| self.cat.monster(c).clone());
                let keep = c.is_some_and(|c| matches!(c.id.as_str(), "COCKATRICE" | "CHICKATRICE" | "LIZARD") || c.has(MonFlag::Acid));
                if !keep {
                    continue;
                }
            }
            let n = self.can_carry(id, o);
            if n == 0 {
                continue;
            }
            let take = if n < x.quantity { self.split_object(o, n) } else { o };
            if self.can_see(m.pos) {
                let name = capitalize(&self.mon_nam(id));
                self.msg(format!("{name} picks up {}.", self.doname(take)));
            }
            self.give_monster_merged(take, id);
            if let Some(mm) = self.mon_mut(id) {
                mm.check_gear = true;
            }
            return true;
        }
        false
    }

    /// `m_search_items()`: a nearby pile the monster wants to walk to.
    pub(crate) fn item_goal(&mut self, id: MonsterId) -> Option<Pos> {
        let m = self.mon(id).cloned()?;
        let d = self.cat.monster(m.kind).clone();
        let mut minr = SEARCH_RADIUS;
        let hero = m.hero_seen_at.unwrap_or(self.w.hero.pos);
        if !m.peaceful && hero.dist(m.pos) < SEARCH_RADIUS {
            minr -= 1;
        }
        if !m.peaceful && d.has(MonFlag::Merc) {
            minr = 1;
        }
        if self.shop_at(m.pos).is_some() && (self.rng().rn2(25) != 0 || m.is_shopkeeper()) {
            return None;
        }
        let mut goal = None;
        let piles: Vec<(Pos, Vec<ObjectId>)> = self.lvl().objects.iter().filter(|(_, v)| !v.is_empty()).map(|(p, v)| (p, v.clone())).collect();
        for (p, pile) in piles {
            let r = p.dist(m.pos);
            if r > minr || self.lvl().terrain(p).is_liquid() {
                continue;
            }
            if d.has(MonFlag::Conceal) && self.can_see(p) {
                continue;
            }
            if self.monster_at(p).is_some_and(|o| o != id && self.mon(o).is_some_and(|om| om.asleep || om.frozen > 0)) {
                continue;
            }
            if p == self.w.hero.pos && self.scared_by_elbereth(id) {
                continue;
            }
            if self.lvl().trap_at(p).is_some_and(|t| t.seen) {
                continue;
            }
            if !self.clear_line(m.pos, p) {
                continue;
            }
            let costly = self.shop_at(p).is_some();
            for o in pile {
                if self.is_kind(o, "ROCK") {
                    continue;
                }
                if costly && !self.obj(o).is_some_and(|x| x.no_charge) {
                    continue;
                }
                let wants = self.mon_would_take_item(id, o) && self.can_carry(id, o) > 0;
                let eats = self.is_kind(o, "CORPSE") && d.has(MonFlag::Carnivore) && d.class == MonsterClass::Worm;
                if (wants || eats) && self.can_touch_safely(id, o) {
                    minr = r;
                    goal = Some(p);
                    break;
                }
            }
        }
        goal
    }
}