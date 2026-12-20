//! Eating (`src/eat.c`).

use nethack_content::{Attribute, MonFlag, MonsterClass, MonsterKind, ObjectClass, Property, Resist};

use crate::command::{EndKind, ItemOption, Prompt, PromptKind};
use crate::entity::{Buc, ObjLoc};
use crate::game::{Act, Game, Occupation, OccupationKind};
use crate::hero::HungerState;
use crate::ids::ObjectId;
use crate::naming::an;

/// Corpses that never rot.
const NO_ROT: &[&str] = &["LICHEN", "LIZARD"];
/// Food items that never rot (`nonrotting_food()`).
const NO_ROT_FOOD: &[&str] = &["LEMBAS_WAFER", "CRAM_RATION"];

impl Game {
    fn edible(&self, id: ObjectId) -> bool {
        self.object_is_class(id, ObjectClass::Food)
    }

    /// The food on the hero's square that `e` offers first.
    fn floor_food(&self) -> Option<ObjectId> {
        if self.levitating() {
            return None;
        }
        self.lvl().objects_at(self.w.hero.pos).iter().copied().find(|o| self.edible(*o))
    }

    /// `doeat()`.
    pub(crate) fn eat(&mut self, item: Option<ObjectId>) -> Act {
        let Some(id) = item else {
            let mut options = Vec::new();
            if let Some(f) = self.floor_food() {
                options.push(ItemOption { id: f, letter: ',', label: format!("{} (on the floor)", self.doname(f)) });
            }
            for o in self.w.hero.inventory.clone() {
                if self.edible(o) {
                    if let Some(letter) = self.obj(o).and_then(|x| x.inv_letter) {
                        options.push(ItemOption { id: o, letter, label: self.doname(o) });
                    }
                }
            }
            if options.is_empty() {
                self.msg("You don't have anything to eat.");
                return Act::Free;
            }
            return Act::Ask(Prompt { text: "What do you want to eat?".into(), kind: PromptKind::Item { options } });
        };
        let on_floor = self.floor_food() == Some(id) || self.lvl().objects_at(self.w.hero.pos).contains(&id);
        if !self.carried(id) && !on_floor {
            return Act::Free;
        }
        if !self.edible(id) {
            self.msg("You cannot eat that!");
            return Act::Free;
        }
        let food = if self.obj(id).is_some_and(|o| o.quantity > 1) { self.split_object(id, 1) } else { id };
        if self.is_kind(food, "TIN") {
            return self.start_tin(food);
        }
        let can_choke = self.hunger_state() == HungerState::Satiated;
        let corpse = self.obj(food).and_then(|o| if self.is_kind(food, "CORPSE") { o.corpse_of } else { None });
        let (total, delay) = match corpse {
            Some(m) => {
                let d = self.cat.monster(m);
                (d.nutrition as i32, 3 + (d.weight as i32 >> 6))
            }
            None => {
                let d = self.otyp(food).map(|k| self.cat.object(k).clone()).expect("food");
                (d.nutrition, d.delay.max(1))
            }
        };
        let total = match corpse {
            Some(m) => match self.corpse_first_bite(food, m) {
                Some(n) => n.min(total),
                None => return Act::Took,
            },
            None => self.food_first_bite(food, total),
        };
        if self.is_over() {
            return Act::Took;
        }
        if total <= 0 {
            self.consume_food(food);
            return Act::Took;
        }
        // `turns_left` counts the bites still to take, this one included.
        self.w.occupation = Some(Occupation { kind: OccupationKind::Eating { food, total, can_choke, full_warned: false }, turns_left: delay });
        if self.eat_bite(food, delay <= 1) {
            self.w.occupation = None;
        } else if let Some(occ) = self.w.occupation.as_mut() {
            occ.turns_left = delay - 1;
        }
        Act::Took
    }

    /// One turn of eating. Returns true when the meal is over.
    pub(crate) fn eat_bite(&mut self, food: ObjectId, last: bool) -> bool {
        let Some(occ) = self.w.occupation.clone() else { return true };
        let OccupationKind::Eating { total, can_choke, full_warned, .. } = occ.kind else { return true };
        let eaten = self.obj(food).map_or(total, |o| o.eaten);
        let left = (total - eaten).max(0);
        let bite = if last { left } else { (left / occ.turns_left.max(1)).max(1).min(left) };
        if let Some(o) = self.obj_mut(food) {
            o.eaten += bite;
        }
        self.w.hero.nutrition += bite;
        let multi_bite = occ.turns_left > 1 && !last;
        if self.w.hero.nutrition >= 1500 && !full_warned && !self.hero_has(Property::Hunger) {
            self.msg("You're having a hard time getting all of it down.");
            if let Some(Occupation { kind: OccupationKind::Eating { full_warned, .. }, .. }) = self.w.occupation.as_mut() {
                *full_warned = true;
            }
            if can_choke && multi_bite {
                let prompt = crate::command::Prompt { text: "Continue eating?".into(), kind: crate::command::PromptKind::YesNo };
                self.ask(prompt, crate::asks::PendingEffect::ContinueEating { food, resume: false });
                return false;
            }
        }
        if can_choke && self.w.hero.nutrition >= 2000 {
            self.choke(food);
            return true;
        }
        let done = last || eaten + bite >= total;
        if done {
            if eaten > 0 {
                let name = self.xname(food);
                self.msg(format!("You finish eating the {name}."));
            }
            let corpse = self.obj(food).and_then(|o| o.corpse_of).filter(|_| self.is_kind(food, "CORPSE"));
            self.consume_food(food);
            if let Some(m) = corpse {
                self.corpse_after_meal(m);
            }
        }
        done
    }

    fn consume_food(&mut self, food: ObjectId) {
        self.destroy_object(food);
    }

    /// `choke()`.
    fn choke(&mut self, food: ObjectId) {
        let name = self.xname(food);
        self.w.occupation = None;
        if self.hero_has(Property::MagicalBreathing) || self.rng().rn2(20) == 0 {
            self.msg("You stuff yourself and then vomit voluminously.");
            self.w.hero.nutrition -= 1000;
            if self.obj(food).is_some_and(|o| o.loc == ObjLoc::Limbo) {
                self.give_hero(food);
            }
            return;
        }
        self.msg("You choke over your food.");
        self.hero_dies(&format!("choked on {}", an(&name)), EndKind::Died);
    }

    /// Rotten non-corpse food (`rottenfood()`). Returns the nutrition left.
    fn food_first_bite(&mut self, food: ObjectId, total: i32) -> i32 {
        let Some(o) = self.obj(food).cloned() else { return 0 };
        let def = self.cat.object(o.kind).clone();
        let age = self.w.turn.saturating_sub(o.age);
        let limit = if o.buc == Buc::Blessed { 50 } else { 30 };
        let rots = !NO_ROT_FOOD.contains(&def.id.as_str()) && def.id != "FORTUNE_COOKIE";
        if o.buc == Buc::Cursed || (rots && age > limit && self.rng().rn2(7) == 0) {
            self.msg("Blecch!  Rotten food!");
            self.rotten_effect();
            return total / 2;
        }
        let name = self.xname(food);
        match def.id.as_str() {
            "FORTUNE_COOKIE" => {
                self.msg("This cookie has a scrap of paper inside.");
                self.msg("It reads: \"You will soon find what you seek.\"");
            }
            "CARROT" if self.hero_has(Property::Blinded) => {
                self.w.hero.props.set_timeout(Property::Blinded, 0);
                self.msg("Your vision improves.");
            }
            "LUMP_OF_ROYAL_JELLY" => {
                let a = self.w.hero.attr_mut(Attribute::Str);
                *a = (*a + 1).min(118);
                let heal = self.rng().rnd(20);
                self.heal_hero(heal, 0, false, false);
            }
            _ => self.msg(format!("This {name} is delicious!")),
        }
        total
    }

    fn rotten_effect(&mut self) {
        match self.rng().rn2(4) {
            0 => {
                self.msg("You feel rather light headed.");
                let t = self.rng().d(2, 4);
                self.w.hero.props.add_timeout(Property::Confusion, t);
            }
            1 => {
                self.msg("Everything suddenly goes dark.");
                let t = self.rng().d(2, 25);
                self.w.hero.props.add_timeout(Property::Blinded, t);
            }
            2 => {
                self.msg("The world spins and goes dark.");
                let t = self.rng().rnd(10);
                self.make_helpless(t, "You are conscious again.");
            }
            _ => {}
        }
    }

    /// `cprefx()` and the rot checks of `eatcorpse()`. Returns the nutrition
    /// still to eat, or None if the meal ended at the first bite.
    fn corpse_first_bite(&mut self, food: ObjectId, m: MonsterKind) -> Option<i32> {
        let def = self.cat.monster(m).clone();
        let o = self.obj(food).cloned()?;
        let corpse_name = format!("{} corpse", def.name);
        if !self.corpse_prefix(m) {
            return None;
        }
        self.corpse_rot_bite(food, m, &o, &corpse_name)
    }

    /// `cprefx()`: cannibalism, petrification, and eating pets. Returns
    /// false if the hero died.
    pub(crate) fn corpse_prefix(&mut self, m: MonsterKind) -> bool {
        let def = self.cat.monster(m).clone();
        let role = self.cat.roles[self.w.hero.role].name.clone();
        let race = self.cat.races[self.w.hero.race].clone();
        let same_race = self.cat.monster_id(&race.monster) == Some(m)
            || (race.noun == "human" && def.has(MonFlag::Human))
            || (race.noun == "elf" && def.has(MonFlag::Elf))
            || (race.noun == "dwarf" && def.has(MonFlag::Dwarf))
            || (race.noun == "gnome" && def.has(MonFlag::Gnome));
        let cannibal_ok = role == "Caveman" || role == "Cave Dweller" || race.noun == "orc";
        if same_race && !cannibal_ok {
            self.msg("You cannibal!  You will regret this!");
            let loss = self.rng().rn1(4, 2);
            self.w.hero.luck -= loss;
            self.w.hero.props.intrinsic.insert(Property::AggravateMonster);
        }
        if self.is_rider(m) {
            self.msg("Eating that is instantly fatal.");
            self.hero_dies(&format!("unwisely ate the body of {}", def.name), EndKind::Died);
            return false;
        }
        if matches!(def.id.as_str(), "COCKATRICE" | "CHICKATRICE" | "MEDUSA") && !self.hero_has(Property::StoneRes) {
            self.msg("You turn to stone.");
            self.hero_dies(&format!("killed by tasting {} meat", def.name), EndKind::Died);
            return false;
        }
        let pet_species = matches!(def.class, MonsterClass::Dog | MonsterClass::Feline) && def.has(MonFlag::Domestic);
        if pet_species && !cannibal_ok {
            self.msg(format!("You feel that eating the {} was a bad idea.", def.name));
            self.w.hero.props.intrinsic.insert(Property::AggravateMonster);
        }
        true
    }

    /// The rot, acid and poison checks of `eatcorpse()`.
    fn corpse_rot_bite(&mut self, food: ObjectId, m: MonsterKind, o: &crate::entity::Object, corpse_name: &str) -> Option<i32> {
        let def = self.cat.monster(m).clone();

        let no_rot = NO_ROT.contains(&def.id.as_str()) || def.has(MonFlag::Acid);
        let mut rotted: i64 = 0;
        if !no_rot {
            let age = self.w.turn.saturating_sub(o.age) as i64;
            rotted = age / (10 + self.rng().rn2(20) as i64);
            rotted += match o.buc {
                Buc::Cursed => 2,
                Buc::Blessed => -2,
                Buc::Uncursed => 0,
            };
        }
        let sick_res = self.hero_has(Property::SickRes);
        if !no_rot && rotted > 5 {
            use nethack_content::MonsterClass as C;
            let vegetarian = matches!(def.class, C::Blob | C::Jelly | C::Fungus | C::Vortex | C::Light)
                || (def.class == C::Elemental && def.id != "STALKER")
                || (def.class == C::Golem && def.id != "FLESH_GOLEM" && def.id != "LEATHER_GOLEM")
                || (def.class == C::Pudding && def.id != "BLACK_PUDDING");
            let what = if def.class == C::Fungus {
                "fungoid vegetation"
            } else if vegetarian {
                "protoplasm"
            } else {
                "meat"
            };
            self.msg(format!("Ulch - that {what} was tainted!"));
            if sick_res {
                self.msg("It doesn't seem at all sickening, though...");
            } else {
                let mut t = self.rng().rn1(10, 10);
                let old = self.w.hero.props.timed(Property::Sick);
                if old > 0 && t > old {
                    t = if old > 1 { old - 1 } else { 1 };
                }
                self.make_sick(t, true, crate::hero::SICK_VOMITABLE);
                self.set_sick_cause(format!("rotted {corpse_name}"));
                self.msg("(It must have died too long ago to be safe to eat.)");
            }
            self.consume_food(food);
            return None;
        }
        let mut troubled = false;
        if def.has(MonFlag::Acid) && !self.hero_has(Property::AcidRes) {
            troubled = true;
            self.msg("You have a very bad case of stomach acid.");
            let d = self.rng().rnd(15);
            self.hurt_hero(d, "acidic corpse");
        } else if def.has(MonFlag::Poisonous) && self.rng().rn2(5) != 0 {
            troubled = true;
            self.msg("Ecch - that must have been poisonous!");
            if self.hero_has(Property::PoisonRes) {
                self.msg("You seem unaffected by the poison.");
            } else {
                let s = self.rng().rnd(4);
                let a = self.w.hero.attr_mut(Attribute::Str);
                *a = (*a - s).max(3);
                let d = self.rng().rnd(15);
                self.hurt_hero(d, "poisonous corpse");
            }
        } else if (rotted > 5 || (rotted > 3 && self.rng().rn2(5) != 0)) && !sick_res {
            troubled = true;
            self.msg("You feel sick.");
            let d = self.rng().rnd(8);
            self.hurt_hero(d, "cadaver");
        }
        if self.is_over() {
            return None;
        }
        let total = def.nutrition as i32;
        if !troubled && !no_rot && self.rng().rn2(7) == 0 {
            self.msg("Blecch!  Rotten food!");
            self.rotten_effect();
            return Some(total / 2);
        }
        if !troubled {
            let carnivore_only = self.w.hero.polymorph.as_ref().is_some_and(|f| {
                let d = self.cat.monster(f.kind);
                d.has(MonFlag::Carnivore) && !d.has(MonFlag::Herbivore)
            });
            let taste = if carnivore_only { "is delicious" } else { "tastes terrible" };
            self.msg(format!("This {corpse_name} {taste}!"));
        }
        Some(total)
    }

    /// `cpostfx()`: what finishing a corpse does.
    pub(crate) fn corpse_after_meal(&mut self, m: MonsterKind) {
        let def = self.cat.monster(m).clone();
        match def.id.as_str() {
            "NEWT" => {
                let low = 3 * self.w.hero.pw <= 2 * self.w.hero.pwmax;
                if self.rng().rn2(3) != 0 || low {
                    let gain = self.rng().rnd(3);
                    let raise = self.rng().rn2(3) == 0;
                    let h = &mut self.w.hero;
                    h.pw += gain;
                    if h.pw > h.pwmax {
                        if raise {
                            h.pwmax += 1;
                        }
                        h.pw = h.pwmax;
                    }
                    self.msg("You feel a mild buzz.");
                }
            }
            "WRAITH" => {
                let need = crate::hero::exp_for_level(self.w.hero.xlevel) - self.w.hero.exp;
                self.gain_experience(need.max(0));
            }
            "NURSE" => {
                let max = self.w.hero.hpmax;
                self.heal_hero(max, 0, true, false);
            }
            "BAT" | "GIANT_BAT" | "VAMPIRE_BAT" => {
                self.w.hero.props.add_timeout(Property::Stunned, 30);
                self.msg("You feel rather giddy.");
            }
            _ => {}
        }
        if (def.id == "LIZARD" || def.has(MonFlag::Acid)) && self.w.hero.props.timed(Property::Stoned) > 0 {
            self.w.hero.props.set_timeout(Property::Stoned, 0);
            self.msg("You feel limber!");
        }
        if def.has(MonFlag::Giant) && self.w.hero.attr(Attribute::Str) < self.w.hero.attr_max[Attribute::Str as usize] {
            *self.w.hero.attr_mut(Attribute::Str) += 1;
            self.msg("You feel strong!");
        }
        // givit(): one intrinsic the corpse can convey, at its odds.
        let mut offers: Vec<(Property, i32)> = def
            .conveys
            .iter()
            .filter_map(|r| {
                let p = match r {
                    Resist::Fire => Property::FireRes,
                    Resist::Cold => Property::ColdRes,
                    Resist::Sleep => Property::SleepRes,
                    Resist::Disint => Property::DisintRes,
                    Resist::Elec => Property::ShockRes,
                    Resist::Poison => Property::PoisonRes,
                    _ => return None,
                };
                Some((p, 15))
            })
            .collect();
        if def.has(MonFlag::Tport) {
            offers.push((Property::Teleport, 10));
        }
        if def.has(MonFlag::TportCntrl) {
            offers.push((Property::TeleportControl, 12));
        }
        if matches!(def.id.as_str(), "FLOATING_EYE" | "MIND_FLAYER" | "MASTER_MIND_FLAYER") {
            offers.push((Property::Telepat, 1));
        }
        let Some(&(p, chance)) = self.rng().choose(&offers) else { return };
        if def.level <= self.rng().rn2(chance) || self.w.hero.props.intrinsic.contains(&p) {
            return;
        }
        self.w.hero.props.intrinsic.insert(p);
        let text = match p {
            Property::FireRes => "You feel a momentary chill.",
            Property::ColdRes => "You feel full of hot air.",
            Property::SleepRes => "You feel wide awake.",
            Property::DisintRes => "You feel very firm.",
            Property::ShockRes => "Your health currently feels amplified!",
            Property::PoisonRes => "You feel healthy.",
            Property::Teleport => "You feel very jumpy.",
            Property::TeleportControl => "You feel in control of yourself.",
            _ => "You feel a strange mental acuity.",
        };
        self.msg(text);
    }

}
