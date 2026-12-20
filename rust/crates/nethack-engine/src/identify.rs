//! Per-game object appearances and what the hero has identified
//! (`src/o_init.c`).

use std::collections::BTreeSet;

use nethack_content::{Catalog, ObjectClass, ObjectKind};
use serde::{Deserialize, Serialize};

use crate::rng::Rng;

/// Contiguous runs of objects whose appearances are shuffled together.
const ARMOR_GROUPS: &[(&str, &str)] = &[
    ("HELMET", "HELM_OF_TELEPATHY"),
    ("LEATHER_GLOVES", "GAUNTLETS_OF_DEXTERITY"),
    ("CLOAK_OF_PROTECTION", "CLOAK_OF_DISPLACEMENT"),
    ("SPEED_BOOTS", "LEVITATION_BOOTS"),
];

/// Never shuffled even though their class is.
const FIXED: &[&str] = &[
    "POT_WATER",
    "SCR_BLANK_PAPER",
    "SCR_MAIL",
    "SPE_BLANK_PAPER",
    "SPE_NOVEL",
    "SPE_BOOK_OF_THE_DEAD",
    "AMULET_OF_YENDOR",
    "FAKE_AMULET_OF_YENDOR",
];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Discoveries {
    /// Object types the hero has identified.
    pub known: BTreeSet<ObjectKind>,
    /// Appearance of each object type this game, indexed by `ObjectKind`.
    pub descriptions: Vec<Option<String>>,
    /// Names the hero gave to unidentified types (`#call`).
    pub called: Vec<(ObjectKind, String)>,
    /// Types whose appearance the hero has seen (`oc_encountered`).
    #[serde(default)]
    pub encountered: BTreeSet<ObjectKind>,
}

impl Discoveries {
    pub fn new(cat: &Catalog, rng: &mut Rng) -> Discoveries {
        let mut descriptions: Vec<Option<String>> = cat.objects.iter().map(|o| o.description.clone()).collect();
        let shuffle = |indices: Vec<usize>, descriptions: &mut Vec<Option<String>>, rng: &mut Rng| {
            let mut pool: Vec<Option<String>> = indices.iter().map(|i| descriptions[*i].clone()).collect();
            rng.shuffle(&mut pool);
            for (i, d) in indices.into_iter().zip(pool) {
                descriptions[i] = d;
            }
        };
        for class in [ObjectClass::Amulet, ObjectClass::Potion, ObjectClass::Ring, ObjectClass::Scroll, ObjectClass::Spbook, ObjectClass::Wand] {
            let idx: Vec<usize> = cat
                .objects
                .iter()
                .enumerate()
                .filter(|(_, o)| o.class == class && o.description.is_some() && !o.is_generic() && !FIXED.contains(&o.id.as_str()))
                .map(|(i, _)| i)
                .collect();
            shuffle(idx, &mut descriptions, rng);
        }
        for (first, last) in ARMOR_GROUPS {
            if let (Some(a), Some(b)) = (cat.object_id(first), cat.object_id(last)) {
                shuffle((a.0 as usize..=b.0 as usize).collect(), &mut descriptions, rng);
            }
        }
        Discoveries { known: BTreeSet::new(), descriptions, called: Vec::new(), encountered: BTreeSet::new() }
    }

    pub fn is_known(&self, cat: &Catalog, kind: ObjectKind) -> bool {
        let def = cat.object(kind);
        def.pre_known || def.description.is_none() || self.known.contains(&kind)
    }

    pub fn learn(&mut self, kind: ObjectKind) {
        self.known.insert(kind);
    }

    pub fn description(&self, kind: ObjectKind) -> Option<&str> {
        self.descriptions.get(kind.0 as usize).and_then(|d| d.as_deref())
    }

    pub fn called(&self, kind: ObjectKind) -> Option<&str> {
        self.called.iter().find(|(k, _)| *k == kind).map(|(_, n)| n.as_str())
    }
}
