//! Water (wading in, drowning, crawling out, soaking, swimming, and
//! turbulence), fountains and sinks that remember being looted, dipping
//! into sinks, disturbed graves, and object polymorph.

use nethack_content::{ObjectClass, Property};

use super::*;
use crate::command::TurnState;
use crate::entity::Buc;
use crate::geom::{Aim, Dir};
use crate::world::level::looted;
use crate::world::{Room, RoomKind};

const POND: &[&str] = &["-------", "|@}}}.|", "-------"];

fn calm(g: &mut Game) {
    g.lvl_mut().flags.no_monster_generation = true;
}

fn give(g: &mut Game, kind: &str) -> ObjectId {
    let k = g.kind_of(kind);
    let o = g.make_object(k, false);
    if let Some(x) = g.obj_mut(o) {
        x.buc = Buc::Uncursed;
    }
    g.give_hero(o)
}

fn log_has(g: &Game, text: &str) -> bool {
    g.message_log().iter().any(|m| m.contains(text))
}

fn sturdy(g: &mut Game) {
    g.w.hero.hp = 10_000;
    g.w.hero.hpmax = 10_000;
}

// ----- water -----

#[test]
fn wading_in_takes_the_m_prefix() {
    let mut g = arena("Valkyrie", POND);
    calm(&mut g);
    let start = g.hero().pos;
    let out = submit(&mut g, Command::Move(Dir::E));
    assert!(said(&out, "You avoid stepping into the pool of water."), "{:?}", messages(&out));
    assert_eq!(g.hero().pos, start);
    let out = submit(&mut g, Command::MoveOnly(Dir::E));
    assert!(said(&out, "You fall into the pool of water!"), "{:?}", messages(&out));
    assert!(said(&out, "You sink like a rock."));
    assert!(said(&out, "You try to crawl out of the water.") && said(&out, "Pheew!  That was close."), "{:?}", messages(&out));
    assert_eq!(g.hero().pos, start, "crawled back out");
    assert!(!g.hero().in_water);
}

#[test]
fn falling_in_soaks_scrolls() {
    let mut g = arena("Valkyrie", POND);
    calm(&mut g);
    for s in ["SCR_LIGHT", "SCR_ENCHANT_WEAPON", "SCR_ENCHANT_ARMOR", "SCR_REMOVE_CURSE", "SCR_TELEPORTATION", "SCR_GOLD_DETECTION", "SCR_FOOD_DETECTION", "SCR_MAGIC_MAPPING"] {
        give(&mut g, s);
    }
    submit(&mut g, Command::MoveOnly(Dir::E));
    let blank = g.hero().inventory.iter().filter(|o| g.is_kind(**o, "SCR_BLANK_PAPER")).count();
    assert!(blank > 0, "{:?}", g.message_log());
}

#[test]
fn nowhere_to_crawl_means_drowning() {
    let mut g = arena("Valkyrie", &["-----", "|}}}|", "|}@}|", "|}}}|", "-----"]);
    let p = g.hero().pos;
    g.lvl_mut().set_terrain(p, Terrain::Pool);
    g.hero_in_liquid();
    assert!(log_has(&g, "You drown."));
    match &g.w.state {
        TurnState::GameOver(e) => assert_eq!(e.cause, "drowned in a pool of water"),
        s => panic!("still playing: {s:?}"),
    }
}

#[test]
fn a_heavy_load_is_dumped_to_crawl_out() {
    let mut g = arena("Valkyrie", POND);
    for _ in 0..3 {
        give(&mut g, "HEAVY_IRON_BALL");
    }
    assert!(g.encumbrance() > 1);
    let before = g.hero().inventory.len();
    g.w.hero.pos = at(2, 1);
    g.hero_in_liquid();
    assert!(log_has(&g, "You dump some of your gear to lose weight..."), "{:?}", g.message_log());
    assert!(log_has(&g, "Pheew!  That was close."));
    assert!(g.hero().inventory.len() < before);
    assert!(g.encumbrance() <= 1);
}

const LAKE: &[&str] = &[
    "-----------",
    "|.........|",
    "|.}}}}}}}.|",
    "|.}}}}}}}.|",
    "|.}}}@}}}.|",
    "|.}}}}}}}.|",
    "|.}}}}}}}.|",
    "|.........|",
    "-----------",
];

#[test]
fn breathing_water_means_swimming_under_it() {
    let mut g = arena("Valkyrie", POND);
    calm(&mut g);
    g.w.hero.props.intrinsic.insert(Property::MagicalBreathing);
    let out = submit(&mut g, Command::MoveOnly(Dir::E));
    assert!(said(&out, "You fall into the pool of water.") && said(&out, "But you aren't drowning."), "{:?}", messages(&out));
    assert!(said(&out, "You touch bottom."));
    assert!(g.hero().in_water);
    assert!(!g.can_see(at(5, 1)), "underwater, only the water nearby is visible");
    for _ in 0..30 {
        if !g.hero().in_water {
            break;
        }
        submit(&mut g, Command::Move(Dir::W));
    }
    assert!(!g.hero().in_water);
    assert!(log_has(&g, "You are back on solid ground."));
}

#[test]
fn currents_push_swimmers_off_course() {
    let mut g = arena("Valkyrie", LAKE);
    calm(&mut g);
    let p = g.hero().pos;
    g.lvl_mut().set_terrain(p, Terrain::Pool);
    g.w.hero.props.intrinsic.insert(Property::MagicalBreathing);
    g.w.hero.in_water = true;
    for i in 0..40 {
        let d = if i % 2 == 0 { Dir::E } else { Dir::W };
        submit(&mut g, Command::MoveOnly(d));
    }
    assert!(log_has(&g, "Water turbulence affects your movements."));
}

// ----- fountains and sinks -----

fn on_feature(t: Terrain) -> (Game, Pos) {
    let mut g = arena("Valkyrie", POND);
    calm(&mut g);
    sturdy(&mut g);
    let p = g.hero().pos;
    g.lvl_mut().set_terrain(p, t);
    (g, p)
}

#[test]
fn magic_fountains_grant_one_boost() {
    let (mut g, p) = on_feature(Terrain::Fountain);
    g.lvl_mut().cells.get_mut(p).unwrap().magic_fountain = true;
    for _ in 0..30 {
        if log_has(&g, "Wow!  This makes you feel great!") {
            break;
        }
        g.lvl_mut().set_terrain(p, Terrain::Fountain);
        g.drink_fountain();
    }
    assert!(log_has(&g, "A wisp of vapor escapes the fountain..."));
    assert!(!g.lvl().cells.get(p).unwrap().magic_fountain, "only once");
}

#[test]
fn a_looted_fountain_gives_no_more_gems() {
    let (mut g, p) = on_feature(Terrain::Fountain);
    let dagger = give(&mut g, "DAGGER");
    for _ in 0..200 {
        g.lvl_mut().set_terrain(p, Terrain::Fountain);
        g.lvl_mut().cells.get_mut(p).unwrap().looted = looted::F_LOOTED;
        g.fountain_dip_luck(dagger, true);
        for m in g.monsters_here() {
            g.delete_monster(m, false);
        }
    }
    assert!(!log_has(&g, "You spot a gem in the sparkling waters!"));
    for _ in 0..400 {
        if log_has(&g, "You spot a gem in the sparkling waters!") {
            break;
        }
        g.lvl_mut().set_terrain(p, Terrain::Fountain);
        g.lvl_mut().cells.get_mut(p).unwrap().looted = 0;
        g.fountain_dip_luck(dagger, true);
        for m in g.monsters_here() {
            g.delete_monster(m, false);
        }
    }
    assert!(log_has(&g, "You spot a gem in the sparkling waters!"));
}

#[test]
fn the_town_watch_warns_before_a_fountain_dries_up() {
    let (mut g, p) = on_feature(Terrain::Fountain);
    g.lvl_mut().flags.town = true;
    let idx = g.lvl().rooms.len();
    g.lvl_mut().rooms.push(Room { lx: at(1, 1).x, ly: at(1, 1).y, hx: at(5, 1).x, hy: at(5, 1).y, lit: true, kind: RoomKind::Ordinary, ..Default::default() });
    g.lvl_mut().cells.get_mut(p).unwrap().room = Some(idx as u8);
    for _ in 0..40 {
        if log_has(&g, "The flow reduces to a trickle.") {
            break;
        }
        g.dryup(p, true);
    }
    assert_eq!(g.lvl().terrain(p), Terrain::Fountain, "a warning first");
    assert!(g.lvl().cells.get(p).unwrap().looted & looted::F_WARNED != 0);
    g.dryup(p, true);
    assert_eq!(g.lvl().terrain(p), Terrain::Room, "then it dries up for good");
}

#[test]
fn a_sink_coughs_up_its_pudding_once() {
    let (mut g, p) = on_feature(Terrain::Room);
    let sink = p.step(Dir::E);
    g.lvl_mut().set_terrain(sink, Terrain::Sink);
    for _ in 0..150 {
        g.kick_sink(sink);
        for m in g.monsters_here() {
            g.delete_monster(m, false);
        }
    }
    let puddings = g.message_log().iter().filter(|m| m.contains("A black ooze gushes up from the drain!")).count();
    assert_eq!(puddings, 1);
    assert!(g.lvl().cells.get(sink).unwrap().looted & looted::S_LPUDDING != 0);
}

#[test]
fn polymorph_poured_down_a_sink_changes_it() {
    let (mut g, p) = on_feature(Terrain::Sink);
    for _ in 0..20 {
        if log_has(&g, "The sink transforms into") {
            break;
        }
        g.lvl_mut().set_terrain(p, Terrain::Sink);
        let potion = give(&mut g, "POT_POLYMORPH");
        g.dip_sink(potion);
    }
    assert!(log_has(&g, "You pour the"), "{:?}", g.message_log());
    assert!(matches!(g.lvl().terrain(p), Terrain::Fountain | Terrain::Throne | Terrain::Altar | Terrain::Grave), "{:?}", g.lvl().terrain(p));
}

// ----- graves -----

#[test]
fn engraving_on_a_grave_rouses_a_ghoul_once() {
    let (mut g, p) = on_feature(Terrain::Grave);
    let dagger = give(&mut g, "DAGGER");
    let letter = g.obj(dagger).unwrap().inv_letter.unwrap();
    let out = submit(&mut g, Command::Engrave { with: Some(letter), text: Some("x".into()) });
    assert!(said(&out, "You disturb the undead!"), "{:?}", messages(&out));
    let ghouls = |g: &Game| g.monsters_here().into_iter().filter(|m| g.cat.monster(g.mon(*m).unwrap().kind).id == "GHOUL").count();
    assert_eq!(ghouls(&g), 1);
    assert!(g.lvl().cells.get(p).unwrap().disturbed);
    g.disturb_grave(p);
    assert_eq!(ghouls(&g), 1, "only the first time");
}

#[test]
fn digging_up_a_grave_finds_what_was_buried() {
    let (mut g, p) = on_feature(Terrain::Grave);
    g.dig_up_grave(p);
    assert_eq!(g.lvl().terrain(p), Terrain::Room);
    let found = ["You unearth a corpse.", "The grave's owner is very upset!", "You've disturbed a tomb!", "The grave is unoccupied.  Strange..."];
    assert!(found.iter().any(|f| log_has(&g, f)), "{:?}", g.message_log());
    let (mut g, p) = on_feature(Terrain::Grave);
    g.lvl_mut().cells.get_mut(p).unwrap().empty_grave = true;
    g.dig_up_grave(p);
    assert!(log_has(&g, "The grave is unoccupied.  Strange..."));
}

#[test]
fn kicking_a_headstone_can_topple_it() {
    let (mut g, p) = on_feature(Terrain::Room);
    let grave = p.step(Dir::E);
    for _ in 0..200 {
        if log_has(&g, "The headstone topples over and breaks!") {
            break;
        }
        g.lvl_mut().set_terrain(grave, Terrain::Grave);
        g.lvl_mut().cells.get_mut(grave).unwrap().disturbed = true;
        submit(&mut g, Command::Kick(Some(Dir::E)));
        for m in g.monsters_here() {
            g.delete_monster(m, false);
        }
    }
    assert!(!log_has(&g, "You disturb the undead!"), "a disturbed grave stays quiet");
    assert!(log_has(&g, "The headstone topples over and breaks!"));
    assert_eq!(g.lvl().terrain(grave), Terrain::Room);
    assert!(g.lvl().objects_at(grave).iter().any(|o| g.is_kind(*o, "ROCK")));
}

// ----- object polymorph -----

#[test]
fn dipping_into_polymorph_changes_the_object() {
    let mut g = arena("Valkyrie", POND);
    calm(&mut g);
    let sword = give(&mut g, "LONG_SWORD");
    let mut changed = false;
    for _ in 0..10 {
        let potion = give(&mut g, "POT_POLYMORPH");
        submit(&mut g, Command::Dip { item: Some(sword), into: Some(potion) });
        assert!(!g.hero().inventory.contains(&potion), "the potion is used up");
        if !g.is_kind(sword, "LONG_SWORD") {
            changed = true;
            break;
        }
    }
    assert!(changed);
    assert_eq!(g.cat.object(g.obj(sword).unwrap().kind).class, ObjectClass::Weapon, "stays a weapon");
    assert!(g.w.discoveries.is_known(&g.cat, g.kind_of("POT_POLYMORPH")));
}

#[test]
fn zapping_polymorph_down_changes_the_pile() {
    let mut g = arena("Valkyrie", POND);
    calm(&mut g);
    let here = g.hero().pos;
    let kinds = ["DAGGER", "RING_MAIL", "APPLE", "SCR_LIGHT", "POT_WATER", "TOWEL", "WAN_LIGHT", "RUBY"];
    let mut placed = Vec::new();
    for k in kinds {
        let o = g.make_object(g.kind_of(k), false);
        g.place_here(o, here);
        placed.push((o, g.obj(o).unwrap().kind));
    }
    let wand = give(&mut g, "WAN_POLYMORPH");
    g.obj_mut(wand).unwrap().spe = 5;
    submit(&mut g, Command::Zap { item: Some(wand), aim: Some(Aim::Down), text: None });
    let changed = placed.iter().filter(|(o, k)| g.obj(*o).is_none_or(|x| x.kind != *k)).count();
    assert!(changed >= 4, "{changed} of {} changed: {:?}", placed.len(), g.message_log());
    for (o, k) in &placed {
        if let Some(x) = g.obj(*o) {
            assert_eq!(g.cat.object(x.kind).class, g.cat.object(*k).class, "polymorph keeps the class");
        }
    }
}
