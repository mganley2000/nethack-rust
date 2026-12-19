//! The hero changing form (`polyself()`, `polymon()`, `newman()` in
//! `src/polyself.c`).

use nethack_content::{Attribute, GenFlag, MonFlag, MonsterKind, Property, Size};

use crate::hero::{Gender, PolyForm};
use crate::game::Game;
use crate::naming::{an, capitalize};

impl Game {
    pub(crate) fn polymorph_ok(&self, k: MonsterKind) -> bool {
        let d = self.cat.monster(k);
        !d.has(MonFlag::NoPoly) && !d.generated(GenFlag::Unique) && !self.w.genocided.contains(&k) && d.id != "STRANGE_OBJECT"
    }

    /// `polyself()`: a random new form, or a new body of your own kind.
    pub(crate) fn polyself(&mut self) {
        if self.hero_has(Property::Unchanging) {
            self.msg("You fail to transform!");
            return;
        }
        if self.hero_has(Property::PolymorphControl) {
            let prompt = crate::command::Prompt { text: "Become what kind of monster? [type the name]".into(), kind: crate::command::PromptKind::Text };
            self.ask(prompt, crate::asks::PendingEffect::PolymorphControl { tries: 0 });
            return;
        }
        let con = self.w.hero.attr(Attribute::Con);
        if self.rng().rn2(20) > con {
            self.msg("You shudder for a moment.");
            let d = self.rng().rnd(30);
            self.hurt_hero(d, "system shock");
            return;
        }
        self.random_polymorph();
    }

    /// A random new form, or a new body of the hero's own kind.
    pub(crate) fn random_polymorph(&mut self) {
        let n = self.cat.monsters.len() as i32;
        let mut pick = None;
        for _ in 0..200 {
            let k = MonsterKind(self.rng().rn2(n) as u16);
            if self.polymorph_ok(k) {
                pick = Some(k);
                break;
            }
        }
        let own_race = self.cat.monster_id(&self.cat.races[self.w.hero.race].monster);
        match pick {
            Some(k) if self.rng().rn2(5) != 0 && Some(k) != own_race => self.polymon(k),
            _ => self.new_man(),
        }
    }

    /// `newman()`: reshape the hero's own body.
    fn new_man(&mut self) {
        let change = self.rng().rn2(5) - 2;
        let hp_change = self.rng().rn2(10) - 4;
        let swap = self.rng().rn2(10) == 0;
        let h = &mut self.w.hero;
        let old = h.xlevel;
        h.xlevel = (h.xlevel + change).clamp(1, 30);
        let new = h.xlevel;
        h.hpmax = (h.hpmax + hp_change).max(h.xlevel).max(1);
        h.hp = h.hpmax;
        if swap {
            h.gender = if h.gender == Gender::Male { Gender::Female } else { Gender::Male };
        }
        h.polymorph = None;
        let what = if h.gender == Gender::Female { "woman" } else { "man" };
        self.msg(format!("You feel like a new {what}!"));
        if new > old {
            self.add_skill_slots(new - old);
        } else if new < old {
            self.lose_skill_slots(old - new);
        }
    }

    /// `polymon()`: become a monster of kind `k`.
    pub(crate) fn polymon(&mut self, k: MonsterKind) {
        let def = self.cat.monster(k).clone();
        let lvl = def.level.max(0);
        let hp = if lvl == 0 { self.rng().rnd(4) } else { self.rng().d(lvl, 8) };
        let turns = self.rng().rn1(500, 500);
        self.w.hero.polymorph = Some(PolyForm { kind: k, hp: hp.max(1), hpmax: hp.max(1), turns_left: turns });
        let gendered = if self.w.hero.gender == Gender::Female { def.female_name.clone() } else { def.male_name.clone() };
        self.msg(format!("You turn into {}!", an(&gendered.unwrap_or_else(|| def.name.clone()))));
        let eq = self.w.hero.equipment.clone();
        let pos = self.w.hero.pos;
        if def.size > Size::Medium {
            for o in [eq.cloak, eq.suit, eq.shirt].into_iter().flatten() {
                self.msg(format!("You break out of {}!", self.your_obj(o)));
                self.destroy_object(o);
            }
        } else if def.size < Size::Small || def.has(MonFlag::NoLimbs) {
            for o in [eq.cloak, eq.suit, eq.shirt, eq.helm, eq.boots, eq.gloves, eq.shield].into_iter().flatten() {
                self.w.hero.equipment.unequip(o);
                self.place_here(o, pos);
            }
            if eq.suit.is_some() || eq.cloak.is_some() {
                self.msg("Your armor falls around you!");
            }
        }
        if def.has(MonFlag::NoHands) {
            if let Some(w) = eq.weapon {
                self.msg(format!("You find you must drop {}!", self.your_obj(w)));
                self.w.hero.equipment.unequip(w);
                self.place_here(w, pos);
            }
            for o in [eq.gloves, eq.shield].into_iter().flatten() {
                if self.carried(o) {
                    self.w.hero.equipment.unequip(o);
                    self.place_here(o, pos);
                }
            }
        }
        if def.has(MonFlag::Slithy) || def.size < Size::Small {
            if let Some(b) = eq.boots.filter(|b| self.carried(*b)) {
                self.msg(format!("{} slides off your body.", capitalize(&self.your_obj(b))));
                self.w.hero.equipment.unequip(b);
                self.place_here(b, pos);
            }
        }
        self.update_vision();
    }
}
