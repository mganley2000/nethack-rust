//! NetHack catalogs as data.
//!
//! The RON files under `rust/content/` were produced from the C sources by
//! `import-c-content` and are now the editable source of truth. Enum values
//! serialize as their C identifiers so a catalog entry can be traced back to
//! `include/monsters.h`, `include/objects.h`, and friends.

pub mod artifact;
mod cenum;
pub mod common;
pub mod import;
pub mod monster;
pub mod object;
pub mod role;

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub use artifact::{ArtifactDef, ArtifactEffect, ArtifactFlag};
pub use common::{Attribute, Color, Property};
pub use monster::{Attack, AttackType, DamageType, GenFlag, MonFlag, MonsterClass, MonsterDef, Resist, Size};
pub use object::{ArmorCategory, Material, ObjectClass, ObjectDef, ZapStyle};
pub use role::{Advance, Blessing, RaceDef, RankTitle, RoleDef, StartingItem};

/// Index into [`Catalog::monsters`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MonsterKind(pub u16);

/// Index into [`Catalog::objects`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ObjectKind(pub u16);

/// Index into [`Catalog::artifacts`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ArtifactKind(pub u16);

pub const MONSTERS_FILE: &str = "monsters.ron";
pub const OBJECTS_FILE: &str = "objects.ron";
pub const ARTIFACTS_FILE: &str = "artifacts.ron";
pub const ROLES_FILE: &str = "roles.ron";
pub const RACES_FILE: &str = "races.ron";

#[derive(Debug)]
pub enum ContentError {
    Io(std::io::Error),
    Parse { file: String, message: String },
    Reference { what: String },
}

impl std::fmt::Display for ContentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ContentError::Io(e) => write!(f, "{e}"),
            ContentError::Parse { file, message } => write!(f, "{file}: {message}"),
            ContentError::Reference { what } => write!(f, "unknown reference: {what}"),
        }
    }
}

impl std::error::Error for ContentError {}

impl From<std::io::Error> for ContentError {
    fn from(e: std::io::Error) -> Self {
        ContentError::Io(e)
    }
}

/// Every catalog the engine needs, with name lookups built at load time.
#[derive(Debug, Clone)]
pub struct Catalog {
    pub monsters: Vec<MonsterDef>,
    pub objects: Vec<ObjectDef>,
    pub artifacts: Vec<ArtifactDef>,
    pub roles: Vec<RoleDef>,
    pub races: Vec<RaceDef>,
    monster_ids: HashMap<String, MonsterKind>,
    object_ids: HashMap<String, ObjectKind>,
    monster_names: HashMap<String, MonsterKind>,
    object_names: HashMap<String, ObjectKind>,
}

impl Catalog {
    pub fn new(
        monsters: Vec<MonsterDef>,
        objects: Vec<ObjectDef>,
        artifacts: Vec<ArtifactDef>,
        roles: Vec<RoleDef>,
        races: Vec<RaceDef>,
    ) -> Result<Catalog, ContentError> {
        let mut monster_ids = HashMap::new();
        let mut monster_names = HashMap::new();
        for (i, m) in monsters.iter().enumerate() {
            let k = MonsterKind(i as u16);
            monster_ids.insert(m.id.clone(), k);
            for n in [Some(&m.name), m.male_name.as_ref(), m.female_name.as_ref()].into_iter().flatten() {
                monster_names.entry(n.to_lowercase()).or_insert(k);
            }
        }
        let mut object_ids = HashMap::new();
        let mut object_names = HashMap::new();
        for (i, o) in objects.iter().enumerate() {
            let k = ObjectKind(i as u16);
            object_ids.insert(o.id.clone(), k);
            if let Some(n) = &o.name {
                object_names.entry(n.to_lowercase()).or_insert(k);
            }
        }
        let cat = Catalog {
            monsters,
            objects,
            artifacts,
            roles,
            races,
            monster_ids,
            object_ids,
            monster_names,
            object_names,
        };
        cat.check_references()?;
        Ok(cat)
    }

    /// The catalogs checked into `rust/content/`, compiled into the binary.
    pub fn builtin() -> Catalog {
        Catalog::from_strs(
            include_str!("../../../content/monsters.ron"),
            include_str!("../../../content/objects.ron"),
            include_str!("../../../content/artifacts.ron"),
            include_str!("../../../content/roles.ron"),
            include_str!("../../../content/races.ron"),
        )
        .expect("built-in catalogs are valid")
    }

    pub fn load_dir(dir: &Path) -> Result<Catalog, ContentError> {
        let read = |f: &str| std::fs::read_to_string(dir.join(f));
        Catalog::from_strs(
            &read(MONSTERS_FILE)?,
            &read(OBJECTS_FILE)?,
            &read(ARTIFACTS_FILE)?,
            &read(ROLES_FILE)?,
            &read(RACES_FILE)?,
        )
    }

    pub fn from_strs(
        monsters: &str,
        objects: &str,
        artifacts: &str,
        roles: &str,
        races: &str,
    ) -> Result<Catalog, ContentError> {
        Catalog::new(
            parse(MONSTERS_FILE, monsters)?,
            parse(OBJECTS_FILE, objects)?,
            parse(ARTIFACTS_FILE, artifacts)?,
            parse(ROLES_FILE, roles)?,
            parse(RACES_FILE, races)?,
        )
    }

    pub fn write_dir(&self, dir: &Path) -> Result<(), ContentError> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join(MONSTERS_FILE), to_ron(&self.monsters))?;
        std::fs::write(dir.join(OBJECTS_FILE), to_ron(&self.objects))?;
        std::fs::write(dir.join(ARTIFACTS_FILE), to_ron(&self.artifacts))?;
        std::fs::write(dir.join(ROLES_FILE), to_ron(&self.roles))?;
        std::fs::write(dir.join(RACES_FILE), to_ron(&self.races))?;
        Ok(())
    }

    fn check_references(&self) -> Result<(), ContentError> {
        let missing = |what: String| Err(ContentError::Reference { what });
        for a in &self.artifacts {
            if a.base != "STRANGE_OBJECT" && self.object_id(&a.base).is_none() {
                return missing(format!("artifact {} base {}", a.id, a.base));
            }
        }
        for r in &self.roles {
            for m in [&r.monster, &r.quest_leader, &r.quest_guardian, &r.quest_nemesis] {
                if self.monster_id(m).is_none() {
                    return missing(format!("role {} monster {m}", r.name));
                }
            }
            for item in &r.starting_inventory {
                if let Some(o) = &item.object {
                    if self.object_id(o).is_none() {
                        return missing(format!("role {} item {o}", r.name));
                    }
                }
            }
        }
        Ok(())
    }

    pub fn monster(&self, k: MonsterKind) -> &MonsterDef {
        &self.monsters[k.0 as usize]
    }

    pub fn object(&self, k: ObjectKind) -> &ObjectDef {
        &self.objects[k.0 as usize]
    }

    pub fn artifact(&self, k: ArtifactKind) -> &ArtifactDef {
        &self.artifacts[k.0 as usize]
    }

    /// Look up by C enum name (`GIANT_ANT`, with or without `PM_`).
    pub fn monster_id(&self, id: &str) -> Option<MonsterKind> {
        self.monster_ids.get(id.strip_prefix("PM_").unwrap_or(id)).copied()
    }

    pub fn object_id(&self, id: &str) -> Option<ObjectKind> {
        self.object_ids.get(id).copied()
    }

    pub fn monster_named(&self, name: &str) -> Option<MonsterKind> {
        self.monster_names.get(&name.to_lowercase()).copied()
    }

    pub fn object_named(&self, name: &str) -> Option<ObjectKind> {
        self.object_names.get(&name.to_lowercase()).copied()
    }

    pub fn artifact_id(&self, id: &str) -> Option<ArtifactKind> {
        let id = id.strip_prefix("ART_").unwrap_or(id);
        self.artifacts.iter().position(|a| a.id == id).map(|i| ArtifactKind(i as u16))
    }

    pub fn role(&self, name: &str) -> Option<&RoleDef> {
        self.roles.iter().find(|r| {
            r.name.eq_ignore_ascii_case(name)
                || r.female_name.as_deref().is_some_and(|f| f.eq_ignore_ascii_case(name))
                || r.filecode.eq_ignore_ascii_case(name)
        })
    }

    pub fn race(&self, name: &str) -> Option<&RaceDef> {
        self.races.iter().find(|r| r.noun.eq_ignore_ascii_case(name) || r.filecode.eq_ignore_ascii_case(name))
    }

    pub fn monster_kinds(&self) -> impl Iterator<Item = MonsterKind> + '_ {
        (0..self.monsters.len()).map(|i| MonsterKind(i as u16))
    }

    pub fn object_kinds(&self) -> impl Iterator<Item = ObjectKind> + '_ {
        (0..self.objects.len()).map(|i| ObjectKind(i as u16))
    }

    pub fn objects_of_class(&self, class: ObjectClass) -> impl Iterator<Item = ObjectKind> + '_ {
        self.object_kinds().filter(move |k| self.object(*k).class == class && !self.object(*k).is_generic())
    }
}

fn parse<T: for<'de> Deserialize<'de>>(file: &str, text: &str) -> Result<T, ContentError> {
    ron::from_str(text).map_err(|e| ContentError::Parse { file: file.to_string(), message: e.to_string() })
}

fn to_ron<T: Serialize>(v: &T) -> String {
    let cfg = ron::ser::PrettyConfig::new().depth_limit(3).indentor("  ".to_string());
    let mut s = ron::ser::to_string_pretty(v, cfg).expect("catalog serializes");
    s.push('\n');
    s
}
