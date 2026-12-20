//! Kicking (`src/dokick.c`).

use nethack_content::{Attribute, Property};

use crate::combat::Killer;
use crate::event::GameEvent;
use crate::game::{Act, Game};
use crate::geom::Dir;
use crate::naming::capitalize;
use crate::world::{DoorState, Terrain};

impl Game {
    /// `dokick()` toward `dir`.
    pub(crate) fn kick(&mut self, dir: Dir) -> Act {
        if self.hero_has(Property::WoundedLegs) {
            self.legs_in_no_shape("kicking");
            return Act::Free;
        }
        if self.levitating() {
            self.msg("You're floating in the air; you can't kick.");
            return Act::Free;
        }
        self.wipe_engraving_here(2);
        let target = self.w.hero.pos.step(dir);
        let con = self.w.hero.attr(Attribute::Con);
        if let Some(m) = self.monster_at(target) {
            let name = self.mon_nam(m);
            self.wakeup(m);
            if self.mon(m).is_some_and(|mm| mm.peaceful && !mm.is_tame()) {
                self.anger(m);
            }
            let mut to_hit = self.hit_bonus_from_stats() + self.luck() + self.w.hero.xlevel + self.monster_ac(m) + 1;
            if self.martial() {
                to_hit += self.weapon_hit_bonus(None);
            }
            if to_hit <= self.rng().rnd(20) {
                self.msg(format!("Your clumsy kick misses {name}."));
                return Act::Took;
            }
            let dex = self.w.hero.attr(Attribute::Dex);
            let base = ((self.str_score() + dex + con) / 15).max(1);
            let mut dmg = self.rng().rnd(base);
            let trains = self.martial() && dmg > 1;
            if self.martial() {
                dmg += self.rng().rn2(dex / 2 + 1);
            }
            if trains {
                self.use_skill(crate::skills::BARE_HANDED, 1);
            }
            dmg += self.damage_bonus_from_str();
            if dmg <= 0 {
                self.msg(format!("Your clumsy kick does no damage to {name}."));
                return Act::Took;
            }
            self.msg(format!("You kick {name}."));
            self.exercise(nethack_content::Attribute::Dex, true);
            self.damage_monster(m, dmg, Killer::Hero);
            return Act::Took;
        }
        let objs = self.lvl().objects_at(target).to_vec();
        if let Some(&top) = objs.first() {
            return self.kick_object(top, dir);
        }
        let t = self.lvl().terrain(target);
        match t {
            Terrain::Door(DoorState::Closed | DoorState::Locked) => {
                let avg = (self.str_score() + self.w.hero.attr(Attribute::Dex) + con) / 3;
                let bonus = if self.martial() { self.w.hero.attr(Attribute::Dex) } else { 0 };
                let luck = self.luck();
                if self.w.rng.rnl(35, luck) < avg + bonus {
                    let shop_door = self.shop_at(target).is_some()
                        || self.lvl().rooms.iter().any(|r| matches!(r.kind, crate::world::RoomKind::Shop(_)) && r.doors.contains(&target));
                    let shatter = self.w.hero.attr(Attribute::Str) > 18 && self.rng().rn2(5) == 0 && !shop_door;
                    let new = if shatter { DoorState::NoDoor } else { DoorState::Broken };
                    self.lvl_mut().set_terrain(target, Terrain::Door(new));
                    self.event(GameEvent::TerrainChanged { pos: target, terrain: Terrain::Door(new) });
                    self.msg(if shatter { "As you kick the door, it shatters to pieces!" } else { "As you kick the door, it crashes open!" });
                    self.shop_damage(target, t, crate::shopdmg::SHOP_DOOR_COST);
                    self.pay_for_damage("break", false);
                } else {
                    let thwack = self.hero_has(Property::Deaf) || self.rng().rn2(3) == 0;
                    self.msg(if thwack { "Thwack!!" } else { "Whammm!!" });
                }
                Act::Took
            }
            Terrain::Door(_) | Terrain::Room | Terrain::Corridor | Terrain::Ice | Terrain::Drawbridge | Terrain::Air => {
                if self.martial() || self.w.hero.attr(Attribute::Dex) >= 16 || self.rng().rn2(3) != 0 {
                    self.msg("You kick at empty space.");
                } else {
                    self.msg("Dumb move!  You strain a muscle.");
                    let t = 5 + self.rng().rnd(5);
                    self.wound_legs(crate::hero::RIGHT_LEG, t);
                }
                Act::Took
            }
            Terrain::Sink => {
                self.kick_sink(target);
                Act::Took
            }
            Terrain::Grave => {
                self.kick_grave(target);
                Act::Took
            }
            Terrain::Altar => {
                self.msg(format!("You kick {}.", if self.blind() { "something" } else { "the altar" }));
                self.altar_wrath(target);
                if self.rng().rn2(3) == 0 {
                    self.kick_ouch(target);
                } else {
                    self.exercise(Attribute::Dex, true);
                }
                Act::Took
            }
            Terrain::Fountain => {
                self.msg(format!("You kick {}.", if self.blind() { "something" } else { "the fountain" }));
                if self.rng().rn2(3) == 0 {
                    self.kick_ouch(target);
                    return Act::Took;
                }
                if let Some(boots) = self.w.hero.equipment.boots {
                    if self.rng().rn2(3) != 0 && self.water_damage(boots, true) == crate::destroy::Soaked::Nothing {
                        self.msg("Your boots get wet.");
                    }
                }
                self.exercise(Attribute::Dex, true);
                Act::Took
            }
            Terrain::Throne => {
                self.kick_throne(target);
                Act::Took
            }
            _ => {
                self.kick_ouch(target);
                Act::Took
            }
        }
    }

    /// `kick_ouch()`.
    fn kick_ouch(&mut self, target: crate::geom::Pos) {
        self.msg("Ouch!  That hurts!");
        self.exercise(Attribute::Dex, false);
        self.exercise(Attribute::Str, false);
        if self.rng().rn2(3) == 0 {
            let t = 5 + self.rng().rnd(5);
            self.wound_legs(crate::hero::RIGHT_LEG, t);
        }
        let con = self.w.hero.attr(Attribute::Con);
        let dmg = self.rng().rnd(if con > 15 { 3 } else { 5 });
        let what = match self.lvl().terrain(target) {
            Terrain::Throne => "a throne",
            Terrain::Fountain => "a fountain",
            Terrain::Grave => "a headstone",
            Terrain::Sink => "a sink",
            Terrain::Altar => "an altar",
            Terrain::Drawbridge | Terrain::DrawbridgeWall => "a drawbridge",
            Terrain::Stairs { .. } => "the stairs",
            Terrain::Ladder { .. } => "a ladder",
            Terrain::IronBars => "an iron bar",
            Terrain::Tree => "a tree",
            t if t.is_wall() || t == Terrain::Stone || t == Terrain::SecretDoor || t == Terrain::SecretCorridor => "a wall",
            _ => "something weird",
        };
        self.hurt_hero(dmg, &format!("kicking {what}"));
    }

    /// Kicking a throne: break it, shake loose treasure, or fall through.
    fn kick_throne(&mut self, target: crate::geom::Pos) {
        let luck = self.luck();
        let looted = self.lvl().cells.get(target).is_some_and(|c| c.looted != 0);
        if (luck < 0 || looted) && self.rng().rn2(3) == 0 {
            if let Some(c) = self.lvl_mut().cells.get_mut(target) {
                c.looted = 0;
            }
            self.lvl_mut().set_terrain(target, Terrain::Room);
            self.event(GameEvent::TerrainChanged { pos: target, terrain: Terrain::Room });
            let amount = self.rng().rnd(200);
            self.make_gold_at(target, amount);
            self.msg(if self.blind() { "CRASH!  You destroy it." } else { "CRASH!  You destroy the throne." });
            self.exercise(Attribute::Dex, true);
        } else if luck > 0 && self.rng().rn2(3) == 0 && !looted {
            let amount = self.rng().rn1(201, 300);
            self.make_gold_at(target, amount);
            let gems: Vec<_> = self
                .cat
                .objects_of_class(nethack_content::ObjectClass::Gem)
                .filter(|k| matches!(self.cat.object(*k).material, nethack_content::Material::Gemstone | nethack_content::Material::Glass))
                .collect();
            for _ in 0..(luck + 1).min(6) {
                if let Some(&k) = self.rng().choose(&gems) {
                    let o = self.make_object(k, true);
                    self.place_here(o, target);
                }
            }
            self.msg(if self.blind() { "You kick something loose!" } else { "You kick loose some ornamental coins and gems!" });
            if let Some(c) = self.lvl_mut().cells.get_mut(target) {
                c.looted = 1;
            }
        } else if self.rng().rn2(4) == 0 {
            let here = self.here();
            match self.w.dungeon.below(here) {
                Some(dest) if here.dungeon == dest.dungeon => {
                    self.msg("You fall through...");
                    self.change_level(dest, crate::action::Arrival::Falling);
                }
                _ => self.kick_ouch(target),
            }
        } else {
            self.kick_ouch(target);
        }
    }

    /// Kicked objects slide; heavy ones hurt; locked boxes may burst open.
    fn kick_object(&mut self, obj: crate::ids::ObjectId, dir: Dir) -> Act {
        let at = self.w.hero.pos.step(dir);
        if self.is_kind(obj, "BOULDER") || self.lvl().trap_at(at).is_some_and(|t| t.kind.is_pit()) && self.w.hero.trapped.is_none() {
            self.msg("Ouch!  That hurts!");
            let con = self.w.hero.attr(Attribute::Con);
            let dmg = self.rng().rnd(if con > 15 { 3 } else { 5 });
            self.hurt_hero(dmg, "kicking a heavy object");
            return Act::Took;
        }
        let gold = self.object_is_class(obj, nethack_content::ObjectClass::Coin);
        let qty = self.obj(obj).map_or(1, |o| o.quantity);
        let one_weight = if qty > 1 && !gold { self.obj_weight(obj) / qty.max(1) } else { self.obj_weight(obj) };
        let mut range = self.str_score() / 2 - one_weight / 40;
        if self.martial() {
            range += self.rng().rnd(3);
        }
        let mut slide = false;
        if self.lvl().terrain(at) == Terrain::Ice {
            range += self.rng().rnd(3);
            slide = true;
        }
        let beyond = at.step(dir);
        if !beyond.is_ok() || !self.lvl().terrain(beyond).is_clear() || matches!(self.lvl().terrain(beyond), Terrain::Door(s) if s.blocks()) {
            range = 1;
        }
        let what = if gold || qty == 1 {
            self.doname(obj)
        } else {
            if let Some(o) = self.obj_mut(obj) {
                o.quantity = 1;
            }
            let one = self.doname(obj);
            if let Some(o) = self.obj_mut(obj) {
                o.quantity = qty;
            }
            one
        };
        self.msg(format!("You kick {what}."));
        if matches!(self.kind_id(obj).as_str(), "CHEST" | "LARGE_BOX" | "ICE_BOX") {
            if range < 2 {
                self.msg("THUD!");
            }
            let martial = self.martial();
            if self.obj(obj).is_some_and(|o| o.locked) {
                if self.rng().rn2(5) == 0 || (martial && self.rng().rn2(2) == 0) {
                    if let Some(o) = self.obj_mut(obj) {
                        o.locked = false;
                    }
                    self.msg("You break open the lock!");
                    return Act::Took;
                }
            } else if self.rng().rn2(3) == 0 || (martial && self.rng().rn2(2) == 0) {
                self.msg("The lid slams open, then falls shut.");
                return Act::Took;
            }
            if range < 2 {
                return Act::Took;
            }
        } else if range < 2 {
            self.msg("Thump!");
            return Act::Took;
        }
        let obj = if qty > 1 && !gold { self.split_object(obj, 1) } else { obj };
        if slide && !self.blind() {
            let name = capitalize(&self.doname(obj));
            let verb = if self.obj(obj).map_or(1, |o| o.quantity) > 1 { "slide" } else { "slides" };
            let surface = self.surface(at);
            self.msg(format!("Whee!  {name} {verb} across the {surface}."));
        }
        let mut land = at;
        for _ in 1..range {
            let next = land.step(dir);
            if !next.is_ok() || !self.lvl().terrain(next).is_clear() || matches!(self.lvl().terrain(next), Terrain::Door(s) if s.blocks()) {
                break;
            }
            land = next;
            if self.monster_at(next).is_some() {
                break;
            }
        }
        if land != at {
            self.event(GameEvent::Projectile { from: at, to: land, object: self.xname(obj) });
        }
        self.place_here(obj, land);
        Act::Took
    }
}
