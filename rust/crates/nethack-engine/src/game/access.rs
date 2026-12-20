//! Bookkeeping that keeps entity locations and level indexes consistent.

use nethack_content::ObjectClass;

use super::Game;
use crate::entity::{Buc, ObjLoc, Object};
use crate::geom::Pos;
use crate::ids::{MonsterId, ObjectId};
use crate::world::{Level, LevelKey};

const INVLETS: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

impl Game {
    pub(crate) fn here(&self) -> LevelKey {
        self.w.hero.level
    }

    pub(crate) fn level_index(&self, key: LevelKey) -> Option<usize> {
        self.w.levels.iter().position(|l| l.key == key)
    }

    pub(crate) fn level(&self, key: LevelKey) -> Option<&Level> {
        self.w.levels.iter().find(|l| l.key == key)
    }

    pub(crate) fn level_mut(&mut self, key: LevelKey) -> Option<&mut Level> {
        self.w.levels.iter_mut().find(|l| l.key == key)
    }

    /// The hero's current level.
    pub(crate) fn lvl(&self) -> &Level {
        let key = self.here();
        self.level(key).expect("current level exists")
    }

    pub(crate) fn lvl_mut(&mut self) -> &mut Level {
        let key = self.here();
        self.level_mut(key).expect("current level exists")
    }

    pub(crate) fn depth(&self) -> i32 {
        self.w.dungeon.depth(self.here())
    }

    /// `level_difficulty()`.
    pub(crate) fn difficulty(&self) -> i32 {
        if self.in_endgame() {
            let sanctum = self.w.dungeon.find_special("sanctum").map_or(self.depth(), |k| self.w.dungeon.depth(k));
            return (sanctum + self.w.hero.xlevel / 2).max(1);
        }
        if self.hero_has_amulet() {
            return self.w.deepest.max(self.depth()).max(1);
        }
        self.depth().max(1)
    }

    /// On the Elemental Planes or the Astral Plane (`In_endgame()`).
    pub(crate) fn in_endgame(&self) -> bool {
        self.w.dungeon.info(self.here().dungeon).is_some_and(|d| d.name == "The Elemental Planes")
    }

    pub(crate) fn new_object(&mut self, mut obj: Object) -> ObjectId {
        obj.loc = ObjLoc::Limbo;
        obj.age = self.w.turn;
        self.w.objects.insert(obj)
    }

    /// Take an object out of wherever it is, leaving it in limbo.
    pub(crate) fn detach_object(&mut self, id: ObjectId) {
        let Some(loc) = self.obj(id).map(|o| o.loc) else { return };
        match loc {
            ObjLoc::Floor { level, pos } | ObjLoc::Buried { level, pos } => {
                if let Some(l) = self.level_mut(level) {
                    if let Some(pile) = l.objects.get_mut(pos) {
                        pile.retain(|o| *o != id);
                    }
                }
            }
            ObjLoc::Hero => {
                self.w.hero.inventory.retain(|o| *o != id);
                self.w.hero.equipment.unequip(id);
            }
            ObjLoc::Monster(m) => {
                if let Some(mon) = self.mon_mut(m) {
                    mon.inventory.retain(|o| *o != id);
                    mon.worn.retain(|o| *o != id);
                    if mon.wielded == Some(id) {
                        mon.wielded = None;
                    }
                }
            }
            ObjLoc::Contained(c) => {
                if let Some(cont) = self.obj_mut(c) {
                    cont.contents.retain(|o| *o != id);
                }
            }
            ObjLoc::Limbo => {}
        }
        if let Some(o) = self.obj_mut(id) {
            o.loc = ObjLoc::Limbo;
            o.inv_letter = None;
        }
        if let ObjLoc::Floor { level, pos } = loc {
            if level == self.here() {
                self.maybe_unhide_at(pos);
            }
        }
    }

    /// Put an object on top of the pile at `pos`.
    pub(crate) fn place_object(&mut self, id: ObjectId, level: LevelKey, pos: Pos) {
        self.detach_object(id);
        if let Some(l) = self.level_mut(level) {
            if let Some(pile) = l.objects.get_mut(pos) {
                pile.insert(0, id);
            }
        }
        if let Some(o) = self.obj_mut(id) {
            o.loc = ObjLoc::Floor { level, pos };
        }
    }

    pub(crate) fn place_here(&mut self, id: ObjectId, pos: Pos) {
        let key = self.here();
        self.place_object(id, key, pos);
    }

    /// `stackobj()`: merge a floor object into a matching stack under it.
    /// Returns the id that now holds it.
    pub(crate) fn stack_object(&mut self, id: ObjectId) -> ObjectId {
        let Some(ObjLoc::Floor { level, pos }) = self.obj(id).map(|o| o.loc) else { return id };
        let pile = self.level(level).map(|l| l.objects_at(pos).to_vec()).unwrap_or_default();
        let Some(other) = pile.into_iter().find(|o| *o != id && self.mergeable(*o, id)) else { return id };
        let q = self.obj(id).map_or(0, |o| o.quantity);
        self.detach_object(id);
        self.w.objects.remove(id);
        if let Some(o) = self.obj_mut(other) {
            o.quantity += q;
        }
        other
    }

    pub(crate) fn mergeable(&self, a: ObjectId, b: ObjectId) -> bool {
        let (Some(x), Some(y)) = (self.obj(a), self.obj(b)) else { return false };
        if a != b && x.kind == y.kind && self.cat.object(x.kind).class == ObjectClass::Coin {
            return true;
        }
        a != b
            && x.kind == y.kind
            && self.cat.object(x.kind).mergeable
            && x.buc == y.buc
            && x.spe == y.spe
            && x.known == y.known
            && x.buc_known == y.buc_known
            && x.eroded == y.eroded
            && x.erode_proof == y.erode_proof
            && x.poisoned == y.poisoned
            && x.diluted == y.diluted
            && x.fuel / 25 == y.fuel / 25
            && x.corpse_of == y.corpse_of
            && x.name == y.name
            && x.unpaid == y.unpaid
            && x.eaten == 0
            && y.eaten == 0
            && x.artifact.is_none()
            && y.artifact.is_none()
            && !x.lit
            && !y.lit
            && (x.corpse_of.is_none() || x.age == y.age)
    }

    /// Add to the hero's inventory, merging stacks and assigning a letter.
    /// Returns the id that now holds the object (it may have merged).
    pub(crate) fn give_hero(&mut self, id: ObjectId) -> ObjectId {
        self.detach_object(id);
        if let Some(o) = self.obj_mut(id) {
            o.desc_known = true;
        }
        if let Some(k) = self.otyp(id) {
            self.w.discoveries.encountered.insert(k);
        }
        let existing = self.w.hero.inventory.clone();
        for other in existing {
            if self.mergeable(other, id) {
                let q = self.obj(id).map_or(0, |o| o.quantity);
                if let Some(o) = self.obj_mut(other) {
                    o.quantity += q;
                }
                self.w.objects.remove(id);
                return other;
            }
        }
        let is_gold = self.obj(id).is_some_and(|o| self.cat.object(o.kind).class == ObjectClass::Coin);
        let used: Vec<char> = self.w.hero.inventory.iter().filter_map(|o| self.obj(*o).and_then(|o| o.inv_letter)).collect();
        let preferred = self.obj(id).and_then(|o| o.inv_letter);
        let letter = if is_gold {
            '$'
        } else if let Some(p) = preferred.filter(|p| !used.contains(p)) {
            p
        } else {
            INVLETS.chars().find(|c| !used.contains(c)).unwrap_or('#')
        };
        if let Some(o) = self.obj_mut(id) {
            o.loc = ObjLoc::Hero;
            o.inv_letter = Some(letter);
        }
        self.w.hero.inventory.push(id);
        self.sort_inventory();
        id
    }

    fn sort_inventory(&mut self) {
        let key = |g: &Game, id: &ObjectId| {
            let l = g.obj(*id).and_then(|o| o.inv_letter).unwrap_or('#');
            match l {
                '$' => 0,
                c if c.is_ascii_lowercase() => 1 + (c as u32 - 'a' as u32),
                c if c.is_ascii_uppercase() => 30 + (c as u32 - 'A' as u32),
                _ => 99,
            }
        };
        let mut inv = std::mem::take(&mut self.w.hero.inventory);
        inv.sort_by_key(|id| key(self, id));
        self.w.hero.inventory = inv;
    }

    pub(crate) fn inventory_full(&self) -> bool {
        self.w.hero.inventory.iter().filter(|o| self.obj(**o).and_then(|o| o.inv_letter) != Some('$')).count() >= 52
    }

    pub(crate) fn give_monster(&mut self, id: ObjectId, mid: MonsterId) {
        self.detach_object(id);
        if let Some(o) = self.obj_mut(id) {
            o.loc = ObjLoc::Monster(mid);
        }
        if let Some(m) = self.mon_mut(mid) {
            m.inventory.push(id);
        }
    }

    pub(crate) fn put_in_container(&mut self, id: ObjectId, container: ObjectId) {
        self.detach_object(id);
        if let Some(o) = self.obj_mut(id) {
            o.loc = ObjLoc::Contained(container);
        }
        if let Some(c) = self.obj_mut(container) {
            c.contents.push(id);
        }
    }

    /// Remove an object (and anything inside it) from the game. Unpaid
    /// goods the hero used up go on the shop bill.
    pub(crate) fn destroy_object(&mut self, id: ObjectId) {
        let owed = self.obj(id).filter(|o| o.unpaid && matches!(o.loc, ObjLoc::Hero | ObjLoc::Limbo)).map(|o| o.quantity as i64);
        if let Some(q) = owed {
            let price = self.unit_price(id) * q;
            if let Some(o) = self.obj_mut(id) {
                o.unpaid = false;
            }
            self.add_shop_debit_quan(price, q as i32);
        }
        self.detach_object(id);
        if let Some(o) = self.w.objects.remove(id) {
            for c in o.contents {
                if let Some(child) = self.obj_mut(c) {
                    child.loc = ObjLoc::Limbo;
                }
                self.destroy_object(c);
            }
        }
    }

    /// Split `n` off a stack into a new object in limbo.
    pub(crate) fn split_object(&mut self, id: ObjectId, n: i32) -> ObjectId {
        let Some(o) = self.obj(id) else { return id };
        if n >= o.quantity {
            return id;
        }
        let mut copy = o.clone();
        copy.quantity = n;
        copy.contents.clear();
        copy.inv_letter = None;
        copy.loc = ObjLoc::Limbo;
        if let Some(o) = self.obj_mut(id) {
            o.quantity -= n;
        }
        self.w.objects.insert(copy)
    }

    /// Consume one of a stack (`useup()`), charging the shop if unpaid.
    pub(crate) fn use_up(&mut self, id: ObjectId) {
        let Some((unpaid, quantity)) = self.obj(id).map(|o| (o.unpaid, o.quantity)) else { return };
        if unpaid && quantity > 1 {
            let price = self.unit_price(id);
            self.add_shop_debit(price);
        }
        if quantity > 1 {
            if let Some(o) = self.obj_mut(id) {
                o.quantity -= 1;
            }
        } else {
            self.destroy_object(id);
        }
    }

    pub(crate) fn obj_weight(&self, id: ObjectId) -> i32 {
        let Some(o) = self.obj(id) else { return 0 };
        let def = self.cat.object(o.kind);
        if def.class == ObjectClass::Coin {
            return (o.quantity + 50) / 100;
        }
        let base = match o.corpse_of {
            Some(m) if def.id == "CORPSE" || def.id == "STATUE" => self.cat.monster(m).weight as i32,
            _ => def.weight,
        };
        let mut w = base * o.quantity + o.weight_bonus;
        if !o.contents.is_empty() {
            let cw: i32 = o.contents.iter().map(|c| self.obj_weight(*c)).sum();
            w += if def.id == "BAG_OF_HOLDING" {
                match o.buc {
                    Buc::Blessed => (cw + 3) / 4,
                    Buc::Cursed => cw * 2,
                    Buc::Uncursed => (cw + 1) / 2,
                }
            } else {
                cw
            };
        }
        w
    }

    pub(crate) fn inventory_weight(&self) -> i32 {
        self.w.hero.inventory.iter().map(|o| self.obj_weight(*o)).sum()
    }

    pub(crate) fn hero_gold(&self) -> i64 {
        self.w
            .hero
            .inventory
            .iter()
            .filter_map(|o| self.obj(*o))
            .filter(|o| self.cat.object(o.kind).class == ObjectClass::Coin)
            .map(|o| o.quantity as i64)
            .sum()
    }

    /// Remove `amount` gold from the hero; returns how much was taken.
    pub(crate) fn take_hero_gold(&mut self, amount: i64) -> i64 {
        let Some(gold) = self.w.hero.inventory.iter().copied().find(|o| self.obj(*o).is_some_and(|o| o.inv_letter == Some('$'))) else {
            return 0;
        };
        let have = self.obj(gold).map_or(0, |o| o.quantity as i64);
        let take = amount.min(have);
        if take >= have {
            self.destroy_object(gold);
        } else if let Some(o) = self.obj_mut(gold) {
            o.quantity -= take as i32;
        }
        take
    }

    pub(crate) fn give_hero_gold(&mut self, amount: i64) {
        if amount <= 0 {
            return;
        }
        let k = self.kind_of("GOLD_PIECE");
        let mut o = Object::new(k);
        o.quantity = amount as i32;
        o.known = true;
        o.buc_known = true;
        let id = self.new_object(o);
        self.give_hero(id);
    }

    // ----- monsters -----

    pub(crate) fn monster_at(&self, p: Pos) -> Option<MonsterId> {
        self.lvl().monster_at(p)
    }

    pub(crate) fn monsters_here(&self) -> Vec<MonsterId> {
        let key = self.here();
        self.w.monsters.iter().filter(|(_, m)| m.level == key).map(|(id, _)| id).collect()
    }

    pub(crate) fn place_monster(&mut self, id: MonsterId, level: LevelKey, pos: Pos) {
        self.unplace_monster(id);
        if let Some(m) = self.mon_mut(id) {
            m.level = level;
            m.pos = pos;
        }
        if let Some(l) = self.level_mut(level) {
            if let Some(slot) = l.monsters.get_mut(pos) {
                *slot = Some(id);
            }
        }
    }

    pub(crate) fn unplace_monster(&mut self, id: MonsterId) {
        let Some((level, pos)) = self.mon(id).map(|m| (m.level, m.pos)) else { return };
        if let Some(l) = self.level_mut(level) {
            if let Some(slot) = l.monsters.get_mut(pos) {
                if *slot == Some(id) {
                    *slot = None;
                }
            }
        }
    }

    pub(crate) fn move_monster(&mut self, id: MonsterId, to: Pos) {
        let Some(level) = self.mon(id).map(|m| m.level) else { return };
        self.place_monster(id, level, to);
    }

    /// Remove a monster from the game, dropping what it carried.
    pub(crate) fn delete_monster(&mut self, id: MonsterId, drop_inventory: bool) {
        let Some(m) = self.mon(id).cloned() else { return };
        self.unplace_monster(id);
        for o in m.inventory {
            if drop_inventory {
                self.place_object(o, m.level, m.pos);
            } else {
                self.destroy_object(o);
            }
        }
        if self.w.hero.held_by == Some(id) {
            self.w.hero.held_by = None;
        }
        self.w.monsters.remove(id);
    }
}
