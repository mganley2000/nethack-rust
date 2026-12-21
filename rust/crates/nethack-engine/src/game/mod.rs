//! The game state machine: one [`Game`] owns the world and turns commands
//! into events.

mod access;
mod create;
mod end;
mod time;

use std::path::PathBuf;
use std::sync::Arc;

use nethack_content::{Catalog, MonsterKind, ObjectKind};
use serde::{Deserialize, Serialize};

use crate::command::{Choice, Command, CommandError, Ending, Prompt, PromptKind, TurnState};
use crate::entity::{Monster, Object};
use crate::event::GameEvent;
use crate::geom::Grid;
use crate::hero::{Gender, Hero};
use crate::identify::Discoveries;
use crate::ids::{MonsterId, ObjectId, Store};
use crate::rng::Rng;
use crate::view::PlayerView;
use crate::world::{Dungeon, Level};

pub use create::{data_dir_if_valid, default_data_dir, resolve_data_dir, GameError, NewGame};

/// `NORMAL_SPEED`: movement points per action.
pub const NORMAL_SPEED: i32 = 12;

/// Everything that is saved.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct World {
    pub rng: Rng,
    pub turn: u64,
    pub hero: Hero,
    pub dungeon: Dungeon,
    pub levels: Vec<Level>,
    pub monsters: Store<MonsterId, Monster>,
    pub objects: Store<ObjectId, Object>,
    pub discoveries: Discoveries,
    pub genocided: Vec<MonsterKind>,
    pub uniques_made: Vec<MonsterKind>,
    pub state: TurnState,
    pub pending: Option<Pending>,
    pub occupation: Option<Occupation>,
    /// Hero cannot act for this many more moves (sleep, paralysis, prayer).
    pub helpless: i32,
    pub helpless_end_message: Option<String>,
    pub message_log: Vec<String>,
    pub deepest: i32,
    pub data_dir: Option<String>,
    /// Bumped whenever the catalog layout must match (see `save.rs`).
    pub catalog_signature: String,
    /// One-shot counters keyed by name (oracle consultations, shop visits...).
    pub flags: GameFlags,
    /// Bones from earlier games that matching levels may use.
    #[serde(default)]
    pub bones_pool: Vec<crate::save::Bones>,
    /// Bones this game left when the hero died.
    #[serde(default)]
    pub bones_made: Option<crate::save::Bones>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GameFlags {
    /// Next melee hit confuses the target (scroll of confuse monster).
    pub confuse_touch: bool,
    /// Level messages already shown (`des.message`).
    pub shown_level_messages: Vec<String>,
    pub wizard_mode: bool,
    pub quest_artifact_given: bool,
    #[serde(default)]
    pub oracle_minor: bool,
    #[serde(default)]
    pub oracle_major: bool,
    #[serde(default)]
    pub quest_rejections: u8,
    /// Turn of the last free stethoscope use (`stethoscope_seq`).
    #[serde(default)]
    pub stethoscope_turn: Option<u64>,
    #[serde(default)]
    pub quest_met_leader: bool,
    /// Level scripts that failed and fell back to ordinary generation.
    #[serde(default)]
    pub script_errors: Vec<String>,
    /// Turns spent in a vault without a guard coming (`u.uinvault`).
    #[serde(default)]
    pub vault_turns: u32,
    /// The Fort Ludios portal has been put in a vault.
    #[serde(default)]
    pub knox_placed: bool,
    /// Which ant species fill ant holes, fixed per game (`ubirthday % 3`).
    #[serde(default)]
    pub ant_index: u8,
    /// The five notes that work the castle drawbridge (`svt.tune`).
    #[serde(default)]
    pub tune: String,
    /// `u.uevent.uheard_tune`: 1 told to play it, 2 knows it, 3 bridge gone.
    #[serde(default)]
    pub heard_tune: u8,
    /// `u.uevent.uopened_dbridge`.
    #[serde(default)]
    pub opened_drawbridge: bool,
    /// The last notes improvised (`context.jingle`).
    #[serde(default)]
    pub jingle: String,
    /// Wizard mode: a themed room and fill to favor (`THEMERM`,
    /// `THEMERMFILL`).
    #[serde(default)]
    pub theme_room: Option<String>,
    #[serde(default)]
    pub theme_fill: Option<String>,
    /// The real Amulet exists (`context.made_amulet`).
    #[serde(default)]
    pub made_amulet: bool,
    /// The Amulet's wish has been granted (`u.uevent.amulet_wish`).
    #[serde(default)]
    pub amulet_wish: bool,
    /// The Wizard has been killed or the invocation done
    /// (`u.uevent.udemigod`); he then intervenes every `demigod_timer` turns.
    #[serde(default)]
    pub demigod: bool,
    #[serde(default)]
    pub demigod_timer: u32,
    /// The stairs to the Sanctum have been opened (`u.uevent.invoked`).
    #[serde(default)]
    pub invoked: bool,
    /// How often the "mysterious force" has already turned the hero back
    /// (`context.mysteryforce`).
    #[serde(default)]
    pub mystery_force: i32,
    /// When exercise next gets its chance to change attributes
    /// (`context.next_attrib_check`).
    #[serde(default)]
    pub next_attrib_check: u64,
    /// A thief waiting for the hero to finish taking off armor
    /// (`stealmid`, `stealoid`).
    #[serde(default)]
    pub theft: Option<(crate::ids::MonsterId, crate::ids::ObjectId)>,
    /// Wall-clock seconds from earlier sessions (`urealtime.realtime`).
    #[serde(default)]
    pub realtime: u64,
    /// Unix time when this game (or session) started (`urealtime.start_timing`).
    #[serde(default)]
    pub started_at: i64,
}

/// An action paused on a prompt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pending {
    pub command: Command,
    pub confirmed: Vec<Confirm>,
    /// Set when the open prompt is a yes/no for this confirmation.
    pub asking: Option<Confirm>,
    /// Set when an effect inside the action asked; `took` is whether the
    /// action spends a move once the effect is settled.
    #[serde(default)]
    pub effect: Option<(crate::asks::PendingEffect, bool)>,
}

/// Questions an action may ask before committing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Confirm {
    AttackPeaceful,
    DrinkFountain,
    SellItem,
    EatCorpseOnFloor,
    LeaveShop,
    /// Climbing the up stairs on level 1 ends the game.
    LeaveDungeon,
    Pray,
    Donate,
    Consult,
    /// Answered no to a shopkeeper's offer: drop the item without selling.
    KeepUnsold,
    /// Take store credit for an item when the shopkeeper has no gold.
    SellForCredit,
    BreakWand,
    /// "Refresh your memory anyway?" for a well-known spellbook.
    RefreshSpell,
    /// A Wizard's warning that a spellbook is difficult.
    DifficultBook,
}

/// A multi-turn action in progress (`occupation`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Occupation {
    pub kind: OccupationKind,
    pub turns_left: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum OccupationKind {
    /// `total` nutrition for the whole meal; `can_choke`: the hero was
    /// satiated when the meal began.
    Eating {
        food: ObjectId,
        total: i32,
        can_choke: bool,
        /// "You're having a hard time getting all of it down." was said.
        #[serde(default)]
        full_warned: bool,
    },
    Wearing { item: ObjectId },
    TakingOff { item: ObjectId },
    /// `effort` reaches 100 for rock or 250 for a hole (`dig()`).
    Digging { target: crate::geom::Pos, down: bool, effort: i32 },
    /// The god's answer, decided when the prayer began (`p_type`).
    Praying { outcome: i32 },
    Searching,
    Studying { book: ObjectId },
    /// Percent chance each turn to (un)lock the door at `target`.
    PickingLock { target: crate::geom::Pos, lock: bool, chance: i32 },
    /// `give_up`: the tin needs more than the 50 turns `opentin()` allows.
    OpeningTin { tin: ObjectId, give_up: bool },
    /// Writing `text` from character `next`; `stylus` is `None` for fingers.
    Engraving {
        text: String,
        next: usize,
        stylus: Option<ObjectId>,
        kind: crate::world::EngraveKind,
        pos: crate::geom::Pos,
        actions: u32,
    },
}

/// The result of one command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TurnOutcome {
    pub events: Vec<GameEvent>,
    pub view: PlayerView,
    pub state: TurnState,
}

/// What an action did with the hero's time.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Act {
    /// No time passed (looked at inventory, cancelled, invalid target).
    Free,
    /// Used one move.
    Took,
    /// Needs more input before it can proceed.
    Ask(Prompt),
    /// Needs a yes/no before committing.
    Confirm(Confirm, String),
}

pub struct Game {
    pub(crate) cat: Arc<Catalog>,
    pub(crate) w: World,
    pub(crate) events: Vec<GameEvent>,
    pub(crate) vision: Grid<bool>,
    pub(crate) confirmed: Vec<Confirm>,
    /// Hero took damage or saw a threat; stops occupations.
    pub(crate) interrupted: bool,
    /// A prompt an effect asked for, not yet shown.
    pub(crate) deferred: Option<(Prompt, crate::asks::PendingEffect)>,
    /// Set by an effect's answer that itself takes the hero's move.
    pub(crate) effect_took: bool,
    /// The ray being fired cannot hit the hero (`buzz_force_miss()`).
    pub(crate) buzz_force_miss: bool,
    /// A level is being generated (`in_mklev`).
    pub(crate) in_mklev: bool,
}

impl Game {
    /// A game around restored state; vision is recomputed by the caller.
    pub(crate) fn from_world(w: World, cat: Arc<Catalog>) -> Game {
        Game { cat, w, events: Vec::new(), vision: Grid::new(false), confirmed: Vec::new(), interrupted: false, deferred: None, effect_took: false, buzz_force_miss: false, in_mklev: false }
    }

    pub fn catalog(&self) -> &Catalog {
        &self.cat
    }

    pub fn world(&self) -> &World {
        &self.w
    }

    pub fn state(&self) -> &TurnState {
        &self.w.state
    }

    pub fn turn(&self) -> u64 {
        self.w.turn
    }

    /// Wall-clock seconds the game has been played (`urealtime`).
    pub(crate) fn elapsed_seconds(&self) -> u64 {
        let extra = if self.w.flags.started_at > 0 {
            unix_now().saturating_sub(self.w.flags.started_at) as u64
        } else {
            0
        };
        self.w.flags.realtime + extra
    }

    pub fn hero(&self) -> &Hero {
        &self.w.hero
    }

    pub fn data_dir(&self) -> Option<PathBuf> {
        self.w.data_dir.as_ref().map(PathBuf::from)
    }

    /// Send one command. Returns the events it produced and the new view.
    pub fn submit(&mut self, cmd: Command) -> Result<TurnOutcome, CommandError> {
        match (&self.w.state, cmd) {
            (TurnState::GameOver(_), _) => return Err(CommandError::GameOver),
            (TurnState::NeedChoice(_), Command::Cancel) => {
                let pending = self.w.pending.take();
                self.w.state = TurnState::Idle;
                match pending.and_then(|p| p.effect.map(|e| (p.command, e))) {
                    Some((command, (effect, took))) => self.settle(command, effect, None, took),
                    None => self.msg("Never mind."),
                }
            }
            (TurnState::NeedChoice(prompt), Command::Choose(choice)) => {
                let prompt = prompt.clone();
                let pending = self.w.pending.take().ok_or(CommandError::NoPrompt)?;
                if !choice_fits(&prompt.kind, &choice) {
                    self.w.pending = Some(pending);
                    return Err(CommandError::InvalidChoice);
                }
                self.w.state = TurnState::Idle;
                if let Some((effect, took)) = pending.effect {
                    self.settle(pending.command, effect, Some(choice), took);
                } else if let Some(key) = pending.asking {
                    let mut confirmed = pending.confirmed;
                    if choice == Choice::Yes {
                        confirmed.push(key);
                        self.run(pending.command, confirmed);
                    } else if matches!(key, Confirm::SellItem | Confirm::SellForCredit) {
                        confirmed.push(Confirm::KeepUnsold);
                        self.run(pending.command, confirmed);
                    } else if matches!(key, Confirm::BreakWand | Confirm::RefreshSpell | Confirm::DifficultBook) {
                    } else {
                        self.msg("Never mind.");
                    }
                } else {
                    match pending.command.clone().with_choice(choice) {
                        Some(cmd) => self.run(cmd, pending.confirmed),
                        None => {
                            self.w.pending = Some(pending);
                            self.w.state = TurnState::NeedChoice(prompt);
                            return Err(CommandError::InvalidChoice);
                        }
                    }
                }
            }
            (TurnState::NeedChoice(_), _) => return Err(CommandError::ChoicePending),
            (TurnState::Idle, Command::Choose(_) | Command::Cancel) => return Err(CommandError::NoPrompt),
            (TurnState::Idle, cmd) => self.run(cmd, Vec::new()),
        }
        Ok(self.outcome())
    }

    fn run(&mut self, cmd: Command, confirmed: Vec<Confirm>) {
        self.confirmed = confirmed;
        self.interrupted = false;
        let start = (self.here(), self.w.hero.pos);
        let was_stuck = self.w.hero.stuck_in_lava.is_some();
        let act = self.perform(cmd.clone());
        if self.hold_for_effect(&cmd, act == Act::Took) {
            self.confirmed.clear();
            self.update_vision();
            return;
        }
        match act {
            Act::Free => {}
            Act::Took => {
                let struggled = was_stuck && matches!(cmd, Command::Move(_) | Command::MoveOnly(_) | Command::Fight(_));
                if self.w.hero.stuck_in_lava.is_some() {
                    self.sink_into_lava(struggled);
                } else if start == (self.here(), self.w.hero.pos) && !struggled && !self.is_over() {
                    self.pool_effects(false, None);
                }
                self.update_vision();
                self.end_hero_action();
            }
            Act::Ask(prompt) => {
                self.w.pending = Some(Pending { command: cmd.clone(), confirmed: self.confirmed.clone(), asking: None, effect: None });
                self.w.state = TurnState::NeedChoice(prompt);
            }
            Act::Confirm(key, text) => {
                self.w.pending = Some(Pending { command: cmd.clone(), confirmed: self.confirmed.clone(), asking: Some(key), effect: None });
                self.w.state = TurnState::NeedChoice(Prompt { text, kind: PromptKind::YesNo });
            }
        }
        // Effects during the monsters' turns (polymorph, say) ask too.
        self.hold_for_effect(&cmd, false);
        self.confirmed.clear();
        self.update_vision();
    }

    /// If an effect asked a question, open it and hold the rest of the
    /// turn. Returns whether it did.
    fn hold_for_effect(&mut self, cmd: &Command, took: bool) -> bool {
        let Some((prompt, effect)) = self.deferred.take() else { return false };
        if self.is_over() {
            return false;
        }
        self.w.pending = Some(Pending { command: cmd.clone(), confirmed: Vec::new(), asking: None, effect: Some((effect, took)) });
        self.w.state = TurnState::NeedChoice(prompt);
        true
    }

    /// Answer an effect's question, then let the held turn finish.
    fn settle(&mut self, cmd: Command, effect: crate::asks::PendingEffect, answer: Option<Choice>, took: bool) {
        self.resolve_effect(effect, answer);
        let took = took || std::mem::take(&mut self.effect_took);
        if self.hold_for_effect(&cmd, took) {
            return;
        }
        if took && !self.is_over() {
            self.end_hero_action();
            self.hold_for_effect(&cmd, false);
        }
        self.update_vision();
    }

    pub(crate) fn confirmed(&self, c: Confirm) -> bool {
        self.confirmed.contains(&c)
    }

    pub(crate) fn outcome(&mut self) -> TurnOutcome {
        TurnOutcome { events: std::mem::take(&mut self.events), view: self.view(), state: self.w.state.clone() }
    }

    pub(crate) fn msg(&mut self, text: impl Into<String>) {
        let text = text.into();
        if text.is_empty() {
            return;
        }
        self.w.message_log.push(text.clone());
        if self.w.message_log.len() > 200 {
            self.w.message_log.remove(0);
        }
        self.events.push(GameEvent::Message(text));
    }

    pub(crate) fn event(&mut self, e: GameEvent) {
        self.events.push(e);
    }

    pub fn is_over(&self) -> bool {
        matches!(self.w.state, TurnState::GameOver(_))
    }

    pub fn ending(&self) -> Option<&Ending> {
        match &self.w.state {
            TurnState::GameOver(e) => Some(e),
            _ => None,
        }
    }

    pub fn message_log(&self) -> &[String] {
        &self.w.message_log
    }

    pub(crate) fn rng(&mut self) -> &mut Rng {
        &mut self.w.rng
    }

    pub(crate) fn obj(&self, id: ObjectId) -> Option<&Object> {
        self.w.objects.get(id)
    }

    pub(crate) fn obj_mut(&mut self, id: ObjectId) -> Option<&mut Object> {
        self.w.objects.get_mut(id)
    }

    pub(crate) fn mon(&self, id: MonsterId) -> Option<&Monster> {
        self.w.monsters.get(id)
    }

    pub(crate) fn mon_mut(&mut self, id: MonsterId) -> Option<&mut Monster> {
        self.w.monsters.get_mut(id)
    }

    pub(crate) fn otyp(&self, id: ObjectId) -> Option<ObjectKind> {
        self.obj(id).map(|o| o.kind)
    }

    pub(crate) fn kind_of(&self, id: &str) -> ObjectKind {
        self.cat.object_id(id).unwrap_or_else(|| panic!("catalog lacks object {id}"))
    }

    pub(crate) fn is_kind(&self, obj: ObjectId, id: &str) -> bool {
        self.otyp(obj).is_some_and(|k| self.cat.object(k).id == id)
    }

    pub(crate) fn hero_gender(&self) -> Gender {
        self.w.hero.gender
    }
}

pub(crate) fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn choice_fits(kind: &PromptKind, c: &Choice) -> bool {
    match (kind, c) {
        (PromptKind::Direction { vertical }, Choice::Aim(a)) => *vertical || matches!(a, crate::geom::Aim::Dir(_)),
        (PromptKind::Direction { .. }, Choice::Dir(_)) => true,
        (PromptKind::YesNo, Choice::Yes | Choice::No) => true,
        (PromptKind::Item { options }, Choice::Item(id)) => options.iter().any(|o| o.id == *id),
        (PromptKind::Menu { multiple: true, options }, Choice::Items(ids)) => {
            ids.iter().all(|id| options.iter().any(|o| o.object == Some(*id)))
        }
        (PromptKind::Menu { options, .. }, Choice::Index(i)) => options.iter().any(|o| o.index == *i),
        (PromptKind::Text, Choice::Text(_)) => true,
        (PromptKind::Position { .. }, Choice::Pos(p)) => p.is_ok(),
        _ => false,
    }
}
