//! The command/prompt state machine and the shape of a turn's outcome.

use super::*;
use crate::command::{PromptKind, TurnState};
use crate::geom::Dir;

const ROOM: &[&str] = &[
    "-------",
    "|.....|",
    "|..@..+",
    "|.....|",
    "-------",
];

#[test]
fn new_game_greets_and_waits() {
    let (g, out) = new_game(3, "Valkyrie", true);
    assert!(said(&out, "welcome to NetHack!  You are a"), "{:?}", messages(&out));
    assert_eq!(out.state, TurnState::Idle);
    assert_eq!(out.view.hero, g.hero().pos);
    assert_eq!(g.turn(), 1);
    assert!(out.view.monsters.iter().any(|m| m.tame), "starting pet is visible");
    assert!(!out.view.inventory.is_empty());
}

#[test]
fn missing_argument_asks_and_choice_completes_it() {
    let mut g = arena("Valkyrie", ROOM);
    let out = submit(&mut g, Command::Close(None));
    let TurnState::NeedChoice(p) = &out.state else { panic!("expected a prompt, got {:?}", out.state) };
    assert_eq!(p.kind, PromptKind::Direction { vertical: false });
    assert_eq!(g.submit(Command::Rest), Err(CommandError::ChoicePending));
    let out = choose(&mut g, Choice::Dir(Dir::N)).unwrap();
    assert_eq!(out.state, TurnState::Idle);
    assert!(said(&out, "You see no door there."));
}

#[test]
fn cancel_closes_prompt_without_time() {
    let mut g = arena("Valkyrie", ROOM);
    submit(&mut g, Command::Open(None));
    let turn = g.turn();
    let out = g.submit(Command::Cancel).unwrap();
    assert_eq!(out.state, TurnState::Idle);
    assert!(said(&out, "Never mind."));
    assert_eq!(g.turn(), turn);
}

#[test]
fn choose_without_prompt_is_rejected() {
    let mut g = arena("Valkyrie", ROOM);
    assert_eq!(choose(&mut g, Choice::Yes), Err(CommandError::NoPrompt));
    assert_eq!(g.submit(Command::Cancel), Err(CommandError::NoPrompt));
}

#[test]
fn wrong_kind_of_answer_keeps_prompt_open() {
    let mut g = arena("Valkyrie", ROOM);
    submit(&mut g, Command::Open(None));
    assert_eq!(choose(&mut g, Choice::Yes), Err(CommandError::InvalidChoice));
    assert!(matches!(g.state(), TurnState::NeedChoice(_)));
}

#[test]
fn outcome_state_survives_json() {
    let (g, out) = new_game(4, "Wizard", true);
    let text = serde_json::to_string(&out).unwrap();
    let back: TurnOutcome = serde_json::from_str(&text).unwrap();
    assert_eq!(back, out);
    let world = serde_json::to_string(g.world()).unwrap();
    assert!(world.len() > 1000);
}
