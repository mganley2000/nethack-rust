//! Stethoscopes, cameras, breaking wands (`src/apply.c`), and writing with
//! a magic marker (`src/write.c`).

use nethack_content::{MonFlag, MonsterClass, ObjectClass, Property, Size};

use crate::asks::PendingEffect;
use crate::combat::Killer;
use crate::command::{Prompt, PromptKind};
use crate::entity::{Buc, SpeedMod};
use crate::event::{Blast, GameEvent};
use crate::explode::ExplSource;
use crate::game::{Act, Confirm, Game};
use crate::geom::{Aim, Pos};
use crate::ids::{MonsterId, ObjectId};
use crate::magic::zap::{effect_name, Source};
use crate::naming::{an, capitalize};
use crate::world::{DoorState, Terrain, TrapKind};

/// `cost()`: base ink for a scroll or spellbook.
fn ink_cost(id: &str, spell_level: i32) -> i32 {
    if id.starts_with("SPE_") {
        return 10 * spell_level;
    }
    match id {
        "SCR_MAIL" => 2,
        "SCR_LIGHT" | "SCR_GOLD_DETECTION" | "SCR_FOOD_DETECTION" | "SCR_MAGIC_MAPPING" | "SCR_AMNESIA" | "SCR_FIRE" | "SCR_EARTH" => 8,
        "SCR_DESTROY_ARMOR" | "SCR_CREATE_MONSTER" | "SCR_PUNISHMENT" => 10,
        "SCR_CONFUSE_MONSTER" => 12,
        "SCR_IDENTIFY" => 14,
        "SCR_ENCHANT_ARMOR" | "SCR_REMOVE_CURSE" | "SCR_ENCHANT_WEAPON" | "SCR_CHARGING" => 16,
        "SCR_SCARE_MONSTER" | "SCR_STINKING_CLOUD" | "SCR_TAMING" | "SCR_TELEPORTATION" => 20,
        "SCR_GENOCIDE" => 30,
        _ => 1000,
    }
}

fn bcsign(b: Buc) -> i32 {
    match b {
        Buc::Blessed => 1,
        Buc::Uncursed => 0,
        Buc::Cursed => -1,
    }
}

/// `defsyms[].explanation` for furniture a mimic copies.
fn terrain_explanation(t: Terrain) -> &'static str {
    match t {
        Terrain::Door(DoorState::Open) => "open door",
        Terrain::Door(DoorState::NoDoor | DoorState::Broken) => "doorway",
        Terrain::Door(_) => "closed door",
        Terrain::Stairs { up: true } => "staircase up",
        Terrain::Stairs { up: false } => "staircase down",
        Terrain::Ladder { up: true } => "ladder up",
        Terrain::Ladder { up: false } => "ladder down",
        Terrain::Altar => "altar",
        Terrain::Fountain => "fountain",
        Terrain::Sink => "sink",
        Terrain::Grave => "grave",
        Terrain::Throne => "opulent throne",
        Terrain::Tree => "tree",
        Terrain::IronBars => "iron bars",
        _ => "wall",
    }
}

const KEEN: i32 = 20000;

fn size_str(s: Size) -> &'static str {
    match s {
        Size::Tiny => "tiny",
        Size::Small => "small",
        Size::Medium => "medium",
        Size::Large => "large",
        Size::Huge => "huge",
        Size::Gigantic => "gigantic",
    }
}

impl Game {
    fn hero_has_no_hands(&self) -> bool {
        self.w.hero.polymorph.as_ref().is_some_and(|f| self.cat.monster(f.kind).has(MonFlag::NoHands))
    }

    /// `freehand()`: a hand not stuck to a cursed weapon.
    fn free_hand(&self) -> bool {
        let eq = &self.w.hero.equipment;
        let Some(w) = eq.weapon else { return true };
        if !self.welded(w) {
            return true;
        }
        let big = self.otyp(w).is_some_and(|k| self.cat.object(k).big);
        !big && !eq.shield.is_some_and(|s| self.obj(s).is_some_and(|o| o.buc == Buc::Cursed))
    }

    /// `piousness()` with the alignment name.
    fn piousness(&self) -> String {
        let r = self.w.hero.alignment_record;
        let pio = match r {
            20.. => "piously",
            14..=19 => "devoutly",
            9..=13 => "fervently",
            4..=8 => "stridently",
            3 => "",
            1..=2 => "haltingly",
            0 => "nominally",
            _ => "insufficiently",
        };
        let align = self.w.hero.alignment.name();
        if pio.is_empty() {
            align.to_string()
        } else {
            format!("{pio} {align}")
        }
    }

    /// `ustatusline()`.
    fn hero_status_line(&mut self) {
        let mut info = String::new();
        let h = |g: &Game, p| g.hero_has(p);
        if h(self, Property::Sick) {
            info.push_str(", dying from illness");
        }
        for (p, s) in [
            (Property::Stoned, ", solidifying"),
            (Property::Slimed, ", becoming slimy"),
            (Property::Strangled, ", being strangled"),
            (Property::Vomiting, ", nauseated"),
        ] {
            if h(self, p) {
                info.push_str(s);
            }
        }
        if self.confused() {
            info.push_str(", confused");
        }
        if self.blind() {
            info.push_str(", blind");
        }
        if self.stunned() {
            info.push_str(", stunned");
        }
        if h(self, Property::WoundedLegs) {
            info.push_str(", injured legs");
        }
        if h(self, Property::Glib) {
            info.push_str(if self.w.hero.equipment.gloves.is_some() { ", slippery gloves" } else { ", slippery fingers" });
        }
        if self.w.hero.trapped.is_some() || self.w.hero.stuck_in_lava.is_some() {
            info.push_str(", trapped");
        }
        if self.very_fast() {
            info.push_str(", very fast");
        } else if h(self, Property::Fast) {
            info.push_str(", fast");
        }
        if h(self, Property::Invis) {
            info.push_str(", invisible");
        }
        if let Some(m) = self.w.hero.held_by {
            info.push_str(&format!(", held by {}", self.a_monnam(m)));
        }
        let (hp, max) = self.w.hero.current_hp();
        let level = self.w.hero.polymorph.as_ref().map_or(self.w.hero.xlevel, |f| self.cat.monster(f.kind).level);
        let ac = self.hero_ac();
        let name = self.w.hero.name.clone();
        let pious = self.piousness();
        self.msg(format!("Status of {name} ({pious}):  Level {level}  HP {hp}({max})  AC {ac}{info}."));
    }

    /// `mstatusline()`.
    pub(crate) fn monster_status_line(&mut self, id: MonsterId) {
        let Some(m) = self.mon(id).cloned() else { return };
        let def = self.cat.monster(m.kind).clone();
        let mut info = String::new();
        if m.is_tame() {
            info.push_str(", tame");
        } else if m.peaceful {
            info.push_str(", peaceful");
        }
        for (on, s) in [
            (m.cancelled, ", cancelled"),
            (m.confused, ", confused"),
            (m.blinded > 0, ", blind"),
            (m.stunned, ", stunned"),
        ] {
            if on {
                info.push_str(s);
            }
        }
        if m.asleep {
            info.push_str(", asleep");
        } else if m.frozen > 0 {
            info.push_str(", can't move");
        } else if m.waiting {
            info.push_str(", meditating");
        }
        if m.flee > 0 {
            info.push_str(", scared");
        }
        if m.trapped.is_some() {
            info.push_str(", trapped");
        }
        match m.speed_mod {
            SpeedMod::Fast => info.push_str(", fast"),
            SpeedMod::Slow => info.push_str(", slow"),
            SpeedMod::Normal => {}
        }
        if m.invisible {
            info.push_str(", invisible");
        }
        if m.holding_hero {
            info.push_str(", holding you");
        }
        let align = match m.minion_align.unwrap_or(def.alignment) {
            -128 => "unaligned",
            a if a > 0 => "lawful",
            a if a < 0 => "chaotic",
            _ => "neutral",
        };
        let name = self.y_monnam_seen(id);
        let ac = self.monster_ac(id);
        self.msg(format!(
            "Status of {name} ({align}, {}):  Level {}  HP {}({})  AC {ac}{info}.",
            size_str(def.size),
            m.mlevel,
            m.hp,
            m.hpmax
        ));
    }

    /// `its_dead()`: a corpse or statue on the floor at `p`.
    fn its_dead(&mut self, p: Pos) -> bool {
        let reach = self.can_reach_floor();
        let objs = self.lvl().objects_at(p).to_vec();
        let first = objs.iter().copied().find(|o| {
            let k = self.kind_id(*o);
            (k == "CORPSE" && reach)
                || (k == "STATUE"
                    && (reach || self.obj(*o).and_then(|x| x.corpse_of).is_some_and(|s| self.cat.monster(s).size > Size::Tiny)))
        });
        let Some(o) = first else { return false };
        let here = p == self.w.hero.pos;
        if self.kind_id(o) == "CORPSE" {
            let corpses: i32 = objs.iter().filter(|x| self.kind_id(**x) == "CORPSE").map(|x| self.obj(*x).map_or(0, |y| y.quantity)).sum();
            let one = corpses == 1;
            if self.hero_has(Property::Halluc) {
                let he = if !one { "They're" } else { "It's" };
                self.msg(format!("You hear a voice say, \"{he} dead, Jim.\""));
                return true;
            }
            self.msg(format!(
                "You determine that {} unfortunate being{} {} dead.",
                match (one, here) {
                    (true, true) => "this",
                    (true, false) => "that",
                    (false, true) => "these",
                    (false, false) => "those",
                },
                if one { "" } else { "s" },
                if one { "is" } else { "are" }
            ));
            return true;
        }
        if self.hero_has(Property::Halluc) {
            self.msg("You hear a voice say, \"You're both stoned, Jim.\"");
            return true;
        }
        let species = self.obj(o).and_then(|x| x.corpse_of);
        let what = match species {
            Some(s) if self.blind() => {
                format!("{} {}", if here { "This" } else { "That" }, if self.cat.monster(s).has(MonFlag::Humanoid) { "person" } else { "creature" })
            }
            Some(s) if self.cat.monster(s).has(MonFlag::Pname) => self.cat.monster(s).name.clone(),
            Some(s) => format!("The {}", self.cat.monster(s).name),
            None => "The statue".into(),
        };
        let healer = self.cat.roles[self.w.hero.role].name == "Healer";
        let how = if healer && self.lvl().trap_at(p).is_some_and(|t| t.kind == TrapKind::Statue) {
            "extraordinary"
        } else if healer && self.obj(o).is_some_and(|x| !x.contents.is_empty()) {
            "remarkable"
        } else {
            "fine"
        };
        self.msg(format!("{what} is in {how} health for a statue."));
        true
    }

    /// `use_stethoscope()`. One use a turn is free.
    pub(super) fn use_stethoscope(&mut self, id: ObjectId, aim: Option<Aim>) -> Act {
        if self.hero_has_no_hands() {
            self.msg("You have no hands!");
            return Act::Free;
        }
        if self.hero_has(Property::Deaf) {
            self.msg("You can't hear anything!");
            return Act::Free;
        }
        if !self.free_hand() {
            self.msg("You have no free hand.");
            return Act::Free;
        }
        let Some(aim) = aim else {
            return Act::Ask(Prompt { text: "In what direction?".into(), kind: PromptKind::Direction { vertical: true } });
        };
        let turn = self.w.turn;
        let res = if self.w.flags.stethoscope_turn == Some(turn) { Act::Took } else { Act::Free };
        self.w.flags.stethoscope_turn = Some(turn);
        match aim {
            Aim::Up | Aim::Down => {
                if self.w.hero.in_water {
                    self.msg("You hear faint splashing.");
                } else if aim == Aim::Up || !self.can_reach_floor() {
                    let here = self.w.hero.pos;
                    let surface = if aim == Aim::Up { "ceiling" } else { self.surface(here) };
                    self.msg(format!("You can't reach the {surface}."));
                } else if self.its_dead(self.w.hero.pos) {
                } else if self.lvl().special.as_deref() == Some("castle") {
                    self.msg("You hear the crackling of hellfire.");
                } else {
                    let here = self.w.hero.pos;
                    self.msg(format!("The {} seems healthy enough.", self.surface(here)));
                }
                return res;
            }
            _ => {}
        }
        if self.obj(id).is_some_and(|o| o.buc == Buc::Cursed) && self.rng().rn2(2) == 0 {
            self.msg("You hear your heart beat.");
            return res;
        }
        let dir = match aim {
            Aim::Dir(_) if self.confused() || self.stunned() => crate::geom::Dir::ALL[self.rng().rn2(8) as usize],
            Aim::Dir(d) => d,
            _ => {
                self.hero_status_line();
                return res;
            }
        };
        let p = self.w.hero.pos.step(dir);
        if !p.is_ok() {
            self.msg("You hear a faint typing noise.");
            return Act::Free;
        }
        if let Some(m) = self.monster_at(p) {
            let seen = self.can_see_monster(m);
            let mnm = self.a_monnam(m);
            if self.mon(m).is_some_and(|x| x.hidden) {
                if !seen {
                    self.msg(format!("There is {mnm} hidden there."));
                }
                if let Some(x) = self.mon_mut(m) {
                    x.hidden = false;
                }
            } else if let Some(d) = self.mon(m).and_then(|x| x.disguise) {
                let (what, plural) = match d {
                    crate::entity::monster::Disguise::Object { kind, .. } => {
                        let def = self.cat.object(kind);
                        let plural = def.id == "LENSES" || matches!(def.armor, Some(nethack_content::ArmorCategory::Boots | nethack_content::ArmorCategory::Gloves));
                        (def.name.clone().unwrap_or_default(), plural)
                    }
                    crate::entity::monster::Disguise::Monster(k) => (self.cat.monster(k).name.clone(), false),
                    crate::entity::monster::Disguise::Furniture(t) => (terrain_explanation(t).to_string(), false),
                };
                self.seemimic(m);
                self.msg(format!("{} {what} {} really {mnm}.", if plural { "Those" } else { "That" }, if plural { "are" } else { "is" }));
            } else if !seen {
                self.msg(format!("There is {mnm} there."));
            }
            self.monster_status_line(m);
            return res;
        }
        match self.lvl().terrain(p) {
            Terrain::SecretDoor => {
                self.msg("You hear a hollow sound.  This must be a secret door!");
                let t = Terrain::Door(DoorState::Closed);
                self.lvl_mut().set_terrain(p, t);
                self.event(GameEvent::TerrainChanged { pos: p, terrain: t });
                return res;
            }
            Terrain::SecretCorridor => {
                self.msg("You hear a hollow sound.  This must be a secret passage!");
                self.lvl_mut().set_terrain(p, Terrain::Corridor);
                self.event(GameEvent::TerrainChanged { pos: p, terrain: Terrain::Corridor });
                return res;
            }
            _ => {}
        }
        if !self.its_dead(p) {
            self.msg("You hear nothing special.");
        }
        res
    }

    /// `use_camera()`.
    pub(super) fn use_camera(&mut self, id: ObjectId, aim: Option<Aim>) -> Act {
        if self.w.hero.in_water {
            self.msg("Using your camera underwater would void the warranty.");
            return Act::Free;
        }
        let Some(aim) = aim else {
            return Act::Ask(Prompt { text: "In what direction?".into(), kind: PromptKind::Direction { vertical: true } });
        };
        if self.obj(id).map_or(0, |o| o.spe) <= 0 {
            self.msg("Nothing happens.");
            return Act::Took;
        }
        self.usage_fee(id, false);
        if let Some(o) = self.obj_mut(id) {
            o.spe -= 1;
        }
        let cursed = self.obj(id).is_some_and(|o| o.buc == Buc::Cursed);
        if (cursed && self.rng().rn2(2) == 0) || aim == Aim::Myself {
            self.flash_hero();
            return Act::Took;
        }
        match aim {
            Aim::Up => self.msg("You take a picture of the ceiling."),
            Aim::Down => {
                let here = self.w.hero.pos;
                self.msg(format!("You take a picture of the {}.", self.surface(here)));
            }
            Aim::Dir(d) => self.blinding_ray(d),
            Aim::Myself => {}
        }
        Act::Took
    }

    /// `zapyourself()` for a camera: `flashburn()`.
    fn flash_hero(&mut self) {
        let d = self.rng().rnd(25);
        if self.blind() || self.hero_has(Property::BlndRes) {
            return;
        }
        self.msg("You are blinded by the flash!");
        self.w.hero.props.add_timeout(Property::Blinded, d);
        self.learn_kind("EXPENSIVE_CAMERA");
    }

    /// `do_blinding_ray()` and `flash_hits_mon()`.
    fn blinding_ray(&mut self, dir: crate::geom::Dir) {
        let hero = self.w.hero.pos;
        let mut p = hero;
        let target = loop {
            p = p.step(dir);
            if !p.is_ok() || !self.lvl().terrain(p).is_clear() {
                break None;
            }
            if let Some(m) = self.monster_at(p) {
                break Some(m);
            }
        };
        let Some(m) = target else { return };
        let seen = self.can_see_monster(m);
        if self.mon(m).is_some_and(|x| x.disguise.is_some()) {
            self.wakeup(m);
            if seen {
                let tame = self.mon(m).is_some_and(|x| x.is_tame());
                self.msg(format!("That is really {}{}", if tame { self.y_monnam_seen(m) } else { self.a_monnam(m) }, if tame { '.' } else { '!' }));
            }
        }
        let Some(mm) = self.mon(m).cloned() else { return };
        let def = self.cat.monster(mm.kind).clone();
        if mm.asleep && !def.has(MonFlag::NoEyes) {
            if let Some(x) = self.mon_mut(m) {
                x.asleep = false;
            }
            if seen {
                self.msg(format!("The flash awakens {}.", self.mon_nam(m)));
            }
        } else if def.class != MonsterClass::Light {
            let resists = mm.blinded > 0 || def.has(MonFlag::NoEyes);
            if !resists {
                let dist = hero.dist2(mm.pos);
                if seen {
                    self.msg(format!("{} is blinded by the flash!", capitalize(&self.mon_nam(m))));
                }
                if def.id == "GREMLIN" {
                    let amt = self.rng().rnd(mm.hp.min(4).max(1));
                    self.damage_monster(m, amt, Killer::Hero);
                }
                if self.mon(m).is_some() {
                    if self.mon(m).is_some_and(|x| x.peaceful && !x.is_tame()) {
                        self.anger(m);
                    }
                    let shk = self.mon(m).is_some_and(|x| x.is_shopkeeper());
                    if dist < 9 && !shk && self.rng().rn2(4) != 0 {
                        let t = if self.rng().rn2(4) != 0 { self.rng().rnd(100) } else { 0 };
                        if let Some(x) = self.mon_mut(m) {
                            x.flee = if t == 0 { i32::MAX } else { t };
                        }
                    }
                    let blind = if dist < 3 { 0 } else { self.rng().rnd(1 + 50 / dist) };
                    if let Some(x) = self.mon_mut(m) {
                        x.blinded = blind.max(1);
                    }
                }
            } else if seen {
                if self.lvl().is_lit(mm.pos) {
                    self.msg(format!("The flash of light shines on {}.", self.mon_nam(m)));
                } else {
                    self.msg(format!("{} is illuminated.", capitalize(&self.mon_nam(m))));
                }
            }
        }
    }

    /// `do_break_wand()`: ask first.
    pub(super) fn break_wand(&mut self, id: ObjectId) -> Act {
        let fragile = matches!(self.otyp(id).and_then(|k| self.w.discoveries.description(k)), Some("balsa" | "glass"));
        if self.hero_has_no_hands() {
            self.msg(format!("You can't break {} without hands!", self.your_obj(id)));
            return Act::Free;
        }
        if !self.free_hand() {
            self.msg("Your hands are occupied!");
            return Act::Free;
        }
        if self.w.hero.attr(nethack_content::Attribute::Str) < if fragile { 5 } else { 10 } {
            self.msg(format!("You don't have the strength to break {}!", self.your_obj(id)));
            return Act::Free;
        }
        if !self.confirmed(Confirm::BreakWand) {
            return Act::Confirm(Confirm::BreakWand, format!("Are you really sure you want to break {}?", self.your_obj(id)));
        }
        self.msg(format!("Raising {} high above your head, you {} it in two!", self.your_obj(id), if fragile { "snap" } else { "break" }));
        self.usage_fee(id, true);
        let kind_id = self.kind_id(id);
        let effect = effect_name(&kind_id).to_string();
        self.w.hero.equipment.unequip(id);
        self.detach_object(id);
        if !self.use_charge(id) {
            self.msg("But nothing else happens...");
            self.w.objects.remove(id);
            return Act::Took;
        }
        let mut spe = self.obj(id).map_or(0, |o| o.spe) + 1;
        if spe == 0 {
            spe = self.rng().rnd(3);
        }
        if let Some(o) = self.obj_mut(id) {
            o.spe = spe;
        }
        let hero = self.w.hero.pos;
        let mut dmg = spe * 4;
        let mut affects_objects = false;
        let explosion = |blast: Blast, what: &str, mult: i32| Some((blast, what.to_string(), mult));
        let special = match effect.as_str() {
            "OPENING" if self.w.hero.held_by.is_some() => {
                self.release_hold();
                self.learn_type(id);
                self.w.objects.remove(id);
                return Act::Took;
            }
            "OPENING" | "WISHING" | "NOTHING" | "LOCKING" | "PROBING" | "ENLIGHTENMENT" | "SECRET_DOOR_DETECTION" | "STASIS" => {
                self.msg("But nothing else happens...");
                self.w.objects.remove(id);
                return Act::Took;
            }
            "DEATH" => explosion(Blast::Disintegration, "death field", 4),
            "LIGHTNING" => explosion(Blast::Lightning, "ball of lightning", 4),
            "FIRE" => explosion(Blast::Fire, "fireball", 2),
            "COLD" => explosion(Blast::Cold, "ball of cold", 2),
            "MAGIC_MISSILE" => explosion(Blast::Magic, "magical blast", 1),
            "STRIKING" => {
                self.msg("A wall of force smashes down around you!");
                dmg = self.rng().d(1 + spe, 6);
                affects_objects = true;
                None
            }
            "CANCELLATION" | "POLYMORPH" | "TELEPORTATION" | "UNDEAD_TURNING" => {
                affects_objects = true;
                None
            }
            _ => None,
        };
        if let Some((blast, what, mult)) = special {
            self.explode(hero, blast, dmg * mult, &what, ExplSource::Wand, Killer::Hero);
            self.learn_type(id);
            self.w.objects.remove(id);
            return Act::Took;
        }
        let d = self.rng().rnd(dmg.max(1));
        self.explode(hero, Blast::Magic, d, "magical blast", ExplSource::Wand, Killer::Hero);
        if self.is_over() {
            self.w.objects.remove(id);
            return Act::Took;
        }
        let mut around: Vec<Pos> = crate::geom::Dir::ALL.iter().map(|d| hero.step(*d)).filter(|p| p.is_ok()).collect();
        around.push(hero);
        for p in around {
            if self.is_over() {
                break;
            }
            match effect.as_str() {
                "DIGGING" => {
                    self.broken_wand_digs(p, spe);
                    continue;
                }
                "CREATE_MONSTER" => {
                    self.create_monster_near(hero);
                    continue;
                }
                _ => {}
            }
            if p != hero {
                if let Some(m) = self.monster_at(p) {
                    self.beam_hits_monster(&effect, m, Source::Wand);
                }
                if affects_objects && effect == "POLYMORPH" {
                    self.polymorph_pile(p);
                }
                if affects_objects && effect == "UNDEAD_TURNING" {
                    self.revive_corpses_at(p);
                }
            } else {
                if affects_objects && effect == "POLYMORPH" {
                    self.polymorph_pile(p);
                }
                if effect == "STRIKING" {
                    if self.hero_has(Property::Antimagic) {
                        self.msg("Boing!");
                    } else {
                        let d = self.rng().d(1 + spe, 6);
                        self.hurt_hero_as(d, &format!("killed {}self by breaking a wand", self.hero_him()));
                    }
                } else {
                    self.zap_self(&effect, Source::Wand);
                }
            }
        }
        if effect == "LIGHT" {
            self.msg("A lit field surrounds you!");
            self.light_area(true);
        }
        self.w.objects.remove(id);
        Act::Took
    }

    /// A broken wand of digging opens a pit or hole at `p`.
    fn broken_wand_digs(&mut self, p: Pos, spe: i32) {
        let t = self.lvl().terrain(p);
        let diggable = matches!(t, Terrain::Room | Terrain::Corridor | Terrain::Door(DoorState::NoDoor | DoorState::Broken))
            && self.lvl().trap_at(p).is_none();
        if !diggable {
            return;
        }
        let here = self.here();
        let can_dig_down = self.w.dungeon.below(here).is_some() && !self.lvl().flags.hard_floor;
        let pit = self.rng().rn2(spe.max(1)) < 3 || !can_dig_down;
        self.lvl_mut().add_trap(if pit { TrapKind::Pit } else { TrapKind::Hole }, p);
        if let Some(tr) = self.lvl_mut().trap_at_mut(p) {
            tr.seen = true;
        }
        if p == self.w.hero.pos {
            if pit {
                self.msg("You dig a pit in the floor.");
                self.w.hero.trapped = Some((TrapKind::Pit, self.rng().rn1(6, 2)));
            } else if let Some(dest) = self.w.dungeon.below(here) {
                self.msg("You dig a hole through the floor.");
                self.msg("You fall through...");
                self.change_level(dest, crate::action::Arrival::Falling);
            }
        } else if let Some(m) = self.monster_at(p) {
            if let Some(x) = self.mon_mut(m) {
                x.trapped = Some(if pit { TrapKind::Pit } else { TrapKind::Hole });
            }
        }
    }

    /// `dowrite()`: pick paper.
    pub(super) fn use_marker(&mut self, pen: ObjectId, paper: Option<ObjectId>) -> Act {
        if self.hero_has_no_hands() {
            self.msg("You need hands to be able to write!");
            return Act::Free;
        }
        if self.hero_has(Property::Glib) {
            self.msg(format!("{} from your {}.", capitalize(&self.your_obj(pen)), if self.w.hero.equipment.gloves.is_some() { "gloves" } else { "fingers" }));
            let here = self.w.hero.pos;
            self.w.hero.equipment.unequip(pen);
            self.place_here(pen, here);
            return Act::Took;
        }
        let Some(paper) = paper else {
            return self.ask_item("What do you want to write on?", "write on", |g, id| {
                g.object_is_class(id, ObjectClass::Scroll) || g.object_is_class(id, ObjectClass::Spbook)
            });
        };
        let Some(pdef) = self.otyp(paper).map(|k| self.cat.object(k).clone()) else { return Act::Free };
        if !matches!(pdef.class, ObjectClass::Scroll | ObjectClass::Spbook) {
            self.msg("That is a silly thing to write on.");
            return Act::Free;
        }
        let typeword = if pdef.id == "SPE_NOVEL" {
            "book"
        } else if pdef.class == ObjectClass::Spbook {
            "spellbook"
        } else {
            "scroll"
        };
        if self.blind() {
            if !self.obj(paper).is_some_and(|o| o.desc_known) {
                self.msg(format!("You don't know whether that {typeword} is blank or not."));
                return Act::Free;
            } else if pdef.class == ObjectClass::Spbook {
                self.msg(format!("{} can't create braille text.", capitalize(&self.xname(pen))));
                return Act::Free;
            }
        }
        if let Some(o) = self.obj_mut(paper) {
            o.desc_known = true;
        }
        if pdef.id != "SCR_BLANK_PAPER" && pdef.id != "SPE_BLANK_PAPER" {
            self.msg(format!("That {typeword} is not blank!"));
            self.exercise(nethack_content::Attribute::Wis, false);
            return Act::Took;
        }
        self.learn_kind("SCR_BLANK_PAPER");
        self.ask(
            Prompt { text: format!("What type of {typeword} do you want to write?"), kind: PromptKind::Text },
            PendingEffect::Write { pen, paper },
        );
        Act::Took
    }

    /// `dowrite()` once the hero has named what to write.
    pub(crate) fn finish_writing(&mut self, pen: ObjectId, paper: ObjectId, text: Option<String>) {
        let Some(text) = text.map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty()) else { return };
        let Some(pclass) = self.otyp(paper).map(|k| self.cat.object(k).class) else { return };
        let typeword = if pclass == ObjectClass::Spbook { "spellbook" } else { "scroll" };
        let lower = text.to_lowercase();
        let mut nm = lower.as_str();
        nm = nm.strip_prefix("scroll ").or_else(|| nm.strip_prefix("spellbook ")).unwrap_or(nm);
        nm = nm.strip_prefix("of ").unwrap_or(nm);
        let nm = nm.replace(" armour", " armor");

        let kinds: Vec<nethack_content::ObjectKind> = self.cat.objects_of_class(pclass).collect();
        let mut found = None;
        let mut by_descr = false;
        let mut deferred = None;
        let mut real = None;
        for &k in &kinds {
            let def = self.cat.object(k);
            let Some(name) = def.name.as_deref() else { continue };
            if name.eq_ignore_ascii_case(&nm) {
                if self.w.discoveries.is_known(&self.cat, k) || pclass == ObjectClass::Spbook {
                    found = Some(k);
                } else {
                    real = Some(k);
                    deferred = Some(k);
                }
                break;
            }
            if self.w.discoveries.description(k).is_some_and(|d| d.eq_ignore_ascii_case(&nm)) {
                by_descr = true;
                found = Some(k);
                break;
            }
        }
        if found.is_none() {
            let mut chance = 0;
            for &k in &kinds {
                let named = self.w.discoveries.called(k).is_some_and(|c| c.eq_ignore_ascii_case(&nm));
                if named && !(real.is_some() && self.w.discoveries.is_known(&self.cat, k)) {
                    chance += 1;
                    if self.rng().rn2(chance) == 0 {
                        deferred = Some(k);
                        by_descr = true;
                    }
                }
            }
            found = deferred;
        }
        let Some(kind) = found else {
            self.msg(format!("There is no such {typeword}!"));
            return;
        };
        let def = self.cat.object(kind).clone();
        match def.id.as_str() {
            "SCR_BLANK_PAPER" | "SPE_BLANK_PAPER" => {
                self.msg("You can't write that!");
                self.msg("It's obscene!");
                return;
            }
            "SPE_NOVEL" => {
                let fanfic = self.rng().rn2(3) == 0;
                let tearup = self.rng().rn2(3) == 0;
                let halluc = self.hero_has(Property::Halluc);
                if !fanfic {
                    self.msg(format!(
                        "You {} to write the Great Yendorian Novel, but {} inspiration.",
                        if tearup { "try" } else { "prepare" },
                        if halluc { "have too much" } else { "lack" }
                    ));
                } else {
                    self.msg(format!("You {}produce really {} fan-fiction.", if tearup { "" } else { "start to " }, if halluc { "awesome" } else { "lame" }));
                }
                if tearup {
                    self.msg("You tear it up.");
                    self.use_up(paper);
                } else {
                    self.msg("You give up on the idea.");
                }
                return;
            }
            "SPE_BOOK_OF_THE_DEAD" => {
                self.msg("No mere dungeon adventurer could write that.");
                return;
            }
            _ => {}
        }
        if by_descr && pclass == ObjectClass::Spbook && !self.w.discoveries.is_known(&self.cat, kind) {
            self.msg("Unfortunately you don't have enough information to go on.");
            return;
        }
        self.usage_fee(pen, false);
        let basecost = ink_cost(&def.id, def.spell_level());
        let ink = self.obj(pen).map_or(0, |o| o.spe);
        if ink < basecost / 2 {
            self.msg("Your marker is too dry to write that!");
            return;
        }
        let actual = self.rng().rn1(basecost / 2, basecost / 2);
        let pen_buc = self.obj(pen).map_or(Buc::Uncursed, |o| o.buc);
        let paper_buc = self.obj(paper).map_or(Buc::Uncursed, |o| o.buc);
        let bknown = self.obj(pen).is_some_and(|o| o.buc_known) && self.obj(paper).is_some_and(|o| o.buc_known);
        let curseval = bcsign(pen_buc) + bcsign(paper_buc);
        self.exercise(nethack_content::Attribute::Wis, true);
        if ink < actual {
            if let Some(o) = self.obj_mut(pen) {
                o.spe = 0;
            }
            self.msg("Your marker dries out!");
            if pclass == ObjectClass::Spbook {
                self.msg("The spellbook is left unfinished and your writing fades.");
            } else {
                self.msg("The scroll is now useless and disappears!");
                self.use_up(paper);
            }
            return;
        }
        if let Some(o) = self.obj_mut(pen) {
            o.spe -= actual;
        }
        let spell = if pclass == ObjectClass::Spbook { self.w.hero.spells.iter().find(|s| s.book == kind).map(|s| s.retention) } else { None };
        let fresh = spell.is_some_and(|r| r > KEEN / 10);
        let stale = spell.is_some_and(|r| r > 0 && r <= KEEN / 10);
        let wizard = self.cat.roles[self.w.hero.role].name == "Wizard";
        let known = self.w.discoveries.is_known(&self.cat, kind);
        let encountered = self.w.discoveries.encountered.contains(&kind);
        if !known && !(by_descr && encountered) && !fresh {
            let luck = self.luck();
            let x = if (wizard && pclass != ObjectClass::Spbook) || stale { 5 } else { 15 };
            if self.w.rng.rnl(x, luck) != 0 {
                self.msg(format!("You {} to write that.", if by_descr { "fail" } else { "don't know how" }));
                if pclass == ObjectClass::Spbook {
                    self.msg("You write in your best handwriting:  \"My Diary\", but it quickly fades.");
                } else {
                    let scrawl = if by_descr {
                        let d = self.w.discoveries.description(kind).unwrap_or("").to_string();
                        let n = (6 + 30 - self.w.hero.xlevel) / 6;
                        self.wipeout_text(&d, n)
                    } else {
                        format!("{} was here!", self.w.hero.name)
                    };
                    self.msg(format!("You write \"{scrawl}\" and the scroll disappears."));
                    self.use_up(paper);
                }
                return;
            }
        }
        if self.blind() && self.w.rng.rnl(3, self.luck()) != 0 {
            self.msg("You fail to write the scroll correctly and it disappears.");
            self.use_up(paper);
            return;
        }
        self.use_up(paper);
        if pclass == ObjectClass::Spbook {
            let d = self.w.discoveries.description(kind).unwrap_or("").to_string();
            let into = if matches!(d.as_str(), "parchment" | "vellum" | "cloth") { "into " } else { "" };
            self.msg(format!("The spellbook warps strangely, then turns {into}{d}."));
        }
        let new = self.make_object(kind, false);
        if let Some(o) = self.obj_mut(new) {
            o.buc = match curseval {
                c if c > 0 => Buc::Blessed,
                c if c < 0 => Buc::Cursed,
                _ => Buc::Uncursed,
            };
            o.buc_known = bknown;
            if def.id == "SCR_MAIL" {
                o.spe = 2;
            }
            o.desc_known = known || by_descr;
        }
        if self.inventory_full() {
            let here = self.w.hero.pos;
            self.msg(format!("Oops!  {} out of your grasp!", capitalize(&format!("{} slips", an(&self.xname(new))))));
            self.place_here(new, here);
        } else {
            let held = self.give_hero(new);
            self.print_inventory_line(held);
        }
    }

    /// `release_hold()`.
    fn release_hold(&mut self) {
        if let Some(m) = self.w.hero.held_by.take() {
            if let Some(x) = self.mon_mut(m) {
                x.holding_hero = false;
            }
            let name = self.mon_nam(m);
            let hands = self.mon(m).is_some_and(|x| !self.cat.monster(x.kind).has(MonFlag::NoHands));
            let rel = if hands { format!("from {} grasp", crate::naming::possessive(&name)) } else { format!("by {name}") };
            self.msg(format!("You are released {rel}."));
        }
    }

    fn hero_him(&self) -> &'static str {
        if self.hero_gender() == crate::hero::Gender::Female {
            "her"
        } else {
            "him"
        }
    }

    fn learn_kind(&mut self, id: &str) {
        if let Some(k) = self.cat.object_id(id) {
            self.w.discoveries.learn(k);
        }
    }
}
