//! Random play across seeds: nothing panics and the state machine holds.

use std::sync::Arc;

use nethack_content::Catalog;

use super::*;
use crate::command::{PromptKind, TurnState};
use crate::game::default_data_dir;
use crate::geom::Dir;
use crate::rng::Rng;

/// A plausible answer to whatever the prompt asks.
fn answer(prompt: &crate::command::Prompt, rng: &mut Rng) -> Command {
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
        PromptKind::Text => Choice::Text("Elbereth".into()),
    };
    Command::Choose(choice)
}

fn random_command(g: &Game, rng: &mut Rng) -> Command {
    // Never climb out of the dungeon; it would end the run early.
    let on_exit = g.here() == crate::world::LevelKey::new(0, 1) && g.lvl().stair(true).is_some_and(|s| s.pos == g.hero().pos);
    match rng.rn2(20) {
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
        _ => Command::Move(Dir::ALL[rng.rn2(8) as usize]),
    }
}

#[test]
fn random_play_never_panics() {
    let catalog = Arc::new(Catalog::builtin());
    for seed in 1..=4u64 {
        let cfg = NewGame { seed, data_dir: default_data_dir(), ..Default::default() };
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
