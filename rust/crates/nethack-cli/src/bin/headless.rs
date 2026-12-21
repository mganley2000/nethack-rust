//! Headless player for `nethack-engine`.
//!
//! Reads one command per line (NetHack keys, a few words, or JSON), prints
//! the map, status, messages, and any prompt, and can record a transcript.
//! No terminal raw mode, so agents and scripts can drive a game.

use std::fs::{self, File};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nethack_engine::command::{MenuOption, Prompt, PromptKind};
use nethack_engine::hero::{Alignment, Gender};
use nethack_engine::save::{self, Importer};
use nethack_engine::view::terrain_symbol;
use nethack_engine::{
    resolve_data_dir, Aim, Catalog, Choice, Command, Dir, Game, GameEvent, NewGame, PlayerView, Pos, TurnOutcome,
    TurnState,
};
use serde::Serialize;

const USAGE: &str = "\
usage: nethack-headless [options]

  --seed N            RNG seed (default 1)
  --name NAME         hero name (default Agent)
  --role ROLE         role name, e.g. Valkyrie
  --race RACE         race name, e.g. human
  --gender male|female
  --alignment lawful|neutral|chaotic
  --no-pet
  --import FILE       start from a vanilla exportascii save (plain or gzip)
  --load FILE         restore a Rust save
  --dir DIR           saves, bones, and scores (default ./nethack-data)
  --datadir DIR       Lua level data (default: NETHACK_DAT, ./dat, dat next to exe)
  --script FILE       read commands from FILE instead of stdin
  --out DIR           write transcript.log, last.txt, last.json, commands.txt
  --max-commands N    stop after N submitted commands
  --json              print one JSON object per snapshot instead of ASCII
  --quiet             skip the map; still print status, messages, and prompts
  -h, --help

Commands (one per line):
  hjklyubn / 12346789     move
  F<dir>  fight           m<dir>  move without fighting
  . rest   s search   o open   c close   < up   > down
  , pickup   d drop   w wield   x swap   W wear   T take off   P put on   R remove
  e eat   q quaff   r read   z zap   t throw   f fire   Z cast   a apply
  p pay   E engrave   ^D kick   #pray #sit #chat #loot #offer #dip #enhance #swap
  i inventory   ? help   S save   Q quit
  Prompt answers: y/n, a direction, an inventory letter, a menu index or
  letter, several letters for a multi-select menu, free text, or x,y.
  cancel / Esc cancels a prompt.
  JSON Command values are also accepted, e.g. {\"Move\":\"E\"}.
";

struct Options {
    game: NewGame,
    dir: PathBuf,
    import: Option<PathBuf>,
    load: Option<PathBuf>,
    script: Option<PathBuf>,
    out: Option<PathBuf>,
    max_commands: Option<usize>,
    json: bool,
    quiet: bool,
}

fn parse_args() -> Result<Options, String> {
    let mut cfg = NewGame { seed: 1, name: "Agent".into(), ..Default::default() };
    let mut dir = PathBuf::from("nethack-data");
    let mut import = None;
    let mut load = None;
    let mut script = None;
    let mut out = None;
    let mut max_commands = None;
    let mut json = false;
    let mut quiet = false;
    let mut datadir = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--seed" => cfg.seed = value()?.parse().map_err(|_| "seed must be a number".to_string())?,
            "--name" => cfg.name = value()?,
            "--role" => cfg.role = Some(value()?),
            "--race" => cfg.race = Some(value()?),
            "--gender" => {
                cfg.gender = Some(match value()?.to_ascii_lowercase().as_str() {
                    "male" | "m" => Gender::Male,
                    "female" | "f" => Gender::Female,
                    other => return Err(format!("unknown gender {other}")),
                })
            }
            "--alignment" => {
                cfg.alignment = Some(match value()?.to_ascii_lowercase().as_str() {
                    "lawful" | "law" => Alignment::Lawful,
                    "neutral" | "neu" => Alignment::Neutral,
                    "chaotic" | "chao" => Alignment::Chaotic,
                    other => return Err(format!("unknown alignment {other}")),
                })
            }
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
            "--load" => load = Some(PathBuf::from(value()?)),
            "--script" => script = Some(PathBuf::from(value()?)),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--max-commands" => {
                max_commands = Some(value()?.parse().map_err(|_| "max-commands must be a number".to_string())?)
            }
            "--json" => json = true,
            "--quiet" => quiet = true,
            "-h" | "--help" => return Err(USAGE.into()),
            other => return Err(format!("unknown option {other}\n{USAGE}")),
        }
    }
    cfg.data_dir = resolve_data_dir(datadir);
    Ok(Options { game: cfg, dir, import, load, script, out, max_commands, json, quiet })
}

fn read_maybe_gzip(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if bytes.starts_with(&[0x1f, 0x8b]) {
        use std::io::Read;
        let mut text = Vec::new();
        flate2::read::GzDecoder::new(&bytes[..])
            .read_to_end(&mut text)
            .map_err(|e| format!("cannot gunzip {}: {e}", path.display()))?;
        Ok(text)
    } else {
        Ok(bytes)
    }
}

fn start(opts: &Options, cat: Arc<Catalog>) -> Result<(Game, TurnOutcome), String> {
    if let Some(path) = &opts.import {
        let data = read_maybe_gzip(path)?;
        let game = nethack_import::VanillaImporter::default()
            .import(&data, cat)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let out = TurnOutcome {
            events: vec![GameEvent::Message("Importing vanilla save file...".into())],
            view: game.view(),
            state: game.state().clone(),
        };
        return Ok((game, out));
    }
    if let Some(path) = &opts.load {
        let game = save::load_file(path, cat).map_err(|e| format!("cannot restore {}: {e}", path.display()))?;
        let out = TurnOutcome {
            events: vec![GameEvent::Message("Restoring save file...".into())],
            view: game.view(),
            state: game.state().clone(),
        };
        return Ok((game, out));
    }
    let mut cfg = opts.game.clone();
    cfg.bones = save::load_bones_dir(&opts.dir.join("bones"), &cat);
    Game::new(cfg, cat).map_err(|e| format!("cannot start: {e}"))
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

fn ascii_map(view: &PlayerView) -> Vec<String> {
    let mut rows = vec![vec![' '; view.width as usize]; view.height as usize];
    for y in 0..view.height {
        for x in 0..view.width {
            let p = Pos::new(x, y);
            let Some(c) = view.cell(p) else { continue };
            let ch = if c.gas {
                '#'
            } else if let Some(o) = &c.object {
                o.class.symbol()
            } else if c.trap.is_some() {
                '^'
            } else if let Some(t) = c.terrain {
                let dark_floor = !c.visible && !c.lit && t == nethack_engine::world::Terrain::Room;
                if dark_floor {
                    ' '
                } else {
                    terrain_symbol(t)
                }
            } else {
                ' '
            };
            rows[y as usize][x as usize] = ch;
        }
    }
    for m in &view.monsters {
        if let Some(cell) = rows.get_mut(m.pos.y as usize).and_then(|r| r.get_mut(m.pos.x as usize)) {
            *cell = if m.sensed { 'I' } else { m.symbol };
        }
    }
    if let Some(cell) = rows.get_mut(view.hero.y as usize).and_then(|r| r.get_mut(view.hero.x as usize)) {
        *cell = '@';
    }
    rows.into_iter().map(|r| r.into_iter().collect()).collect()
}

fn status_lines(view: &PlayerView) -> [String; 2] {
    let s = &view.status;
    let first = format!(
        "{} the {}  St:{} Dx:{} Co:{} In:{} Wi:{} Ch:{}  {}",
        s.name, s.title, s.strength, s.dexterity, s.constitution, s.intelligence, s.wisdom, s.charisma, s.alignment
    );
    let mut second = format!(
        "{}  Dlvl:{} $:{} HP:{}({}) Pw:{}({}) AC:{} Xp:{}/{} T:{}",
        s.dungeon, s.depth, s.gold, s.hp, s.hpmax, s.pw, s.pwmax, s.ac, s.xlevel, s.exp, s.turn
    );
    for extra in s.hunger.iter().chain(s.encumbrance.iter()).chain(s.conditions.iter()) {
        second.push(' ');
        second.push_str(extra);
    }
    if let Some(form) = &s.form {
        second.push(' ');
        second.push_str(form);
    }
    [first, second]
}

fn menu_letter(i: usize) -> char {
    const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    LETTERS.get(i).map_or('?', |b| *b as char)
}

fn prompt_help(p: &Prompt) -> Vec<String> {
    let mut lines = vec![format!("PROMPT: {}", p.text)];
    match &p.kind {
        PromptKind::Direction { vertical } => {
            lines.push(if *vertical {
                "  answer with a direction (hjklyubn), <, >, or . for self".into()
            } else {
                "  answer with a direction (hjklyubn)".into()
            });
        }
        PromptKind::YesNo => lines.push("  answer y or n".into()),
        PromptKind::Item { options } => {
            lines.push("  answer with an inventory letter, or ? to list".into());
            for o in options {
                lines.push(format!("  {} - {}", o.letter, o.label));
            }
        }
        PromptKind::Menu { options, multiple } => {
            lines.push(if *multiple {
                "  answer with letters or indexes, comma-separated; all; or empty for none".into()
            } else {
                "  answer with a letter or index".into()
            });
            for (i, o) in options.iter().enumerate() {
                lines.push(format!("  {} / {} - {}", menu_letter(i), o.index, o.label));
            }
        }
        PromptKind::Text => lines.push("  answer with a line of text".into()),
        PromptKind::Position { start } => {
            lines.push(format!("  answer with x,y  (cursor starts at {},{})", start.x, start.y));
        }
    }
    lines.push("  cancel aborts the prompt".into());
    lines
}

#[derive(Serialize)]
struct Snapshot<'a> {
    turn: u64,
    messages: &'a [String],
    state: &'a TurnState,
    view: &'a PlayerView,
    map: Vec<String>,
    error: Option<&'a str>,
}

fn render_ascii(view: &PlayerView, msgs: &[String], state: &TurnState, error: Option<&str>, quiet: bool) -> String {
    let mut out = String::new();
    if !quiet {
        for row in ascii_map(view) {
            out.push_str(&row);
            out.push('\n');
        }
    }
    for line in status_lines(view) {
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str(&format!("hero {},{}\n", view.hero.x, view.hero.y));
    if !view.monsters.is_empty() {
        out.push_str("monsters:");
        for m in &view.monsters {
            out.push_str(&format!(" {}@{},{}({})", m.name, m.pos.x, m.pos.y, m.symbol));
        }
        out.push('\n');
    }
    if msgs.is_empty() {
        out.push_str("messages: (none)\n");
    } else {
        out.push_str("messages:\n");
        for m in msgs {
            out.push_str("  ");
            out.push_str(m);
            out.push('\n');
        }
    }
    match state {
        TurnState::Idle => out.push_str("state: idle\n"),
        TurnState::NeedChoice(p) => {
            for line in prompt_help(p) {
                out.push_str(&line);
                out.push('\n');
            }
        }
        TurnState::GameOver(end) => {
            out.push_str(&format!(
                "state: game over — {} on turn {} with {} points (depth {})\n",
                end.cause, end.turn, end.score, end.depth
            ));
        }
    }
    if let Some(e) = error {
        out.push_str("error: ");
        out.push_str(e);
        out.push('\n');
    }
    out
}

struct Recorder {
    dir: PathBuf,
    transcript: File,
    commands: File,
}

impl Recorder {
    fn open(dir: &Path) -> io::Result<Recorder> {
        fs::create_dir_all(dir)?;
        Ok(Recorder {
            dir: dir.to_path_buf(),
            transcript: File::create(dir.join("transcript.log"))?,
            commands: File::create(dir.join("commands.txt"))?,
        })
    }

    fn command(&mut self, line: &str) -> io::Result<()> {
        writeln!(self.commands, "{line}")?;
        writeln!(self.transcript, "> {line}")?;
        Ok(())
    }

    fn snapshot(&mut self, text: &str, json: &str) -> io::Result<()> {
        write!(self.transcript, "{text}")?;
        writeln!(self.transcript, "-----")?;
        fs::write(self.dir.join("last.txt"), text)?;
        fs::write(self.dir.join("last.json"), json)?;
        Ok(())
    }
}

fn dir_char(c: char) -> Option<Dir> {
    Some(match c {
        'h' | '4' => Dir::W,
        'j' | '2' => Dir::S,
        'k' | '8' => Dir::N,
        'l' | '6' => Dir::E,
        'y' | '7' => Dir::NW,
        'u' | '9' => Dir::NE,
        'b' | '1' => Dir::SW,
        'n' | '3' => Dir::SE,
        _ => return None,
    })
}

fn aim_char(c: char) -> Option<Aim> {
    if let Some(d) = dir_char(c) {
        return Some(Aim::Dir(d));
    }
    match c {
        '<' => Some(Aim::Up),
        '>' => Some(Aim::Down),
        '.' | 's' | '5' => Some(Aim::Myself),
        _ => None,
    }
}

fn parse_dir_token(s: &str) -> Option<Dir> {
    let t = s.trim();
    if t.len() == 1 {
        return dir_char(t.chars().next()?);
    }
    Some(match t.to_ascii_lowercase().as_str() {
        "n" | "north" => Dir::N,
        "ne" | "northeast" => Dir::NE,
        "e" | "east" => Dir::E,
        "se" | "southeast" => Dir::SE,
        "s" | "south" => Dir::S,
        "sw" | "southwest" => Dir::SW,
        "w" | "west" => Dir::W,
        "nw" | "northwest" => Dir::NW,
        _ => return None,
    })
}

fn extended(name: &str) -> Option<Command> {
    Some(match name.trim().to_lowercase().as_str() {
        "pray" => Command::Pray,
        "sit" => Command::Sit,
        "chat" => Command::Chat(None),
        "loot" => Command::Loot(None),
        "offer" => Command::Offer(None),
        "kick" => Command::Kick(None),
        "pay" => Command::Pay,
        "enhance" => Command::Enhance(None),
        "dip" => Command::Dip { item: None, into: None },
        "swap" => Command::SwapWeapons,
        "search" => Command::Search,
        "up" => Command::GoUp,
        "down" => Command::GoDown,
        _ => return None,
    })
}

fn item_letter(view: &PlayerView, c: char) -> Option<nethack_engine::ObjectId> {
    view.inventory_letter(c).map(|e| e.id)
}

/// What a line asks the session to do.
#[derive(Debug, Clone, PartialEq)]
enum Action {
    Cmd(Command),
    Inventory,
    Look,
    Help,
    Save,
    Quit,
    Nothing,
    Prefix(Prefix),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Prefix {
    Fight,
    MoveOnly,
    Extended,
}

fn parse_idle(line: &str, view: &PlayerView) -> Result<Action, String> {
    let raw = line.trim_end_matches(['\r', '\n']);
    let t = raw.trim();
    if t.is_empty() || t.starts_with("//") {
        return Ok(Action::Nothing);
    }
    if t.starts_with('{') {
        let cmd: Command = serde_json::from_str(t).map_err(|e| format!("bad JSON command: {e}"))?;
        return Ok(Action::Cmd(cmd));
    }
    let lower = t.to_ascii_lowercase();
    match lower.as_str() {
        "i" | "inv" | "inventory" => return Ok(Action::Inventory),
        ":" | "look" => return Ok(Action::Look),
        "?" | "help" => return Ok(Action::Help),
        "s!" | "save" => return Ok(Action::Save),
        "q!" | "quit" | "exit" => return Ok(Action::Quit),
        "map" | "redraw" => return Ok(Action::Nothing),
        _ => {}
    }
    if t == "S" {
        return Ok(Action::Save);
    }
    if t == "Q" {
        return Ok(Action::Quit);
    }
    if let Some(rest) = t.strip_prefix('#') {
        return extended(rest).map(Action::Cmd).ok_or_else(|| format!("unknown extended command #{rest}"));
    }
    if t.eq_ignore_ascii_case("kick") || t == "^D" || t == "\u{4}" {
        return Ok(Action::Cmd(Command::Kick(None)));
    }

    // Word commands: "move e", "open n", "wield a", "pray".
    let mut parts = t.split_whitespace();
    if let Some(verb) = parts.next() {
        let arg = parts.next();
        let extra = parts.next();
        if extra.is_none() {
            if let Some(action) = parse_words(verb, arg, view) {
                return action;
            }
        }
    }

    if t.len() == 1 {
        return parse_key(t.chars().next().unwrap());
    }
    if t.len() == 2 {
        let mut cs = t.chars();
        let a = cs.next().unwrap();
        let b = cs.next().unwrap();
        if a == 'F' {
            return dir_char(b)
                .map(|d| Action::Cmd(Command::Fight(d)))
                .ok_or_else(|| "F needs a direction, e.g. Fl".into());
        }
        if a == 'm' {
            if let Some(d) = dir_char(b) {
                return Ok(Action::Cmd(Command::MoveOnly(d)));
            }
        }
    }
    if t == "F" {
        return Ok(Action::Prefix(Prefix::Fight));
    }
    if t == "m" {
        return Ok(Action::Prefix(Prefix::MoveOnly));
    }
    Err(format!("unknown command {t:?}; type ? for help"))
}

fn parse_key(c: char) -> Result<Action, String> {
    if let Some(d) = dir_char(c) {
        return Ok(Action::Cmd(Command::Move(d)));
    }
    Ok(match c {
        '.' | '5' => Action::Cmd(Command::Rest),
        's' => Action::Cmd(Command::Search),
        'o' => Action::Cmd(Command::Open(None)),
        'c' => Action::Cmd(Command::Close(None)),
        '<' => Action::Cmd(Command::GoUp),
        '>' => Action::Cmd(Command::GoDown),
        ',' => Action::Cmd(Command::PickUp(None)),
        'd' => Action::Cmd(Command::Drop(None)),
        'w' => Action::Cmd(Command::Wield(None)),
        'x' => Action::Cmd(Command::SwapWeapons),
        'W' => Action::Cmd(Command::Wear(None)),
        'T' => Action::Cmd(Command::TakeOff(None)),
        'P' => Action::Cmd(Command::PutOn(None)),
        'R' => Action::Cmd(Command::Remove(None)),
        'e' => Action::Cmd(Command::Eat(None)),
        'q' => Action::Cmd(Command::Quaff(None)),
        'r' => Action::Cmd(Command::Read { item: None, target: None, text: None }),
        'z' => Action::Cmd(Command::Zap { item: None, aim: None, text: None }),
        't' => Action::Cmd(Command::Throw { item: None, dir: None }),
        'f' => Action::Cmd(Command::Fire(None)),
        'Z' => Action::Cmd(Command::Cast { spell: None, aim: None }),
        'a' => Action::Cmd(Command::Apply { item: None, aim: None, target: None }),
        'p' => Action::Cmd(Command::Pay),
        'E' => Action::Cmd(Command::Engrave { with: None, text: None }),
        'F' => Action::Prefix(Prefix::Fight),
        'm' => Action::Prefix(Prefix::MoveOnly),
        '#' => Action::Prefix(Prefix::Extended),
        'i' => Action::Inventory,
        '?' => Action::Help,
        'S' => Action::Save,
        'Q' => Action::Quit,
        _ => return Err(format!("unknown key {c:?}")),
    })
}

fn parse_words(verb: &str, arg: Option<&str>, view: &PlayerView) -> Option<Result<Action, String>> {
    let v = verb.to_ascii_lowercase();
    let dir = || arg.and_then(parse_dir_token);
    let item = || arg.and_then(|a| a.chars().next()).and_then(|c| item_letter(view, c));
    let cmd = |c: Command| Some(Ok(Action::Cmd(c)));
    match v.as_str() {
        "move" | "go" => Some(dir().map(|d| Action::Cmd(Command::Move(d))).ok_or_else(|| "move needs a direction".into())),
        "fight" => Some(dir().map(|d| Action::Cmd(Command::Fight(d))).ok_or_else(|| "fight needs a direction".into())),
        "moveonly" | "mwalk" => {
            Some(dir().map(|d| Action::Cmd(Command::MoveOnly(d))).ok_or_else(|| "moveonly needs a direction".into()))
        }
        "rest" | "wait" => cmd(Command::Rest),
        "search" => cmd(Command::Search),
        "open" => cmd(Command::Open(dir())),
        "close" => cmd(Command::Close(dir())),
        "kick" => cmd(Command::Kick(dir())),
        "up" | "goup" => cmd(Command::GoUp),
        "down" | "godown" => cmd(Command::GoDown),
        "pickup" => cmd(Command::PickUp(None)),
        "drop" => cmd(Command::Drop(item())),
        "wield" => cmd(Command::Wield(item())),
        "swap" => cmd(Command::SwapWeapons),
        "wear" => cmd(Command::Wear(item())),
        "takeoff" => cmd(Command::TakeOff(item())),
        "puton" => cmd(Command::PutOn(item())),
        "remove" => cmd(Command::Remove(item())),
        "eat" => cmd(Command::Eat(item())),
        "quaff" | "drink" => cmd(Command::Quaff(item())),
        "read" => cmd(Command::Read { item: item(), target: None, text: None }),
        "zap" => cmd(Command::Zap { item: item(), aim: None, text: None }),
        "throw" => cmd(Command::Throw { item: item(), dir: None }),
        "fire" => cmd(Command::Fire(dir())),
        "cast" => cmd(Command::Cast { spell: None, aim: None }),
        "apply" => cmd(Command::Apply { item: item(), aim: None, target: None }),
        "loot" => cmd(Command::Loot(None)),
        "offer" => cmd(Command::Offer(item())),
        "pay" => cmd(Command::Pay),
        "pray" => cmd(Command::Pray),
        "sit" => cmd(Command::Sit),
        "chat" => cmd(Command::Chat(dir())),
        "engrave" => cmd(Command::Engrave { with: None, text: None }),
        "enhance" => cmd(Command::Enhance(None)),
        "dip" => cmd(Command::Dip { item: item(), into: None }),
        _ => None,
    }
}

fn parse_choice(line: &str, prompt: &Prompt, view: &PlayerView) -> Result<Option<Choice>, String> {
    let raw = line.trim_end_matches(['\r', '\n']);
    let t = raw.trim();
    if t.eq_ignore_ascii_case("cancel") || t.eq_ignore_ascii_case("esc") || t == "\u{1b}" {
        return Ok(None);
    }
    if t.starts_with('{') {
        if let Ok(cmd) = serde_json::from_str::<Command>(t) {
            return match cmd {
                Command::Choose(c) => Ok(Some(c)),
                Command::Cancel => Ok(None),
                _ => Err("a prompt is open; send Choose, Cancel, or a plain answer".into()),
            };
        }
        let c: Choice = serde_json::from_str(t).map_err(|e| format!("bad JSON choice: {e}"))?;
        return Ok(Some(c));
    }
    match &prompt.kind {
        PromptKind::Direction { vertical } => {
            if t.len() == 1 {
                let c = t.chars().next().unwrap();
                if *vertical {
                    return aim_char(c).map(|a| Some(Choice::Aim(a))).ok_or_else(|| "need a direction, <, >, or .".into());
                }
                return dir_char(c).map(|d| Some(Choice::Dir(d))).ok_or_else(|| "need a direction".into());
            }
            if let Some(d) = parse_dir_token(t) {
                return Ok(Some(if *vertical { Choice::Aim(Aim::Dir(d)) } else { Choice::Dir(d) }));
            }
            match t.to_ascii_lowercase().as_str() {
                "up" if *vertical => Ok(Some(Choice::Aim(Aim::Up))),
                "down" if *vertical => Ok(Some(Choice::Aim(Aim::Down))),
                "self" | "myself" | "." if *vertical => Ok(Some(Choice::Aim(Aim::Myself))),
                _ => Err("need a direction".into()),
            }
        }
        PromptKind::YesNo => match t.to_ascii_lowercase().as_str() {
            "y" | "yes" => Ok(Some(Choice::Yes)),
            "n" | "no" => Ok(Some(Choice::No)),
            _ => Err("answer y or n".into()),
        },
        PromptKind::Item { options } => {
            if t == "?" {
                return Err("listed above; pick a letter".into());
            }
            let c = t.chars().next().ok_or_else(|| "need an inventory letter".to_string())?;
            options
                .iter()
                .find(|o| o.letter == c)
                .map(|o| Some(Choice::Item(o.id)))
                .ok_or_else(|| format!("no item letter {c}"))
        }
        PromptKind::Menu { options, multiple } => parse_menu(t, options, *multiple),
        PromptKind::Text => Ok(Some(Choice::Text(raw.to_string()))),
        PromptKind::Position { .. } => {
            let nums: Vec<&str> = t.split(|c: char| c == ',' || c.is_whitespace()).filter(|s| !s.is_empty()).collect();
            if nums.len() != 2 {
                return Err("need a position as x,y".into());
            }
            let x: i32 = nums[0].parse().map_err(|_| "bad x".to_string())?;
            let y: i32 = nums[1].parse().map_err(|_| "bad y".to_string())?;
            let _ = view;
            Ok(Some(Choice::Pos(Pos::new(x, y))))
        }
    }
}

fn parse_menu(t: &str, options: &[MenuOption], multiple: bool) -> Result<Option<Choice>, String> {
    if multiple {
        if t.is_empty() || t.eq_ignore_ascii_case("none") {
            return Ok(Some(Choice::Items(Vec::new())));
        }
        let picked: Vec<&MenuOption> = if t.eq_ignore_ascii_case("all") || t == "*" {
            options.iter().collect()
        } else {
            let mut out = Vec::new();
            for tok in t.split(|c: char| c == ',' || c.is_whitespace()).filter(|s| !s.is_empty()) {
                out.push(find_menu(tok, options)?);
            }
            out
        };
        let ids = picked.into_iter().filter_map(|o| o.object).collect();
        return Ok(Some(Choice::Items(ids)));
    }
    let o = find_menu(t, options)?;
    if let Some(id) = o.object {
        Ok(Some(Choice::Item(id)))
    } else {
        Ok(Some(Choice::Index(o.index)))
    }
}

fn find_menu<'a>(tok: &str, options: &'a [MenuOption]) -> Result<&'a MenuOption, String> {
    if tok.len() == 1 {
        let c = tok.chars().next().unwrap();
        // Menus that list inventory label their options "x - thing".
        let labelled = |o: &&MenuOption| o.label.starts_with(&format!("{c} - ")) || (c == '-' && o.label.starts_with("- "));
        if let Some(o) = options.iter().find(labelled) {
            return Ok(o);
        }
        if let Some(i) = (0..options.len()).find(|i| menu_letter(*i) == c) {
            return Ok(&options[i]);
        }
    }
    if let Ok(n) = tok.parse::<usize>() {
        if let Some(o) = options.iter().find(|o| o.index == n) {
            return Ok(o);
        }
        if n < options.len() {
            return Ok(&options[n]);
        }
    }
    Err(format!("no menu option {tok}"))
}

fn inventory_text(view: &PlayerView) -> String {
    if view.inventory.is_empty() {
        return "Not carrying anything.\n".into();
    }
    let mut s = String::from("Inventory:\n");
    for e in &view.inventory {
        s.push_str(&format!("  {} - {}\n", e.letter, e.name));
    }
    if !view.spells.is_empty() {
        s.push_str("Spells:\n");
        for sp in &view.spells {
            s.push_str(&format!("  {} - {} (fail {}%)\n", sp.index, sp.name, sp.failure_percent));
        }
    }
    s
}

fn emit(opts: &Options, rec: &mut Option<Recorder>, view: &PlayerView, msgs: &[String], state: &TurnState, error: Option<&str>) {
    let ascii = render_ascii(view, msgs, state, error, opts.quiet);
    let snap = Snapshot { turn: view.status.turn, messages: msgs, state, view, map: ascii_map(view), error };
    let json = serde_json::to_string(&snap).unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}"));
    if opts.json {
        println!("{json}");
    } else {
        print!("{ascii}");
        let _ = io::stdout().flush();
    }
    if let Some(r) = rec {
        let _ = r.snapshot(&ascii, &json);
    }
}

fn command_lines(opts: &Options) -> Result<Box<dyn Iterator<Item = io::Result<String>>>, String> {
    if let Some(path) = &opts.script {
        let f = File::open(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        Ok(Box::new(io::BufReader::new(f).lines()))
    } else {
        Ok(Box::new(io::BufReader::new(io::stdin()).lines()))
    }
}

/// `:` from what the view shows of the hero's square.
fn look_text(view: &PlayerView) -> String {
    let Some(c) = view.cell(view.hero) else { return "You see no objects here.".into() };
    let mut s = String::new();
    if let Some(t) = c.terrain.filter(|t| !matches!(t, nethack_engine::world::Terrain::Room | nethack_engine::world::Terrain::Corridor)) {
        s.push_str(&format!("There is {} here.\n", t.description()));
    }
    match &c.object {
        Some(o) => s.push_str(&format!("You see here {} (top of the pile).", o.name)),
        None => s.push_str("You see no objects here."),
    }
    s
}

fn finish_game(game: &Game, dir: &Path) {
    if let Some(b) = game.bones() {
        let _ = save::save_bones_file(&dir.join("bones"), b);
    }
    if let Some(entry) = game.score_entry() {
        let path = dir.join("scores.json");
        println!("{}: {} ({} points, turn {})", entry.name, entry.cause, entry.score, entry.turn);
        let _ = save::record_score(&path, entry);
    }
}

fn main() {
    let opts = match parse_args() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(if e.starts_with("usage:") { 0 } else { 2 });
        }
    };
    let cat = Arc::new(Catalog::builtin());
    let (mut game, first) = match start(&opts, cat.clone()) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    let mut rec = match &opts.out {
        Some(dir) => match Recorder::open(dir) {
            Ok(r) => Some(r),
            Err(e) => {
                eprintln!("cannot write {}: {e}", dir.display());
                std::process::exit(1);
            }
        },
        None => None,
    };

    let mut view = first.view.clone();
    let mut state = first.state.clone();
    emit(&opts, &mut rec, &view, &messages(&first), &state, None);

    let mut pending: Option<Prefix> = None;
    let mut submitted = 0usize;
    let lines = match command_lines(&opts) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };

    for line in lines {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                eprintln!("read error: {e}");
                break;
            }
        };
        if let Some(r) = rec.as_mut() {
            let _ = r.command(&line);
        }
        if matches!(state, TurnState::GameOver(_)) {
            if line.trim().eq_ignore_ascii_case("quit") || line.trim().eq_ignore_ascii_case("q") {
                break;
            }
            emit(&opts, &mut rec, &view, &[], &state, Some("the game is over"));
            continue;
        }

        let mut error: Option<String> = None;
        let mut cmd: Option<Command> = None;
        let mut show_inv = false;
        let mut show_help = false;
        let mut look_msgs: Option<Vec<String>> = None;
        let mut do_save = false;
        let mut do_quit = false;

        if let Some(prefix) = pending.take() {
            match prefix {
                Prefix::Fight => match parse_dir_token(line.trim()) {
                    Some(d) => cmd = Some(Command::Fight(d)),
                    None => error = Some("F needs a direction".into()),
                },
                Prefix::MoveOnly => match parse_dir_token(line.trim()) {
                    Some(d) => cmd = Some(Command::MoveOnly(d)),
                    None => error = Some("m needs a direction".into()),
                },
                Prefix::Extended => match extended(line.trim()) {
                    Some(c) => cmd = Some(c),
                    None => error = Some(format!("unknown extended command {}", line.trim())),
                },
            }
        } else if let TurnState::NeedChoice(prompt) = &state {
            match parse_choice(&line, prompt, &view) {
                Ok(Some(c)) => cmd = Some(Command::Choose(c)),
                Ok(None) => cmd = Some(Command::Cancel),
                Err(e) => error = Some(e),
            }
        } else {
            match parse_idle(&line, &view) {
                Ok(Action::Cmd(c)) => cmd = Some(c),
                Ok(Action::Inventory) => show_inv = true,
                Ok(Action::Look) => {
                    let text = look_text(&view);
                    if opts.json {
                        look_msgs = Some(text.lines().map(str::to_string).collect());
                    } else {
                        println!("{text}");
                    }
                }
                Ok(Action::Help) => show_help = true,
                Ok(Action::Save) => do_save = true,
                Ok(Action::Quit) => do_quit = true,
                Ok(Action::Nothing) => {}
                Ok(Action::Prefix(p)) => pending = Some(p),
                Err(e) => error = Some(e),
            }
        }

        if do_quit {
            break;
        }
        if do_save {
            let path = opts.dir.join("save.json");
            match save::save_file(&path, &game) {
                Ok(()) => {
                    println!("Saved in {}.", path.display());
                    break;
                }
                Err(e) => error = Some(format!("could not save: {e}")),
            }
        }
        if show_help {
            print!("{USAGE}");
        }
        if show_inv {
            print!("{}", inventory_text(&view));
        }

        if let Some(c) = cmd {
            match game.submit(c) {
                Ok(out) => {
                    for e in &out.events {
                        if let GameEvent::BonesLoaded { key } = e {
                            save::remove_bones_file(&opts.dir.join("bones"), *key);
                        }
                    }
                    view = out.view.clone();
                    state = out.state.clone();
                    submitted += 1;
                    emit(&opts, &mut rec, &view, &messages(&out), &state, None);
                    if matches!(state, TurnState::GameOver(_)) {
                        finish_game(&game, &opts.dir);
                        break;
                    }
                    if opts.max_commands.is_some_and(|n| submitted >= n) {
                        eprintln!("stopped after {submitted} commands");
                        break;
                    }
                    continue;
                }
                Err(e) => error = Some(e.to_string()),
            }
        }

        if pending.is_some() {
            let hint = match pending {
                Some(Prefix::Fight) => "In what direction?",
                Some(Prefix::MoveOnly) => "Move without fighting; in what direction?",
                Some(Prefix::Extended) => "# ",
                None => "",
            };
            println!("{hint}");
            continue;
        }

        if error.is_some() || show_inv || show_help || look_msgs.is_some() || line.trim() == "map" {
            let msgs = look_msgs.as_deref().unwrap_or(&[]);
            emit(&opts, &mut rec, &view, msgs, &state, error.as_deref());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nethack_engine::{Catalog, Game, NewGame};

    fn view() -> PlayerView {
        let cfg = NewGame { seed: 3, data_dir: None, pet: false, ..Default::default() };
        Game::new(cfg, Arc::new(Catalog::builtin())).unwrap().1.view
    }

    #[test]
    fn vi_keys_and_words_parse() {
        let v = view();
        assert_eq!(parse_idle("l", &v).unwrap(), Action::Cmd(Command::Move(Dir::E)));
        assert_eq!(parse_idle("Fl", &v).unwrap(), Action::Cmd(Command::Fight(Dir::E)));
        assert_eq!(parse_idle("mj", &v).unwrap(), Action::Cmd(Command::MoveOnly(Dir::S)));
        assert_eq!(parse_idle("#pray", &v).unwrap(), Action::Cmd(Command::Pray));
        assert_eq!(parse_idle("x", &v).unwrap(), Action::Cmd(Command::SwapWeapons));
        assert_eq!(parse_idle("#swap", &v).unwrap(), Action::Cmd(Command::SwapWeapons));
        assert_eq!(parse_idle("move east", &v).unwrap(), Action::Cmd(Command::Move(Dir::E)));
        assert_eq!(parse_idle(">", &v).unwrap(), Action::Cmd(Command::GoDown));
        assert!(matches!(parse_idle("{\"Move\":\"N\"}", &v).unwrap(), Action::Cmd(Command::Move(Dir::N))));
    }

    #[test]
    fn yes_no_and_cancel_answer_prompts() {
        let v = view();
        let p = Prompt { text: "Really?".into(), kind: PromptKind::YesNo };
        assert_eq!(parse_choice("y", &p, &v).unwrap(), Some(Choice::Yes));
        assert_eq!(parse_choice("n", &p, &v).unwrap(), Some(Choice::No));
        assert_eq!(parse_choice("cancel", &p, &v).unwrap(), None);
    }

    #[test]
    fn ascii_map_marks_the_hero() {
        let v = view();
        let rows = ascii_map(&v);
        assert_eq!(rows[v.hero.y as usize].chars().nth(v.hero.x as usize), Some('@'));
        assert_eq!(rows.len(), v.height as usize);
    }
}
