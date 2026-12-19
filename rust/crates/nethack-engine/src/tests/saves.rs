//! Saves, bones, and high scores.

use std::path::PathBuf;
use std::sync::Arc;

use nethack_content::Catalog;

use super::*;
use crate::command::TurnState;
use crate::entity::{Buc, ObjLoc};
use crate::geom::Dir;
use crate::save::{self, SaveError, ScoreEntry};
use crate::world::LevelKey;

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nethack-rs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A fixed, varied command stream.
fn script(i: usize) -> Command {
    match i % 9 {
        0 => Command::Search,
        1 => Command::Rest,
        2 => Command::PickUp(None),
        _ => Command::Move(Dir::ALL[(i * 7 + i / 3) % 8]),
    }
}

fn run(g: &mut Game, i: usize) -> Result<TurnOutcome, CommandError> {
    match g.state().clone() {
        TurnState::NeedChoice(_) => g.submit(Command::Cancel),
        _ => g.submit(script(i)),
    }
}

#[test]
fn a_loaded_game_continues_exactly_like_the_original() {
    let cfg = NewGame { seed: 77, data_dir: crate::game::default_data_dir(), ..Default::default() };
    let cat = Arc::new(Catalog::builtin());
    let (mut g, _) = Game::new(cfg, cat.clone()).unwrap();
    for i in 0..150 {
        let _ = run(&mut g, i);
    }
    let text = g.save_to_string().unwrap();
    let mut copy = Game::load_from_str(&text, cat).unwrap();
    assert_eq!(copy.save_to_string().unwrap(), text, "loading then saving changes nothing");
    assert_eq!(copy.view(), g.view());
    for i in 150..350 {
        let a = run(&mut g, i);
        let b = run(&mut copy, i);
        assert_eq!(a, b, "command {i} diverged");
    }
    assert_eq!(copy.save_to_string().unwrap(), g.save_to_string().unwrap());
}

#[test]
fn an_open_prompt_survives_saving() {
    let mut g = arena("Valkyrie", &["-----", "|.@+.", "-----"]);
    submit(&mut g, Command::Open(None));
    let text = g.save_to_string().unwrap();
    let mut copy = Game::load_from_str(&text, Arc::new(Catalog::builtin())).unwrap();
    assert!(matches!(copy.state(), TurnState::NeedChoice(_)));
    let out = copy.submit(Command::Choose(Choice::Dir(Dir::E))).unwrap();
    assert!(said(&out, "The door opens.") || said(&out, "The door is stuck."), "{:?}", messages(&out));
}

#[test]
fn bad_save_files_are_rejected() {
    let (g, _) = new_game(3, "Valkyrie", false);
    let cat = Arc::new(Catalog::builtin());
    let text = g.save_to_string().unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["version"] = serde_json::json!(save::SAVE_VERSION + 1);
    assert!(matches!(Game::load_from_str(&v.to_string(), cat.clone()), Err(SaveError::Version { .. })));
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["catalog"] = serde_json::json!("something else");
    assert!(matches!(Game::load_from_str(&v.to_string(), cat.clone()), Err(SaveError::Catalog { .. })));
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["format"] = serde_json::json!("nethack-rs-bones");
    assert!(matches!(Game::load_from_str(&v.to_string(), cat.clone()), Err(SaveError::Format(_))));
    assert!(matches!(Game::load_from_str("not a save", cat), Err(SaveError::Format(_))));
}

#[test]
fn save_files_round_trip_on_disk() {
    let dir = temp_dir("savefile");
    let (g, _) = new_game(8, "Wizard", true);
    let path = dir.join("save.json");
    save::save_file(&path, &g).unwrap();
    let back = save::load_file(&path, Arc::new(Catalog::builtin())).unwrap();
    assert_eq!(back.hero().name, g.hero().name);
    assert_eq!(back.view(), g.view());
    assert!(!dir.join("save.tmp").exists(), "the temporary file is renamed away");
    let packed = std::fs::metadata(&path).unwrap().len() as usize;
    let plain = g.save_to_string().unwrap().len();
    assert!(packed * 4 < plain, "gzip shrinks the save: {packed} vs {plain} bytes");
    // Plain JSON saves still load.
    let plain_path = dir.join("plain.json");
    std::fs::write(&plain_path, g.save_to_string().unwrap()).unwrap();
    assert!(save::load_file(&plain_path, Arc::new(Catalog::builtin())).is_ok());
    let _ = std::fs::remove_dir_all(dir);
}

fn entry(name: &str, score: i64) -> ScoreEntry {
    ScoreEntry {
        name: name.into(),
        role: "Valkyrie".into(),
        race: "human".into(),
        gender: "female".into(),
        alignment: "neutral".into(),
        score,
        depth: 3,
        deepest: 3,
        turn: 1000,
        cause: "killed by a jackal".into(),
        kind: crate::command::EndKind::Died,
        hp: 0,
        hpmax: 16,
    }
}

#[test]
fn high_scores_stay_sorted() {
    let dir = temp_dir("scores");
    let path = dir.join("scores.json");
    assert_eq!(save::record_score(&path, entry("a", 100)).unwrap(), Some(1));
    assert_eq!(save::record_score(&path, entry("b", 500)).unwrap(), Some(1));
    assert_eq!(save::record_score(&path, entry("c", 300)).unwrap(), Some(2));
    let names: Vec<String> = save::load_scores(&path).into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["b", "c", "a"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn finished_games_have_a_score_line() {
    let (mut g, _) = new_game(2, "Valkyrie", false);
    assert!(g.score_entry().is_none());
    submit(&mut g, Command::GoUp);
    choose(&mut g, Choice::Yes).unwrap();
    let e = g.score_entry().unwrap();
    assert_eq!(e.kind, crate::command::EndKind::Escaped);
    assert_eq!(e.role, "Valkyrie");
}

/// A game standing on `level` of the Dungeons of Doom (no special levels).
fn on_level(seed: u64, level: u8) -> Game {
    let (mut g, _) = new_game(seed, "Valkyrie", false);
    for _ in 1..level {
        g.w.hero.pos = g.lvl().stair(false).unwrap().pos;
        submit(&mut g, Command::GoDown);
    }
    assert_eq!(g.here(), LevelKey::new(0, level));
    g
}

fn on_level_three(seed: u64) -> Game {
    on_level(seed, 3)
}

#[test]
fn bones_carry_a_ghost_and_cursed_belongings() {
    let mut dead = on_level_three(4);
    let death = dead.hero().pos;
    let carried = dead.hero().inventory.len();
    let bones = dead.snapshot_bones();
    assert_eq!(bones.key, LevelKey::new(0, 3));

    let (mut g, _) = new_game(9, "Wizard", false);
    assert!(g.level(bones.key).is_none());
    g.load_bones_level(bones.clone());
    assert!(g.events.iter().any(|e| matches!(e, GameEvent::BonesLoaded { key } if *key == bones.key)));
    let lvl = g.level(bones.key).unwrap().clone();
    let ghost = g.w.monsters.iter().find(|(_, m)| m.level == bones.key && g.cat.monster(m.kind).id == "GHOST");
    let (ghost_id, ghost) = ghost.expect("a ghost");
    assert_eq!(ghost.name.as_deref(), Some(dead.hero().name.as_str()));
    assert_eq!(lvl.monster_at(ghost.pos), Some(ghost_id));
    let pile = lvl.objects_at(death).to_vec();
    assert!(pile.len() >= carried, "{} of {carried} belongings", pile.len());
    let cursed = pile.iter().filter(|o| g.obj(**o).unwrap().buc == Buc::Cursed).count();
    assert!(cursed * 2 >= pile.len(), "most are cursed: {cursed}/{}", pile.len());
    // Every reference points at an entity of this game.
    for (p, ids) in lvl.objects.iter() {
        for id in ids {
            assert_eq!(g.obj(*id).unwrap().loc, ObjLoc::Floor { level: bones.key, pos: p });
        }
    }
    for (p, slot) in lvl.monsters.iter() {
        if let Some(m) = slot {
            assert_eq!(g.mon(*m).unwrap().pos, p);
        }
    }
    assert!(lvl.stairs.iter().all(|s| s.dest.is_some()));
}

#[test]
fn bones_files_round_trip() {
    let dir = temp_dir("bones");
    let mut dead = on_level_three(5);
    let bones = dead.snapshot_bones();
    let path = save::save_bones_file(&dir, &bones).unwrap().expect("written");
    assert!(path.ends_with(bones.file_name()));
    assert!(save::save_bones_file(&dir, &bones).unwrap().is_none(), "the first bones for a level are kept");
    let found = save::load_bones_dir(&dir, &Catalog::builtin());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].key, bones.key);
    let cfg = NewGame { seed: 11, data_dir: None, bones: found, ..Default::default() };
    let (g, _) = Game::new(cfg, Arc::new(Catalog::builtin())).unwrap();
    assert_eq!(g.w.bones_pool.len(), 1);
    save::remove_bones_file(&dir, bones.key);
    assert!(save::load_bones_dir(&dir, &Catalog::builtin()).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deaths_deep_enough_leave_bones() {
    // Vanilla's odds: none above depth 4; at depth 8, two deaths in three.
    let mut shallow = on_level_three(1);
    shallow.w.hero.hp = 1;
    shallow.hurt_hero(10, "a test");
    assert!(shallow.is_over() && shallow.bones().is_none());
    let mut made = 0;
    for seed in 1..=12 {
        let mut g = on_level(seed, 8);
        g.w.hero.hp = 1;
        g.hurt_hero(10, "a test");
        assert!(g.is_over());
        made += g.bones().is_some() as i32;
    }
    assert!(made > 0, "some deaths on level 8 leave bones");
    assert!(made < 12, "but not all");
}
