//! Damage to shops and its repair (`add_damage()`, `pay_for_damage()`,
//! `shk_fixes_damage()`, `repair_damage()`, `fix_shop_damage()` in
//! `src/shk.c`).

use crate::command::{Prompt, PromptKind};
use crate::geom::Pos;
use crate::ids::MonsterId;
use crate::naming::capitalize;
use crate::world::{DoorState, RoomKind, ShopDamage, Terrain};
use crate::game::Game;

/// `SHOP_DOOR_COST`, `SHOP_WALL_COST`.
pub(crate) const SHOP_DOOR_COST: i64 = 400;
pub(crate) const SHOP_WALL_COST: i64 = 200;
/// `REPAIR_DELAY`.
const REPAIR_DELAY: u64 = 5;

impl Game {
    /// The shop rooms whose walls or floor include `p` (`in_rooms(...,
    /// SHOPBASE)`).
    fn shops_at(&self, p: Pos) -> Vec<usize> {
        self.lvl().rooms.iter().enumerate().filter(|(_, r)| matches!(r.kind, RoomKind::Shop(_)) && r.contains_with_walls(p)).map(|(i, _)| i).collect()
    }

    /// A living shopkeeper for shop room `room`.
    fn shop_keeper(&self, room: usize) -> Option<MonsterId> {
        self.lvl().rooms.get(room)?.keeper.filter(|k| self.mon(*k).is_some_and(|m| m.is_shopkeeper()))
    }

    fn in_his_shop(&self, k: MonsterId) -> bool {
        let Some(m) = self.mon(k) else { return false };
        m.shopkeeper().is_some_and(|s| self.lvl().room_at(m.pos) == Some(s.room))
    }

    /// `add_damage()`: the hero broke a shop's wall or door at `p`; record
    /// what was there for the shopkeeper to fix and bill.
    pub(crate) fn shop_damage(&mut self, p: Pos, was: Terrain, cost: i64) {
        let shops = self.shops_at(p);
        if shops.is_empty() {
            return;
        }
        if matches!(was, Terrain::Door(_)) {
            let entrance = shops.iter().any(|r| self.shop_keeper(*r).and_then(|k| self.mon(k)?.shopkeeper().map(|s| s.door)) == Some(p));
            if !entrance {
                return;
            }
        }
        let turn = self.w.turn;
        let lvl = self.lvl_mut();
        if let Some(d) = lvl.damage.iter_mut().find(|d| d.pos == p) {
            d.cost += cost;
            d.when = turn;
            return;
        }
        lvl.damage.push(ShopDamage { pos: p, terrain: was, when: turn, cost });
    }

    fn cad(&self) -> &'static str {
        let form = self.w.hero.polymorph.as_ref().map(|f| self.cat.monster(f.kind));
        if form.is_some_and(|d| d.has(nethack_content::MonFlag::Demon)) {
            return "fiend";
        }
        if form.is_some_and(|d| d.has(nethack_content::MonFlag::Neuter)) {
            return "beast";
        }
        if self.hero_gender() == crate::hero::Gender::Female { "minx" } else { "cad" }
    }

    /// `getcad()`: the shopkeeper won't be mollified.
    fn shop_damage_outrage(&mut self, k: MonsterId, what: &str, at: Pos, inside: bool, pursue: bool) {
        let dug = matches!(what, "dig into" | "damage");
        let thing = if dug { "shop" } else { "door" };
        let deaf = self.hero_has(nethack_content::Property::Deaf);
        if pursue || inside || at.dist(self.w.hero.pos) <= 1 {
            if !deaf {
                self.msg(format!("\"How dare you {what} my {thing}?\""));
            }
        } else if !deaf {
            self.msg(format!("{} shouts:", self.keeper_name(k)));
            self.msg(format!("\"Who dared {what} my {thing}?\""));
        }
        self.hot_pursuit(k);
    }

    /// `pay_for_damage()`: the shopkeeper of the damage done this turn
    /// comes over and asks for payment, or gets angry.
    pub(crate) fn pay_for_damage(&mut self, what: &str, cant_mollify: bool) {
        let turn = self.w.turn;
        let hero = self.w.hero.pos;
        let fresh: Vec<ShopDamage> = self.lvl().damage.iter().copied().filter(|d| d.when == turn && d.cost > 0).collect();
        let mut best: Option<(MonsterId, ShopDamage, i32)> = None;
        let mut cost = 0;
        for d in &fresh {
            cost += d.cost;
            for r in self.shops_at(d.pos) {
                let Some(k) = self.shop_keeper(r) else { continue };
                if !self.in_his_shop(k) {
                    continue;
                }
                let dist = self.mon(k).map_or(i32::MAX, |m| m.pos.dist2(hero));
                if best.as_ref().is_none_or(|(_, _, bd)| dist < *bd) {
                    best = Some((k, *d, dist));
                }
            }
        }
        let Some((k, d, _)) = best else { return };
        if cost == 0 {
            return;
        }
        let Some(s) = self.mon(k).and_then(|m| m.shopkeeper().cloned()) else { return };
        let at = d.pos;
        if s.angry || s.following {
            self.hot_pursuit(k);
            return;
        }
        let inside = self.lvl().room_at(hero) == Some(s.room);
        let name = self.keeper_name(k);
        let kpos = self.mon(k).map_or(hero, |m| m.pos);
        if !inside && self.lvl().room_at(kpos) != Some(s.room) {
            if self.can_see_monster(k) {
                self.shop_damage_outrage(k, what, at, inside, true);
            }
            return;
        }
        let mut pursue = false;
        if inside {
            let far = kpos.dist(hero);
            if far > 1 && far <= 3 {
                self.msg(format!("{name} leaps towards you!"));
                if let Some(p) = hero.neighbors().find(|p| self.lvl().is_empty_floor(*p) && self.monster_at(*p).is_none()) {
                    self.move_monster(k, p);
                }
            }
            pursue = self.mon(k).is_some_and(|m| m.pos.dist(hero) > 1);
            if pursue {
                self.shop_damage_outrage(k, what, at, inside, pursue);
                return;
            }
        } else {
            if self.monster_at(at).is_some_and(|m| m != k) && !self.hero_has(nethack_content::Property::Deaf) {
                self.msg("You hear an angry voice:");
                self.msg("\"Out of my way, scum!\"");
            }
            let spot = if self.monster_at(at).is_none() && at != hero { Some(at) } else { self.free_spot_near(at) };
            if let Some(p) = spot {
                self.move_monster(k, p);
            }
        }
        let funds = self.hero_gold() + s.credit;
        if (at.dist(hero) > 1 && !inside) || cant_mollify || funds < cost || self.rng().rn2(50) == 0 {
            self.shop_damage_outrage(k, what, at, inside, pursue);
            return;
        }
        if self.hero_has(nethack_content::Property::Invis) {
            self.msg(format!("Your invisibility does not fool {name}!"));
        }
        let text = format!("\"{}!  You did {cost} zorkmids worth of damage!\"  Pay?", capitalize(self.cad()));
        self.ask(Prompt { text, kind: PromptKind::YesNo }, crate::asks::PendingEffect::PayDamage { keeper: k, cost });
    }

    /// The answer to "You did N zorkmids worth of damage!  Pay?".
    pub(crate) fn answer_damage_bill(&mut self, k: MonsterId, cost: i64, pay: bool) {
        if self.mon(k).is_none() {
            return;
        }
        if pay {
            let owed = self.use_credit(k, cost);
            if owed > 0 {
                let paid = self.take_hero_gold(owed);
                self.give_monster_gold(k, paid);
            }
            self.msg(format!("Mollified, {} accepts your restitution.", self.keeper_name(k)));
            let post = self.mon(k).and_then(|m| m.shopkeeper().map(|s| s.post));
            if let Some(post) = post {
                let spot = if self.monster_at(post).is_none() && post != self.w.hero.pos { Some(post) } else { self.free_spot_near(post) };
                if let Some(p) = spot {
                    self.move_monster(k, p);
                }
            }
            if let Some(m) = self.mon_mut(k) {
                m.peaceful = true;
            }
        } else {
            if !self.hero_has(nethack_content::Property::Deaf) {
                self.msg("\"Oh, yes!  You'll pay!\"");
            }
            self.hot_pursuit(k);
            self.w.hero.alignment_record -= self.w.hero.alignment.value().signum();
        }
    }

    /// `shk_impaired()`.
    fn shk_impaired(&self, k: MonsterId) -> bool {
        let Some(m) = self.mon(k) else { return true };
        !self.in_his_shop(k) || !m.can_act() || m.shopkeeper().is_some_and(|s| s.following)
    }

    /// `repairable_damage()`.
    fn repairable(&self, d: &ShopDamage, k: MonsterId) -> bool {
        if self.shk_impaired(k) || self.w.turn.saturating_sub(d.when) < REPAIR_DELAY {
            return false;
        }
        let kpos = self.mon(k).map(|m| m.pos);
        if d.terrain != Terrain::Room && (self.w.hero.pos == d.pos || kpos == Some(d.pos) || self.monster_at(d.pos).is_some()) {
            return false;
        }
        let room = self.mon(k).and_then(|m| m.shopkeeper().map(|s| s.room));
        room.is_some_and(|r| self.shops_at(d.pos).contains(&r))
    }

    /// `repair_damage()`: put the wall or door back and push whatever lies
    /// in the gap into the shop. Returns whether anything was fixed.
    fn repair(&mut self, k: MonsterId, d: ShopDamage, quiet: bool) -> bool {
        let p = d.pos;
        let now = self.lvl().terrain(p);
        let fixed = match (now, d.terrain) {
            (Terrain::Door(s), Terrain::Door(_)) => !matches!(s, DoorState::NoDoor | DoorState::Broken),
            (a, b) => a == b,
        };
        if d.terrain == Terrain::Room || fixed {
            return false;
        }
        let restored = if matches!(d.terrain, Terrain::Door(_)) { Terrain::Door(DoorState::Closed) } else { d.terrain };
        let room = self.mon(k).and_then(|m| m.shopkeeper().map(|s| s.room));
        let inside: Vec<Pos> = p.neighbors().filter(|q| room.is_some_and(|r| self.lvl().room_at(*q) == Some(r)) && self.lvl().terrain(*q).is_walkable()).collect();
        for o in self.lvl().objects_at(p).to_vec() {
            if self.is_kind(o, "BOULDER") || self.is_kind(o, "ROCK") {
                self.destroy_object(o);
                continue;
            }
            let to = if inside.is_empty() { self.mon(k).map_or(p, |m| m.pos) } else { inside[self.rng().rn2(inside.len() as i32) as usize] };
            self.place_here(o, to);
        }
        self.lvl_mut().set_terrain(p, restored);
        self.event(crate::event::GameEvent::TerrainChanged { pos: p, terrain: restored });
        self.update_vision();
        if quiet {
            return true;
        }
        if self.can_see(p) {
            self.msg(if matches!(restored, Terrain::Door(_)) { "Suddenly, the shop door reappears!" } else { "Suddenly, a section of the wall closes up!" });
        } else if restored.is_wall() {
            if room.is_some_and(|r| self.lvl().room_at(self.w.hero.pos) == Some(r)) {
                self.msg("You feel more claustrophobic than before.");
            } else if !self.hero_has(nethack_content::Property::Deaf) && self.rng().rn2(10) == 0 {
                self.msg("The dungeon acoustics noticeably change.");
            }
        }
        true
    }

    /// `shk_fixes_damage()`: on its move, a shopkeeper fixes one broken
    /// spot of its shop.
    pub(crate) fn shk_fixes_damage(&mut self, k: MonsterId) {
        let list = self.lvl().damage.clone();
        let Some(i) = list.iter().position(|d| self.repairable(d, k)) else { return };
        let d = list[i];
        let close = self.mon(k).is_some_and(|m| m.pos.dist2(self.w.hero.pos) <= 16);
        if self.can_see_monster(k) {
            self.msg(format!("{} whispers {}.", self.keeper_name(k), if close { "an incantation" } else { "something" }));
        } else if close && !self.hero_has(nethack_content::Property::Deaf) {
            self.msg("You hear someone muttering an incantation.");
        }
        self.repair(k, d, false);
        self.lvl_mut().damage.remove(i);
    }

    /// `fix_shop_damage()`: repairs made while the hero was off the level.
    pub(crate) fn fix_shop_damage(&mut self) {
        if self.lvl().damage.is_empty() {
            return;
        }
        let keepers: Vec<MonsterId> = self.monsters_here().into_iter().filter(|m| self.mon(*m).is_some_and(|x| x.is_shopkeeper())).collect();
        for k in keepers {
            if self.shk_impaired(k) {
                continue;
            }
            let list = self.lvl().damage.clone();
            let mut keep = Vec::new();
            for d in list {
                if self.repairable(&d, k) {
                    self.repair(k, d, true);
                } else {
                    keep.push(d);
                }
            }
            self.lvl_mut().damage = keep;
        }
    }
}
