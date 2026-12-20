//! What fire, cold, lightning, and water do to carried things
//! (`destroy_items()` in `src/zap.c`; `water_damage()` and `erode_obj()`
//! in `src/trap.c`).

use nethack_content::{Attribute, ObjectClass, Property};

use crate::entity::{Buc, ObjLoc};
use crate::game::Game;
use crate::ids::{MonsterId, ObjectId};
use crate::naming::{an, capitalize, plural, possessive};

/// The kinds of damage that destroy items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Element {
    Fire,
    Cold,
    Elec,
}

/// `DMG_DESTROY_SCALE`, `MAX_ITEMS_DESTROYED`.
const DESTROY_SCALE: i32 = 5;
const MAX_DESTROYED: usize = 20;

/// What water did to an object (`ER_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Soaked {
    Nothing,
    Damaged,
    Destroyed,
}

impl Game {
    /// `destroyable()`.
    fn destroyable(&self, id: ObjectId, el: Element) -> bool {
        let Some(o) = self.obj(id) else { return false };
        if o.artifact.is_some() {
            return false;
        }
        let def = self.cat.object(o.kind);
        match el {
            Element::Fire => !matches!(def.id.as_str(), "SCR_FIRE" | "SPE_FIREBALL") && matches!(def.class, ObjectClass::Potion | ObjectClass::Scroll | ObjectClass::Spbook),
            Element::Cold => def.class == ObjectClass::Potion && def.id != "POT_OIL",
            Element::Elec => matches!(def.class, ObjectClass::Ring | ObjectClass::Wand) && !matches!(def.id.as_str(), "RIN_SHOCK_RESISTANCE" | "WAN_LIGHTNING"),
        }
    }

    /// `u_adtyp_resistance_obj()`: a worn source of the resistance shields
    /// the pack 99% of the time; a dwarvish cloak 90% against heat and cold.
    fn pack_shielded(&mut self, el: Element) -> bool {
        let prop = match el {
            Element::Fire => Property::FireRes,
            Element::Cold => Property::ColdRes,
            Element::Elec => Property::ShockRes,
        };
        let eq = &self.w.hero.equipment;
        let worn = eq.worn().into_iter().chain(eq.weapon).any(|o| self.obj(o).is_some_and(|x| self.cat.object(x.kind).property == Some(prop)));
        let prob = if worn {
            99
        } else if el != Element::Elec && eq.cloak.is_some_and(|c| self.is_kind(c, "DWARVISH_CLOAK")) {
            90
        } else {
            0
        };
        prob > 0 && self.rng().rn2(100) < prob
    }

    /// `destroy_items()`: fire, cold, or lightning of `dmg_in` points may
    /// destroy some of the hero's (`who` = `None`) or a monster's items.
    /// Returns the extra damage a monster takes from them; the hero's is
    /// applied here.
    pub(crate) fn destroy_items(&mut self, who: Option<MonsterId>, el: Element, dmg_in: i32) -> i32 {
        let mut limit = dmg_in / DESTROY_SCALE;
        if dmg_in % DESTROY_SCALE > self.rng().rn2(DESTROY_SCALE) {
            limit += 1;
        }
        let limit = (limit.max(0) as usize).min(MAX_DESTROYED);
        if limit == 0 {
            return 0;
        }
        let items = match who {
            None => self.w.hero.inventory.clone(),
            Some(m) => self.mon(m).map(|x| x.inventory.clone()).unwrap_or_default(),
        };
        let mut chosen: Vec<ObjectId> = Vec::new();
        let mut eligible = 0;
        for o in items {
            if !self.destroyable(o, el) {
                continue;
            }
            let i = if eligible < limit { eligible } else { self.rng().rn2(eligible as i32) as usize };
            eligible += 1;
            if i < limit {
                if i < chosen.len() {
                    chosen[i] = o;
                } else {
                    chosen.push(o);
                }
            }
        }
        let mut dmg = 0;
        for o in chosen {
            if self.obj(o).is_some() {
                dmg += self.destroy_one(who, o, el);
            }
            if self.is_over() {
                break;
            }
        }
        dmg
    }

    /// `maybe_destroy_item()`.
    fn destroy_one(&mut self, who: Option<MonsterId>, id: ObjectId, el: Element) -> i32 {
        let hero = who.is_none();
        if hero && self.pack_shielded(el) {
            return 0;
        }
        let Some(o) = self.obj(id).cloned() else { return 0 };
        let def = self.cat.object(o.kind).clone();
        let resists = |g: &Game, p: Property, r: nethack_content::Resist| match who {
            None => g.hero_has(p),
            Some(m) => g.mon(m).is_some_and(|x| g.cat.monster(x.kind).resists(r)),
        };
        let vis = who.is_some_and(|m| self.can_see_monster(m));
        let (verb, verbs, how, dmg, xresist) = match el {
            Element::Cold => ("freezes and shatters", "freeze and shatter", "shattered potion", self.rng().rnd(4), false),
            Element::Fire => {
                if def.id == "SPE_BOOK_OF_THE_DEAD" {
                    if if hero { !self.blind() } else { vis } {
                        self.msg(format!("{} glows a strange dark red, but remains intact.", capitalize(&self.the_obj(id))));
                    }
                    return 0;
                }
                let xr = def.class != ObjectClass::Potion && resists(self, Property::FireRes, nethack_content::Resist::Fire);
                match def.class {
                    ObjectClass::Potion if def.id == "POT_OIL" => ("ignites and explodes", "ignite and explode", "exploding potion", self.rng().rnd(6), xr),
                    ObjectClass::Potion => ("boils and explodes", "boil and explode", "boiling potion", self.rng().rnd(6), xr),
                    ObjectClass::Scroll => ("catches fire and burns", "catch fire and burn", "burning scroll", 1, xr),
                    _ => ("catches fire and burns", "catch fire and burn", "burning book", 1, xr),
                }
            }
            Element::Elec => {
                let xr = def.class != ObjectClass::Ring && resists(self, Property::ShockRes, nethack_content::Resist::Elec);
                if def.class == ObjectClass::Ring {
                    let worn = hero && (self.w.hero.equipment.left_ring == Some(id) || self.w.hero.equipment.right_ring == Some(id));
                    let cloth_gloves = self.w.hero.equipment.gloves.is_some_and(|g| self.obj(g).is_some_and(|x| !self.cat.object(x.kind).material.is_metallic()));
                    if worn && cloth_gloves {
                        return 0;
                    }
                    if def.charged && self.rng().rn2(3) != 0 {
                        if hero {
                            self.recharge(id, Buc::Uncursed);
                        }
                        return 0;
                    }
                    ("turns to dust and vanishes", "turn to dust and vanish", "", 0, xr)
                } else {
                    ("breaks apart and explodes", "break apart and explode", "exploding wand", self.rng().rnd(10), xr)
                }
            }
        };
        let quan = o.quantity;
        let cnt = (0..quan).filter(|_| self.rng().rn2(3) == 0).count() as i32;
        if cnt == 0 {
            return 0;
        }
        if hero || vis {
            let mult = match (cnt, quan) {
                (1, 1) => "",
                (1, _) => "One of ",
                (c, q) if c < q => "Some of ",
                (_, 2) => "Both of ",
                _ => "All of ",
            };
            let owner = match who {
                None => "your".to_string(),
                Some(m) => possessive(&self.mon_nam(m)),
            };
            let name = if quan > 1 { plural(&self.xname(id)) } else { self.xname(id) };
            let text = format!("{mult}{owner} {name} {}!", if cnt > 1 { verbs } else { verb });
            self.msg(capitalize(&text));
        }
        if hero {
            if def.class == ObjectClass::Potion && el != Element::Cold {
                self.potion_vapors(&def.id);
            }
            self.w.hero.equipment.unequip(id);
        }
        for _ in 0..cnt {
            if self.obj(id).is_none() {
                break;
            }
            match who {
                None => self.use_up(id),
                Some(_) => {
                    if self.obj(id).is_some_and(|x| x.quantity > 1) {
                        if let Some(x) = self.obj_mut(id) {
                            x.quantity -= 1;
                        }
                    } else {
                        self.destroy_object(id);
                    }
                }
            }
        }
        if dmg == 0 {
            return 0;
        }
        if !hero {
            return if xresist { 0 } else { dmg };
        }
        if xresist {
            self.msg("You aren't hurt!");
        } else {
            let killer = if cnt == 1 { an(how) } else { plural(how) };
            self.hurt_hero(dmg, &killer);
            self.exercise(Attribute::Str, false);
        }
        dmg
    }

    /// `erode_obj()` for rust: iron that isn't rustproof rusts a level.
    /// Returns whether it changed.
    pub(crate) fn rust_object(&mut self, id: ObjectId) -> bool {
        let Some(o) = self.obj(id).cloned() else { return false };
        let def = self.cat.object(o.kind).clone();
        if !def.material.rusts() {
            return false;
        }
        let carried = o.loc == ObjLoc::Hero;
        let name = self.your_obj(id);
        if o.erode_proof || (o.buc == Buc::Blessed && self.w.rng.rnl(4, self.luck()) == 0) {
            if carried {
                self.msg(format!("Somehow, {name} is not affected."));
            }
            return false;
        }
        if o.eroded < 3 {
            let degree = ["", "further ", "completely "][o.eroded as usize];
            if carried {
                let s = if o.quantity > 1 { "" } else { "s" };
                self.msg(format!("{} rust{s}{}{}.", capitalize(&name), if degree.is_empty() { "" } else { " " }, degree.trim_end()));
            }
            if let Some(x) = self.obj_mut(id) {
                x.eroded += 1;
            }
            true
        } else {
            if carried {
                self.msg(format!("{} looks completely rusted.", capitalize(&name)));
            }
            false
        }
    }

    /// `water_damage()`: scrolls and books fade, potions dilute, iron
    /// rusts. Unless `force`, luck may spare the object.
    pub(crate) fn water_damage(&mut self, id: ObjectId, force: bool) -> Soaked {
        let Some(o) = self.obj(id).cloned() else { return Soaked::Nothing };
        let def = self.cat.object(o.kind).clone();
        let carried = o.loc == ObjLoc::Hero;
        let name = self.your_obj(id);
        if o.lit && self.burns_fuel(id) && !self.is_kind(id, "BRASS_LANTERN") {
            if carried {
                self.msg(format!("{} goes out.", capitalize(&name)));
            }
            if let Some(x) = self.obj_mut(id) {
                x.lit = false;
            }
            self.update_vision();
            return Soaked::Damaged;
        }
        if def.container {
            let waterproof = matches!(def.id.as_str(), "OILSKIN_SACK" | "ICE_BOX" | "CHEST" | "LARGE_BOX");
            if !waterproof || (o.buc == Buc::Cursed && self.rng().rn2(3) == 0) {
                if carried {
                    self.msg(format!("Some water gets into {name}!"));
                }
                for c in o.contents.clone() {
                    self.water_damage(c, false);
                }
            } else if carried && !self.blind() {
                self.msg(format!("The water cannot get into {name}."));
            }
            return Soaked::Damaged;
        }
        if !force && self.luck() + 5 > self.rng().rn2(20) {
            return Soaked::Nothing;
        }
        let fade = |g: &mut Game, blank: &str| {
            if carried {
                g.msg(format!("{} fade{}.", capitalize(&name), if o.quantity > 1 { "" } else { "s" }));
            }
            let k = g.kind_of(blank);
            let left = if o.studied > 0 { g.rng().rn2(o.studied) } else { 0 };
            if let Some(x) = g.obj_mut(id) {
                x.kind = k;
                x.desc_known = false;
                x.spe = 0;
                x.studied = left;
            }
        };
        match def.class {
            ObjectClass::Scroll => {
                if matches!(def.id.as_str(), "SCR_BLANK_PAPER" | "SCR_MAIL") {
                    return Soaked::Nothing;
                }
                fade(self, "SCR_BLANK_PAPER");
                Soaked::Damaged
            }
            ObjectClass::Spbook => match def.id.as_str() {
                "SPE_BOOK_OF_THE_DEAD" => {
                    if self.can_see(self.object_spot(id)) {
                        self.msg(format!("Steam rises from {}.", self.the_obj(id)));
                    }
                    Soaked::Nothing
                }
                "SPE_BLANK_PAPER" => Soaked::Nothing,
                _ => {
                    fade(self, "SPE_BLANK_PAPER");
                    Soaked::Damaged
                }
            },
            ObjectClass::Potion => {
                if def.id == "POT_ACID" {
                    if carried {
                        self.msg(format!("{} explodes!", capitalize(&name)));
                        let d = self.rng().rnd(10);
                        self.hurt_hero(d, "elementary chemistry");
                    }
                    self.use_up(id);
                    return Soaked::Destroyed;
                }
                if o.diluted {
                    if carried {
                        self.msg(format!("{} dilute{} further.", capitalize(&name), if o.quantity > 1 { "" } else { "s" }));
                    }
                    let w = self.kind_of("POT_WATER");
                    if let Some(x) = self.obj_mut(id) {
                        x.kind = w;
                        x.desc_known = false;
                        x.buc = Buc::Uncursed;
                        x.diluted = false;
                    }
                    return Soaked::Damaged;
                }
                if def.id != "POT_WATER" {
                    if carried {
                        self.msg(format!("{} dilute{}.", capitalize(&name), if o.quantity > 1 { "" } else { "s" }));
                    }
                    if let Some(x) = self.obj_mut(id) {
                        x.diluted = true;
                    }
                    return Soaked::Damaged;
                }
                Soaked::Nothing
            }
            _ => {
                if self.rust_object(id) {
                    Soaked::Damaged
                } else {
                    Soaked::Nothing
                }
            }
        }
    }

    /// The map square an object is on or carried at.
    pub(crate) fn object_spot(&self, id: ObjectId) -> crate::geom::Pos {
        match self.obj(id).map(|o| o.loc) {
            Some(ObjLoc::Floor { pos, .. } | ObjLoc::Buried { pos, .. }) => pos,
            Some(ObjLoc::Monster(m)) => self.mon(m).map_or(self.w.hero.pos, |x| x.pos),
            _ => self.w.hero.pos,
        }
    }
}
