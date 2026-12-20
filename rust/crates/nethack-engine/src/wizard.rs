//! The Wizard of Yendor and monsters that covet the Amulet and the
//! invocation tools (`src/wizard.c`), the Amulet's own effects, Amulet
//! theft (`stealamulet()`), and the Riders who will not stay dead.

use nethack_content::{MonFlag, MonsterKind};

use crate::entity::{Disguise, ObjLoc};
use crate::game::Game;
use crate::gen::MakeOpts;
use crate::geom::Pos;
use crate::ids::{MonsterId, ObjectId};
use crate::naming::capitalize;
use crate::world::{LevelTimer, LevelTimerKind, TrapKind};

/// `M3_WANTS*`, in the order `strategy()` asks about them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Want {
    Amulet,
    Bell,
    Candelabrum,
    Book,
    Artifact,
}

impl Want {
    fn flag(self) -> MonFlag {
        match self {
            Want::Amulet => MonFlag::WantsAmulet,
            Want::Bell => MonFlag::WantsBell,
            Want::Candelabrum => MonFlag::WantsCandelabrum,
            Want::Book => MonFlag::WantsBook,
            Want::Artifact => MonFlag::WantsArtifact,
        }
    }
}

/// Where a covetous monster's goal is (`STRAT_PLAYER`/`GROUND`/`MONSTR`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Where {
    Hero,
    Ground,
    Monster,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Strategy {
    None,
    Heal,
    Goal(Where, Want, Pos),
}

/// What the Wizard's double appears as (`wizapp[]`).
const WIZARD_APPEARANCES: &[&str] = &[
    "HUMAN", "WATER_DEMON", "VAMPIRE", "RED_DRAGON", "TROLL", "UMBER_HULK", "XORN", "XAN", "COCKATRICE", "FLOATING_EYE", "GUARDIAN_NAGA", "TRAPPER",
];

const INSULTS: &[&str] = &[
    "antic", "blackguard", "caitiff", "chucklehead", "coistrel", "craven", "cretin", "cur", "dastard", "demon fodder", "dimwit", "dolt", "fool",
    "footpad", "imbecile", "knave", "maledict", "miscreant", "niddering", "poltroon", "rattlepate", "reprobate", "scapegrace", "varlet", "villein",
    "wittol", "worm", "wretch",
];

const MALEDICTIONS: &[&str] = &[
    "Hell shall soon claim thy remains,",
    "I chortle at thee, thou pathetic",
    "Prepare to die, thou",
    "Resistance is useless,",
    "Surrender or die, thou",
    "There shall be no mercy, thou",
    "Thou shalt repent of thy cunning,",
    "Thou art as a flea to me,",
    "Thou art doomed,",
    "Thy fate is sealed,",
    "Verily, thou shalt be one dead",
];

pub(crate) const RIDERS: &[&str] = &["DEATH", "PESTILENCE", "FAMINE"];

impl Game {
    // ----- who has what -----

    fn wants(&self, o: ObjectId, want: Want) -> bool {
        match want {
            Want::Amulet => self.is_kind(o, "AMULET_OF_YENDOR"),
            Want::Bell => self.is_kind(o, "BELL_OF_OPENING"),
            Want::Candelabrum => self.is_kind(o, "CANDELABRUM_OF_INVOCATION"),
            Want::Book => self.is_kind(o, "SPE_BOOK_OF_THE_DEAD"),
            Want::Artifact => self.obj(o).and_then(|x| x.artifact).is_some_and(|a| self.cat.artifact(a).is_quest_artifact()),
        }
    }

    /// `u.uhave.*`: carried directly, not inside a container.
    pub(crate) fn hero_carries(&self, kind: &str) -> bool {
        self.w.hero.inventory.iter().any(|o| self.is_kind(*o, kind))
    }

    pub(crate) fn hero_has_amulet(&self) -> bool {
        self.hero_carries("AMULET_OF_YENDOR")
    }

    fn hero_has_want(&self, want: Want) -> bool {
        self.w.hero.inventory.iter().any(|o| self.wants(*o, want))
    }

    fn mon_has_want(&self, id: MonsterId, want: Want) -> bool {
        self.mon(id).is_some_and(|m| m.inventory.iter().any(|o| self.wants(*o, want)))
    }

    pub(crate) fn mon_has_amulet(&self, id: MonsterId) -> bool {
        self.mon_has_want(id, Want::Amulet)
    }

    pub(crate) fn is_wizard(&self, id: MonsterId) -> bool {
        self.mon(id).is_some_and(|m| self.cat.monster(m.kind).id == "WIZARD_OF_YENDOR")
    }

    /// `is_covetous()`.
    pub(crate) fn is_covetous(&self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id) else { return false };
        let d = self.cat.monster(m.kind);
        [Want::Amulet, Want::Bell, Want::Candelabrum, Want::Book, Want::Artifact].iter().any(|w| d.has(w.flag()))
    }

    fn wizards_alive(&self) -> usize {
        self.w.monsters.iter().filter(|(_, m)| self.cat.monster(m.kind).id == "WIZARD_OF_YENDOR").count()
    }

    // ----- the Amulet -----

    /// Once a turn while the hero carries the Amulet (`amulet()`): it
    /// warms near a magic portal when worn or wielded, and it may wake the
    /// Wizard.
    pub(crate) fn amulet_tick(&mut self) {
        let eq = &self.w.hero.equipment;
        let held = [eq.amulet, eq.weapon].into_iter().flatten().find(|o| self.is_kind(*o, "AMULET_OF_YENDOR"));
        if let Some(amu) = held {
            if self.rng().rn2(15) == 0 {
                let hero = self.w.hero.pos;
                if let Some(t) = self.lvl().traps.iter().find(|t| t.kind == TrapKind::MagicPortal) {
                    let du = t.pos.dist2(hero);
                    let name = capitalize(&self.your_obj(amu));
                    if du <= 9 {
                        self.msg(format!("{name} feels hot!"));
                    } else if du <= 64 {
                        self.msg(format!("{name} feels very warm."));
                    } else if du <= 144 {
                        self.msg(format!("{name} feels warm."));
                    }
                }
            }
        }
        let wizards: Vec<MonsterId> = self.monsters_here().into_iter().filter(|m| self.is_wizard(*m)).collect();
        for w in wizards {
            if self.mon(w).is_some_and(|m| m.asleep) && self.rng().rn2(40) == 0 {
                self.wake_monster(w);
                if self.mon(w).is_some_and(|m| !m.pos.is_adjacent(self.w.hero.pos)) {
                    self.msg("You get the creepy feeling that somebody noticed your taking the Amulet.");
                }
                return;
            }
        }
    }

    /// Per-turn endgame upkeep: the Amulet, its one wish, and the Wizard's
    /// interventions once he has been dealt with.
    pub(crate) fn endgame_tick(&mut self) {
        self.planes_tick();
        if self.hero_has_amulet() {
            self.amulet_tick();
            if !self.w.flags.amulet_wish {
                self.w.flags.amulet_wish = true;
                self.msg("The Amulet is bestowing a wish upon you!");
                self.request_wish();
            }
        }
        if self.w.flags.demigod {
            if self.w.flags.demigod_timer > 0 {
                self.w.flags.demigod_timer -= 1;
            }
            if self.w.flags.demigod_timer == 0 {
                self.intervene();
                self.w.flags.demigod_timer = self.rng().rn1(200, 50) as u32;
            }
        }
    }

    // ----- strategy and tactics -----

    /// `target_on()`.
    fn target_on(&self, id: MonsterId, want: Want) -> Option<Strategy> {
        let m = self.mon(id)?;
        if !self.cat.monster(m.kind).has(want.flag()) || self.mon_has_want(id, want) {
            return None;
        }
        if self.hero_has_want(want) {
            return Some(Strategy::Goal(Where::Hero, want, self.w.hero.pos));
        }
        for (p, pile) in self.lvl().objects.iter() {
            if pile.iter().any(|o| self.wants(*o, want)) {
                return Some(Strategy::Goal(Where::Ground, want, p));
            }
        }
        for other in self.monsters_here() {
            if other == id || !self.mon_has_want(other, want) {
                continue;
            }
            let guarded = want == Want::Amulet
                && (self.is_wizard(other) || self.mon(other).is_some_and(|o| matches!(o.role, crate::entity::MonsterRole::Priest { .. })));
            if !guarded {
                return Some(Strategy::Goal(Where::Monster, want, self.mon(other)?.pos));
            }
        }
        None
    }

    /// `strategy()`.
    fn strategy(&self, id: MonsterId) -> Strategy {
        let Some(m) = self.mon(id) else { return Strategy::None };
        if !self.is_covetous(id) || m.is_shopkeeper() || matches!(m.role, crate::entity::MonsterRole::Priest { .. }) {
            return Strategy::None;
        }
        let dstrat = match m.hp * 3 / m.hpmax.max(1) {
            0 => return Strategy::Heal,
            1 if !self.is_wizard(id) => return Strategy::Heal,
            1 | 2 => Strategy::Heal,
            _ => Strategy::None,
        };
        if self.w.flags.made_amulet {
            if let Some(s) = self.target_on(id, Want::Amulet) {
                return s;
            }
        }
        let order = if self.w.flags.invoked {
            [Want::Artifact, Want::Book, Want::Bell, Want::Candelabrum]
        } else {
            [Want::Book, Want::Bell, Want::Candelabrum, Want::Artifact]
        };
        order.iter().find_map(|w| self.target_on(id, *w)).unwrap_or(dstrat)
    }

    /// `choose_stairs()`: where a wounded covetous monster holes up.
    fn choose_stairs(&self, forward: bool) -> Option<Pos> {
        let lvl = self.lvl();
        let up = !forward;
        let same = lvl.stairs.iter().find(|s| s.up == up && s.dest.is_some_and(|d| d.dungeon == lvl.key.dungeon));
        same.or_else(|| lvl.stairs.iter().find(|s| s.dest.is_some_and(|d| d.dungeon != lvl.key.dungeon)))
            .or_else(|| lvl.stairs.iter().find(|s| s.up != up))
            .map(|s| s.pos)
    }

    /// `rloc_to()` with `RLOC_MSG`.
    fn relocate_monster(&mut self, id: MonsterId, to: Pos) {
        let Some(from) = self.mon(id).map(|m| m.pos) else { return };
        if from == to {
            return;
        }
        let saw = self.can_see_monster(id);
        self.move_monster(id, to);
        self.event(crate::event::GameEvent::MonsterMoved { id, from, to });
        let sees = self.can_see_monster(id);
        let name = capitalize(&self.mon_nam(id));
        match (saw, sees) {
            (true, true) => self.msg(format!("{name} vanishes and reappears.")),
            (false, true) => self.msg(format!("{name} suddenly appears!")),
            (true, false) => self.msg(format!("{name} suddenly disappears!")),
            _ => {}
        }
    }

    /// `mnearto()`: as close to `target` as there is room.
    fn monster_near(&mut self, id: MonsterId, target: Pos) -> bool {
        let spot = if self.lvl().is_empty_floor(target) && self.monster_at(target).is_none() && target != self.w.hero.pos {
            Some(target)
        } else {
            self.free_spot_near(target)
        };
        match spot {
            Some(p) => {
                self.relocate_monster(id, p);
                true
            }
            None => false,
        }
    }

    /// `tactics()`: a covetous monster's move toward what it wants, or to
    /// the stairs to heal. True if that used up its turn.
    pub(crate) fn tactics(&mut self, id: MonsterId) -> bool {
        let strat = self.strategy(id);
        let blocked = self.teleport_blocked();
        let hero = self.w.hero.pos;
        let Some(m) = self.mon(id).cloned() else { return false };
        match strat {
            Strategy::Heal | Strategy::None => {
                if strat == Strategy::Heal {
                    let stairs = self.choose_stairs(id.0 % 2 == 1);
                    let in_tower = self.in_wizard_tower(m.pos);
                    if in_tower || (self.is_wizard(id) && stairs.is_none() && !self.mon_has_amulet(id)) {
                        if !blocked && self.rng().rn2(3 + m.hp / 10) == 0 {
                            self.teleport_monster(id);
                        }
                    } else if let Some(s) = stairs.filter(|s| *s != m.pos) {
                        if !blocked && !self.monster_near(id, s) {
                            return false;
                        }
                    }
                    let Some(m) = self.mon(id).cloned() else { return true };
                    if m.pos.dist2(self.w.hero.pos) > 64 && m.hp <= m.hpmax - 8 {
                        let h = self.rng().rnd(8);
                        if let Some(mm) = self.mon_mut(id) {
                            mm.hp = (mm.hp + h).min(mm.hpmax);
                        }
                        return true;
                    }
                }
                let flee = self.mon(id).map_or(0, |m| m.flee);
                if !blocked && self.rng().rn2(if flee == 0 { 5 } else { 33 }) == 0 {
                    if let Some(p) = self.free_spot_near(hero) {
                        self.relocate_monster(id, p);
                    }
                }
                false
            }
            Strategy::Goal(place, want, target) => {
                if blocked && !m.pos.is_adjacent(target) {
                    return false;
                }
                if target == hero || place == Where::Hero {
                    if !blocked {
                        self.monster_near(id, target);
                    }
                    return false;
                }
                if place == Where::Ground {
                    let occupied = self.monster_at(target).is_some_and(|o| o != id);
                    if !occupied {
                        self.relocate_monster(id, target);
                        let found = self.lvl().objects_at(target).iter().copied().find(|o| self.wants(*o, want));
                        if let Some(o) = found {
                            if self.can_see_monster(id) {
                                self.msg(format!("{} picks up {}.", capitalize(&self.mon_nam(id)), self.doname(o)));
                            }
                            self.give_monster(o, id);
                            return true;
                        }
                        return false;
                    }
                    if !blocked && self.rng().rn2(5) == 0 {
                        if let Some(p) = self.free_spot_near(hero) {
                            self.relocate_monster(id, p);
                        }
                    }
                    return false;
                }
                if !blocked {
                    self.monster_near(id, target);
                }
                false
            }
        }
    }

    /// `In_W_tower()`: inside the Wizard's Tower proper.
    pub(crate) fn in_wizard_tower(&self, p: Pos) -> bool {
        let lvl = self.lvl();
        let tower = matches!(lvl.special.as_deref(), Some("wizard1" | "wizard2" | "wizard3"));
        tower && lvl.tele_regions.iter().any(|r| r.exclude.is_some_and(|(lo, hi)| crate::world::level::within(p, lo, hi)))
    }

    // ----- theft -----

    /// `stealamulet()`: a covetous monster's claw takes a quest artifact,
    /// the Amulet, or an invocation tool (real ones, or unidentified fakes).
    pub(crate) fn steal_amulet(&mut self, id: MonsterId) {
        let inv = self.w.hero.inventory.clone();
        let artifacts: Vec<ObjectId> = inv.iter().copied().filter(|o| self.wants(*o, Want::Artifact)).collect();
        let target = if !artifacts.is_empty() {
            let i = self.rng().rn2(artifacts.len() as i32) as usize;
            Some(artifacts[i])
        } else {
            let (real, fake) = if self.hero_has_amulet() {
                ("AMULET_OF_YENDOR", Some("FAKE_AMULET_OF_YENDOR"))
            } else if self.hero_carries("BELL_OF_OPENING") {
                ("BELL_OF_OPENING", Some("BELL"))
            } else if self.hero_carries("SPE_BOOK_OF_THE_DEAD") {
                ("SPE_BOOK_OF_THE_DEAD", None)
            } else if self.hero_carries("CANDELABRUM_OF_INVOCATION") {
                ("CANDELABRUM_OF_INVOCATION", None)
            } else {
                return;
            };
            let picks: Vec<ObjectId> = inv
                .iter()
                .copied()
                .filter(|o| self.is_kind(*o, real) || fake.is_some_and(|f| self.is_kind(*o, f) && !self.obj(*o).is_some_and(|x| x.known)))
                .collect();
            if picks.is_empty() {
                None
            } else {
                let i = self.rng().rn2(picks.len() as i32) as usize;
                Some(picks[i])
            }
        };
        let Some(o) = target else { return };
        let what = self.doname(o);
        self.detach_object(o);
        self.give_monster(o, id);
        self.msg(format!("{} steals {what}!", capitalize(&self.mon_nam(id))));
        let tports = self.mon(id).is_some_and(|m| self.cat.monster(m.kind).has(MonFlag::Tport));
        if tports && !self.teleport_blocked() {
            self.teleport_monster(id);
        }
    }

    // ----- the Wizard's mouth -----

    fn pick<'a>(&mut self, list: &[&'a str]) -> &'a str {
        list[self.rng().rn2(list.len() as i32) as usize]
    }

    /// `cuss()`: the Wizard taunts the hero (other cursing monsters swear).
    pub(crate) fn cuss(&mut self, id: MonsterId) {
        if self.hero_has(nethack_content::Property::Deaf) {
            return;
        }
        let Some(m) = self.mon(id).cloned() else { return };
        let name = capitalize(&self.mon_nam(id));
        if self.is_wizard(id) {
            if self.rng().rn2(5) == 0 {
                self.msg(format!("{name} laughs fiendishly."));
            } else if self.hero_has_amulet() && self.rng().rn2(INSULTS.len() as i32) == 0 {
                let i = self.pick(INSULTS);
                self.msg(format!("\"Relinquish the amulet, {i}!\""));
            } else if self.w.hero.hp < 5 && self.rng().rn2(2) == 0 {
                let ebbs = self.rng().rn2(2) != 0;
                let i = self.pick(INSULTS);
                if ebbs {
                    self.msg(format!("\"Even now thy life force ebbs, {i}!\""));
                } else {
                    self.msg(format!("\"Savor thy breath, {i}, it be thy last!\""));
                }
            } else if m.hp < 5 && self.rng().rn2(2) == 0 {
                let line = if self.rng().rn2(2) != 0 { "\"I shall return.\"" } else { "\"I'll be back.\"" };
                self.msg(line);
            } else {
                let mal = self.pick(MALEDICTIONS);
                let i = self.pick(INSULTS);
                self.msg(format!("\"{mal} {i}!\""));
            }
        } else if self.is_lminion(id) {
            if !self.quest_random_line("angel_cuss") {
                self.msg(format!("{name} curses at you!"));
            }
        } else {
            let minion = self.cat.monster(m.kind).has(MonFlag::Minion);
            if self.rng().rn2(if minion { 100 } else { 5 }) == 0 {
                self.msg(format!("{name} casts aspersions on your ancestry."));
            } else if !self.quest_random_line("demon_cuss") {
                self.msg(format!("{name} curses at you!"));
            }
        }
    }

    // ----- after the Wizard -----

    /// `clonewiz()`: "Double Trouble", sometimes carrying a fake Amulet.
    pub(crate) fn clone_wizard(&mut self) {
        let Some(k) = self.cat.monster_id("WIZARD_OF_YENDOR") else { return };
        let Some(p) = self.free_spot_near(self.w.hero.pos) else { return };
        self.w.uniques_made.retain(|u| *u != k);
        let opts = MakeOpts { peaceful: Some(false), asleep: Some(false), no_wait: true, ..Default::default() };
        let Some(clone) = self.make_monster(k, p, opts) else { return };
        if let Some(c) = self.mon_mut(clone) {
            c.tame = None;
        }
        if !self.hero_has_amulet() && self.rng().rn2(2) != 0 {
            self.mongets(clone, "FAKE_AMULET_OF_YENDOR");
        }
        if !self.hero_has(nethack_content::Property::ProtFromShapeChangers) {
            let i = self.rng().rn2(WIZARD_APPEARANCES.len() as i32) as usize;
            let look = self.cat.monster_id(WIZARD_APPEARANCES[i]);
            if let Some(c) = self.mon_mut(clone) {
                c.disguise = look.map(Disguise::Monster);
            }
        }
    }

    /// `wizdeadorgone()`: the first time the Wizard is gone, he starts
    /// coming back.
    pub(crate) fn wizard_gone(&mut self) {
        if !self.w.flags.demigod {
            self.w.flags.demigod = true;
            self.w.flags.demigod_timer = self.rng().rn1(250, 50) as u32;
        }
    }

    /// `resurrect()`: a new Wizard, or one from another level who isn't
    /// holding the Amulet, comes for the hero.
    pub(crate) fn resurrect(&mut self) {
        let Some(k) = self.cat.monster_id("WIZARD_OF_YENDOR") else { return };
        let here = self.here();
        let (wizard, verb) = if self.wizards_alive() == 0 {
            let Some(p) = self.free_spot_near(self.w.hero.pos) else { return };
            self.w.uniques_made.retain(|u| *u != k);
            (self.make_monster(k, p, MakeOpts { peaceful: Some(false), asleep: Some(false), ..Default::default() }), "kill")
        } else {
            let away: Vec<MonsterId> =
                self.w.monsters.iter().filter(|(_, m)| m.kind == k && m.level != here).map(|(id, _)| id).collect();
            let found = away.into_iter().find(|w| !self.mon_has_amulet(*w));
            let moved = found.and_then(|w| {
                let p = self.free_spot_near(self.w.hero.pos)?;
                self.place_monster(w, here, p);
                if let Some(m) = self.mon_mut(w) {
                    m.asleep = false;
                    m.frozen = 0;
                }
                Some(w)
            });
            (moved, "elude")
        };
        let Some(w) = wizard else { return };
        if let Some(m) = self.mon_mut(w) {
            m.tame = None;
            m.peaceful = false;
        }
        if !self.hero_has(nethack_content::Property::Deaf) {
            self.msg("A voice booms out...");
            self.msg(format!("\"So thou thought thou couldst {verb} me, fool.\""));
        }
        self.update_vision();
    }

    /// `intervene()`: the Wizard's spite toward whoever did him in.
    pub(crate) fn intervene(&mut self) {
        let astral = self.lvl().special.as_deref() == Some("astral");
        let which = if astral { self.rng().rnd(4) } else { self.rng().rn2(6) };
        match which {
            0 | 1 => self.msg("You feel vaguely nervous."),
            2 => {
                if !self.blind() {
                    self.msg("You notice a black glow surrounding you.");
                }
                self.rndcurse();
            }
            3 => self.aggravate(),
            4 => {
                self.summon_nasties(None);
            }
            _ => self.resurrect(),
        }
    }

    // ----- following the hero -----

    /// `levl_follower()`: adjacent monsters that come along when the hero
    /// changes levels.
    pub(crate) fn follows_hero(&self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id) else { return false };
        if !m.can_act() || m.trapped.is_some() || m.waiting {
            return false;
        }
        if self.is_wizard(id) && self.mon_has_amulet(id) {
            return false;
        }
        if m.is_tame() || self.is_wizard(id) {
            return true;
        }
        if m.is_shopkeeper() && m.shopkeeper().is_some_and(|s| s.following) {
            return true;
        }
        self.cat.monster(m.kind).has(MonFlag::Stalk) && (m.flee == 0 || self.hero_has_amulet())
    }

    // ----- the Riders -----

    pub(crate) fn is_rider(&self, kind: MonsterKind) -> bool {
        RIDERS.contains(&self.cat.monster(kind).id.as_str())
    }

    /// Riders' corpses get up again: a 1 in 3 chance each turn after 12,
    /// and always by 500 (`start_corpse_timeout()`).
    pub(crate) fn start_rider_revival(&mut self, corpse: ObjectId) {
        let mut when = 12u64;
        while when < 500 && self.rng().rn2(3) != 0 {
            when += 1;
        }
        let turn = self.w.turn + when;
        let key = self.object_level(corpse).unwrap_or(self.here());
        if let Some(l) = self.level_mut(key) {
            l.timers.push(LevelTimer { turn, kind: LevelTimerKind::Revive(corpse) });
        }
    }

    /// `revive_corpse()` from a Rider's `revive_mon()` timer: the corpse
    /// gets up wherever it is, even in a pack or a sack; a Rider kept down
    /// tries again.
    pub(crate) fn revive_rider(&mut self, corpse: ObjectId) {
        let Some(o) = self.obj(corpse).cloned() else { return };
        let cname = self.xname(corpse);
        let wielded = self.w.hero.equipment.weapon == Some(corpse);
        let mut container = None;
        let mut outer = o.loc;
        while let ObjLoc::Contained(c) = outer {
            container.get_or_insert(c);
            outer = self.obj(c).map_or(ObjLoc::Limbo, |x| x.loc);
        }
        let carrier = match outer {
            ObjLoc::Monster(m) => Some(m),
            _ => None,
        };
        let carrier_seen = carrier.is_some_and(|m| self.can_see_monster(m));
        let carrier_name = carrier.map(|m| self.mon_nam(m)).unwrap_or_default();
        let sack = container.map(|c| self.xname(c)).unwrap_or_default();
        let Some(m) = self.revive(corpse, false) else {
            if self.rng().rn2(99) != 0 {
                self.start_rider_revival(corpse);
            } else {
                self.msg("You feel much less hassled.");
            }
            return;
        };
        let mpos = self.mon(m).map_or(self.w.hero.pos, |x| x.pos);
        let seen = self.can_see_monster(m);
        match (o.loc, container) {
            (ObjLoc::Hero, _) if wielded => self.msg(format!("The {cname} writhes out of your grasp!")),
            (ObjLoc::Hero, _) => self.msg("You feel squirming in your backpack!"),
            (ObjLoc::Floor { pos, .. }, _) => {
                if self.can_see(pos) || seen {
                    let species = self.mon(m).map(|x| self.cat.monster(x.kind).id.clone()).unwrap_or_default();
                    let effect = match species.as_str() {
                        "DEATH" => " in a whirl of spectral skulls",
                        "PESTILENCE" => " in a churning pillar of flies",
                        "FAMINE" => " in a ring of withered crops",
                        _ => "",
                    };
                    if seen {
                        self.msg(format!("{} rises from the dead{effect}!", capitalize(&self.mon_nam(m))));
                    } else {
                        self.msg(format!("The {cname} disappears{effect}!"));
                    }
                }
            }
            (ObjLoc::Monster(_), _) => {
                if self.can_see(mpos) {
                    if carrier_seen {
                        let verb = if seen { "revives" } else { "disappears" };
                        self.msg(format!("Startled, {carrier_name} drops {} as it {verb}!", crate::naming::an(&cname)));
                    } else if seen {
                        self.msg(format!("{} suddenly appears!", capitalize(&self.mon_nam(m))));
                    }
                }
            }
            (ObjLoc::Contained(_), Some(_)) => {
                let who = if seen { capitalize(&self.a_monnam(m)) } else { "Something".to_string() };
                if carrier_seen {
                    self.msg(format!("{who} writhes out of the {sack}!"));
                } else if outer == ObjLoc::Hero {
                    self.msg(format!("{who} writhes out of {} in your pack!", crate::naming::an(&sack)));
                } else if matches!(outer, ObjLoc::Floor { pos, .. } if self.can_see(pos)) {
                    self.msg(format!("{who} escapes from {}!", crate::naming::an(&sack)));
                }
            }
            (ObjLoc::Buried { .. }, _) => {
                if self.can_see(mpos) {
                    let who = if seen { capitalize(&self.a_monnam(m)) } else { "Something".to_string() };
                    self.msg(format!("{who} claws itself out of the ground!"));
                } else if mpos.dist2(self.w.hero.pos) < 25 {
                    self.msg("You hear scratching noises.");
                }
            }
            _ => {}
        }
    }

    /// The level an object is kept with: its floor spot or grave, or
    /// whoever carries it or its outermost container (`obj_is_local()`).
    pub(crate) fn object_level(&self, id: ObjectId) -> Option<crate::world::LevelKey> {
        let mut loc = self.obj(id)?.loc;
        loop {
            match loc {
                ObjLoc::Floor { level, .. } | ObjLoc::Buried { level, .. } => return Some(level),
                ObjLoc::Hero => return Some(self.w.hero.level),
                ObjLoc::Monster(m) => return self.mon(m).map(|x| x.level),
                ObjLoc::Contained(c) => loc = self.obj(c)?.loc,
                ObjLoc::Limbo => return None,
            }
        }
    }

    /// Timers on objects that left `from` (carried by the hero, or by a
    /// monster that came along) go with them, so a Rider's corpse in the
    /// pack still gets up on the new level.
    pub(crate) fn move_object_timers(&mut self, from: crate::world::LevelKey) {
        let Some(timers) = self.level(from).map(|l| l.timers.clone()) else { return };
        let home = |g: &Game, kind: LevelTimerKind| match kind {
            LevelTimerKind::Revive(o) | LevelTimerKind::Zombify(o) => g.object_level(o).filter(|k| *k != from),
            LevelTimerKind::MeltIce(_) => None,
        };
        if !timers.iter().any(|t| home(self, t.kind).is_some()) {
            return;
        }
        let mut stay = Vec::new();
        for t in timers {
            match home(self, t.kind) {
                Some(k) => {
                    if let Some(l) = self.level_mut(k) {
                        l.timers.push(t);
                    }
                }
                None => stay.push(t),
            }
        }
        if let Some(l) = self.level_mut(from) {
            l.timers = stay;
        }
    }
}
