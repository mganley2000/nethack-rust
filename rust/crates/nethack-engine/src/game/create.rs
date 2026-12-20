//! New game setup (`newgame()`, `u_init()`).

use std::path::PathBuf;
use std::sync::Arc;

use nethack_content::{Blessing, Catalog, ObjectClass, Property};
use serde::{Deserialize, Serialize};

use super::{Game, GameFlags, TurnOutcome, World, NORMAL_SPEED};
use crate::command::TurnState;
use crate::entity::Buc;
use crate::geom::Grid;
use crate::hero::{Alignment, Equipment, Gender, Hero, KnownSpell, Properties, QuestStatus};
use crate::identify::Discoveries;
use crate::ids::Store;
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
    p.join("dungeon.lua").exists().then_some(p)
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
        let hp = role.hp.init_fix + race.hp.init_fix + rng.rnd(role.hp.init_rnd.max(1)) * (role.hp.init_rnd > 0) as i32;
        let con = attrs[nethack_content::Attribute::Con as usize];
        let hp = hp + if con >= 17 { 1 } else { 0 };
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
        let title = format!(
            "{} {} {} {}",
            alignment.name(),
            if gender == Gender::Female { "female" } else { "male" },
            race.adjective,
            if gender == Gender::Female { role.female_name.clone().unwrap_or(role.name.clone()) } else { role.name.clone() }
        );
        g.msg(format!("Hello {}, welcome to NetHack!  You are a {title}.", cfg.name));
        g.update_vision();
        let out = g.outcome();
        Ok((g, out))
    }

    fn starting_inventory(&mut self) {
        let role = self.cat.roles[self.w.hero.role].clone();
        let race = self.cat.races[self.w.hero.race].noun.clone();
        for item in &role.starting_inventory {
            let qty = if item.quantity_max > item.quantity_min {
                self.rng().rn1(item.quantity_max - item.quantity_min + 1, item.quantity_min)
            } else {
                item.quantity_min
            };
            let kind = match &item.object {
                Some(id) => {
                    let id = INV_SUBS.iter().find(|(r, from, _)| *r == race && from == id).map_or(id.as_str(), |s| s.2);
                    match self.cat.object_id(id) {
                        Some(k) => k,
                        None => continue,
                    }
                }
                None => match self.random_starting_object(item.class) {
                    Some(k) => k,
                    None => continue,
                },
            };
            let def = self.cat.object(kind).clone();
            let id = self.make_object(kind, false);
            {
                let o = self.obj_mut(id).expect("new object");
                o.quantity = if def.mergeable { qty.max(1) } else { 1 };
                if let Some(spe) = item.spe {
                    o.spe = spe;
                }
                o.buc = match item.blessing {
                    Blessing::Blessed => Buc::Blessed,
                    Blessing::Cursed => Buc::Cursed,
                    Blessing::Uncursed | Blessing::Random => Buc::Uncursed,
                };
                o.known = true;
                o.buc_known = true;
                o.desc_known = true;
                o.contents.clear();
            }
            self.w.discoveries.learn(kind);
            if def.id == "MAGIC_MARKER" {
                if let Some(o) = self.obj_mut(id) {
                    o.spe = 18 + (o.spe - 18).max(1);
                }
            }
            let held = self.give_hero(id);
            if def.class == ObjectClass::Spbook {
                if !self.w.hero.spells.iter().any(|s| s.book == kind) {
                    self.w.hero.spells.push(KnownSpell { book: kind, retention: 20000 });
                }
            }
            let eq = &self.w.hero.equipment;
            match def.class {
                ObjectClass::Weapon if eq.weapon.is_none() && !def.ammo && def.skill.is_some() => {
                    self.w.hero.equipment.weapon = Some(held);
                }
                ObjectClass::Weapon if def.ammo && eq.quiver.is_none() => self.w.hero.equipment.quiver = Some(held),
                ObjectClass::Weapon if eq.quiver.is_none() && def.mergeable && self.w.hero.equipment.weapon != Some(held) => {
                    self.w.hero.equipment.quiver = Some(held)
                }
                ObjectClass::Armor => {
                    let _ = self.equip_armor_silently(held);
                }
                _ => {}
            }
        }
        let gold = match role.name.as_str() {
            "Healer" => self.rng().rn1(1000, 1001) as i64,
            "Tourist" => self.rng().rnd(1000) as i64,
            _ => 0,
        };
        self.give_hero_gold(gold);
    }

    fn random_starting_object(&mut self, class: ObjectClass) -> Option<nethack_content::ObjectKind> {
        const FORBIDDEN: &[&str] = &[
            "WAN_WISHING", "RIN_LEVITATION", "RIN_AGGRAVATE_MONSTER", "RIN_HUNGER", "RIN_POLYMORPH", "RIN_TELEPORTATION",
            "POT_HALLUCINATION", "POT_ACID", "SCR_AMNESIA", "SCR_FIRE", "SCR_BLANK_PAPER", "SPE_BLANK_PAPER", "SCR_PUNISHMENT",
            "SCR_GENOCIDE", "WAN_NOTHING", "SPE_BOOK_OF_THE_DEAD", "AMULET_OF_STRANGULATION", "POT_SICKNESS",
            "SCR_MAIL", "SPE_NOVEL", "TIN",
        ];
        for _ in 0..50 {
            let k = self.random_object_of_class(class)?;
            let def = self.cat.object(k);
            if FORBIDDEN.contains(&def.id.as_str()) || def.unique || def.no_wish && def.class != ObjectClass::Food {
                continue;
            }
            if class == ObjectClass::Spbook && def.spell_level() > 3 {
                continue;
            }
            return Some(k);
        }
        None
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
