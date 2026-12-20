//! Player input. A command with a missing argument makes the engine ask
//! for it with a [`Prompt`]; the answer comes back as [`Command::Choose`]
//! and fills the first missing slot.

use serde::{Deserialize, Serialize};

use crate::geom::{Aim, Dir};
use crate::ids::ObjectId;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Command {
    /// Step, attacking whatever is in the way.
    Move(Dir),
    /// Attack in a direction even if nothing is visible there.
    Fight(Dir),
    /// Step without fighting (the `m` prefix); walks into water or lava
    /// the hero would otherwise refuse to enter.
    MoveOnly(Dir),
    /// Wait one turn (`s` searches as well).
    Rest,
    Search,
    Open(Option<Dir>),
    Close(Option<Dir>),
    Kick(Option<Dir>),
    GoUp,
    GoDown,
    /// Pick up the listed objects, or choose from a menu.
    PickUp(Option<Vec<ObjectId>>),
    Drop(Option<ObjectId>),
    Wield(Option<ObjectId>),
    /// `x` / `#swap`: exchange the wielded weapon with the alternate.
    SwapWeapons,
    Wear(Option<ObjectId>),
    TakeOff(Option<ObjectId>),
    PutOn(Option<ObjectId>),
    Remove(Option<ObjectId>),
    Eat(Option<ObjectId>),
    Quaff(Option<ObjectId>),
    /// `#dip`: dip `item` into the potion `into`, or into a fountain or
    /// pool here when the engine asks and is told yes.
    Dip { item: Option<ObjectId>, into: Option<ObjectId> },
    /// `target`/`text` are asked for by scrolls that need them (identify, genocide).
    Read { item: Option<ObjectId>, target: Option<ObjectId>, text: Option<String> },
    /// `text` answers a wand of wishing.
    Zap { item: Option<ObjectId>, aim: Option<Aim>, text: Option<String> },
    Throw { item: Option<ObjectId>, dir: Option<Dir> },
    /// Throw from the quiver.
    Fire(Option<Dir>),
    Cast { spell: Option<usize>, aim: Option<Aim> },
    Apply { item: Option<ObjectId>, aim: Option<Aim>, target: Option<ObjectId> },
    /// Take items out of a container on the floor.
    Loot(Option<Vec<ObjectId>>),
    Offer(Option<ObjectId>),
    Pay,
    Pray,
    Sit,
    Chat(Option<Dir>),
    /// `with`: an inventory letter, or `-` for fingers. `text` skips the
    /// question about what to write.
    Engrave { with: Option<char>, text: Option<String> },
    /// `#enhance`: advance a skill (index into [`crate::skills::SKILLS`]).
    Enhance(Option<usize>),
    Choose(Choice),
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Choice {
    Dir(Dir),
    Aim(Aim),
    Yes,
    No,
    Item(ObjectId),
    Items(Vec<ObjectId>),
    Index(usize),
    Text(String),
    Pos(crate::geom::Pos),
}

impl Command {
    /// Fill the first missing slot of this command with `c`.
    pub(crate) fn with_choice(self, c: Choice) -> Option<Command> {
        use Command::*;
        let dir = |c: &Choice| match c {
            Choice::Dir(d) => Some(*d),
            Choice::Aim(Aim::Dir(d)) => Some(*d),
            _ => None,
        };
        let aim = |c: &Choice| match c {
            Choice::Dir(d) => Some(Aim::Dir(*d)),
            Choice::Aim(a) => Some(*a),
            _ => None,
        };
        let item = |c: &Choice| match c {
            Choice::Item(i) => Some(*i),
            _ => None,
        };
        let items = |c: &Choice| match c {
            Choice::Items(v) => Some(v.clone()),
            Choice::Item(i) => Some(vec![*i]),
            _ => None,
        };
        let text = |c: &Choice| match c {
            Choice::Text(t) => Some(t.clone()),
            _ => None,
        };
        Some(match self {
            Open(None) => Open(Some(dir(&c)?)),
            Close(None) => Close(Some(dir(&c)?)),
            Kick(None) => Kick(Some(dir(&c)?)),
            Chat(None) => Chat(Some(dir(&c)?)),
            PickUp(None) => PickUp(Some(items(&c)?)),
            Loot(None) => Loot(Some(items(&c)?)),
            Drop(None) => Drop(Some(item(&c)?)),
            Wield(None) => Wield(Some(item(&c)?)),
            Wear(None) => Wear(Some(item(&c)?)),
            TakeOff(None) => TakeOff(Some(item(&c)?)),
            PutOn(None) => PutOn(Some(item(&c)?)),
            Remove(None) => Remove(Some(item(&c)?)),
            Eat(None) => Eat(Some(item(&c)?)),
            Quaff(None) => Quaff(Some(item(&c)?)),
            Dip { item: None, into } => Dip { item: Some(item(&c)?), into },
            Dip { item: Some(i), into: None } => Dip { item: Some(i), into: Some(item(&c)?) },
            Offer(None) => Offer(Some(item(&c)?)),
            Engrave { with: None, text: t } => match c {
                Choice::Index(n) => Engrave { with: Some(char::from_u32(n as u32)?), text: t },
                _ => return None,
            },
            Read { item: None, target, text: t } => Read { item: Some(item(&c)?), target, text: t },
            Read { item: Some(i), target: None, text: t } if item(&c).is_some() => {
                Read { item: Some(i), target: item(&c), text: t }
            }
            Read { item: Some(i), target, text: None } => Read { item: Some(i), target, text: Some(text(&c)?) },
            Zap { item: None, aim: a, text: t } => Zap { item: Some(item(&c)?), aim: a, text: t },
            Zap { item: Some(i), aim: None, text: t } if aim(&c).is_some() => Zap { item: Some(i), aim: aim(&c), text: t },
            Zap { item: Some(i), aim: a, text: None } => Zap { item: Some(i), aim: a, text: Some(text(&c)?) },
            Throw { item: None, dir: d } => Throw { item: Some(item(&c)?), dir: d },
            Throw { item: Some(i), dir: None } => Throw { item: Some(i), dir: Some(dir(&c)?) },
            Fire(None) => Fire(Some(dir(&c)?)),
            Cast { spell: None, aim: a } => match c {
                Choice::Index(n) => Cast { spell: Some(n), aim: a },
                _ => return None,
            },
            Cast { spell: Some(s), aim: None } => Cast { spell: Some(s), aim: Some(aim(&c)?) },
            Enhance(None) => match c {
                Choice::Index(n) => Enhance(Some(n)),
                _ => return None,
            },
            Apply { item: None, aim: a, target: t } => Apply { item: Some(item(&c)?), aim: a, target: t },
            Apply { item: Some(i), aim: None, target: t } if aim(&c).is_some() => {
                Apply { item: Some(i), aim: aim(&c), target: t }
            }
            Apply { item: Some(i), aim: a, target: None } => Apply { item: Some(i), aim: a, target: Some(item(&c)?) },
            _ => return None,
        })
    }
}

/// Something the engine needs before it can finish the current action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Prompt {
    pub text: String,
    pub kind: PromptKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PromptKind {
    /// Answer with `Choice::Dir`, or `Choice::Aim` when `vertical` allows up/down/self.
    Direction { vertical: bool },
    YesNo,
    /// Answer with `Choice::Item`.
    Item { options: Vec<ItemOption> },
    /// Answer with `Choice::Items` (multiple) or `Choice::Index` (single).
    Menu { options: Vec<MenuOption>, multiple: bool },
    /// Answer with `Choice::Text`.
    Text,
    /// Pick a map square (`getpos()`); answer with `Choice::Pos`.
    Position { start: crate::geom::Pos },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemOption {
    pub id: ObjectId,
    pub letter: char,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MenuOption {
    pub index: usize,
    /// Set when the option stands for an object.
    pub object: Option<ObjectId>,
    pub label: String,
}

/// What a game is waiting for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TurnState {
    /// Ready for any command.
    Idle,
    /// The current action is paused on this prompt.
    NeedChoice(Prompt),
    GameOver(Ending),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum EndKind {
    Died,
    Quit,
    Escaped,
    Ascended,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ending {
    pub kind: EndKind,
    /// "killed by a jackal".
    pub cause: String,
    pub turn: u64,
    pub score: i64,
    pub depth: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandError {
    GameOver,
    /// A prompt is open; send `Choose` or `Cancel`.
    ChoicePending,
    /// `Choose`/`Cancel` with no prompt open.
    NoPrompt,
    /// The choice does not answer the open prompt.
    InvalidChoice,
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            CommandError::GameOver => "the game is over",
            CommandError::ChoicePending => "a prompt is waiting for an answer",
            CommandError::NoPrompt => "there is no prompt to answer",
            CommandError::InvalidChoice => "that choice does not answer the prompt",
        })
    }
}

impl std::error::Error for CommandError {}
