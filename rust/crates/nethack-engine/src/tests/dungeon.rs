//! Ordinary levels from a fixed seed, laid out by the vanilla `dungeon.lua`.

use std::sync::Arc;

use nethack_content::Catalog;

use super::*;
use crate::game::default_data_dir;

fn vanilla_game(seed: u64) -> Option<Game> {
    let data_dir = default_data_dir()?;
    let cfg = NewGame { seed, role: Some("Samurai".into()), data_dir: Some(data_dir), pet: false, ..Default::default() };
    Some(Game::new(cfg, Arc::new(Catalog::builtin())).expect("new game").0)
}

/// Stand on the down stairs and take them.
fn descend(g: &mut Game) -> TurnOutcome {
    g.w.hero.pos = g.lvl().stair(false).expect("down stairs").pos;
    submit(g, Command::GoDown)
}

#[test]
fn descend_twelve_levels_and_climb_back() {
    let Some(mut g) = vanilla_game(21) else { return };
    let mut path = vec![(g.here(), g.hero().pos)];
    for depth in 2..=12 {
        let out = descend(&mut g);
        assert_eq!(out.view.status.depth, depth);
        let up = g.lvl().stair(true).expect("up stairs");
        assert_eq!(g.hero().pos, up.pos, "arrive on the up stairs");
        assert_eq!(up.dest, Some(path.last().unwrap().0));
        path.push((g.here(), g.hero().pos));
    }
    assert_eq!(g.world().deepest, 12);
    path.pop();
    for depth in (1..12).rev() {
        g.w.hero.pos = g.lvl().stair(true).expect("up stairs").pos;
        let out = submit(&mut g, Command::GoUp);
        assert_eq!(out.view.status.depth, depth);
        assert_eq!(g.lvl().stair(false).map(|s| s.pos), Some(g.hero().pos), "arrive on the down stairs");
        assert_eq!(g.here(), path.pop().unwrap().0);
    }
}

#[test]
fn every_level_is_walkable_from_its_up_stairs() {
    let Some(mut g) = vanilla_game(8) else { return };
    for _ in 0..8 {
        let lvl = g.lvl();
        let start = lvl.stair(true).expect("up stairs").pos;
        let goal = lvl.stair(false).expect("down stairs").pos;
        let passable = |p: Pos| {
            let t = lvl.terrain(p);
            t.is_walkable() || matches!(t, Terrain::Door(_) | Terrain::SecretDoor | Terrain::SecretCorridor)
        };
        let mut seen = std::collections::HashSet::from([start]);
        let mut frontier = vec![start];
        while let Some(p) = frontier.pop() {
            for q in p.neighbors() {
                if passable(q) && seen.insert(q) {
                    frontier.push(q);
                }
            }
        }
        assert!(seen.contains(&goal), "level {:?}: down stairs unreachable", g.here());
        descend(&mut g);
    }
}

#[test]
fn same_seed_same_dungeon() {
    let (Some(mut a), Some(mut b)) = (vanilla_game(5), vanilla_game(5)) else { return };
    for _ in 0..4 {
        descend(&mut a);
        descend(&mut b);
    }
    let ta: Vec<Terrain> = Pos::all().map(|p| a.lvl().terrain(p)).collect();
    let tb: Vec<Terrain> = Pos::all().map(|p| b.lvl().terrain(p)).collect();
    assert_eq!(ta, tb);
    assert_eq!(a.hero().pos, b.hero().pos);
}

#[test]
fn mines_are_caves_reached_by_branch_stairs() {
    let Some(mut g) = vanilla_game(13) else { return };
    let mines = g.w.dungeon.dungeon_named("The Gnomish Mines").unwrap();
    let branch = g.w.dungeon.branches.iter().find(|b| b.to.dungeon == mines).unwrap().clone();
    while g.here() != branch.from {
        descend(&mut g);
    }
    let (stairs, dest) = g.lvl().branch.expect("branch stairs on the fork level");
    assert_eq!(dest, branch.to);
    g.w.hero.pos = stairs;
    let out = submit(&mut g, Command::GoDown);
    assert_eq!(g.here(), branch.to);
    assert!(g.lvl().rooms.is_empty(), "the Mines filler is a cave");
    assert_eq!(out.view.status.dungeon, "The Gnomish Mines");
    submit(&mut g, Command::GoUp);
    assert_eq!(g.here(), branch.from);
    assert_eq!(g.hero().pos, stairs);
}
