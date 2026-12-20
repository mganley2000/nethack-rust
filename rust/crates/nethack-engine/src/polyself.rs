//! The hero changing form (`polyself()`, `polymon()`, `newman()` in
//! `src/polyself.c`).

use nethack_content::{Attribute, GenFlag, MonFlag, MonsterClass, MonsterKind, Property, Size};

use crate::asks::PendingEffect;
use crate::command::{Prompt, PromptKind};
use crate::game::Game;
use crate::hero::{Gender, PolyForm};
use crate::naming::{an, capitalize};

impl Game {
    pub(crate) fn polymorph_ok(&self, k: MonsterKind) -> bool {
        let d = self.cat.monster(k);
        !d.has(MonFlag::NoPoly) && !d.generated(GenFlag::Unique) && !self.w.genocided.contains(&k) && d.id != "STRANGE_OBJECT"
    }

    /// `polyself(POLY_NOFLAGS)`: a random new form, or a new body of your own kind.
    pub(crate) fn polyself(&mut self) {
        self.polyself_with(false, false);
    }

    /// `polyself()` with `POLY_CONTROLLED` / `POLY_LOW_CTRL` (blessed potion).
    pub(crate) fn polyself_with(&mut self, force_control: bool, low_control: bool) {
        if self.hero_has(Property::Unchanging) {
            self.msg("You fail to transform!");
            return;
        }
        let controllable = self.hero_has(Property::PolymorphControl);
        if !controllable && !force_control {
            let con = self.w.hero.attr(Attribute::Con);
            if self.rng().rn2(20) > con {
                self.msg("You shudder for a moment.");
                let d = self.rng().rnd(30);
                self.hurt_hero(d, "system shock");
                return;
            }
        }
        if controllable || force_control {
            let prompt = Prompt {
                text: "Become what kind of monster? [type the name]".into(),
                kind: PromptKind::Text,
            };
            self.ask(prompt, PendingEffect::PolymorphControl { tries: 0, low_control, force_control });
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

    /// `golemhp()`.
    fn golem_hp(id: &str) -> i32 {
        match id {
            "STRAW_GOLEM" | "PAPER_GOLEM" => 20,
            "ROPE_GOLEM" => 30,
            "LEATHER_GOLEM" | "FLESH_GOLEM" => 40,
            "WOOD_GOLEM" => 50,
            "GOLD_GOLEM" => 60,
            "CLAY_GOLEM" => 70,
            "GLASS_GOLEM" => 80,
            "STONE_GOLEM" => 100,
            "IRON_GOLEM" => 120,
            _ => 0,
        }
    }

    /// `sliparm()`: whirly, tiny/small, or noncorporeal.
    fn sliparm(def: &nethack_content::MonsterDef) -> bool {
        def.class == MonsterClass::Vortex
            || def.id == "AIR_ELEMENTAL"
            || def.size <= Size::Small
            || def.has(MonFlag::Unsolid)
    }

    /// `breakarm()`.
    fn breakarm(def: &nethack_content::MonsterDef) -> bool {
        if Self::sliparm(def) {
            return false;
        }
        def.size >= Size::Large
            || (def.size > Size::Small && !def.has(MonFlag::Humanoid))
            || def.id == "MARILITH"
            || def.id == "WINGED_GARGOYLE"
    }

    /// `break_armor()` after `polymon()`.
    fn break_armor(&mut self) {
        let Some(f) = self.w.hero.polymorph.as_ref() else { return };
        let def = self.cat.monster(f.kind).clone();
        let eq = self.w.hero.equipment.clone();
        let pos = self.w.hero.pos;
        if Self::breakarm(&def) {
            if let Some(suit) = eq.suit {
                self.msg("You break out of your armor!");
                self.destroy_object(suit);
            }
            if let Some(cloak) = eq.cloak {
                let kind = self.cat.object(self.obj(cloak).unwrap().kind).id.clone();
                if kind == "MUMMY_WRAPPING" {
                    self.msg(format!("Your {} tears apart!", self.armor_simple_name(cloak)));
                    self.destroy_object(cloak);
                } else if kind == "ALCHEMY_SMOCK" {
                    self.msg(format!("The knot on your {} is pulled apart!", self.armor_simple_name(cloak)));
                    self.w.hero.equipment.unequip(cloak);
                    self.place_here(cloak, pos);
                } else {
                    self.msg(format!("The clasp on your {} breaks open!", self.armor_simple_name(cloak)));
                    self.w.hero.equipment.unequip(cloak);
                    self.place_here(cloak, pos);
                }
            }
            if let Some(shirt) = eq.shirt {
                self.msg("Your shirt rips to shreds!");
                self.destroy_object(shirt);
            }
        } else if Self::sliparm(&def) {
            if let Some(suit) = eq.suit {
                self.msg("Your armor falls around you!");
                self.w.hero.equipment.unequip(suit);
                self.place_here(suit, pos);
            }
            if let Some(cloak) = eq.cloak {
                if def.class == MonsterClass::Vortex || def.id == "AIR_ELEMENTAL" {
                    self.msg(format!("Your {} falls, unsupported!", self.armor_simple_name(cloak)));
                } else {
                    self.msg(format!("You shrink out of your {}!", self.armor_simple_name(cloak)));
                }
                self.w.hero.equipment.unequip(cloak);
                self.place_here(cloak, pos);
            }
        }
    }

    /// `polymon()`: become a monster of kind `k`.
    pub(crate) fn polymon(&mut self, k: MonsterKind) {
        let def = self.cat.monster(k).clone();
        let lvl = def.level.max(0);
        let hp = if def.class == MonsterClass::Golem {
            Self::golem_hp(&def.id).max(1)
        } else if lvl == 0 {
            self.rng().rnd(4)
        } else {
            self.rng().d(lvl, 8)
        };
        let mut turns = self.rng().rn1(500, 500);
        if self.w.hero.xlevel < lvl && lvl > 0 {
            turns = turns * self.w.hero.xlevel / lvl;
        }
        self.w.hero.polymorph = Some(PolyForm { kind: k, hp: hp.max(1), hpmax: hp.max(1), turns_left: turns.max(1) });
        let gendered = if self.w.hero.gender == Gender::Female { def.female_name.clone() } else { def.male_name.clone() };
        self.msg(format!("You turn into {}!", an(&gendered.unwrap_or_else(|| def.name.clone()))));
        self.break_armor();
        let eq = self.w.hero.equipment.clone();
        let pos = self.w.hero.pos;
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

    /// Blessed-potion `POLY_LOW_CTRL`: cap remaining time at `rn2(15)+10`.
    pub(crate) fn shorten_poly_duration(&mut self) {
        if self.w.hero.polymorph.is_none() {
            return;
        }
        let cap = self.rng().rn2(15) + 10;
        if let Some(f) = self.w.hero.polymorph.as_mut() {
            f.turns_left = f.turns_left.min(cap);
        }
    }
}
