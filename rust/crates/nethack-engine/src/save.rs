//! Rust save files. The format is the engine's own, versioned by
//! [`SAVE_VERSION`]; it does not mirror the C save layout.

use nethack_content::Catalog;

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
