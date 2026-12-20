//! Applying tools (`src/apply.c`, `src/dig.c`, `src/lock.c`).

use nethack_content::{Attribute, ObjectClass, Property};

use crate::action::{direction_prompt, Arrival};
use crate::command::{Prompt, PromptKind};
use crate::entity::Buc;
use crate::event::GameEvent;
use crate::game::{Act, Game, Occupation, OccupationKind};
use crate::gen::MakeOpts;
use crate::geom::{Aim, Pos};
use crate::ids::ObjectId;
use crate::naming::capitalize;
use crate::world::{DoorState, Terrain, TrapKind};

const LIGHTS: &[&str] = &["OIL_LAMP", "MAGIC_LAMP", "BRASS_LANTERN", "WAX_CANDLE", "TALLOW_CANDLE"];
const DIGGERS: &[&str] = &["PICK_AXE", "DWARVISH_MATTOCK"];
const LOCK_TOOLS: &[&str] = &["SKELETON_KEY", "LOCK_PICK", "CREDIT_CARD"];
const BAGS: &[&str] = &["SACK", "OILSKIN_SACK", "BAG_OF_HOLDING", "BAG_OF_TRICKS"];

impl Game {
    pub(crate) fn kind_id(&self, id: ObjectId) -> String {
        self.otyp(id).map(|k| self.cat.object(k).id.clone()).unwrap_or_default()
    }

    /// `doapply()`.
    pub(crate) fn apply(&mut self, item: Option<ObjectId>, aim: Option<Aim>, target: Option<ObjectId>) -> Act {
        let Some(id) = item else {
            return self.ask_item("What do you want to use or apply?", "use or apply", |g, id| {
                g.object_is_class(id, ObjectClass::Tool)
                    || g.object_is_class(id, ObjectClass::Wand)
                    || g.object_is_class(id, ObjectClass::Spbook)
                    || DIGGERS.contains(&g.kind_id(id).as_str())
                    || g.is_kind(id, "POT_OIL")
            });
        };
        if !self.carried(id) {
            return Act::Free;
        }
        let kind = self.kind_id(id);
        if self.object_is_class(id, ObjectClass::Wand) {
            return self.break_wand(id);
        }
        match kind.as_str() {
            "STETHOSCOPE" => self.use_stethoscope(id, aim),
            "EXPENSIVE_CAMERA" => self.use_camera(id, aim),
            "MAGIC_MARKER" => self.use_marker(id, target),
            "WAX_CANDLE" | "TALLOW_CANDLE" if self.candelabrum_for_candles().is_some() => {
                let c = self.candelabrum_for_candles().expect("candelabrum");
                self.offer_to_attach(id, c)
            }
            k if LIGHTS.contains(&k) => self.toggle_light(id),
            "POT_OIL" => self.light_potion(id),
            "BELL" | "BELL_OF_OPENING" => self.use_bell(id),
            "CANDELABRUM_OF_INVOCATION" => self.use_candelabrum(id),
            "UNICORN_HORN" => self.unicorn_horn(id),
            "TIN_WHISTLE" | "MAGIC_WHISTLE" if self.w.hero.in_water => {
                self.msg(format!("You blow bubbles through {}.", self.your_obj(id)));
                Act::Took
            }
            "TIN_WHISTLE" => {
                self.msg("You produce a high whistling sound.");
                self.wake_nearby(10);
                Act::Took
            }
            "MAGIC_WHISTLE" => self.magic_whistle(id),
            k if super::music::INSTRUMENTS.contains(&k) => self.play_instrument(id),
            k if DIGGERS.contains(&k) => match aim {
                None => Act::Ask(Prompt { text: "In what direction do you want to dig?".into(), kind: PromptKind::Direction { vertical: true } }),
                Some(a) => self.start_digging(id, a),
            },
            k if LOCK_TOOLS.contains(&k) => match aim {
                None => Act::Ask(direction_prompt("In what direction?")),
                Some(Aim::Dir(d)) => self.start_lock_picking(id, self.w.hero.pos.step(d)),
                Some(_) => {
                    self.msg("You can't reach that.");
                    Act::Free
                }
            },
            k if BAGS.contains(&k) => self.use_bag(id, target),
            "FIGURINE" => self.set_figurine(id),
            "TINNING_KIT" => self.use_tinning_kit(id, target),
            "BLINDFOLD" | "TOWEL" | "LENSES" => self.put_on(Some(id)),
            "MIRROR" if self.w.hero.in_water => {
                if !self.blind() {
                    self.msg(if self.hero_has(Property::Halluc) { "You give the fish a chance to fix their makeup." } else { "You reflect the murky water." });
                }
                Act::Took
            }
            "MIRROR" => {
                self.msg(if self.blind() { "You can't see your face." } else { "You look as ugly as ever." });
                Act::Took
            }
            _ if self.object_is_class(id, ObjectClass::Spbook) => self.flip_through_book(id),
            _ => {
                self.msg("Sorry, I don't know how to use that.");
                Act::Free
            }
        }
    }

    /// `use_unihorn()`: fix a few random ailments.
    fn unicorn_horn(&mut self, id: ObjectId) -> Act {
        let buc = self.obj(id).map_or(Buc::Uncursed, |o| o.buc);
        if buc == Buc::Cursed {
            match self.rng().rn2(6) {
                0 => {
                    let sick = self.w.hero.props.timed(Property::Sick);
                    let con = self.w.hero.attr(Attribute::Con);
                    let t = if sick > 0 { sick / 3 + 1 } else { self.rng().rn1(con, 20) };
                    self.make_sick(t, true, crate::hero::SICK_NONVOMITABLE);
                }
                1 => {
                    let t = self.rng().rnd(100);
                    self.w.hero.props.add_timeout(Property::Blinded, t);
                    self.msg("You can't see!");
                }
                2 => {
                    let t = self.rng().rnd(100);
                    self.w.hero.props.add_timeout(Property::Confusion, t);
                    self.msg("You feel confused.");
                }
                3 => {
                    let t = self.rng().rnd(100);
                    self.w.hero.props.add_timeout(Property::Stunned, t);
                    self.msg("You stagger...");
                }
                4 => {
                    let a = self.rng().rn2(6) as usize;
                    self.w.hero.attrs[a] = (self.w.hero.attrs[a] - 1).max(3);
                    self.msg("You feel worse.");
                }
                _ => {
                    let t = self.rng().rnd(100);
                    self.w.hero.props.add_timeout(Property::Halluc, t);
                    self.msg("Oh wow!  Everything looks so cosmic!");
                }
            }
            return Act::Took;
        }
        let mut ailments: Vec<Property> = [Property::Sick, Property::Blinded, Property::Halluc, Property::Vomiting, Property::Confusion, Property::Stunned]
            .into_iter()
            .filter(|p| self.w.hero.props.timed(*p) > 0)
            .collect();
        let sides = if buc == Buc::Blessed { 4 } else { 2 };
        let roll = self.rng().d(2, sides);
        let limit = self.rng().rn2(roll);
        let mut fixed = 0;
        self.w.rng.shuffle(&mut ailments);
        for p in ailments.into_iter().take(limit as usize) {
            self.w.hero.props.set_timeout(p, 0);
            fixed += 1;
            self.msg(match p {
                Property::Sick => "What a relief!",
                Property::Blinded => "Your vision clears.",
                Property::Halluc => "Everything looks so boring now.",
                Property::Vomiting => "You feel less nauseated now.",
                Property::Confusion => "You feel less confused now.",
                _ => "You feel a bit steadier now.",
            });
        }
        if fixed == 0 {
            self.msg("Nothing seems to happen.");
        }
        Act::Took
    }

    fn wake_nearby(&mut self, radius: i32) {
        let hero = self.w.hero.pos;
        for m in self.monsters_here() {
            if self.mon(m).is_some_and(|mm| mm.pos.dist(hero) <= radius) {
                self.wake_monster(m);
            }
        }
    }

    fn magic_whistle(&mut self, id: ObjectId) -> Act {
        self.msg("You produce a strange whistling sound.");
        if self.lvl().flags.stasis_until >= self.w.turn {
            return Act::Took;
        }
        let pets: Vec<_> = self.monsters_here().into_iter().filter(|m| self.mon(*m).is_some_and(|mm| mm.is_tame())).collect();
        let cursed = self.obj(id).is_some_and(|o| o.buc == Buc::Cursed);
        let mut moved = false;
        for p in pets {
            if cursed {
                self.teleport_monster(p);
            } else if let Some(spot) = self.free_spot_near(self.w.hero.pos) {
                let from = self.mon(p).map_or(spot, |m| m.pos);
                self.move_monster(p, spot);
                self.event(GameEvent::MonsterMoved { id: p, from, to: spot });
            }
            moved = true;
        }
        if moved {
            self.learn_type(id);
        }
        Act::Took
    }

    /// `use_pick_axe()`.
    fn start_digging(&mut self, tool: ObjectId, aim: Aim) -> Act {
        if self.w.hero.equipment.weapon != Some(tool) {
            if let Some(w) = self.w.hero.equipment.weapon.filter(|w| self.welded(*w)) {
                self.msg(format!("{} is welded to your hand!", capitalize(&self.your_obj(w))));
                return Act::Free;
            }
            if self.w.hero.equipment.swap_weapon == Some(tool) {
                self.w.hero.equipment.swap_weapon = None;
            }
            if self.w.hero.equipment.quiver == Some(tool) {
                self.w.hero.equipment.quiver = None;
            }
            self.w.hero.equipment.weapon = Some(tool);
            self.msg(format!("You are now wielding {}.", self.the_obj(tool)));
        }
        if self.w.hero.in_water {
            self.msg("Turbulence torpedoes your digging attempts.");
            return Act::Took;
        }
        let hero = self.w.hero.pos;
        let (target, down) = match aim {
            Aim::Up => {
                self.msg("You can't reach the ceiling.");
                return Act::Took;
            }
            Aim::Down | Aim::Myself => (hero, true),
            Aim::Dir(d) => (hero.step(d), false),
        };
        if down {
            let t = self.lvl().terrain(hero);
            if matches!(t, Terrain::Stairs { .. } | Terrain::Ladder { .. }) {
                self.msg("The stairs are too hard to dig in.");
                return Act::Took;
            }
            if matches!(t, Terrain::Altar | Terrain::Throne | Terrain::Fountain | Terrain::Sink) || self.lvl().flags.hard_floor {
                self.msg(format!("The {} here is too hard to dig in.", if t.is_floor() { "floor" } else { t.description() }));
                return Act::Took;
            }
            self.msg("You start digging downward.");
        } else {
            let t = self.lvl().terrain(target);
            let boulder = self.boulder_at(target).is_some();
            let diggable = matches!(t, Terrain::Stone | Terrain::Wall(_) | Terrain::SecretDoor | Terrain::SecretCorridor | Terrain::Tree);
            if !boulder && !diggable {
                self.msg(format!("You swing {} through thin air.", self.your_obj(tool)));
                return Act::Took;
            }
            if self.lvl().cells.get(target).is_some_and(|c| c.nondiggable) {
                self.msg(format!("The {} here is too hard to dig in.", t.description()));
                return Act::Took;
            }
            self.msg(if boulder { "You hit the boulder with all your might." } else { "You start digging." });
        }
        self.w.occupation = Some(Occupation { kind: OccupationKind::Digging { target, down, effort: 0 }, turns_left: 500 });
        if self.dig_tick() {
            self.w.occupation = None;
        }
        Act::Took
    }

    /// One turn of `dig()`. Returns true when finished.
    pub(crate) fn dig_tick(&mut self) -> bool {
        let Some(OccupationKind::Digging { target, down, effort }) = self.w.occupation.as_ref().map(|o| o.kind.clone()) else { return true };
        let Some(tool) = self.w.hero.equipment.weapon.filter(|w| DIGGERS.contains(&self.kind_id(*w).as_str())) else { return true };
        if !down && target.dist(self.w.hero.pos) != 1 {
            return true;
        }
        let o = self.obj(tool).cloned().expect("digging tool");
        let mut gain = 10 + self.rng().rn2(5) + self.hit_bonus_from_stats() + o.spe - o.eroded as i32 + self.damage_bonus_from_str();
        if self.cat.races[self.w.hero.race].noun == "dwarf" {
            gain *= 2;
        }
        let effort = effort + gain.max(1);
        if let Some(occ) = self.w.occupation.as_mut() {
            occ.kind = OccupationKind::Digging { target, down, effort };
        }
        if down {
            if effort > 250 {
                self.dig_through_floor();
                return true;
            }
            if effort > 50 && self.lvl().trap_at(target).is_none() {
                let grave = self.lvl().terrain(target) == Terrain::Grave;
                self.lvl_mut().add_trap(TrapKind::Pit, target);
                if let Some(t) = self.lvl_mut().trap_at_mut(target) {
                    t.seen = true;
                }
                self.msg("You dig a pit in the floor.");
                if grave {
                    self.dig_up_grave(target);
                }
                self.unearth_objects(target);
            }
            return false;
        }
        if effort <= 100 {
            return false;
        }
        if let Some(b) = self.boulder_at(target) {
            self.destroy_object(b);
            let rock = self.kind_of("ROCK");
            let r = self.make_object(rock, false);
            let n = self.rng().rn1(60, 7);
            if let Some(x) = self.obj_mut(r) {
                x.quantity = n;
            }
            self.place_here(r, target);
            self.msg("The boulder falls apart.");
            return true;
        }
        let maze = self.lvl().flags.maze_like;
        let was = self.lvl().terrain(target);
        let (new, text) = match was {
            Terrain::Tree => (Terrain::Room, "You cut down the tree."),
            Terrain::Wall(_) | Terrain::SecretDoor => {
                (if maze { Terrain::Room } else { Terrain::Door(DoorState::NoDoor) }, "You make an opening in the wall.")
            }
            _ => (Terrain::Corridor, "You succeed in cutting away some rock."),
        };
        self.lvl_mut().set_terrain(target, new);
        self.event(GameEvent::TerrainChanged { pos: target, terrain: new });
        self.msg(text);
        self.update_vision();
        if was.is_wall() {
            let cost = 10 * self.str_score() as i64;
            self.shop_damage(target, was, cost);
            self.pay_for_damage("damage", false);
        }
        true
    }

    fn dig_through_floor(&mut self) {
        let here = self.here();
        let pos = self.w.hero.pos;
        self.lvl_mut().remove_trap(pos);
        match self.w.dungeon.below(here) {
            Some(dest) => {
                self.lvl_mut().add_trap(TrapKind::Hole, pos);
                self.msg("You dig a hole through the floor.");
                self.msg("You fall through...");
                self.w.occupation = None;
                self.change_level(dest, Arrival::Falling);
            }
            None => {
                self.lvl_mut().add_trap(TrapKind::Pit, pos);
                self.msg("The floor here is too hard to dig in.");
            }
        }
    }

    /// `pick_lock()` on a door.
    fn start_lock_picking(&mut self, tool: ObjectId, at: Pos) -> Act {
        let kind = self.kind_id(tool);
        let Terrain::Door(state) = self.lvl().terrain(at) else {
            self.msg("You see no door there.");
            return Act::Free;
        };
        let lock = match state {
            DoorState::Locked => false,
            DoorState::Closed if kind == "CREDIT_CARD" => {
                self.msg("You can't lock a door with a credit card.");
                return Act::Free;
            }
            DoorState::Closed => true,
            DoorState::Open => {
                self.msg("You cannot lock an open door.");
                return Act::Free;
            }
            _ => {
                self.msg("This doorway has no door.");
                return Act::Free;
            }
        };
        let dex = self.w.hero.attr(Attribute::Dex);
        let rogue = self.cat.roles[self.w.hero.role].name == "Rogue";
        let mut chance = match kind.as_str() {
            "CREDIT_CARD" => 2 * dex + if rogue { 20 } else { 0 },
            "LOCK_PICK" => 3 * dex + if rogue { 30 } else { 0 },
            _ => 70 + dex,
        };
        if self.obj(tool).is_some_and(|o| o.buc == Buc::Cursed) {
            chance /= 2;
        }
        self.w.occupation = Some(Occupation { kind: OccupationKind::PickingLock { target: at, lock, chance }, turns_left: 50 });
        Act::Took
    }

    /// One turn of `picklock()`.
    pub(crate) fn pick_lock_tick(&mut self, target: Pos, lock: bool, chance: i32) -> bool {
        if target.dist(self.w.hero.pos) != 1 {
            return true;
        }
        self.exercise(Attribute::Dex, true);
        if self.rng().rn2(100) >= chance {
            return false;
        }
        let t = Terrain::Door(if lock { DoorState::Locked } else { DoorState::Closed });
        self.lvl_mut().set_terrain(target, t);
        self.event(GameEvent::TerrainChanged { pos: target, terrain: t });
        self.msg(if lock { "You succeed in locking the door." } else { "You succeed in unlocking the door." });
        true
    }

    fn set_figurine(&mut self, id: ObjectId) -> Act {
        let Some(kind) = self.obj(id).and_then(|o| o.corpse_of) else {
            self.msg("Sorry, I don't know how to use that.");
            return Act::Free;
        };
        let Some(spot) = self.free_spot_near(self.w.hero.pos) else {
            self.msg("There isn't enough room to set it down.");
            return Act::Free;
        };
        let buc = self.obj(id).map_or(Buc::Uncursed, |o| o.buc);
        self.msg("You set the figurine beside you.");
        self.destroy_object(id);
        if let Some(m) = self.make_monster(kind, spot, MakeOpts::quiet()) {
            let roll = self.rng().rn2(10);
            let tame = match buc {
                Buc::Blessed => roll < 8,
                Buc::Uncursed => roll < 1,
                Buc::Cursed => false,
            };
            if tame {
                self.tame_monster(m);
            } else if buc == Buc::Cursed || roll >= 9 {
                if let Some(mm) = self.mon_mut(m) {
                    mm.peaceful = false;
                }
            }
            self.update_vision();
        }
        Act::Took
    }

    /// `use_container()`: a menu to take things out or put things in.
    fn use_bag(&mut self, bag: ObjectId, target: Option<ObjectId>) -> Act {
        match target {
            Some(item) => {
                self.put_into_bag(bag, item);
            }
            None => self.request_bag_action(bag),
        }
        Act::Took
    }

    /// Put one item into a carried container, with the bag of holding's
    /// dangers (`in_container()`).
    pub(crate) fn put_into_bag(&mut self, bag: ObjectId, item: ObjectId) {
        if item == bag || !self.carried(item) {
            return;
        }
        if self.w.hero.equipment.worn().contains(&item) {
            self.msg("You cannot stash something you are wearing.");
            return;
        }
        if self.w.hero.equipment.weapon == Some(item) && self.welded(item) {
            self.msg(format!("{} is welded to your hand!", capitalize(&self.your_obj(item))));
            return;
        }
        let holding = self.is_kind(bag, "BAG_OF_HOLDING");
        let dangerous = self.is_kind(item, "BAG_OF_HOLDING") || self.is_kind(item, "WAN_CANCELLATION") || self.is_kind(item, "BAG_OF_TRICKS");
        if holding && dangerous {
            self.msg("As you put it in, your bag of holding explodes!");
            self.destroy_object(item);
            self.destroy_object(bag);
            let d = self.rng().d(6, 6);
            self.hurt_hero(d, "magical explosion");
            return;
        }
        let name = self.doname(item);
        self.put_in_container(item, bag);
        self.msg(format!("You put {name} into {}.", self.your_obj(bag)));
    }
}
