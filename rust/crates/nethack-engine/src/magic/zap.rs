//! Zapping wands, and the beams and rays wands and spells share
//! (`src/zap.c`, `src/dig.c` `zap_dig()`).

use nethack_content::{MonFlag, ObjectClass, Property, Resist, ZapStyle};

use crate::action::Arrival;
use crate::combat::Killer;
use crate::command::{EndKind, Prompt, PromptKind};
use crate::entity::{Buc, SpeedMod};
use crate::event::{GameEvent, RayKind};
use crate::game::{Act, Game};
use crate::geom::{Aim, Dir, Pos};
use crate::ids::{MonsterId, ObjectId};
use crate::naming::capitalize;
use crate::world::{DoorState, Drawbridge, Terrain};

/// Who is behind a beam: wands hit as hard as a level-6 caster; spells
/// scale with the hero's level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Wand,
    Spell,
}

/// `WAN_FIRE` and `SPE_FIREBALL` both become `FIRE`.
pub(crate) fn effect_name(id: &str) -> &str {
    let base = id.strip_prefix("WAN_").or_else(|| id.strip_prefix("SPE_")).unwrap_or(id);
    match base {
        "FORCE_BOLT" => "STRIKING",
        "FIREBALL" => "FIRE",
        "CONE_OF_COLD" => "COLD",
        "FINGER_OF_DEATH" => "DEATH",
        "CHAIN_LIGHTNING" => "LIGHTNING",
        "DIG" => "DIGGING",
        "KNOCK" => "OPENING",
        "WIZARD_LOCK" => "LOCKING",
        "TURN_UNDEAD" => "UNDEAD_TURNING",
        "TELEPORT_AWAY" => "TELEPORTATION",
        "DETECT_UNSEEN" => "SECRET_DOOR_DETECTION",
        other => other,
    }
}

fn ray_kind(effect: &str) -> Option<RayKind> {
    Some(match effect {
        "MAGIC_MISSILE" => RayKind::MagicMissile,
        "FIRE" => RayKind::Fire,
        "COLD" => RayKind::Cold,
        "SLEEP" => RayKind::Sleep,
        "DEATH" => RayKind::Death,
        "LIGHTNING" => RayKind::Lightning,
        _ => return None,
    })
}

pub(crate) fn ray_name(kind: RayKind, source: Source) -> &'static str {
    match (kind, source) {
        (RayKind::MagicMissile, _) => "magic missile",
        (RayKind::Fire, Source::Spell) => "fireball",
        (RayKind::Fire, Source::Wand) => "bolt of fire",
        (RayKind::Cold, Source::Spell) => "cone of cold",
        (RayKind::Cold, Source::Wand) => "bolt of cold",
        (RayKind::Sleep, _) => "sleep ray",
        (RayKind::Death, Source::Spell) => "finger of death",
        (RayKind::Death, Source::Wand) => "death ray",
        (RayKind::Lightning, _) => "bolt of lightning",
        _ => "blast",
    }
}

/// `zap_hit()`: does a ray connect with armor class `ac`?
fn zap_hit(ac: i32, rng: &mut crate::rng::Rng) -> bool {
    let ac = if ac >= 0 { ac } else { -rng.rnd(-ac) };
    let chance = rng.rn2(20);
    if chance == 0 {
        return rng.rnd(10) < ac;
    }
    3 - chance < ac
}

impl Game {
    /// `dozap()`.
    pub(crate) fn zap(&mut self, item: Option<ObjectId>, aim: Option<Aim>, text: Option<String>) -> Act {
        let Some(id) = item else {
            return self.ask_item("What do you want to zap?", "zap", |g, id| g.object_is_class(id, ObjectClass::Wand));
        };
        if !self.carried(id) {
            return Act::Free;
        }
        let Some(def) = self.otyp(id).map(|k| self.cat.object(k).clone()) else { return Act::Free };
        if def.class != ObjectClass::Wand {
            self.msg("That is a silly thing to zap.");
            return Act::Free;
        }
        let effect = effect_name(&def.id).to_string();
        let directional = def.zap_style() != Some(ZapStyle::NoDirection);
        if directional && aim.is_none() {
            return Act::Ask(Prompt { text: "In what direction?".into(), kind: PromptKind::Direction { vertical: true } });
        }
        let spe = self.obj(id).map_or(0, |o| o.spe);
        let _ = text;
        self.usage_fee(id, false);
        if !self.use_charge(id) {
            self.msg("Nothing happens.");
            return Act::Took;
        }
        if self.obj(id).is_some_and(|o| o.buc == Buc::Cursed) && self.rng().rn2(100) == 0 {
            self.wand_explodes(id, spe);
            return Act::Took;
        }
        let obvious = if effect == "WISHING" {
            if self.luck() + self.rng().rn2(5) < 0 {
                self.msg("Unfortunately, nothing happens.");
            } else {
                self.request_wish();
            }
            true
        } else if directional {
            self.beam(&effect, aim.unwrap_or(Aim::Myself), Source::Wand)
        } else {
            self.no_direction_effect(&effect)
        };
        if obvious {
            self.learn_type(id);
        }
        if self.obj(id).is_some_and(|o| o.spe < 0) {
            self.msg(format!("{} turns to dust.", capitalize(&self.your_obj(id))));
            self.destroy_object(id);
        }
        Act::Took
    }

    /// `wand_explode()` for a cursed wand's backfire; `spe` is its charge
    /// count before the zap.
    pub(crate) fn wand_explodes(&mut self, id: ObjectId, spe: i32) {
        self.msg("The wand suddenly explodes!");
        let d = self.rng().d(spe.max(0) + 2, 6);
        self.destroy_object(id);
        self.hurt_hero(d, "exploding wand");
    }

    /// `zappable()`: spend a charge, maybe wresting the last one.
    pub(crate) fn use_charge(&mut self, id: ObjectId) -> bool {
        let spe = self.obj(id).map_or(-1, |o| o.spe);
        if spe < 0 || (spe == 0 && self.rng().rn2(121) != 0) {
            return false;
        }
        if spe == 0 {
            self.msg("You wrest one last charge from the worn-out wand.");
        }
        if let Some(o) = self.obj_mut(id) {
            o.spe -= 1;
        }
        true
    }

    /// `zapnodir()`.
    pub(crate) fn no_direction_effect(&mut self, effect: &str) -> bool {
        match effect {
            "LIGHT" => {
                self.msg("A lit field surrounds you!");
                self.light_area(true);
            }
            "SECRET_DOOR_DETECTION" => return self.reveal_hidden(8),
            "STASIS" => {
                // No message: indistinguishable from other silent wands.
                let until = self.w.turn + self.rng().rn1(21, 10) as u64;
                let flags = &mut self.lvl_mut().flags;
                flags.stasis_until = flags.stasis_until.max(until);
                return false;
            }
            "CREATE_MONSTER" => {
                let n = if self.rng().rn2(23) == 0 { self.rng().rn1(7, 2) } else { 1 };
                let hero = self.w.hero.pos;
                for _ in 0..n {
                    self.create_monster_near(hero);
                }
            }
            "ENLIGHTENMENT" => {
                self.msg("You feel self-knowledgeable...");
                self.enlightenment();
            }
            _ => return false,
        }
        true
    }

    /// A directional wand or spell (`weffects()`). Returns whether the
    /// effect was obvious.
    pub(crate) fn beam(&mut self, effect: &str, aim: Aim, source: Source) -> bool {
        match aim {
            Aim::Myself => self.zap_self(effect, source),
            Aim::Up | Aim::Down => self.zap_vertical(effect, aim == Aim::Up),
            Aim::Dir(d) => {
                if effect == "DIGGING" {
                    self.dig_beam(d)
                } else if let Some(kind) = ray_kind(effect) {
                    self.ray(kind, d, source);
                    true
                } else {
                    self.immediate_beam(effect, d, source)
                }
            }
        }
    }

    /// `bhit()`: travel until the first monster or obstacle.
    fn immediate_beam(&mut self, effect: &str, dir: Dir, source: Source) -> bool {
        let range = self.rng().rn1(7, 7);
        let mut p = self.w.hero.pos;
        let mut obvious = false;
        for _ in 0..range {
            p = p.step(dir);
            if !p.is_ok() {
                break;
            }
            if let Some(d) = self.lvl().drawbridge_at(p) {
                let portcullis = self.lvl().terrain(p) == Terrain::DrawbridgeWall;
                obvious |= self.beam_hits_drawbridge(effect, d, p);
                if portcullis {
                    break;
                }
            }
            if let Some(m) = self.monster_at(p) {
                obvious |= self.beam_hits_monster(effect, m, source);
                if effect == "POLYMORPH" && self.polymorph_pile(p) {
                    obvious |= self.can_see(p);
                }
                break;
            }
            if effect == "POLYMORPH" && self.polymorph_pile(p) {
                obvious |= self.can_see(p);
            }
            if effect == "OPENING" {
                obvious |= self.boxlock_at(p, true);
            }
            if effect == "LOCKING" {
                obvious |= self.boxlock_at(p, false);
            }
            if effect == "UNDEAD_TURNING" && self.revive_corpses_at(p) {
                obvious = true;
            }
            let t = self.lvl().terrain(p);
            if let Terrain::Door(state) = t {
                if let Some(done) = self.beam_hits_door(effect, p, state) {
                    obvious |= done;
                    if state.blocks() {
                        break;
                    }
                }
            }
            if !t.is_clear() {
                break;
            }
        }
        obvious
    }

    /// `bhit()` reaching a drawbridge: opening lowers it when the beam
    /// meets the raised bridge, locking raises it, and force knocks it
    /// down unless the beam is only over the moat.
    fn beam_hits_drawbridge(&mut self, effect: &str, d: Drawbridge, p: Pos) -> bool {
        let seen = self.can_see(d.span) || self.can_see(d.wall);
        let lowered = self.lvl().terrain(d.span) == Terrain::Drawbridge;
        match effect {
            "OPENING" if p == d.wall && !lowered => {
                self.open_drawbridge(d);
                seen
            }
            "LOCKING" if lowered => {
                self.close_drawbridge(d);
                seen
            }
            "STRIKING" if lowered || p == d.wall => {
                self.destroy_drawbridge(d);
                true
            }
            _ => false,
        }
    }

    /// `doorlock()` for opening, locking, and striking beams.
    fn beam_hits_door(&mut self, effect: &str, p: Pos, state: DoorState) -> Option<bool> {
        let seen = self.can_see(p);
        let (new, text) = match (effect, state) {
            ("OPENING", DoorState::Locked) => (DoorState::Closed, "The door unlocks!"),
            ("LOCKING", DoorState::Open | DoorState::Closed) if self.lvl().objects_at(p).is_empty() && self.monster_at(p).is_none() => {
                (DoorState::Locked, if state == DoorState::Open { "The door swings shut, and locks!" } else { "The door locks!" })
            }
            ("LOCKING", DoorState::NoDoor | DoorState::Broken) => return None,
            ("STRIKING", DoorState::Closed | DoorState::Locked) => (DoorState::Broken, "The door crashes open!"),
            _ => return None,
        };
        let t = Terrain::Door(new);
        self.lvl_mut().set_terrain(p, t);
        self.event(GameEvent::TerrainChanged { pos: p, terrain: t });
        if seen {
            self.msg(text);
        }
        if effect == "STRIKING" {
            self.shop_damage(p, Terrain::Door(state), crate::shopdmg::SHOP_DOOR_COST);
            self.pay_for_damage("destroy", false);
        }
        Some(seen)
    }

    /// `bhitm()`.
    pub(crate) fn beam_hits_monster(&mut self, effect: &str, id: MonsterId, source: Source) -> bool {
        let Some(m) = self.mon(id).cloned() else { return false };
        let def = self.cat.monster(m.kind).clone();
        let seen = self.can_see_monster(id);
        let name = self.mon_nam(id);
        let level = if source == Source::Wand { 6 } else { self.w.hero.xlevel };
        let what = if source == Source::Wand { "wand" } else { "spell" };
        self.wakeup(id);
        match effect {
            "STRIKING" => {
                if self.rng().rnd(20) < 10 + self.monster_ac(id) {
                    let mut dmg = self.rng().d(2, 12);
                    if self.monster_resists(id, level) {
                        dmg /= 2;
                    }
                    self.msg(format!("The {what} hits {name}!"));
                    self.damage_monster(id, dmg.max(1), Killer::Hero);
                } else {
                    self.msg(format!("The {what} misses {name}."));
                }
                return true;
            }
            "SLOW_MONSTER" if !self.monster_resists(id, level) => {
                if let Some(mm) = self.mon_mut(id) {
                    mm.speed_mod = if mm.speed_mod == SpeedMod::Fast { SpeedMod::Normal } else { SpeedMod::Slow };
                }
                if seen {
                    self.msg(format!("{} seems to be moving slower.", capitalize(&name)));
                }
            }
            "SPEED_MONSTER" if !self.monster_resists(id, level) => {
                if let Some(mm) = self.mon_mut(id) {
                    mm.speed_mod = if mm.speed_mod == SpeedMod::Slow { SpeedMod::Normal } else { SpeedMod::Fast };
                }
                if seen {
                    self.msg(format!("{} is suddenly moving faster.", capitalize(&name)));
                }
            }
            "MAKE_INVISIBLE" => {
                if let Some(mm) = self.mon_mut(id) {
                    mm.invisible = true;
                }
            }
            "UNDEAD_TURNING" if !def.has(MonFlag::Undead) => {
                return self.unturn_dead(Some(id), true) > 0 && seen;
            }
            "UNDEAD_TURNING" => {
                self.unturn_dead(Some(id), true);
                let t = self.rng().rnd(10) + 10;
                if let Some(mm) = self.mon_mut(id) {
                    mm.flee = mm.flee.max(t);
                }
                if source == Source::Spell {
                    let dice = self.w.hero.xlevel / 2 + 1;
                    let d = self.rng().d(dice, 8);
                    self.damage_monster(id, d, Killer::Hero);
                }
                if seen {
                    self.msg(format!("{} flees in terror!", capitalize(&name)));
                }
            }
            "POLYMORPH" if !self.monster_resists(id, level) && !def.has(MonFlag::NoPoly) => {
                if self.rng().rn2(25) == 0 {
                    if seen {
                        self.msg(format!("{} shudders!", capitalize(&name)));
                    }
                    self.damage_monster(id, m.hp + 1, Killer::Hero);
                    return seen;
                }
                if let Some(kind) = self.random_monster_kind(false) {
                    // `newcham()` is silent when the species does not change.
                    if kind != m.kind {
                        let old = if seen { self.y_monnam(id) } else { name.clone() };
                        self.change_species(id, kind);
                        if seen {
                            let new_name = crate::naming::an(&self.cat.monster(kind).name);
                            self.msg(format!("{} turns into {new_name}!", capitalize(&old)));
                        }
                    }
                }
            }
            "CANCELLATION" if !self.monster_resists(id, level) => {
                if let Some(mm) = self.mon_mut(id) {
                    mm.cancelled = true;
                }
            }
            "TELEPORTATION" => {
                if self.teleport_blocked() {
                    return false;
                }
                self.teleport_monster(id);
                return seen;
            }
            "PROBING" => {
                let hp = self.mon(id).map_or(0, |mm| mm.hp);
                self.msg(format!("{} has {hp} of {} hit points.", capitalize(&name), m.hpmax));
                let items: Vec<String> = m.inventory.iter().map(|o| self.doname(*o)).collect();
                if items.is_empty() {
                    self.msg(format!("{} is not carrying anything.", capitalize(&name)));
                } else {
                    self.msg(format!("{} is carrying {}.", capitalize(&name), items.join(", ")));
                }
                return true;
            }
            "HEALING" | "EXTRA_HEALING" => {
                let d = if effect == "HEALING" { self.rng().d(6, 4) } else { self.rng().d(6, 8) };
                if let Some(mm) = self.mon_mut(id) {
                    mm.hp = (mm.hp + d).min(mm.hpmax);
                }
                if seen {
                    self.msg(format!("{} looks better.", capitalize(&name)));
                }
            }
            "DRAIN_LIFE" if !self.monster_resists(id, level) => {
                let d = self.rng().d(2, 6);
                if let Some(mm) = self.mon_mut(id) {
                    mm.mlevel = (mm.mlevel - 1).max(0);
                    mm.hpmax = (mm.hpmax - d).max(1);
                }
                if seen {
                    self.msg(format!("{} suddenly seems weaker!", capitalize(&name)));
                }
                self.damage_monster(id, d, Killer::Hero);
            }
            _ => return false,
        }
        seen
    }

    /// Zapping yourself (`zapyourself()`).
    pub(crate) fn zap_self(&mut self, effect: &str, source: Source) -> bool {
        let dice = if source == Source::Wand { 12 } else { self.w.hero.xlevel / 2 + 1 };
        let killer = format!("zapping {}self", if self.hero_gender() == crate::hero::Gender::Female { "her" } else { "him" });
        match effect {
            "STRIKING" => {
                if self.hero_has(Property::Antimagic) {
                    self.msg("Boing!");
                } else {
                    self.msg("You bash yourself!");
                    let d = self.rng().d(2, 12);
                    self.hurt_hero(d, &killer);
                }
            }
            "FIRE" => {
                if self.hero_has(Property::FireRes) {
                    self.msg("You feel rather warm.");
                } else {
                    self.msg("You've set yourself afire!");
                    let d = self.rng().d(dice, 6);
                    self.hurt_hero(d, &killer);
                }
            }
            "COLD" => {
                if self.hero_has(Property::ColdRes) {
                    self.msg("You feel a little chill.");
                } else {
                    self.msg("You imitate a popsicle!");
                    let d = self.rng().d(dice, 6);
                    self.hurt_hero(d, &killer);
                }
            }
            "LIGHTNING" => {
                if self.hero_has(Property::ShockRes) {
                    self.msg("You get zapped!");
                } else {
                    self.msg("You shock yourself!");
                    let d = self.rng().d(dice, 6);
                    self.hurt_hero(d, &killer);
                }
                let t = self.rng().rnd(100);
                self.w.hero.props.add_timeout(Property::Blinded, t);
            }
            "SLEEP" => {
                if self.hero_has(Property::SleepRes) {
                    self.msg("You don't feel sleepy!");
                } else {
                    self.msg("The sleep ray hits you!");
                    let t = self.rng().rnd(50);
                    self.make_helpless(t, "You wake up.");
                }
            }
            "MAGIC_MISSILE" => {
                if self.hero_has(Property::Antimagic) {
                    self.msg("The missiles bounce!");
                } else {
                    self.msg("Idiot!  You've shot yourself!");
                    let d = self.rng().d(4, 6);
                    self.hurt_hero(d, &killer);
                }
            }
            "DEATH" => {
                let form_nonliving = self.w.hero.polymorph.as_ref().is_some_and(|f| {
                    let d = self.cat.monster(f.kind);
                    d.has(MonFlag::Undead) || d.has(MonFlag::Demon)
                });
                if form_nonliving {
                    self.msg("You seem no deader than before.");
                } else {
                    self.msg("You irradiate yourself with pure energy!");
                    self.msg("You die.");
                    self.hero_dies(&format!("killed by {killer}"), EndKind::Died);
                }
            }
            "DIGGING" => return self.zap_vertical(effect, false),
            "SPEED_MONSTER" | "HASTE_SELF" => {
                if !self.w.hero.props.intrinsic.contains(&Property::Fast) {
                    self.msg("You speed up.");
                    self.w.hero.props.intrinsic.insert(Property::Fast);
                } else {
                    self.msg("Your legs get new energy.");
                }
            }
            "SLOW_MONSTER" => {
                if self.w.hero.props.intrinsic.remove(&Property::Fast) {
                    self.msg("You slow down.");
                } else {
                    return false;
                }
            }
            "MAKE_INVISIBLE" => {
                self.msg("Gee!  All of a sudden, you can't see yourself.");
                self.w.hero.props.intrinsic.insert(Property::Invis);
            }
            "TELEPORTATION" => {
                self.teleport_hero();
            }
            "CANCELLATION" => {
                self.msg("You are covered in sparkling lights!");
            }
            "PROBING" => {
                for o in self.w.hero.inventory.clone() {
                    if let Some(x) = self.obj_mut(o) {
                        x.buc_known = true;
                    }
                }
                let (hp, max) = self.w.hero.current_hp();
                self.msg(format!("You have {hp} of {max} hit points.  You probe your possessions."));
            }
            "HEALING" => {
                self.msg("You feel better.");
                let d = self.rng().d(6, 4);
                self.heal_hero(d, 0, false, false);
            }
            "EXTRA_HEALING" => {
                self.msg("You feel much better.");
                let d = self.rng().d(6, 8);
                self.heal_hero(d, 0, false, false);
            }
            "DRAIN_LIFE" => self.lose_level(Some("life drainage")),
            "UNDEAD_TURNING" => self.unturn_you(true),
            "POLYMORPH" => self.polyself(),
            _ => return false,
        }
        true
    }

    /// Zapping up or down.
    fn zap_vertical(&mut self, effect: &str, up: bool) -> bool {
        match (effect, up) {
            ("DIGGING", false) if self.lvl().terrain(self.w.hero.pos) == Terrain::Grave => {
                let pos = self.w.hero.pos;
                self.lvl_mut().add_trap(crate::world::TrapKind::Pit, pos);
                if let Some(t) = self.lvl_mut().trap_at_mut(pos) {
                    t.seen = true;
                }
                self.msg("You dig a pit in the floor.");
                self.dig_up_grave(pos);
                self.unearth_objects(pos);
                true
            }
            ("DIGGING", false) => {
                let here = self.here();
                let below = self.w.dungeon.below(here);
                match below {
                    Some(dest) if !self.lvl().flags.hard_floor && !self.lvl().terrain(self.w.hero.pos).is_door() => {
                        self.msg("You dig a hole through the floor.");
                        self.msg("You fall through...");
                        self.change_level(dest, Arrival::Falling);
                    }
                    _ => self.msg("The floor here is too hard to dig in."),
                }
                true
            }
            ("DIGGING", true) => {
                self.msg("You loosen a rock from the ceiling.");
                self.msg("It falls on your head!");
                let helmet = self.w.hero.equipment.helm.is_some_and(|h| self.obj(h).is_some_and(|o| self.cat.object(o.kind).material.is_metallic()));
                let d = if helmet { 2 } else { self.rng().rnd(6) };
                if helmet {
                    self.msg("Fortunately, you are wearing a hard hat.");
                }
                let rock = self.kind_of("ROCK");
                let o = self.make_object(rock, false);
                let pos = self.w.hero.pos;
                self.place_here(o, pos);
                self.hurt_hero(d, "falling rock");
                true
            }
            ("POLYMORPH", false) => {
                let here = self.w.hero.pos;
                self.polymorph_pile(here) && !self.blind()
            }
            ("OPENING", _) => self.boxlock_at(self.w.hero.pos, true),
            ("LOCKING", _) => self.boxlock_at(self.w.hero.pos, false),
            (e, _) if ray_kind(e).is_some() => {
                self.msg(format!("The {} bounces!", ray_name(ray_kind(e).expect("ray"), Source::Wand)));
                true
            }
            _ => false,
        }
    }

    /// `boxlock()`: wand of opening/locking on a chest or large box.
    fn boxlock_at(&mut self, pos: Pos, opening: bool) -> bool {
        let mut did = false;
        for id in self.lvl().objects_at(pos).to_vec() {
            did |= self.boxlock(id, opening);
        }
        did
    }

    fn boxlock(&mut self, id: ObjectId, opening: bool) -> bool {
        let kind = self.kind_id(id);
        if !matches!(kind.as_str(), "CHEST" | "LARGE_BOX" | "ICE_BOX") {
            return false;
        }
        let Some(o) = self.obj_mut(id) else { return false };
        if opening {
            if o.locked {
                o.locked = false;
                self.msg("Klick!");
                true
            } else {
                false
            }
        } else if !o.locked {
            o.locked = true;
            self.msg("Klunk!");
            true
        } else {
            false
        }
    }

    /// `zap_dig()` sideways: tunnel through rock and walls.
    fn dig_beam(&mut self, dir: Dir) -> bool {
        let mut depth = self.rng().rn1(18, 8);
        let mut p = self.w.hero.pos;
        let maze = self.lvl().flags.maze_like;
        let mut dug = false;
        let (mut shop_hit, mut shop_door) = (false, false);
        while depth > 0 {
            depth -= 1;
            p = p.step(dir);
            if !p.is_ok() || p.x <= 1 || p.x >= crate::geom::COLNO - 1 || p.y <= 0 || p.y >= crate::geom::ROWNO - 1 {
                break;
            }
            if self.lvl().cells.get(p).is_some_and(|c| c.nondiggable) {
                if self.lvl().terrain(p).is_solid() {
                    if self.can_see(p) {
                        self.msg("The wall glows then fades.");
                    }
                    break;
                }
                continue;
            }
            let was = self.lvl().terrain(p);
            let new = match was {
                Terrain::Stone | Terrain::SecretCorridor => Some(Terrain::Corridor),
                Terrain::Wall(_) | Terrain::SecretDoor => {
                    depth -= 2;
                    if was.is_wall() {
                        let before = self.lvl().damage.len();
                        self.shop_damage(p, was, crate::shopdmg::SHOP_WALL_COST);
                        shop_hit |= self.lvl().damage.len() > before;
                    }
                    Some(if maze { Terrain::Room } else { Terrain::Door(DoorState::NoDoor) })
                }
                Terrain::Door(DoorState::Closed | DoorState::Locked) => {
                    depth -= 2;
                    if self.can_see(p) {
                        self.msg("The door is razed!");
                    }
                    let before = self.lvl().damage.len();
                    self.shop_damage(p, was, crate::shopdmg::SHOP_DOOR_COST);
                    shop_door |= self.lvl().damage.len() > before;
                    Some(Terrain::Door(DoorState::Broken))
                }
                _ => None,
            };
            if let Some(t) = new {
                dug = true;
                self.lvl_mut().set_terrain(p, t);
                self.event(GameEvent::TerrainChanged { pos: p, terrain: t });
            }
        }
        if dug {
            self.update_vision();
        }
        if shop_hit || shop_door {
            self.pay_for_damage(if shop_door { "destroy" } else { "dig into" }, false);
        }
        dug
    }

    /// A wand or spell ray from the hero.
    fn ray(&mut self, kind: RayKind, dir: Dir, source: Source) {
        let name = ray_name(kind, source);
        let dice = match source {
            Source::Wand if kind == RayKind::MagicMissile => 2,
            Source::Wand => 6,
            Source::Spell => self.w.hero.xlevel / 2 + 1,
        };
        let level = if source == Source::Wand { 6 } else { self.w.hero.xlevel };
        let hero = self.w.hero.pos;
        self.buzz(hero, kind, dir, dice, name, level, Killer::Hero);
    }

    /// `buzz()`: a ray from `start` that bounces off walls and hits what it
    /// crosses. `level` is the caster's level for resistance checks.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn buzz(&mut self, start: Pos, kind: RayKind, dir: Dir, dice: i32, name: &str, level: i32, by: Killer) {
        let (mut dx, mut dy) = dir.delta();
        let mut p = start;
        let mut range = self.rng().rn1(7, 7);
        let mut path = Vec::new();
        let mut bounced = false;
        let blocks = |g: &Game, q: Pos| !q.is_ok() || !g.lvl().terrain(q).is_clear();
        while range > 0 {
            range -= 1;
            let next = p.offset(dx, dy);
            if let Terrain::Door(s) = self.lvl().terrain(next) {
                if s.blocks() && matches!(kind, RayKind::Fire | RayKind::Cold | RayKind::Lightning) {
                    let text = match kind {
                        RayKind::Fire => "The door is consumed in flames!",
                        RayKind::Cold => "The door freezes and shatters!",
                        _ => "The door splinters!",
                    };
                    let t = Terrain::Door(DoorState::Broken);
                    self.lvl_mut().set_terrain(next, t);
                    self.event(GameEvent::TerrainChanged { pos: next, terrain: t });
                    if self.can_see(next) {
                        self.msg(text);
                    }
                    if by == Killer::Hero {
                        self.shop_damage(next, Terrain::Door(s), crate::shopdmg::SHOP_DOOR_COST);
                        let what = match kind {
                            RayKind::Fire => "burn away",
                            RayKind::Cold => "shatter",
                            _ => "destroy",
                        };
                        self.pay_for_damage(what, false);
                    }
                    path.push(next);
                    break;
                }
            }
            if blocks(self, next) {
                if !bounced && self.can_see(p) {
                    self.msg(format!("The {name} bounces!"));
                }
                bounced = true;
                if dx != 0 && dy != 0 {
                    let h_open = !blocks(self, p.offset(dx, 0));
                    let v_open = !blocks(self, p.offset(0, dy));
                    match (h_open, v_open) {
                        (true, false) => dy = -dy,
                        (false, true) => dx = -dx,
                        _ => {
                            dx = -dx;
                            dy = -dy;
                        }
                    }
                } else {
                    dx = -dx;
                    dy = -dy;
                }
                continue;
            }
            p = next;
            path.push(p);
            if let Some(m) = self.monster_at(p) {
                let ac = self.monster_ac(m);
                if zap_hit(ac, &mut self.w.rng) {
                    if let Some(what) = self.monster_reflects(m) {
                        if self.can_see_monster(m) {
                            self.msg(format!("But it reflects from {}'s {what}!", self.mon_nam(m)));
                        }
                        dx = -dx;
                        dy = -dy;
                        continue;
                    }
                    self.ray_hits_monster(kind, name, dice, m, level, by);
                    range -= 2;
                } else if self.can_see_monster(m) {
                    self.msg(format!("The {name} misses {}.", self.mon_nam(m)));
                }
            } else if p == self.w.hero.pos {
                let ac = self.hero_ac();
                if !self.buzz_force_miss && zap_hit(ac, &mut self.w.rng) {
                    if self.hero_has(Property::Reflecting) {
                        self.msg("But it reflects from you!");
                        self.monsters_see_resist(crate::entity::monster::seen::REFL, true);
                        dx = -dx;
                        dy = -dy;
                    } else {
                        self.monsters_see_resist(crate::entity::monster::seen::REFL, false);
                        self.ray_hits_hero(kind, name, dice);
                        if self.is_over() {
                            break;
                        }
                    }
                } else {
                    self.msg(format!("The {name} whizzes by you!"));
                }
            }
            if kind == RayKind::Cold && matches!(self.lvl().terrain(p), Terrain::Pool | Terrain::Moat) {
                self.lvl_mut().set_terrain(p, Terrain::Ice);
                self.event(GameEvent::TerrainChanged { pos: p, terrain: Terrain::Ice });
                if self.can_see(p) {
                    self.msg("The water freezes.");
                }
            }
        }
        self.event(GameEvent::Ray { kind, path });
    }

    /// `zhitm()`.
    fn ray_hits_monster(&mut self, kind: RayKind, name: &str, dice: i32, id: MonsterId, level: i32, by: Killer) {
        let Some(m) = self.mon(id).cloned() else { return };
        let def = self.cat.monster(m.kind).clone();
        let seen = self.can_see_monster(id);
        let mon_name = self.mon_nam(id);
        if seen {
            self.msg(format!("The {name} hits {mon_name}!"));
        }
        let resists = |r: Resist| def.resists(r);
        let mut dmg = match kind {
            RayKind::MagicMissile => self.rng().d(dice, 6),
            RayKind::Fire if resists(Resist::Fire) => 0,
            RayKind::Cold if resists(Resist::Cold) => 0,
            RayKind::Lightning if resists(Resist::Elec) => 0,
            RayKind::Fire | RayKind::Cold | RayKind::Lightning => self.rng().d(dice, 6),
            RayKind::Sleep => {
                if !resists(Resist::Sleep) {
                    let t = self.rng().d(dice, 25).min(127);
                    if let Some(mm) = self.mon_mut(id) {
                        mm.frozen = mm.frozen.max(t);
                    }
                }
                0
            }
            RayKind::Death => {
                if def.has(MonFlag::Undead) || def.has(MonFlag::Demon) || def.class == nethack_content::MonsterClass::Golem {
                    if seen {
                        self.msg(format!("{} seems unaffected.", capitalize(&mon_name)));
                    }
                    0
                } else {
                    m.hp + 1
                }
            }
            RayKind::Disintegration if resists(Resist::Disint) => 0,
            RayKind::Disintegration => m.hp + 1,
            RayKind::PoisonGas if resists(Resist::Poison) => 0,
            RayKind::Acid if resists(Resist::Acid) => 0,
            RayKind::PoisonGas | RayKind::Acid => self.rng().d(dice, 6),
            RayKind::Digging => 0,
        };
        if kind == RayKind::Lightning {
            let t = self.rng().rnd(50);
            if let Some(mm) = self.mon_mut(id) {
                mm.blinded = mm.blinded.max(t);
            }
        }
        if dmg > 0 && !matches!(kind, RayKind::Death | RayKind::Disintegration) && self.monster_resists(id, level) {
            dmg /= 2;
        }
        let el = match kind {
            RayKind::Fire => Some(crate::destroy::Element::Fire),
            RayKind::Cold => Some(crate::destroy::Element::Cold),
            RayKind::Lightning => Some(crate::destroy::Element::Elec),
            _ => None,
        };
        if let Some(el) = el {
            if self.rng().rn2(3) == 0 {
                let orig = self.rng().d(dice, 6);
                dmg += self.destroy_items(Some(id), el, orig);
            }
        }
        if dmg > 0 {
            self.damage_monster(id, dmg, by);
        } else {
            self.wake_monster(id);
        }
    }

    /// `zhitu()`.
    pub(crate) fn ray_hits_hero(&mut self, kind: RayKind, name: &str, dice: i32) {
        use crate::entity::monster::seen;
        let killer = crate::naming::an(name);
        let mut dmg = 0;
        let watched = match kind {
            RayKind::MagicMissile | RayKind::Death => Some((seen::MAGR, Property::Antimagic)),
            RayKind::Fire => Some((seen::FIRE, Property::FireRes)),
            RayKind::Cold => Some((seen::COLD, Property::ColdRes)),
            RayKind::Lightning => Some((seen::ELEC, Property::ShockRes)),
            RayKind::Sleep => Some((seen::SLEEP, Property::SleepRes)),
            RayKind::Acid => Some((seen::ACID, Property::AcidRes)),
            _ => None,
        };
        if let Some((bit, res)) = watched {
            let resisted = self.hero_has(res);
            self.monsters_see_resist(bit, resisted);
        }
        match kind {
            RayKind::MagicMissile => {
                if self.hero_has(Property::Antimagic) {
                    self.msg("The missiles bounce off!");
                } else {
                    self.msg(format!("The {name} hits you!"));
                    dmg = self.rng().d(dice, 6);
                }
            }
            RayKind::Fire | RayKind::Cold | RayKind::Lightning => {
                let (res, text, el) = match kind {
                    RayKind::Fire => (Property::FireRes, "You don't feel hot!", crate::destroy::Element::Fire),
                    RayKind::Cold => (Property::ColdRes, "You don't feel cold.", crate::destroy::Element::Cold),
                    _ => (Property::ShockRes, "You aren't affected.", crate::destroy::Element::Elec),
                };
                self.msg(format!("The {name} hits you!"));
                let orig = self.rng().d(dice, 6);
                if self.hero_has(res) {
                    self.msg(text);
                } else {
                    dmg = orig;
                }
                if self.rng().rn2(3) == 0 {
                    self.destroy_items(None, el, orig);
                }
                if kind == RayKind::Lightning {
                    let t = self.rng().d(dice, 50);
                    self.w.hero.props.add_timeout(Property::Blinded, t);
                }
            }
            RayKind::Sleep => {
                self.msg(format!("The {name} hits you!"));
                if self.hero_has(Property::SleepRes) {
                    self.msg("You don't feel sleepy.");
                } else {
                    let t = self.rng().d(dice, 25);
                    self.make_helpless(t, "You wake up.");
                }
            }
            RayKind::Death => {
                self.msg(format!("The {name} hits you!"));
                if self.hero_has(Property::Antimagic) {
                    self.msg("You aren't affected.");
                } else {
                    self.hero_dies(&format!("killed by {killer}"), EndKind::Died);
                }
            }
            RayKind::Disintegration => {
                self.msg(format!("The {name} hits you!"));
                if self.hero_has(Property::DisintRes) {
                    self.msg("You are not disintegrated.");
                } else {
                    // Vanilla destroys the shield, then the suit, before the hero.
                    let eq = self.w.hero.equipment.clone();
                    if let Some(s) = eq.shield.or(eq.cloak).or(eq.suit) {
                        self.msg(format!("{} turns to dust!", capitalize(&self.your_obj(s))));
                        self.destroy_object(s);
                    } else {
                        self.msg("You are disintegrated!");
                        self.hero_dies(&format!("killed by {killer}"), EndKind::Died);
                    }
                }
            }
            RayKind::PoisonGas => {
                self.msg(format!("The {name} hits you!"));
                if self.hero_has(Property::PoisonRes) {
                    self.msg("You aren't affected.");
                } else {
                    dmg = self.rng().d(dice, 6);
                }
            }
            RayKind::Acid => {
                self.msg(format!("The {name} hits you!"));
                if self.hero_has(Property::AcidRes) {
                    self.msg("You aren't affected.");
                } else {
                    dmg = self.rng().d(dice, 6);
                }
            }
            RayKind::Digging => {}
        }
        if self.hero_has(Property::HalfSpdam) {
            dmg = (dmg + 1) / 2;
        }
        self.hurt_hero(dmg, &killer);
    }
}
