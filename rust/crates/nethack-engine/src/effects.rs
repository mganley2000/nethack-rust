//! Outcomes shared by potions, scrolls, wands, and spells: healing,
//! identification, teleporting, detection, lighting, and the like.

use nethack_content::{ObjectClass, Property};

use crate::action::Arrival;
use crate::entity::Buc;
use crate::event::GameEvent;
use crate::game::Game;
use crate::gen::MakeOpts;
use crate::geom::Pos;
use crate::ids::{MonsterId, ObjectId};
use crate::world::{DoorState, LevelKey, Terrain};

impl Game {
    /// `makeknown()`: the hero now knows this object's type.
    pub(crate) fn learn_type(&mut self, id: ObjectId) {
        if let Some(k) = self.otyp(id) {
            self.w.discoveries.learn(k);
        }
    }

    /// Everything about one object becomes known (scroll of identify).
    pub(crate) fn identify(&mut self, id: ObjectId) {
        self.learn_type(id);
        if let Some(o) = self.obj_mut(id) {
            o.known = true;
            o.buc_known = true;
            o.desc_known = true;
        }
    }

    pub(crate) fn fully_identified(&self, id: ObjectId) -> bool {
        let Some(o) = self.obj(id) else { return true };
        self.w.discoveries.is_known(&self.cat, o.kind) && o.buc_known && (o.known || !self.cat.object(o.kind).charged)
    }

    /// `healup()`: restore `amount` hit points; overflow raises the maximum
    /// by up to `max_gain`.
    pub(crate) fn heal_hero(&mut self, amount: i32, max_gain: i32, cure_blind: bool, cure_sick: bool) {
        let h = &mut self.w.hero;
        if let Some(f) = h.polymorph.as_mut() {
            f.hp += amount;
            if f.hp > f.hpmax {
                f.hpmax += max_gain;
                f.hp = f.hpmax;
            }
        } else {
            h.hp += amount;
            if h.hp > h.hpmax {
                h.hpmax += max_gain;
                h.hp = h.hpmax;
            }
        }
        if cure_blind {
            h.props.set_timeout(Property::Blinded, 0);
        }
        if cure_sick {
            h.props.set_timeout(Property::Vomiting, 0);
            self.make_sick(0, true, crate::hero::SICK_VOMITABLE | crate::hero::SICK_NONVOMITABLE);
        }
    }

    /// Remove curses from worn and wielded items, or from everything.
    pub(crate) fn uncurse_items(&mut self, everything: bool) {
        let worn = self.w.hero.equipment.all();
        let inv = self.w.hero.inventory.clone();
        for id in inv {
            let loadstone = self.is_kind(id, "LOADSTONE");
            if everything || worn.contains(&id) || loadstone {
                if let Some(o) = self.obj_mut(id) {
                    if o.buc == Buc::Cursed {
                        o.buc = Buc::Uncursed;
                    }
                }
            }
        }
    }

    /// `noteleport_level()`: the level forbids teleporting, or a wand of
    /// stasis is in effect.
    pub(crate) fn teleport_blocked(&self) -> bool {
        self.lvl().flags.no_teleport || self.lvl().flags.stasis_until >= self.w.turn
    }

    /// Teleport within the level (`tele()`). False if the level forbids it.
    pub(crate) fn teleport_hero(&mut self) -> bool {
        if self.teleport_blocked() {
            self.msg("A mysterious force prevents you from teleporting!");
            return false;
        }
        let tower_level = matches!(self.lvl().special.as_deref(), Some("wizard1" | "wizard2" | "wizard3"));
        if (self.hero_has_amulet() || tower_level) && self.rng().rn2(3) == 0 {
            self.msg("You feel disoriented for a moment.");
            return false;
        }
        let from = self.w.hero.pos;
        let to = self.teleport_spot(from, |l, p| l.is_empty_floor(p) && l.trap_at(p).is_none()).unwrap_or(from);
        self.w.hero.pos = to;
        self.ball_follows();
        self.w.hero.trapped = None;
        self.event(GameEvent::HeroMoved { from, to });
        self.hero_crossed(from, to);
        self.update_vision();
        true
    }

    /// `safe_teleds()`: somewhere else on this level, even where teleporting
    /// is otherwise forbidden.
    pub(crate) fn teleport_hero_anywhere(&mut self) {
        let from = self.w.hero.pos;
        if let Some(to) = self.teleport_spot(from, |l, p| l.is_empty_floor(p) && l.trap_at(p).is_none()) {
            self.teleport_hero_fixed(to);
        }
    }

    /// `teleds()` to a trap's fixed destination; a monster there moves aside.
    pub(crate) fn teleport_hero_fixed(&mut self, to: Pos) {
        if let Some(m) = self.monster_at(to) {
            match self.free_spot_near(to) {
                Some(p) => self.move_monster(m, p),
                None => return,
            }
        }
        let from = self.w.hero.pos;
        self.w.hero.pos = to;
        self.ball_follows();
        self.w.hero.trapped = None;
        self.event(GameEvent::HeroMoved { from, to });
        self.hero_crossed(from, to);
        self.update_vision();
    }

    /// `level_tele()` without control: a random level near this one.
    pub(crate) fn level_teleport_hero(&mut self) {
        if self.teleport_blocked() || self.hero_has_amulet() || self.in_endgame() || self.lvl().flags.sokoban {
            self.msg("You feel very disoriented for a moment.");
            return;
        }
        let here = self.here();
        let levels = self.w.dungeon.info(here.dungeon).map_or(1, |d| d.levels as i32);
        let top = (here.level as i32 - 3).max(1);
        let bottom = (here.level as i32 + 3).min(levels);
        let choices: Vec<i32> = (top..=bottom).filter(|l| *l != here.level as i32).collect();
        let Some(&dest) = self.rng().choose(&choices) else {
            self.msg("You shudder for a moment.");
            return;
        };
        self.change_level(LevelKey::new(here.dungeon, dest as u8), Arrival::Random);
        // `schedule_goto` post_msg when verbose (the default):
        // "You materialize on a different level!"
        self.msg("You materialize on a different level!");
    }

    /// `litroom()`: light (or darken) the hero's room, or a patch around
    /// the hero outside rooms.
    pub(crate) fn light_area(&mut self, on: bool) {
        let hero = self.w.hero.pos;
        let room_idx = self.lvl().room_at(hero);
        let cells: Vec<Pos> = match room_idx.and_then(|r| self.lvl().rooms.get(r)) {
            Some(r) => Pos::all().filter(|p| r.contains_with_walls(*p)).collect(),
            None => Pos::all().filter(|p| p.dist2(hero) <= 25 && self.clear_line(hero, *p)).collect(),
        };
        let lvl = self.lvl_mut();
        if let Some(idx) = room_idx {
            lvl.rooms[idx].lit = on;
        }
        for p in cells {
            if let Some(c) = lvl.cells.get_mut(p) {
                c.lit = on;
            }
        }
        self.update_vision();
    }

    /// A hostile monster next to `near` (`makemon()` at `enexto()`).
    pub(crate) fn create_monster_near(&mut self, near: Pos) -> Option<MonsterId> {
        let spot = self.free_spot_near(near)?;
        let in_hell = self.w.dungeon.info(self.here().dungeon).is_some_and(|d| d.hellish);
        let kind = self.random_monster_kind(in_hell)?;
        let id = self.make_monster(kind, spot, MakeOpts::default())?;
        self.update_vision();
        Some(id)
    }

    /// Show every matching object on the level in the hero's map memory.
    /// Returns whether any were found.
    pub(crate) fn detect_objects(&mut self, wanted: impl Fn(&Game, ObjectId) -> bool) -> bool {
        let key = self.here();
        let mut found = Vec::new();
        for (p, pile) in self.lvl().objects.iter() {
            if let Some(&top) = pile.iter().find(|o| wanted(self, **o)) {
                if let Some(g) = self.object_glyph(top) {
                    found.push((p, g));
                }
            }
        }
        for (_, m) in self.w.monsters.iter().filter(|(_, m)| m.level == key) {
            if let Some(&o) = m.inventory.iter().find(|o| wanted(self, **o)) {
                if let Some(g) = self.object_glyph(o) {
                    found.push((m.pos, g));
                }
            }
        }
        let any = !found.is_empty();
        if let Some(l) = self.level_mut(key) {
            for (p, g) in found {
                l.memory[p].object = Some(g);
            }
        }
        any
    }

    pub(crate) fn object_is_class(&self, id: ObjectId, class: ObjectClass) -> bool {
        self.otyp(id).is_some_and(|k| self.cat.object(k).class == class)
    }

    /// `findit()`: reveal secret doors, passages, and traps within `radius`.
    pub(crate) fn reveal_hidden(&mut self, radius: i32) -> bool {
        let hero = self.w.hero.pos;
        let key = self.here();
        let mut found = false;
        for p in Pos::all().filter(|p| p.dist(hero) <= radius) {
            let t = match self.lvl().terrain(p) {
                Terrain::SecretDoor => Some(Terrain::Door(DoorState::Closed)),
                Terrain::SecretCorridor => Some(Terrain::Corridor),
                _ => None,
            };
            if let Some(t) = t {
                found = true;
                self.lvl_mut().set_terrain(p, t);
                self.event(GameEvent::TerrainChanged { pos: p, terrain: t });
                if let Some(l) = self.level_mut(key) {
                    l.memory[p].terrain = Some(t);
                }
            }
            let hidden = self.lvl().trap_at(p).filter(|t| !t.seen).map(|t| t.kind);
            if let Some(kind) = hidden {
                found = true;
                if let Some(l) = self.level_mut(key) {
                    if let Some(t) = l.trap_at_mut(p) {
                        t.seen = true;
                    }
                    l.memory[p].trap = Some(kind);
                }
            }
        }
        found
    }

    /// `rloc()`: move a monster to a random free spot on its level.
    pub(crate) fn teleport_monster(&mut self, id: MonsterId) {
        let hero = self.w.hero.pos;
        let from = self.mon(id).map_or(hero, |m| m.pos);
        let spot = self.teleport_spot(from, |l, p| l.is_empty_floor(p) && p != hero);
        if let Some(p) = spot {
            let from = self.mon(id).map_or(p, |m| m.pos);
            self.move_monster(id, p);
            self.event(GameEvent::MonsterMoved { id, from, to: p });
        }
    }

    /// `tamedog()` for taming magic. Shopkeepers and the like refuse.
    pub(crate) fn tame_monster(&mut self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id) else { return false };
        let def = self.cat.monster(m.kind);
        if m.is_tame() || m.is_shopkeeper() || def.generated(nethack_content::GenFlag::Unique) || def.has(nethack_content::MonFlag::Minion) {
            return false;
        }
        let turn = self.w.turn;
        if let Some(m) = self.mon_mut(id) {
            m.tame = Some(10);
            m.peaceful = true;
            m.flee = 0;
            m.asleep = false;
            m.pet_food_turn = turn + 1000;
        }
        true
    }

    /// Monsters in sight of the hero flee (scroll of scare monster).
    pub(crate) fn scare_visible_monsters(&mut self) -> usize {
        let mut n = 0;
        for id in self.monsters_here() {
            let close = self.mon(id).is_some_and(|m| self.can_see(m.pos));
            if close {
                let t = self.rng().rnd(10) + 10;
                if let Some(m) = self.mon_mut(id) {
                    if !m.is_tame() {
                        m.flee = m.flee.max(t);
                        m.asleep = false;
                        n += 1;
                    }
                }
            }
        }
        n
    }

    /// Monsters (`resist()` for magic): true if the monster shrugs it off.
    pub(crate) fn monster_resists(&mut self, id: MonsterId, attack_level: i32) -> bool {
        let Some(m) = self.mon(id) else { return true };
        let mr = self.cat.monster(m.kind).mr;
        let dlev = m.mlevel.clamp(1, 50);
        self.rng().rn2(100 + attack_level - dlev) < mr
    }

    /// Wiped out by genocide: every member of the species is gone.
    pub(crate) fn genocide(&mut self, kind: nethack_content::MonsterKind) -> usize {
        if !self.w.genocided.contains(&kind) {
            self.w.genocided.push(kind);
        }
        let victims: Vec<MonsterId> = self.w.monsters.iter().filter(|(_, m)| m.kind == kind).map(|(id, _)| id).collect();
        let n = victims.len();
        for v in victims {
            self.delete_monster(v, true);
        }
        n
    }
}
