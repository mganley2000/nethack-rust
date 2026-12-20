//! Rust saves, bones, and high scores. The format is the engine's own,
//! versioned by [`SAVE_VERSION`]; it does not mirror the C save layout.
//!
//! The engine turns games into strings and values; the `*_file` helpers do
//! the file work for clients that want it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nethack_content::Catalog;
use serde::{Deserialize, Serialize};

use crate::command::{EndKind, TurnState};
use crate::entity::{MonsterRole, ObjLoc, Monster, Object};
use crate::event::GameEvent;
use crate::game::{Game, World};
use crate::geom::{Grid, Pos};
use crate::ids::{MonsterId, ObjectId};
use crate::world::{Level, LevelKey, TrapKind};

/// Bumped whenever a saved field changes meaning; [`migrate`] upgrades
/// older files.
pub const SAVE_VERSION: u32 = 1;
const SAVE_FORMAT: &str = "nethack-rs-save";
const BONES_FORMAT: &str = "nethack-rs-bones";

/// A save records the catalog it was made with, because entities store
/// catalog indexes. Loading against a catalog with different entries would
/// silently change what every object and monster is.
pub fn catalog_signature(cat: &Catalog) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |s: &str| {
        for b in s.bytes().chain([0]) {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for m in &cat.monsters {
        feed(&m.id);
    }
    for o in &cat.objects {
        feed(&o.id);
    }
    for a in &cat.artifacts {
        feed(&a.id);
    }
    format!("{}m-{}o-{}a-{h:016x}", cat.monsters.len(), cat.objects.len(), cat.artifacts.len())
}

#[derive(Debug)]
pub enum SaveError {
    Io(std::io::Error),
    /// Not a save file, or damaged.
    Format(String),
    /// Made by a newer engine.
    Version { found: u32, supported: u32 },
    /// Made with different catalogs.
    Catalog { found: String, expected: String },
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Io(e) => write!(f, "{e}"),
            SaveError::Format(e) => write!(f, "not a usable save file: {e}"),
            SaveError::Version { found, supported } => write!(f, "save file version {found} is newer than {supported}"),
            SaveError::Catalog { found, expected } => write!(f, "save file was made with catalogs {found}, not {expected}"),
        }
    }
}

impl std::error::Error for SaveError {}

impl From<std::io::Error> for SaveError {
    fn from(e: std::io::Error) -> Self {
        SaveError::Io(e)
    }
}

#[derive(Serialize, Deserialize)]
struct Envelope<T> {
    format: String,
    version: u32,
    catalog: String,
    data: T,
}

/// Upgrade a parsed save from `version` to [`SAVE_VERSION`]. Version 1 is
/// the first, so there is nothing to do yet; later versions add steps here.
fn migrate(data: serde_json::Value, version: u32) -> Result<serde_json::Value, SaveError> {
    match version {
        SAVE_VERSION => Ok(data),
        v if v > SAVE_VERSION => Err(SaveError::Version { found: v, supported: SAVE_VERSION }),
        v => Err(SaveError::Format(format!("unknown save version {v}"))),
    }
}

/// Parse an envelope of `format`, checking version and catalog.
fn open<T: for<'de> Deserialize<'de>>(text: &str, format: &str, cat: &Catalog) -> Result<T, SaveError> {
    let env: Envelope<serde_json::Value> = serde_json::from_str(text).map_err(|e| SaveError::Format(e.to_string()))?;
    if env.format != format {
        return Err(SaveError::Format(format!("expected {format}, found {}", env.format)));
    }
    let expected = catalog_signature(cat);
    if env.catalog != expected {
        return Err(SaveError::Catalog { found: env.catalog, expected });
    }
    let data = migrate(env.data, env.version)?;
    serde_json::from_value(data).map_err(|e| SaveError::Format(e.to_string()))
}

impl Game {
    /// The whole game, including the random generator, as a save string.
    pub fn save_to_string(&self) -> Result<String, SaveError> {
        let env = Envelope { format: SAVE_FORMAT.into(), version: SAVE_VERSION, catalog: self.w.catalog_signature.clone(), data: &self.w };
        serde_json::to_string(&env).map_err(|e| SaveError::Format(e.to_string()))
    }

    /// Restore a game saved by [`Game::save_to_string`].
    pub fn load_from_str(text: &str, cat: Arc<Catalog>) -> Result<Game, SaveError> {
        let w: World = open(text, SAVE_FORMAT, &cat)?;
        let mut g = Game::from_world(w, cat);
        g.update_vision();
        Ok(g)
    }

    /// A score line for a finished game.
    pub fn score_entry(&self) -> Option<ScoreEntry> {
        let TurnState::GameOver(end) = &self.w.state else { return None };
        let h = &self.w.hero;
        Some(ScoreEntry {
            name: h.name.clone(),
            role: self.cat.roles[h.role].name.clone(),
            race: self.cat.races[h.race].noun.clone(),
            gender: format!("{:?}", h.gender).to_lowercase(),
            alignment: h.alignment.name().to_string(),
            score: end.score,
            depth: end.depth,
            deepest: self.w.deepest,
            turn: end.turn,
            cause: end.cause.clone(),
            kind: end.kind.clone(),
            hp: h.hp,
            hpmax: h.hpmax,
        })
    }

    /// Bones left by this game's death, for the client to keep.
    pub fn bones(&self) -> Option<&Bones> {
        self.w.bones_made.as_ref()
    }

    /// Offer bones from earlier games; a level that matches may use them
    /// when it is first generated.
    pub fn add_bones(&mut self, bones: Vec<Bones>) {
        let sig = self.w.catalog_signature.clone();
        self.w.bones_pool.extend(bones.into_iter().filter(|b| b.catalog == sig));
    }
}

// ----- high scores -----

/// One line of the high score list (`struct toptenentry`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoreEntry {
    pub name: String,
    pub role: String,
    pub race: String,
    pub gender: String,
    pub alignment: String,
    pub score: i64,
    pub depth: i32,
    pub deepest: i32,
    pub turn: u64,
    pub cause: String,
    pub kind: EndKind,
    pub hp: i32,
    pub hpmax: i32,
}

/// Scores kept in the list (`PERSMAX`-like cap).
pub const MAX_SCORES: usize = 100;

/// Add `entry` to `list`, best first, keeping at most [`MAX_SCORES`].
/// Returns the entry's 1-based rank if it made the list.
pub fn insert_score(list: &mut Vec<ScoreEntry>, entry: ScoreEntry) -> Option<usize> {
    let rank = list.iter().position(|e| e.score < entry.score).unwrap_or(list.len());
    if rank >= MAX_SCORES {
        return None;
    }
    list.insert(rank, entry);
    list.truncate(MAX_SCORES);
    Some(rank + 1)
}

// ----- bones -----

/// The level a hero died on, kept for later games (`savebones()`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bones {
    pub format: String,
    pub version: u32,
    pub catalog: String,
    pub key: LevelKey,
    pub hero_name: String,
    pub level: Level,
    pub monsters: Vec<(MonsterId, Monster)>,
    pub objects: Vec<(ObjectId, Object)>,
}

impl Bones {
    /// A file name that tells which level the bones belong to.
    pub fn file_name(&self) -> String {
        format!("bones-{}-{}.json", self.key.dungeon, self.key.level)
    }
}

impl Game {
    /// `no_bones_level()`: specials without a `bonetag`, dungeons without a
    /// tag, the bottom, untagged branch stairs, and the invocation.
    pub(crate) fn no_bones_level(&self, key: crate::world::LevelKey) -> bool {
        let Some(info) = self.w.dungeon.info(key.dungeon) else { return true };
        if info.boneid.as_ref().is_none_or(|s| s.is_empty()) {
            return true;
        }
        let special = self.w.dungeon.special(key).is_some();
        let special_tag = self.w.dungeon.special_boneid(key);
        if special && special_tag.is_none() {
            return true;
        }
        if info.levels == key.level {
            return true;
        }
        // Vanilla skips every multiway branch level except dungeon level 1,
        // even when the special itself has a `bonetag` (Oracle is Sokoban/Quest).
        let is_branch = self.w.dungeon.branches.iter().any(|b| b.from == key || b.to == key);
        if is_branch && key.level > 1 {
            return true;
        }
        if info.hellish && key.level as i32 == info.levels as i32 - 1 {
            return true;
        }
        false
    }

    fn bones_allowed(&self) -> bool {
        let key = self.here();
        let lvl = self.lvl();
        let is_branch = self.w.dungeon.branches.iter().any(|b| b.from == key || b.to == key);
        self.depth() > 1
            && !self.no_bones_level(key)
            && (is_branch || !lvl.traps.iter().any(|t| matches!(t.kind, TrapKind::MagicPortal | TrapKind::VibratingSquare)))
    }

    /// `savebones()` after a death, with vanilla's depth-based odds.
    pub(crate) fn maybe_make_bones(&mut self) {
        if !self.bones_allowed() {
            return;
        }
        let odds = 1 + (self.depth() >> 2);
        if self.rng().rn2(odds) == 0 {
            return;
        }
        self.w.bones_made = Some(self.snapshot_bones());
    }

    /// The current level as bones: the hero's belongings, mostly cursed,
    /// under a ghost of the hero, and pets gone wild.
    pub(crate) fn snapshot_bones(&mut self) -> Bones {
        let key = self.here();
        let death = self.w.hero.pos;
        let mut level = self.lvl().clone();
        level.memory = Grid::new(Default::default());
        level.visited = false;

        let mut objects: HashMap<ObjectId, Object> = HashMap::new();
        fn collect(g: &Game, id: ObjectId, into: &mut HashMap<ObjectId, Object>) {
            if let Some(o) = g.obj(id) {
                for c in &o.contents {
                    collect(g, *c, into);
                }
                into.insert(id, o.clone());
            }
        }
        for (_, pile) in level.objects.iter() {
            for o in pile {
                collect(self, *o, &mut objects);
            }
        }
        let mut monsters: HashMap<MonsterId, Monster> = HashMap::new();
        for (id, m) in self.w.monsters.iter().filter(|(_, m)| m.level == key) {
            let mut m = m.clone();
            if m.tame.is_some() {
                m.tame = None;
                m.peaceful = false;
            }
            for o in &m.inventory {
                collect(self, *o, &mut objects);
            }
            monsters.insert(id, m);
        }
        for o in self.w.hero.inventory.clone() {
            collect(self, o, &mut objects);
            let cursed = self.rng().rn2(5) != 0;
            if let Some(x) = objects.get_mut(&o) {
                x.loc = ObjLoc::Floor { level: key, pos: death };
                x.inv_letter = None;
                x.unpaid = false;
                if cursed {
                    x.buc = crate::entity::Buc::Cursed;
                }
            }
            if let Some(pile) = level.objects.get_mut(death) {
                pile.push(o);
            }
        }
        if let Some(ghost) = self.cat.monster_id("GHOST") {
            let spot = if level.monster_at(death).is_none() { Some(death) } else { death.neighbors().find(|p| level.is_empty_floor(*p)) };
            if let Some(p) = spot {
                let id = MonsterId(self.w.monsters.ids().iter().map(|i| i.0).max().unwrap_or(0) + 1_000_000);
                let mut m = Monster::new(ghost, key, p);
                m.name = Some(self.w.hero.name.clone());
                m.asleep = true;
                m.hp = 10 + self.w.hero.xlevel;
                m.hpmax = m.hp;
                m.mlevel = self.cat.monster(ghost).level;
                if let Some(slot) = level.monsters.get_mut(p) {
                    *slot = Some(id);
                }
                monsters.insert(id, m);
            }
        }
        Bones {
            format: BONES_FORMAT.into(),
            version: SAVE_VERSION,
            catalog: self.w.catalog_signature.clone(),
            key,
            hero_name: self.w.hero.name.clone(),
            level,
            monsters: monsters.into_iter().collect(),
            objects: objects.into_iter().collect(),
        }
    }

    /// Use pooled bones for `key` one time in three (`getbones()`).
    pub(crate) fn try_bones_level(&mut self, key: LevelKey) -> bool {
        let Some(i) = self.w.bones_pool.iter().position(|b| b.key == key) else { return false };
        if self.no_bones_level(key) || self.rng().rn2(3) != 0 {
            return false;
        }
        let bones = self.w.bones_pool.remove(i);
        self.load_bones_level(bones);
        true
    }

    /// Put a bones level into this game under fresh entity ids.
    pub(crate) fn load_bones_level(&mut self, bones: Bones) {
        let key = bones.key;
        let mut level = bones.level;
        let mut obj_map: HashMap<ObjectId, ObjectId> = HashMap::new();
        let mut mon_map: HashMap<MonsterId, MonsterId> = HashMap::new();
        for (old, o) in &bones.objects {
            obj_map.insert(*old, self.w.objects.insert(o.clone()));
        }
        for (old, m) in &bones.monsters {
            mon_map.insert(*old, self.w.monsters.insert(m.clone()));
        }
        let mo = |id: &ObjectId| obj_map.get(id).copied();
        for p in Pos::all() {
            if let Some(pile) = level.objects.get_mut(p) {
                *pile = pile.iter().filter_map(mo).collect();
            }
            if let Some(slot) = level.monsters.get_mut(p) {
                *slot = slot.and_then(|m| mon_map.get(&m).copied());
            }
        }
        for r in level.rooms.iter_mut() {
            r.keeper = r.keeper.and_then(|k| mon_map.get(&k).copied());
        }
        for new in obj_map.values().copied().collect::<Vec<_>>() {
            if let Some(o) = self.w.objects.get_mut(new) {
                o.contents = o.contents.iter().filter_map(mo).collect();
                o.loc = match o.loc {
                    ObjLoc::Floor { pos, .. } => ObjLoc::Floor { level: key, pos },
                    ObjLoc::Buried { pos, .. } => ObjLoc::Buried { level: key, pos },
                    ObjLoc::Contained(c) => obj_map.get(&c).map_or(ObjLoc::Limbo, |n| ObjLoc::Contained(*n)),
                    ObjLoc::Monster(m) => mon_map.get(&m).map_or(ObjLoc::Limbo, |n| ObjLoc::Monster(*n)),
                    ObjLoc::Hero | ObjLoc::Limbo => ObjLoc::Limbo,
                };
            }
        }
        for new in mon_map.values().copied().collect::<Vec<_>>() {
            if let Some(m) = self.w.monsters.get_mut(new) {
                m.level = key;
                m.inventory = m.inventory.iter().filter_map(mo).collect();
                m.worn = m.worn.iter().filter_map(mo).collect();
                m.wielded = m.wielded.and_then(|w| mo(&w));
                m.hero_seen_at = None;
                if let MonsterRole::Shopkeeper(s) = &mut m.role {
                    s.debit = 0;
                    s.credit = 0;
                }
            }
        }
        let d = self.w.dungeon.clone();
        for s in level.stairs.iter_mut() {
            s.dest = d.stairs_dest(key, s.up);
        }
        self.w.levels.push(level);
        self.event(GameEvent::BonesLoaded { key });
    }
}

// ----- importing other formats -----

/// Builds a [`Game`] from another program's save. The `nethack-import`
/// crate reads vanilla NetHack's saves this way, constructing a `World`
/// without reshaping the engine's types.
pub trait Importer {
    type Error: std::error::Error;
    fn import(&self, data: &[u8], cat: Arc<Catalog>) -> Result<Game, Self::Error>;
}

impl Game {
    /// A game around a world an [`Importer`] put together. The world's
    /// catalog signature is set to `cat`'s.
    pub fn from_imported_world(mut w: World, cat: Arc<Catalog>) -> Game {
        w.catalog_signature = catalog_signature(&cat);
        let mut g = Game::from_world(w, cat);
        g.update_vision();
        g
    }
}

// ----- files -----

/// Write via a temporary file so a crash never leaves half a save.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), SaveError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn gzip(text: &str) -> Result<Vec<u8>, SaveError> {
    use std::io::Write;
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(text.as_bytes())?;
    Ok(enc.finish()?)
}

/// File contents as text, gunzipping if they start with the gzip magic.
fn read_text(path: &Path) -> Result<String, SaveError> {
    use std::io::Read;
    let bytes = std::fs::read(path)?;
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut text = String::new();
        flate2::read::GzDecoder::new(&bytes[..]).read_to_string(&mut text)?;
        Ok(text)
    } else {
        String::from_utf8(bytes).map_err(|e| SaveError::Format(e.to_string()))
    }
}

/// Write a gzipped save. [`load_file`] also reads plain JSON saves.
pub fn save_file(path: &Path, game: &Game) -> Result<(), SaveError> {
    write_atomic(path, &gzip(&game.save_to_string()?)?)
}

pub fn load_file(path: &Path, cat: Arc<Catalog>) -> Result<Game, SaveError> {
    Game::load_from_str(&read_text(path)?, cat)
}

/// Keep bones in `dir`. An existing file for the same level is kept, as
/// vanilla keeps the first bones made for a level.
pub fn save_bones_file(dir: &Path, bones: &Bones) -> Result<Option<PathBuf>, SaveError> {
    let path = dir.join(bones.file_name());
    if path.exists() {
        return Ok(None);
    }
    let env = Envelope { format: BONES_FORMAT.into(), version: SAVE_VERSION, catalog: bones.catalog.clone(), data: bones };
    write_atomic(&path, &gzip(&serde_json::to_string(&env).map_err(|e| SaveError::Format(e.to_string()))?)?)?;
    Ok(Some(path))
}

/// Every usable bones file in `dir`, skipping ones for other catalogs.
pub fn load_bones_dir(dir: &Path, cat: &Catalog) -> Vec<Bones> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("bones-"))
        .filter_map(|e| read_text(&e.path()).ok())
        .filter_map(|text| open::<Bones>(&text, BONES_FORMAT, cat).ok())
        .collect()
}

/// Remove the bones file for a level a game has used.
pub fn remove_bones_file(dir: &Path, key: LevelKey) {
    let _ = std::fs::remove_file(dir.join(format!("bones-{}-{}.json", key.dungeon, key.level)));
}

pub fn load_scores(path: &Path) -> Vec<ScoreEntry> {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Add a score to the list in `path`. Returns the rank it earned.
pub fn record_score(path: &Path, entry: ScoreEntry) -> Result<Option<usize>, SaveError> {
    let mut list = load_scores(path);
    let rank = insert_score(&mut list, entry);
    write_atomic(path, serde_json::to_string_pretty(&list).map_err(|e| SaveError::Format(e.to_string()))?.as_bytes())?;
    Ok(rank)
}
