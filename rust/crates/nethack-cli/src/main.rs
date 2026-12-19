//! Reference terminal client for `nethack-engine`.
//!
//! It only draws the view, reads keys, and answers prompts; every rule lives
//! in the engine. A Godot client is meant to sit on the same API.

mod keys;
mod prompt;
mod render;
mod term;

use std::io;
use std::sync::Arc;

use nethack_engine::{Catalog, Command, Game, GameEvent, NewGame, TurnOutcome, TurnState};

use keys::Input;
use term::Term;

const USAGE: &str = "usage: nethack [--seed N] [--name NAME] [--role ROLE] [--race RACE] [--no-pet]";

fn parse_args() -> Result<NewGame, String> {
    let mut cfg = NewGame { seed: seed_from_clock(), ..Default::default() };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--seed" => cfg.seed = value()?.parse().map_err(|_| "seed must be a number".to_string())?,
            "--name" => cfg.name = value()?,
            "--role" => cfg.role = Some(value()?),
            "--race" => cfg.race = Some(value()?),
            "--no-pet" => cfg.pet = false,
            "-h" | "--help" => return Err(USAGE.into()),
            other => return Err(format!("unknown option {other}\n{USAGE}")),
        }
    }
    Ok(cfg)
}

fn seed_from_clock() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64)
}

fn messages(out: &TurnOutcome) -> Vec<String> {
    out.events
        .iter()
        .filter_map(|e| match e {
            GameEvent::Message(m) => Some(m.clone()),
            _ => None,
        })
        .collect()
}

/// Turn the next key (or keys) into a command, or `None` to quit.
fn read_command(term: &mut Term, game: &Game) -> io::Result<Option<Command>> {
    loop {
        let key = term.key()?;
        match keys::input(&key) {
            Input::Cmd(c) => return Ok(Some(c)),
            Input::FightPrefix => {
                term.top_line("In what direction?")?;
                if let Some(d) = keys::direction(&term.key()?) {
                    return Ok(Some(Command::Fight(d)));
                }
                term.top_line("")?;
            }
            Input::Extended => {
                if let Some(name) = term.read_line("# ")? {
                    match keys::extended(&name) {
                        Some(c) => return Ok(Some(c)),
                        None => term.top_line(&format!("#{name}: unknown extended command."))?,
                    }
                }
            }
            Input::Inventory => {
                let view = game.view();
                let lines: Vec<String> = view.inventory.iter().map(|e| format!("{} - {}", e.letter, e.name)).collect();
                if lines.is_empty() {
                    term.top_line("Not carrying anything.")?;
                } else {
                    term.overlay("Inventory:", &lines)?;
                }
            }
            Input::Help => {
                let lines: Vec<String> = keys::HELP.iter().map(|s| s.to_string()).collect();
                term.overlay("Commands:", &lines)?;
            }
            Input::Redraw => term.redraw()?,
            Input::Quit => {
                term.top_line("Really quit? [yn] (n)")?;
                if matches!(term.key()?.code, crossterm::event::KeyCode::Char('y' | 'Y')) {
                    return Ok(None);
                }
                term.top_line("")?;
            }
            Input::Nothing => {}
        }
    }
}

fn play(game: &mut Game, first: TurnOutcome) -> io::Result<Option<String>> {
    let mut term = Term::new()?;
    let mut out = first;
    loop {
        term.draw(&out.view)?;
        term.messages(&messages(&out))?;
        let cmd = match &out.state {
            TurnState::GameOver(end) => {
                term.messages(&[format!("{} on turn {} with {} points.  --More--", end.cause, end.turn, end.score)])?;
                term.key()?;
                return Ok(Some(format!("{}: {} (turn {}, {} points)", game.hero().name, end.cause, end.turn, end.score)));
            }
            TurnState::NeedChoice(p) => match prompt::answer(&mut term, p)? {
                Some(choice) => Command::Choose(choice),
                None => Command::Cancel,
            },
            TurnState::Idle => match read_command(&mut term, game)? {
                Some(c) => c,
                None => return Ok(None),
            },
        };
        match game.submit(cmd) {
            Ok(next) => out = next,
            Err(e) => {
                term.top_line(&e.to_string())?;
                out = TurnOutcome { events: Vec::new(), view: game.view(), state: game.state().clone() };
            }
        }
    }
}

fn main() {
    let cfg = match parse_args() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let (mut game, first) = match Game::new(cfg, Arc::new(Catalog::builtin())) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("cannot start: {e}");
            std::process::exit(1);
        }
    };
    match play(&mut game, first) {
        Ok(Some(summary)) => println!("{summary}"),
        Ok(None) => println!("Goodbye."),
        Err(e) => {
            eprintln!("terminal error: {e}");
            std::process::exit(1);
        }
    }
}
