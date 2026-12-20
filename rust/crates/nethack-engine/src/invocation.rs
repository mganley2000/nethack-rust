//! The invocation (`apply.c` bell and candelabrum, `spell.c` Book of the
//! Dead, `mklev.c` `mkinvokearea()`): with the Bell rung, the Candelabrum
//! lit with seven candles, and the Book read on the vibrating square, the
//! floor gives way to the stairs down to Moloch's Sanctum.

use crate::asks::PendingEffect;
use crate::command::{Prompt, PromptKind};
use crate::entity::Buc;
use crate::game::{Act, Game};
use crate::gen::MakeOpts;
use crate::geom::{Pos, COLNO, ROWNO};
use crate::ids::ObjectId;
use crate::naming::capitalize;
use crate::world::{DoorState, Stairway, Terrain, TrapKind};

impl Game {
    /// `pick_vibrasquare_location()`: well away from the up stairs, not in
    /// a straight line from them, and clear of the area's edges.
    pub(crate) fn vibrating_square_spot(&mut self) -> Option<Pos> {
        let (x_min, y_min, x_max, y_max) = (2, 2, (COLNO - 1) & !1, ROWNO - 1);
        let x_range = x_max - x_min - 2 * 4 - 1;
        let y_range = y_max - y_min - 2 * 3 - 1;
        let up = self.lvl().stair(true).map(|s| s.pos);
        let mut spot = None;
        for _ in 0..=1000 {
            let p = Pos::new(self.rng().rn1(x_range, x_min + 4 + 1), self.rng().rn1(y_range, y_min + 3 + 1));
            spot = Some(p);
            let lvl = self.lvl();
            let space = lvl.terrain(p).is_floor() && lvl.trap_at(p).is_none();
            let ok = match up {
                Some(s) => {
                    p.x != s.x && p.y != s.y && (p.x - s.x).abs() != (p.y - s.y).abs() && (p.x - s.x).abs().max((p.y - s.y).abs()) > 11 && space
                }
                None => space,
            };
            if ok {
                break;
            }
        }
        spot
    }

    /// `invocation_pos()`: the vibrating square, off the stairs.
    pub(crate) fn invocation_pos(&self, p: Pos) -> bool {
        self.is_invocation_level(self.here()) && self.lvl().trap_at(p).is_some_and(|t| t.kind == TrapKind::VibratingSquare) && self.lvl().stair_at(p).is_none()
    }

    /// `invocation_message()`.
    pub(crate) fn feel_vibration(&mut self) {
        let under = if self.levitating() || self.flying() { "beneath you" } else { "under your feet" };
        self.msg(format!("You feel a strange vibration {under}."));
        self.stop_occupation();
        let lit7 = self.w.hero.inventory.iter().copied().find(|o| self.is_kind(*o, "CANDELABRUM_OF_INVOCATION")).filter(|o| self.obj(*o).is_some_and(|x| x.spe == 7 && x.lit));
        if let Some(c) = lit7 {
            let what = if self.blind() { "throbs palpably" } else { "glows with a strange light" };
            self.msg(format!("{} {what}!", capitalize(&self.the_obj(c))));
        }
    }

    // ----- the Bell -----

    /// `use_bell()` for a bell or the Bell of Opening.
    pub(crate) fn use_bell(&mut self, bell: ObjectId) -> Act {
        let Some(o) = self.obj(bell).cloned() else { return Act::Free };
        let opening = self.is_kind(bell, "BELL_OF_OPENING");
        let ordinary = !opening || o.spe <= 0;
        let invoking = opening && self.invocation_pos(self.w.hero.pos);
        self.msg(format!("You ring {}.", self.the_obj(bell)));
        let mut learn = false;
        let mut wake = false;
        if self.w.hero.in_water {
            self.msg("But the sound is muffled.");
        } else if invoking && ordinary {
            self.msg("But it makes no sound.");
            learn = true;
        } else if ordinary {
            if o.buc == Buc::Cursed && self.rng().rn2(4) == 0 {
                let nymph = self.random_kind_of_class(nethack_content::MonsterClass::Nymph);
                let spot = self.free_spot_near(self.w.hero.pos);
                if let (Some(k), Some(p)) = (nymph, spot) {
                    if let Some(n) = self.make_monster(k, p, MakeOpts { group: false, no_items: true, ..Default::default() }) {
                        self.msg(format!("You summon {}!", crate::naming::an(&self.species_name(n))));
                        let resists = o.artifact.is_some() || self.rng().rn2(100) < 93;
                        if !resists {
                            self.msg(format!("{} shattered!", capitalize(&self.your_obj(bell))));
                            self.destroy_object(bell);
                            self.wake_all_nearby();
                            return Act::Took;
                        }
                        if self.rng().rn2(3) == 1 {
                            if let Some(m) = self.mon_mut(n) {
                                m.speed_mod = crate::entity::SpeedMod::Fast;
                            }
                        }
                    }
                }
            }
            wake = true;
        } else {
            if let Some(x) = self.obj_mut(bell) {
                x.spe -= 1;
            }
            if o.buc == Buc::Cursed {
                self.raise_undead(self.w.hero.pos);
                wake = true;
            } else if invoking {
                self.msg(format!("{} issues an unsettling shrill sound...", capitalize(&self.the_obj(bell))));
                let turn = self.w.turn;
                if let Some(x) = self.obj_mut(bell) {
                    x.age = turn;
                }
                learn = true;
                wake = true;
            } else if o.buc == Buc::Blessed {
                let mut opened = 0;
                if self.w.hero.punished.is_some() {
                    self.unpunish();
                    opened += 1;
                }
                opened += self.open_things_nearby();
                match opened {
                    0 => self.msg("Nothing happens."),
                    1 => {
                        self.msg("Something opens...");
                        learn = true;
                    }
                    _ => {
                        self.msg("Things open around you...");
                        learn = true;
                    }
                }
            } else if self.reveal_hidden(crate::geom::BOLT_LIM) {
                learn = true;
            } else {
                self.msg("Nothing happens.");
            }
        }
        if learn {
            let k = self.kind_of("BELL_OF_OPENING");
            self.w.discoveries.learn(k);
            if let Some(x) = self.obj_mut(bell) {
                x.known = true;
            }
        }
        if wake {
            self.wake_all_nearby();
        }
        Act::Took
    }

    /// `wake_nearby()` at full strength.
    fn wake_all_nearby(&mut self) {
        let hero = self.w.hero.pos;
        let level = self.w.hero.xlevel;
        for m in self.monsters_here() {
            if self.mon(m).is_some_and(|x| x.pos.dist2(hero) < level * 20) {
                self.wake_monster(m);
            }
        }
    }

    /// `openit()`: locks within sight spring open.
    fn open_things_nearby(&mut self) -> i32 {
        let hero = self.w.hero.pos;
        let mut n = 0;
        let spots: Vec<Pos> = Pos::all().filter(|p| p.dist(hero) <= crate::geom::BOLT_LIM && self.can_see(*p)).collect();
        for p in spots {
            if self.lvl().terrain(p) == Terrain::Door(DoorState::Locked) {
                self.lvl_mut().set_terrain(p, Terrain::Door(DoorState::Closed));
                self.event(crate::event::GameEvent::TerrainChanged { pos: p, terrain: Terrain::Door(DoorState::Closed) });
                n += 1;
            }
            for o in self.lvl().objects_at(p).to_vec() {
                if self.obj(o).is_some_and(|x| x.locked) {
                    if let Some(x) = self.obj_mut(o) {
                        x.locked = false;
                    }
                    n += 1;
                }
            }
        }
        n
    }

    /// `mkundead()`: the dead come up around `at`.
    pub(crate) fn raise_undead(&mut self, at: Pos) {
        let cnt = (self.difficulty() + 1) / 10 + self.rng().rnd(5);
        for _ in 0..cnt {
            let Some(k) = self.morgue_monster() else { continue };
            let Some(p) = self.free_spot_near(at) else { continue };
            self.make_monster(k, p, MakeOpts { group: false, ..Default::default() });
        }
        self.lvl_mut().flags.graveyard = true;
    }

    // ----- the Candelabrum -----

    /// `use_candelabrum()`.
    pub(crate) fn use_candelabrum(&mut self, c: ObjectId) -> Act {
        let Some(o) = self.obj(c).cloned() else { return Act::Free };
        let s = if o.spe != 1 { "candles" } else { "candle" };
        let name = self.xname(c);
        if o.lit {
            self.msg(format!("You snuff the {s}."));
            if let Some(x) = self.obj_mut(c) {
                x.lit = false;
            }
            self.update_vision();
            return Act::Took;
        }
        if o.spe <= 0 {
            self.msg(format!("This {name} has no {s}."));
            if self.w.hero.inventory.iter().any(|i| self.is_kind(*i, "WAX_CANDLE") || self.is_kind(*i, "TALLOW_CANDLE")) {
                self.msg(format!("To attach candles, apply them instead of the {name}."));
            }
            return Act::Free;
        }
        if self.w.hero.in_water {
            self.msg("You cannot make fire under water.");
            return Act::Free;
        }
        if o.buc == Buc::Cursed {
            if !self.blind() {
                self.msg(format!("The {s} flicker for a moment, then die."));
            }
            return Act::Took;
        }
        if o.spe < 7 {
            self.msg(format!("There {} only {} {s} in {}.", if o.spe == 1 { "is" } else { "are" }, o.spe, self.the_obj(c)));
            if !self.blind() {
                self.msg(format!("{} lit.  {} shines dimly.", if o.spe == 1 { "It is" } else { "They are" }, capitalize(&self.the_obj(c))));
            }
        } else {
            self.msg(format!("{}'s {s} burn{}", capitalize(&self.the_obj(c)), if self.blind() { "." } else { " brightly!" }));
        }
        if !self.invocation_pos(self.w.hero.pos) {
            self.msg(format!("The {s} are being rapidly consumed!"));
            if let Some(x) = self.obj_mut(c) {
                x.fuel = (x.fuel + 1) / 2;
            }
        } else if o.spe == 7 {
            if self.blind() {
                self.msg(format!("{} radiates a strange warmth!", capitalize(&self.the_obj(c))));
            } else {
                self.msg(format!("{} glows with a strange light!", capitalize(&self.the_obj(c))));
            }
        }
        if let Some(x) = self.obj_mut(c) {
            x.lit = true;
            x.known = true;
        }
        self.update_vision();
        Act::Took
    }

    /// The candelabrum a candle could go on (`use_candle()`).
    pub(crate) fn candelabrum_for_candles(&self) -> Option<ObjectId> {
        self.w.hero.inventory.iter().copied().find(|o| self.is_kind(*o, "CANDELABRUM_OF_INVOCATION") && self.obj(*o).is_some_and(|x| x.spe < 7))
    }

    /// `use_candle()` with the Candelabrum in the pack: ask first.
    pub(crate) fn offer_to_attach(&mut self, candle: ObjectId, c: ObjectId) -> Act {
        let text = format!("Attach {} to {}?", self.your_obj(candle), self.the_obj(c));
        self.ask(Prompt { text, kind: PromptKind::YesNo }, PendingEffect::AttachCandles { candle });
        Act::Free
    }

    /// The answer to "Attach the candles?".
    pub(crate) fn attach_candles(&mut self, candle: ObjectId, yes: bool) {
        if !self.carried(candle) {
            return;
        }
        self.effect_took = true;
        let Some(c) = self.candelabrum_for_candles() else { return };
        if !yes {
            self.toggle_lit(candle);
            return;
        }
        let have = self.obj(c).map_or(0, |o| o.spe);
        let qty = self.obj(candle).map_or(0, |o| o.quantity);
        let n = qty.min(7 - have);
        let was_lit = self.obj(candle).is_some_and(|o| o.lit);
        let s = if n != 1 { "candles" } else { "candle" };
        self.msg(format!("You attach {n}{} {s} to {}.", if have == 0 { "" } else { " more" }, self.the_obj(c)));
        let lit = self.obj(c).is_some_and(|o| o.lit);
        if lit && !was_lit {
            self.msg(format!("The new {s} magically ignite{}!", if n == 1 { "s" } else { "" }));
        } else if !lit && was_lit {
            self.msg(if n > 1 { "They go out." } else { "It goes out." });
        }
        let candle_fuel = self.obj(candle).map_or(0, |o| o.fuel);
        if let Some(x) = self.obj_mut(c) {
            if x.spe == 0 || x.fuel > candle_fuel {
                x.fuel = candle_fuel;
            }
            x.spe += n;
        }
        if n >= qty {
            self.destroy_object(candle);
        } else if let Some(x) = self.obj_mut(candle) {
            x.quantity -= n;
        }
        if qty < 7 && have + n == 7 {
            self.msg(format!("{} now has seven{} candles attached.", capitalize(&self.the_obj(c)), if lit { " lit" } else { "" }));
        }
        self.update_vision();
    }

    fn toggle_lit(&mut self, o: ObjectId) {
        let lit = self.obj(o).is_some_and(|x| x.lit);
        if let Some(x) = self.obj_mut(o) {
            x.lit = !lit;
        }
        let name = capitalize(&self.your_obj(o));
        self.msg(format!("{name} is now {}.", if lit { "off" } else { "on" }));
        self.update_vision();
    }

    // ----- the Book of the Dead -----

    /// `deadbook()`.
    pub(crate) fn read_book_of_the_dead(&mut self, book: ObjectId) -> Act {
        self.msg("You turn the pages of the Book of the Dead...");
        let k = self.kind_of("SPE_BOOK_OF_THE_DEAD");
        self.w.discoveries.learn(k);
        if let Some(o) = self.obj_mut(book) {
            o.known = true;
        }
        let cursed = self.obj(book).is_some_and(|o| o.buc == Buc::Cursed);
        let blessed = self.obj(book).is_some_and(|o| o.buc == Buc::Blessed);
        if self.invocation_pos(self.w.hero.pos) {
            if cursed {
                self.msg(if self.blind() { "The Book seems to be ignoring you!" } else { "The runes appear scrambled.  You can't read them!" });
                return Act::Took;
            }
            let bell = self.hero_carries("BELL_OF_OPENING");
            let menorah = self.hero_carries("CANDELABRUM_OF_INVOCATION");
            if !bell || !menorah {
                self.msg("A chill runs down your spine.");
                if !bell {
                    self.msg("You hear a faint chime...");
                }
                if !menorah {
                    self.msg("Vlad's doppelganger is amused.");
                }
                return Act::Took;
            }
            let (mut lit7, mut rung, mut cursed_tool) = (false, false, false);
            for o in self.w.hero.inventory.clone() {
                let Some(x) = self.obj(o).cloned() else { continue };
                if self.is_kind(o, "CANDELABRUM_OF_INVOCATION") && x.spe == 7 && x.lit {
                    if x.buc == Buc::Cursed {
                        cursed_tool = true;
                    } else {
                        lit7 = true;
                    }
                }
                if self.is_kind(o, "BELL_OF_OPENING") && self.w.turn.saturating_sub(x.age) < 5 {
                    if x.buc == Buc::Cursed {
                        cursed_tool = true;
                    } else {
                        rung = true;
                    }
                }
            }
            if cursed_tool {
                self.msg("The invocation fails!");
                self.msg("At least one of your relics is cursed...");
            } else if lit7 && rung {
                let soon = self.rng().d(2, 6) as u32;
                self.make_invoke_area();
                self.w.flags.invoked = true;
                self.w.flags.demigod = true;
                if self.w.flags.demigod_timer == 0 || self.w.flags.demigod_timer > soon {
                    self.w.flags.demigod_timer = soon;
                }
            } else {
                self.msg("You have a feeling that something is amiss...");
                self.raise_dead();
            }
            return Act::Took;
        }
        if cursed {
            self.raise_dead();
        } else if blessed {
            self.pacify_undead();
        } else {
            match self.rng().rn2(3) {
                0 => self.msg("Your ancestors are annoyed with you!"),
                1 => self.msg("The headstones in the cemetery begin to move!"),
                _ => self.msg("Oh my!  Your name appears in the book!"),
            }
        }
        Act::Took
    }

    /// The Book's curse: "You raised the dead!"
    fn raise_dead(&mut self) {
        self.msg("You raised the dead!");
        if self.rng().rn2(3) == 0 {
            for id in ["MASTER_LICH", "NALFESHNEE"] {
                let (Some(k), Some(p)) = (self.cat.monster_id(id), self.free_spot_near(self.w.hero.pos)) else { continue };
                if self.make_monster(k, p, MakeOpts { peaceful: Some(false), group: false, no_items: true, ..Default::default() }).is_some() {
                    break;
                }
            }
        }
        self.raise_undead(self.w.hero.pos);
    }

    /// `deadbook_pacify_undead()` for each undead in view.
    fn pacify_undead(&mut self) {
        let me = self.w.hero.alignment.value().signum();
        let hero = self.w.hero.pos;
        for m in self.monsters_here() {
            let Some(x) = self.mon(m).cloned() else { continue };
            let d = self.cat.monster(x.kind).clone();
            if !d.has(nethack_content::MonFlag::Undead) || !self.can_see(x.pos) {
                continue;
            }
            if let Some(mm) = self.mon_mut(m) {
                mm.peaceful = true;
            }
            if d.alignment.signum() == me && x.pos.dist2(hero) < 4 {
                match x.tame {
                    Some(t) if t < 20 => {
                        if let Some(mm) = self.mon_mut(m) {
                            mm.tame = Some(t + 1);
                        }
                    }
                    Some(_) => {}
                    None => {
                        self.tame_monster(m);
                    }
                }
            } else if let Some(mm) = self.mon_mut(m) {
                mm.flee = mm.flee.max(100);
            }
        }
    }

    /// `mkinvokearea()`: rings of floor, fire traps, and moat open out from
    /// the vibrating square, and stairs down appear under the hero.
    fn make_invoke_area(&mut self) {
        let center = self.w.hero.pos;
        self.msg("The floor shakes violently under you!");
        let ring = |dist: i32| -> Vec<Pos> {
            if dist == 0 {
                return vec![center];
            }
            let dy = if dist >= 3 { dist - 1 } else { dist };
            let (xmin, xmax, ymin, ymax) = (center.x - dist, center.x + dist, center.y - dy, center.y + dy);
            let mut out = Vec::new();
            if dist != 3 {
                for x in xmin + 1..xmax {
                    out.push(Pos::new(x, ymin));
                    out.push(Pos::new(x, ymax));
                }
            }
            for y in ymin..=ymax {
                out.push(Pos::new(xmin, y));
                out.push(Pos::new(xmax, y));
            }
            out
        };
        let walls = (1..7).flat_map(ring).any(|p| p.is_ok() && matches!(self.lvl().terrain(p), Terrain::Wall(_) | Terrain::IronBars));
        if walls {
            self.msg("The walls around you begin to bend and crumble!");
        }
        self.w.hero.trapped = None;
        let (x_max, y_max) = ((COLNO - 1) & !1, ROWNO - 1);
        for dist in 0..7 {
            for p in ring(dist) {
                if p.x < 2 || p.y < 2 || p.x > x_max || p.y > y_max {
                    continue;
                }
                self.invoke_square(p, dist);
            }
        }
        self.msg("You are standing at the top of a stairwell leading down!");
        let dest = self.w.dungeon.stairs_dest(self.here(), false);
        self.lvl_mut().remove_trap(center);
        self.lvl_mut().set_terrain(center, Terrain::Stairs { up: false });
        self.lvl_mut().stairs.retain(|s| s.pos != center);
        self.lvl_mut().stairs.push(Stairway { pos: center, up: false, ladder: false, dest });
        self.event(crate::event::GameEvent::TerrainChanged { pos: center, terrain: Terrain::Stairs { up: false } });
        self.update_vision();
    }

    /// `mkinvpos()`.
    fn invoke_square(&mut self, p: Pos, dist: i32) {
        self.lvl_mut().remove_trap(p);
        let rocks = dist != 1 && dist != 4 && dist != 5;
        while let Some(b) = self.boulder_at(p) {
            self.destroy_object(b);
            if rocks {
                let k = self.kind_of("ROCK");
                let r = self.make_object(k, false);
                let n = self.rng().rn1(60, 7);
                if let Some(x) = self.obj_mut(r) {
                    x.quantity = n;
                }
                self.place_here(r, p);
                break;
            }
        }
        let t = match dist {
            1 if self.lvl().terrain(p).is_liquid() => self.lvl().terrain(p),
            4 | 5 => Terrain::Moat,
            _ => Terrain::Room,
        };
        self.lvl_mut().set_terrain(p, t);
        if dist == 1 && t == Terrain::Room {
            self.lvl_mut().add_trap(TrapKind::Fire, p);
            if let Some(tr) = self.lvl_mut().trap_at_mut(p) {
                tr.seen = true;
            }
        }
        if let Some(c) = self.lvl_mut().cells.get_mut(p) {
            if dist < 6 {
                c.lit = true;
            }
        }
        self.event(crate::event::GameEvent::TerrainChanged { pos: p, terrain: t });
        if let Some(m) = self.monster_at(p) {
            if self.lvl().trap_at(p).is_some() {
                self.monster_trap(m);
            } else {
                self.monster_in_liquid(m);
            }
        }
    }
}
