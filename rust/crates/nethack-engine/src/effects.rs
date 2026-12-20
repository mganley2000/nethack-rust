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
use crate::world::{DoorState, LevelKey, Terrain, TrapKind};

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

    /// Teleport within the level (`tele()` / `scrolltele()`). False if the
    /// level forbids it. With teleport control, a blessed scroll, or wizard
    /// mode, and not stunned, this asks for a square.
    pub(crate) fn teleport_hero(&mut self) -> bool {
        self.scrolltele(false)
    }

    /// `scrolltele()`: same-level teleport, optionally from a scroll.
    pub(crate) fn scrolltele(&mut self, blessed_scroll: bool) -> bool {
        if self.teleport_blocked() {
            self.msg("A mysterious force prevents you from teleporting!");
            return false;
        }
        let tower_level = matches!(self.lvl().special.as_deref(), Some("wizard1" | "wizard2" | "wizard3"));
        if (self.hero_has_amulet() || tower_level) && self.rng().rn2(3) == 0 {
            self.msg("You feel disoriented for a moment.");
            return false;
        }
        let controlled = (self.hero_has(Property::TeleportControl) || blessed_scroll || self.w.flags.wizard_mode) && !self.stunned();
        if controlled {
            if self.w.helpless > 0 {
                self.msg("Being unconscious, you cannot control your teleport.");
            } else {
                self.ask(
                    crate::command::Prompt {
                        text: "Where do you want to be teleported?".into(),
                        kind: crate::command::PromptKind::Position { start: self.w.hero.pos },
                    },
                    crate::asks::PendingEffect::TeleportHere,
                );
                return true;
            }
        }
        self.random_same_level_teleport();
        true
    }

    /// Answer to `Where do you want to be teleported?`. Cancel stays put.
    pub(crate) fn answer_teleport_here(&mut self, dest: Option<Pos>) {
        let Some(p) = dest else { return };
        if self.teleok_hero(p) {
            self.land_same_level_teleport(p);
        } else {
            self.msg("Sorry...");
            self.random_same_level_teleport();
        }
    }

    /// `teleok()` for the hero: walkable, no blocking trap, no other monster.
    fn teleok_hero(&self, p: Pos) -> bool {
        if !p.is_ok() {
            return false;
        }
        if let Some(trap) = self.lvl().trap_at(p) {
            let pit_or_hole = matches!(trap.kind, TrapKind::Pit | TrapKind::SpikedPit | TrapKind::Hole | TrapKind::TrapDoor);
            let trap_ok = trap.kind == TrapKind::VibratingSquare || (pit_or_hole && (self.levitating() || self.flying()));
            if !trap_ok {
                return false;
            }
        }
        if !self.lvl().terrain(p).is_walkable() {
            return false;
        }
        if p != self.w.hero.pos && self.monster_at(p).is_some() {
            return false;
        }
        self.lvl().tele_jump_ok(self.w.hero.pos, p)
    }

    fn random_same_level_teleport(&mut self) {
        let from = self.w.hero.pos;
        let to = self.teleport_spot(from, |l, p| l.is_empty_floor(p) && l.trap_at(p).is_none()).unwrap_or(from);
        self.land_same_level_teleport(to);
    }

    /// `teleds(..., TELEDS_TELEPORT)`: arrive and, when verbose, say so.
    fn land_same_level_teleport(&mut self, to: Pos) {
        let from = self.w.hero.pos;
        self.w.hero.pos = to;
        self.ball_follows();
        self.w.hero.trapped = None;
        self.event(GameEvent::HeroMoved { from, to });
        self.hero_crossed(from, to);
        self.update_vision();
        let place = if from == to { "the same" } else { "a different" };
        self.msg(format!("You materialize in {place} location!"));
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

    /// `level_tele()`. With teleport control (and not stunned) this asks
    /// `To what level do you want to teleport?`; otherwise it hops nearby.
    pub(crate) fn level_teleport_hero(&mut self) {
        if self.hero_has_amulet() || self.in_endgame() || self.lvl().flags.sokoban {
            self.msg("You feel very disoriented for a moment.");
            return;
        }
        if self.hero_has(Property::TeleportControl) && !self.stunned() {
            self.ask(
                crate::command::Prompt {
                    text: "To what level do you want to teleport?".into(),
                    kind: crate::command::PromptKind::Text,
                },
                crate::asks::PendingEffect::LevelTeleport { tries: 0 },
            );
            return;
        }
        self.random_level_teleport();
    }

    /// Uncontrolled hop: a random nearby level of this dungeon.
    fn random_level_teleport(&mut self) {
        let here = self.here();
        let levels = self.w.dungeon.info(here.dungeon).map_or(1, |d| d.levels as i32);
        let top = (here.level as i32 - 3).max(1);
        let bottom = (here.level as i32 + 3).min(levels);
        let choices: Vec<i32> = (top..=bottom).filter(|l| *l != here.level as i32).collect();
        let Some(&dest) = self.rng().choose(&choices) else {
            self.msg("You shudder for a moment.");
            return;
        };
        self.arrive_level_teleport(LevelKey::new(here.dungeon, dest as u8));
    }

    fn arrive_level_teleport(&mut self, dest: LevelKey) {
        if dest == self.here() {
            self.msg("You shudder for a moment.");
            return;
        }
        // `goto_level()` delivers the deferred teleport line before shop-leave
        // messages (`maybe_lvltport_feedback()`).
        self.msg("You materialize on a different level!");
        self.change_level(dest, Arrival::Random);
    }

    /// Answer to the teleport-control destination prompt (`level_tele()`).
    pub(crate) fn answer_level_teleport(&mut self, raw: &str, tries: u8) {
        let t = raw.trim();
        if t == "*" {
            self.random_level_teleport();
            return;
        }
        if self.confused() {
            let luck = self.luck();
            if self.rng().rnl(5, luck) != 0 {
                self.msg("Oops...");
                self.random_level_teleport();
                return;
            }
        }
        if t.is_empty() {
            self.retry_level_teleport(tries);
            return;
        }
        if let Some(dest) = self.level_teleport_named(t) {
            self.arrive_level_teleport(dest);
            return;
        }
        let parsed = t.parse::<i32>().ok().or_else(|| {
            let mut rest = t;
            if rest.starts_with('+') {
                rest = &rest[1..];
            }
            rest.parse::<i32>().ok()
        });
        let Some(mut newlev) = parsed else {
            self.retry_level_teleport(tries);
            return;
        };
        if newlev == 0 {
            self.retry_level_teleport(tries);
            return;
        }
        if newlev < 0 {
            self.msg("You shudder for a moment.");
            return;
        }
        let here = self.here();
        if self.w.dungeon.info(here.dungeon).is_some_and(|d| d.name == "The Quest") {
            if let Some(info) = self.w.dungeon.info(here.dungeon) {
                newlev += info.depth_start - 1;
            }
        }
        if self.w.dungeon.info(here.dungeon).is_some_and(|d| d.hellish) && !self.w.flags.invoked {
            if let Some(info) = self.w.dungeon.info(here.dungeon) {
                let deepest = info.depth_start + info.levels as i32 - 1;
                if newlev >= deepest {
                    newlev = deepest - 1;
                    self.msg("Sorry...");
                }
            }
        }
        let dest = if self.w.dungeon.info(here.dungeon).is_some_and(|d| d.name == "The Dungeons of Doom") {
            let info = self.w.dungeon.info(here.dungeon).expect("doom");
            if newlev >= info.depth_start + info.levels as i32 {
                self.w.dungeon.find_hell()
            } else {
                self.w.dungeon.get_level(here, newlev)
            }
        } else {
            self.w.dungeon.get_level(here, newlev)
        };
        match dest {
            Some(k) if k != here => self.arrive_level_teleport(k),
            Some(_) => self.msg("You can't get there from here."),
            None => self.msg("You shudder for a moment."),
        }
    }

    fn retry_level_teleport(&mut self, tries: u8) {
        if tries + 1 >= 10 {
            self.random_level_teleport();
            return;
        }
        self.ask(
            crate::command::Prompt {
                text: "To what level do you want to teleport? [type a number or name]".into(),
                kind: crate::command::PromptKind::Text,
            },
            crate::asks::PendingEffect::LevelTeleport { tries: tries + 1 },
        );
    }

    /// `lev_by_name()`: oracle, castle, valley, delphi, gehennom/hell, …
    /// Names of specials that exist in this game are accepted even if the
    /// hero has not visited them yet, so a controlled hop can target them.
    fn level_teleport_named(&self, nam: &str) -> Option<LevelKey> {
        let mut nam = nam.trim();
        if nam.len() >= 4 && nam[..4].eq_ignore_ascii_case("the ") {
            nam = nam[4..].trim_start();
        }
        let lower = nam.to_ascii_lowercase();
        let nam = lower.strip_suffix(" level").unwrap_or(&lower);
        let nam = match nam {
            "delphi" => "oracle",
            "gehennom" | "hell" => "valley",
            "minetown" | "mine town" | "town" => "minetn",
            other => other,
        };
        let here = self.here();
        let key = self.w.dungeon.find_special(nam).or_else(|| {
            let d = self.w.dungeon.dungeon_named(&format!("The {nam}"))
                .or_else(|| self.w.dungeon.dungeon_named(nam))?;
            Some(LevelKey::new(d, self.w.dungeon.info(d)?.entry.max(1)))
        })?;
        if self.level_teleport_in_branch(here, key) {
            Some(key)
        } else {
            None
        }
    }

    /// Main dungeon and Gehennom can reach each other; other branches stay put.
    fn level_teleport_in_branch(&self, from: LevelKey, to: LevelKey) -> bool {
        if from.dungeon == to.dungeon {
            return true;
        }
        let name = |d| self.w.dungeon.info(d).map(|i| i.name.as_str());
        matches!(
            (name(from.dungeon), name(to.dungeon)),
            (Some("The Dungeons of Doom"), Some("Gehennom")) | (Some("Gehennom"), Some("The Dungeons of Doom"))
        )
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
