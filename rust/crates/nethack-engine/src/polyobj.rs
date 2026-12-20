//! Polymorphing objects (`poly_obj()`, `obj_resists()`, `obj_shudders()`,
//! `do_osshock()`, `create_polymon()`, and `polyuse()` in `src/zap.c`):
//! wands and spells of polymorph on piles, and dipping into a potion of
//! polymorph.

use nethack_content::{ArmorCategory, Material, ObjectClass, ObjectKind};

use crate::entity::Buc;
use crate::gen::MakeOpts;
use crate::geom::Pos;
use crate::ids::ObjectId;
use crate::game::Game;
use crate::naming::an;

impl Game {
    /// `obj_resists()`: the invocation items and Riders' corpses always do;
    /// others by the given percent chances.
    pub(crate) fn obj_resists(&mut self, id: ObjectId, ordinary: i32, artifact: i32) -> bool {
        let Some(o) = self.obj(id).cloned() else { return true };
        let def = self.cat.object(o.kind);
        let rider = def.id == "CORPSE" && o.corpse_of.is_some_and(|k| self.is_rider(k));
        if matches!(def.id.as_str(), "AMULET_OF_YENDOR" | "SPE_BOOK_OF_THE_DEAD" | "CANDELABRUM_OF_INVOCATION" | "BELL_OF_OPENING") || rider {
            return true;
        }
        let chance = self.rng().rn2(100);
        chance < if o.artifact.is_some() { artifact } else { ordinary }
    }

    /// `obj_unpolyable()`.
    pub(crate) fn obj_unpolyable(&mut self, id: ObjectId) -> bool {
        let kind = self.kind_id(id);
        let ball = self.w.hero.punished.as_ref().is_some_and(|p| p.ball == id);
        matches!(kind.as_str(), "WAN_POLYMORPH" | "SPE_POLYMORPH" | "POT_POLYMORPH" | "AMULET_OF_UNCHANGING") || ball || self.obj_resists(id, 5, 95)
    }

    /// `obj_shudders()`: polymorphing may destroy instead.
    fn obj_shudders(&mut self, id: ObjectId) -> bool {
        let Some(o) = self.obj(id).cloned() else { return false };
        let mut odds = if self.cat.object(o.kind).class == ObjectClass::Wand || o.buc == Buc::Cursed {
            3
        } else if o.buc == Buc::Blessed {
            12
        } else {
            8
        };
        if o.quantity > 4 {
            odds /= 2;
        }
        self.rng().rn2(odds) == 0
    }

    /// `poly_obj(obj, STRANGE_OBJECT)`: turn the object into another of its
    /// class, keeping it where it is. Returns whether its type changed.
    pub(crate) fn poly_obj(&mut self, id: ObjectId) -> bool {
        let Some(old) = self.obj(id).cloned() else { return false };
        let shop_goods = self.sale_price(id).is_some() || old.unpaid;
        let goods_spot = self.object_spot(id);
        let odef = self.cat.object(old.kind).clone();
        let mut kind = old.kind;
        for _ in 0..3 {
            match self.random_object_of_class(odef.class) {
                Some(k) => kind = k,
                None => break,
            }
            if self.cat.object(kind).magic == odef.magic {
                break;
            }
        }
        let fresh_id = self.make_object(kind, false);
        let mut new = self.obj(fresh_id).cloned().expect("new object");
        self.destroy_object(fresh_id);
        let ndef = self.cat.object(kind).clone();
        new.loc = old.loc;
        new.inv_letter = old.inv_letter;
        new.quantity = old.quantity;
        new.no_charge = old.no_charge;
        new.unpaid = false;
        new.age = old.age;
        if matches!(ndef.class, ObjectClass::Wand | ObjectClass::Weapon | ObjectClass::Armor) {
            new.spe = old.spe;
        }
        new.recharged = old.recharged;
        new.buc = old.buc;
        if matches!(ndef.class, ObjectClass::Weapon | ObjectClass::Armor | ObjectClass::Tool | ObjectClass::Ball | ObjectClass::Chain) {
            new.eroded = old.eroded;
            new.erode_proof = old.erode_proof;
        }
        new.poisoned = old.poisoned && ndef.class == ObjectClass::Weapon;
        new.desc_known = !self.blind() || old.desc_known;
        if odef.id == "CORPSE" && old.corpse_of.is_some_and(|k| self.cat.monster(k).id == "CROCODILE") {
            kind = self.kind_of("LOW_BOOTS");
            new.spe = 0;
            new.eroded = 0;
            new.erode_proof = true;
            new.quantity = 1;
            if new.buc == Buc::Cursed {
                new.buc = Buc::Uncursed;
            }
        }
        new.contents.clear();
        if new.quantity > 1 && (!self.cat.object(kind).mergeable || new.quantity > self.rng().rn2(1000)) {
            new.quantity = 1;
        }
        match self.cat.object(kind).class {
            ObjectClass::Tool => {
                if self.cat.object(kind).id == "MAGIC_LAMP" {
                    kind = self.kind_of("OIL_LAMP");
                    new.fuel = 1500;
                } else if self.cat.object(kind).id == "MAGIC_MARKER" {
                    new.recharged = 1;
                }
            }
            ObjectClass::Wand => {
                while matches!(self.cat.object(kind).id.as_str(), "WAN_WISHING" | "WAN_POLYMORPH") {
                    kind = self.rnd_class("WAN_LIGHT", "WAN_LIGHTNING").unwrap_or(kind);
                }
                if (new.recharged as i32) < self.rng().rn2(7) {
                    new.recharged += 1;
                }
            }
            ObjectClass::Potion => {
                while self.cat.object(kind).id == "POT_POLYMORPH" {
                    kind = self.rnd_class("POT_GAIN_ABILITY", "POT_WATER").unwrap_or(kind);
                }
            }
            ObjectClass::Spbook => {
                let first = self.cat.object_kinds().find(|k| self.cat.object(*k).class == ObjectClass::Spbook).map(|k| self.cat.object(k).id.clone());
                while self.cat.object(kind).id == "SPE_POLYMORPH" {
                    kind = first.as_deref().and_then(|f| self.rnd_class(f, "SPE_BLANK_PAPER")).unwrap_or(kind);
                }
                new.studied = old.studied;
                if !matches!(self.cat.object(kind).id.as_str(), "SPE_BLANK_PAPER" | "SPE_NOVEL") {
                    new.studied = old.studied + 1;
                    if new.studied > crate::entity::object::MAX_SPELL_STUDY {
                        kind = self.kind_of("SPE_BLANK_PAPER");
                        new.studied = self.rng().rn2(new.studied);
                    }
                }
            }
            ObjectClass::Gem => {
                let n = self.rng().rnd(4);
                if new.quantity > n && odef.material == Material::Mineral && self.cat.object(kind).material != Material::Mineral {
                    kind = self.kind_of("ROCK");
                    new.quantity /= 2;
                }
            }
            _ => {}
        }
        new.kind = kind;
        let changed = kind != old.kind;
        for c in old.contents {
            self.destroy_object(c);
        }
        if let Some(slot) = self.obj_mut(id) {
            *slot = new;
        }
        self.fit_polymorphed_gear(id);
        if odef.id == "BOULDER" || kind == self.kind_of("BOULDER") {
            self.update_vision();
        }
        if shop_goods {
            self.shop_goods_altered(goods_spot);
        }
        changed
    }

    /// The end of `poly_obj()`: the shopkeeper whose goods were changed
    /// turns on the hero.
    fn shop_goods_altered(&mut self, spot: Pos) {
        let Some(k) = self.shop_at(spot).and_then(|(_, k)| k) else { return };
        let angry = self.mon(k).is_some_and(|m| !m.peaceful || m.shopkeeper().is_some_and(|s| s.angry));
        if angry {
            self.msg(format!("{} is furious!", self.keeper_name(k)));
        } else {
            self.hot_pursuit(k);
        }
    }

    /// `addtobill()` or `stolen_value()` for shop goods about to be destroyed:
    /// the hero owes for them, or is a thief if outside the shop.
    pub(crate) fn charge_for_lost_goods(&mut self, id: ObjectId, quantity: i32) {
        if self.sale_price(id).is_none() {
            return;
        }
        let spot = self.object_spot(id);
        let Some((room, Some(k))) = self.shop_at(spot) else { return };
        let price = self.unit_price(id) * quantity as i64;
        let hero_inside = self.shop_at(self.w.hero.pos).is_some_and(|(r, _)| r == room);
        if hero_inside {
            self.add_shop_debit_quan(price, quantity);
        } else {
            if self.can_see_monster(k) {
                let hero = self.w.hero.name.clone();
                self.msg(format!("{} booms: \"{hero}, you are a thief!\"", self.keeper_name(k)));
            } else if !self.hero_has(nethack_content::Property::Deaf) {
                self.msg("You hear a scream, \"Thief!\"");
            }
            self.hot_pursuit(k);
        }
    }

    /// A worn item that changed into something that can't be worn there
    /// comes off.
    fn fit_polymorphed_gear(&mut self, id: ObjectId) {
        let eq = self.w.hero.equipment.clone();
        if !eq.is_equipped(id) || eq.weapon == Some(id) || eq.swap_weapon == Some(id) || eq.quiver == Some(id) {
            return;
        }
        let Some(def) = self.otyp(id).map(|k| self.cat.object(k).clone()) else { return };
        let fits = match def.armor {
            Some(ArmorCategory::Suit) => eq.suit == Some(id),
            Some(ArmorCategory::Shield) => eq.shield == Some(id),
            Some(ArmorCategory::Helm) => eq.helm == Some(id),
            Some(ArmorCategory::Gloves) => eq.gloves == Some(id),
            Some(ArmorCategory::Boots) => eq.boots == Some(id),
            Some(ArmorCategory::Cloak) => eq.cloak == Some(id),
            Some(ArmorCategory::Shirt) => eq.shirt == Some(id),
            None => match def.class {
                ObjectClass::Ring => eq.left_ring == Some(id) || eq.right_ring == Some(id),
                ObjectClass::Amulet => eq.amulet == Some(id),
                _ => eq.blindfold == Some(id) && matches!(def.id.as_str(), "BLINDFOLD" | "TOWEL" | "LENSES"),
            },
        };
        if !fits {
            self.w.hero.equipment.unequip(id);
        }
    }

    /// `bhitpile()` with polymorph: everything in the pile at `p` changes,
    /// or shudders and is destroyed; enough destruction melds the rest into
    /// a golem. Returns whether anything was affected.
    pub(crate) fn polymorph_pile(&mut self, p: Pos) -> bool {
        let mut zapped: Option<Material> = None;
        let mut any = false;
        for o in self.lvl().objects_at(p).to_vec() {
            if self.obj_unpolyable(o) {
                continue;
            }
            any = true;
            if self.obj_shudders(o) {
                self.shock_object(o, &mut zapped);
                continue;
            }
            self.poly_obj(o);
        }
        if let Some(m) = zapped {
            self.create_polymon(p, m);
        }
        if any {
            self.update_vision();
        }
        any
    }

    /// `do_osshock()`: some of the stack is destroyed; a little of it may
    /// set off a golem.
    fn shock_object(&mut self, id: ObjectId, zapped: &mut Option<Material>) {
        let Some(o) = self.obj(id).cloned() else { return };
        if zapped.is_none() {
            let luck = self.luck();
            for _ in 0..o.quantity {
                if self.rng().rn2(luck + 45) == 0 {
                    *zapped = Some(self.cat.object(o.kind).material);
                    break;
                }
            }
        }
        let n = if o.quantity > 1 { self.rng().rnd(o.quantity - 1) } else { 1 };
        self.charge_for_lost_goods(id, n);
        let gone = if o.quantity > 1 { self.split_object(id, n) } else { id };
        self.destroy_object(gone);
    }

    /// `create_polymon()`: objects of one material meld into a golem.
    fn create_polymon(&mut self, p: Pos, material: Material) {
        let pile = self.lvl().objects_at(p).to_vec();
        if pile.is_empty() || (pile.len() == 1 && self.obj(pile[0]).is_some_and(|o| o.quantity == 1)) {
            return;
        }
        let (golem, what) = match material {
            Material::Iron | Material::Metal | Material::Mithril => ("IRON_GOLEM", "metal "),
            Material::Copper | Material::Silver | Material::Platinum | Material::Gemstone | Material::Mineral => {
                (if self.rng().rn2(2) != 0 { "STONE_GOLEM" } else { "CLAY_GOLEM" }, "lithic ")
            }
            Material::None | Material::Flesh => ("FLESH_GOLEM", "organic "),
            Material::Wood => ("WOOD_GOLEM", "wood "),
            Material::Leather => ("LEATHER_GOLEM", "leather "),
            Material::Cloth => ("ROPE_GOLEM", "cloth "),
            Material::Bone => ("SKELETON", "bony "),
            Material::Gold => ("GOLD_GOLEM", "gold "),
            Material::Glass => ("GLASS_GOLEM", "glassy "),
            Material::Paper => ("PAPER_GOLEM", "paper "),
            _ => ("STRAW_GOLEM", ""),
        };
        let kind = self.cat.monster_id(golem).filter(|k| !self.w.genocided.contains(k));
        let spot = if self.monster_at(p).is_none() && p != self.w.hero.pos { Some(p) } else { self.free_spot_near(p) };
        let made = kind.zip(spot).and_then(|(k, s)| self.make_monster(k, s, MakeOpts::default()));
        let weight = self.cat.monster_id(golem).map_or(0, |k| self.cat.monster(k).weight as i32);
        self.polyuse(p, material, weight);
        if let Some(m) = made.filter(|m| self.can_see_monster(*m)) {
            self.msg(format!("Some {what}objects meld, and {} arises from the pile!", an(&self.species_name(m))));
        }
    }

    /// `polyuse()`: use up at least `minwt` worth of things made of
    /// `material` (and maybe some others).
    fn polyuse(&mut self, p: Pos, material: Material, mut minwt: i32) {
        for o in self.lvl().objects_at(p).to_vec() {
            if minwt <= 0 {
                break;
            }
            if self.w.hero.punished.as_ref().is_some_and(|b| b.ball == o || b.chain == o) || self.obj_resists(o, 0, 0) {
                continue;
            }
            let same = self.otyp(o).is_some_and(|k| self.cat.object(k).material == material);
            if same == (self.rng().rn2(minwt + 1) != 0) {
                let q = self.obj(o).map_or(1, |x| x.quantity);
                self.charge_for_lost_goods(o, q);
                minwt -= q;
                self.destroy_object(o);
            }
        }
    }

    /// Dipping into a potion of polymorph (or a potion of polymorph into
    /// something): `potion_dip()`'s polymorph case. Always takes time.
    pub(crate) fn polymorph_dip(&mut self, obj: ObjectId, potion: ObjectId) {
        let target = if self.is_kind(obj, "POT_POLYMORPH") { potion } else { obj };
        if self.obj_unpolyable(target) {
            self.msg("Nothing happens.");
            return;
        }
        let kind: ObjectKind = self.kind_of("POT_POLYMORPH");
        if self.poly_obj(obj) {
            self.w.discoveries.learn(kind);
            self.use_up(potion);
            self.print_inventory_line(obj);
        } else {
            self.msg("Nothing seems to happen.");
            self.use_up(potion);
        }
    }
}
