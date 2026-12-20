//! The endgame: the Wizard and covetous monsters, the Amulet, the
//! invocation, the Sanctum, the Planes, the Astral Plane, and ascension.

use std::sync::Arc;

use nethack_content::Catalog;

use super::*;
use crate::command::{EndKind, TurnState};
use crate::entity::{Buc, MonsterRole};
use crate::game::default_data_dir;
use crate::gen::MakeOpts;
use crate::world::{LevelKey, LevelTimerKind, TrapKind};

fn vanilla(seed: u64) -> Option<Game> {
    let dat = default_data_dir()?;
    let cfg = NewGame { seed, role: Some("Valkyrie".into()), data_dir: Some(dat), pet: false, ..Default::default() };
    Some(Game::new(cfg, Arc::new(Catalog::builtin())).expect("new game").0)
}

fn give(g: &mut Game, kind: &str, spe: i32) -> ObjectId {
    let k = g.kind_of(kind);
    let o = g.make_object(k, false);
    if let Some(x) = g.obj_mut(o) {
        x.spe = spe;
        x.buc = Buc::Uncursed;
    }
    g.give_hero(o)
}

/// Put the hero on `key` at `pos`, with no monsters about.
fn visit_empty(g: &mut Game, key: LevelKey, pos: Pos) {
    g.ensure_level(key);
    let residents: Vec<_> = g.w.monsters.iter().filter(|(_, m)| m.level == key).map(|(id, _)| id).collect();
    for m in residents {
        g.delete_monster(m, false);
    }
    g.w.hero.level = key;
    g.w.hero.pos = pos;
    g.update_vision();
    g.events.clear();
}

fn monster(g: &mut Game, species: &str, pos: Pos) -> crate::ids::MonsterId {
    let k = g.cat.monster_id(species).unwrap();
    g.w.uniques_made.retain(|u| *u != k);
    g.make_monster(k, pos, MakeOpts { peaceful: Some(false), asleep: Some(false), group: false, no_items: true, no_wait: true }).unwrap()
}

const ROOM: &[&str] = &[
    "--------------------",
    "|..................|",
    "|..................|",
    "|....@.............|",
    "|..................|",
    "|..................|",
    "--------------------",
];

#[test]
fn vlad_and_the_nemesis_hold_invocation_tools() {
    let Some(mut g) = vanilla(3) else { return };
    let Some(top) = g.w.dungeon.find_special("tower1") else { return };
    g.ensure_level(top);
    let vlad = g.w.monsters.iter().find(|(_, m)| m.level == top && g.cat.monster(m.kind).id == "VLAD_THE_IMPALER").map(|(_, m)| m.clone()).expect("Vlad");
    assert!(vlad.inventory.iter().any(|o| g.is_kind(*o, "CANDELABRUM_OF_INVOCATION")));
}

#[test]
fn the_sanctum_high_priest_has_the_amulet_and_turns_hostile() {
    let Some(mut g) = vanilla(4) else { return };
    let Some(sanctum) = g.w.dungeon.find_special("sanctum") else { return };
    g.ensure_level(sanctum);
    assert!(g.w.flags.script_errors.is_empty(), "{:#?}", g.w.flags.script_errors);
    let lvl = g.level(sanctum).unwrap().clone();
    let altar = lvl.altars.iter().find(|a| a.high).expect("a high altar").clone();
    assert_eq!(altar.alignment, -128);
    let priest = g.w.monsters.iter().find(|(_, m)| m.level == sanctum && g.cat.monster(m.kind).id == "HIGH_CLERIC").map(|(id, _)| id).expect("the high priest");
    assert!(g.mon(priest).unwrap().inventory.iter().any(|o| g.is_kind(*o, "AMULET_OF_YENDOR")));
    assert!(g.mon(priest).unwrap().peaceful);
    assert!(g.w.flags.made_amulet);
    g.w.hero.level = sanctum;
    let room = lvl.room_at(altar.pos).unwrap();
    g.enter_temple(room);
    assert!(g.message_log().iter().any(|m| m.contains("Infidel, you have entered Moloch's Sanctum!")));
    assert!(!g.mon(priest).unwrap().peaceful);
}

#[test]
fn the_invocation_opens_the_way_to_the_sanctum() {
    let Some(mut g) = vanilla(5) else { return };
    let gehennom = g.w.dungeon.dungeon_named("Gehennom").unwrap();
    let levels = g.w.dungeon.info(gehennom).unwrap().levels;
    let key = LevelKey::new(gehennom, levels - 1);
    g.ensure_level(key);
    assert!(g.w.flags.script_errors.is_empty(), "{:#?}", g.w.flags.script_errors);
    let lvl = g.level(key).unwrap().clone();
    assert!(lvl.stair(false).is_none(), "no way down before the invocation: {:?} {:?}", lvl.special, lvl.traps.iter().map(|t| t.kind).collect::<Vec<_>>());
    let traps: Vec<_> = lvl.traps.iter().map(|t| t.kind).collect();
    let square = lvl.traps.iter().find(|t| t.kind == TrapKind::VibratingSquare).unwrap_or_else(|| panic!("a vibrating square: {:?} {traps:?}", lvl.special)).pos;
    visit_empty(&mut g, key, square);
    let book = give(&mut g, "SPE_BOOK_OF_THE_DEAD", 0);
    // Without the other tools the Book only chills.
    let out = submit(&mut g, Command::Read { item: Some(book), target: None, text: None });
    assert!(said(&out, "A chill runs down your spine."), "{:?}", messages(&out));
    let bell = give(&mut g, "BELL_OF_OPENING", 3);
    let candelabrum = give(&mut g, "CANDELABRUM_OF_INVOCATION", 0);
    let candles = give(&mut g, "WAX_CANDLE", 0);
    if let Some(c) = g.obj_mut(candles) {
        c.quantity = 7;
    }
    let out = submit(&mut g, Command::Apply { item: Some(candles), aim: None, target: None });
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text.starts_with("Attach")), "{:?}", out.state);
    let out = choose(&mut g, Choice::Yes).unwrap();
    assert!(said(&out, "You attach 7 candles"), "{:?}", messages(&out));
    assert_eq!(g.obj(candelabrum).unwrap().spe, 7);
    let out = submit(&mut g, Command::Apply { item: Some(candelabrum), aim: None, target: None });
    assert!(said(&out, "glows with a strange light!"), "{:?}", messages(&out));
    let out = submit(&mut g, Command::Apply { item: Some(bell), aim: None, target: None });
    assert!(said(&out, "issues an unsettling shrill sound"), "{:?}", messages(&out));
    let out = submit(&mut g, Command::Read { item: Some(book), target: None, text: None });
    assert!(said(&out, "You are standing at the top of a stairwell leading down!"), "{:?}", messages(&out));
    let stairs = g.lvl().stair(false).expect("stairs down").clone();
    assert_eq!(stairs.pos, square);
    assert_eq!(stairs.dest, g.w.dungeon.find_special("sanctum"));
    assert!(g.w.flags.invoked && g.w.flags.demigod);
    assert!(g.lvl().traps.iter().any(|t| t.kind == TrapKind::Fire), "a ring of fire traps");
}

#[test]
fn the_wizard_comes_for_the_amulet_and_steals_it() {
    let mut g = arena("Valkyrie", ROOM);
    let amulet = give(&mut g, "AMULET_OF_YENDOR", 0);
    assert!(g.w.flags.made_amulet);
    let wizard = monster(&mut g, "WIZARD_OF_YENDOR", at(17, 1));
    g.tactics(wizard);
    assert!(g.mon(wizard).unwrap().pos.is_adjacent(g.hero().pos), "he teleports to the hero");
    g.steal_amulet(wizard);
    assert!(g.mon(wizard).unwrap().inventory.contains(&amulet) || g.w.monsters.iter().any(|(_, m)| m.inventory.contains(&amulet)));
    assert!(!g.hero_has_amulet());
    assert!(g.message_log().iter().any(|m| m.contains("steals")));
}

#[test]
fn the_amulet_grants_a_wish_and_blocks_level_teleport() {
    let mut g = arena("Valkyrie", ROOM);
    give(&mut g, "AMULET_OF_YENDOR", 0);
    let out = submit(&mut g, Command::Search);
    assert!(said(&out, "The Amulet is bestowing a wish upon you!"), "{:?}", messages(&out));
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text == "For what do you wish?"));
    choose(&mut g, Choice::Text("nothing".into())).unwrap();
    let here = g.here();
    g.level_teleport_hero();
    assert_eq!(g.here(), here);
    assert!(g.message_log().iter().any(|m| m.contains("very disoriented")));
}

#[test]
fn the_dead_wizard_returns() {
    let mut g = arena("Valkyrie", ROOM);
    let wizard = monster(&mut g, "WIZARD_OF_YENDOR", at(10, 2));
    g.damage_monster(wizard, 10_000, crate::combat::Killer::Hero);
    assert!(g.mon(wizard).is_none());
    assert!(g.w.flags.demigod && g.w.flags.demigod_timer > 0);
    g.resurrect();
    assert!(g.message_log().iter().any(|m| m.contains("So thou thought thou couldst kill me, fool.")));
    assert!(g.monsters_here().into_iter().any(|m| g.is_wizard(m)));
}

#[test]
fn riders_rise_again() {
    let mut g = arena("Valkyrie", ROOM);
    let death = monster(&mut g, "DEATH", at(10, 2));
    g.damage_monster(death, 10_000, crate::combat::Killer::Hero);
    assert!(g.mon(death).is_none());
    let timer = g.lvl().timers.iter().find(|t| matches!(t.kind, LevelTimerKind::Revive(_))).copied().expect("a revival timer");
    assert!(timer.turn >= g.w.turn + 12);
    g.w.turn = timer.turn;
    g.run_level_timers();
    assert!(g.monsters_here().into_iter().any(|m| g.mon(m).is_some_and(|x| g.cat.monster(x.kind).id == "DEATH")));
    assert!(g.message_log().iter().any(|m| m.contains("spectral skulls")));
}

#[test]
fn climbing_out_with_the_amulet_reaches_the_planes() {
    let Some(mut g) = vanilla(6) else { return };
    give(&mut g, "AMULET_OF_YENDOR", 0);
    g.w.flags.amulet_wish = true;
    g.w.hero.hpmax = 10_000;
    g.w.hero.hp = 10_000;
    let up = g.lvl().stair(true).unwrap().pos;
    g.w.hero.pos = up;
    let out = submit(&mut g, Command::GoUp);
    assert!(matches!(out.state, TurnState::NeedChoice(_)));
    choose(&mut g, Choice::Yes).unwrap();
    assert!(!g.is_over(), "{:?}", g.message_log().iter().rev().take(8).collect::<Vec<_>>());
    assert_eq!(g.lvl().special.as_deref(), Some("earth"));
    assert!(g.message_log().iter().any(|m| m.contains("Well done, mortal!")));
    assert!(g.monsters_here().into_iter().any(|m| g.is_wizard(m)), "the Wizard comes to take it back");
}

#[test]
fn the_plane_of_water_drifts_in_bubbles() {
    let Some(mut g) = vanilla(7) else { return };
    let Some(water) = g.w.dungeon.find_special("water") else { return };
    g.ensure_level(water);
    assert!(g.w.flags.script_errors.is_empty(), "{:#?}", g.w.flags.script_errors);
    assert!(!g.level(water).unwrap().bubbles.is_empty());
    let spot = Pos::all().find(|p| g.level(water).unwrap().terrain(*p) == Terrain::Air).expect("an air bubble");
    visit_empty(&mut g, water, spot);
    for _ in 0..10 {
        let before = g.hero().pos;
        g.planes_tick();
        let after = g.hero().pos;
        assert!(before.dist2(after) <= 2, "carried at most one step");
        assert_eq!(g.lvl().terrain(after), Terrain::Air, "still inside the bubble");
    }
}

#[test]
fn the_planes_of_air_and_fire() {
    let Some(mut g) = vanilla(8) else { return };
    let (Some(air), Some(fire)) = (g.w.dungeon.find_special("air"), g.w.dungeon.find_special("fire")) else { return };
    g.ensure_level(air);
    let lvl = g.level(air).unwrap();
    assert!(!lvl.bubbles.is_empty());
    assert!(Pos::all().any(|p| lvl.terrain(p) == Terrain::Cloud));
    assert!(Terrain::Air.is_walkable());
    g.ensure_level(fire);
    assert!(g.level(fire).unwrap().flags.fumaroles);
    let spot = Pos::all().find(|p| g.level(fire).unwrap().is_empty_floor(*p)).unwrap();
    visit_empty(&mut g, fire, spot);
    for _ in 0..60 {
        g.planes_tick();
    }
    assert!(!g.lvl().clouds.is_empty() || g.message_log().iter().any(|m| m.contains("whoosh")), "the lava vents gas");
}

fn astral(seed: u64) -> Option<(Game, LevelKey)> {
    let mut g = vanilla(seed)?;
    let key = g.w.dungeon.find_special("astral")?;
    g.ensure_level(key);
    assert!(g.w.flags.script_errors.is_empty(), "{:#?}", g.w.flags.script_errors);
    Some((g, key))
}

#[test]
fn the_astral_plane_welcomes_the_worthy() {
    let Some((mut g, key)) = astral(9) else { return };
    let from = g.here();
    g.w.hero.alignment_record = 20;
    g.change_level(key, crate::action::Arrival::Random);
    assert!(g.message_log().iter().any(|m| m.contains("Here the High Temple of Tyr is located.")), "%d is the hero's god");
    assert!(g.message_log().iter().any(|m| m.contains("Thou hast been worthy of me!")));
    let angel = g.monsters_here().into_iter().find(|m| g.mon(*m).is_some_and(|x| x.is_tame() && g.cat.monster(x.kind).id == "ANGEL"));
    assert!(angel.is_some(), "a guardian angel");
    let rivals = g.monsters_here().into_iter().filter(|m| g.mon(*m).is_some_and(|x| x.name.as_deref().is_some_and(|n| n.contains(" the ")))).count();
    assert!(rivals >= 3, "player-monsters: {rivals}");
    let mine = g.hero().alignment.value();
    for m in g.monsters_here() {
        let x = g.mon(m).unwrap();
        if let MonsterRole::Priest { alignment, .. } = x.role {
            assert_eq!(x.peaceful, alignment == mine, "priests of other gods are hostile");
        }
    }
    let _ = from;
}

#[test]
fn offering_the_amulet_on_your_high_altar_ascends() {
    let Some((mut g, key)) = astral(10) else { return };
    let mine = g.hero().alignment.value();
    let altar = g.level(key).unwrap().altars.iter().find(|a| a.high && a.alignment == mine).unwrap().pos;
    visit_empty(&mut g, key, altar);
    let amulet = give(&mut g, "AMULET_OF_YENDOR", 0);
    g.w.flags.amulet_wish = true;
    let out = submit(&mut g, Command::Offer(Some(amulet)));
    assert!(said(&out, "You ascend to the status of Demigoddess..."), "{:?}", messages(&out));
    assert!(matches!(&out.state, TurnState::GameOver(e) if e.kind == EndKind::Ascended));
}

#[test]
fn offering_elsewhere_fails() {
    let Some((mut g, key)) = astral(11) else { return };
    let mine = g.hero().alignment.value();
    let altar = g.level(key).unwrap().altars.iter().find(|a| a.high && a.alignment != mine).unwrap().pos;
    visit_empty(&mut g, key, altar);
    let amulet = give(&mut g, "AMULET_OF_YENDOR", 0);
    g.w.flags.amulet_wish = true;
    let out = submit(&mut g, Command::Offer(Some(amulet)));
    assert!(said(&out, "accepts your gift"), "{:?}", messages(&out));
    assert!(matches!(&out.state, TurnState::GameOver(e) if e.kind == EndKind::Escaped && e.cause.contains("celestial disgrace")));
    // An ordinary altar is too soon.
    let mut g = arena("Valkyrie", ROOM);
    let here = g.hero().pos;
    let align = g.hero().alignment.value();
    g.lvl_mut().add_altar(here, align);
    let amulet = give(&mut g, "AMULET_OF_YENDOR", 0);
    g.w.flags.amulet_wish = true;
    let out = submit(&mut g, Command::Offer(Some(amulet)));
    assert!(said(&out, "You feel ashamed."), "{:?}", messages(&out));
    assert!(!g.is_over());
}
