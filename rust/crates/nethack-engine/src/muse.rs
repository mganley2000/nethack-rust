//! Monsters using items (`src/muse.c`): healing and escapes when hurt,
//! wands, horns, and potions against the hero, and items that make them
//! stronger.

use nethack_content::{ArmorCategory, AttackType, MonFlag, MonsterClass, ObjectClass, Property, Resist};

use crate::combat::Killer;
use crate::entity::monster::seen;
use crate::entity::{Buc, SpeedMod};
use crate::event::{GameEvent, RayKind};
use crate::game::Game;
use crate::geom::{Dir, Pos};
use crate::ids::{MonsterId, ObjectId};
use crate::naming::{an, capitalize};
use crate::world::{DoorState, Terrain, TrapKind};

/// `BOLT_LIM`.
const BOLT_LIM: i32 = 8;

/// What `find_defensive()` settled on.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Defense {
    UnicornHorn(Option<ObjectId>),
    LizardCorpse(ObjectId),
    Bugle(ObjectId),
    Stairs(bool),
    TrapDoor(Pos),
    TeleportTrap(Pos),
    WandDigging(ObjectId),
    WandTeleportSelf(ObjectId),
    ScrollTeleport(ObjectId),
    Heal(ObjectId),
    WandCreateMonster(ObjectId),
    ScrollCreateMonster(ObjectId),
    UndeadTurning(ObjectId),
}

/// What `find_offensive()` settled on.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Offense {
    Ray(ObjectId, RayKind),
    Horn(ObjectId, RayKind),
    UndeadTurning(ObjectId),
    Striking(ObjectId),
    WandTeleport(ObjectId),
    Potion(ObjectId),
    ScrollEarth(ObjectId),
    Camera(ObjectId),
}

/// What `find_misc()` settled on.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Misc {
    GainLevel(ObjectId),
    Invisibility(ObjectId),
    Speed(ObjectId),
    Polymorph(ObjectId),
    PolyTrap(Pos),
    Bag(ObjectId),
    Bullwhip(ObjectId),
}

impl Game {
    fn mon_def(&self, id: MonsterId) -> nethack_content::MonsterDef {
        self.cat.monster(self.mon(id).expect("monster").kind).clone()
    }

    fn where_hero_is(&self, id: MonsterId) -> Pos {
        self.mon(id).and_then(|m| m.hero_seen_at).unwrap_or(self.w.hero.pos)
    }

    /// `m_seenres()`.
    pub(crate) fn m_seenres(&self, id: MonsterId, bit: u16) -> bool {
        self.mon(id).is_some_and(|m| m.seen_res & bit != 0)
    }

    /// `monstseesu()` / `monstunseesu()`: monsters watching the hero learn
    /// whether a resistance held.
    pub(crate) fn monsters_see_resist(&mut self, bit: u16, resisted: bool) {
        let hero = self.w.hero.pos;
        for id in self.monsters_here() {
            let sees = self.mon(id).is_some_and(|m| m.blinded == 0 && self.clear_line(m.pos, hero));
            if !sees {
                continue;
            }
            if let Some(m) = self.mon_mut(id) {
                if resisted {
                    m.seen_res |= bit;
                } else {
                    m.seen_res &= !bit;
                }
            }
        }
    }

    /// `lined_up()`: the hero is in a straight line within range.
    pub(crate) fn m_lined_up(&self, id: MonsterId) -> Option<Dir> {
        let m = self.mon(id)?;
        let target = self.where_hero_is(id);
        let (dx, dy) = (target.x - m.pos.x, target.y - m.pos.y);
        if (dx == 0 && dy == 0) || !(dx == 0 || dy == 0 || dx.abs() == dy.abs()) || dx.abs().max(dy.abs()) >= BOLT_LIM {
            return None;
        }
        if !self.clear_line(m.pos, target) {
            return None;
        }
        m.pos.dir_to(target)
    }

    /// `healmon()`.
    pub(crate) fn heal_monster(&mut self, id: MonsterId, amount: i32, overflow: i32) {
        if let Some(m) = self.mon_mut(id) {
            m.hp += amount;
            if m.hp > m.hpmax {
                m.hpmax += overflow;
                m.hp = m.hp.min(m.hpmax);
            }
        }
    }

    fn mcure_blindness(&mut self, id: MonsterId) {
        if self.mon(id).is_some_and(|m| m.blinded > 0) {
            if let Some(m) = self.mon_mut(id) {
                m.blinded = 0;
            }
            if self.can_see_monster(id) {
                self.msg(format!("{} can see again.", capitalize(&self.mon_nam(id))));
            }
        }
    }

    /// `mzapwand()`.
    fn mzapwand(&mut self, id: MonsterId, wand: ObjectId, at_self: bool) {
        if !self.can_see_monster(id) {
            let near = self.mon(id).is_some_and(|m| m.pos.dist2(self.w.hero.pos) <= (BOLT_LIM + 1) * (BOLT_LIM + 1));
            self.msg(format!("You hear a {} zap.", if near { "nearby" } else { "distant" }));
        } else if at_self {
            self.msg(format!("{} zaps {}self with {}!", capitalize(&self.mon_nam(id)), self.him(id), self.doname(wand)));
        } else {
            self.msg(format!("{} zaps {}!", capitalize(&self.mon_nam(id)), an(&self.xname(wand))));
            self.stop_occupation();
        }
        if let Some(o) = self.obj_mut(wand) {
            o.spe -= 1;
        }
    }

    fn mquaffmsg(&mut self, id: MonsterId, potion: ObjectId) {
        if self.can_see_monster(id) {
            let name = self.xname(potion);
            self.msg(format!("{} drinks {}!", capitalize(&self.mon_nam(id)), an(&name)));
        } else {
            self.msg("You hear a chugging sound.");
        }
    }

    fn mreadmsg(&mut self, id: MonsterId, scroll: ObjectId) {
        let name = self.xname(scroll);
        if self.can_see_monster(id) {
            self.msg(format!("{} reads {}!", capitalize(&self.mon_nam(id)), an(&name)));
        } else {
            self.msg(format!("You hear something reading {}.", an(&name)));
        }
        if self.mon(id).is_some_and(|m| m.confused) {
            self.msg(format!("Being confused, {} mispronounces the magic words...", self.mon_nam(id)));
        }
    }

    fn him(&self, id: MonsterId) -> &'static str {
        match self.pronoun(id) {
            "she" => "her",
            "he" => "him",
            _ => "it",
        }
    }

    /// `precheck()`: cursed wands may blow up. Returns false if the monster
    /// is gone or its item is.
    fn muse_precheck(&mut self, id: MonsterId, o: Option<ObjectId>) -> bool {
        let Some(o) = o else { return true };
        if self.object_is_class(o, ObjectClass::Wand) && self.obj(o).is_some_and(|x| x.buc == Buc::Cursed) && self.rng().rn2(100) == 0 {
            let spe = self.obj(o).map_or(0, |x| x.spe);
            let dam = self.rng().d(spe + 2, 6);
            if self.can_see_monster(id) {
                self.msg(format!("{} zaps {}, which suddenly explodes!", capitalize(&self.mon_nam(id)), an(&self.xname(o))));
            } else {
                self.msg("You hear a zap and an explosion in the distance.");
            }
            self.destroy_object(o);
            self.damage_monster(id, dam, Killer::Trap);
            return false;
        }
        true
    }

    fn monster_flee_for(&mut self, id: MonsterId) {
        let Some(m) = self.mon(id) else { return };
        if m.flee > 0 || self.cat.monster(m.kind).id == "WIZARD_OF_YENDOR" {
            return;
        }
        let t = 33 - 30 * m.hp / m.hpmax.max(1);
        if let Some(m) = self.mon_mut(id) {
            m.flee = t.max(1);
        }
    }

    // ----- defensive -----

    /// `find_defensive()`.
    fn find_defensive(&mut self, id: MonsterId, tryescape: bool) -> Option<Defense> {
        let m = self.mon(id)?.clone();
        let d = self.mon_def(id);
        if d.has(MonFlag::Animal) || d.has(MonFlag::Mindless) {
            return None;
        }
        let target = self.where_hero_is(id);
        if !tryescape && m.pos.dist2(target) > 25 {
            return None;
        }
        let unicorn = matches!(d.id.as_str(), "WHITE_UNICORN" | "GRAY_UNICORN" | "BLACK_UNICORN" | "KI_RIN");
        if m.confused || m.stunned || m.blinded > 0 {
            let horn = if d.has(MonFlag::NoHands) {
                None
            } else {
                m.inventory.iter().copied().find(|o| self.is_kind(*o, "UNICORN_HORN") && self.obj(*o).is_some_and(|x| x.buc != Buc::Cursed))
            };
            if horn.is_some() || unicorn {
                return Some(Defense::UnicornHorn(horn));
            }
        }
        if m.confused || m.stunned {
            let lizard = m.inventory.iter().copied().find(|o| self.is_kind(*o, "CORPSE") && self.obj(*o).and_then(|x| x.corpse_of).is_some_and(|c| self.cat.monster(c).id == "LIZARD"));
            if let Some(l) = lizard {
                return Some(Defense::LizardCorpse(l));
            }
        }
        let heal = |g: &Game| ["POT_FULL_HEALING", "POT_EXTRA_HEALING", "POT_HEALING"].iter().find_map(|k| g.m_carrying(id, k)).map(Defense::Heal);
        if m.blinded > 0 && !d.has(MonFlag::NoHands) && d.id != "PESTILENCE" {
            if let Some(h) = heal(self) {
                return Some(h);
            }
        }
        // Monsters aren't given wands of undead turning, but one that
        // picked one up turns it on a hero wielding a cockatrice corpse.
        let petrifier = self.w.hero.equipment.weapon.is_some_and(|w| {
            self.is_kind(w, "CORPSE") && self.obj(w).and_then(|o| o.corpse_of).is_some_and(|c| matches!(self.cat.monster(c).id.as_str(), "COCKATRICE" | "CHICKATRICE"))
        });
        let turns_to_stone = d.class == MonsterClass::Golem && d.id != "STONE_GOLEM";
        if !m.peaceful && !d.has(MonFlag::NoHands) && petrifier && !turns_to_stone && !d.resists(Resist::Stone) && self.m_lined_up(id).is_some() {
            if let Some(w) = m.inventory.iter().copied().find(|o| self.is_kind(*o, "WAN_UNDEAD_TURNING") && self.obj(*o).is_some_and(|x| x.spe > 0)) {
                return Some(Defense::UndeadTurning(w));
            }
        }
        if !tryescape {
            let fraction = match self.w.hero.xlevel {
                l if l < 10 => 5,
                l if l < 14 => 4,
                _ => 3,
            };
            if m.hp >= m.hpmax || (m.hp >= 10 && m.hp * fraction >= m.hpmax) {
                return None;
            }
            if m.peaceful {
                return if d.has(MonFlag::NoHands) { None } else { heal(self) };
            }
        }
        let immobile = d.speed == 0;
        let mut found: Option<Defense> = None;
        if !immobile && m.trapped.is_none() && !m.holding_hero {
            if let Some(st) = self.lvl().stairs.iter().find(|s| s.pos == m.pos).cloned() {
                if st.up || !d.has(MonFlag::Fly) {
                    found = Some(Defense::Stairs(st.up));
                }
            } else {
                let spots: Vec<Pos> = std::iter::once(m.pos).chain(m.pos.neighbors()).collect();
                for p in spots {
                    if p == self.w.hero.pos || (p != m.pos && self.monster_at(p).is_some()) {
                        continue;
                    }
                    let Some(t) = self.lvl().trap_at(p).cloned() else { continue };
                    if self.boulder_at(p).is_some() && !d.has(MonFlag::RockThrow) && d.size >= nethack_content::Size::Small {
                        continue;
                    }
                    if matches!(t.kind, TrapKind::Hole | TrapKind::TrapDoor)
                        && !d.has(MonFlag::Fly)
                        && !m.is_shopkeeper()
                        && !matches!(m.role, crate::entity::MonsterRole::Priest { .. })
                        && self.w.dungeon.below(self.here()).is_some()
                    {
                        found = Some(Defense::TrapDoor(p));
                        break;
                    } else if t.kind == TrapKind::Teleport {
                        found = Some(Defense::TeleportTrap(p));
                    }
                }
            }
        }
        if d.has(MonFlag::NoHands) {
            return found;
        }
        if d.has(MonFlag::Merc) {
            if let Some(b) = self.m_carrying(id, "BUGLE") {
                let sleepy = self.monsters_here().into_iter().any(|o| {
                    self.mon(o).is_some_and(|om| {
                        o != id && om.pos.dist(m.pos) <= 3 && self.cat.monster(om.kind).has(MonFlag::Merc) && self.cat.monster(om.kind).id != "GUARD" && (om.asleep || om.frozen > 0)
                    })
                });
                if sleepy {
                    found = Some(Defense::Bugle(b));
                }
            }
        }
        if found.is_some() {
            return found;
        }
        let trap_here = self.lvl().trap_at(m.pos).is_some_and(|t| !matches!(t.kind, TrapKind::Pit | TrapKind::SpikedPit | TrapKind::Web | TrapKind::BearTrap));
        let terrain = self.lvl().terrain(m.pos);
        let noteleport = self.teleport_blocked();
        for &o in &m.inventory {
            if found.is_some() && self.rng().rn2(3) == 0 {
                break;
            }
            if matches!(found, Some(Defense::WandDigging(_))) {
                break;
            }
            let Some(x) = self.obj(o) else { continue };
            let k = self.cat.object(x.kind).id.clone();
            match k.as_str() {
                "WAN_DIGGING"
                    if x.spe > 0
                        && !m.holding_hero
                        && !trap_here
                        && !m.is_shopkeeper()
                        && !matches!(m.role, crate::entity::MonsterRole::Priest { .. })
                        && !d.has(MonFlag::Fly)
                        && !self.in_sokoban()
                        && !self.lvl().flags.hard_floor
                        && self.w.dungeon.below(self.here()).is_some()
                        && !matches!(terrain, Terrain::Ice | Terrain::Pool | Terrain::Moat | Terrain::Lava) =>
                {
                    found = Some(Defense::WandDigging(o));
                }
                "WAN_TELEPORTATION" if x.spe > 0 && !noteleport => found = Some(Defense::WandTeleportSelf(o)),
                "SCR_TELEPORTATION"
                    if m.blinded == 0 && !d.has(MonFlag::NoEyes) && !noteleport && (x.buc != Buc::Cursed || !m.is_shopkeeper()) =>
                {
                    found = Some(Defense::ScrollTeleport(o))
                }
                "POT_FULL_HEALING" | "POT_EXTRA_HEALING" | "POT_HEALING" if d.id != "PESTILENCE" => found = Some(Defense::Heal(o)),
                "POT_SICKNESS" if d.id == "PESTILENCE" => found = Some(Defense::Heal(o)),
                "WAN_CREATE_MONSTER" if x.spe > 0 => found = Some(Defense::WandCreateMonster(o)),
                "SCR_CREATE_MONSTER" => found = Some(Defense::ScrollCreateMonster(o)),
                _ => {}
            }
        }
        found
    }

    /// `use_defensive()`. Returns true if the monster used its move.
    fn use_defensive(&mut self, id: MonsterId, what: Defense) -> bool {
        let item = match what {
            Defense::UnicornHorn(o) => o,
            Defense::LizardCorpse(o)
            | Defense::Bugle(o)
            | Defense::WandDigging(o)
            | Defense::WandTeleportSelf(o)
            | Defense::ScrollTeleport(o)
            | Defense::Heal(o)
            | Defense::WandCreateMonster(o)
            | Defense::ScrollCreateMonster(o)
            | Defense::UndeadTurning(o) => Some(o),
            _ => None,
        };
        if !self.muse_precheck(id, item) {
            return true;
        }
        let vismon = self.can_see_monster(id);
        let name = capitalize(&self.mon_nam(id));
        match what {
            Defense::UnicornHorn(o) => {
                if vismon {
                    if o.is_some() {
                        self.msg(format!("{name} uses a unicorn horn!"));
                    } else {
                        self.msg(format!("The tip of {}'s horn glows!", self.mon_nam(id)));
                    }
                }
                if self.mon(id).is_some_and(|m| m.blinded > 0) {
                    self.mcure_blindness(id);
                } else {
                    if let Some(m) = self.mon_mut(id) {
                        m.confused = false;
                        m.stunned = false;
                    }
                    if vismon {
                        self.msg(format!("{name} seems steadier now."));
                    }
                }
            }
            Defense::LizardCorpse(o) => {
                if vismon {
                    self.msg(format!("{name} eats a lizard corpse."));
                }
                if let Some(m) = self.mon_mut(id) {
                    m.confused = false;
                    m.stunned = false;
                }
                self.use_up(o);
            }
            Defense::Bugle(o) => {
                if vismon {
                    self.msg(format!("{name} plays {}!", self.doname(o)));
                } else {
                    self.msg("You hear a bugle playing reveille!");
                }
                for other in self.monsters_here() {
                    let merc = self.mon(other).is_some_and(|om| self.cat.monster(om.kind).has(MonFlag::Merc) && self.cat.monster(om.kind).id != "GUARD");
                    if merc {
                        if let Some(om) = self.mon_mut(other) {
                            om.asleep = false;
                            om.frozen = 0;
                            om.peaceful = false;
                        }
                    }
                }
            }
            Defense::Stairs(up) => {
                self.monster_flee_for(id);
                let here = self.here();
                let dest = if up { self.w.dungeon.above(here) } else { self.w.dungeon.below(here) };
                if vismon {
                    self.msg(format!("{name} escapes {}stairs!", if up { "up" } else { "down" }));
                }
                match dest {
                    Some(dest) => self.migrate_monster(id, dest),
                    None => self.delete_monster(id, false),
                }
            }
            Defense::TrapDoor(p) | Defense::TeleportTrap(p) => {
                self.monster_flee_for(id);
                let kind = self.lvl().trap_at(p).map_or(TrapKind::TrapDoor, |t| t.kind);
                if self.can_see(p) {
                    let verb = if self.mon_def(id).has(MonFlag::Fly) { "flies" } else { "jumps" };
                    self.msg(format!("{name} {verb} {} {}!", if kind == TrapKind::Teleport { "onto" } else { "into" }, an(kind.name())));
                    if let Some(t) = self.lvl_mut().trap_at_mut(p) {
                        t.seen = true;
                    }
                }
                self.move_monster(id, p);
                if kind == TrapKind::Teleport {
                    if !self.teleport_blocked() {
                        self.teleport_monster(id);
                    }
                } else if let Some(dest) = self.w.dungeon.below(self.here()) {
                    self.migrate_monster(id, dest);
                }
            }
            Defense::WandDigging(o) => {
                self.monster_flee_for(id);
                self.mzapwand(id, o, false);
                if vismon {
                    self.learn_type(o);
                }
                let pos = self.mon(id).map_or(self.w.hero.pos, |m| m.pos);
                let t = self.lvl().terrain(pos);
                if !t.is_floor() || self.lvl().stairs.iter().any(|s| s.pos == pos) {
                    self.msg("The digging ray is ineffective.");
                    return true;
                }
                if self.can_see(pos) {
                    self.msg(format!("{name} has made a hole in the {}.", self.surface(pos)));
                    let verb = if self.mon_def(id).has(MonFlag::Fly) { "dives" } else { "falls" };
                    self.msg(format!("{name} {verb} through..."));
                } else {
                    self.msg(format!("You hear something crash through the {}.", self.surface(pos)));
                }
                self.add_trap_at(pos, TrapKind::Hole);
                if let Some(dest) = self.w.dungeon.below(self.here()) {
                    self.migrate_monster(id, dest);
                }
            }
            Defense::WandTeleportSelf(o) => {
                if self.mon(id).is_some_and(|m| m.is_shopkeeper() || matches!(m.role, crate::entity::MonsterRole::Priest { .. })) {
                    return true;
                }
                self.monster_flee_for(id);
                self.mzapwand(id, o, true);
                self.monster_teleports(id, vismon.then_some(o));
            }
            Defense::ScrollTeleport(o) => {
                if self.mon(id).is_some_and(|m| m.is_shopkeeper() || matches!(m.role, crate::entity::MonsterRole::Priest { .. })) {
                    return true;
                }
                self.monster_flee_for(id);
                let cursed = self.obj(o).is_some_and(|x| x.buc == Buc::Cursed) || self.mon(id).is_some_and(|m| m.confused);
                self.mreadmsg(id, o);
                self.use_up(o);
                if cursed {
                    let here = self.here();
                    let dest = if self.rng().rn2(2) == 0 { self.w.dungeon.above(here) } else { self.w.dungeon.below(here) };
                    match dest {
                        Some(dest) => self.migrate_monster(id, dest),
                        None => {
                            if vismon {
                                self.msg(format!("{name} shudders for a moment."));
                            }
                        }
                    }
                } else {
                    self.monster_teleports(id, None);
                }
            }
            Defense::Heal(o) => {
                self.mquaffmsg(id, o);
                let buc = self.obj(o).map_or(Buc::Uncursed, |x| x.buc);
                let kind = self.kind_id(o);
                match kind.as_str() {
                    "POT_HEALING" => {
                        let n = self.rng().d(6 + 2 * buc.sign(), 4);
                        self.heal_monster(id, n, 1);
                        if buc != Buc::Cursed {
                            self.mcure_blindness(id);
                        }
                        if vismon {
                            self.msg(format!("{name} looks better."));
                        }
                    }
                    "POT_EXTRA_HEALING" => {
                        let n = self.rng().d(6 + 2 * buc.sign(), 8);
                        self.heal_monster(id, n, if buc == Buc::Blessed { 5 } else { 2 });
                        self.mcure_blindness(id);
                        if vismon {
                            self.msg(format!("{name} looks much better."));
                        }
                    }
                    _ => {
                        let max = self.mon(id).map_or(0, |m| m.hpmax);
                        self.heal_monster(id, max, if buc == Buc::Blessed { 8 } else { 4 });
                        if kind != "POT_SICKNESS" {
                            self.mcure_blindness(id);
                        }
                        if vismon {
                            self.msg(format!("{name} looks completely healed."));
                        }
                    }
                }
                if vismon {
                    self.learn_type(o);
                }
                self.use_up(o);
            }
            Defense::WandCreateMonster(o) => {
                let pos = self.mon(id).map_or(self.w.hero.pos, |m| m.pos);
                self.mzapwand(id, o, false);
                let made = self.create_monster_near(pos);
                if made.is_some_and(|n| self.can_see_monster(n)) && vismon {
                    self.learn_type(o);
                }
            }
            Defense::ScrollCreateMonster(o) => {
                let pos = self.mon(id).map_or(self.w.hero.pos, |m| m.pos);
                let mut cnt = 1;
                if self.rng().rn2(73) == 0 {
                    cnt += self.rng().rnd(4);
                }
                let confused = self.mon(id).is_some_and(|m| m.confused);
                if confused || self.obj(o).is_some_and(|x| x.buc == Buc::Cursed) {
                    cnt += 12;
                }
                self.mreadmsg(id, o);
                let mut seen_one = false;
                for _ in 0..cnt {
                    let made = if confused {
                        let blob = self.cat.monster_id("ACID_BLOB");
                        self.free_spot_near(pos).zip(blob).and_then(|(p, k)| self.make_monster(k, p, crate::gen::MakeOpts::default()))
                    } else {
                        self.create_monster_near(pos)
                    };
                    seen_one |= made.is_some_and(|n| self.can_see_monster(n));
                }
                if seen_one {
                    self.learn_type(o);
                }
                self.use_up(o);
            }
            Defense::UndeadTurning(o) => {
                let Some(dir) = self.m_lined_up(id) else { return false };
                self.mzapwand(id, o, false);
                let range = self.rng().rn1(8, 6);
                self.monster_beam(id, o, dir, range, vismon);
            }
        }
        true
    }

    /// `m_use_undead_turning()`: worth a charge if the hero carries a
    /// corpse, or one lies in line between the monster and three squares
    /// past the hero.
    fn undead_turning_worthwhile(&self, id: MonsterId) -> bool {
        if self.w.hero.inventory.iter().any(|o| self.is_kind(*o, "CORPSE")) {
            return true;
        }
        let Some(m) = self.mon(id) else { return false };
        let target = self.where_hero_is(id);
        let (sx, sy) = ((target.x - m.pos.x).signum(), (target.y - m.pos.y).signum());
        let a = Pos::new(self.w.hero.pos.x + sx * 3, self.w.hero.pos.y + sy * 3);
        let (tx, ty) = (a.x - m.pos.x, a.y - m.pos.y);
        if (tx == 0 && ty == 0) || !(tx == 0 || ty == 0 || tx.abs() == ty.abs()) || tx.abs().max(ty.abs()) >= BOLT_LIM {
            return false;
        }
        let mut p = m.pos;
        while p != a {
            p = p.offset(tx.signum(), ty.signum());
            if !p.is_ok() || !self.lvl().terrain(p).is_clear() {
                return false;
            }
            if self.lvl().objects_at(p).iter().any(|o| self.is_kind(*o, "CORPSE")) {
                return true;
            }
        }
        false
    }

    /// `m_tele()`.
    fn monster_teleports(&mut self, id: MonsterId, learn: Option<ObjectId>) {
        if self.teleport_blocked() {
            return;
        }
        if let Some(o) = learn {
            self.learn_type(o);
        }
        let seen = self.can_see_monster(id);
        self.teleport_monster(id);
        if seen && !self.can_see_monster(id) {
            self.msg(format!("{} suddenly disappears!", capitalize(&self.mon_nam(id))));
        }
    }

    fn add_trap_at(&mut self, p: Pos, kind: TrapKind) {
        if self.lvl().trap_at(p).is_none() {
            self.lvl_mut().traps.push(crate::world::Trap::new(kind, p));
        }
    }

    // ----- offensive -----

    /// `find_offensive()`: the highest-priority usable attack item.
    fn find_offensive(&mut self, id: MonsterId) -> Option<Offense> {
        let m = self.mon(id)?.clone();
        let d = self.mon_def(id);
        if m.peaceful || d.has(MonFlag::Animal) || d.has(MonFlag::Mindless) || d.has(MonFlag::NoHands) {
            return None;
        }
        self.m_lined_up(id)?;
        let target = self.where_hero_is(id);
        let adjacent = m.pos.is_adjacent(target);
        let reflection_skip = self.m_seenres(id, seen::REFL) || adjacent;
        let hard_helmet = self.monster_armor(id, ArmorCategory::Helm).is_some_and(|h| self.otyp(h).is_some_and(|k| self.cat.object(k).material.is_metallic()));
        let helpless = self.w.helpless > 0;
        let mut best: Option<(usize, Offense)> = None;
        let consider = |rank: usize, what: Offense, best: &mut Option<(usize, Offense)>| {
            if best.is_none_or(|(r, _)| rank < r) {
                *best = Some((rank, what));
            }
        };
        for &o in &m.inventory {
            let Some(x) = self.obj(o).cloned() else { continue };
            let k = self.cat.object(x.kind).id.clone();
            let charged = x.spe > 0;
            if !reflection_skip && charged {
                let ray = match k.as_str() {
                    "WAN_DEATH" if !self.m_seenres(id, seen::MAGR) => Some((0, RayKind::Death)),
                    "WAN_SLEEP" if !helpless && !self.m_seenres(id, seen::SLEEP) => Some((1, RayKind::Sleep)),
                    "WAN_FIRE" if !self.m_seenres(id, seen::FIRE) => Some((2, RayKind::Fire)),
                    "WAN_COLD" if !self.m_seenres(id, seen::COLD) => Some((4, RayKind::Cold)),
                    "WAN_LIGHTNING" if !self.m_seenres(id, seen::ELEC) => Some((6, RayKind::Lightning)),
                    "WAN_MAGIC_MISSILE" if !self.m_seenres(id, seen::MAGR) => Some((7, RayKind::MagicMissile)),
                    _ => None,
                };
                if let Some((rank, kind)) = ray {
                    consider(rank, Offense::Ray(o, kind), &mut best);
                }
                let blows = !d.has(MonFlag::NoHead);
                if k == "FIRE_HORN" && blows && !self.m_seenres(id, seen::FIRE) {
                    consider(3, Offense::Horn(o, RayKind::Fire), &mut best);
                }
                if k == "FROST_HORN" && blows && !self.m_seenres(id, seen::COLD) {
                    consider(5, Offense::Horn(o, RayKind::Cold), &mut best);
                }
            }
            match k.as_str() {
                "WAN_UNDEAD_TURNING" if charged && self.undead_turning_worthwhile(id) => consider(8, Offense::UndeadTurning(o), &mut best),
                "WAN_STRIKING" if charged && !self.m_seenres(id, seen::MAGR) => consider(9, Offense::Striking(o), &mut best),
                "WAN_TELEPORTATION"
                    if charged && !self.hero_has(Property::TeleportControl) && !self.teleport_blocked() && {
                        let on_scary = self.hero_on_elbereth();
                        let stairs = self.lvl().stairs.iter().any(|s| s.pos == self.w.hero.pos);
                        on_scary || stairs
                    } =>
                {
                    consider(10, Offense::WandTeleport(o), &mut best)
                }
                "POT_PARALYSIS" if !helpless => consider(11, Offense::Potion(o), &mut best),
                "POT_BLINDNESS" if d.attack(AttackType::Gaze).is_none() => consider(12, Offense::Potion(o), &mut best),
                "POT_CONFUSION" => consider(13, Offense::Potion(o), &mut best),
                "POT_SLEEPING" if !self.m_seenres(id, seen::SLEEP) => consider(14, Offense::Potion(o), &mut best),
                "POT_ACID" if !self.m_seenres(id, seen::ACID) => consider(15, Offense::Potion(o), &mut best),
                "SCR_EARTH"
                    if (hard_helmet || m.confused || d.has(MonFlag::Amorphous) || d.has(MonFlag::WallWalk) || d.has(MonFlag::Unsolid) || self.rng().rn2(10) == 0)
                        && m.pos.dist2(target) <= 2
                        && m.blinded == 0
                        && !d.has(MonFlag::NoEyes) =>
                {
                    consider(16, Offense::ScrollEarth(o), &mut best)
                }
                "EXPENSIVE_CAMERA" if !self.blind() && m.pos.dist2(target) <= 2 && charged && self.rng().rn2(6) == 0 => {
                    consider(17, Offense::Camera(o), &mut best)
                }
                _ => {}
            }
        }
        best.map(|(_, w)| w)
    }

    /// `use_offensive()`. Returns true if the monster used its move.
    fn use_offensive(&mut self, id: MonsterId, what: Offense) -> bool {
        let item = match what {
            Offense::Ray(o, _) | Offense::Horn(o, _) | Offense::UndeadTurning(o) | Offense::Striking(o) | Offense::WandTeleport(o) | Offense::ScrollEarth(o) | Offense::Camera(o) => o,
            Offense::Potion(o) => o,
        };
        if !matches!(what, Offense::Potion(_)) && !self.muse_precheck(id, Some(item)) {
            return true;
        }
        let Some(m) = self.mon(id).cloned() else { return true };
        let Some(dir) = self.m_lined_up(id) else { return false };
        let oseen = self.can_see_monster(id);
        let name = capitalize(&self.mon_nam(id));
        match what {
            Offense::Ray(o, kind) => {
                self.mzapwand(id, o, false);
                if oseen {
                    self.learn_type(o);
                }
                let dice = if kind == RayKind::MagicMissile { 2 } else { 6 };
                let ray = crate::magic::ray_name(kind, crate::magic::Source::Wand);
                self.monster_buzz(id, kind, dir, dice, ray);
            }
            Offense::Horn(o, kind) => {
                if oseen {
                    self.msg(format!("{name} plays {} directed at you!", an(&self.xname(o))));
                    self.learn_type(o);
                } else {
                    self.msg("You hear a horn being played.");
                }
                self.stop_occupation();
                if let Some(x) = self.obj_mut(o) {
                    x.spe -= 1;
                }
                let dice = self.rng().rn1(6, 6);
                let ray = if kind == RayKind::Fire { "blast of fire" } else { "blast of frost" };
                self.monster_buzz(id, kind, dir, dice, ray);
            }
            Offense::UndeadTurning(o) | Offense::Striking(o) | Offense::WandTeleport(o) => {
                self.mzapwand(id, o, false);
                let range = self.rng().rn1(8, 6);
                self.monster_beam(id, o, dir, range, oseen);
                if matches!(what, Offense::Striking(_)) {
                    if let Some(mm) = self.mon_mut(id) {
                        mm.wand_exp = true;
                    }
                }
            }
            Offense::ScrollEarth(o) => {
                let blessed = self.obj(o).is_some_and(|x| x.buc == Buc::Blessed);
                let cursed = self.obj(o).is_some_and(|x| x.buc == Buc::Cursed);
                self.mreadmsg(id, o);
                if oseen {
                    self.msg(format!("The ceiling rumbles {} {}!", if blessed { "around" } else { "above" }, self.mon_nam(id)));
                    self.learn_type(o);
                }
                self.use_up(o);
                let k = self.kind_of("BOULDER");
                for p in std::iter::once(m.pos).chain(m.pos.neighbors()).collect::<Vec<_>>() {
                    let ok = if p == m.pos { !blessed } else { !cursed };
                    if !ok || p == self.w.hero.pos || !self.lvl().terrain(p).is_walkable() {
                        continue;
                    }
                    if let Some(victim) = self.monster_at(p) {
                        let hard = self.monster_armor(victim, ArmorCategory::Helm).is_some_and(|h| self.otyp(h).is_some_and(|k| self.cat.object(k).material.is_metallic()));
                        let dmg = if hard { 2 } else { self.rng().rnd(20) };
                        if self.can_see_monster(victim) {
                            self.msg(format!("{} is hit by a boulder!", capitalize(&self.mon_nam(victim))));
                        }
                        self.damage_monster(victim, dmg, Killer::Monster(id));
                    }
                    let b = self.make_object(k, false);
                    self.place_here(b, p);
                }
                if m.pos.is_adjacent(self.w.hero.pos) && !cursed {
                    let hard_hat = self.w.hero.equipment.helm.is_some_and(|h| self.obj(h).is_some_and(|x| self.cat.object(x.kind).material.is_metallic()));
                    let dmg = if hard_hat { 2 } else { self.rng().rnd(20) };
                    if hard_hat {
                        self.msg("Fortunately, you are wearing a hard hat.");
                    } else {
                        self.msg("You are hit by a boulder!");
                    }
                    let b = self.make_object(k, false);
                    let hero = self.w.hero.pos;
                    self.place_here(b, hero);
                    self.hurt_hero(dmg, "a scroll of earth");
                }
                self.update_vision();
            }
            Offense::Camera(o) => {
                if !self.blind() {
                    self.msg(format!("{name} takes a picture of you with {}!", an(&self.xname(o))));
                    self.msg("You are blinded by the flash of light!");
                    let t = self.rng().rnd(51);
                    self.w.hero.props.add_timeout(Property::Blinded, t);
                }
                if let Some(x) = self.obj_mut(o) {
                    x.spe -= 1;
                }
            }
            Offense::Potion(o) => {
                if self.can_see(m.pos) {
                    let pname = self.xname(o);
                    self.msg(format!("{name} hurls {}!", an(&pname)));
                }
                let range = m.pos.dist(self.where_hero_is(id));
                self.monster_throws_one(id, o, dir, range, None);
            }
        }
        true
    }

    /// A monster's ray; the first attack wand it ever zaps misses
    /// (`buzz_force_miss()`).
    pub(crate) fn monster_buzz(&mut self, id: MonsterId, kind: RayKind, dir: Dir, dice: i32, name: &str) {
        let Some(m) = self.mon(id).cloned() else { return };
        self.buzz_force_miss = !m.wand_exp;
        self.buzz(m.pos, kind, dir, dice, name, m.mlevel.max(6), Killer::Monster(id));
        self.buzz_force_miss = false;
        if let Some(mm) = self.mon_mut(id) {
            mm.wand_exp = true;
        }
    }

    /// `mbhit()` with `mbhitm()`: striking, teleportation, or undead
    /// turning from a monster.
    fn monster_beam(&mut self, id: MonsterId, wand: ObjectId, dir: Dir, range: i32, oseen: bool) {
        let striking = self.is_kind(wand, "WAN_STRIKING");
        let undead = self.is_kind(wand, "WAN_UNDEAD_TURNING");
        let Some(mut p) = self.mon(id).map(|m| m.pos) else { return };
        let mut range = range;
        while range > 0 {
            range -= 1;
            let next = p.step(dir);
            if !next.is_ok() {
                break;
            }
            p = next;
            if p == self.w.hero.pos && undead {
                self.unturn_you(false);
                if oseen {
                    self.learn_type(wand);
                }
                range -= 3;
            } else if let Some(victim) = self.monster_at(p).filter(|_| undead) {
                let mut wake = self.unturn_dead(Some(victim), false) > 0;
                if self.mon(victim).is_some_and(|v| self.cat.monster(v.kind).has(MonFlag::Undead)) {
                    wake = true;
                    let mut dmg = self.rng().rnd(8);
                    if self.monster_resists(victim, 12) {
                        dmg = (dmg + 1) / 2;
                    }
                    self.damage_monster(victim, dmg, Killer::Monster(id));
                }
                if wake {
                    self.wake_monster(victim);
                    if oseen {
                        self.learn_type(wand);
                    }
                }
                range -= 3;
            } else if p == self.w.hero.pos {
                if striking {
                    if self.hero_has(Property::Antimagic) {
                        self.monsters_see_resist(seen::MAGR, true);
                        self.msg("Boing!");
                        if oseen {
                            self.learn_type(wand);
                        }
                    } else if self.rng().rnd(20) < 10 + self.hero_ac() {
                        self.monsters_see_resist(seen::MAGR, false);
                        self.msg("The wand hits you!");
                        let mut dmg = self.rng().d(2, 12);
                        if self.hero_has(Property::HalfSpdam) {
                            dmg = (dmg + 1) / 2;
                        }
                        let k = self.killer_name(id);
                        self.hurt_hero(dmg, &format!("{k}'s wand"));
                        if oseen {
                            self.learn_type(wand);
                        }
                    } else {
                        self.msg("The wand misses you.");
                    }
                    self.stop_occupation();
                } else {
                    self.teleport_hero();
                    if oseen {
                        self.learn_type(wand);
                    }
                }
                range -= 3;
            } else if let Some(victim) = self.monster_at(p) {
                if striking {
                    if self.monster_resists_magic(victim) {
                        self.msg("Boing!");
                    } else if self.rng().rnd(20) < 10 + self.monster_ac(victim) {
                        let dmg = self.rng().d(2, 12);
                        if self.can_see_monster(victim) {
                            self.msg(format!("The wand hits {}!", self.mon_nam(victim)));
                        }
                        self.damage_monster(victim, dmg, Killer::Monster(id));
                    } else if self.can_see_monster(victim) {
                        self.msg(format!("The wand misses {}.", self.mon_nam(victim)));
                    }
                } else if !self.teleport_blocked() {
                    self.teleport_monster(victim);
                }
                range -= 3;
            }
            if undead && self.revive_corpses_at(p) {
                if oseen {
                    self.learn_type(wand);
                }
                range -= 1;
            }
            match self.lvl().terrain(p) {
                Terrain::Door(DoorState::Closed | DoorState::Locked) => {
                    if striking {
                        let t = Terrain::Door(DoorState::Broken);
                        self.lvl_mut().set_terrain(p, t);
                        self.event(GameEvent::TerrainChanged { pos: p, terrain: t });
                        if self.can_see(p) {
                            self.msg("The door crashes open!");
                        }
                    }
                    break;
                }
                t if !t.is_clear() => break,
                _ => {}
            }
        }
    }

    // ----- miscellaneous -----

    /// `find_misc()`.
    fn find_misc(&mut self, id: MonsterId) -> Option<Misc> {
        let m = self.mon(id)?.clone();
        let d = self.mon_def(id);
        if d.has(MonFlag::Animal) || d.has(MonFlag::Mindless) {
            return None;
        }
        if m.pos.dist2(self.where_hero_is(id)) > 36 {
            return None;
        }
        if !m.holding_hero && d.speed > 0 && m.trapped.is_none() && d.difficulty < 6 {
            for p in std::iter::once(m.pos).chain(m.pos.neighbors()) {
                if p == self.w.hero.pos || (p != m.pos && self.monster_at(p).is_some()) {
                    continue;
                }
                let iron_shoes = self.monster_armor(id, ArmorCategory::Boots).is_some_and(|b| self.is_kind(b, "IRON_SHOES"));
                if self.lvl().trap_at(p).is_some_and(|t| t.kind == TrapKind::Polymorph) && !iron_shoes {
                    return Some(Misc::PolyTrap(p));
                }
            }
        }
        if d.has(MonFlag::NoHands) {
            return None;
        }
        let gazer = d.attack(AttackType::Gaze).is_some();
        let see_invis = self.hero_has(Property::SeeInvis);
        let mut found = None;
        for &o in &m.inventory {
            let Some(x) = self.obj(o).cloned() else { continue };
            let k = self.cat.object(x.kind).id.clone();
            match k.as_str() {
                "POT_GAIN_LEVEL" if x.buc != Buc::Cursed || !m.is_shopkeeper() => found = Some(Misc::GainLevel(o)),
                "BULLWHIP"
                    if !m.peaceful
                        && self.w.hero.equipment.weapon.is_some()
                        && self.rng().rn2(5) == 0
                        && m.wielded == Some(o)
                        && m.pos.is_adjacent(self.w.hero.pos) =>
                {
                    found = Some(Misc::Bullwhip(o))
                }
                "WAN_MAKE_INVISIBLE" | "POT_INVISIBILITY"
                    if (k.starts_with("POT") || x.spe > 0) && !m.invisible && (!m.peaceful || see_invis) && (!gazer || m.cancelled) =>
                {
                    found = Some(Misc::Invisibility(o))
                }
                "WAN_SPEED_MONSTER" | "POT_SPEED" if (k.starts_with("POT") || x.spe > 0) && m.speed_mod != SpeedMod::Fast => {
                    found = Some(Misc::Speed(o))
                }
                "WAN_POLYMORPH" | "POT_POLYMORPH" if (k.starts_with("POT") || x.spe > 0) && d.difficulty < 6 => found = Some(Misc::Polymorph(o)),
                _ => {
                    let def = self.cat.object(x.kind);
                    if def.container && k != "BAG_OF_TRICKS" && found.is_none() && !x.contents.is_empty() && !x.locked && self.rng().rn2(5) == 0 {
                        found = Some(Misc::Bag(o));
                    }
                }
            }
        }
        found
    }

    /// `use_misc()`. Returns true if the monster used its move.
    fn use_misc(&mut self, id: MonsterId, what: Misc) -> bool {
        let item = match what {
            Misc::GainLevel(o) | Misc::Invisibility(o) | Misc::Speed(o) | Misc::Polymorph(o) | Misc::Bag(o) | Misc::Bullwhip(o) => Some(o),
            Misc::PolyTrap(_) => None,
        };
        if !self.muse_precheck(id, item) {
            return true;
        }
        let vismon = self.can_see_monster(id);
        let name = capitalize(&self.mon_nam(id));
        match what {
            Misc::GainLevel(o) => {
                self.mquaffmsg(id, o);
                if self.obj(o).is_some_and(|x| x.buc == Buc::Cursed) {
                    let up = self.w.dungeon.above(self.here());
                    self.use_up(o);
                    match up {
                        Some(dest) => {
                            if vismon {
                                self.msg(format!("{name} rises up, through the ceiling!"));
                            }
                            self.migrate_monster(id, dest);
                        }
                        None => {
                            if vismon {
                                self.msg(format!("{name} looks uneasy."));
                            }
                        }
                    }
                    return true;
                }
                if vismon {
                    self.msg(format!("{name} seems more experienced."));
                    self.learn_type(o);
                }
                self.use_up(o);
                self.monster_gains_level(id);
            }
            Misc::Invisibility(o) => {
                let wand = self.object_is_class(o, ObjectClass::Wand);
                if wand {
                    self.mzapwand(id, o, true);
                } else {
                    self.mquaffmsg(id, o);
                }
                let cursed = self.obj(o).is_some_and(|x| x.buc == Buc::Cursed);
                let before = self.mon_nam(id);
                if let Some(m) = self.mon_mut(id) {
                    m.invisible = true;
                }
                if vismon {
                    if self.can_see_monster(id) {
                        self.msg(format!("{}'s body takes on a strange transparency.", capitalize(&before)));
                    } else {
                        self.msg(format!("Suddenly you cannot see {before}."));
                    }
                    self.learn_type(o);
                }
                if !wand {
                    if cursed {
                        self.msg(format!("For some reason, {}'s presence is known to you.", before));
                        self.msg(format!("You feel aggravated at {before}."));
                    }
                    self.use_up(o);
                }
            }
            Misc::Speed(o) => {
                let wand = self.object_is_class(o, ObjectClass::Wand);
                if wand {
                    self.mzapwand(id, o, true);
                } else {
                    self.mquaffmsg(id, o);
                }
                self.monster_speeds_up(id, if vismon { Some(o) } else { None });
                if !wand {
                    self.use_up(o);
                }
            }
            Misc::Polymorph(o) => {
                let wand = self.object_is_class(o, ObjectClass::Wand);
                if wand {
                    self.mzapwand(id, o, true);
                } else {
                    self.mquaffmsg(id, o);
                    self.use_up(o);
                    if vismon {
                        self.msg(format!("{name} suddenly mutates!"));
                    }
                }
                self.monster_polymorphs(id);
                if vismon {
                    if let Some(x) = self.obj(o).map(|_| o) {
                        self.learn_type(x);
                    }
                }
            }
            Misc::PolyTrap(p) => {
                if vismon || self.can_see(p) {
                    if let Some(t) = self.lvl_mut().trap_at_mut(p) {
                        t.seen = true;
                    }
                    let verb = if self.mon_def(id).has(MonFlag::Fly) { "flies" } else { "jumps" };
                    self.msg(format!("{name} deliberately {verb} onto a polymorph trap!"));
                }
                self.move_monster(id, p);
                self.monster_polymorphs(id);
            }
            Misc::Bag(o) => self.monster_loots(id, o, vismon),
            Misc::Bullwhip(o) => {
                let _ = o;
                let Some(w) = self.w.hero.equipment.weapon else { return true };
                let the_weapon = format!("the {}", self.xname(w));
                if vismon {
                    self.msg(format!("{name} flicks a bullwhip towards your hand!"));
                }
                self.msg(format!("The bullwhip wraps around {the_weapon} you're wielding!"));
                let mut where_to = self.rng().rn2(4);
                if self.welded(w) {
                    self.msg("It is welded to your hand!");
                    where_to = 0;
                }
                if where_to == 0 {
                    self.msg("The whip slips free.");
                    return true;
                }
                if where_to == 3 && self.hates_silver(id) && self.otyp(w).is_some_and(|k| self.cat.object(k).material == nethack_content::Material::Silver) {
                    where_to = 2;
                }
                let mpos = self.mon(id).map_or(self.w.hero.pos, |m| m.pos);
                match where_to {
                    1 => {
                        self.msg(format!("{name} yanks {the_weapon} from your hand!"));
                        self.place_here(w, mpos);
                    }
                    2 => {
                        self.msg(format!("{name} yanks {the_weapon} to the {}!", self.surface(self.w.hero.pos)));
                        let hero = self.w.hero.pos;
                        self.place_here(w, hero);
                    }
                    _ => {
                        self.msg(format!("{name} snatches {the_weapon}!"));
                        self.give_monster_merged(w, id);
                    }
                }
            }
        }
        true
    }

    /// `mon_adjust_speed(mon, 1, obj)`.
    pub(crate) fn monster_speeds_up(&mut self, id: MonsterId, learn: Option<ObjectId>) {
        let Some(m) = self.mon(id) else { return };
        let new = match m.speed_mod {
            SpeedMod::Slow => SpeedMod::Normal,
            _ => SpeedMod::Fast,
        };
        let changed = new != m.speed_mod;
        if let Some(m) = self.mon_mut(id) {
            m.speed_mod = new;
        }
        if changed && self.can_see_monster(id) {
            self.msg(format!("{} is suddenly moving {}.", capitalize(&self.mon_nam(id)), if new == SpeedMod::Fast { "faster" } else { "normally" }));
            if let Some(o) = learn {
                self.learn_type(o);
            }
        }
    }

    /// `newcham()` to a random level-appropriate form.
    pub(crate) fn monster_polymorphs(&mut self, id: MonsterId) {
        let in_hell = self.w.dungeon.info(self.here().dungeon).is_some_and(|d| d.hellish);
        let Some(kind) = self.random_monster_kind(in_hell) else { return };
        let seen = self.can_see_monster(id);
        let old = self.mon_nam(id);
        self.change_species(id, kind);
        if seen {
            let new = self.cat.monster(kind).name.clone();
            self.msg(format!("{} turns into {}!", capitalize(&old), an(&new)));
        }
        if let Some(m) = self.mon_mut(id) {
            m.weapon_check = crate::monitems::WeaponCheck::NeedWeapon;
            m.check_gear = true;
        }
    }

    /// `grow_up()` from a potion of gain level: always a level, maybe a
    /// bigger form.
    pub(crate) fn monster_gains_level(&mut self, id: MonsterId) {
        let Some(m) = self.mon(id).cloned() else { return };
        let def = self.cat.monster(m.kind).clone();
        let limit = (3 * def.level / 2).clamp(5, 49);
        let inc = self.rng().rnd(8);
        if let Some(mm) = self.mon_mut(id) {
            mm.mlevel = (mm.mlevel + 1).min(limit.max(mm.mlevel));
            mm.hpmax += inc;
            mm.hp += inc;
        }
        let new_level = self.mon(id).map_or(0, |mm| mm.mlevel);
        if let Some(big) = self.bigger_form(m.kind) {
            if new_level >= self.cat.monster(big).level && !self.w.genocided.contains(&big) {
                let seen = self.can_see_monster(id);
                let old = self.y_monnam(id);
                if let Some(mm) = self.mon_mut(id) {
                    mm.kind = big;
                }
                if seen {
                    let new_name = self.cat.monster(big).name.clone();
                    self.msg(format!("{} grows up into {}.", capitalize(&old), an(&new_name)));
                }
            }
        }
    }

    /// `mloot_container()`.
    fn monster_loots(&mut self, id: MonsterId, bag: ObjectId, vismon: bool) {
        let count = match self.rng().rn2(10) {
            4..=6 => 2,
            7 | 8 => 3,
            9 => 4,
            _ => 1,
        };
        let bag_name = an(&self.xname(bag));
        let near = self.mon(id).is_some_and(|m| m.pos.dist2(self.w.hero.pos) <= 2);
        for i in 0..count {
            let contents = self.obj(bag).map(|x| x.contents.clone()).unwrap_or_default();
            if contents.is_empty() || self.rng().rn2(contents.len() as i32 + 1) == 0 {
                break;
            }
            let pick = contents[self.rng().rn2(contents.len() as i32) as usize];
            self.detach_object(pick);
            if self.can_carry(id, pick) > 0 {
                if vismon {
                    let name = capitalize(&self.mon_nam(id));
                    if !near {
                        self.msg(format!("{name} rummages through {bag_name}."));
                    } else if i == 0 {
                        self.msg(format!("{name} removes {} from {bag_name}.", self.doname(pick)));
                    } else {
                        self.msg(format!("{} removes {}.", capitalize(self.pronoun(id)), self.doname(pick)));
                    }
                }
                self.give_monster_merged(pick, id);
            } else {
                self.put_in_container(pick, bag);
                break;
            }
        }
    }

    /// A monster's item use for its turn (`dochug()`): defensive first, else
    /// something to make it stronger. Returns true if it used its move.
    pub(crate) fn monster_uses_items(&mut self, id: MonsterId) -> bool {
        if let Some(d) = self.find_defensive(id, false) {
            return self.use_defensive(id, d);
        }
        if let Some(m) = self.find_misc(id) {
            return self.use_misc(id, m);
        }
        false
    }

    /// Cornered with nowhere to step (`m_move()` with no positions).
    pub(crate) fn monster_escapes_if_cornered(&mut self, id: MonsterId) -> bool {
        match self.find_defensive(id, true) {
            Some(d) => self.use_defensive(id, d),
            None => false,
        }
    }

    /// The item part of `mattacku()`: use an attack item instead of
    /// fighting. Returns true if it used its move.
    pub(crate) fn monster_attacks_with_item(&mut self, id: MonsterId) -> bool {
        match self.find_offensive(id) {
            Some(o) => self.use_offensive(id, o),
            None => false,
        }
    }

    /// Life-saving for monsters (`lifesaved_monster()`). Returns true if the
    /// amulet saved it.
    pub(crate) fn monster_life_saved(&mut self, id: MonsterId) -> bool {
        let Some(amulet) = self.mon(id).and_then(|m| m.worn.iter().copied().find(|o| self.is_kind(*o, "AMULET_OF_LIFE_SAVING"))) else {
            return false;
        };
        let nonliving = self.mon(id).is_some_and(|m| {
            let d = self.cat.monster(m.kind);
            d.has(MonFlag::Undead) || d.class == MonsterClass::Golem || d.class == MonsterClass::Vortex
        });
        if nonliving {
            return false;
        }
        if self.can_see_monster(id) {
            let name = self.mon_nam(id);
            self.msg(format!("But wait...  {}'s medallion begins to glow!", capitalize(&name)));
            self.msg(format!("{} looks much better!", capitalize(&name)));
            self.msg("The medallion crumbles to dust!");
            self.learn_type(amulet);
        }
        self.destroy_object(amulet);
        if let Some(m) = self.mon_mut(id) {
            m.frozen = 0;
            if m.hpmax <= 0 {
                m.hpmax = 10;
            }
            m.hp = m.hpmax;
        }
        true
    }

    /// `potionhit()` on the hero from a thrown potion, with its vapors.
    pub(crate) fn potion_hits_hero(&mut self, potion: ObjectId, thrower: MonsterId) {
        let name = self.xname(potion);
        let k = self.kind_id(potion);
        let buc = self.obj(potion).map_or(Buc::Uncursed, |x| x.buc);
        self.msg(format!("The {name} crashes on your head and breaks into shards."));
        let killer = self.killer_name(thrower);
        let d = self.rng().rnd(2);
        self.hurt_hero(d, &format!("thrown potion from {killer}"));
        if self.is_over() {
            self.destroy_object(potion);
            return;
        }
        if k == "POT_ACID" {
            if self.hero_has(Property::AcidRes) {
                self.monsters_see_resist(seen::ACID, true);
            } else {
                self.monsters_see_resist(seen::ACID, false);
                self.msg(format!("This burns{}!", match buc {
                    Buc::Blessed => " a little",
                    Buc::Cursed => " a lot",
                    Buc::Uncursed => "",
                }));
                let dmg = self.rng().d(if buc == Buc::Cursed { 2 } else { 1 }, if buc == Buc::Blessed { 5 } else { 10 });
                self.hurt_hero(dmg, "potion of acid");
            }
        }
        self.potion_vapors(&k);
        self.destroy_object(potion);
    }

    /// `potionbreathe()` for the potions monsters throw.
    pub(crate) fn potion_vapors(&mut self, kind: &str) {
        match kind {
            "POT_SLEEPING" => {
                if self.hero_has(Property::FreeAction) || self.hero_has(Property::SleepRes) {
                    self.msg("You yawn.");
                    self.monsters_see_resist(seen::SLEEP, true);
                } else {
                    self.msg("You feel rather tired.");
                    let t = self.rng().rnd(5);
                    self.make_helpless(t, "You wake up.");
                }
            }
            "POT_PARALYSIS" => {
                if self.hero_has(Property::FreeAction) {
                    self.msg("You stiffen momentarily.");
                } else {
                    self.msg("Something seems to be holding you.");
                    let t = self.rng().rnd(5);
                    self.make_helpless(t, "You can move again.");
                }
            }
            "POT_BLINDNESS" => {
                if !self.blind() {
                    self.msg("It suddenly gets dark.");
                }
                let t = self.rng().rnd(5);
                self.w.hero.props.add_timeout(Property::Blinded, t);
            }
            "POT_CONFUSION" | "POT_BOOZE" => {
                if !self.hero_has(Property::Confusion) {
                    self.msg("You feel somewhat dizzy.");
                }
                let t = self.rng().rnd(5);
                self.w.hero.props.add_timeout(Property::Confusion, t);
            }
            _ => {}
        }
    }

    /// `potionhit()` on a monster.
    pub(crate) fn potion_hits_monster(&mut self, potion: ObjectId, victim: MonsterId, by: Killer) {
        let k = self.kind_id(potion);
        let buc = self.obj(potion).map_or(Buc::Uncursed, |x| x.buc);
        let seen = self.can_see_monster(victim);
        let name = self.mon_nam(victim);
        if seen {
            self.msg(format!("The {} crashes on {name}'s head and breaks into shards.", self.xname(potion)));
        }
        self.destroy_object(potion);
        let def = self.cat.monster(self.mon(victim).expect("victim").kind).clone();
        match k.as_str() {
            "POT_SLEEPING" if !def.resists(Resist::Sleep) => {
                let t = self.rng().rnd(12);
                if let Some(m) = self.mon_mut(victim) {
                    m.frozen = m.frozen.max(t);
                }
                if seen {
                    self.msg(format!("{} falls asleep.", capitalize(&name)));
                }
            }
            "POT_PARALYSIS" => {
                let t = self.rng().rnd(25);
                if let Some(m) = self.mon_mut(victim) {
                    m.frozen = m.frozen.max(t);
                }
            }
            "POT_BLINDNESS" => {
                let t = 64 + self.rng().rn2(32);
                if let Some(m) = self.mon_mut(victim) {
                    m.blinded = m.blinded.max(t);
                }
            }
            "POT_CONFUSION" | "POT_BOOZE" => {
                if let Some(m) = self.mon_mut(victim) {
                    m.confused = true;
                }
            }
            "POT_ACID" if !def.resists(Resist::Acid) => {
                if seen {
                    self.msg(format!("{} shrieks in pain!", capitalize(&name)));
                }
                let dmg = self.rng().d(if buc == Buc::Cursed { 2 } else { 1 }, if buc == Buc::Blessed { 5 } else { 10 });
                self.damage_monster(victim, dmg, by);
                return;
            }
            _ => {}
        }
        let d = self.rng().rnd(2);
        self.damage_monster(victim, d, by);
    }

    /// `resists_magm()` for a monster: magic resistance from its species or
    /// what it wears.
    pub(crate) fn monster_resists_magic(&self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id) else { return false };
        let d = self.cat.monster(m.kind);
        if d.id == "BABY_GRAY_DRAGON" || d.attacks.iter().any(|a| matches!(a.ad, nethack_content::DamageType::MagicMissile | nethack_content::DamageType::RandomBreath)) {
            return true;
        }
        m.worn.iter().any(|o| {
            ["CLOAK_OF_MAGIC_RESISTANCE", "GRAY_DRAGON_SCALES", "GRAY_DRAGON_SCALE_MAIL"].iter().any(|k| self.is_kind(*o, k))
        }) || m.wielded.and_then(|w| self.obj(w)).and_then(|x| x.artifact).is_some_and(|a| self.cat.artifact(a).id == "MAGICBANE")
    }
}
