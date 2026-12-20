//! Musical instruments (`src/music.c`): improvising, which works an
//! instrument's magic, and playing tunes, which opens the castle
//! drawbridge or hints at its tune like a game of Mastermind.

use nethack_content::{Attribute, MonFlag, MonsterClass, Property, Resist};
use serde::{Deserialize, Serialize};

use crate::asks::PendingEffect;
use crate::command::{Choice, Prompt, PromptKind};
use crate::game::{Act, Game};
use crate::geom::{Aim, Pos};
use crate::ids::{MonsterId, ObjectId};
use crate::magic::zap::Source;
use crate::naming::capitalize;
use crate::world::{DoorState, Terrain, TrapKind};

pub(crate) const INSTRUMENTS: &[&str] = &[
    "WOODEN_FLUTE",
    "MAGIC_FLUTE",
    "TOOLED_HORN",
    "FROST_HORN",
    "FIRE_HORN",
    "BUGLE",
    "WOODEN_HARP",
    "MAGIC_HARP",
    "LEATHER_DRUM",
    "DRUM_OF_EARTHQUAKE",
];

const BLOWN: &[&str] = &["WOODEN_FLUTE", "MAGIC_FLUTE", "TOOLED_HORN", "FROST_HORN", "FIRE_HORN", "BUGLE"];

const BEATS: &[&str] = &["stepper", "one drop", "slow two", "triple stroke roll", "double shuffle", "half-time shuffle", "second line", "train"];

/// Which question about an instrument is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MusicStep {
    Improvise,
    Passtune,
    Tune,
    /// A fire or frost horn's direction.
    Horn,
}

impl Game {
    fn music_prompt(&mut self, instr: ObjectId, step: MusicStep) {
        let prompt = match step {
            MusicStep::Improvise => Prompt { text: "Improvise?".into(), kind: PromptKind::YesNo },
            MusicStep::Passtune => Prompt { text: "Play the passtune?".into(), kind: PromptKind::YesNo },
            MusicStep::Tune => Prompt { text: "What tune are you playing? [5 notes, A-G]".into(), kind: PromptKind::Text },
            MusicStep::Horn => Prompt { text: "In what direction?".into(), kind: PromptKind::Direction { vertical: true } },
        };
        self.ask(prompt, PendingEffect::Music { instr, step });
    }

    /// `can_blow()`.
    fn can_blow(&self) -> bool {
        if self.hero_has(Property::Strangled) {
            return false;
        }
        match &self.w.hero.polymorph {
            Some(f) => {
                let d = self.cat.monster(f.kind);
                !(d.has(MonFlag::Breathless) && (d.has(MonFlag::NoHead) || d.class == MonsterClass::Eel))
            }
            None => true,
        }
    }

    /// `do_play_instrument()`.
    pub(crate) fn play_instrument(&mut self, instr: ObjectId) -> Act {
        if self.w.hero.in_water {
            self.msg("You can't play music underwater!");
            return Act::Free;
        }
        let kind = self.kind_id(instr);
        if BLOWN.contains(&kind.as_str()) && !self.can_blow() {
            let name = self.xname(instr);
            self.msg(format!("You are incapable of playing the {name}."));
            return Act::Free;
        }
        let impaired = self.hero_has(Property::Stunned) || self.hero_has(Property::Confusion) || self.hero_has(Property::Halluc);
        if kind != "LEATHER_DRUM" && kind != "DRUM_OF_EARTHQUAKE" && !impaired {
            self.music_prompt(instr, MusicStep::Improvise);
            return Act::Free;
        }
        self.improvise(instr);
        if self.deferred.is_some() {
            return Act::Free;
        }
        Act::Took
    }

    /// An answer to one of the instrument's questions.
    pub(crate) fn resolve_music(&mut self, instr: ObjectId, step: MusicStep, answer: Option<Choice>) {
        if !self.carried(instr) {
            return;
        }
        match (step, answer) {
            (MusicStep::Improvise, Some(Choice::Yes)) => {
                self.improvise(instr);
                if self.deferred.is_none() {
                    self.effect_took = true;
                }
            }
            (MusicStep::Improvise, Some(Choice::No)) => {
                let next = if self.w.flags.heard_tune == 2 { MusicStep::Passtune } else { MusicStep::Tune };
                self.music_prompt(instr, next);
            }
            (MusicStep::Passtune, Some(Choice::Yes)) => {
                let tune = self.w.flags.tune.clone();
                self.play_tune(instr, &tune);
            }
            (MusicStep::Passtune, Some(Choice::No)) => self.music_prompt(instr, MusicStep::Tune),
            (MusicStep::Tune, Some(Choice::Text(t))) => {
                let tune: String = t.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase().replace('H', "B");
                self.play_tune(instr, &tune);
            }
            (MusicStep::Horn, answer) => {
                let aim = match answer {
                    Some(Choice::Dir(d)) => Some(Aim::Dir(d)),
                    Some(Choice::Aim(a)) => Some(a),
                    _ => None,
                };
                self.blow_horn(instr, aim);
                self.effect_took = true;
            }
            _ => self.msg("Never mind."),
        }
    }

    /// The tune part of `do_play_instrument()`.
    fn play_tune(&mut self, instr: ObjectId, tune: &str) {
        self.effect_took = true;
        let deaf = self.hero_has(Property::Deaf);
        let name = self.the_obj(instr);
        if deaf {
            self.msg(format!("You can feel {name} emitting vibrations."));
        } else {
            self.msg(format!("You extract a strange sound from {name}!"));
        }
        if self.lvl().special.as_deref() != Some("castle") {
            return;
        }
        let hero = self.w.hero.pos;
        let near: Vec<Pos> = std::iter::once(hero).chain(hero.neighbors()).collect();
        let bridge = near.iter().find_map(|p| self.lvl().drawbridge_at(*p));
        if tune == self.w.flags.tune {
            if let Some(d) = bridge {
                self.w.flags.heard_tune = 2;
                if self.lvl().terrain(d.span) == Terrain::Drawbridge {
                    self.close_drawbridge(d);
                } else {
                    self.open_drawbridge(d);
                }
            }
            return;
        }
        if deaf {
            return;
        }
        self.w.flags.heard_tune = self.w.flags.heard_tune.max(1);
        if bridge.is_none() {
            return;
        }
        let want: Vec<char> = self.w.flags.tune.chars().collect();
        let got: Vec<char> = tune.chars().collect();
        let (mut gears, mut tumblers) = (0, 0);
        let mut matched = [false; 5];
        for x in 0..got.len().min(5) {
            if want.get(x) == Some(&got[x]) {
                gears += 1;
                matched[x] = true;
            } else {
                for y in 0..5 {
                    if !matched[y] && want.get(y) == Some(&got[x]) && got.get(y) != want.get(y) {
                        tumblers += 1;
                        matched[y] = true;
                        break;
                    }
                }
            }
        }
        let s = |n: i32| if n == 1 { "" } else { "s" };
        if tumblers > 0 {
            if gears > 0 {
                self.msg(format!("You hear {tumblers} tumbler{} click and {gears} gear{} turn.", s(tumblers), s(gears)));
            } else {
                self.msg(format!("You hear {tumblers} tumbler{} click.", s(tumblers)));
            }
        } else if gears > 0 {
            self.msg(format!("You hear {gears} gear{} turn.", s(gears)));
            if gears == 5 {
                self.w.flags.heard_tune = 2;
            }
        }
    }

    /// `improvised_notes()`: whether this is the same jingle as last time.
    fn improvised_notes(&mut self) -> bool {
        if self.hero_has(Property::Unchanging) && !self.w.flags.jingle.is_empty() {
            return true;
        }
        let n = self.rng().rnd(5);
        self.w.flags.jingle = (0..n).map(|_| (b'A' + self.rng().rn2(7) as u8) as char).collect();
        false
    }

    fn consume_charge(&mut self, instr: ObjectId) {
        if let Some(o) = self.obj_mut(instr) {
            o.spe -= 1;
        }
    }

    /// `do_improvisation()`.
    fn improvise(&mut self, instr: ObjectId) {
        let kind = self.kind_id(instr);
        let stunned = self.hero_has(Property::Stunned);
        let confused = self.hero_has(Property::Confusion);
        let halluc = self.hero_has(Property::Halluc);
        let deaf = self.hero_has(Property::Deaf);
        let mut do_spec = !(stunned || confused);
        let spe = self.obj(instr).map_or(0, |o| o.spe);
        let mut played = kind.as_str();
        let mut mundane = false;
        if !do_spec || spe <= 0 {
            let plain = match played {
                "MAGIC_FLUTE" => "WOODEN_FLUTE",
                "FROST_HORN" | "FIRE_HORN" => "TOOLED_HORN",
                "MAGIC_HARP" => "WOODEN_HARP",
                "DRUM_OF_EARTHQUAKE" => "LEATHER_DRUM",
                k => k,
            };
            mundane = plain != played;
            played = plain;
        }
        let (mut st, mut co, ha) = (stunned, confused, halluc);
        if self.rng().rn2(2) == 0 {
            if st && co && !ha {
                if self.rng().rn2(2) == 0 {
                    co = false;
                } else {
                    st = false;
                }
            }
            if ha {
                st = false;
                co = false;
            }
        }
        let your = self.your_obj(instr);
        match (st, co, ha) {
            (false, false, false) => self.msg(format!("You start playing {your}.")),
            (true, false, false) => self.msg(if deaf { "You feel a monotonous vibration." } else { "You radiate an obnoxious droning sound." }),
            (false, true, false) => self.msg(if deaf { "You feel a jarring vibration." } else { "You generate a raucous noise." }),
            (false, false, true) => self.msg("You disseminate a kaleidoscopic display of floating butterflies."),
            _ => self.msg("What you perform is quite far from music..."),
        }
        let same = self.improvised_notes();
        let level = self.w.hero.xlevel;
        let dex = self.w.hero.attr(Attribute::Dex);
        match played {
            "MAGIC_FLUTE" => {
                self.consume_charge(instr);
                let pre = if deaf { "seem to " } else { "" };
                self.msg(format!("You {pre}produce {}{} music.", if halluc { "piped" } else { "soft" }, if same { ", familiar" } else { "" }));
                self.put_monsters_to_sleep(level * 5);
            }
            "WOODEN_FLUTE" => {
                do_spec &= self.rng().rn2(dex.max(1)) + level > 25;
                let verb = if do_spec { "trill" } else { "toot" };
                if deaf {
                    self.msg(format!("You feel {your} {verb}."));
                } else {
                    self.msg(format!("{} {verb}s{}.", capitalize(&your), if same { " a familiar tune" } else { "" }));
                }
                if do_spec {
                    self.charm_snakes(level * 3);
                }
            }
            "FIRE_HORN" | "FROST_HORN" => {
                self.consume_charge(instr);
                self.music_prompt(instr, MusicStep::Horn);
            }
            "TOOLED_HORN" => {
                if deaf {
                    self.msg("You blow into the horn.");
                } else {
                    self.msg(format!("You produce a frightful, grave{} sound.", if same { ", yet familiar," } else { "" }));
                }
                self.awaken_monsters(level * 30);
            }
            "BUGLE" => {
                if deaf {
                    self.msg("You blow into the bugle.");
                } else {
                    self.msg(format!("You extract a loud{} noise from {your}.", if same { ", familiar" } else { "" }));
                }
                self.awaken_soldiers(level * 30);
            }
            "MAGIC_HARP" => {
                self.consume_charge(instr);
                if deaf {
                    self.msg("You feel very soothing vibrations.");
                } else {
                    self.msg(format!("{} produces very attractive{} music.", capitalize(&your), if same { " and familiar" } else { "" }));
                }
                self.charm_monsters((level - 1) / 3 + 1);
            }
            "WOODEN_HARP" => {
                do_spec &= self.rng().rn2(dex.max(1)) + level > 25;
                if deaf {
                    self.msg("You feel soothing vibrations.");
                } else {
                    let what = match (do_spec, same) {
                        (true, true) => "produces a familiar, lilting melody",
                        (true, false) => "produces a lilting melody",
                        (false, true) => "twangs a familiar tune",
                        (false, false) => "twangs",
                    };
                    self.msg(format!("{} {what}.", capitalize(&your)));
                }
                if do_spec {
                    self.calm_nymphs(level * 3);
                }
            }
            "DRUM_OF_EARTHQUAKE" => {
                self.consume_charge(instr);
                self.msg("You produce a heavy, thunderous rolling!");
                self.msg(format!("The entire {} is shaking around you!", self.generic_level_name()));
                self.earthquake((level - 1) / 3 + 1);
                self.awaken_monsters(crate::geom::ROWNO * crate::geom::COLNO);
                let k = self.kind_of("DRUM_OF_EARTHQUAKE");
                self.w.discoveries.learn(k);
            }
            "LEATHER_DRUM" => {
                if !mundane {
                    if deaf {
                        self.msg("You pound on the drum.");
                    } else {
                        self.msg(format!("You beat a {}deafening row!", if same { "familiar " } else { "" }));
                        let t = self.rng().rn1(20, 30);
                        self.w.hero.props.add_timeout(Property::Deaf, t);
                    }
                } else {
                    let verb = if self.rng().rn2(2) != 0 {
                        "butcher"
                    } else if self.rng().rn2(2) != 0 {
                        "manage"
                    } else {
                        "pull off"
                    };
                    let beat = BEATS[self.rng().rn2(BEATS.len() as i32) as usize];
                    self.msg(format!("You {verb} {}.", crate::naming::an(beat)));
                }
                self.awaken_monsters(level * if mundane { 5 } else { 40 });
            }
            _ => {}
        }
    }

    /// A fire or frost horn's blast, once aimed.
    fn blow_horn(&mut self, instr: ObjectId, aim: Option<Aim>) {
        let frost = self.kind_id(instr) == "FROST_HORN";
        let Some(aim) = aim else {
            let name = self.your_obj(instr);
            self.msg(format!("{} vibrates.", capitalize(&name)));
            return;
        };
        if !matches!(aim, Aim::Myself) && !self.blind() {
            self.msg(format!("A {} blasts out of the horn!", if frost { "blast of frost" } else { "blast of fire" }));
        }
        self.beam(if frost { "COLD" } else { "FIRE" }, aim, Source::Wand);
        let k = self.kind_of(if frost { "FROST_HORN" } else { "FIRE_HORN" });
        self.w.discoveries.learn(k);
    }

    fn generic_level_name(&self) -> &'static str {
        let here = self.here();
        let name = self.w.dungeon.info(here.dungeon).map(|d| d.name.as_str()).unwrap_or("");
        match self.lvl().special.as_deref() {
            Some("astral") => "astral plane",
            Some("sanctum") => "sanctum",
            _ if name == "The Elemental Planes" => "plane",
            _ if self.lvl().flags.sokoban => "puzzle",
            _ if name == "Vlad's Tower" => "tower",
            _ => "dungeon",
        }
    }

    /// `onscary(0, 0, mtmp)`: who ignores frightening music.
    fn deaf_to_fear(&self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id) else { return true };
        let d = self.cat.monster(m.kind);
        d.id == "WIZARD_OF_YENDOR"
            || (d.has(MonFlag::Minion) && d.alignment > 0)
            || d.id == "ANGEL"
            || matches!(d.id.as_str(), "DEATH" | "PESTILENCE" | "FAMINE")
            || m.is_shopkeeper()
            || matches!(m.role, crate::entity::MonsterRole::Priest { .. })
    }

    /// `awaken_scare()`.
    fn awaken_scare(&mut self, id: MonsterId, scary: bool) {
        let Some(m) = self.mon(id) else { return };
        let mindless = self.cat.monster(m.kind).has(MonFlag::Mindless);
        if let Some(mm) = self.mon_mut(id) {
            mm.asleep = false;
            mm.frozen = 0;
        }
        if scary && !mindless && !self.monster_resists(id, 10) && !self.deaf_to_fear(id) {
            if let Some(mm) = self.mon_mut(id) {
                mm.flee = mm.flee.max(100);
            }
        }
    }

    fn monster_dist2(&self, id: MonsterId) -> i32 {
        self.mon(id).map_or(i32::MAX, |m| m.pos.dist2(self.w.hero.pos))
    }

    /// `awaken_monsters()`.
    fn awaken_monsters(&mut self, distance: i32) {
        for id in self.monsters_here() {
            let d = self.monster_dist2(id);
            if d < distance {
                self.awaken_scare(id, d < distance / 3);
            }
        }
    }

    /// `put_monsters_to_sleep()`.
    fn put_monsters_to_sleep(&mut self, distance: i32) {
        for id in self.monsters_here() {
            if self.monster_dist2(id) >= distance {
                continue;
            }
            let Some(m) = self.mon(id) else { continue };
            if self.cat.monster(m.kind).resists(Resist::Sleep) || self.monster_resists(id, 10) {
                continue;
            }
            let t = self.rng().d(10, 10);
            if let Some(mm) = self.mon_mut(id) {
                mm.frozen = (mm.frozen + t).min(127);
                mm.asleep = true;
            }
        }
    }

    /// `charm_snakes()`: snakes calm down but are not tamed.
    fn charm_snakes(&mut self, distance: i32) {
        for id in self.monsters_here() {
            let Some(m) = self.mon(id).cloned() else { continue };
            if self.cat.monster(m.kind).class != MonsterClass::Snake || !m.can_act() || self.monster_dist2(id) >= distance {
                continue;
            }
            let could_see = self.can_see_monster(id);
            if let Some(mm) = self.mon_mut(id) {
                mm.peaceful = true;
            }
            if self.can_see_monster(id) {
                let name = self.mon_nam(id);
                if !could_see {
                    self.msg(format!("You notice {}, swaying with the music.", crate::naming::an(&self.species_name(id))));
                } else {
                    self.msg(format!("{} freezes, then sways with the music{}.", capitalize(&name), if m.peaceful { "" } else { ", and now seems quieter" }));
                }
            }
        }
    }

    /// `calm_nymphs()`.
    fn calm_nymphs(&mut self, distance: i32) {
        for id in self.monsters_here() {
            let Some(m) = self.mon(id).cloned() else { continue };
            if self.cat.monster(m.kind).class != MonsterClass::Nymph || !m.can_act() || self.monster_dist2(id) >= distance {
                continue;
            }
            if let Some(mm) = self.mon_mut(id) {
                mm.asleep = false;
                mm.peaceful = true;
            }
            if self.can_see_monster(id) {
                self.msg(format!("{} listens cheerfully to the music, then seems quieter.", capitalize(&self.mon_nam(id))));
            }
        }
    }

    /// `awaken_soldiers()` for the hero's bugle.
    fn awaken_soldiers(&mut self, distance: i32) {
        let mut heard = false;
        for id in self.monsters_here() {
            let Some(m) = self.mon(id).cloned() else { continue };
            let d = self.cat.monster(m.kind);
            if d.has(MonFlag::Merc) && d.id != "GUARD" {
                if let Some(mm) = self.mon_mut(id) {
                    if !mm.is_tame() {
                        mm.peaceful = false;
                    }
                    mm.asleep = false;
                    mm.frozen = 0;
                }
                if self.can_see_monster(id) {
                    self.msg(format!("{} is now ready for battle!", capitalize(&self.mon_nam(id))));
                } else if !heard && !self.hero_has(Property::Deaf) {
                    heard = true;
                    self.msg("You hear the rattle of battle gear being readied.");
                }
            } else {
                let dist = self.monster_dist2(id);
                if dist < distance {
                    self.awaken_scare(id, dist < distance / 3);
                }
            }
        }
    }

    /// `charm_monsters()`: tame those that fail to resist; an angry
    /// shopkeeper calms down either way.
    fn charm_monsters(&mut self, distance: i32) {
        for id in self.monsters_here() {
            if self.monster_dist2(id) > distance {
                continue;
            }
            let shk = self.mon(id).is_some_and(|m| m.is_shopkeeper());
            if shk {
                if self.mon(id).is_some_and(|m| !m.peaceful) {
                    self.make_happy_shk(id);
                }
            } else if !self.monster_resists(id, 10) {
                self.tame_monster(id);
            }
        }
    }

    /// `do_earthquake()`: chasms open around the hero.
    fn earthquake(&mut self, force: i32) {
        let force = force.min(13);
        let hero = self.w.hero.pos;
        let hero_pit = self.lvl().trap_at(hero).is_some_and(|t| t.kind.is_pit());
        for x in (hero.x - force * 2).max(1)..=(hero.x + force * 2).min(crate::geom::COLNO - 1) {
            for y in (hero.y - force * 2).max(0)..=(hero.y + force * 2).min(crate::geom::ROWNO - 1) {
                let p = Pos::new(x, y);
                if let Some(m) = self.monster_at(p) {
                    self.wake_monster(m);
                    if self.mon(m).is_some_and(|mm| mm.peaceful && !mm.is_tame()) {
                        self.anger(m);
                    }
                }
                if self.rng().rn2(14 - force) != 0 {
                    continue;
                }
                let seen = self.can_see(p);
                let into = " into a chasm";
                match self.lvl().terrain(p) {
                    Terrain::Fountain => {
                        if seen {
                            self.msg(format!("The fountain falls{into}."));
                        }
                        self.chasm(p, hero_pit);
                    }
                    Terrain::Sink => {
                        if seen {
                            self.msg(format!("The kitchen sink falls{into}."));
                        }
                        self.chasm(p, hero_pit);
                    }
                    Terrain::Altar => {
                        let Some(a) = self.lvl().altar_at(p).map(|a| a.alignment) else { continue };
                        if self.lvl().special.as_deref() == Some("sanctum") || self.lvl().special.as_deref() == Some("astral") {
                            continue;
                        }
                        if seen {
                            let align = match a {
                                1 => "lawful",
                                0 => "neutral",
                                -1 => "chaotic",
                                _ => "unaligned",
                            };
                            self.msg(format!("The {align} altar falls{into}."));
                        }
                        self.lvl_mut().altars.retain(|x| x.pos != p);
                        self.chasm(p, hero_pit);
                    }
                    Terrain::Grave => {
                        if seen {
                            self.msg(format!("The headstone topples{into}."));
                        }
                        self.chasm(p, hero_pit);
                    }
                    Terrain::Throne => {
                        if seen {
                            self.msg(format!("The throne falls{into}."));
                        }
                        self.chasm(p, hero_pit);
                    }
                    Terrain::SecretCorridor => {
                        self.set_quake_terrain(p, Terrain::Corridor);
                        if seen {
                            self.msg("A secret corridor is revealed.");
                        }
                        self.chasm(p, hero_pit);
                    }
                    Terrain::Corridor | Terrain::Room => self.chasm(p, hero_pit),
                    Terrain::SecretDoor => {
                        if seen {
                            self.msg("A secret door is revealed.");
                        }
                        self.set_quake_terrain(p, Terrain::Door(DoorState::NoDoor));
                        if seen {
                            self.msg("The door collapses.");
                        }
                    }
                    Terrain::Door(DoorState::NoDoor) => self.chasm(p, hero_pit),
                    Terrain::Door(_) => {
                        self.set_quake_terrain(p, Terrain::Door(DoorState::NoDoor));
                        if seen {
                            self.msg("The door collapses.");
                        }
                    }
                    _ => {}
                }
            }
        }
        self.update_vision();
    }

    fn set_quake_terrain(&mut self, p: Pos, t: Terrain) {
        self.lvl_mut().set_terrain(p, t);
        self.event(crate::event::GameEvent::TerrainChanged { pos: p, terrain: t });
    }

    /// `do_pit()`: a pit opens at `p`; a boulder fills it, and whoever is
    /// there may fall in.
    fn chasm(&mut self, p: Pos, hero_pit: bool) {
        if self.lvl().trap_at(p).is_some_and(|t| matches!(t.kind, TrapKind::MagicPortal | TrapKind::VibratingSquare)) {
            return;
        }
        let hero = self.w.hero.pos;
        if !matches!(self.lvl().terrain(p), Terrain::Room | Terrain::Corridor | Terrain::Door(_)) {
            self.set_quake_terrain(p, Terrain::Room);
        }
        if let Some(b) = self.boulder_at(p) {
            if self.can_see(p) {
                self.msg(format!("KADOOM!  The boulder falls into a chasm{}!", if p == hero { " below you" } else { "" }));
            }
            self.destroy_object(b);
            self.lvl_mut().remove_trap(p);
            if let Some(m) = self.monster_at(p).and_then(|m| self.mon_mut(m)) {
                m.trapped = None;
            }
            return;
        }
        self.lvl_mut().add_trap(TrapKind::Pit, p);
        if let Some(t) = self.lvl_mut().trap_at_mut(p) {
            t.seen = true;
        }
        if let Some(m) = self.monster_at(p) {
            let Some(mm) = self.mon(m).cloned() else { return };
            let d = self.cat.monster(mm.kind).clone();
            if d.has(MonFlag::Fly) || d.has(MonFlag::Cling) {
                return;
            }
            let already = mm.trapped.is_some();
            if let Some(x) = self.mon_mut(m) {
                x.trapped = Some(TrapKind::Pit);
            }
            if !already {
                if self.can_see(p) {
                    self.msg(format!("{} falls into a chasm!", capitalize(&self.mon_nam(m))));
                } else if d.has(MonFlag::Humanoid) {
                    self.msg("You hear a scream!");
                }
            }
            let dmg = self.rng().rnd(if already { 4 } else { 6 });
            self.damage_monster(m, dmg, crate::combat::Killer::Hero);
        } else if p == hero {
            if self.levitating() || self.flying() {
                if !hero_pit {
                    self.msg("A chasm opens up under you!");
                    self.msg("You don't fall in!");
                }
            } else if !hero_pit || !self.w.hero.trapped.is_some_and(|(k, _)| k.is_pit()) {
                self.msg("You fall into a chasm!");
                let t = self.rng().rn1(6, 2);
                self.w.hero.trapped = Some((TrapKind::Pit, t));
                let d = self.rng().rnd(6);
                self.hurt_hero(d, "a fall into a chasm");
            } else {
                self.msg("You are jostled around violently!");
                let t = self.rng().rn1(6, 2);
                self.w.hero.trapped = Some((TrapKind::Pit, t));
                let d = self.rng().rnd(4);
                self.hurt_hero(d, "a chasm");
            }
        }
    }
}
