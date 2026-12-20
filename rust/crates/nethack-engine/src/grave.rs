//! Disturbing graves (`dig_up_grave()` in `src/dig.c`, `disturb_grave()`
//! in `src/engrave.c`, and grave kicking in `src/dokick.c`).

use nethack_content::{Attribute, MonsterClass};

use crate::game::Game;
use crate::gen::MakeOpts;
use crate::geom::Pos;
use crate::hero::Alignment;
use crate::world::Terrain;

impl Game {
    fn clear_grave(&mut self, p: Pos) {
        self.lvl_mut().set_terrain(p, Terrain::Room);
        if let Some(c) = self.lvl_mut().cells.get_mut(p) {
            c.disturbed = false;
            c.empty_grave = false;
        }
        self.lvl_mut().engravings.retain(|e| e.pos != p);
        self.event(crate::event::GameEvent::TerrainChanged { pos: p, terrain: Terrain::Room });
    }

    /// Grave robbing offends archeologists, samurai, and the lawful.
    fn grave_robbing_penalty(&mut self, strong: bool) {
        let role = self.cat.roles[self.w.hero.role].name.clone();
        let sign = self.w.hero.alignment.value().signum();
        if role == "Archeologist" {
            self.w.hero.alignment_record -= sign * if strong { 3 } else { 1 };
            if strong {
                self.msg("You feel like a despicable grave-robber!");
            }
        } else if role == "Samurai" {
            self.w.hero.alignment_record -= sign;
            if strong {
                self.msg("You disturb the honorable dead!");
            }
        } else if self.w.hero.alignment == Alignment::Lawful {
            if self.w.hero.alignment_record > -10 {
                self.w.hero.alignment_record -= 1;
            }
            if strong {
                self.msg("You have violated the sanctity of this grave!");
            }
        }
    }

    /// `dig_up_grave()`: a corpse, an angry zombie or mummy, or nothing.
    pub(crate) fn dig_up_grave(&mut self, p: Pos) {
        self.exercise(Attribute::Wis, false);
        self.grave_robbing_penalty(true);
        let empty = self.lvl().cells.get(p).is_some_and(|c| c.empty_grave);
        let what = if empty { -1 } else { self.rng().rn2(5) };
        match what {
            0 | 1 => {
                self.msg("You unearth a corpse.");
                let roles: Vec<String> = self.cat.roles.iter().map(|r| r.monster.clone()).collect();
                let i = self.rng().rn2(roles.len() as i32) as usize;
                if let Some(k) = self.cat.monster_id(&roles[i]) {
                    let c = self.make_corpse(k, p);
                    if let Some(o) = self.obj_mut(c) {
                        o.age = o.age.saturating_sub(51);
                    }
                }
            }
            2 => {
                if !self.blind() {
                    self.msg(if self.hero_has(nethack_content::Property::Halluc) { "Dude!  The living dead!" } else { "The grave's owner is very upset!" });
                }
                self.grave_dweller(p, MonsterClass::Zombie);
            }
            3 => {
                if !self.blind() {
                    self.msg(if self.hero_has(nethack_content::Property::Halluc) { "I want my mummy!" } else { "You've disturbed a tomb!" });
                }
                self.grave_dweller(p, MonsterClass::Mummy);
            }
            _ => self.msg("The grave is unoccupied.  Strange..."),
        }
        self.clear_grave(p);
    }

    fn grave_dweller(&mut self, p: Pos, class: MonsterClass) {
        let Some(k) = self.random_kind_of_class(class) else { return };
        let spot = if self.monster_at(p).is_none() && p != self.w.hero.pos { Some(p) } else { self.free_spot_near(p) };
        if let Some(s) = spot {
            self.make_monster(k, s, MakeOpts::default());
        }
    }

    /// `disturb_grave()`: a ghoul climbs out, once per grave.
    pub(crate) fn disturb_grave(&mut self, p: Pos) {
        if self.lvl().terrain(p) != Terrain::Grave || self.lvl().cells.get(p).is_some_and(|c| c.disturbed) {
            return;
        }
        self.msg("You disturb the undead!");
        if let Some(c) = self.lvl_mut().cells.get_mut(p) {
            c.disturbed = true;
        }
        if let Some(k) = self.cat.monster_id("GHOUL") {
            let spot = if self.monster_at(p).is_none() && p != self.w.hero.pos { Some(p) } else { self.free_spot_near(p) };
            if let Some(s) = spot {
                self.make_monster(k, s, MakeOpts::default());
            }
        }
        self.exercise(Attribute::Wis, false);
    }

    /// `dokick()` on a grave: usually a stubbed toe, sometimes a roused
    /// ghoul, otherwise a broken headstone.
    pub(crate) fn kick_grave(&mut self, p: Pos) {
        let con = self.w.hero.attr(Attribute::Con);
        if self.rng().rn2(4) != 0 {
            self.msg("Ouch!  That hurts!");
            let d = self.rng().rnd(if con > 15 { 3 } else { 5 });
            self.hurt_hero(d, "kicking a headstone");
            return;
        }
        let disturbed = self.lvl().cells.get(p).is_some_and(|c| c.disturbed);
        if !disturbed && self.rng().rn2(2) == 0 {
            self.disturb_grave(p);
            return;
        }
        self.exercise(Attribute::Wis, false);
        let role = self.cat.roles[self.w.hero.role].name.clone();
        if role == "Archeologist" || role == "Samurai" || (self.w.hero.alignment == Alignment::Lawful && self.w.hero.alignment_record > -10) {
            self.w.hero.alignment_record -= self.w.hero.alignment.value().signum();
        }
        self.clear_grave(p);
        let rock = self.kind_of("ROCK");
        let r = self.make_object(rock, true);
        self.place_here(r, p);
        if self.blind() {
            self.msg("Crack!  Something broke!");
        } else {
            self.msg("The headstone topples over and breaks!");
        }
    }
}
