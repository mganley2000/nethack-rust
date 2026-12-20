//! Behavior the agent playtests found wrong, checked against vanilla.

use std::sync::Arc;

use nethack_content::{Catalog, ObjectClass};

use super::*;
use crate::game::NewGame;

fn start(seed: u64, role: &str, race: &str) -> (Game, TurnOutcome) {
    let cfg = NewGame { seed, role: Some(role.into()), race: Some(race.into()), data_dir: None, pet: false, ..Default::default() };
    Game::new(cfg, Arc::new(Catalog::builtin())).expect("new game")
}

fn kit(g: &Game, class: ObjectClass) -> Vec<(String, i32, i32)> {
    g.w.hero
        .inventory
        .iter()
        .filter_map(|id| g.obj(*id))
        .filter(|o| g.cat.object(o.kind).class == class)
        .map(|o| (g.cat.object(o.kind).id.clone(), o.quantity, o.spe))
        .collect()
}

#[test]
fn starting_wands_are_charged() {
    for seed in 1..20 {
        let (g, _) = start(seed, "Wizard", "human");
        for (id, _, spe) in kit(&g, ObjectClass::Wand) {
            if id != "WAN_WISHING" {
                assert!(spe >= 3, "seed {seed}: {id} has {spe} charges");
            }
        }
    }
    let (g, _) = start(11, "Tourist", "human");
    let camera = kit(&g, ObjectClass::Tool).into_iter().find(|t| t.0 == "EXPENSIVE_CAMERA").unwrap();
    assert!((30..100).contains(&camera.2), "camera has {} charges", camera.2);
}

#[test]
fn random_kit_items_are_made_one_at_a_time() {
    for seed in 1..10 {
        let (g, _) = start(seed, "Wizard", "human");
        let rings = kit(&g, ObjectClass::Ring);
        assert_eq!(rings.len(), 2, "seed {seed}: {rings:?}");
        assert_ne!(rings[0].0, rings[1].0, "two of the same ring");
        assert!(rings.iter().all(|r| !g.cat.object(g.cat.object_id(&r.0).unwrap()).charged || r.2 > 0), "{rings:?}");
        let (g, _) = start(seed, "Priest", "human");
        let books = kit(&g, ObjectClass::Spbook);
        assert_eq!(books.len(), 2, "seed {seed}: {books:?}");
        assert!(books.iter().any(|b| g.cat.object(g.cat.object_id(&b.0).unwrap()).spell_level() == 1), "{books:?}");
    }
    let (g, _) = start(11, "Tourist", "human");
    let food: i32 = kit(&g, ObjectClass::Food).iter().map(|f| f.1).sum();
    assert!(food >= 10, "{:?}", kit(&g, ObjectClass::Food));
}

#[test]
fn elven_casters_get_an_instrument_and_monks_a_book() {
    let (g, _) = start(2, "Wizard", "elf");
    let instruments = ["WOODEN_FLUTE", "TOOLED_HORN", "WOODEN_HARP", "BELL", "BUGLE", "LEATHER_DRUM"];
    assert!(kit(&g, ObjectClass::Tool).iter().any(|t| instruments.contains(&t.0.as_str())), "{:?}", kit(&g, ObjectClass::Tool));
    let (g, _) = start(3, "Monk", "human");
    assert_eq!(kit(&g, ObjectClass::Spbook).len(), 1);
    assert_eq!(g.w.hero.spells.len(), 1);
}

#[test]
fn a_known_spell_means_enough_energy_to_cast_it() {
    for seed in 1..10 {
        let (g, _) = start(seed, "Healer", "human");
        assert!(g.w.hero.pwmax >= 5, "seed {seed}: Pw {}", g.w.hero.pwmax);
    }
}

#[test]
fn starting_hit_points_ignore_constitution() {
    for seed in 1..30 {
        let (g, _) = start(seed, "Valkyrie", "human");
        // Valkyrie 14 + human 2, no random part.
        assert_eq!(g.w.hero.hpmax, 16, "seed {seed}");
    }
}

#[test]
fn the_welcome_uses_the_role_greeting() {
    let (_, out) = start(1, "Valkyrie", "human");
    assert!(said(&out, "Velkommen Agent, welcome to NetHack!  You are a neutral human Valkyrie."), "{:?}", messages(&out));
    let (_, out) = start(1, "Samurai", "human");
    assert!(said(&out, "Konnichi wa Agent, welcome to NetHack!  You are a lawful ") && said(&out, "male human Samurai."), "{:?}", messages(&out));
    let (_, out) = start(1, "Wizard", "human");
    assert!(messages(&out)[0].starts_with("Hello Agent, welcome"), "{:?}", messages(&out));
}
