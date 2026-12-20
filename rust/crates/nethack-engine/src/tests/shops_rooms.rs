//! Stasis, gas clouds, punishment, shop fees and credit, Kops, vaults, and
//! the rarer special rooms.

use super::*;
use crate::command::{PromptKind, TurnState};
use crate::entity::Buc;

const HALL: &[&str] = &["-----------", "|.........|", "|.@.......|", "|.........|", "-----------"];

fn give(g: &mut Game, kind: &str, buc: Buc, spe: i32) -> ObjectId {
    let k = g.kind_of(kind);
    let o = g.make_object(k, false);
    if let Some(x) = g.obj_mut(o) {
        x.buc = buc;
        x.spe = spe;
    }
    g.give_hero(o)
}

// ----- stasis -----

#[test]
fn stasis_stops_teleporting_for_a_while() {
    let mut g = arena("Valkyrie", HALL);
    let wand = give(&mut g, "WAN_STASIS", Buc::Uncursed, 4);
    submit(&mut g, Command::Zap { item: Some(wand), aim: None, text: None });
    assert!(g.teleport_blocked());
    let scroll = give(&mut g, "SCR_TELEPORTATION", Buc::Uncursed, 0);
    let out = submit(&mut g, Command::Read { item: Some(scroll), target: None, text: None });
    assert!(said(&out, "A mysterious force prevents you from teleporting!"), "{:?}", messages(&out));
    for _ in 0..40 {
        submit(&mut g, Command::Rest);
    }
    assert!(!g.teleport_blocked(), "stasis wears off");
}

// ----- gas clouds -----

#[test]
fn stinking_cloud_asks_where_and_chokes() {
    let mut g = arena("Valkyrie", HALL);
    let scroll = give(&mut g, "SCR_STINKING_CLOUD", Buc::Uncursed, 0);
    let out = submit(&mut g, Command::Read { item: Some(scroll), target: None, text: None });
    assert!(said(&out, "You have found a scroll of stinking cloud!"));
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if matches!(p.kind, PromptKind::Position { .. })));
    let spot = g.w.hero.pos.offset(4, 0);
    let k = g.cat.monster_id("JACKAL").unwrap();
    let jackal = g.make_monster(k, spot, crate::gen::MakeOpts { peaceful: Some(false), asleep: Some(true), no_items: true, group: false, no_wait: true }).unwrap();
    choose(&mut g, Choice::Pos(spot)).unwrap();
    assert!(g.gas_at(spot));
    assert!(out.view.cell(spot).is_some());
    for _ in 0..3 {
        submit(&mut g, Command::Search);
    }
    assert!(g.mon(jackal).is_none(), "jackals don't survive poison gas");
    for _ in 0..20 {
        submit(&mut g, Command::Search);
    }
    assert!(!g.gas_at(spot), "the cloud dissipates");
}

#[test]
fn clouds_out_of_sight_fizzle() {
    let mut g = arena("Valkyrie", HALL);
    let scroll = give(&mut g, "SCR_STINKING_CLOUD", Buc::Uncursed, 0);
    submit(&mut g, Command::Read { item: Some(scroll), target: None, text: None });
    let out = choose(&mut g, Choice::Pos(crate::geom::Pos::new(70, 15))).unwrap();
    assert!(said(&out, "The scroll crumbles with a whiff of rotten eggs."));
}

// ----- punishment -----

#[test]
fn punishment_drags_and_remove_curse_frees() {
    let mut g = arena("Valkyrie", HALL);
    let scroll = give(&mut g, "SCR_PUNISHMENT", Buc::Uncursed, 0);
    let out = submit(&mut g, Command::Read { item: Some(scroll), target: None, text: None });
    assert!(said(&out, "You are being punished for your misbehavior!"));
    let p = g.punished().expect("ball and chain");
    let start = g.w.hero.pos;
    for _ in 0..4 {
        submit(&mut g, Command::Move(crate::geom::Dir::E));
    }
    let ball_pos = match g.obj(p.ball).unwrap().loc {
        crate::entity::ObjLoc::Floor { pos, .. } => pos,
        other => panic!("ball at {other:?}"),
    };
    assert!(ball_pos != start, "the ball was dragged along");
    assert!(ball_pos.dist(g.w.hero.pos) <= 2);
    submit(&mut g, Command::PickUp(Some(vec![p.chain])));
    assert!(g.obj(p.chain).is_some_and(|o| o.loc != crate::entity::ObjLoc::Hero), "the chain can't be picked up");
    let rc = give(&mut g, "SCR_REMOVE_CURSE", Buc::Uncursed, 0);
    submit(&mut g, Command::Read { item: Some(rc), target: None, text: None });
    assert!(g.punished().is_none());
    assert!(g.obj(p.ball).is_some(), "the ball stays behind");
}
