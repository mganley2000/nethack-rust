//! Traps springing on the hero and on monsters (`dotrap()` and `mintrap()`
//! in `src/trap.c`).

use nethack_content::{Attribute, MonFlag, Property, Resist, Size};

use crate::action::Arrival;
use crate::combat::Killer;
use crate::event::GameEvent;
use crate::game::Game;
use crate::geom::Pos;
use crate::ids::MonsterId;
use crate::naming::{an, capitalize};
use crate::world::{LevelKey, TrapKind};

impl Game {
    /// Place a trap, rolling a squeaky board's note (`choose_trapnote()`)
    /// and a hole's destination (`hole_destination()`).
    pub(crate) fn place_trap(&mut self, kind: TrapKind, p: Pos) {
        let mut rng = self.w.rng.clone();
        self.lvl_mut().add_trap_rng(kind, p, &mut rng);
        self.w.rng = rng;
        self.store_hole_destination(p);
    }

    /// `hole_destination()`: one level down, sometimes more. Rolled when
    /// the trap is made and reused on every later fall.
    fn roll_hole_destination(&mut self) -> Option<LevelKey> {
        let mut dest = self.w.dungeon.below(self.here())?;
        while self.rng().rn2(4) == 0 {
            match self.w.dungeon.below(dest) {
                Some(next) if next.dungeon == dest.dungeon => dest = next,
                _ => break,
            }
        }
        Some(dest)
    }

    /// Record a hole's landing if it does not already have one.
    pub(crate) fn store_hole_destination(&mut self, p: Pos) {
        let Some(kind) = self.lvl().trap_at(p).map(|t| t.kind) else { return };
        if !kind.is_hole() || self.lvl().trap_at(p).is_some_and(|t| t.fall_to.is_some()) {
            return;
        }
        let dest = self.roll_hole_destination();
        if let Some(t) = self.lvl_mut().trap_at_mut(p) {
            t.fall_to = dest;
        }
    }

    /// After a level is generated or loaded, give every hole a stored landing.
    pub(crate) fn fill_hole_destinations(&mut self, key: LevelKey) {
        let holes: Vec<Pos> = self
            .level(key)
            .map(|l| l.traps.iter().filter(|t| t.kind.is_hole() && t.fall_to.is_none()).map(|t| t.pos).collect())
            .unwrap_or_default();
        if holes.is_empty() {
            return;
        }
        let saved = self.w.hero.level;
        self.w.hero.level = key;
        for p in holes {
            self.store_hole_destination(p);
        }
        self.w.hero.level = saved;
    }

    /// Landing for a fall through the hole at `p` (`t->dst`, then clamped).
    fn hole_landing(&mut self, p: Pos) -> Option<LevelKey> {
        if self.lvl().trap_at(p).is_some_and(|t| t.fall_to.is_none()) {
            self.store_hole_destination(p);
        }
        let dest = self.lvl().trap_at(p).and_then(|t| t.fall_to).or_else(|| self.roll_hole_destination())?;
        Some(self.clamp_hole_destination(dest))
    }

    /// `clamp_hole_destination()`: do not fall past this dungeon's bottom.
    fn clamp_hole_destination(&self, mut dest: LevelKey) -> LevelKey {
        if let Some(info) = self.w.dungeon.info(dest.dungeon) {
            if dest.level > info.levels {
                dest.level = info.levels;
            }
        }
        dest
    }

    fn mark_trap_seen(&mut self, p: Pos) {
        let key = self.here();
        if let Some(l) = self.level_mut(key) {
            if let Some(t) = l.trap_at_mut(p) {
                t.seen = true;
                let kind = t.kind;
                l.memory[p].trap = Some(kind);
            }
        }
    }

    fn remove_trap_here(&mut self, p: Pos) {
        let key = self.here();
        if let Some(l) = self.level_mut(key) {
            l.remove_trap(p);
            l.memory[p].trap = None;
        }
    }

    /// `dotrap()`.
    pub(crate) fn hero_trap(&mut self, p: Pos) {
        let Some(trap) = self.lvl().trap_at(p).cloned() else { return };
        let kind = trap.kind;
        if kind == TrapKind::MagicPortal {
            if let Some(dest) = self.portal_dest(p) {
                self.msg("You feel dizzy for a moment, but the sensation passes.");
                let from = self.here();
                self.change_level(dest, Arrival::Portal { from });
            }
            return;
        }
        let sokoban = self.lvl().flags.sokoban;
        let escapable = !(sokoban && (kind.is_pit() || kind.is_hole()));
        if trap.seen && escapable && kind != TrapKind::VibratingSquare && !self.hero_has(Property::Fumbling) && self.rng().rn2(5) == 0 {
            self.msg(format!("You escape {}.", an(kind.name())));
            return;
        }
        self.spring_trap(p, trap, false);
    }

    /// `dodown()` on a seen hole or trap door: `dotrap(..., TOOKPLUNGE)`.
    pub(crate) fn hero_plunge(&mut self, p: Pos) {
        let Some(trap) = self.lvl().trap_at(p).cloned() else { return };
        self.spring_trap(p, trap, true);
    }

    fn spring_trap(&mut self, p: Pos, trap: crate::world::Trap, plunge: bool) {
        let kind = trap.kind;
        let sokoban = self.lvl().flags.sokoban;
        let airborne = self.levitating() || self.flying();
        let verb = if self.flying() { "fly" } else { "float" };
        self.mark_trap_seen(p);
        match kind {
            TrapKind::Arrow | TrapKind::Dart => {
                let what = if kind == TrapKind::Arrow { "arrow" } else { "little dart" };
                if trap.ammo <= 0 {
                    self.msg("You hear a loud click!");
                    self.remove_trap_here(p);
                    return;
                }
                if let Some(t) = self.lvl_mut().trap_at_mut(p) {
                    t.ammo -= 1;
                }
                self.msg(format!("{} shoots out at you!", capitalize(&an(what))));
                let poisoned = kind == TrapKind::Dart && self.rng().rn2(6) == 0;
                // thitu(8): AC plus the trap's level must beat a d20.
                let ac = self.hero_ac();
                if ac + 8 > self.rng().rnd(20) {
                    self.msg(format!("You are hit by {}!", an(what)));
                    let dmg = if kind == TrapKind::Arrow { self.rng().d(1, 6) } else { self.rng().d(1, 3) };
                    self.hurt_hero(dmg, &an(what));
                    if poisoned && !self.is_over() {
                        self.poisoned("dart", Attribute::Con, "little dart", 10, true);
                    }
                } else {
                    self.msg(format!("{} misses you.", capitalize(&an(what))));
                    let ammo = self.kind_of(if kind == TrapKind::Arrow { "ARROW" } else { "DART" });
                    let o = self.make_object(ammo, false);
                    if let Some(x) = self.obj_mut(o) {
                        x.poisoned = poisoned;
                    }
                    self.place_here(o, p);
                    self.stack_object(o);
                }
            }
            TrapKind::FallingRock => {
                self.msg("A trap door in the ceiling opens and a rock falls on your head!");
                let hard_hat = self.w.hero.equipment.helm.is_some_and(|h| self.obj(h).is_some_and(|o| self.cat.object(o.kind).material.is_metallic()));
                let dmg = if hard_hat {
                    self.msg("Fortunately, you are wearing a hard hat.");
                    2
                } else {
                    self.rng().d(2, 6)
                };
                let rock = self.kind_of("ROCK");
                let o = self.make_object(rock, false);
                self.place_here(o, p);
                self.hurt_hero(dmg, "a falling rock");
            }
            TrapKind::SqueakyBoard => {
                if airborne {
                    self.msg("You notice a loose board below you.");
                    return;
                }
                let note = self.lvl().trap_at(p).map(|t| t.note_name()).unwrap_or_default();
                if self.hero_has(Property::Deaf) {
                    self.msg("A board beneath you vibrates.");
                } else {
                    self.msg(format!("A board beneath you squeaks {note} loudly."));
                }
                self.event(GameEvent::Sound("squeak".into()));
                for m in self.monsters_here() {
                    self.wake_monster(m);
                }
            }
            TrapKind::BearTrap => {
                if airborne {
                    self.msg(format!("You {verb} over a bear trap."));
                    return;
                }
                self.msg("A bear trap closes on your foot!");
                let t = self.rng().rn1(4, 4);
                self.w.hero.trapped = Some((TrapKind::BearTrap, t));
                let d = self.rng().d(2, 4);
                self.hurt_hero(d, "a bear trap");
            }
            TrapKind::LandMine => {
                if airborne {
                    self.msg(format!("You {verb} over a land mine."));
                    return;
                }
                self.msg("KAABLAMM!!!  You triggered a land mine!");
                let t = self.rng().rn1(35, 41);
                self.wound_legs(crate::hero::LEFT_LEG, t);
                let t = self.rng().rn1(35, 41);
                self.wound_legs(crate::hero::RIGHT_LEG, t);
                self.remove_trap_here(p);
                self.lvl_mut().add_trap(TrapKind::Pit, p);
                self.mark_trap_seen(p);
                let d = self.rng().rnd(16);
                self.hurt_hero(d, "a land mine");
            }
            TrapKind::RollingBoulder => {
                self.msg("Click!  You trigger a rolling boulder trap!");
                if self.rng().rn2(2) == 0 {
                    self.msg("Fortunately for you, no boulder was released.");
                } else {
                    self.msg("You are hit by a boulder!");
                    let d = self.rng().d(1, 20);
                    self.hurt_hero(d, "a rolling boulder");
                }
            }
            TrapKind::SleepingGas => {
                if self.hero_has(Property::SleepRes) {
                    self.msg("You are enveloped in a cloud of gas!");
                } else {
                    self.msg("A cloud of gas puts you to sleep!");
                    let t = self.rng().rnd(25);
                    self.make_helpless(t, "You wake up.");
                }
            }
            TrapKind::Rust => self.rust_trap(),
            TrapKind::Fire => {
                self.msg("A tower of flame erupts from the floor!");
                let d = self.rng().d(2, 4);
                if self.hero_has(Property::FireRes) {
                    self.msg("But it doesn't feel hot!");
                } else {
                    let h = &mut self.w.hero;
                    if h.hpmax > h.xlevel {
                        let loss = self.w.rng.rn2(h.hpmax.min(d + 1));
                        h.hpmax -= loss;
                        h.hp = h.hp.min(h.hpmax);
                    }
                    self.hurt_hero(d, "a fire trap");
                }
                if !self.is_over() {
                    self.destroy_items(None, crate::destroy::Element::Fire, d);
                }
            }
            TrapKind::Pit | TrapKind::SpikedPit => {
                let name = kind.name();
                if airborne && !sokoban {
                    self.msg(format!("You {verb} over {}.", an(name)));
                    return;
                }
                self.msg(format!("You fall into {}!", an(name)));
                let t = self.rng().rn1(6, 2);
                self.w.hero.trapped = Some((kind, t));
                if kind == TrapKind::SpikedPit {
                    self.msg("You land on a set of sharp iron spikes!");
                    let d = self.rng().rnd(10);
                    self.hurt_hero(d, "a pit of iron spikes");
                    if !self.is_over() && self.rng().rn2(6) == 0 {
                        self.poisoned("spikes", Attribute::Str, "fall onto poison spikes", 8, false);
                    }
                } else {
                    let d = self.rng().rnd(6);
                    self.hurt_hero(d, "falling into a pit");
                }
            }
            TrapKind::Hole | TrapKind::TrapDoor => {
                let name = kind.name();
                if airborne && !sokoban {
                    self.msg(format!("You {verb} over {}.", an(name)));
                    return;
                }
                let Some(dest) = self.hole_landing(p) else {
                    self.msg(format!("{} opens up under you, but you don't fall.", capitalize(&an(name))));
                    return;
                };
                // `fall_through()` prints the step-in line only when the
                // hero did not deliberately plunge (`TOOKPLUNGE`).
                if !plunge {
                    if kind == TrapKind::TrapDoor {
                        self.msg("A trap door opens up under you!");
                    } else {
                        self.msg("There's a gaping hole under you!");
                    }
                }
                let dist = (self.w.dungeon.depth(dest) - self.depth()).max(1);
                if dist > 1 {
                    let very = if dist > 3 { "very " } else { "" };
                    let deep = if dist > 2 { "deep " } else { "" };
                    self.msg(format!("You fall down a {very}{deep}shaft!"));
                }
                self.change_level(dest, Arrival::Falling);
            }
            TrapKind::Teleport => {
                let once = self.lvl().trap_at(self.w.hero.pos).is_some_and(|t| t.once);
                let dest = self.lvl().trap_at(self.w.hero.pos).and_then(|t| t.dest);
                if self.hero_has(Property::Antimagic) {
                    self.msg("You feel a wrenching sensation.");
                } else if let Some(to) = dest.filter(|_| !self.teleport_blocked()) {
                    self.teleport_hero_fixed(to);
                } else if once {
                    let here = self.w.hero.pos;
                    self.lvl_mut().traps.retain(|t| t.pos != here);
                    self.vault_teleport();
                } else {
                    self.teleport_hero();
                }
            }
            TrapKind::LevelTeleport => {
                self.msg("You step onto a level teleporter!");
                self.remove_trap_here(p);
                if self.hero_has(Property::Antimagic) {
                    self.msg("You feel a wrenching sensation.");
                } else {
                    self.level_teleport_hero();
                }
            }
            TrapKind::Web => {
                if self.str_score() >= 18 && self.rng().rn2(3) == 0 || self.flying() && self.rng().rn2(2) == 0 {
                    self.msg("You tear through a web!");
                    self.remove_trap_here(p);
                    return;
                }
                self.msg("You stumble into a spider web!");
                let t = self.rng().rn1(10, 5);
                self.w.hero.trapped = Some((TrapKind::Web, t));
            }
            TrapKind::Magic => self.magic_trap(p),
            TrapKind::AntiMagic => {
                if self.hero_has(Property::Antimagic) {
                    self.msg("You feel momentarily lethargic.");
                    let d = self.rng().d(2, 4);
                    self.hurt_hero(d, "an anti-magic field");
                } else {
                    let d = self.rng().d(2, 6);
                    let h = &mut self.w.hero;
                    h.pw = (h.pw - d).max(0);
                    if h.pwmax > d && self.w.rng.rn2(3) == 0 {
                        h.pwmax -= 1;
                    }
                    self.msg("You feel your magical energy drain away.");
                }
            }
            TrapKind::Polymorph => {
                self.remove_trap_here(p);
                if self.hero_has(Property::Antimagic) || self.hero_has(Property::Unchanging) {
                    self.msg("You feel momentarily different.");
                } else {
                    self.msg("You feel a change coming over you.");
                    self.polyself();
                }
            }
            TrapKind::VibratingSquare => self.feel_vibration(),
            TrapKind::Statue | TrapKind::MagicPortal => {}
        }
    }

    /// `rust_dmg()` from a rust trap's gush of water.
    fn rust_trap(&mut self) {
        let eq = self.w.hero.equipment.clone();
        let (text, target) = match self.rng().rn2(5) {
            0 => ("A gush of water hits you on the head!", eq.helm),
            1 => ("A gush of water hits your left arm!", eq.shield),
            2 => ("A gush of water hits your right arm!", eq.weapon),
            _ => ("A gush of water hits you!", eq.cloak.or(eq.suit).or(eq.shirt)),
        };
        self.msg(text);
        let Some(t) = target else { return };
        let Some(o) = self.obj(t).cloned() else { return };
        if !self.cat.object(o.kind).material.rusts() {
            return;
        }
        let name = capitalize(&self.your_obj(t));
        if o.erode_proof {
            self.msg(format!("{name} is not affected."));
        } else if o.eroded < 3 {
            if let Some(x) = self.obj_mut(t) {
                x.eroded += 1;
            }
            self.msg(format!("{name} {}rusts.", ["", "further ", "completely "][o.eroded as usize]));
        } else {
            self.msg(format!("{name} looks completely rusted."));
        }
    }

    /// `domagictrap()`.
    fn magic_trap(&mut self, p: Pos) {
        if self.rng().rn2(30) == 0 {
            self.remove_trap_here(p);
            self.msg("You are caught in a magical explosion!");
            let d = self.rng().rnd(10);
            self.w.hero.pwmax += 2;
            self.w.hero.pw = self.w.hero.pwmax;
            self.msg("Your body absorbs some of the magical energy!");
            self.hurt_hero(d, "a magical explosion");
            return;
        }
        let fate = self.rng().rnd(20);
        match fate {
            1..=9 => {
                self.msg("You are momentarily blinded by a flash of light!");
                let t = self.rng().rn1(5, 10);
                self.w.hero.props.add_timeout(Property::Blinded, t);
                self.msg("You hear a deafening roar!");
                let hero = self.w.hero.pos;
                for _ in 0..self.rng().rnd(4) {
                    self.create_monster_near(hero);
                }
            }
            10 | 11 => self.msg("You smell hamburgers."),
            12 => self.msg("A shiver runs up and down your spine!"),
            13 => self.msg("You hear distant howling."),
            14 => self.msg("You suddenly yearn for your distant homeland."),
            15 => self.msg("Your pack shakes violently!"),
            16 => self.msg("You smell charred flesh."),
            17 => self.msg("You feel tired."),
            18 => {
                let around: Vec<MonsterId> = self.w.hero.pos.neighbors().filter_map(|q| self.monster_at(q)).collect();
                for m in around {
                    self.tame_monster(m);
                }
                self.msg("You feel charismatic!");
            }
            19 => {
                let a = self.w.hero.attr_mut(Attribute::Cha);
                *a = (*a + 1).min(25);
                self.msg("You feel charismatic!");
            }
            _ => {
                self.msg("You feel like someone is helping you.");
                self.uncurse_items(false);
            }
        }
    }

    /// `mintrap()`: a monster stepped on a trap. Returns false if it left
    /// the level or died.
    pub(crate) fn monster_trap(&mut self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id).cloned() else { return false };
        let Some(trap) = self.lvl().trap_at(m.pos).cloned() else { return true };
        let def = self.cat.monster(m.kind).clone();
        let seen = self.can_see_monster(id);
        let name = capitalize(&self.mon_nam(id));
        let flies = def.has(MonFlag::Fly);
        // Monsters avoid traps they have seen before; approximated as the
        // ones the hero knows about, three times in four.
        if trap.seen && self.rng().rn2(4) != 0 {
            return true;
        }
        let mut reveal = seen;
        let alive = match trap.kind {
            TrapKind::Arrow | TrapKind::Dart => {
                if seen {
                    self.msg(format!("{name} is hit by {}!", an(if trap.kind == TrapKind::Arrow { "arrow" } else { "dart" })));
                }
                let d = self.rng().d(1, 6);
                !self.damage_monster(id, d, Killer::Trap)
            }
            TrapKind::Pit | TrapKind::SpikedPit | TrapKind::BearTrap | TrapKind::Web if !flies => {
                if trap.kind == TrapKind::BearTrap && def.size >= Size::Large {
                    return true;
                }
                if let Some(mm) = self.mon_mut(id) {
                    mm.trapped = Some(trap.kind);
                }
                if seen {
                    let what = match trap.kind {
                        TrapKind::BearTrap => "is caught in a bear trap!".to_string(),
                        TrapKind::Web => "is caught in a web.".to_string(),
                        k => format!("falls into {}!", an(k.name())),
                    };
                    self.msg(format!("{name} {what}"));
                }
                true
            }
            TrapKind::Hole | TrapKind::TrapDoor if !flies => {
                if seen {
                    self.msg(format!("{name} falls through {}!", an(trap.kind.name())));
                }
                match self.hole_landing(trap.pos) {
                    Some(dest) => {
                        self.migrate_monster(id, dest);
                        false
                    }
                    None => true,
                }
            }
            TrapKind::Teleport if !self.teleport_blocked() => {
                self.teleport_monster(id);
                true
            }
            TrapKind::LevelTeleport | TrapKind::MagicPortal => {
                if seen {
                    self.msg(format!("{name} suddenly disappears!"));
                }
                let dest = self.w.dungeon.below(self.here()).unwrap_or(self.here());
                self.migrate_monster(id, dest);
                false
            }
            TrapKind::SleepingGas => {
                if !def.resists(Resist::Sleep) {
                    let t = self.rng().rnd(25);
                    if let Some(mm) = self.mon_mut(id) {
                        mm.frozen = mm.frozen.max(t);
                    }
                }
                true
            }
            TrapKind::Fire => {
                if seen {
                    self.msg(format!("A tower of flame erupts under {}!", self.mon_nam(id)));
                }
                if def.resists(Resist::Fire) {
                    true
                } else {
                    let d = self.rng().d(2, 4);
                    !self.damage_monster(id, d, Killer::Trap)
                }
            }
            TrapKind::LandMine if !flies => {
                if seen {
                    self.msg(format!("KAABLAMM!!!  {name} triggers a land mine!"));
                } else {
                    self.msg("You hear a distant explosion.");
                }
                reveal = true;
                self.remove_trap_here(m.pos);
                self.lvl_mut().add_trap(TrapKind::Pit, m.pos);
                let d = self.rng().rnd(16);
                !self.damage_monster(id, d, Killer::Trap)
            }
            TrapKind::SqueakyBoard if !flies => {
                let note = self.lvl().trap_at(m.pos).map(|t| t.note_name()).unwrap_or_default();
                let deaf = self.hero_has(Property::Deaf);
                if seen {
                    if !deaf {
                        self.msg(format!("A board beneath {} squeaks {note} loudly.", self.mon_nam(id)));
                        reveal = true;
                    } else if !def.has(MonFlag::Mindless) {
                        self.msg(format!("{} stops momentarily and appears to cringe.", capitalize(&self.mon_nam(id))));
                    }
                } else if !deaf {
                    let range = if self.clear_line(self.w.hero.pos, m.pos) { crate::geom::BOLT_LIM + 1 } else { crate::geom::BOLT_LIM - 3 };
                    let near = m.pos.dist2(self.w.hero.pos) <= range * range;
                    self.msg(format!("You hear {note} squeak {}.", if near { "nearby" } else { "in the distance" }));
                }
                self.wake_nearto(m.pos, 40);
                true
            }
            TrapKind::FallingRock => {
                if seen {
                    self.msg(format!("A rock falls on {}!", self.mon_nam(id)));
                }
                let d = self.rng().d(2, 6);
                !self.damage_monster(id, d, Killer::Trap)
            }
            _ => {
                reveal = false;
                true
            }
        };
        if reveal {
            self.mark_trap_seen(m.pos);
        }
        alive
    }

    /// A monster left for another level; it is gone from this one.
    pub(crate) fn migrate_monster(&mut self, id: MonsterId, dest: LevelKey) {
        if self.level_index(dest).is_none() || dest == self.here() {
            self.delete_monster(id, true);
            return;
        }
        let level = self.level(dest).cloned().expect("level");
        let mut rng = self.w.rng.clone();
        let spot = level.random_pos(&mut rng, |p| level.is_empty_floor(p));
        self.w.rng = rng;
        match spot {
            Some(p) => {
                self.unplace_monster(id);
                self.place_monster(id, dest, p);
            }
            None => self.delete_monster(id, true),
        }
    }
}
