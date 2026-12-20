//! Transcript tests: scripted commands against small drawn maps, checked
//! against the events and view they produce.

mod catalog_ids;
mod combat_gaps;
mod dungeon;
mod endgame;
mod item_gaps;
mod items_combat;
mod levels;
mod monster_gaps;
mod monster_items;
mod playtest_fixes;
mod roles;
mod saves;
mod scaffold;
mod shops_rooms;
mod skills;
mod soak;
mod space_hero;
mod themed;
mod tins_engraving;
mod verbs;
mod world;
mod world_gaps;

use std::sync::Arc;

use nethack_content::Catalog;

use crate::command::{Choice, Command, CommandError};
use crate::event::GameEvent;
use crate::game::{Game, NewGame, TurnOutcome};
use crate::geom::Pos;
use crate::ids::ObjectId;
use crate::world::{DoorState, Level, Terrain, WallKind};

/// Top-left map character lands here, clear of the map edge.
const ORIGIN: Pos = Pos::new(2, 2);

pub(crate) fn new_game(seed: u64, role: &str, pet: bool) -> (Game, TurnOutcome) {
    let cfg = NewGame {
        seed,
        role: Some(role.into()),
        race: Some("human".into()),
        data_dir: None,
        pet,
        ..Default::default()
    };
    Game::new(cfg, Arc::new(Catalog::builtin())).expect("new game")
}

/// Map position of the character at `col`, `row` of a drawn map.
pub(crate) fn at(col: i32, row: i32) -> Pos {
    ORIGIN.offset(col, row)
}

/// A game whose current level is replaced by `map`:
/// `-|` walls, `.` lit floor, `,` dark floor, `#` corridor, `+` closed door,
/// `L` locked door, `'` open door, `S` secret door, `}` pool, `0` boulder on
/// floor, `@` the hero on floor. Everything else is solid rock.
pub(crate) fn arena(role: &str, map: &[&str]) -> Game {
    let (mut g, _) = new_game(7, role, false);
    for id in g.monsters_here() {
        g.delete_monster(id, false);
    }
    let floor: Vec<ObjectId> = g.lvl().objects.iter().flat_map(|(_, v)| v.clone()).collect();
    for o in floor {
        g.destroy_object(o);
    }
    let mut level = Level::new(g.here());
    level.visited = true;
    let mut hero = None;
    let mut boulders = Vec::new();
    for (row, line) in map.iter().enumerate() {
        for (col, ch) in line.chars().enumerate() {
            let p = at(col as i32, row as i32);
            let (t, lit) = match ch {
                '-' => (Terrain::Wall(WallKind::Horizontal), true),
                '|' => (Terrain::Wall(WallKind::Vertical), true),
                '.' => (Terrain::Room, true),
                ',' => (Terrain::Room, false),
                '#' => (Terrain::Corridor, false),
                '+' => (Terrain::Door(DoorState::Closed), true),
                'L' => (Terrain::Door(DoorState::Locked), true),
                '\'' => (Terrain::Door(DoorState::Open), true),
                'S' => (Terrain::SecretDoor, true),
                '}' => (Terrain::Pool, true),
                '0' => {
                    boulders.push(p);
                    (Terrain::Room, true)
                }
                '@' => {
                    hero = Some(p);
                    (Terrain::Room, true)
                }
                _ => (Terrain::Stone, false),
            };
            if let Some(c) = level.cells.get_mut(p) {
                c.terrain = t;
                c.lit = lit;
            }
        }
    }
    level.fix_walls();
    *g.lvl_mut() = level;
    g.w.hero.pos = hero.expect("map has a hero");
    for b in boulders {
        let k = g.kind_of("BOULDER");
        let o = g.make_object(k, false);
        g.place_here(o, b);
    }
    g.update_vision();
    g.events.clear();
    g
}

pub(crate) fn submit(g: &mut Game, cmd: Command) -> TurnOutcome {
    g.submit(cmd).expect("command accepted")
}

pub(crate) fn choose(g: &mut Game, c: Choice) -> Result<TurnOutcome, CommandError> {
    g.submit(Command::Choose(c))
}

pub(crate) fn messages(out: &TurnOutcome) -> Vec<String> {
    out.events
        .iter()
        .filter_map(|e| match e {
            GameEvent::Message(m) => Some(m.clone()),
            _ => None,
        })
        .collect()
}

pub(crate) fn said(out: &TurnOutcome, text: &str) -> bool {
    messages(out).iter().any(|m| m.contains(text))
}
