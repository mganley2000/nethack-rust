//! New game setup (`newgame()`, `u_init()`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nethack_content::{Blessing, Catalog, ObjectClass, Property, StartingItem};
use serde::{Deserialize, Serialize};

use super::{Game, GameFlags, TurnOutcome, World, NORMAL_SPEED};
use crate::command::TurnState;
use crate::entity::Buc;
use crate::geom::Grid;
use crate::hero::{Alignment, Equipment, Gender, Hero, KnownSpell, Properties, QuestStatus};
use crate::identify::Discoveries;
use crate::ids::{ObjectId, Store};
use crate::rng::Rng;
use crate::world::{Dungeon, DungeonSpec, LevelKey};

/// Character and world options for a new game. Unset choices are random.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewGame {
    pub seed: u64,
    pub name: String,
    pub role: Option<String>,
    pub race: Option<String>,
    pub gender: Option<Gender>,
    pub alignment: Option<Alignment>,
    /// NetHack's `dat/` directory for `dungeon.lua` and special levels.
    /// Without it the dungeon has ordinary levels only.
    pub data_dir: Option<PathBuf>,
    pub pet: bool,
    /// Bones from earlier games (see [`crate::save::load_bones_dir`]).
    #[serde(default)]
    pub bones: Vec<crate::save::Bones>,
}

impl Default for NewGame {
    fn default() -> Self {
        NewGame {
            seed: 1,
            name: "Agent".into(),
            role: None,
            race: None,
            gender: None,
            alignment: None,
            data_dir: default_data_dir(),
            pet: true,
            bones: Vec::new(),
        }
    }
}

/// `dat/` of the source tree this crate was built from, if present.
pub fn default_data_dir() -> Option<PathBuf> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../dat");
    data_dir_if_valid(&p)
}

/// True when `path` looks like a NetHack `dat/` tree (`dungeon.lua` present).
pub fn data_dir_if_valid(path: &Path) -> Option<PathBuf> {
    path.join("dungeon.lua").is_file().then(|| path.to_path_buf())
}

/// Where to load Lua level data from at runtime.
///
/// Order: explicit `--datadir`, `NETHACK_DAT`, `./dat` from cwd, `./dat` next
/// to the running executable, then [`default_data_dir()`] (dev builds).
pub fn resolve_data_dir(explicit: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return data_dir_if_valid(&p);
    }
    if let Ok(v) = std::env::var("NETHACK_DAT") {
        if let Some(p) = data_dir_if_valid(Path::new(&v)) {
            return Some(p);
        }
    }
    if let Some(p) = data_dir_if_valid(Path::new("dat")) {
        return Some(p);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            if let Some(p) = data_dir_if_valid(&parent.join("dat")) {
                return Some(p);
            }
        }
    }
    default_data_dir()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameError {
    UnknownRole(String),
    UnknownRace(String),
    InvalidCombination(String),
    Data(String),
}

impl std::fmt::Display for GameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GameError::UnknownRole(r) => write!(f, "unknown role {r}"),
            GameError::UnknownRace(r) => write!(f, "unknown race {r}"),
            GameError::InvalidCombination(s) => write!(f, "invalid character: {s}"),
            GameError::Data(s) => write!(f, "data error: {s}"),
        }
    }
}

impl std::error::Error for GameError {}

#[cfg(test)]
mod data_dir_tests {
    use super::*;

    #[test]
    fn resolve_finds_repo_dat_when_built_from_source() {
        let Some(dat) = default_data_dir() else { return };
        assert!(dat.join("dungeon.lua").is_file());
        assert_eq!(resolve_data_dir(None), Some(dat));
    }
}

/// Race-based starting inventory substitutions (`inv_subs[]`).
const INV_SUBS: &[(&str, &str, &str)] = &[
    ("elf", "DAGGER", "ELVEN_DAGGER"),
    ("elf", "SPEAR", "ELVEN_SPEAR"),
    ("elf", "SHORT_SWORD", "ELVEN_SHORT_SWORD"),
    ("elf", "BOW", "ELVEN_BOW"),
    ("elf", "ARROW", "ELVEN_ARROW"),
    ("elf", "HELMET", "ELVEN_LEATHER_HELM"),
    ("elf", "CLOAK_OF_DISPLACEMENT", "ELVEN_CLOAK"),
    ("elf", "CRAM_RATION", "LEMBAS_WAFER"),
    ("orc", "DAGGER", "ORCISH_DAGGER"),
    ("orc", "SPEAR", "ORCISH_SPEAR"),
    ("orc", "SHORT_SWORD", "ORCISH_SHORT_SWORD"),
    ("orc", "BOW", "ORCISH_BOW"),
    ("orc", "ARROW", "ORCISH_ARROW"),
    ("orc", "HELMET", "ORCISH_HELM"),
    ("orc", "SMALL_SHIELD", "ORCISH_SHIELD"),
    ("orc", "RING_MAIL", "ORCISH_RING_MAIL"),
    ("orc", "CHAIN_MAIL", "ORCISH_CHAIN_MAIL"),
    ("dwarf", "SPEAR", "DWARVISH_SPEAR"),
    ("dwarf", "SHORT_SWORD", "DWARVISH_SHORT_SWORD"),
    ("dwarf", "HELMET", "DWARVISH_IRON_HELM"),
    ("dwarf", "DAGGER", "DWARVISH_SHORT_SWORD"),
    ("gnome", "BOW", "CROSSBOW"),
    ("gnome", "ARROW", "CROSSBOW_BOLT"),
];

/// `nocreate`..`nocreate4`: random kit items that would duplicate or
/// combine too well with one already given.
#[derive(Default)]
struct NoCreate([Option<String>; 4]);

/// Intrinsics a role or race has from experience level 1 (`attrib.c`).
fn starting_intrinsics(role: &str, race: &str) -> Vec<Property> {
    let mut v = match role {
        "Archeologist" => vec![Property::Fast],
        "Barbarian" => vec![Property::PoisonRes],
        "Healer" => vec![Property::PoisonRes],
        "Monk" => vec![Property::Fast, Property::SleepRes, Property::SeeInvis],
        "Ranger" => vec![Property::Searching],
        "Rogue" => vec![Property::Stealth],
        "Samurai" => vec![Property::Fast],
        "Valkyrie" => vec![Property::ColdRes, Property::Stealth],
        _ => vec![],
    };
    v.extend(match race {
        "elf" => vec![Property::Infravision, Property::SleepRes],
        "dwarf" | "gnome" => vec![Property::Infravision],
        "orc" => vec![Property::Infravision, Property::PoisonRes],
        _ => vec![],
    });
    v
}

impl Game {
    pub fn new(cfg: NewGame, cat: Arc<Catalog>) -> Result<(Game, TurnOutcome), GameError> {
        let mut rng = Rng::new(cfg.seed);

        let role_idx = match &cfg.role {
            Some(r) => cat
                .roles
                .iter()
                .position(|x| x.name.eq_ignore_ascii_case(r) || x.filecode.eq_ignore_ascii_case(r))
                .ok_or_else(|| GameError::UnknownRole(r.clone()))?,
            None => rng.rn2(cat.roles.len() as i32) as usize,
        };
        let role = cat.roles[role_idx].clone();
        let race_idx = match &cfg.race {
            Some(r) => {
                let i = cat
                    .races
                    .iter()
                    .position(|x| x.noun.eq_ignore_ascii_case(r) || x.filecode.eq_ignore_ascii_case(r))
                    .ok_or_else(|| GameError::UnknownRace(r.clone()))?;
                if !role.allows_race(&cat.races[i].noun) {
                    return Err(GameError::InvalidCombination(format!("{} cannot be {}", role.name, r)));
                }
                i
            }
            None => {
                let ok: Vec<usize> = (0..cat.races.len()).filter(|i| role.allows_race(&cat.races[*i].noun)).collect();
                *rng.choose(&ok).ok_or_else(|| GameError::InvalidCombination("no race fits role".into()))?
            }
        };
        let race = cat.races[race_idx].clone();
        let gender = cfg.gender.unwrap_or_else(|| {
            if role.allowed_genders.iter().any(|g| g == "female") && !role.allowed_genders.iter().any(|g| g == "male") {
                Gender::Female
            } else if !role.allowed_genders.iter().any(|g| g == "female") {
                Gender::Male
            } else if rng.rn2(2) == 0 {
                Gender::Male
            } else {
                Gender::Female
            }
        });
        let allowed_aligns: Vec<Alignment> = role
            .allowed_alignments
            .iter()
            .filter(|a| race.allowed_alignments.contains(a))
            .filter_map(|a| Alignment::from_name(a))
            .collect();
        let alignment = match cfg.alignment {
            Some(a) if allowed_aligns.contains(&a) => a,
            Some(a) => return Err(GameError::InvalidCombination(format!("{} {} cannot be {}", race.noun, role.name, a.name()))),
            None => *rng.choose(&allowed_aligns).ok_or_else(|| GameError::InvalidCombination("no alignment fits".into()))?,
        };

        let specs = match &cfg.data_dir {
            Some(dir) => crate::lua::load_dungeon_specs(dir).map_err(GameError::Data)?,
            None => DungeonSpec::builtin(),
        };
        let dungeon = Dungeon::generate(&specs, &mut rng, &role.filecode);
        let discoveries = Discoveries::new(&cat, &mut rng);

        // init_attr(): distribute 75 points over the role's base by its weights.
        let mut attrs = role.attr_base;
        let mut points = 75 - attrs.iter().sum::<i32>();
        let mut tries = 0;
        while points > 0 && tries < 1000 {
            tries += 1;
            let total: i32 = role.attr_dist.iter().sum();
            let mut x = rng.rn2(total.max(1));
            let mut i = 0;
            while i < 5 && x >= role.attr_dist[i] {
                x -= role.attr_dist[i];
                i += 1;
            }
            if attrs[i] >= race.attr_max[i] {
                continue;
            }
            attrs[i] += 1;
            points -= 1;
        }
        // `newhp()`: no Constitution adjustment for initial hit points.
        let hp = role.hp.init_fix
            + race.hp.init_fix
            + if role.hp.init_rnd > 0 { rng.rnd(role.hp.init_rnd) } else { 0 }
            + if race.hp.init_rnd > 0 { rng.rnd(race.hp.init_rnd) } else { 0 };
        let pw = role.energy.init_fix
            + race.energy.init_fix
            + if role.energy.init_rnd > 0 { rng.rnd(role.energy.init_rnd) } else { 0 }
            + if race.energy.init_rnd > 0 { rng.rnd(race.energy.init_rnd) } else { 0 };

        let mut props = Properties::default();
        for p in starting_intrinsics(&role.name, &race.noun) {
            props.intrinsic.insert(p);
        }

        let pantheon = if role.gods.iter().all(|g| g.is_empty()) {
            let others: Vec<usize> = (0..cat.roles.len()).filter(|i| cat.roles[*i].gods.iter().all(|g| !g.is_empty())).collect();
            *rng.choose(&others).unwrap_or(&role_idx)
        } else {
            role_idx
        };
        let start = LevelKey::new(0, 1);
        let hero = Hero {
            pantheon,
            artifact_gifts: 0,
            skills: Default::default(),
            punished: None,
            name: cfg.name.clone(),
            role: role_idx,
            race: race_idx,
            gender,
            alignment,
            alignment_record: role.initial_alignment_record.max(0),
            level: start,
            pos: crate::geom::Pos::new(1, 1),
            attrs,
            attr_max: attrs,
            hp: hp.max(1),
            hpmax: hp.max(1),
            pw: pw.max(0),
            pwmax: pw.max(0),
            xlevel: 1,
            exp: 0,
            nutrition: 900,
            luck: 0,
            god_anger: 0,
            prayer_timeout: 300,
            movement: NORMAL_SPEED,
            inventory: Vec::new(),
            equipment: Equipment::default(),
            props,
            polymorph: None,
            spells: Vec::new(),
            trapped: None,
            held_by: None,
            quest: QuestStatus::NotStarted,
            protection: 0,
            spell_prot_time: 0,
            spell_prot_interval: 0,
            blessed_ac: 0,
            encumbrance_warned: 0,
            kills: 0,
            exercise: [0; 6],
            in_water: false,
            stuck_in_lava: None,
            wounded_legs: 0,
            sick_type: 0,
            sick_cause: None,
        };

        let signature = crate::save::catalog_signature(&cat);
        let w = World {
            rng,
            turn: 1,
            hero,
            dungeon,
            levels: Vec::new(),
            monsters: Store::default(),
            objects: Store::default(),
            discoveries,
            genocided: Vec::new(),
            uniques_made: Vec::new(),
            state: TurnState::Idle,
            pending: None,
            occupation: None,
            helpless: 0,
            helpless_end_message: None,
            message_log: Vec::new(),
            deepest: 1,
            data_dir: cfg.data_dir.as_ref().map(|p| p.to_string_lossy().into_owned()),
            catalog_signature: signature,
            flags: GameFlags::default(),
            bones_pool: Vec::new(),
            bones_made: None,
        };
        let mut g = Game {
            cat,
            w,
            events: Vec::new(),
            vision: Grid::new(false),
            confirmed: Vec::new(),
            interrupted: false,
            deferred: None,
            effect_took: false,
            buzz_force_miss: false,
            in_mklev: false,
        };

        g.w.flags.next_attrib_check = 600;
        g.w.flags.started_at = super::unix_now();
        g.w.flags.ant_index = g.rng().rn2(3) as u8;
        g.w.flags.tune = (0..5).map(|_| (b'A' + g.rng().rn2(7) as u8) as char).collect();
        g.add_bones(cfg.bones.clone());
        g.ensure_level(start);
        let arrival = g.arrival_pos(start, true);
        g.w.hero.pos = arrival;
        g.starting_inventory();
        g.init_skills();
        if cfg.pet {
            g.make_starting_pet();
        }
        if let Some(l) = g.level_mut(start) {
            l.visited = true;
        }
        // `welcome()`: sex is shown unless the role's name or allowed sexes imply it.
        let show_gender = role.female_name.is_none() && role.allowed_genders.len() == 2;
        let title = format!(
            "{}{} {} {}",
            alignment.name(),
            if !show_gender { "" } else if gender == Gender::Female { " female" } else { " male" },
            race.adjective,
            if gender == Gender::Female { role.female_name.clone().unwrap_or(role.name.clone()) } else { role.name.clone() }
        );
        let hello = g.hello(false);
        g.msg(format!("{hello} {}, welcome to NetHack!  You are a {title}.", cfg.name));
        g.update_vision();
        let out = g.outcome();
        Ok((g, out))
    }

    /// `u_init_role()`, `u_init_race()`, and `u_init_skills_discoveries()`.
    fn starting_inventory(&mut self) {
        let role = self.cat.roles[self.w.hero.role].clone();
        let race = self.cat.races[self.w.hero.race].noun.clone();
        let item = |object: &str, class: ObjectClass, spe: Option<i32>, qty: i32, blessing: Blessing| StartingItem {
            object: Some(object.to_string()),
            class,
            spe,
            quantity_min: qty,
            quantity_max: qty,
            blessing,
        };
        let tool = |object: &str, spe: i32| vec![item(object, ObjectClass::Tool, Some(spe), 1, Blessing::Uncursed)];
        let gold = match role.name.as_str() {
            "Healer" => self.rng().rn1(1000, 1001) as i64,
            "Tourist" => self.rng().rnd(1000) as i64,
            _ => 0,
        };
        let mut nocreate = NoCreate::default();
        let mut kit = role.starting_inventory.clone();
        if role.name == "Barbarian" && self.rng().rn2(100) < 50 {
            for i in kit.iter_mut() {
                match i.object.as_deref() {
                    Some("TWO_HANDED_SWORD") => i.object = Some("BATTLE_AXE".into()),
                    Some("AXE") => i.object = Some("SHORT_SWORD".into()),
                    _ => {}
                }
            }
        }
        self.ini_inv(&kit, &race, &mut nocreate);
        let r = |g: &mut Game, n: i32| g.rng().rn2(n) == 0;
        let extra: Option<Vec<StartingItem>> = match role.name.as_str() {
            "Archeologist" => {
                if r(self, 10) {
                    Some(tool("TIN_OPENER", 0))
                } else if r(self, 4) {
                    Some(tool("OIL_LAMP", 1))
                } else if r(self, 5) {
                    Some(tool("MAGIC_MARKER", 19))
                } else {
                    None
                }
            }
            "Barbarian" | "Valkyrie" => r(self, 6).then(|| tool("OIL_LAMP", 1)),
            "Healer" => r(self, 25).then(|| tool("OIL_LAMP", 1)),
            "Monk" => {
                let book = ["SPE_HEALING", "SPE_PROTECTION", "SPE_CONFUSE_MONSTER"][(self.rng().rn2(90) / 30) as usize];
                self.ini_inv(&[item(book, ObjectClass::Spbook, None, 1, Blessing::Blessed)], &race, &mut nocreate);
                if r(self, 4) {
                    Some(tool("MAGIC_MARKER", 19))
                } else if r(self, 10) {
                    Some(tool("OIL_LAMP", 1))
                } else {
                    None
                }
            }
            "Priest" => {
                if r(self, 5) {
                    Some(tool("MAGIC_MARKER", 19))
                } else if r(self, 10) {
                    Some(tool("OIL_LAMP", 1))
                } else {
                    None
                }
            }
            "Rogue" | "Samurai" | "Wizard" => r(self, 5).then(|| tool("BLINDFOLD", 0)),
            "Tourist" => {
                if r(self, 25) {
                    Some(tool("TIN_OPENER", 0))
                } else if r(self, 25) {
                    Some(tool("LEASH", 0))
                } else if r(self, 25) {
                    Some(tool("TOWEL", 0))
                } else if r(self, 20) {
                    Some(tool("MAGIC_MARKER", 19))
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(extra) = extra {
            self.ini_inv(&extra, &race, &mut nocreate);
        }
        match race.as_str() {
            "elf" if matches!(role.name.as_str(), "Priest" | "Wizard") => {
                const INSTRUMENTS: [&str; 6] = ["WOODEN_FLUTE", "TOOLED_HORN", "WOODEN_HARP", "BELL", "BUGLE", "LEATHER_DRUM"];
                let pick = INSTRUMENTS[self.rng().rn2(6) as usize];
                self.ini_inv(&tool(pick, 0), &race, &mut nocreate);
            }
            "orc" if role.name != "Wizard" => {
                let food = StartingItem { object: None, class: ObjectClass::Food, spe: None, quantity_min: 2, quantity_max: 2, blessing: Blessing::Uncursed };
                self.ini_inv(&[food], &race, &mut nocreate);
            }
            _ => {}
        }
        self.give_hero_gold(gold);

        let inventory = self.w.hero.inventory.clone();
        for id in inventory {
            self.ini_inv_use_obj(id);
        }
        // `SPELL_LEV_PW(1)`: enough energy to cast the level 1 spell.
        if !self.w.hero.spells.is_empty() && self.w.hero.pwmax < 5 {
            self.w.hero.pw = 5;
            self.w.hero.pwmax = 5;
        }
    }

    /// `ini_inv()`.
    fn ini_inv(&mut self, items: &[StartingItem], race: &str, nocreate: &mut NoCreate) {
        let mut got_sp1 = false;
        for item in items {
            let trquan = |g: &mut Game| {
                if item.quantity_min == 0 {
                    1
                } else {
                    item.quantity_min + g.rng().rn2(item.quantity_max - item.quantity_min + 1)
                }
            };
            let mut quan = trquan(self);
            loop {
                let kind = match &item.object {
                    Some(id) => match self.cat.object_id(id) {
                        Some(k) => k,
                        None => break,
                    },
                    None => {
                        let Some(k) = self.ini_inv_mkobj_filter(item.class, got_sp1, nocreate) else { break };
                        let def = self.cat.object(k);
                        match def.id.as_str() {
                            "WAN_POLYMORPH" | "RIN_POLYMORPH" | "POT_POLYMORPH" => nocreate.0[0] = Some("RIN_POLYMORPH_CONTROL".into()),
                            "RIN_POLYMORPH_CONTROL" => {
                                nocreate.0[0] = Some("RIN_POLYMORPH".into());
                                nocreate.0[1] = Some("SPE_POLYMORPH".into());
                                nocreate.0[2] = Some("POT_POLYMORPH".into());
                            }
                            _ => {}
                        }
                        if matches!(def.class, ObjectClass::Ring | ObjectClass::Spbook) {
                            nocreate.0[3] = Some(def.id.clone());
                        }
                        k
                    }
                };
                let id_str = self.cat.object(kind).id.clone();
                let kind = match INV_SUBS.iter().find(|(r, from, _)| *r == race && *from == id_str) {
                    Some((_, _, to)) => self.cat.object_id(to).unwrap_or(kind),
                    None => kind,
                };
                let def = self.cat.object(kind).clone();
                let id = self.make_object(kind, true);
                // `mkbox_cnts()`: an initial-inventory sack starts out empty.
                let contents = self.obj(id).map(|o| o.contents.clone()).unwrap_or_default();
                for c in contents {
                    self.w.objects.remove(c);
                }
                let chaotic = self.w.hero.alignment == Alignment::Chaotic;
                let mut stop = false;
                let rne = if item.spe.is_none() && def.class == ObjectClass::Ring && def.charged { self.rng().rne(3, 1) } else { 0 };
                {
                    let o = self.obj_mut(id).expect("new object");
                    o.contents.clear();
                    if def.uses_known {
                        o.known = true;
                    }
                    o.desc_known = true;
                    o.buc_known = true;
                    if o.buc == Buc::Cursed {
                        o.buc = Buc::Uncursed;
                    }
                    if o.poisoned && !chaotic {
                        o.poisoned = false;
                    }
                    if matches!(def.class, ObjectClass::Weapon | ObjectClass::Tool) {
                        o.quantity = quan;
                        stop = true;
                    } else if def.class == ObjectClass::Gem && matches!(def.id.as_str(), "LUCKSTONE" | "LOADSTONE" | "TOUCHSTONE") {
                        o.quantity = 1;
                    }
                    match item.spe {
                        Some(spe) => o.spe = spe,
                        None if def.class == ObjectClass::Ring && def.charged && o.spe <= 0 => o.spe = rne,
                        None => {}
                    }
                    match item.blessing {
                        Blessing::Blessed => o.buc = Buc::Blessed,
                        Blessing::Uncursed => o.buc = Buc::Uncursed,
                        Blessing::Cursed => o.buc = Buc::Cursed,
                        Blessing::Random => {}
                    }
                }
                if def.id == "MAGIC_MARKER" && item.spe.is_some() {
                    let bump = self.rng().rn2(4);
                    if let Some(o) = self.obj_mut(id) {
                        if o.spe < 96 {
                            o.spe += bump;
                        }
                    }
                }
                self.give_hero(id);
                if def.class == ObjectClass::Spbook && def.spell_level() == 1 {
                    got_sp1 = true;
                }
                if stop {
                    quan = 1;
                }
                quan -= 1;
                if quan <= 0 {
                    break;
                }
            }
        }
    }

    /// `ini_inv_mkobj_filter()`.
    fn ini_inv_mkobj_filter(&mut self, class: ObjectClass, got_sp1: bool, nocreate: &NoCreate) -> Option<nethack_content::ObjectKind> {
        const USELESS: &[&str] = &[
            "WAN_WISHING", "RIN_LEVITATION", "POT_HALLUCINATION", "POT_ACID", "SCR_AMNESIA", "SCR_FIRE", "SCR_BLANK_PAPER",
            "SPE_BLANK_PAPER", "RIN_AGGRAVATE_MONSTER", "RIN_HUNGER", "WAN_NOTHING", "SPE_NOVEL",
        ];
        let role = self.cat.roles[self.w.hero.role].name.clone();
        let race = self.cat.races[self.w.hero.race].noun.clone();
        for _ in 0..=1000 {
            let k = self.random_object_of_class(class)?;
            let def = self.cat.object(k);
            let id = def.id.as_str();
            let rejected = USELESS.contains(&id)
                || nocreate.0.iter().flatten().any(|n| n == id)
                || (id == "RIN_POISON_RESISTANCE" && race == "orc")
                || (id == "SCR_ENCHANT_WEAPON" && role == "Monk")
                || (id == "SPE_FORCE_BOLT" && role == "Wizard")
                || (def.class == ObjectClass::Spbook
                    && (def.spell_level() > if got_sp1 { 3 } else { 1 } || self.restricted_spell_discipline(k)));
            if !rejected {
                return Some(k);
            }
        }
        self.cat.object_id("PANCAKE")
    }

    /// `restricted_spell_discipline()`: the role has no skill in the book's school.
    fn restricted_spell_discipline(&self, book: nethack_content::ObjectKind) -> bool {
        let Some(school) = self.cat.object(book).skill.as_deref() else { return true };
        !self.cat.roles[self.w.hero.role].skills.iter().any(|(s, _)| s == school)
    }

    /// `ini_inv_use_obj()`: learn, wear, wield, and study the starting kit.
    fn ini_inv_use_obj(&mut self, id: ObjectId) {
        let Some(o) = self.obj(id) else { return };
        let kind = o.kind;
        let def = self.cat.object(kind).clone();
        if o.known || !def.uses_known {
            self.w.discoveries.learn(kind);
        }
        if def.id == "OIL_LAMP" {
            if let Some(oil) = self.cat.object_id("POT_OIL") {
                self.w.discoveries.learn(oil);
            }
        }
        if def.class == ObjectClass::Armor {
            let _ = self.equip_armor_silently(id);
        }
        let eq = &self.w.hero.equipment;
        if def.class == ObjectClass::Weapon || matches!(def.id.as_str(), "TIN_OPENER" | "FLINT" | "ROCK") || (def.class == ObjectClass::Tool && def.skill.is_some()) {
            let shield_blocks = eq.shield.is_some() && def.big;
            if def.is_ammo() || def.is_missile() {
                if eq.quiver.is_none() {
                    self.w.hero.equipment.quiver = Some(id);
                }
            } else if eq.weapon.is_none() && !shield_blocks {
                self.w.hero.equipment.weapon = Some(id);
            } else if eq.swap_weapon.is_none() {
                self.w.hero.equipment.swap_weapon = Some(id);
            }
        }
        if def.class == ObjectClass::Spbook && def.id != "SPE_BLANK_PAPER" && !self.w.hero.spells.iter().any(|s| s.book == kind) {
            self.w.hero.spells.push(KnownSpell { book: kind, retention: 20000 });
        }
    }

    fn make_starting_pet(&mut self) {
        let role = self.cat.roles[self.w.hero.role].clone();
        let kind = match role.pet.as_deref() {
            Some(p) => self.cat.monster_id(p),
            None => {
                let pick = if self.rng().rn2(2) == 0 { "KITTEN" } else { "LITTLE_DOG" };
                self.cat.monster_id(pick)
            }
        };
        let Some(kind) = kind else { return };
        let hero = self.w.hero.pos;
        let spots: Vec<_> = hero.neighbors().filter(|p| self.lvl().is_empty_floor(*p)).collect();
        let Some(&pos) = self.rng().choose(&spots) else { return };
        if let Some(id) = self.make_monster(kind, pos, crate::gen::MakeOpts::quiet()) {
            if let Some(m) = self.mon_mut(id) {
                m.tame = Some(10);
                m.peaceful = true;
                m.asleep = false;
                m.pet_food_turn = 1000;
                if role.name == "Samurai" {
                    m.name = Some("Hachi".into());
                }
            }
        }
    }
}
