//! A save from vanilla NetHack 5.0.1: Agent, a lawful female human Monk
//! on turn 5 of dungeon level 1 with her little dog, converted with
//! `sfctool -c`.

use std::io::Read;
use std::sync::Arc;

use nethack_content::{Catalog, ObjectClass};
use nethack_engine::hero::{Alignment, Gender};
use nethack_engine::save::Importer;
use nethack_engine::world::Terrain;
use nethack_engine::{Command, Game, LevelKey};
use nethack_import::{read_vanilla_save, VanillaImporter};

fn sample() -> String {
    let gz = include_bytes!("data/agent-monk.exportascii.gz");
    let mut text = String::new();
    flate2::read::GzDecoder::new(&gz[..]).read_to_string(&mut text).unwrap();
    text
}

fn import() -> Game {
    VanillaImporter::default().import(sample().as_bytes(), Arc::new(Catalog::builtin())).unwrap()
}

#[test]
fn the_whole_file_is_read_in_layout_order() {
    let cat = Catalog::builtin();
    let save = read_vanilla_save(&sample(), &cat).unwrap();
    assert!(save.plname.starts_with("Agent\0"));
    assert_eq!(save.current.dlvl, 1);
    assert_eq!(save.state.moves, 5);
    assert!(save.levels.is_empty());
    // The player's fruit option, from deep in the game state.
    assert_eq!(save.state.pl_fruit, "plum");
}

#[test]
fn the_character_comes_across() {
    let g = import();
    let cat = g.catalog();
    let h = g.hero();
    assert_eq!(h.name, "Agent");
    assert_eq!(cat.roles[h.role].name, "Monk");
    assert_eq!(cat.races[h.race].noun, "human");
    assert_eq!(h.gender, Gender::Female);
    assert_eq!(h.alignment, Alignment::Lawful);
    assert_eq!(h.level, LevelKey::new(0, 1));
    assert_eq!(g.turn(), 5);
    assert_eq!(h.xlevel, 1);
    assert!(h.hp > 0 && h.hp <= h.hpmax);
    assert!((3..=25).contains(&h.attrs[0]));
}

#[test]
fn the_monks_kit_is_worn_and_known() {
    let g = import();
    let cat = g.catalog();
    let w = g.world();
    let h = g.hero();
    let kind = |id| w.objects.get(id).map(|o| cat.object(o.kind).id.clone()).unwrap();
    assert_eq!(h.equipment.gloves.map(kind).as_deref(), Some("LEATHER_GLOVES"));
    assert_eq!(h.equipment.cloak.map(kind).as_deref(), Some("ROBE"));
    assert_eq!(h.inventory.len(), 10);
    let letters: String = h.inventory.iter().filter_map(|o| w.objects.get(*o).and_then(|o| o.inv_letter)).collect();
    assert_eq!(letters, "abcdefghij");
    let book = h.inventory.iter().find(|o| w.objects.get(**o).is_some_and(|o| cat.object(o.kind).class == ObjectClass::Spbook)).unwrap();
    let book_kind = w.objects.get(*book).unwrap().kind;
    assert!(h.spells.iter().any(|s| s.book == book_kind));
    assert!(w.discoveries.known.contains(&book_kind));
}

#[test]
fn the_pet_monsters_and_map_come_across() {
    let g = import();
    let cat = g.catalog();
    let w = g.world();
    let h = g.hero();
    assert_eq!(h.pos, nethack_engine::Pos::new(60, 16));
    let mut kinds: Vec<&str> = w.monsters.iter().map(|(_, m)| cat.monster(m.kind).id.as_str()).collect();
    kinds.sort();
    assert_eq!(kinds, ["GRID_BUG", "LICHEN", "LICHEN", "LITTLE_DOG"]);
    let dog = w.monsters.iter().find(|(_, m)| cat.monster(m.kind).id == "LITTLE_DOG").map(|(_, m)| m).unwrap();
    assert_eq!(dog.tame, Some(10));
    assert_eq!(dog.pos, nethack_engine::Pos::new(61, 16));
    assert!(w.monsters.iter().filter(|(_, m)| m.tame.is_none()).all(|(_, m)| !m.peaceful));
    let lvl = w.levels.iter().find(|l| l.key == h.level).unwrap();
    assert!(lvl.terrain(h.pos).is_walkable());
    assert!(lvl.stairs.iter().any(|s| s.up) && lvl.stairs.iter().any(|s| !s.up));
    assert!(lvl.rooms.iter().any(|r| r.contains(h.pos)));
    assert!(lvl.stairs.iter().all(|s| matches!(lvl.terrain(s.pos), Terrain::Stairs { .. })));
    assert_eq!(w.dungeon.dungeons[0].name, "The Dungeons of Doom");
}

#[test]
fn the_imported_downstairs_lead_to_level_two() {
    let g = import();
    let w = g.world();
    let lvl = w.levels.iter().find(|l| l.key == g.hero().level).unwrap();
    let down = lvl.stairs.iter().find(|s| !s.up).unwrap();
    assert_eq!(down.dest, Some(LevelKey::new(0, 2)), "{:?}", lvl.stairs);
    assert!(lvl.stairs.iter().filter(|s| s.up).all(|s| s.dest.is_none()), "{:?}", lvl.stairs);
    let mut w = g.world().clone();
    w.hero.pos = down.pos;
    let mut g = Game::from_imported_world(w, Arc::new(Catalog::builtin()));
    let out = g.submit(Command::GoDown).unwrap();
    assert_eq!(g.hero().level, LevelKey::new(0, 2), "{:?}", out.events);
}

#[test]
fn an_imported_game_plays_and_saves() {
    let mut g = import();
    for _ in 0..10 {
        g.submit(Command::Search).unwrap();
    }
    assert!(g.turn() > 5);
    let text = g.save_to_string().unwrap();
    let back = Game::load_from_str(&text, Arc::new(Catalog::builtin())).unwrap();
    assert_eq!(back.hero().name, "Agent");
}
