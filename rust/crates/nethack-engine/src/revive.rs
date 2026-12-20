//! Bringing corpses back (`revive()`, `unturn_dead()`, `unturn_you()` in
//! `src/zap.c`): wands of undead turning and the turn undead spell.

use nethack_content::{GenFlag, MonFlag, MonsterClass, MonsterKind, Property};

use crate::entity::{Monster, ObjLoc};
use crate::game::Game;
use crate::gen::MakeOpts;
use crate::geom::Pos;
use crate::ids::{MonsterId, ObjectId};
use crate::naming::{an, capitalize};
use crate::world::Terrain;

/// `cant_revive()`: species that come back as something else.
const ZOMBIFIED: &[&str] = &["GUARD", "HIGH_CLERIC", "ALIGNED_CLERIC", "ANGEL"];

impl Game {
    /// Where a corpse is, through any containers, and the container
    /// directly holding it.
    fn corpse_site(&self, corpse: ObjectId) -> Option<(Pos, Option<ObjectId>, usize)> {
        let here = self.here();
        let mut loc = self.obj(corpse)?.loc;
        let mut holder = None;
        let mut nesting = 0;
        while let ObjLoc::Contained(c) = loc {
            holder.get_or_insert(c);
            nesting += 1;
            loc = self.obj(c)?.loc;
        }
        let pos = match loc {
            ObjLoc::Floor { level, pos } | ObjLoc::Buried { level, pos } if level == here => pos,
            ObjLoc::Hero => self.w.hero.pos,
            ObjLoc::Monster(m) => self.mon(m).filter(|mm| mm.level == here)?.pos,
            _ => return None,
        };
        Some((pos, holder, nesting))
    }

    /// "your", "the", or "the kobold's", for the corpse's owner.
    fn corpse_owner(&self, corpse: ObjectId) -> String {
        match self.obj(corpse).map(|o| o.loc) {
            Some(ObjLoc::Hero) => "your".into(),
            Some(ObjLoc::Monster(m)) => crate::naming::possessive(&self.mon_nam(m)),
            _ => "the".into(),
        }
    }

    /// `revive()`: one corpse from the stack comes back to life. Returns
    /// the monster, or `None` (leaving the corpse) if it cannot. `by_hero`
    /// shows the corpse glowing.
    pub(crate) fn revive(&mut self, corpse: ObjectId, by_hero: bool) -> Option<MonsterId> {
        let o = self.obj(corpse).cloned()?;
        if self.cat.object(o.kind).id != "CORPSE" {
            return None;
        }
        let species = o.corpse_of?;
        let (mut pos, holder, nesting) = self.corpse_site(corpse)?;
        if let Some(c) = holder {
            let blocked = self.obj(c).is_some_and(|b| b.locked) || nesting > 2 || self.is_kind(c, "STATUE") || (self.is_kind(c, "BAG_OF_HOLDING") && self.rng().rn2(40) != 0);
            if blocked {
                return None;
            }
        }
        if self.monster_at(pos).is_some() || pos == self.w.hero.pos {
            pos = self.free_spot_near(pos)?;
        }
        let def = self.cat.monster(species).clone();
        let in_water = matches!(self.lvl().terrain(pos), Terrain::Pool | Terrain::Moat | Terrain::Water);
        if def.class == MonsterClass::Eel && !in_water {
            if self.can_see(pos) {
                self.msg(format!("The {} twitches feebly.", self.xname(corpse)));
            }
            return None;
        }
        if self.w.genocided.contains(&species) {
            return None;
        }
        let zombie = ZOMBIFIED.contains(&def.id.as_str());
        let kind: MonsterKind = if zombie { self.cat.monster_id("HUMAN_ZOMBIE")? } else { species };
        if self.cat.monster(kind).generated(GenFlag::Unique) {
            self.w.uniques_made.retain(|u| *u != kind);
        }
        let id = self.make_monster(kind, pos, MakeOpts { asleep: Some(false), peaceful: None, group: false, no_items: true, no_wait: true })?;
        if zombie {
            if let Some(m) = self.mon_mut(id) {
                m.hp = 100;
                m.hpmax = 100;
                m.speed_mod = crate::entity::SpeedMod::Fast;
            }
        } else if let Some(traits) = o.traits.clone() {
            self.montraits(id, *traits);
            if self.mon(id).is_some_and(|m| m.is_tame() && m.minion_align.is_none()) {
                self.wary_dog(id);
            }
        }
        if let Some(m) = self.mon_mut(id) {
            m.hidden = false;
            m.disguise = None;
        }
        if let Some(n) = o.name.clone().filter(|_| !self.cat.monster(kind).generated(GenFlag::Unique)) {
            if let Some(m) = self.mon_mut(id) {
                m.name = Some(n);
            }
        }
        if o.eaten > 0 {
            let full = def.nutrition.max(1) as i32;
            if let Some(m) = self.mon_mut(id) {
                m.hp = (m.hp * (full - o.eaten).max(0) / full).max(1);
            }
        }
        let one = if o.quantity > 1 { self.split_object(corpse, 1) } else { corpse };
        if by_hero && self.can_see(pos) {
            let of = if one != corpse { "one of " } else { "" };
            let what = if one != corpse { crate::naming::plural(&self.xname(corpse)) } else { self.xname(one) };
            self.msg(format!("{} glows iridescently.", capitalize(&format!("{of}{} {what}", self.corpse_owner(corpse)))));
        }
        self.destroy_object(one);
        Some(id)
    }

    /// `save_mtraits()`: what a corpse remembers of the monster it was.
    pub(crate) fn save_mtraits(&self, m: &Monster) -> Monster {
        let mut t = m.clone();
        t.inventory.clear();
        t.wielded = None;
        t.worn.clear();
        t.holding_hero = false;
        let base = self.cat.monster(m.kind).level;
        if t.hpmax <= base {
            t.hpmax = base + 1;
        }
        t.hp = t.hp.clamp(0, t.hpmax);
        t
    }

    /// `montraits()`: the newly made monster `id` takes on the saved
    /// traits, healed, with any drained levels partly restored.
    fn montraits(&mut self, id: MonsterId, mut t: Monster) {
        let Some(made) = self.mon(id).cloned() else { return };
        let base = self.cat.monster(made.kind).level;
        let mut fresh = made.clone();
        if fresh.mlevel < base {
            let target = self.rng().rnd(base + 1);
            if target > fresh.mlevel {
                while fresh.mlevel < target {
                    fresh.mlevel += 1;
                    fresh.hpmax += self.rng().rnd(8);
                }
                t.mlevel = fresh.mlevel;
            }
        }
        t.hpmax = t.hpmax.max(fresh.hpmax);
        t.hp = t.hpmax;
        t.level = made.level;
        t.pos = made.pos;
        t.inventory = made.inventory;
        t.wielded = made.wielded;
        t.worn = made.worn;
        t.flee = made.flee;
        t.hidden = made.hidden;
        t.disguise = made.disguise;
        t.weapon_check = made.weapon_check;
        t.hero_seen_at = None;
        t.trapped = None;
        t.asleep = false;
        t.frozen = 0;
        t.holding_hero = false;
        let seducer = self.cat.monster(t.kind).attacks.iter().any(|a| a.ad == nethack_content::DamageType::Seduce);
        if !seducer {
            t.cancelled = false;
        }
        t.blinded = 0;
        t.stunned = false;
        t.confused = false;
        if let Some(m) = self.mon_mut(id) {
            *m = t;
        }
    }

    /// `wary_dog()` for a pet back from the dead: one the hero killed or
    /// abused turns on the hero, and any may go wild.
    fn wary_dog(&mut self, id: MonsterId) {
        let Some(m) = self.mon(id).cloned() else { return };
        let Some(tame) = m.tame else { return };
        let (new_tame, peaceful) = if m.killed_by_hero || m.abuse > 2 {
            (None, (0..10).contains(&m.abuse) && self.rng().rn2(m.abuse + 1) == 0)
        } else {
            match self.rng().rn2(tame + 1) {
                0 => (None, self.rng().rn2(2) != 0),
                t => (Some(t), m.peaceful),
            }
        };
        let turn = self.w.turn;
        if let Some(mm) = self.mon_mut(id) {
            mm.tame = new_tame;
            if new_tame.is_some() {
                mm.killed_by_hero = false;
                mm.abuse = 0;
                mm.pet_food_turn = turn + 500;
            } else {
                mm.peaceful = peaceful;
            }
        }
    }

    /// `unturn_dead()`: corpses carried by `who` (the hero for `None`)
    /// come alive. Returns how many did.
    pub(crate) fn unturn_dead(&mut self, who: Option<MonsterId>, by_hero: bool) -> usize {
        let items = match who {
            None => self.w.hero.inventory.clone(),
            Some(m) => self.mon(m).map(|mm| mm.inventory.clone()).unwrap_or_default(),
        };
        let sees = who.is_none_or(|m| self.can_see_monster(m));
        let mut n = 0;
        for o in items {
            if !self.is_kind(o, "CORPSE") {
                continue;
            }
            let Some(species) = self.obj(o).and_then(|x| x.corpse_of) else { continue };
            let several = self.obj(o).is_some_and(|x| x.quantity > 1);
            let owner = self.corpse_owner(o);
            let name = self.xname(o);
            let glows = by_hero && self.can_see(self.corpse_site(o).map_or(self.w.hero.pos, |s| s.0));
            let Some(m) = self.revive(o, by_hero) else { continue };
            n += 1;
            let new = self.mon(m).map(|mm| mm.kind).unwrap_or(species);
            let def = self.cat.monster(new);
            let verb = if def.has(MonFlag::Undead) || def.class == MonsterClass::Golem { "reanimates" } else { "comes alive" };
            let changed = if new != species { format!(" as {}", an(&def.name)) } else { String::new() };
            if sees {
                let who = if glows {
                    "It".to_string()
                } else if several {
                    format!("One of {owner} {name}")
                } else {
                    capitalize(&format!("{owner} {name}"))
                };
                self.msg(format!("{who} suddenly {verb}{changed}!"));
            } else if self.can_see_monster(m) {
                self.msg(format!("{} suddenly appears!", capitalize(&an(&self.species_name(m)))));
            }
        }
        n
    }

    /// `unturn_you()`: the hero is hit by undead turning.
    pub(crate) fn unturn_you(&mut self, by_hero: bool) {
        self.unturn_dead(None, by_hero);
        let undead = self.w.hero.polymorph.as_ref().is_some_and(|f| self.cat.monster(f.kind).has(MonFlag::Undead));
        if undead {
            let more = if self.hero_has(Property::Stunned) { "even more " } else { "" };
            self.msg(format!("You feel frightened and {more}stunned."));
            let t = self.rng().rnd(30);
            self.w.hero.props.add_timeout(Property::Stunned, t);
        } else {
            self.msg("You shudder in dread.");
        }
    }

    /// `bhito()` for undead turning: corpses on the floor at `p` come back.
    /// Returns whether any did.
    pub(crate) fn revive_corpses_at(&mut self, p: Pos) -> bool {
        let corpses: Vec<ObjectId> = self.lvl().objects_at(p).iter().copied().filter(|o| self.is_kind(*o, "CORPSE")).collect();
        let mut any = false;
        for c in corpses {
            let name = self.xname(c);
            let Some(m) = self.revive(c, true) else { continue };
            any = true;
            if self.can_see(p) {
                if self.can_see_monster(m) {
                    let who = if self.mon(m).is_some_and(|mm| mm.is_tame()) { format!("your {}", self.species_name(m)) } else { self.mon_nam(m) };
                    self.msg(format!("{} is resurrected!", capitalize(&who)));
                } else {
                    self.msg(format!("The {name} disappears."));
                }
            } else if self.cat.roles[self.w.hero.role].name == "Healer" && !self.hero_has(Property::Deaf) {
                self.msg(format!("You hear {} reviving.", an(&name)));
            }
        }
        any
    }
}
