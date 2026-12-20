//! Random object creation (`src/mkobj.c`).

use nethack_content::{ObjectClass, ObjectKind, ZapStyle};

use crate::entity::{Buc, Object};
use crate::game::Game;
use crate::geom::Pos;
use crate::ids::ObjectId;

/// `mkobjprobs[]`: class chances for a random object.
const CLASS_PROBS: [(ObjectClass, i32); 11] = [
    (ObjectClass::Weapon, 10),
    (ObjectClass::Armor, 10),
    (ObjectClass::Food, 20),
    (ObjectClass::Tool, 8),
    (ObjectClass::Gem, 8),
    (ObjectClass::Potion, 16),
    (ObjectClass::Scroll, 16),
    (ObjectClass::Spbook, 4),
    (ObjectClass::Wand, 4),
    (ObjectClass::Ring, 3),
    (ObjectClass::Amulet, 1),
];

/// Box contents (`boxprobs[]`).
const BOX_PROBS: [(ObjectClass, i32); 7] = [
    (ObjectClass::Gem, 18),
    (ObjectClass::Food, 15),
    (ObjectClass::Potion, 18),
    (ObjectClass::Scroll, 18),
    (ObjectClass::Spbook, 12),
    (ObjectClass::Coin, 7),
    (ObjectClass::Wand, 6),
];

const CURSED_ARMOR: &[&str] = &[
    "FUMBLE_BOOTS",
    "LEVITATION_BOOTS",
    "HELM_OF_OPPOSITE_ALIGNMENT",
    "GAUNTLETS_OF_FUMBLING",
    "DUNCE_CAP",
];

const CURSED_RINGS: &[&str] = &["RIN_TELEPORTATION", "RIN_POLYMORPH", "RIN_AGGRAVATE_MONSTER", "RIN_HUNGER"];

impl Game {
    pub(crate) fn random_class(&mut self) -> ObjectClass {
        let mut r = self.rng().rn2(100);
        for (c, p) in CLASS_PROBS {
            if r < p {
                return c;
            }
            r -= p;
        }
        ObjectClass::Food
    }

    /// A random type within a class, weighted by `oc_prob`.
    pub(crate) fn random_object_of_class(&mut self, class: ObjectClass) -> Option<ObjectKind> {
        let kinds: Vec<(ObjectKind, i32)> =
            self.cat.objects_of_class(class).map(|k| (k, self.cat.object(k).probability.max(0))).collect();
        let total: i32 = kinds.iter().map(|k| k.1).sum();
        if total <= 0 {
            return kinds.first().map(|k| k.0);
        }
        let mut r = self.rng().rn2(total);
        for (k, p) in kinds {
            if r < p {
                return Some(k);
            }
            r -= p;
        }
        None
    }

    fn bless_or_curse(&mut self, id: ObjectId, chance: i32) {
        if self.rng().rn2(chance) == 0 {
            let curse = self.rng().rn2(2) == 0;
            if let Some(o) = self.obj_mut(id) {
                o.buc = if curse { Buc::Cursed } else { Buc::Blessed };
            }
        }
    }

    /// `mksobj()`: create an object of a type, initialized as random
    /// generation would when `init` is true.
    pub(crate) fn make_object(&mut self, kind: ObjectKind, init: bool) -> ObjectId {
        let def = self.cat.object(kind).clone();
        let id = self.new_object(Object::new(kind));
        if def.id == "AMULET_OF_YENDOR" {
            self.w.flags.made_amulet = true;
        }
        let fuel = match def.id.as_str() {
            "WAX_CANDLE" | "TALLOW_CANDLE" => 20 * def.cost,
            "OIL_LAMP" | "BRASS_LANTERN" => self.rng().rn1(500, 1000),
            "POT_OIL" => crate::light::MAX_OIL_IN_FLASK,
            _ => 0,
        };
        self.obj_mut(id).expect("obj").fuel = fuel;
        if !init {
            return id;
        }
        let hero_level = self.w.hero.xlevel;
        match def.class {
            ObjectClass::Weapon => {
                if def.mergeable && (def.ammo || def.skill.as_deref().is_some_and(|s| s.contains("DART") || s.contains("SHURIKEN"))) {
                    let q = self.rng().rn1(6, 6);
                    self.obj_mut(id).expect("obj").quantity = q;
                }
                if self.rng().rn2(11) == 0 {
                    let spe = self.rng().rne(3, hero_level);
                    let blessed = self.rng().rn2(2) == 0;
                    let o = self.obj_mut(id).expect("obj");
                    o.spe = spe;
                    o.buc = if blessed { Buc::Blessed } else { Buc::Uncursed };
                } else if self.rng().rn2(10) == 0 {
                    let spe = -self.rng().rne(3, hero_level);
                    let o = self.obj_mut(id).expect("obj");
                    o.buc = Buc::Cursed;
                    o.spe = spe;
                } else {
                    self.bless_or_curse(id, 10);
                }
                if def.is_poisonable() && self.rng().rn2(100) == 0 {
                    self.obj_mut(id).expect("obj").poisoned = true;
                }
            }
            ObjectClass::Armor => {
                if self.rng().rn2(10) != 0 && CURSED_ARMOR.contains(&def.id.as_str()) {
                    let spe = -self.rng().rne(3, hero_level);
                    let o = self.obj_mut(id).expect("obj");
                    o.buc = Buc::Cursed;
                    o.spe = spe;
                } else if self.rng().rn2(10) == 0 {
                    let blessed = self.rng().rn2(2) == 0;
                    let spe = self.rng().rne(3, hero_level);
                    let o = self.obj_mut(id).expect("obj");
                    o.buc = if blessed { Buc::Blessed } else { Buc::Uncursed };
                    o.spe = spe;
                } else if self.rng().rn2(10) == 0 {
                    let spe = -self.rng().rne(3, hero_level);
                    let o = self.obj_mut(id).expect("obj");
                    o.buc = Buc::Cursed;
                    o.spe = spe;
                } else {
                    self.bless_or_curse(id, 10);
                }
            }
            ObjectClass::Food => {
                if def.id == "CORPSE" || def.id == "EGG" {
                    let m = self.random_monster_kind(false);
                    self.obj_mut(id).expect("obj").corpse_of = m;
                }
                if def.id == "TIN" {
                    self.init_tin(id);
                    self.bless_or_curse(id, 10);
                }
                if def.id == "KELP_FROND" {
                    let q = self.rng().rnd(2);
                    self.obj_mut(id).expect("obj").quantity = q;
                } else if !matches!(def.id.as_str(), "CORPSE" | "MEAT_RING") && !def.id.starts_with("GLOB_OF_") && self.rng().rn2(6) == 0 {
                    self.obj_mut(id).expect("obj").quantity = 2;
                }
            }
            ObjectClass::Gem => {
                if def.id == "ROCK" {
                    let q = self.rng().rn1(6, 6);
                    self.obj_mut(id).expect("obj").quantity = q;
                } else if def.id == "LOADSTONE" {
                    self.obj_mut(id).expect("obj").buc = Buc::Cursed;
                } else if self.rng().rn2(6) == 0 && def.id != "LUCKSTONE" && def.id != "TOUCHSTONE" {
                    self.obj_mut(id).expect("obj").quantity = 2;
                }
            }
            ObjectClass::Tool => {
                match def.id.as_str() {
                    "WAX_CANDLE" | "TALLOW_CANDLE" => {
                        let q = 1 + if self.rng().rn2(2) == 0 { self.rng().rn2(7) } else { 0 };
                        self.obj_mut(id).expect("obj").quantity = q;
                        self.bless_or_curse(id, 5);
                    }
                    "MAGIC_MARKER" | "TINNING_KIT" | "EXPENSIVE_CAMERA" => {
                        let s = self.rng().rn1(70, 30);
                        self.obj_mut(id).expect("obj").spe = s;
                    }
                    "CAN_OF_GREASE" => {
                        let s = self.rng().rn1(21, 5);
                        self.obj_mut(id).expect("obj").spe = s;
                        self.bless_or_curse(id, 10);
                    }
                    "CRYSTAL_BALL" => {
                        let s = self.rng().rn1(5, 3);
                        self.obj_mut(id).expect("obj").spe = s;
                        self.bless_or_curse(id, 2);
                    }
                    "HORN_OF_PLENTY" | "BAG_OF_TRICKS" => {
                        let s = self.rng().rn1(18, 3);
                        self.obj_mut(id).expect("obj").spe = s;
                    }
                    "BELL_OF_OPENING" => self.obj_mut(id).expect("obj").spe = 3,
                    "MAGIC_LAMP" => {
                        self.obj_mut(id).expect("obj").spe = 1;
                        self.bless_or_curse(id, 2);
                    }
                    "CHEST" | "LARGE_BOX" | "ICE_BOX" | "SACK" | "OILSKIN_SACK" | "BAG_OF_HOLDING" => {
                        if def.id == "CHEST" || def.id == "LARGE_BOX" {
                            let locked = self.rng().rn2(5) != 0;
                            self.obj_mut(id).expect("obj").locked = locked;
                        }
                        self.fill_container(id);
                    }
                    "FIGURINE" => {
                        let m = self.random_monster_kind(false);
                        self.obj_mut(id).expect("obj").corpse_of = m;
                        self.bless_or_curse(id, 4);
                    }
                    _ if def.charged => {
                        let s = self.rng().rn1(5, 4);
                        self.obj_mut(id).expect("obj").spe = s;
                    }
                    _ => {}
                }
            }
            ObjectClass::Amulet => {
                if matches!(def.id.as_str(), "AMULET_OF_STRANGULATION" | "AMULET_OF_CHANGE" | "AMULET_OF_RESTFUL_SLEEP")
                    && self.rng().rn2(10) != 0
                {
                    self.obj_mut(id).expect("obj").buc = Buc::Cursed;
                } else {
                    self.bless_or_curse(id, 10);
                }
            }
            ObjectClass::Potion | ObjectClass::Scroll => self.bless_or_curse(id, 4),
            ObjectClass::Spbook => self.bless_or_curse(id, 17),
            ObjectClass::Wand => {
                let s = if def.id == "WAN_WISHING" {
                    1
                } else if def.id == "WAN_STASIS" {
                    self.rng().rn1(4, 3)
                } else if def.zap_style() == Some(ZapStyle::NoDirection) {
                    self.rng().rn1(5, 11)
                } else {
                    self.rng().rn1(5, 4)
                };
                self.obj_mut(id).expect("obj").spe = s;
                self.bless_or_curse(id, 17);
            }
            ObjectClass::Ring => {
                if def.charged {
                    self.bless_or_curse(id, 3);
                    let mut spe = self.rng().rne(3, hero_level);
                    let cursed = self.obj(id).is_some_and(|o| o.buc == Buc::Cursed);
                    if self.rng().rn2(10) == 0 || cursed {
                        spe = -spe;
                    }
                    let o = self.obj_mut(id).expect("obj");
                    o.spe = spe;
                    if spe < 0 && o.buc != Buc::Cursed && o.buc != Buc::Blessed {
                        o.buc = Buc::Cursed;
                    }
                } else if CURSED_RINGS.contains(&def.id.as_str()) && self.rng().rn2(10) != 0 {
                    self.obj_mut(id).expect("obj").buc = Buc::Cursed;
                } else {
                    self.bless_or_curse(id, 3);
                }
            }
            ObjectClass::Rock if def.id == "STATUE" => {
                let m = self.random_monster_kind(false);
                self.obj_mut(id).expect("obj").corpse_of = m;
            }
            _ => {}
        }
        id
    }

    /// `mkbox_cnts()`.
    fn fill_container(&mut self, id: ObjectId) {
        let Some(def) = self.otyp(id).map(|k| self.cat.object(k).id.clone()) else { return };
        let n = match def.as_str() {
            "ICE_BOX" => 20,
            "CHEST" => 5,
            "LARGE_BOX" => 3,
            "SACK" | "OILSKIN_SACK" => 1,
            "BAG_OF_HOLDING" => 1,
            _ => 0,
        };
        let count = self.rng().rn2(n + 1);
        for _ in 0..count {
            let inner = if def == "ICE_BOX" {
                let k = self.kind_of("CORPSE");
                let o = self.make_object(k, true);
                o
            } else {
                let mut r = self.rng().rn2(94);
                let mut class = ObjectClass::Gem;
                for (c, p) in BOX_PROBS {
                    if r < p {
                        class = c;
                        break;
                    }
                    r -= p;
                }
                if class == ObjectClass::Coin {
                    let amount = self.random_gold_amount();
                    let k = self.kind_of("GOLD_PIECE");
                    let o = self.make_object(k, false);
                    self.obj_mut(o).expect("obj").quantity = amount;
                    o
                } else {
                    let Some(k) = self.random_object_of_class(class) else { continue };
                    if self.cat.object(k).id == "BAG_OF_HOLDING" {
                        continue;
                    }
                    self.make_object(k, true)
                }
            };
            self.put_in_container(inner, id);
        }
    }

    /// `mkobj(RANDOM_CLASS)`.
    pub(crate) fn make_random_object(&mut self, class: Option<ObjectClass>) -> Option<ObjectId> {
        let class = class.unwrap_or_else(|| self.random_class());
        let k = self.random_object_of_class(class)?;
        let def = self.cat.object(k);
        if def.unique || def.id == "AMULET_OF_YENDOR" {
            return None;
        }
        Some(self.make_object(k, true))
    }

    pub(crate) fn random_gold_amount(&mut self) -> i32 {
        let d = self.difficulty();
        1 + self.rng().rnd(d + 2) * self.rng().rnd(30)
    }

    pub(crate) fn make_gold_at(&mut self, pos: Pos, amount: i32) {
        let k = self.kind_of("GOLD_PIECE");
        let o = self.make_object(k, false);
        self.obj_mut(o).expect("obj").quantity = amount.max(1);
        self.place_here(o, pos);
    }

    /// A corpse of `kind` at `pos` (`make_corpse()`).
    pub(crate) fn make_corpse(&mut self, kind: nethack_content::MonsterKind, pos: Pos) -> ObjectId {
        let k = self.kind_of("CORPSE");
        let o = self.make_object(k, false);
        self.obj_mut(o).expect("obj").corpse_of = Some(kind);
        self.place_here(o, pos);
        o
    }
}
