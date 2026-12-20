//! Engraving (`src/engrave.c`): what each stylus does, writing as an
//! occupation, reading, smudging, and Elbereth.

use nethack_content::{ObjectClass, Property};
use serde::{Deserialize, Serialize};

use crate::asks::PendingEffect;
use crate::command::{MenuOption, Prompt, PromptKind};
use crate::entity::Buc;
use crate::game::{Act, Game, Occupation, OccupationKind};
use crate::geom::{Pos, COLNO, ROWNO};
use crate::ids::ObjectId;
use crate::magic::effect_name;
use crate::naming::capitalize;
use crate::world::{EngraveKind, Engraving, Terrain};

/// Partial rubouts for engraving characters (`rubouts[]`).
const RUBOUTS: &[(char, &str)] = &[
    ('A', "^"),
    ('B', "Pb["),
    ('C', "("),
    ('D', "|)["),
    ('E', "|FL[_"),
    ('F', "|-"),
    ('G', "C("),
    ('H', "|-"),
    ('I', "|"),
    ('K', "|<"),
    ('L', "|_"),
    ('M', "|"),
    ('N', "|\\"),
    ('O', "C("),
    ('P', "F"),
    ('Q', "C("),
    ('R', "PF"),
    ('T', "|"),
    ('U', "J"),
    ('V', "/\\"),
    ('W', "V/\\"),
    ('Z', "/"),
    ('b', "|"),
    ('d', "c|"),
    ('e', "c"),
    ('g', "c"),
    ('h', "n"),
    ('j', "i"),
    ('k', "|"),
    ('l', "|"),
    ('m', "nr"),
    ('n', "r"),
    ('o', "c"),
    ('q', "c"),
    ('w', "v"),
    ('y', "v"),
    (':', "."),
    (';', ",:"),
    (',', "."),
    ('=', "-"),
    ('+', "-|"),
    ('*', "+"),
    ('@', "0"),
    ('0', "C("),
    ('1', "|"),
    ('6', "o"),
    ('7', "/"),
    ('8', "3o"),
];

/// Blades carve (`is_blade()`: dagger through saber skills).
const BLADE_SKILLS: &[&str] = &["P_DAGGER", "P_KNIFE", "P_SHORT_SWORD", "P_BROAD_SWORD", "P_LONG_SWORD", "P_TWO_HANDED_SWORD", "P_SABER"];

/// What `doengrave()` worked out before asking what to write.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngraveSetup {
    /// `None` for fingers.
    pub stylus: Option<ObjectId>,
    pub kind: EngraveKind,
    pub zapwand: bool,
    /// Printed once writing begins.
    pub post: String,
    pub doblind: bool,
    /// The old engraving goes once the new text is known.
    pub overwrite: bool,
    /// Set from the command, skipping the question.
    pub text: Option<String>,
}

impl Game {
    /// `surface()`.
    pub(crate) fn surface(&self, p: Pos) -> &'static str {
        let earth = self.lvl().special.as_deref() == Some("earth");
        match self.lvl().terrain(p) {
            Terrain::Air if self.lvl().special.as_deref() == Some("water") => "air bubble",
            Terrain::Air => "air",
            Terrain::Cloud => "cloud",
            Terrain::Pool | Terrain::Moat | Terrain::Water if self.w.hero.in_water && p == self.w.hero.pos => "bottom",
            Terrain::Pool | Terrain::Moat | Terrain::Water => "water",
            Terrain::Ice => "ice",
            Terrain::Lava => "lava",
            Terrain::Drawbridge => "bridge",
            Terrain::Altar => "altar",
            Terrain::Grave => "headstone",
            Terrain::Fountain => "fountain",
            Terrain::Stairs { .. } | Terrain::Ladder { .. } => "stairs",
            Terrain::Wall(_) | Terrain::SecretDoor => "wall",
            Terrain::Door(_) => "doorway",
            Terrain::Room | Terrain::Sink | Terrain::Throne if !earth => "floor",
            _ => "ground",
        }
    }

    /// `can_reach_floor()`.
    pub(crate) fn can_reach_floor(&self) -> bool {
        !self.levitating() || matches!(self.lvl().terrain(self.w.hero.pos), Terrain::Air)
    }

    /// `wipeout_text()`: degrade `cnt` characters.
    pub(crate) fn wipeout_text(&mut self, text: &str, cnt: i32) -> String {
        let mut chars: Vec<char> = text.chars().collect();
        if chars.is_empty() {
            return String::new();
        }
        for _ in 0..cnt {
            let nxt = self.rng().rn2(chars.len() as i32) as usize;
            let use_rubout = self.rng().rn2(4) != 0;
            let c = chars[nxt];
            if c == ' ' {
                continue;
            }
            if "?.,'`-|_".contains(c) {
                chars[nxt] = ' ';
                continue;
            }
            let rub = if use_rubout { RUBOUTS.iter().find(|(from, _)| *from == c) } else { None };
            chars[nxt] = match rub {
                Some((_, to)) => {
                    let to: Vec<char> = to.chars().collect();
                    to[self.rng().rn2(to.len() as i32) as usize]
                }
                None => '?',
            };
        }
        chars.into_iter().collect::<String>().trim_end().to_string()
    }

    /// `wipe_engr_at()`: dust smudges easily; carvings rarely; burns only
    /// on ice or by magic; headstones never.
    pub(crate) fn wipe_engraving_at(&mut self, p: Pos, cnt: i32, magical: bool) {
        let Some(e) = self.lvl().engraving_at(p).cloned() else { return };
        if e.kind == EngraveKind::Headstone {
            return;
        }
        let on_ice = self.lvl().terrain(p) == Terrain::Ice;
        if e.kind == EngraveKind::Burn && !on_ice && !(magical && self.rng().rn2(2) == 0) {
            return;
        }
        let mut cnt = cnt;
        if !matches!(e.kind, EngraveKind::Dust | EngraveKind::Blood) {
            cnt = if self.rng().rn2(1 + 50 / (cnt + 1)) != 0 { 0 } else { 1 };
        }
        let text = self.wipeout_text(&e.text, cnt);
        let text = text.trim_start().to_string();
        let lvl = self.lvl_mut();
        if text.is_empty() {
            lvl.engravings.retain(|x| x.pos != p);
        } else if let Some(x) = lvl.engravings.iter_mut().find(|x| x.pos == p) {
            x.text = text;
        }
    }

    /// `u_wipe_engr()`.
    pub(crate) fn wipe_engraving_here(&mut self, cnt: i32) {
        if self.can_reach_floor() {
            let here = self.w.hero.pos;
            self.wipe_engraving_at(here, cnt, false);
        }
    }

    /// `maybe_smudge_engr()`: walking scuffs both squares.
    pub(crate) fn smudge_engravings(&mut self, from: Pos, to: Pos) {
        if !self.can_reach_floor() || self.flying() {
            return;
        }
        for p in [from, to] {
            if self.lvl().engraving_at(p).is_some_and(|e| e.kind != EngraveKind::Headstone) {
                let n = self.rng().rnd(5);
                self.wipe_engraving_at(p, n, false);
            }
            if from == to {
                break;
            }
        }
    }

    fn make_engraving(&mut self, p: Pos, text: String, kind: EngraveKind) {
        let lvl = self.lvl_mut();
        lvl.engravings.retain(|e| e.pos != p);
        lvl.engravings.push(Engraving { pos: p, text, kind });
    }

    fn delete_engraving(&mut self, p: Pos) {
        self.lvl_mut().engravings.retain(|e| e.pos != p);
    }

    /// `sengr_at("Elbereth", x, y, TRUE)`: the whole text, not a headstone.
    pub(crate) fn elbereth_at(&self, p: Pos) -> bool {
        self.lvl().engraving_at(p).is_some_and(|e| e.kind != EngraveKind::Headstone && e.text.eq_ignore_ascii_case("Elbereth"))
    }

    pub(crate) fn hero_on_elbereth(&self) -> bool {
        self.elbereth_at(self.w.hero.pos)
    }

    /// `onscary()` for a written Elbereth under the hero.
    pub(crate) fn scared_by_elbereth(&self, id: crate::ids::MonsterId) -> bool {
        let Some(m) = self.mon(id) else { return false };
        let def = self.cat.monster(m.kind);
        let in_hell = self.w.dungeon.info(self.here().dungeon).is_some_and(|d| d.hellish);
        let immune = def.class == nethack_content::MonsterClass::Human
            || def.id == "MINOTAUR"
            || m.is_shopkeeper()
            || m.peaceful
            || matches!(m.role, crate::entity::MonsterRole::Priest { .. } | crate::entity::MonsterRole::Watchman)
            || def.generated(nethack_content::GenFlag::Unique) && def.has(nethack_content::MonFlag::Pname);
        !immune && !in_hell && self.hero_on_elbereth()
    }

    /// `setmangry()` when attacking from Elbereth: the engraving fades.
    pub(crate) fn hypocrite_check(&mut self, id: crate::ids::MonsterId) {
        let peaceful = self.mon(id).is_some_and(|m| m.peaceful);
        if !self.hero_on_elbereth() || !(peaceful || self.scared_by_elbereth(id)) {
            return;
        }
        self.msg("You feel like a hypocrite.");
        let loss = if self.w.hero.alignment_record > 5 { 5 } else { self.rng().rnd(5) };
        self.w.hero.alignment_record -= loss;
        if !self.blind() {
            self.msg("The engraving beneath you fades.");
        }
        let here = self.w.hero.pos;
        self.delete_engraving(here);
    }

    /// `read_engr_at()`.
    pub(crate) fn read_engraving_here(&mut self) {
        let here = self.w.hero.pos;
        let Some(e) = self.lvl().engraving_at(here).cloned() else { return };
        if e.text.is_empty() {
            return;
        }
        let blind = self.blind();
        let feel = self.can_reach_floor();
        let surface = self.surface(here);
        let ice = self.lvl().terrain(here) == Terrain::Ice;
        let line = match e.kind {
            EngraveKind::Dust if !blind => format!("Something is written here in the {}.", if ice { "frost" } else { "dust" }),
            EngraveKind::Engrave | EngraveKind::Headstone if !blind || feel => format!("Something is engraved here on the {surface}."),
            EngraveKind::Burn if !blind || feel => format!("Some text has been {} into the {surface} here.", if ice { "melted" } else { "burned" }),
            EngraveKind::Mark if !blind => format!("There's some graffiti on the {surface} here."),
            EngraveKind::Blood if !blind => "You see a message scrawled in blood here.".to_string(),
            _ => return,
        };
        self.msg(line);
        let end = if e.text.len() >= 2 && e.text.ends_with(['.', '!', '?']) { "" } else { "." };
        self.msg(format!("You {}: \"{}\"{end}", if blind { "feel the words" } else { "read" }, e.text));
    }

    /// `random_engraving()`: a rumor or engraving text, a little worn.
    fn random_engraving_text(&mut self) -> String {
        let text = if self.rng().rn2(4) == 0 {
            let lines: Vec<String> = self.data_file_lines("engrave.txt").into_iter().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).collect();
            self.rng().choose(&lines).cloned().unwrap_or_else(|| "Elbereth".into())
        } else {
            self.random_rumor()
        };
        let n = text.chars().count() as i32 / 4;
        self.wipeout_text(&text, n)
    }

    /// `E`: choose what to write with, then set up (`doengrave()`).
    pub(crate) fn engrave(&mut self, with: Option<char>, text: Option<String>) -> Act {
        if with.is_none() && !self.can_engrave_here() {
            return Act::Free;
        }
        let Some(letter) = with else {
            let mut options = vec![MenuOption { index: '-' as usize, object: None, label: "- your fingers".into() }];
            for &o in &self.w.hero.inventory {
                if let Some(l) = self.obj(o).and_then(|x| x.inv_letter) {
                    options.push(MenuOption { index: l as usize, object: Some(o), label: format!("{l} - {}", self.doname(o)) });
                }
            }
            return Act::Ask(Prompt { text: "What do you want to write with?".into(), kind: PromptKind::Menu { options, multiple: false } });
        };
        let stylus = if letter == '-' {
            None
        } else {
            match self.w.hero.inventory.iter().copied().find(|o| self.obj(*o).and_then(|x| x.inv_letter) == Some(letter)) {
                Some(o) => Some(o),
                None => return Act::Free,
            }
        };
        self.engrave_setup(stylus, text)
    }

    fn writer(&self, stylus: Option<ObjectId>) -> String {
        match stylus {
            Some(o) => self.your_obj(o),
            None => "your fingertip".into(),
        }
    }

    /// `u_can_engrave()`.
    fn can_engrave_here(&mut self) -> bool {
        let here = self.w.hero.pos;
        let t = self.lvl().terrain(here);
        let surface = self.surface(here);
        match t {
            Terrain::Lava | Terrain::Pool | Terrain::Moat | Terrain::Water | Terrain::Fountain => {
                self.msg(format!("You can't write on the {surface}!"));
                false
            }
            Terrain::Air | Terrain::Cloud => {
                self.msg(format!("You can't write in {}!", if t == Terrain::Cloud { "cloud vapor" } else { "thin air" }));
                false
            }
            Terrain::Stone | Terrain::Wall(_) | Terrain::Tree | Terrain::SecretCorridor | Terrain::SecretDoor | Terrain::IronBars | Terrain::DrawbridgeWall => {
                self.msg("You can't write here.");
                false
            }
            _ => true,
        }
    }

    fn engrave_setup(&mut self, stylus: Option<ObjectId>, text: Option<String>) -> Act {
        let here = self.w.hero.pos;
        let t = self.lvl().terrain(here);
        let surface = self.surface(here);
        if !self.can_engrave_here() {
            return Act::Free;
        }
        if self.w.hero.polymorph.as_ref().is_some_and(|f| self.cat.monster(f.kind).has(nethack_content::MonFlag::NoHands)) {
            self.msg("You can't even hold anything!");
            return Act::Free;
        }
        let weapon = self.w.hero.equipment.weapon;
        let tied = weapon.is_some_and(|w| self.welded(w) && self.otyp(w).is_some_and(|k| self.cat.object(k).big));
        if tied && stylus != weapon && stylus.is_none_or(|s| !self.w.hero.equipment.worn().contains(&s)) {
            self.msg("You have no free hand to write with!");
            return Act::Free;
        }
        let writer = self.writer(stylus);
        let def = stylus.and_then(|s| self.otyp(s)).map(|k| self.cat.object(k).clone());
        let is_wand = def.as_ref().is_some_and(|d| d.class == ObjectClass::Wand);
        let mut gestured = false;
        if !self.can_reach_floor() {
            if !is_wand {
                self.msg(format!("You can't reach the {surface}."));
                return Act::Free;
            }
            self.msg(format!("You gesture, with your wand, towards the {surface} below you."));
            gestured = true;
        }
        if t == Terrain::Altar {
            if !gestured {
                self.msg(format!("You make a motion towards the altar with {writer}."));
            }
            let here = self.w.hero.pos;
            self.altar_wrath(here);
            return Act::Free;
        }
        if t == Terrain::Grave && stylus.is_none() {
            self.msg("You would only make a small smudge on the headstone.");
            return Act::Free;
        }
        if t == Terrain::Grave && !self.lvl().cells.get(here).is_some_and(|c| c.disturbed) {
            self.disturb_grave(here);
            return Act::Free;
        }

        let oep = self.lvl().engraving_at(here).cloned();
        let mut setup = EngraveSetup { stylus, kind: EngraveKind::Dust, zapwand: false, post: String::new(), doblind: false, overwrite: false, text };
        if self.w.hero.polymorph.as_ref().is_some_and(|f| {
            let d = self.cat.monster(f.kind);
            matches!(d.class, nethack_content::MonsterClass::Demon | nethack_content::MonsterClass::Vampire)
        }) {
            setup.kind = EngraveKind::Blood;
        }
        let frosted = t == Terrain::Ice;
        let mut ptext = true;
        let mut delete_old = false;
        let mut teleport_old = false;
        let mut doknown = false;
        let mut new_text: Option<String> = None;
        let mut took = false;
        if let (Some(s), Some(d)) = (stylus, def.as_ref()) {
            let yname = capitalize(&self.your_obj(s));
            match d.class {
                ObjectClass::Ring | ObjectClass::Gem => {
                    if d.tough {
                        setup.kind = EngraveKind::Engrave;
                    }
                }
                ObjectClass::Armor if self.is_boots(s) => setup.kind = EngraveKind::Dust,
                ObjectClass::Armor | ObjectClass::Ball | ObjectClass::Rock => {
                    self.msg("You can't engrave with such a large object!");
                    ptext = false;
                }
                ObjectClass::Food | ObjectClass::Scroll | ObjectClass::Spbook => {
                    self.msg(format!("{yname} would get {}.", if frosted { "all frosty" } else { "too dirty" }));
                    ptext = false;
                }
                ObjectClass::Wand => {
                    let spe = self.obj(s).map_or(0, |o| o.spe);
                    self.usage_fee(s, false);
                    if self.use_charge(s) {
                        if self.obj(s).is_some_and(|o| o.buc == Buc::Cursed) && self.rng().rn2(100) == 0 {
                            self.wand_explodes(s, spe);
                            return Act::Took;
                        }
                        setup.zapwand = true;
                        if !self.can_reach_floor() {
                            ptext = false;
                        }
                        let effect = effect_name(&d.id).to_string();
                        let known = self.w.discoveries.known.contains(&d_kind(self, s));
                        let blind = self.blind();
                        match effect.as_str() {
                            "LIGHT" | "SECRET_DOOR_DETECTION" | "CREATE_MONSTER" | "ENLIGHTENMENT" => {
                                if self.no_direction_effect(&effect) {
                                    self.learn_type(s);
                                }
                            }
                            "WISHING" => {
                                if self.luck() + self.rng().rn2(5) < 0 {
                                    self.msg("Unfortunately, nothing happens.");
                                } else {
                                    self.request_wish();
                                }
                            }
                            "STRIKING" => setup.post = "The wand unsuccessfully fights your attempt to write!".into(),
                            "SLOW_MONSTER" if !blind => setup.post = format!("The bugs on the {surface} slow down!"),
                            "SPEED_MONSTER" if !blind => setup.post = format!("The bugs on the {surface} speed up!"),
                            "POLYMORPH" => {
                                if let Some(old) = &oep {
                                    if !blind {
                                        const KINDS: [EngraveKind; 5] =
                                            [EngraveKind::Dust, EngraveKind::Engrave, EngraveKind::Burn, EngraveKind::Mark, EngraveKind::Blood];
                                        setup.kind = KINDS[self.rng().rn2(5) as usize];
                                        new_text = Some(self.random_engraving_text());
                                    } else {
                                        setup.kind = old.kind;
                                        new_text = Some(self.wipeout_text(&old.text, old.text.len() as i32));
                                    }
                                    delete_old = true;
                                }
                            }
                            "MAGIC_MISSILE" if !blind => setup.post = format!("The {surface} is riddled by bullet holes!"),
                            "SLEEP" | "DEATH" if !blind => setup.post = format!("The bugs on the {surface} stop moving!"),
                            "COLD" | "CANCELLATION" | "MAKE_INVISIBLE" | "TELEPORTATION" => {
                                if effect == "COLD" && !blind {
                                    setup.post = "A few ice cubes drop from the wand.".into();
                                }
                                let erases = oep.as_ref().is_some_and(|o| {
                                    o.kind != EngraveKind::Headstone && (effect != "COLD" || o.kind == EngraveKind::Burn)
                                });
                                if erases {
                                    if !blind {
                                        self.msg(format!("The engraving on the {surface} vanishes!"));
                                    }
                                    if effect == "TELEPORTATION" {
                                        teleport_old = true;
                                    } else {
                                        delete_old = true;
                                    }
                                }
                            }
                            "DIGGING" => {
                                setup.kind = EngraveKind::Engrave;
                                if !known {
                                    self.msg(format!("This {} is a wand of digging!", self.xname(s)));
                                    doknown = true;
                                }
                                setup.post = if blind {
                                    "You hear drilling!".into()
                                } else if t == Terrain::Grave {
                                    "Chips fly out from the headstone.".into()
                                } else if frosted {
                                    "Ice chips fly up from the ice surface!".into()
                                } else if t == Terrain::Drawbridge {
                                    "Splinters fly up from the bridge.".into()
                                } else {
                                    "Gravel flies up from the floor.".into()
                                };
                            }
                            "FIRE" => {
                                setup.kind = EngraveKind::Burn;
                                if !known {
                                    self.msg(format!("This {} is a wand of fire!", self.xname(s)));
                                    doknown = true;
                                }
                                setup.post = if blind { "You feel the wand heat up." } else { "Flames fly from the wand." }.into();
                            }
                            "LIGHTNING" => {
                                setup.kind = EngraveKind::Burn;
                                if !known {
                                    self.msg(format!("This {} is a wand of lightning!", self.xname(s)));
                                    doknown = true;
                                }
                                if blind {
                                    setup.post = "You hear crackling!".into();
                                } else {
                                    setup.post = "Lightning arcs from the wand.".into();
                                    setup.doblind = true;
                                }
                            }
                            _ => {}
                        }
                    } else {
                        ptext = false;
                        took = true;
                        if self.can_reach_floor() {
                            if spe < 0 {
                                setup.zapwand = true;
                            } else {
                                self.msg("The wand is too worn out to engrave.");
                            }
                        }
                    }
                }
                ObjectClass::Weapon => {
                    let art = self.obj(s).and_then(|o| o.artifact).map(|a| self.cat.artifact(a).id.clone());
                    if art.as_deref() == Some("FIRE_BRAND") {
                        setup.kind = EngraveKind::Burn;
                    } else if d.skill.as_deref().is_some_and(|k| BLADE_SKILLS.contains(&k)) {
                        if self.welded(s) {
                            self.msg(format!("{yname} can only scratch the {surface}."));
                        } else if self.obj(s).is_some_and(|o| o.spe <= -3) {
                            self.msg(format!("{yname} {} too dull for engraving.", if self.obj(s).is_some_and(|o| o.quantity > 1) { "are" } else { "is" }));
                        } else {
                            setup.kind = EngraveKind::Engrave;
                        }
                    }
                }
                ObjectClass::Tool => {
                    if self.w.hero.equipment.blindfold == Some(s) {
                        self.msg("That is a bit difficult to engrave with, don't you think?");
                        return Act::Free;
                    }
                    match d.id.as_str() {
                        "MAGIC_MARKER" => {
                            if self.obj(s).is_some_and(|o| o.spe <= 0) {
                                self.msg("Your marker has dried out.");
                            } else {
                                setup.kind = EngraveKind::Mark;
                            }
                        }
                        "TOWEL" => {
                            ptext = false;
                            took = true;
                            match &oep {
                                Some(o) if matches!(o.kind, EngraveKind::Dust | EngraveKind::Blood | EngraveKind::Mark) => {
                                    if self.blind() {
                                        self.msg(format!("{yname} gets {}.", if frosted { "frosty" } else { "dusty" }));
                                    } else {
                                        self.msg("You wipe out the message here.");
                                    }
                                    delete_old = true;
                                }
                                Some(_) => self.msg(format!("{yname} can't wipe out this engraving.")),
                                None => self.msg(format!("{yname} gets {}.", if frosted { "frosty" } else { "dusty" })),
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }

        if t == Terrain::Grave {
            if setup.kind == EngraveKind::Engrave {
                setup.kind = EngraveKind::Headstone;
            } else {
                setup.kind = EngraveKind::Dust;
                delete_old = false;
                teleport_old = false;
                new_text = None;
            }
        }
        if doknown {
            if let Some(s) = stylus {
                self.learn_type(s);
            }
        }
        if teleport_old {
            if let Some(mut e) = self.lvl().engraving_at(here).cloned() {
                self.delete_engraving(here);
                for _ in 0..200 {
                    let p = Pos::new(self.rng().rn1(COLNO - 3, 2), self.rng().rn2(ROWNO));
                    if self.lvl().terrain(p).is_floor() && self.lvl().engraving_at(p).is_none() {
                        e.pos = p;
                        self.lvl_mut().engravings.push(e);
                        break;
                    }
                }
            }
        }
        if delete_old {
            self.delete_engraving(here);
        }
        if let Some(text) = new_text {
            let blind = self.blind();
            self.make_engraving(here, text.clone(), setup.kind);
            if !blind {
                self.msg(format!("The engraving now reads: \"{text}\"."));
            }
            ptext = false;
        }
        if setup.zapwand {
            if let Some(s) = stylus.filter(|s| self.obj(*s).is_some_and(|o| o.spe < 0)) {
                let blind = self.blind();
                self.msg(format!("{} {}turns to dust.", capitalize(&format!("the {}", self.xname(s))), if blind { "" } else { "glows violently, then " }));
                if t != Terrain::Grave {
                    self.msg(format!("You are not going to get anywhere trying to write in the {} with your dust.", if frosted { "frost" } else { "dust" }));
                }
                self.destroy_object(s);
                setup.stylus = None;
                ptext = false;
            }
        }
        if !ptext {
            if is_wand && !self.can_reach_floor() {
                self.msg(format!("The wand does nothing more, and the tip of the wand can't reach the {surface}."));
            }
            return Act::Took;
        }
        if setup.zapwand {
            took = true;
        }
        let _ = took;

        let Some(old) = self.lvl().engraving_at(here).cloned() else {
            self.ask_engraving_text(setup);
            return Act::Took;
        };
        let blind = self.blind();
        if setup.kind == EngraveKind::Headstone {
            self.ask_engraving_text(setup);
        } else if setup.kind == old.kind && (!blind || matches!(old.kind, EngraveKind::Burn | EngraveKind::Engrave)) {
            let prompt = Prompt { text: "Do you want to add to the current engraving?".into(), kind: PromptKind::YesNo };
            self.ask(prompt, PendingEffect::EngraveAdd(setup));
        } else {
            self.engrave_replacing(setup, old);
        }
        Act::Took
    }

    /// The "no, don't add" branch of `doengrave()`.
    fn engrave_replacing(&mut self, mut setup: EngraveSetup, old: Engraving) {
        let here = self.w.hero.pos;
        let blind = self.blind();
        let frosted = self.lvl().terrain(here) == Terrain::Ice;
        let surface = self.surface(here);
        if matches!(old.kind, EngraveKind::Dust | EngraveKind::Blood | EngraveKind::Mark) {
            if !blind {
                let how = match old.kind {
                    EngraveKind::Dust if frosted => "written in the frost",
                    EngraveKind::Dust => "written in the dust",
                    EngraveKind::Blood => "scrawled in blood",
                    _ => "written",
                };
                self.msg(format!("You wipe out the message that was {how} here."));
                self.delete_engraving(here);
            } else {
                setup.overwrite = true;
            }
        } else if matches!(setup.kind, EngraveKind::Dust | EngraveKind::Mark | EngraveKind::Blood) {
            let how = if old.kind == EngraveKind::Burn { if frosted { "melted into" } else { "burned into" } } else { "engraved in" };
            self.msg(format!("You cannot wipe out the message that is {how} the {surface} here."));
            return;
        } else {
            if !blind || self.can_reach_floor() {
                self.msg("You will overwrite the current message.");
            }
            setup.overwrite = true;
        }
        self.ask_engraving_text(setup);
    }

    /// Tell the hero what is going on and ask what to write.
    fn ask_engraving_text(&mut self, setup: EngraveSetup) {
        let here = self.w.hero.pos;
        let frosted = self.lvl().terrain(here) == Terrain::Ice;
        let adding = self.lvl().engraving_at(here).is_some() && !setup.overwrite;
        let (verb, eloc) = match setup.kind {
            EngraveKind::Dust => (if adding { "add to the writing in" } else { "write in" }, if frosted { "frost" } else { "dust" }),
            EngraveKind::Headstone => (if adding { "add to the epitaph on" } else { "engrave on" }, self.surface(here)),
            EngraveKind::Engrave => (if adding { "add to the engraving in" } else { "engrave in" }, self.surface(here)),
            EngraveKind::Burn => (
                match (adding, frosted) {
                    (true, true) => "add to the text melted into",
                    (true, false) => "add to the text burned into",
                    (false, true) => "melt into",
                    (false, false) => "burn into",
                },
                self.surface(here),
            ),
            EngraveKind::Mark => (if adding { "add to the graffiti on" } else { "scribble on" }, self.surface(here)),
            EngraveKind::Blood => (if adding { "add to the scrawl on" } else { "scrawl on" }, self.surface(here)),
        };
        match setup.stylus {
            Some(s) => {
                let one = if setup.kind == EngraveKind::Engrave && self.obj(s).is_some_and(|o| o.quantity > 1) { "1 of " } else { "" };
                self.msg(format!("You {verb} the {eloc} with {one}{}.", self.doname(s)));
            }
            None => self.msg(format!("You {verb} the {eloc} with your fingertip.")),
        }
        if let Some(text) = setup.text.clone() {
            self.begin_engraving(setup, Some(text));
            return;
        }
        let prompt = Prompt { text: format!("What do you want to {verb} the {eloc} here?"), kind: PromptKind::Text };
        self.ask(prompt, PendingEffect::EngraveText(setup));
    }

    /// Answers to the engraving questions.
    pub(crate) fn resolve_engraving(&mut self, effect: PendingEffect, answer: Option<crate::command::Choice>) {
        use crate::command::Choice;
        match effect {
            PendingEffect::EngraveAdd(setup) => match answer {
                Some(Choice::Yes) => self.ask_engraving_text(setup),
                Some(Choice::No) => {
                    let here = self.w.hero.pos;
                    match self.lvl().engraving_at(here).cloned() {
                        Some(old) => self.engrave_replacing(setup, old),
                        None => self.ask_engraving_text(setup),
                    }
                }
                _ => self.msg("Never mind."),
            },
            PendingEffect::EngraveText(setup) => {
                let text = match answer {
                    Some(Choice::Text(t)) => Some(t),
                    _ => None,
                };
                self.begin_engraving(setup, text);
            }
            _ => {}
        }
    }

    /// The text is known: garble it as the hero's state demands and start
    /// writing.
    fn begin_engraving(&mut self, setup: EngraveSetup, text: Option<String>) {
        let text = text.map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
        let len = text.chars().filter(|c| *c != ' ').count();
        if len == 0 {
            if setup.zapwand {
                if !self.blind() {
                    if let Some(s) = setup.stylus {
                        self.msg(format!("{} glows, then fades.", capitalize(&format!("the {}", self.xname(s)))));
                    }
                }
                self.effect_took = true;
            } else {
                self.msg("Never mind.");
            }
            return;
        }
        let blind = self.blind();
        let confused = self.hero_has(Property::Confusion);
        let stunned = self.hero_has(Property::Stunned);
        let halluc = self.hero_has(Property::Halluc);
        let mut chars: Vec<char> = text.chars().collect();
        for c in chars.iter_mut() {
            if *c == ' ' {
                continue;
            }
            let dust = matches!(setup.kind, EngraveKind::Dust | EngraveKind::Blood);
            let garbled = (dust && self.rng().rn2(25) == 0)
                || (blind && self.rng().rn2(11) == 0)
                || (confused && self.rng().rn2(7) == 0)
                || (stunned && self.rng().rn2(4) == 0)
                || (halluc && self.rng().rn2(2) == 0);
            if garbled {
                *c = char::from(b' ' + self.rng().rnd(94) as u8);
            }
        }
        let here = self.w.hero.pos;
        if setup.overwrite {
            self.delete_engraving(here);
        }
        let text: String = chars.into_iter().collect();
        self.w.occupation = Some(Occupation {
            kind: OccupationKind::Engraving { text, next: 0, stylus: setup.stylus, kind: setup.kind, pos: here, actions: 0 },
            turns_left: 1000,
        });
        if !setup.post.is_empty() {
            self.msg(setup.post.clone());
        }
        if setup.doblind && !self.hero_has(Property::Blinded) {
            self.msg("You are blinded by the flash!");
            let t = self.rng().rnd(50);
            self.w.hero.props.add_timeout(Property::Blinded, t);
        }
        if self.engrave_tick() {
            self.w.occupation = None;
        }
        self.effect_took = true;
    }

    /// One action of writing (`engrave()`). Returns true when finished.
    pub(crate) fn engrave_tick(&mut self) -> bool {
        let Some(Occupation { kind: OccupationKind::Engraving { text, next, stylus, kind, pos, actions }, .. }) = self.w.occupation.clone() else {
            return true;
        };
        if pos != self.w.hero.pos || stylus.is_some_and(|s| !self.carried(s)) {
            self.msg("You are unable to continue engraving.");
            return true;
        }
        let def = stylus.and_then(|s| self.otyp(s)).map(|k| self.cat.object(k).clone());
        let carving = matches!(kind, EngraveKind::Engrave | EngraveKind::Headstone);
        let cursed = stylus.and_then(|s| self.obj(s)).is_some_and(|o| o.buc == Buc::Cursed);
        let dulling = carving && def.as_ref().is_some_and(|d| d.class == ObjectClass::Weapon && (d.id != "ATHAME" || cursed));
        let marker = kind == EngraveKind::Mark && def.as_ref().is_some_and(|d| d.id == "MAGIC_MARKER");
        let actions = actions + 1;
        let firsttime = actions == 1;
        let spe = stylus.and_then(|s| self.obj(s)).map_or(0, |o| o.spe);
        let rate = if carving && def.as_ref().is_some_and(|d| dulling || matches!(d.class, ObjectClass::Ring | ObjectClass::Gem)) {
            1
        } else if marker {
            (spe * 2).min(10)
        } else {
            10
        };
        let chars: Vec<char> = text.chars().collect();
        let mut endc = next;
        let mut i = rate;
        while endc < chars.len() && i > 0 {
            if chars[endc] != ' ' {
                i -= 1;
            }
            endc += 1;
        }
        let mut truncate = false;
        let mut stylus = stylus;
        if dulling {
            let s = stylus.expect("dulling stylus");
            let name = capitalize(&self.your_obj(s));
            if self.obj(s).is_some_and(|o| o.quantity > 1) {
                if firsttime {
                    self.msg(format!("One of {} gets dull.", self.your_obj(s)));
                }
                let one = self.split_object(s, 1);
                let held = self.give_hero(one);
                stylus = Some(held);
            } else if firsttime {
                self.msg(format!("{name} gets dull."));
            }
            let s = stylus.expect("stylus");
            if actions % 2 == 1 {
                if self.obj(s).is_some_and(|o| o.spe <= -3) {
                    truncate = true;
                } else if endc < chars.len() || actions == 1 {
                    if let Some(o) = self.obj_mut(s) {
                        o.spe -= 1;
                    }
                }
            }
        } else if marker {
            let s = stylus.expect("marker");
            let mut ink = (rate / 2).max(1);
            if spe < ink {
                ink = spe;
                truncate = true;
            }
            if let Some(o) = self.obj_mut(s) {
                o.spe -= ink;
            }
            if self.obj(s).is_some_and(|o| o.spe == 0) {
                self.msg("Your marker dries out.");
                truncate = true;
            }
        }
        let ice = self.lvl().terrain(pos) == Terrain::Ice;
        let finish = match kind {
            EngraveKind::Dust => if ice { "writing in the frost" } else { "writing in the dust" },
            EngraveKind::Engrave | EngraveKind::Headstone => "engraving",
            EngraveKind::Burn => if ice { "melting your message into the ice" } else { "burning your message into the floor" },
            EngraveKind::Mark => "defacing the dungeon",
            EngraveKind::Blood => "scrawling",
        };
        let mut text = text;
        if truncate && endc < chars.len() {
            text = chars[..endc].iter().collect();
            self.msg(format!("You are only able to write \"{text}\"."));
        } else {
            truncate = false;
        }
        let existing = self.lvl().engraving_at(pos).map(|e| e.text.clone()).unwrap_or_default();
        let piece: String = chars[next..endc].iter().collect();
        self.make_engraving(pos, format!("{existing}{piece}"), kind);
        let done = endc >= text.chars().count();
        if done {
            if truncate {
                self.msg("You cannot write any more.");
            } else if !firsttime {
                self.msg(format!("You finish {finish}."));
            }
            return true;
        }
        if let Some(Occupation { kind: OccupationKind::Engraving { next: n, actions: a, stylus: st, text: tx, .. }, .. }) = self.w.occupation.as_mut() {
            *n = endc;
            *a = actions;
            *st = stylus;
            *tx = text;
        }
        false
    }

    /// Footwear makes dust marks rather than engravings.
    fn is_boots(&self, id: ObjectId) -> bool {
        self.otyp(id).is_some_and(|k| self.cat.object(k).armor == Some(nethack_content::ArmorCategory::Boots))
    }
}

fn d_kind(g: &Game, id: ObjectId) -> nethack_content::ObjectKind {
    g.otyp(id).expect("stylus")
}
