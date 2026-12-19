//! Every role starts as itself: allowed race, inventory, gear, and spells.

use nethack_content::ObjectClass;

use super::*;

#[test]
fn every_role_starts_equipped() {
    let names: Vec<String> = nethack_content::Catalog::builtin().roles.iter().map(|r| r.name.clone()).collect();
    assert_eq!(names.len(), 13);
    for (i, name) in names.iter().enumerate() {
        let cfg = NewGame { seed: 100 + i as u64, role: Some(name.clone()), data_dir: None, ..Default::default() };
        let (g, out) = Game::new(cfg, Arc::new(Catalog::builtin())).unwrap_or_else(|e| panic!("{name}: {e}"));
        let role = &g.cat.roles[g.hero().role];
        assert_eq!(&role.name, name);
        assert!(role.allows_race(&g.cat.races[g.hero().race].noun), "{name}: race");
        assert!(!out.view.inventory.is_empty(), "{name}: inventory");
        assert!(out.view.status.hp > 0 && out.view.status.ac <= 10, "{name}: status");
        let classes: Vec<ObjectClass> = out.view.inventory.iter().map(|e| e.class).collect();
        let worn = out.view.inventory.iter().filter(|e| e.equipped.as_deref() == Some("being worn")).count();
        if classes.contains(&ObjectClass::Armor) {
            assert!(worn > 0, "{name}: armor is worn");
        }
        if classes.contains(&ObjectClass::Spbook) {
            assert!(!g.hero().spells.is_empty(), "{name}: knows its spellbook");
        }
        let letters: Vec<char> = out.view.inventory.iter().map(|e| e.letter).collect();
        let mut unique = letters.clone();
        unique.dedup();
        assert_eq!(letters, unique, "{name}: inventory letters");
    }
}

#[test]
fn role_details_follow_u_init() {
    let (g, out) = new_game(1, "Wizard", false);
    let wielded: Vec<_> = out.view.inventory.iter().filter(|e| e.equipped.as_deref().is_some_and(|l| l.starts_with("weapon in hand"))).collect();
    assert!(wielded.len() == 1 && wielded[0].name.contains("quarterstaff"), "{:?}", out.view.inventory);
    let force_bolt = g.cat.object_id("SPE_FORCE_BOLT").unwrap();
    assert!(g.hero().spells.iter().any(|s| s.book == force_bolt));
    assert!(out.view.spells[0].failure_percent < 20, "{:?}", out.view.spells[0]);

    let (_, out) = new_game(1, "Healer", false);
    assert!(out.view.status.gold >= 1001);

    let (g, _) = new_game(1, "Samurai", true);
    assert!(g.monsters_here().iter().any(|m| g.mon(*m).unwrap().name.as_deref() == Some("Hachi")));
}

#[test]
fn bad_role_choices_are_rejected() {
    let cfg = NewGame { role: Some("Pirate".into()), data_dir: None, ..Default::default() };
    assert!(Game::new(cfg, Arc::new(Catalog::builtin())).is_err());
    let cfg = NewGame { role: Some("Valkyrie".into()), race: Some("orc".into()), data_dir: None, ..Default::default() };
    assert!(Game::new(cfg, Arc::new(Catalog::builtin())).is_err());
}
