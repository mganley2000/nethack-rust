//! Water (wading in, drowning, crawling out, soaking, swimming, and
//! turbulence), fountains and sinks that remember being looted, dipping
//! into sinks, disturbed graves, and object polymorph.

use nethack_content::{ObjectClass, Property};

use super::*;
use crate::command::TurnState;
use crate::entity::Buc;
use crate::geom::{Aim, Dir};
use crate::ids::MonsterId;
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

// ----- a gremlin hero in water -----

#[test]
fn a_gremlin_hero_multiplies_in_water() {
    let mut multiplied = false;
    for seed in 0..10 {
        let mut g = arena("Valkyrie", POND);
        calm(&mut g);
        g.w.rng = crate::rng::Rng::new(seed);
        let k = g.cat.monster_id("GREMLIN").unwrap();
        g.w.hero.polymorph = Some(crate::hero::PolyForm { kind: k, hp: 20, hpmax: 20, turns_left: 500 });
        submit(&mut g, Command::MoveOnly(Dir::E));
        if !log_has(&g, "You multiply!") {
            continue;
        }
        multiplied = true;
        let clone = g.monsters_here().into_iter().find(|m| g.mon(*m).unwrap().kind == k).expect("the copy");
        let c = g.mon(clone).unwrap();
        assert!(c.is_tame());
        assert_eq!(c.name.as_deref(), Some(g.hero().name.as_str()));
        let form = g.hero().polymorph.clone().unwrap();
        assert_eq!((form.hp, form.hpmax), (10, 10), "half the hit points went to the copy");
        assert!(g.hero().in_water, "gremlins swim");
        break;
    }
    assert!(multiplied);
}

// ----- underwater -----

fn underwater() -> Game {
    let mut g = arena("Valkyrie", POND);
    calm(&mut g);
    g.w.hero.props.intrinsic.insert(Property::MagicalBreathing);
    submit(&mut g, Command::MoveOnly(Dir::E));
    assert!(g.hero().in_water);
    g
}

#[test]
fn some_things_cannot_be_done_underwater() {
    let mut g = underwater();
    let out = submit(&mut g, Command::Chat(Some(Dir::E)));
    assert!(said(&out, "Your speech is unintelligible underwater."));
    let whistle = give(&mut g, "TIN_WHISTLE");
    let out = submit(&mut g, Command::Apply { item: Some(whistle), aim: None, target: None });
    assert!(said(&out, "You blow bubbles through your"), "{:?}", messages(&out));
    let lamp = give(&mut g, "OIL_LAMP");
    g.obj_mut(lamp).unwrap().fuel = 100;
    let out = submit(&mut g, Command::Apply { item: Some(lamp), aim: None, target: None });
    assert!(said(&out, "This is not a diving lamp."));
    assert!(!g.obj(lamp).unwrap().lit);
    let out = submit(&mut g, Command::Sit);
    assert!(said(&out, "You sit down on the muddy bottom."));
    let out = submit(&mut g, Command::Quaff(None));
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text == "Drink the water around you?"), "{:?}", out.state);
    let out = choose(&mut g, Choice::Yes).unwrap();
    assert!(said(&out, "Do you know what lives in this water?"));
}

#[test]
fn only_swimmers_can_reach_a_hero_underwater() {
    let mut g = underwater();
    let hero = g.hero().pos;
    let opts = crate::gen::MakeOpts { peaceful: Some(false), asleep: Some(false), no_items: true, group: false, no_wait: true };
    let jackal = g.make_monster(g.cat.monster_id("JACKAL").unwrap(), hero.step(Dir::W), opts).unwrap();
    let before = g.message_log().len();
    for _ in 0..10 {
        g.monster_attacks_hero(jackal);
    }
    assert_eq!(g.message_log().len(), before, "the jackal can't get at the hero");
    g.delete_monster(jackal, false);
    let eel = g.make_monster(g.cat.monster_id("GIANT_EEL").unwrap(), hero.step(Dir::E), opts).unwrap();
    sturdy(&mut g);
    for _ in 0..10 {
        g.monster_attacks_hero(eel);
    }
    assert!(g.message_log().len() > before, "an eel can");
}

#[test]
fn taking_off_magical_breathing_underwater_means_drowning() {
    let mut g = arena("Valkyrie", POND);
    calm(&mut g);
    let amulet = give(&mut g, "AMULET_OF_MAGICAL_BREATHING");
    g.w.hero.equipment.amulet = Some(amulet);
    submit(&mut g, Command::MoveOnly(Dir::E));
    assert!(g.hero().in_water);
    let out = submit(&mut g, Command::Remove(Some(amulet)));
    assert!(said(&out, "You suddenly inhale an unhealthy amount of water!"), "{:?}", messages(&out));
    assert!(said(&out, "You try to crawl out of the water."));
    assert!(!g.hero().in_water);
}

// ----- shops -----

const SHOP: &[&str] = &[
    "-------",
    "|.....|",
    "|.....|",
    "|.....|",
    "---+---",
    "   .   ",
    "   @   ",
];

fn shop_game() -> (Game, MonsterId) {
    let mut g = arena("Valkyrie", SHOP);
    calm(&mut g);
    let (a, b) = (at(1, 1), at(5, 3));
    let idx = g.lvl().rooms.len();
    g.lvl_mut().rooms.push(Room { lx: a.x, ly: a.y, hx: b.x, hy: b.y, lit: true, kind: RoomKind::Ordinary, doors: vec![at(3, 4)], ..Default::default() });
    for y in a.y..=b.y {
        for x in a.x..=b.x {
            g.lvl_mut().cells.get_mut(Pos::new(x, y)).unwrap().room = Some(idx as u8);
        }
    }
    g.lvl_mut().set_terrain(at(3, 4), Terrain::Door(crate::world::DoorState::NoDoor));
    assert!(g.make_shop(idx, crate::world::ShopKind::General));
    for o in g.lvl().objects.iter().flat_map(|(_, v)| v.clone()).collect::<Vec<_>>() {
        g.destroy_object(o);
    }
    let keeper = g.lvl().rooms[idx].keeper.unwrap();
    g.w.hero.pos = at(1, 2);
    g.update_vision();
    (g, keeper)
}

#[test]
fn polymorphing_shop_goods_angers_the_shopkeeper() {
    let (mut g, keeper) = shop_game();
    let spot = g.hero().pos;
    for k in ["DAGGER", "RING_MAIL", "APPLE"] {
        let o = g.make_object(g.kind_of(k), false);
        g.place_here(o, spot);
    }
    assert!(g.lvl().objects_at(spot).iter().all(|o| g.sale_price(*o).is_some()));
    g.polymorph_pile(spot);
    assert!(g.mon(keeper).unwrap().shopkeeper().unwrap().angry, "{:?}", g.message_log());
    assert!(!log_has(&g, "gets angry!"), "vanilla hot_pursuit is silent: {:?}", g.message_log());
}

#[test]
fn destroying_shop_goods_puts_them_on_the_bill() {
    let (mut g, keeper) = shop_game();
    let spot = at(3, 2);
    let o = g.make_object(g.kind_of("DAGGER"), false);
    g.place_here(o, spot);
    g.obj_mut(o).unwrap().quantity = 1;
    let price = g.unit_price(o);
    g.charge_for_lost_goods(o, 1);
    assert_eq!(g.mon(keeper).unwrap().shopkeeper().unwrap().debit, price);
    assert!(log_has(&g, "You owe"));
    g.w.hero.pos = at(3, 6);
    g.update_vision();
    let o2 = g.make_object(g.kind_of("DAGGER"), false);
    g.place_here(o2, spot);
    g.charge_for_lost_goods(o2, 1);
    assert!(g.mon(keeper).unwrap().shopkeeper().unwrap().angry, "a thief outside the shop");
}

// ----- spellbooks -----

#[test]
fn spellbooks_fade_after_four_readings() {
    let mut g = arena("Valkyrie", POND);
    calm(&mut g);
    let book = give(&mut g, "SPE_FORCE_BOLT");
    for _ in 0..4 {
        g.finish_study(book);
    }
    assert!(g.is_kind(book, "SPE_FORCE_BOLT"));
    let out = submit(&mut g, Command::Apply { item: Some(book), aim: None, target: None });
    assert!(said(&out, "ink in this spellbook is extremely faded."), "{:?}", messages(&out));
    g.finish_study(book);
    assert!(log_has(&g, "This spellbook is too faint to be read any more."));
    assert!(g.is_kind(book, "SPE_BLANK_PAPER"));
}

#[test]
fn polymorphed_spellbooks_wear_out() {
    let mut g = arena("Valkyrie", POND);
    calm(&mut g);
    let book = give(&mut g, "SPE_FORCE_BOLT");
    g.obj_mut(book).unwrap().studied = 3;
    g.poly_obj(book);
    assert!(g.is_kind(book, "SPE_BLANK_PAPER") || g.is_kind(book, "SPE_NOVEL"), "a fourth wear blanks it: {:?}", g.kind_id(book));
    let fresh = give(&mut g, "SPE_FORCE_BOLT");
    g.obj_mut(fresh).unwrap().studied = 2;
    g.poly_obj(fresh);
    if !g.is_kind(fresh, "SPE_BLANK_PAPER") && !g.is_kind(fresh, "SPE_NOVEL") {
        assert_eq!(g.obj(fresh).unwrap().studied, 3);
        g.finish_study(fresh);
        assert!(log_has(&g, "This spellbook is too faint to read even once."));
    }
}

// ----- lava -----

const LAVA: &[&str] = &["-------", "|@....|", "-------"];

#[test]
fn fire_resistance_means_sinking_into_lava() {
    let mut g = arena("Valkyrie", LAVA);
    calm(&mut g);
    sturdy(&mut g);
    g.w.hero.props.intrinsic.insert(Property::FireRes);
    let lava = at(2, 1);
    g.lvl_mut().set_terrain(lava, Terrain::Lava);
    let start = g.w.clone();
    let mut freed = false;
    for seed in 0..20 {
        g.w = start.clone();
        g.w.rng = crate::rng::Rng::new(seed);
        let out = submit(&mut g, Command::MoveOnly(Dir::E));
        assert!(said(&out, "You sink into the molten lava, but it only burns slightly!"), "{:?}", messages(&out));
        assert!(g.hero().stuck_in_lava.is_some());
        let out = submit(&mut g, Command::Rest);
        assert!(said(&out, "You sink deeper into the lava."));
        for _ in 0..12 {
            let out = submit(&mut g, Command::Move(Dir::W));
            if said(&out, "You pull yourself to the edge of the lava.") {
                freed = true;
                break;
            }
            assert!(said(&out, "You are stuck in the lava."));
            if g.is_over() {
                break;
            }
        }
        if freed {
            break;
        }
    }
    assert!(freed && g.hero().stuck_in_lava.is_none());
    submit(&mut g, Command::Move(Dir::W));
    assert_eq!(g.hero().pos, at(1, 1));
}

#[test]
fn staying_in_lava_is_fatal() {
    let mut g = arena("Valkyrie", LAVA);
    calm(&mut g);
    sturdy(&mut g);
    g.w.hero.props.intrinsic.insert(Property::FireRes);
    let lava = at(2, 1);
    g.lvl_mut().set_terrain(lava, Terrain::Lava);
    g.w.hero.pos = lava;
    g.w.hero.stuck_in_lava = Some((5, 2));
    submit(&mut g, Command::Rest);
    submit(&mut g, Command::Rest);
    assert!(log_has(&g, "You sink below the surface and die."));
    match &g.w.state {
        TurnState::GameOver(e) => assert_eq!(e.cause, "dissolved in molten lava"),
        s => panic!("{s:?}"),
    }
}

#[test]
fn lava_without_fire_resistance_burns_to_a_crisp() {
    let mut g = arena("Valkyrie", LAVA);
    calm(&mut g);
    g.lvl_mut().set_terrain(at(2, 1), Terrain::Lava);
    let scroll = give(&mut g, "SCR_LIGHT");
    submit(&mut g, Command::MoveOnly(Dir::E));
    assert!(log_has(&g, "You fall into the molten lava!") && log_has(&g, "You burn to a crisp..."));
    assert!(g.obj(scroll).is_none(), "paper burns up");
    match &g.w.state {
        TurnState::GameOver(e) => assert_eq!(e.cause, "burned by molten lava"),
        s => panic!("{s:?}"),
    }
}