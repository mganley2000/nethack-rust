//! Light fuel, luck, exercise, theft, the thrown iron ball, shop damage
//! and repair, item destruction, and `#dip`.

use nethack_content::Attribute;

use super::*;
use crate::command::{PromptKind, TurnState};
use crate::entity::{Buc, ObjLoc};
use crate::gen::MakeOpts;
use crate::geom::Dir;
use crate::ids::MonsterId;
use crate::rng::Rng;
use crate::world::{Room, RoomKind, ShopKind, TrapKind};

const HALL: &[&str] = &[
    "-----------------",
    "|...............|",
    "|.@.............|",
    "|...............|",
    "-----------------",
];

fn give(g: &mut Game, kind: &str) -> ObjectId {
    let k = g.kind_of(kind);
    let o = g.make_object(k, false);
    if let Some(x) = g.obj_mut(o) {
        x.buc = Buc::Uncursed;
    }
    g.give_hero(o)
}

fn calm(g: &mut Game) {
    g.lvl_mut().flags.no_monster_generation = true;
}

fn rest(g: &mut Game, turns: usize) -> Vec<String> {
    let mut all = Vec::new();
    for _ in 0..turns {
        let out = submit(g, Command::Rest);
        all.extend(messages(&out));
        if g.is_over() {
            break;
        }
    }
    all
}

fn hostile(g: &mut Game, species: &str, pos: Pos) -> MonsterId {
    let k = g.cat.monster_id(species).unwrap();
    let id = g.make_monster(k, pos, MakeOpts { peaceful: Some(false), asleep: Some(false), no_items: true, group: false, no_wait: true }).unwrap();
    g.update_vision();
    id
}

// ----- light -----

#[test]
fn lamps_flicker_and_go_out() {
    let mut g = arena("Valkyrie", HALL);
    calm(&mut g);
    let lamp = give(&mut g, "OIL_LAMP");
    g.obj_mut(lamp).unwrap().fuel = 52;
    let out = submit(&mut g, Command::Apply { item: Some(lamp), aim: None, target: None });
    assert!(said(&out, "lamp is now on"));
    let said_all = rest(&mut g, 60);
    assert!(said_all.iter().any(|m| m == "Your lamp flickers considerably."), "{said_all:?}");
    assert!(said_all.iter().any(|m| m == "Your lamp seems about to go out."));
    assert!(said_all.iter().any(|m| m == "Your lamp has gone out."));
    assert!(!g.obj(lamp).unwrap().lit);
    let out = submit(&mut g, Command::Apply { item: Some(lamp), aim: None, target: None });
    assert!(said(&out, "This lamp has no oil."));
}

#[test]
fn candles_are_consumed() {
    let mut g = arena("Valkyrie", HALL);
    calm(&mut g);
    let candle = give(&mut g, "WAX_CANDLE");
    assert_eq!(g.obj(candle).unwrap().fuel, 400);
    g.obj_mut(candle).unwrap().fuel = 18;
    submit(&mut g, Command::Apply { item: Some(candle), aim: None, target: None });
    let said_all = rest(&mut g, 20);
    assert!(said_all.iter().any(|m| m == "Your candle's flame flickers low!"), "{said_all:?}");
    assert!(said_all.iter().any(|m| m == "Your candle is consumed!"));
    assert!(g.obj(candle).is_none());
}

#[test]
fn lit_oil_burns_away_and_lights_left_behind_burn_too() {
    let mut g = arena("Valkyrie", HALL);
    calm(&mut g);
    let oil = give(&mut g, "POT_OIL");
    g.obj_mut(oil).unwrap().fuel = 3;
    let out = submit(&mut g, Command::Apply { item: Some(oil), aim: None, target: None });
    assert!(said(&out, "You light your potion."));
    let said_all = rest(&mut g, 5);
    assert!(said_all.iter().any(|m| m == "Your potion of oil has burnt away."), "{said_all:?}");
    assert!(g.obj(oil).is_none());

    let lamp = give(&mut g, "BRASS_LANTERN");
    g.obj_mut(lamp).unwrap().lit = true;
    g.obj_mut(lamp).unwrap().fuel = 500;
    let here = g.w.hero.pos;
    g.place_here(lamp, here);
    g.burn_while_away(800);
    assert!(!g.obj(lamp).unwrap().lit && g.obj(lamp).unwrap().fuel == 0);
}

// ----- luck -----

#[test]
fn luckstones_add_luck_and_hold_it() {
    let mut g = arena("Valkyrie", HALL);
    let stone = give(&mut g, "LUCKSTONE");
    assert_eq!(g.luck(), 3, "even an uncursed luckstone adds 3");
    g.obj_mut(stone).unwrap().buc = Buc::Cursed;
    assert_eq!(g.luck(), -3);

    g.w.hero.luck = 5;
    g.w.turn = 600;
    g.luck_tick();
    assert_eq!(g.w.hero.luck, 4, "a cursed stone lets good luck fade");
    g.obj_mut(stone).unwrap().buc = Buc::Blessed;
    g.luck_tick();
    assert_eq!(g.w.hero.luck, 4, "a blessed stone keeps it");
    g.destroy_object(stone);
    g.w.turn = 599;
    g.luck_tick();
    assert_eq!(g.w.hero.luck, 4, "only every 600 turns");
    g.w.turn = 1200;
    g.luck_tick();
    assert_eq!(g.w.hero.luck, 3);
}

// ----- exercise -----

#[test]
fn exercise_raises_and_abuse_lowers() {
    for seed in 0..50 {
        let mut g = arena("Valkyrie", HALL);
        g.w.rng = Rng::new(seed);
        let i = Attribute::Wis as usize;
        g.w.hero.attrs[i] = 10;
        g.w.hero.exercise[i] = 50;
        g.w.flags.next_attrib_check = 0;
        g.w.turn = 1;
        g.exercise_check();
        if g.w.hero.attrs[i] == 11 {
            assert!(g.events.iter().any(|e| matches!(e, GameEvent::Message(m) if m == "You must have been very observant.")));
            assert_eq!(g.w.hero.exercise[i], 0);
            assert!(g.w.flags.next_attrib_check >= 800);
            return;
        }
        assert_eq!(g.w.hero.exercise[i], 25, "half the exercise wears off");
    }
    panic!("exercise never paid off");
}

#[test]
fn hunger_and_fighting_exercise_the_body() {
    let mut g = arena("Valkyrie", HALL);
    g.w.hero.attrs[Attribute::Con as usize] = 3;
    g.w.hero.nutrition = 500;
    for t in 1..=200 {
        g.w.turn = t;
        g.exercise_check();
    }
    assert!(g.w.hero.exercise[Attribute::Con as usize] > 0, "not hungry is healthy");
}

// ----- theft -----

#[test]
fn nymphs_steal_and_vanish() {
    let mut g = arena("Valkyrie", HALL);
    calm(&mut g);
    for o in g.w.hero.inventory.clone() {
        g.destroy_object(o);
    }
    g.w.hero.equipment = Default::default();
    let dagger = give(&mut g, "DAGGER");
    let hero = g.w.hero.pos;
    let nymph = hostile(&mut g, "WATER_NYMPH", hero.offset(1, 0));
    let said_all = rest(&mut g, 10);
    assert!(said_all.iter().any(|m| m.contains("stole")), "{said_all:?}");
    assert_eq!(g.obj(dagger).unwrap().loc, ObjLoc::Monster(nymph));
    assert!(!g.mon(nymph).unwrap().pos.is_adjacent(g.w.hero.pos), "she teleported away");
}

#[test]
fn nymphs_charm_heroes_out_of_armor() {
    let mut g = arena("Valkyrie", HALL);
    calm(&mut g);
    for o in g.w.hero.inventory.clone() {
        g.destroy_object(o);
    }
    g.w.hero.equipment = Default::default();
    let suit = give(&mut g, "PLATE_MAIL");
    g.w.hero.equipment.suit = Some(suit);
    let hero = g.w.hero.pos;
    let nymph = hostile(&mut g, "WATER_NYMPH", hero.offset(1, 0));
    g.w.hero.hp = 500;
    let said_all = rest(&mut g, 20);
    assert!(said_all.iter().any(|m| m.contains("charms you.  You gladly start removing your suit.")), "{said_all:?}");
    assert!(said_all.iter().any(|m| m.contains("steals")), "{said_all:?}");
    assert_eq!(g.obj(suit).unwrap().loc, ObjLoc::Monster(nymph));
}

#[test]
fn leprechauns_take_gold() {
    let mut g = arena("Valkyrie", HALL);
    calm(&mut g);
    g.give_hero_gold(300);
    g.w.hero.hp = 500;
    let hero = g.w.hero.pos;
    hostile(&mut g, "LEPRECHAUN", hero.offset(1, 0));
    let said_all = rest(&mut g, 10);
    assert!(said_all.iter().any(|m| m == "Your purse feels lighter."), "{said_all:?}");
    assert!(g.hero_gold() < 300);
}

// ----- the iron ball -----

#[test]
fn a_thrown_ball_pulls_the_hero_along() {
    let mut g = arena("Valkyrie", HALL);
    calm(&mut g);
    g.punish(false);
    let p = g.punished().unwrap();
    g.detach_object(p.ball);
    let ball = g.give_hero(p.ball);
    let start = g.w.hero.pos;
    submit(&mut g, Command::Throw { item: Some(ball), dir: Some(Dir::E) });
    let land = match g.obj(ball).unwrap().loc {
        ObjLoc::Floor { pos, .. } => pos,
        other => panic!("ball at {other:?}"),
    };
    assert!(land.x > start.x + 1);
    assert_eq!(g.w.hero.pos, land.offset(-1, 0), "dragged up behind the ball");

    let pit_at = g.w.hero.pos.offset(2, 0);
    g.lvl_mut().add_trap(TrapKind::Pit, pit_at);
    g.detach_object(ball);
    let ball = g.give_hero(ball);
    g.w.hero.attrs[Attribute::Str as usize] = 6;
    submit(&mut g, Command::Throw { item: Some(ball), dir: Some(Dir::E) });
    if matches!(g.obj(ball).unwrap().loc, ObjLoc::Floor { pos, .. } if pos == pit_at) {
        assert_eq!(g.w.hero.pos, pit_at, "jerked into the pit after it");
    }
}

// ----- shop damage -----

const SHOP: &[&str] = &[
    "-------",
    "|.....|",
    "|.....|",
    "|.....|",
    "---+---",
    "   .   ",
    "   @   ",
];

fn shop_game(seed: u64) -> (Game, MonsterId) {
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
    assert!(g.make_shop(idx, ShopKind::General));
    for o in g.lvl().objects.iter().flat_map(|(_, v)| v.clone()).collect::<Vec<_>>() {
        g.destroy_object(o);
    }
    let keeper = g.lvl().rooms[idx].keeper.unwrap();
    g.w.hero.pos = at(1, 2);
    g.w.rng = Rng::new(seed);
    g.update_vision();
    (g, keeper)
}

#[test]
fn shopkeepers_bill_and_repair_dug_walls() {
    for seed in 0..20 {
        let (mut g, keeper) = shop_game(seed);
        g.give_hero_gold(1000);
        let wand = give(&mut g, "WAN_DIGGING");
        g.obj_mut(wand).unwrap().spe = 5;
        let wall = at(0, 2);
        let out = submit(&mut g, Command::Zap { item: Some(wand), aim: Some(crate::geom::Aim::Dir(Dir::W)), text: None });
        assert!(!g.lvl().terrain(wall).is_wall());
        let asked = matches!(&out.state, TurnState::NeedChoice(p) if matches!(p.kind, PromptKind::YesNo) && p.text.contains("worth of damage"));
        if !asked {
            assert!(said(&out, "How dare you dig into my shop?"), "{:?}", messages(&out));
            continue;
        }
        let out = choose(&mut g, Choice::Yes).unwrap();
        assert!(said(&out, "accepts your restitution"), "{:?}", messages(&out));
        assert_eq!(g.hero_gold(), 800);
        assert!(g.mon(keeper).unwrap().peaceful);
        g.w.hero.pos = at(2, 2);
        let said_all = rest(&mut g, 10);
        assert!(said_all.iter().any(|m| m == "Suddenly, a section of the wall closes up!"), "{said_all:?}");
        assert!(g.lvl().terrain(wall).is_wall());
        return;
    }
    panic!("the shopkeeper never asked to be paid");
}

#[test]
fn refusing_to_pay_angers_the_shopkeeper() {
    for seed in 0..20 {
        let (mut g, keeper) = shop_game(seed);
        g.give_hero_gold(1000);
        let wand = give(&mut g, "WAN_DIGGING");
        g.obj_mut(wand).unwrap().spe = 5;
        let out = submit(&mut g, Command::Zap { item: Some(wand), aim: Some(crate::geom::Aim::Dir(Dir::W)), text: None });
        if !matches!(&out.state, TurnState::NeedChoice(_)) {
            continue;
        }
        let out = choose(&mut g, Choice::No).unwrap();
        assert!(said(&out, "Oh, yes!  You'll pay!"));
        assert!(g.mon(keeper).is_none_or(|m| m.shopkeeper().is_some_and(|s| s.angry)));
        return;
    }
    panic!("never asked");
}

// ----- item destruction -----

#[test]
fn fire_burns_scrolls_and_cold_shatters_potions() {
    let mut g = arena("Valkyrie", HALL);
    let scrolls = give(&mut g, "SCR_IDENTIFY");
    g.obj_mut(scrolls).unwrap().quantity = 20;
    g.w.hero.hp = 500;
    g.destroy_items(None, crate::destroy::Element::Fire, 20);
    let left = g.obj(scrolls).map_or(0, |o| o.quantity);
    assert!(left < 20);
    assert!(g.events.iter().any(|e| matches!(e, GameEvent::Message(m) if m.contains("catch fire and burn") || m.contains("catches fire and burns"))));

    let potions = give(&mut g, "POT_HEALING");
    g.obj_mut(potions).unwrap().quantity = 20;
    g.destroy_items(None, crate::destroy::Element::Cold, 20);
    assert!(g.obj(potions).map_or(0, |o| o.quantity) < 20);

    let wand = give(&mut g, "WAN_STRIKING");
    let ring = give(&mut g, "RIN_SHOCK_RESISTANCE");
    for _ in 0..30 {
        g.destroy_items(None, crate::destroy::Element::Elec, 10);
    }
    assert!(g.obj(wand).is_none(), "wands explode");
    assert!(g.obj(ring).is_some(), "rings of shock resistance never do");
}

#[test]
fn a_worn_resistance_item_shields_the_pack() {
    let burned = |worn: Option<&str>| {
        let mut g = arena("Valkyrie", HALL);
        g.w.hero.hp = 5000;
        if let Some(kind) = worn {
            let ring = give(&mut g, kind);
            g.w.hero.equipment.left_ring = Some(ring);
        }
        let mut total = 0;
        for _ in 0..40 {
            let scrolls = give(&mut g, "SCR_IDENTIFY");
            g.obj_mut(scrolls).unwrap().quantity = 6;
            g.destroy_items(None, crate::destroy::Element::Fire, 5);
            total += 6 - g.obj(scrolls).map_or(0, |o| o.quantity);
            if g.obj(scrolls).is_some() {
                g.destroy_object(scrolls);
            }
        }
        total
    };
    let bare = burned(None);
    let shielded = burned(Some("RIN_FIRE_RESISTANCE"));
    assert!(bare > 20, "{bare}");
    assert!(shielded * 5 < bare, "a ring of fire resistance saves the pack ({shielded} vs {bare})");
}

// ----- dipping -----

#[test]
fn dipping_darts_in_sickness_poisons_them() {
    let mut g = arena("Valkyrie", HALL);
    let darts = give(&mut g, "DART");
    let potion = give(&mut g, "POT_SICKNESS");
    let out = submit(&mut g, Command::Dip { item: Some(darts), into: Some(potion) });
    assert!(said(&out, "forms a coating on the dart"), "{:?}", messages(&out));
    assert!(g.obj(darts).unwrap().poisoned);
    assert!(g.obj(potion).is_none());
    let healing = give(&mut g, "POT_HEALING");
    let out = submit(&mut g, Command::Dip { item: Some(darts), into: Some(healing) });
    assert!(said(&out, "A coating wears off the poisoned dart."), "{:?}", messages(&out));
    assert!(!g.obj(darts).unwrap().poisoned);
}

#[test]
fn holy_water_blesses_and_unholy_curses() {
    let mut g = arena("Valkyrie", HALL);
    let sword = give(&mut g, "LONG_SWORD");
    let holy = give(&mut g, "POT_WATER");
    g.obj_mut(holy).unwrap().buc = Buc::Blessed;
    let out = submit(&mut g, Command::Dip { item: Some(sword), into: Some(holy) });
    assert!(said(&out, "glows with a light blue aura."), "{:?}", messages(&out));
    assert_eq!(g.obj(sword).unwrap().buc, Buc::Blessed);
    let unholy = give(&mut g, "POT_WATER");
    g.obj_mut(unholy).unwrap().buc = Buc::Cursed;
    let out = submit(&mut g, Command::Dip { item: Some(sword), into: Some(unholy) });
    assert!(said(&out, "glows brown."));
    assert_eq!(g.obj(sword).unwrap().buc, Buc::Uncursed);
}

#[test]
fn water_dilutes_potions_and_blanks_scrolls() {
    let mut g = arena("Valkyrie", HALL);
    let scroll = give(&mut g, "SCR_IDENTIFY");
    assert_eq!(g.water_damage(scroll, true), crate::destroy::Soaked::Damaged);
    assert!(g.is_kind(scroll, "SCR_BLANK_PAPER"));
    let potion = give(&mut g, "POT_HEALING");
    g.water_damage(potion, true);
    assert!(g.obj(potion).unwrap().diluted);
    assert!(g.xname(potion).starts_with("diluted "));
    g.water_damage(potion, true);
    assert!(g.is_kind(potion, "POT_WATER"));
}

#[test]
fn potions_mix() {
    for seed in 0..30 {
        let mut g = arena("Valkyrie", HALL);
        g.w.rng = Rng::new(seed);
        g.w.hero.hp = 500;
        let heal = give(&mut g, "POT_HEALING");
        let gain = give(&mut g, "POT_GAIN_LEVEL");
        let out = submit(&mut g, Command::Dip { item: Some(heal), into: Some(gain) });
        assert!(said(&out, "mixes with the"), "{:?}", messages(&out));
        if said(&out, "They explode!") {
            continue;
        }
        assert!(g.w.hero.inventory.iter().any(|o| g.is_kind(*o, "POT_EXTRA_HEALING")));
        assert!(g.obj(gain).is_none());
        return;
    }
    panic!("every mixture exploded");
}

#[test]
fn oil_refills_lamps() {
    let mut g = arena("Valkyrie", HALL);
    let lamp = give(&mut g, "OIL_LAMP");
    g.obj_mut(lamp).unwrap().fuel = 0;
    let oil = give(&mut g, "POT_OIL");
    let out = submit(&mut g, Command::Dip { item: Some(lamp), into: Some(oil) });
    assert!(said(&out, "You fill your lamp with oil."), "{:?}", messages(&out));
    assert_eq!(g.obj(lamp).unwrap().fuel, 800);
}

#[test]
fn the_lady_of_the_lake_gives_knights_excalibur() {
    for seed in 0..200 {
        let mut g = arena("Knight", HALL);
        g.w.rng = Rng::new(seed);
        g.w.hero.xlevel = 5;
        let hero = g.w.hero.pos;
        g.lvl_mut().set_terrain(hero, Terrain::Fountain);
        let sword = give(&mut g, "LONG_SWORD");
        let out = submit(&mut g, Command::Dip { item: Some(sword), into: None });
        assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text.contains("into the fountain?")));
        let out = choose(&mut g, Choice::Yes).unwrap();
        if said(&out, "From the murky depths, a hand reaches up to bless the sword.") {
            let a = g.obj(sword).unwrap().artifact.unwrap();
            assert_eq!(g.cat.artifact(a).id, "EXCALIBUR");
            assert_eq!(g.lvl().terrain(hero), Terrain::Room);
            return;
        }
    }
    panic!("no Excalibur");
}
