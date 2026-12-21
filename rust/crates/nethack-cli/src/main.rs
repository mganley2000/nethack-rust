//! Reference terminal client for `nethack-engine`.
//!
//! It only draws the view, reads keys, and answers prompts; every rule lives
//! in the engine. A Godot client is meant to sit on the same API.

mod keys;
mod prompt;
mod render;
mod term;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nethack_engine::save;
use nethack_engine::{resolve_data_dir, Catalog, Command, EndKind, Ending, Game, GameEvent, NewGame, PlayerView, TurnOutcome, TurnState};

use keys::Input;
use term::Term;

const USAGE: &str = "usage: nethack [--seed N] [--name NAME] [--role ROLE] [--race RACE] [--no-pet] [--dir DIR] [--datadir DIR] [--import FILE]";

struct Options {
    game: NewGame,
    /// Saves, bones, and scores live here.
    dir: PathBuf,
    /// A vanilla save exported with `sfctool -c`.
    import: Option<PathBuf>,
}

fn parse_args() -> Result<Options, String> {
    let mut cfg = NewGame { seed: seed_from_clock(), ..Default::default() };
    let mut dir = PathBuf::from("nethack-data");
    let mut import = None;
    let mut datadir = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--seed" => cfg.seed = value()?.parse().map_err(|_| "seed must be a number".to_string())?,
            "--name" => cfg.name = value()?,
            "--role" => cfg.role = Some(value()?),
            "--race" => cfg.race = Some(value()?),
            "--no-pet" => cfg.pet = false,
            "--dir" => dir = PathBuf::from(value()?),
            "--datadir" => {
                let p = PathBuf::from(value()?);
                if nethack_engine::data_dir_if_valid(&p).is_none() {
                    return Err(format!("{} is not a NetHack dat folder (dungeon.lua missing)", p.display()));
                }
                datadir = Some(p);
            }
            "--import" => import = Some(PathBuf::from(value()?)),
            "-h" | "--help" => return Err(USAGE.into()),
            other => return Err(format!("unknown option {other}\n{USAGE}")),
        }
    }
    cfg.data_dir = resolve_data_dir(datadir);
    Ok(Options { game: cfg, dir, import })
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

/// What the player chose to do instead of a game command.
enum Leave {
    Save,
    Quit,
}

/// Turn the next key (or keys) into a command, or a way out of the game.
fn read_command(term: &mut Term, game: &Game) -> io::Result<Result<Command, Leave>> {
    loop {
        let key = term.key()?;
        match keys::input(&key) {
            Input::Cmd(c) => return Ok(Ok(c)),
            Input::FightPrefix => {
                term.top_line("In what direction?")?;
                if let Some(d) = keys::direction(&term.key()?) {
                    return Ok(Ok(Command::Fight(d)));
                }
                term.top_line("")?;
            }
            Input::MovePrefix => {
                if let Some(d) = keys::direction(&term.key()?) {
                    return Ok(Ok(Command::MoveOnly(d)));
                }
            }
            Input::Extended => {
                if let Some(name) = term.read_line("# ")? {
                    match keys::extended(&name) {
                        Some(c) => return Ok(Ok(c)),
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
            Input::Save => {
                term.top_line("Really save? [yn] (n)")?;
                if matches!(term.key()?.code, crossterm::event::KeyCode::Char('y' | 'Y')) {
                    return Ok(Err(Leave::Save));
                }
                term.top_line("")?;
            }
            Input::Quit => {
                term.top_line("Really quit? [yn] (n)")?;
                if matches!(term.key()?.code, crossterm::event::KeyCode::Char('y' | 'Y')) {
                    return Ok(Err(Leave::Quit));
                }
                term.top_line("")?;
            }
            Input::Nothing => {}
        }
    }
}

/// How the session ended.
enum Outcome {
    Saved,
    Quit,
    Over,
}

/// Record bones and the score, then show the death/escape summary,
/// inventory, attributes, and high scores until a key is pressed.
fn show_ending(term: &mut Term, game: &Game, dir: &Path, end: &Ending, view: &PlayerView) -> io::Result<()> {
    if let Some(b) = game.bones() {
        let _ = save::save_bones_file(&dir.join("bones"), b);
    }
    let path = dir.join("scores.json");
    let rank = game.score_entry().and_then(|entry| save::record_score(&path, entry).unwrap_or(None));
    let s = &view.status;
    let heading = match end.kind {
        EndKind::Died => "You died.",
        EndKind::Quit => "You quit.",
        EndKind::Escaped => "You escaped.",
        EndKind::Ascended => "You ascended.",
    };
    let summary = vec![
        heading.to_string(),
        end.cause.clone(),
        format!("{} on dungeon level {}", if s.dungeon.is_empty() { "Dungeon" } else { &s.dungeon }, end.depth),
        format!("Score: {}    Gold: {}    Turns: {}", end.score, s.gold, end.turn),
        format!("HP: {} ({})    Experience level: {}", s.hp.max(0), s.hpmax, s.xlevel),
        format!(
            "St:{} Dx:{} Co:{} In:{} Wi:{} Ch:{}",
            s.strength, s.dexterity, s.constitution, s.intelligence, s.wisdom, s.charisma
        ),
    ];
    term.overlay("Game over", &summary)?;
    let mut inventory = Vec::new();
    if view.inventory.is_empty() {
        inventory.push("(nothing)".into());
    } else {
        for item in &view.inventory {
            let worn = item.equipped.as_deref().map(|e| format!(" ({e})")).unwrap_or_default();
            inventory.push(format!("{} - {}{worn}", item.letter, item.name));
        }
    }
    term.overlay("Inventory at the end:", &inventory)?;
    let mut scores = Vec::new();
    if let Some(r) = rank {
        scores.push(format!("You made the high score list at rank {r}."));
        scores.push(String::new());
    }
    for (i, e) in save::load_scores(&path).iter().take(10).enumerate() {
        scores.push(format!("{:3}. {:>8}  {} the {}, {} on level {}", i + 1, e.score, e.name, e.role, e.cause, e.depth));
    }
    term.overlay("High scores:", &scores)
}

/// Keep a double-clicked console open long enough to read the score list.
fn pause_before_exit() {
    use std::io::{IsTerminal, Write};
    if io::stdin().is_terminal() {
        print!("Press Enter to exit.");
        let _ = io::stdout().flush();
        let mut line = String::new();
        let _ = io::stdin().read_line(&mut line);
    }
}

fn play(game: &mut Game, first: TurnOutcome, dir: &Path) -> io::Result<Outcome> {
    let bones_dir = dir.join("bones");
    let mut term = Term::new()?;
    let mut out = first;
    loop {
        for e in &out.events {
            if let GameEvent::BonesLoaded { key } = e {
                save::remove_bones_file(&bones_dir, *key);
            }
        }
        term.draw(&out.view)?;
        let over = matches!(out.state, TurnState::GameOver(_));
        if over {
            term.messages_pause(&messages(&out))?;
        } else {
            term.messages(&messages(&out))?;
        }
        let cmd = match &out.state {
            TurnState::GameOver(end) => {
                show_ending(&mut term, game, dir, end, &out.view)?;
                return Ok(Outcome::Over);
            }
            TurnState::NeedChoice(p) => match prompt::answer(&mut term, p)? {
                Some(choice) => Command::Choose(choice),
                None => Command::Cancel,
            },
            TurnState::Idle => match read_command(&mut term, game)? {
                Ok(c) => c,
                Err(Leave::Save) => return Ok(Outcome::Saved),
                Err(Leave::Quit) => return Ok(Outcome::Quit),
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

/// Import a vanilla save, restore a saved game, or start a new one with
/// any bones on hand.
fn start(opts: Options, cat: Arc<Catalog>) -> Result<(Game, TurnOutcome), String> {
    if let Some(path) = &opts.import {
        use nethack_engine::save::Importer;
        let data = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let game = nethack_import::VanillaImporter::default().import(&data, cat).map_err(|e| format!("{}: {e}", path.display()))?;
        let out = TurnOutcome { events: vec![GameEvent::Message("Importing vanilla save file...".into())], view: game.view(), state: game.state().clone() };
        return Ok((game, out));
    }
    let save_path = opts.dir.join("save.json");
    if save_path.exists() {
        let game = save::load_file(&save_path, cat).map_err(|e| format!("cannot restore {}: {e}", save_path.display()))?;
        // Like vanilla, a restored save is removed so it cannot be reused.
        let _ = std::fs::remove_file(&save_path);
        let out = TurnOutcome { events: vec![GameEvent::Message("Restoring save file...".into())], view: game.view(), state: game.state().clone() };
        return Ok((game, out));
    }
    let mut cfg = opts.game;
    cfg.bones = save::load_bones_dir(&opts.dir.join("bones"), &cat);
    Game::new(cfg, cat).map_err(|e| format!("cannot start: {e}"))
}

fn main() {
    let opts = match parse_args() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let dir = opts.dir.clone();
    let (mut game, first) = match start(opts, Arc::new(Catalog::builtin())) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    match play(&mut game, first, &dir) {
        Ok(Outcome::Saved) => match save::save_file(&dir.join("save.json"), &game) {
            Ok(()) => println!("Saved in {}.", dir.join("save.json").display()),
            Err(e) => {
                eprintln!("could not save: {e}");
                std::process::exit(1);
            }
        },
        Ok(Outcome::Quit) => println!("Goodbye."),
        Ok(Outcome::Over) => {
            if let Some(entry) = game.score_entry() {
                let path = dir.join("scores.json");
                println!("{}: {} ({} points, turn {})", entry.name, entry.cause, entry.score, entry.turn);
                for (i, e) in save::load_scores(&path).iter().take(10).enumerate() {
                    println!("{:3}. {:>8}  {} the {}, {} on level {}", i + 1, e.score, e.name, e.role, e.cause, e.depth);
                }
            }
            pause_before_exit();
        }
        Err(e) => {
            eprintln!("terminal error: {e}");
            std::process::exit(1);
        }
    }
}
