//! Entity ids and the stores that own entities. Ids are never reused within
//! a game, so a stale id simply fails to resolve.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

macro_rules! id_type {
    ($name:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub struct $name(pub u32);
    };
}

id_type!(MonsterId);
id_type!(ObjectId);

/// Vanilla `&hands_obj`: not a real object. `#dip` offers `-` for this
/// when the hero's hands are slippery at a fountain, sink, or pool.
pub const HANDS: ObjectId = ObjectId(0);

pub trait Id: Copy + Ord {
    fn from_raw(raw: u32) -> Self;
    fn raw(self) -> u32;
}

impl Id for MonsterId {
    fn from_raw(raw: u32) -> Self {
        MonsterId(raw)
    }
    fn raw(self) -> u32 {
        self.0
    }
}

impl Id for ObjectId {
    fn from_raw(raw: u32) -> Self {
        ObjectId(raw)
    }
    fn raw(self) -> u32 {
        self.0
    }
}

/// Owns entities of one kind, iterated in creation order.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Store<K: Id, V> {
    next: u32,
    items: BTreeMap<u32, V>,
    #[serde(skip)]
    _k: std::marker::PhantomData<K>,
}

impl<K: Id, V> Default for Store<K, V> {
    fn default() -> Self {
        Store { next: 1, items: BTreeMap::new(), _k: std::marker::PhantomData }
    }
}

impl<K: Id, V> Store<K, V> {
    pub fn insert(&mut self, v: V) -> K {
        let id = self.next;
        self.next += 1;
        self.items.insert(id, v);
        K::from_raw(id)
    }

    pub fn get(&self, k: K) -> Option<&V> {
        self.items.get(&k.raw())
    }

    pub fn get_mut(&mut self, k: K) -> Option<&mut V> {
        self.items.get_mut(&k.raw())
    }

    pub fn remove(&mut self, k: K) -> Option<V> {
        self.items.remove(&k.raw())
    }

    pub fn contains(&self, k: K) -> bool {
        self.items.contains_key(&k.raw())
    }

    pub fn ids(&self) -> Vec<K> {
        self.items.keys().map(|k| K::from_raw(*k)).collect()
    }

    pub fn iter(&self) -> impl Iterator<Item = (K, &V)> {
        self.items.iter().map(|(k, v)| (K::from_raw(*k), v))
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}
