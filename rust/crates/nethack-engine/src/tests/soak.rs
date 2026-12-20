//! Random play across seeds: nothing panics and the state machine holds.

use std::sync::Arc;

use nethack_content::Catalog;

use super::*;
use crate::command::{PromptKind, TurnState};
use crate::game::default_data_dir;
use crate::geom::Dir;
use crate::rng::Rng;

/// A plausible answer to whatever the prompt asks, or now and then a cancel.
fn answer(prompt: &crate::command::Prompt, rng: &mut Rng) -> Command {
    if rng.rn2(10) == 0 {
        return Command::Cancel;
    }
    let choice = match &prompt.kind {
        PromptKind::Direction { .. } => Choice::Dir(Dir::ALL[rng.rn2(8) as usize]),
        PromptKind::YesNo => {
            if rng.rn2(2) == 0 {
                Choice::Yes
            } else {
                Choice::No
            }
        }
        PromptKind::Item { options } => Choice::Item(options[rng.rn2(options.len() as i32) as usize].id),
        PromptKind::Menu { options, multiple: true } => Choice::Items(options.iter().filter_map(|o| o.object).collect()),
        PromptKind::Menu { options, .. } => Choice::Index(options[0].index),
        PromptKind::Text => {
            let samples = if prompt.text.starts_with("Which ring-finger") {
                ["l", "r", "l"]
            } else if prompt.text.starts_with("To what level") {
                ["1", "2", "*"]
            } else {
                ["newt", "blessed +2 long sword", "Elbereth"]
            };
            Choice::Text(samples[rng.rn2(3) as usize].into())
        }
        PromptKind::Position { start } => Choice::Pos(start.offset(rng.rn2(5) - 2, rng.rn2(5) - 2)),
    };
    Command::Choose(choice)
}

fn random_command(g: &Game, rng: &mut Rng) -> Command {
    // Never climb out of the dungeon; it would end the run early.
    let on_exit = g.here() == crate::world::LevelKey::new(0, 1) && g.lvl().stair(true).is_some_and(|s| s.pos == g.hero().pos);
    match rng.rn2(40) {
        34 => Command::Kick(None),
        35 => Command::Chat(None),
        36 => Command::Offer(None),
        37 => Command::Pay,
        38 => Command::Sit,
        39 => Command::Engrave { with: None, text: None },
        0 => Command::Search,
        1 => Command::Rest,
        2 => Command::PickUp(None),
        3 => Command::Drop(None),
        4 => Command::Open(None),
        5 => Command::Close(None),
        6 => Command::Wield(None),
        7 => Command::GoDown,
        8 if !on_exit => Command::GoUp,
        9 => Command::Wear(None),
        10 => Command::TakeOff(None),
        11 => Command::Fight(Dir::ALL[rng.rn2(8) as usize]),
        12 => Command::Eat(None),
        13 => Command::Quaff(None),
        14 => Command::Read { item: None, target: None, text: None },
        15 => Command::Zap { item: None, aim: None, text: None },
        16 => Command::Throw { item: None, dir: None },
        17 => Command::Fire(None),
        18 => Command::Cast { spell: None, aim: None },
        19 => Command::Apply { item: None, aim: None, target: None },
        20 => Command::Loot(None),
        21 => Command::PutOn(None),
        22 => Command::Remove(None),
        23 if rng.rn2(10) == 0 => Command::Pray,
        _ => Command::Move(Dir::ALL[rng.rn2(8) as usize]),
    }
}

#[test]
fn random_play_never_panics() {
    let catalog = Arc::new(Catalog::builtin());
    for seed in 1..=4u64 {
        // Cycle through roles so spellcasters and archers get exercised.
        let role = ["Wizard", "Ranger", "Priest", "Valkyrie"][(seed as usize - 1) % 4];
        let cfg = NewGame { seed, role: Some(role.into()), data_dir: default_data_dir(), ..Default::default() };
        let (mut g, _) = Game::new(cfg, catalog.clone()).unwrap();
        let mut rng = Rng::new(seed * 7919);
        for step in 0..2500 {
            if g.is_over() {
                break;
            }
            // Head for the stairs now and then so play covers several levels.
            if step % 300 == 299 {
                if let Some(s) = g.lvl().stair(false).map(|s| s.pos) {
                    g.w.hero.pos = s;
                }
            }
            let cmd = match g.state().clone() {
                TurnState::NeedChoice(p) => answer(&p, &mut rng),
                _ => random_command(&g, &mut rng),
            };
            match g.submit(cmd) {
                Ok(out) => {
                    assert_eq!(&out.state, g.state());
                    assert_eq!(out.view.hero, g.hero().pos);
                    assert!(g.lvl().terrain(g.hero().pos).is_walkable() || g.hero_has(nethack_content::Property::PassesWalls));
                }
                Err(CommandError::GameOver) => break,
                Err(e) => panic!("seed {seed} step {step}: {e}"),
            }
        }
        for (id, m) in g.w.monsters.iter() {
            let lvl = g.level(m.level).expect("monster level exists");
            assert_eq!(lvl.monster_at(m.pos), Some(id), "seed {seed}: monster grid out of sync");
        }
    }
}
