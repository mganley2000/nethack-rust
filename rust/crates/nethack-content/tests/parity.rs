//! The checked-in RON catalogs must stay in step with the C tables they
//! came from. If this fails after a C change, rerun `import-c-content`;
//! if it fails after a RON edit, the edit added or removed an entry that
//! the C sources do not have.

use nethack_content::import::{import_all, CSources};
use nethack_content::Catalog;

fn ids<T>(items: &[T], id: impl Fn(&T) -> &str) -> Vec<String> {
    items.iter().map(|i| id(i).to_string()).collect()
}

#[test]
fn ron_catalogs_match_c_sources() {
    let fresh = import_all(&CSources::this_repository()).expect("C sources import");
    let builtin = Catalog::builtin();

    assert_eq!(ids(&builtin.monsters, |m| &m.id), ids(&fresh.monsters, |m| &m.id), "monsters drifted");
    assert_eq!(ids(&builtin.objects, |o| &o.id), ids(&fresh.objects, |o| &o.id), "objects drifted");
    assert_eq!(ids(&builtin.artifacts, |a| &a.id), ids(&fresh.artifacts, |a| &a.id), "artifacts drifted");
    assert_eq!(ids(&builtin.roles, |r| &r.name), ids(&fresh.roles, |r| &r.name), "roles drifted");
    assert_eq!(ids(&builtin.races, |r| &r.noun), ids(&fresh.races, |r| &r.noun), "races drifted");
}

#[test]
fn known_entries_survive_import() {
    let c = Catalog::builtin();
    let ant = c.monster(c.monster_id("GIANT_ANT").unwrap());
    assert_eq!((ant.level, ant.speed, ant.ac), (2, 18, 3));
    assert_eq!(ant.attacks.len(), 1);

    let sword = c.object(c.object_id("LONG_SWORD").unwrap());
    assert_eq!((sword.small_damage, sword.large_damage, sword.weight), (8, 12, 40));

    let excalibur = c.artifacts.iter().find(|a| a.id == "EXCALIBUR").unwrap();
    assert_eq!(excalibur.base, "LONG_SWORD");
    assert_eq!(excalibur.role.as_deref(), Some("KNIGHT"));

    let valk = c.role("Valkyrie").unwrap();
    assert!(valk.starting_inventory.iter().any(|i| i.object.as_deref() == Some("SPEAR")));
    assert_eq!(c.roles.len(), 13);
    assert_eq!(c.races.len(), 5);
}
