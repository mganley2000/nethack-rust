//! Pets: what they eat, hunger, and growing up (`src/dog.c`,
//! `src/dogmove.c`, `grow_up()` in `src/makemon.c`).

use nethack_content::{MonFlag, ObjectClass, Size};

use crate::game::Game;
use crate::geom::Pos;
use crate::ids::{MonsterId, ObjectId};
use crate::naming::{an, capitalize};

/// `little_to_big()`.
const GROWS_INTO: &[(&str, &str)] = &[
    ("KITTEN", "HOUSECAT"),
    ("HOUSECAT", "LARGE_CAT"),
    ("LITTLE_DOG", "DOG"),
    ("DOG", "LARGE_DOG"),
    ("PONY", "HORSE"),
    ("HORSE", "WARHORSE"),
    ("GNOME", "GNOME_LEADER"),
    ("GNOME_LEADER", "GNOME_RULER"),
    ("DWARF", "DWARF_LEADER"),
    ("DWARF_LEADER", "DWARF_RULER"),
    ("HILL_ORC", "ORC_CAPTAIN"),
    ("KOBOLD", "LARGE_KOBOLD"),
    ("LARGE_KOBOLD", "KOBOLD_LEADER"),
];

/// `dogfood()` result, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum FoodQuality {
    Treat,
    Cadaver,
    Acceptable,
    ManFood,
    Poison,
    Inedible,
}

/// Turns of hunger before a pet is confused, then before it starves.
const CONFUSED_AFTER: u64 = 500;
const STARVES_AFTER: u64 = 750;

impl Game {
    /// `dogfood()`.
    pub(crate) fn pet_food_quality(&self, pet: MonsterId, food: ObjectId) -> FoodQuality {
        let (Some(m), Some(o)) = (self.mon(pet), self.obj(food)) else { return FoodQuality::Inedible };
        let pdef = self.cat.monster(m.kind);
        let carni = pdef.has(MonFlag::Carnivore);
        let herbi = pdef.has(MonFlag::Herbivore);
        let odef = self.cat.object(o.kind);
        if odef.class != ObjectClass::Food {
            return FoodQuality::Inedible;
        }
        match odef.id.as_str() {
            "CORPSE" => {
                let Some(species) = o.corpse_of else { return FoodQuality::Inedible };
                let fdef = self.cat.monster(species);
                let old = self.w.turn.saturating_sub(o.age) > 50 && fdef.id != "LIZARD" && fdef.id != "LICHEN";
                let stoning = matches!(fdef.id.as_str(), "COCKATRICE" | "CHICKATRICE" | "MEDUSA");
                if old || stoning || (fdef.has(MonFlag::Acid) && !pdef.resists(nethack_content::Resist::Acid))
                    || (fdef.has(MonFlag::Poisonous) && !pdef.resists(nethack_content::Resist::Poison))
                {
                    FoodQuality::Poison
                } else if carni {
                    FoodQuality::Cadaver
                } else {
                    FoodQuality::ManFood
                }
            }
            "TRIPE_RATION" | "MEATBALL" | "MEAT_STICK" | "HUGE_CHUNK_OF_MEAT" | "MEAT_RING" => {
                if carni { FoodQuality::Treat } else { FoodQuality::ManFood }
            }
            "EGG" => {
                if carni { FoodQuality::Cadaver } else { FoodQuality::ManFood }
            }
            "APPLE" | "CARROT" | "BANANA" | "MELON" => {
                if herbi { FoodQuality::Treat } else { FoodQuality::ManFood }
            }
            _ => {
                if herbi && !carni { FoodQuality::Acceptable } else { FoodQuality::ManFood }
            }
        }
    }

    fn pet_is_hungry(&self, pet: MonsterId) -> bool {
        self.mon(pet).is_some_and(|m| m.pet_food_turn < self.w.turn + 300)
    }

    /// The best food a pet would eat at `p`.
    fn food_at(&self, pet: MonsterId, p: Pos) -> Option<ObjectId> {
        let hungry = self.pet_is_hungry(pet);
        self.lvl()
            .objects_at(p)
            .iter()
            .copied()
            .filter(|o| {
                let q = self.pet_food_quality(pet, *o);
                q <= FoodQuality::Cadaver || (hungry && q == FoodQuality::Acceptable)
            })
            .min_by_key(|o| self.pet_food_quality(pet, *o))
    }

    /// Nearby food a hungry pet will walk to.
    pub(crate) fn pet_food_goal(&self, pet: MonsterId) -> Option<Pos> {
        if !self.pet_is_hungry(pet) {
            return None;
        }
        let from = self.mon(pet)?.pos;
        self.lvl()
            .objects
            .iter()
            .filter(|(p, pile)| !pile.is_empty() && p.dist(from) <= 5)
            .map(|(p, _)| p)
            .filter(|p| self.food_at(pet, *p).is_some() && self.clear_line(from, *p))
            .min_by_key(|p| p.dist2(from))
    }

    /// `dog_eat()` if the pet stands on food. Returns true if it ate.
    pub(crate) fn pet_eats_here(&mut self, pet: MonsterId) -> bool {
        let Some(pos) = self.mon(pet).map(|m| m.pos) else { return false };
        let Some(food) = self.food_at(pet, pos) else { return false };
        let Some(o) = self.obj(food).cloned() else { return false };
        let size = self.mon(pet).map_or(Size::Medium, |m| self.cat.monster(m.kind).size);
        let (mut nutrition, delay) = match o.corpse_of.filter(|_| self.is_kind(food, "CORPSE")) {
            Some(s) => {
                let d = self.cat.monster(s);
                (d.nutrition as i32, 3 + (d.weight as i32 >> 6))
            }
            None => {
                let d = self.cat.object(o.kind);
                (d.nutrition, d.delay.max(1))
            }
        };
        nutrition *= match size {
            Size::Tiny => 8,
            Size::Small => 6,
            Size::Medium => 5,
            Size::Large => 4,
            Size::Huge => 3,
            Size::Gigantic => 2,
        };
        let seen = self.can_see_monster(pet);
        let text = format!("{} eats {}.", capitalize(&self.y_monnam_seen(pet)), an(&self.xname(food)));
        let turn = self.w.turn;
        if let Some(m) = self.mon_mut(pet) {
            m.pet_food_turn = m.pet_food_turn.max(turn) + nutrition as u64;
            m.frozen = m.frozen.max(delay);
            m.confused = false;
        }
        self.destroy_object(food);
        if seen {
            self.msg(text);
        }
        true
    }

    /// `dog_hunger()` for every pet on the level.
    pub(crate) fn pet_hunger_tick(&mut self) {
        let turn = self.w.turn;
        for id in self.monsters_here() {
            let Some(m) = self.mon(id).cloned() else { continue };
            if !m.is_tame() {
                continue;
            }
            let def = self.cat.monster(m.kind);
            if !def.has(MonFlag::Carnivore) && !def.has(MonFlag::Herbivore) {
                continue;
            }
            if turn > m.pet_food_turn + STARVES_AFTER {
                if self.can_see_monster(id) {
                    self.msg(format!("{} starves.", capitalize(&self.mon_nam(id))));
                } else {
                    self.msg("You feel sad for a moment.");
                }
                let (kind, pos) = (m.kind, m.pos);
                self.delete_monster(id, true);
                self.make_corpse(kind, pos);
            } else if turn > m.pet_food_turn + CONFUSED_AFTER && !m.confused {
                if let Some(mm) = self.mon_mut(id) {
                    mm.confused = true;
                    mm.hpmax = (mm.hpmax / 3).max(1);
                    mm.hp = mm.hp.min(mm.hpmax);
                }
                if self.can_see_monster(id) {
                    self.msg(format!("{} is confused from hunger.", capitalize(&self.mon_nam(id))));
                } else {
                    self.msg(format!("You feel worried about {}.", self.y_monnam(id)));
                }
                self.stop_occupation();
            }
        }
    }

    /// `little_to_big()`.
    pub(crate) fn bigger_form(&self, kind: nethack_content::MonsterKind) -> Option<nethack_content::MonsterKind> {
        let id = &self.cat.monster(kind).id;
        GROWS_INTO.iter().find(|(from, _)| from == id).and_then(|(_, to)| self.cat.monster_id(to))
    }

    /// `grow_up()`: a monster that kills gains hit points and maybe a level.
    pub(crate) fn pet_grows_from_kill(&mut self, killer: MonsterId, victim: MonsterId) {
        let Some(vlev) = self.mon(victim).map(|v| v.mlevel) else { return };
        let Some(m) = self.mon(killer).cloned() else { return };
        let def = self.cat.monster(m.kind).clone();
        let threshold = if m.mlevel == 0 { 4 } else { m.mlevel * 8 };
        let mut max_inc = self.rng().rnd(vlev + 1);
        if m.hpmax + max_inc > threshold + 1 {
            max_inc = (threshold + 1 - m.hpmax).max(0);
        }
        let cur_inc = if max_inc > 1 { self.rng().rn2(max_inc) } else { 0 };
        if let Some(mm) = self.mon_mut(killer) {
            mm.hpmax += max_inc;
            mm.hp += cur_inc;
        }
        if m.hpmax + max_inc <= threshold {
            return;
        }
        let limit = (3 * def.level / 2).clamp(5, 49);
        let new_level = (m.mlevel + 1).min(limit);
        let bigger = GROWS_INTO.iter().find(|(from, _)| *from == def.id).and_then(|(_, to)| self.cat.monster_id(to));
        if let Some(mm) = self.mon_mut(killer) {
            mm.mlevel = new_level;
        }
        if let Some(big) = bigger {
            if new_level >= self.cat.monster(big).level && !self.w.genocided.contains(&big) {
                let seen = self.can_see_monster(killer);
                let old = self.y_monnam(killer);
                if let Some(mm) = self.mon_mut(killer) {
                    mm.kind = big;
                }
                if seen {
                    let new_name = self.cat.monster(big).name.clone();
                    self.msg(format!("{} grows up into {}.", capitalize(&old), an(&new_name)));
                }
            }
        }
    }

    /// Thrown food tames a domestic animal (`tamedog()` with food).
    pub(crate) fn tame_with_food(&mut self, id: MonsterId, food: ObjectId) -> bool {
        let Some(m) = self.mon(id) else { return false };
        let domestic = self.cat.monster(m.kind).has(MonFlag::Domestic);
        if !domestic || m.is_tame() || m.is_shopkeeper() {
            return false;
        }
        if self.pet_food_quality(id, food) > FoodQuality::Acceptable {
            return false;
        }
        if !self.tame_monster(id) {
            return false;
        }
        let name = capitalize(&self.mon_nam(id));
        let what = an(&self.xname(food));
        self.destroy_object(food);
        self.msg(format!("{name} devours {what}."));
        let turn = self.w.turn;
        if let Some(mm) = self.mon_mut(id) {
            mm.pet_food_turn = turn + 1000;
        }
        true
    }
}
