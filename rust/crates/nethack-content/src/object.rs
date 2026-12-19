//! Object types (`include/objects.h`, `include/objclass.h`).

use serde::{Deserialize, Serialize};

use crate::c_enum;
use crate::common::{Color, Property};

c_enum! {
    /// Object classes from `include/defsym.h` (`OBJCLASS`).
    pub enum ObjectClass {
        Illobj = "ILLOBJ_CLASS", Weapon = "WEAPON_CLASS", Armor = "ARMOR_CLASS",
        Ring = "RING_CLASS", Amulet = "AMULET_CLASS", Tool = "TOOL_CLASS",
        Food = "FOOD_CLASS", Potion = "POTION_CLASS", Scroll = "SCROLL_CLASS",
        Spbook = "SPBOOK_CLASS", Wand = "WAND_CLASS", Coin = "COIN_CLASS",
        Gem = "GEM_CLASS", Rock = "ROCK_CLASS", Ball = "BALL_CLASS",
        Chain = "CHAIN_CLASS", Venom = "VENOM_CLASS",
    }
}

impl ObjectClass {
    pub fn symbol(self) -> char {
        const SYMS: &str = "])[=\"(%!?+/$*`0_.";
        SYMS.chars().nth(self as usize).unwrap_or('?')
    }

    pub fn from_symbol(c: char) -> Option<ObjectClass> {
        ObjectClass::ALL.iter().copied().find(|k| k.symbol() == c)
    }

    /// C index (`WEAPON_CLASS` is 2).
    pub fn c_index(self) -> i64 {
        self as i64 + 1
    }

    pub fn from_c_index(i: i64) -> Option<ObjectClass> {
        ObjectClass::ALL.get(usize::try_from(i - 1).ok()?).copied()
    }

    pub fn noun(self) -> &'static str {
        match self {
            ObjectClass::Illobj => "strange object",
            ObjectClass::Weapon => "weapon",
            ObjectClass::Armor => "armor",
            ObjectClass::Ring => "ring",
            ObjectClass::Amulet => "amulet",
            ObjectClass::Tool => "tool",
            ObjectClass::Food => "food",
            ObjectClass::Potion => "potion",
            ObjectClass::Scroll => "scroll",
            ObjectClass::Spbook => "spellbook",
            ObjectClass::Wand => "wand",
            ObjectClass::Coin => "coin",
            ObjectClass::Gem => "gem",
            ObjectClass::Rock => "boulder",
            ObjectClass::Ball => "iron ball",
            ObjectClass::Chain => "iron chain",
            ObjectClass::Venom => "splash of venom",
        }
    }
}

c_enum! {
    pub enum Material {
        None = "NO_MATERIAL", Liquid = "LIQUID", Wax = "WAX", Veggy = "VEGGY",
        Flesh = "FLESH", Paper = "PAPER", Cloth = "CLOTH", Leather = "LEATHER",
        Wood = "WOOD", Bone = "BONE", DragonHide = "DRAGON_HIDE", Iron = "IRON",
        Metal = "METAL", Copper = "COPPER", Silver = "SILVER", Gold = "GOLD",
        Platinum = "PLATINUM", Mithril = "MITHRIL", Plastic = "PLASTIC", Glass = "GLASS",
        Gemstone = "GEMSTONE", Mineral = "MINERAL",
    }
}

impl Material {
    pub fn from_c_index(i: i64) -> Option<Material> {
        Material::ALL.get(usize::try_from(i).ok()?).copied()
    }

    pub fn is_metallic(self) -> bool {
        matches!(
            self,
            Material::Iron
                | Material::Metal
                | Material::Copper
                | Material::Silver
                | Material::Gold
                | Material::Platinum
                | Material::Mithril
        )
    }

    pub fn rusts(self) -> bool {
        self == Material::Iron
    }
}

c_enum! {
    pub enum ArmorCategory {
        Suit = "ARM_SUIT", Shield = "ARM_SHIELD", Helm = "ARM_HELM", Gloves = "ARM_GLOVES",
        Boots = "ARM_BOOTS", Cloak = "ARM_CLOAK", Shirt = "ARM_SHIRT",
    }
}

/// How a wand or spell is aimed (`oc_dir` for those classes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ZapStyle {
    NoDirection,
    Immediate,
    Ray,
}

/// One entry of `objects[]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObjectDef {
    /// C enum name (`LONG_SWORD`, `POT_HEALING`).
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Unidentified appearance; shuffled per game for some classes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub class: ObjectClass,
    /// `oc_name_known`: needs no identification.
    pub pre_known: bool,
    pub mergeable: bool,
    pub uses_known: bool,
    pub container: bool,
    pub magic: bool,
    pub charged: bool,
    pub unique: bool,
    pub no_wish: bool,
    /// Two-handed weapon or bulky armor.
    pub big: bool,
    pub tough: bool,
    /// Raw `oc_dir`: strike-mode mask for weapons, zap style for wands/spells.
    pub dir: i32,
    /// Weapon or tool skill (`P_*`), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill: Option<String>,
    /// Ammunition or missile for the skill's launcher (negative `oc_skill`).
    pub ammo: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub armor: Option<ArmorCategory>,
    pub material: Material,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub property: Option<Property>,
    pub probability: i32,
    pub delay: i32,
    pub weight: i32,
    pub cost: i32,
    pub small_damage: i32,
    pub large_damage: i32,
    /// Weapon to-hit bonus or armor AC.
    pub oc1: i32,
    /// Armor magic cancellation or spell level.
    pub oc2: i32,
    pub nutrition: i32,
    pub color: Color,
}

impl ObjectDef {
    pub fn display_name(&self) -> &str {
        self.name.as_deref().or(self.description.as_deref()).unwrap_or("strange object")
    }

    pub fn zap_style(&self) -> Option<ZapStyle> {
        if !matches!(self.class, ObjectClass::Wand | ObjectClass::Spbook) {
            return None;
        }
        match self.dir {
            1 => Some(ZapStyle::NoDirection),
            2 => Some(ZapStyle::Immediate),
            3 => Some(ZapStyle::Ray),
            _ => None,
        }
    }

    pub fn armor_class(&self) -> i32 {
        if self.class == ObjectClass::Armor {
            self.oc1
        } else {
            0
        }
    }

    pub fn spell_level(&self) -> i32 {
        self.oc2
    }

    pub fn is_generic(&self) -> bool {
        self.id.starts_with("GENERIC_") || self.id == "STRANGE_OBJECT"
    }

    /// `is_ammo()`: fired from a bow, sling, or crossbow.
    pub fn is_ammo(&self) -> bool {
        self.ammo && matches!(self.skill.as_deref(), Some("P_BOW" | "P_SLING" | "P_CROSSBOW"))
    }

    /// `is_missile()`: darts, shuriken, and boomerangs, thrown by hand.
    pub fn is_missile(&self) -> bool {
        self.ammo && matches!(self.skill.as_deref(), Some("P_DART" | "P_SHURIKEN" | "P_BOOMERANG"))
    }

    /// `is_poisonable()` for weapons: ammunition, darts, and shuriken can
    /// be coated with poison.
    pub fn is_poisonable(&self) -> bool {
        self.class == ObjectClass::Weapon && self.ammo && matches!(self.skill.as_deref(), Some("P_BOW" | "P_SLING" | "P_CROSSBOW" | "P_DART" | "P_SHURIKEN"))
    }
}
