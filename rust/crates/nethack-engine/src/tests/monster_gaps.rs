//! Hiding monsters and mimics, waiting monsters, demon and Rider speech,
//! Riders rising away from where they died, rival adventurers'
//! artifacts, and corpses that remember their monster.

use std::sync::Arc;

use nethack_content::Catalog;

use super::*;
use crate::command::TurnState;
use crate::entity::{Buc, Disguise};
use crate::game::default_data_dir;
use crate::gen::MakeOpts;
use crate::geom::Dir;
use crate::ids::MonsterId;
use crate::world::{LevelKey, LevelTimerKind};

const HALL: &[&str] = &[
    "-----------------",
    "|...............|",
    "|.@.............|",
    "|...............|",
    "-----------------",
];

fn calm(g: &mut Game) {
    g.lvl_mut().flags.no_monster_generation = true;
}

fn hall() -> Game {
    let mut g = arena("Valkyrie", HALL);
    calm(&mut g);
    g
}

fn monster(g: &mut Game, species: &str, pos: Pos, peaceful: bool) -> MonsterId {
    let k = g.cat.monster_id(species).unwrap();
    g.w.uniques_made.retain(|u| *u != k);
    let id = g.make_monster(k, pos, MakeOpts { peaceful: Some(peaceful), asleep: Some(false), no_items: true, group: false, no_wait: true }).unwrap();
    g.update_vision();
    id
}

fn drop_at(g: &mut Game, kind: &str, pos: Pos) -> ObjectId {
    let k = g.kind_of(kind);
    let o = g.make_object(k, false);
    if let Some(x) = g.obj_mut(o) {
        x.buc = Buc::Uncursed;
    }
    g.place_here(o, pos);
    o
}

fn species_here(g: &Game, species: &str) -> Option<MonsterId> {
    g.monsters_here().into_iter().find(|m| g.mon(*m).is_some_and(|x| g.cat.monster(x.kind).id == species))
}

fn logged(g: &Game, text: &str) -> bool {
    g.message_log().iter().any(|m| m.contains(text))
}

// ----- hiding -----

#[test]
fn snakes_hide_under_objects_until_bumped() {
    let mut g = hall();
    let spot = g.hero().pos.step(Dir::E);
    drop_at(&mut g, "DAGGER", spot);
    let snake = monster(&mut g, "SNAKE", spot, false);
    assert!(g.hide_under(snake));
    g.update_vision();
    assert!(g.view().monster_at(spot).is_none(), "a hidden snake isn't shown");
    let out = submit(&mut g, Command::Move(Dir::E));
    assert!(said(&out, "Wait!  There's a snake hiding under a dagger!"), "{:?}", messages(&out));
    assert!(!g.mon(snake).unwrap().hidden);
    assert_eq!(g.hero().pos, spot.step(Dir::W), "the hero didn't step onto it");
}

#[test]
fn hidden_attackers_are_found_and_lose_their_cover() {
    let mut g = hall();
    let spot = g.hero().pos.step(Dir::E);
    let dagger = drop_at(&mut g, "DAGGER", spot);
    let snake = monster(&mut g, "SNAKE", spot, false);
    assert!(g.hide_under(snake));
    g.hidden_attacker_found(snake);
    assert!(logged(&g, "A snake was hidden under a dagger!"));
    assert!(g.hide_under(snake));
    g.destroy_object(dagger);
    assert!(!g.mon(snake).unwrap().hidden, "nothing left to hide under");
}

#[test]
fn level_creation_hides_snakes_and_eels() {
    let mut g = hall();
    g.in_mklev = true;
    let spot = at(8, 2);
    let snake = monster(&mut g, "SNAKE", spot, false);
    g.in_mklev = false;
    assert!(!g.lvl().objects_at(spot).is_empty(), "something to hide under");
    assert!(g.mon(snake).unwrap().hidden);

    let pool = at(12, 2);
    g.lvl_mut().set_terrain(pool, Terrain::Pool);
    let eel = monster(&mut g, "GIANT_EEL", pool, false);
    assert!(g.hide_under(eel), "eels hide under water");
    g.lvl_mut().set_terrain(pool, Terrain::Room);
    g.maybe_unhide_at(pool);
    assert!(!g.mon(eel).unwrap().hidden, "not out of the water");
}

#[test]
fn searching_finds_hidden_monsters() {
    let mut g = hall();
    let spot = g.hero().pos.step(Dir::E);
    let piercer = monster(&mut g, "ROCK_PIERCER", spot, false);
    g.mon_mut(piercer).unwrap().hidden = true;
    let out = submit(&mut g, Command::Search);
    assert!(said(&out, "You find a rock piercer."), "{:?}", messages(&out));
    assert!(!g.mon(piercer).unwrap().hidden);
}

#[test]
fn piercers_drop_on_the_hero_from_the_ceiling() {
    let mut g = hall();
    let spot = g.hero().pos.step(Dir::E);
    let piercer = monster(&mut g, "ROCK_PIERCER", spot, false);
    g.mon_mut(piercer).unwrap().hidden = true;
    let out = submit(&mut g, Command::Move(Dir::E));
    assert!(said(&out, "A rock piercer suddenly drops from the ceiling!"), "{:?}", messages(&out));
    assert_eq!(g.hero().pos, spot, "the hero walked underneath");
    let p = g.mon(piercer).unwrap();
    assert!(!p.hidden && p.pos != spot, "it moved aside");
}

#[test]
fn unwatched_piercers_hide_again() {
    let mut g = hall();
    let spot = at(14, 1);
    let piercer = monster(&mut g, "ROCK_PIERCER", spot, false);
    let mut hid = false;
    for _ in 0..30 {
        g.vision = crate::geom::Grid::new(false);
        g.mon_mut(piercer).unwrap().movement = 12;
        g.monster_turn(piercer);
        if g.mon(piercer).unwrap().hidden {
            hid = true;
            break;
        }
    }
    assert!(hid, "a piercer out of sight goes back to the ceiling");
}

// ----- mimics -----

#[test]
fn mimics_disguise_themselves_and_stick_when_found() {
    let mut g = hall();
    g.w.hero.hp = 10_000;
    g.w.hero.hpmax = 10_000;
    let spot = g.hero().pos.step(Dir::E);
    let mimic = monster(&mut g, "GIANT_MIMIC", spot, false);
    let disguise = g.mon(mimic).unwrap().disguise.expect("a disguise");
    let v = g.view();
    assert!(v.monster_at(spot).is_none(), "the mimic isn't shown as itself");
    let cell = v.cell(spot).unwrap();
    match disguise {
        Disguise::Object { kind, .. } => assert_eq!(cell.object.as_ref().map(|o| o.class), Some(g.cat.object(kind).class)),
        Disguise::Furniture(t) => assert_eq!(cell.terrain, Some(t)),
        Disguise::Monster(_) => panic!("mimics copy objects or furniture"),
    }
    let out = submit(&mut g, Command::Move(Dir::E));
    assert!(said(&out, "giant mimic!"), "{:?}", messages(&out));
    assert!(g.mon(mimic).unwrap().disguise.is_none());
    assert_eq!(g.hero().held_by, Some(mimic), "a giant mimic sticks to the hero");
    let mut tries = Vec::new();
    for _ in 0..40 {
        let out = submit(&mut g, Command::Move(Dir::W));
        tries.extend(messages(&out));
        if g.hero().held_by.is_none() {
            break;
        }
    }
    assert!(tries.iter().any(|m| m.contains("You cannot escape from the giant mimic!") || m.contains("You pull free from the giant mimic.")), "{tries:?}");
}

#[test]
fn mimics_in_shops_and_doorways_look_the_part() {
    let mut g = hall();
    let door = at(1, 2);
    g.lvl_mut().set_terrain(door, Terrain::Door(DoorState::NoDoor));
    let mimic = monster(&mut g, "SMALL_MIMIC", door, false);
    g.mon_mut(mimic).unwrap().disguise = None;
    g.set_mimic_sym(mimic);
    assert_eq!(g.mon(mimic).unwrap().disguise, Some(Disguise::Furniture(Terrain::Door(DoorState::Closed))));
    let spot = at(10, 3);
    drop_at(&mut g, "LONG_SWORD", spot);
    let other = monster(&mut g, "SMALL_MIMIC", at(10, 1), false);
    g.move_monster(other, spot);
    g.set_mimic_sym(other);
    assert!(matches!(g.mon(other).unwrap().disguise, Some(Disguise::Object { kind, .. }) if g.cat.object(kind).id == "LONG_SWORD"));
}

#[test]
fn the_wizards_double_looks_like_something_else() {
    let mut g = hall();
    g.clone_wizard();
    let clone = species_here(&g, "WIZARD_OF_YENDOR").expect("the double");
    let Some(Disguise::Monster(look)) = g.mon(clone).unwrap().disguise else { panic!("disguised as a monster") };
    let v = g.view();
    let shown = v.monsters.iter().find(|m| m.id == clone).expect("shown");
    assert_eq!(shown.species, g.cat.monster(look).id);
    let pos = g.mon(clone).unwrap().pos;
    g.w.hero.pos = pos.step(Dir::W);
    if !g.lvl().is_empty_floor(g.w.hero.pos) {
        g.w.hero.pos = pos.step(Dir::E);
    }
    let dir = Dir::ALL.into_iter().find(|d| g.w.hero.pos.step(*d) == pos).unwrap();
    g.update_vision();
    let out = submit(&mut g, Command::Fight(dir));
    assert!(said(&out, "is really"), "{:?}", messages(&out));
    assert!(g.mon(clone).unwrap().disguise.is_none());
}

// ----- waiting -----

const TWO_ROOMS: &[&str] = &[
    "-----------",
    "|....|....|",
    "|.@..|....|",
    "|....|....|",
    "-----------",
];

#[test]
fn waiting_monsters_wait_until_they_see_the_hero() {
    let mut g = arena("Valkyrie", TWO_ROOMS);
    calm(&mut g);
    let k = g.cat.monster_id("MEDUSA").unwrap();
    let medusa = g.make_monster(k, at(8, 2), MakeOpts { peaceful: Some(false), asleep: Some(false), no_items: true, ..Default::default() }).unwrap();
    assert!(g.mon(medusa).unwrap().waiting, "M3_WAITFORU");
    let k2 = g.cat.monster_id("VLAD_THE_IMPALER").unwrap();
    let vlad = g.make_monster(k2, at(7, 3), MakeOpts { peaceful: Some(false), asleep: Some(false), no_items: true, no_wait: true, ..Default::default() }).unwrap();
    assert!(!g.mon(vlad).unwrap().waiting, "MM_NOWAIT");
    g.delete_monster(vlad, false);
    for _ in 0..5 {
        g.mon_mut(medusa).unwrap().movement = 12;
        g.monster_turn(medusa);
    }
    assert_eq!(g.mon(medusa).unwrap().pos, at(8, 2), "she stays put");
    assert!(g.mon(medusa).unwrap().waiting);
    g.mon_mut(medusa).unwrap().hp -= 1;
    g.mon_mut(medusa).unwrap().movement = 12;
    g.monster_turn(medusa);
    assert!(!g.mon(medusa).unwrap().waiting, "hurt, she stops waiting");
}

// ----- speech -----

#[test]
fn riders_answer_back() {
    let mut g = hall();
    let spot = g.hero().pos.step(Dir::E);
    monster(&mut g, "FAMINE", spot, false);
    let out = submit(&mut g, Command::Chat(Some(Dir::E)));
    assert!(said(&out, "Famine says: \"Who do you think you are, War?\""), "{:?}", messages(&out));
}

#[test]
fn peaceful_demons_take_a_bribe() {
    let mut g = hall();
    let gold = g.kind_of("GOLD_PIECE");
    let purse = g.make_object(gold, false);
    g.obj_mut(purse).unwrap().quantity = 500;
    g.give_hero(purse);
    let spot = g.hero().pos.step(Dir::E);
    let demon = monster(&mut g, "BAALZEBUB", spot, true);
    let out = submit(&mut g, Command::Chat(Some(Dir::E)));
    assert!(said(&out, "Baalzebub demands"), "{:?}", messages(&out));
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text == "How much will you offer?"), "{:?}", out.state);
    let out = choose(&mut g, Choice::Text("500".into())).unwrap();
    assert!(said(&out, "You give Baalzebub all your gold."), "{:?}", messages(&out));
    assert!(said(&out, "Baalzebub vanishes, laughing about cowardly mortals."), "{:?}", messages(&out));
    assert!(g.mon(demon).is_none());
    assert_eq!(g.hero_gold(), 0);

    let purse = g.make_object(gold, false);
    g.obj_mut(purse).unwrap().quantity = 500;
    g.give_hero(purse);
    let demon = monster(&mut g, "BAALZEBUB", spot, true);
    submit(&mut g, Command::Chat(Some(Dir::E)));
    let out = choose(&mut g, Choice::Text("0".into())).unwrap();
    assert!(said(&out, "You refuse."), "{:?}", messages(&out));
    assert!(said(&out, "Baalzebub gets angry..."));
    assert!(!g.mon(demon).unwrap().peaceful);
}

#[test]
fn angels_and_demons_curse_in_their_own_words() {
    let Some(dat) = default_data_dir() else { return };
    let cfg = NewGame { seed: 5, role: Some("Valkyrie".into()), data_dir: Some(dat), pet: false, ..Default::default() };
    let mut g = Game::new(cfg, Arc::new(Catalog::builtin())).expect("new game").0;
    let spot = g.free_spot_near(g.hero().pos).unwrap();
    let angel = monster(&mut g, "ANGEL", spot, false);
    g.mon_mut(angel).unwrap().minion_align = Some(1);
    g.cuss(angel);
    let line = g.message_log().last().cloned().unwrap();
    assert!(line.starts_with('"') && !line.contains("curses at you"), "{line}");
    g.delete_monster(angel, false);
    let imp = monster(&mut g, "HORNED_DEVIL", spot, false);
    for _ in 0..10 {
        g.cuss(imp);
    }
    assert!(g.message_log().iter().rev().take(10).any(|m| m.starts_with('"')), "demon_cuss lines");
}

// ----- the Riders -----

#[test]
fn a_carried_rider_corpse_rises_on_another_level() {
    let mut g = hall();
    let death = monster(&mut g, "DEATH", at(10, 2), false);
    g.damage_monster(death, 10_000, crate::combat::Killer::Hero);
    let corpse = g.lvl().objects_at(at(10, 2)).iter().copied().find(|o| g.is_kind(*o, "CORPSE")).expect("Death's corpse");
    g.give_hero(corpse);
    let from = g.here();
    let below = LevelKey::new(from.dungeon, from.level + 1);
    g.change_level(below, crate::action::Arrival::Random);
    calm(&mut g);
    assert!(g.level(from).unwrap().timers.iter().all(|t| t.kind != LevelTimerKind::Revive(corpse)), "the timer left with the corpse");
    let timer = g.lvl().timers.iter().find(|t| t.kind == LevelTimerKind::Revive(corpse)).copied().expect("timer here");
    g.w.turn = timer.turn;
    g.run_level_timers();
    assert!(logged(&g, "You feel squirming in your backpack!"));
    assert!(species_here(&g, "DEATH").is_some());
}

#[test]
fn a_rider_corpse_in_a_sack_still_rises() {
    let mut g = hall();
    let famine = monster(&mut g, "FAMINE", at(10, 2), false);
    g.damage_monster(famine, 10_000, crate::combat::Killer::Hero);
    let corpse = g.lvl().objects_at(at(10, 2)).iter().copied().find(|o| g.is_kind(*o, "CORPSE")).expect("Famine's corpse");
    let sack = drop_at(&mut g, "SACK", at(4, 2));
    g.put_in_container(corpse, sack);
    let timer = g.lvl().timers.iter().find(|t| t.kind == LevelTimerKind::Revive(corpse)).copied().expect("timer");
    g.w.turn = timer.turn;
    g.run_level_timers();
    assert!(species_here(&g, "FAMINE").is_some(), "{:?}", g.message_log());
    assert!(logged(&g, "escapes from a bag!"));
}

// ----- rival adventurers -----

#[test]
fn rival_adventurers_sometimes_carry_artifacts() {
    let mut g = hall();
    let k = g.cat.monster_id("SAMURAI").unwrap();
    let mut found = false;
    for _ in 0..40 {
        let Some(id) = g.mk_mplayer(k, at(10, 2), true) else { continue };
        let inv = g.mon(id).unwrap().inventory.clone();
        found |= inv.iter().any(|o| g.obj(*o).is_some_and(|x| x.artifact.is_some()));
        g.delete_monster(id, false);
        if found {
            break;
        }
    }
    assert!(found, "a special samurai's katana can be Snickersnee");
}

// ----- corpses remember -----

#[test]
fn revived_pets_come_back_as_themselves() {
    let mut g = hall();
    let spot = at(10, 2);
    let kitten = monster(&mut g, "KITTEN", spot, true);
    if let Some(m) = g.mon_mut(kitten) {
        m.tame = Some(20);
        m.name = Some("Tom".into());
        m.mlevel = 3;
    }
    g.damage_monster(kitten, 10_000, crate::combat::Killer::Trap);
    let corpse = g.lvl().objects_at(spot).iter().copied().find(|o| g.is_kind(*o, "CORPSE"));
    let Some(corpse) = corpse else { return };
    assert!(g.obj(corpse).unwrap().traits.is_some());
    assert_eq!(g.obj(corpse).unwrap().name.as_deref(), Some("Tom"));
    let back = g.revive(corpse, true).expect("revived");
    let m = g.mon(back).unwrap();
    assert_eq!(m.name.as_deref(), Some("Tom"));
    assert!(m.mlevel >= 3, "kept its level");
    assert_eq!(m.hp, m.hpmax, "healed");

    let spot = at(12, 2);
    g.move_monster(back, spot);
    if let Some(m) = g.mon_mut(back) {
        m.tame = Some(20);
    }
    g.damage_monster(back, 10_000, crate::combat::Killer::Hero);
    let Some(corpse) = g.lvl().objects_at(spot).iter().copied().find(|o| g.is_kind(*o, "CORPSE")) else { return };
    let again = g.revive(corpse, true).expect("revived");
    assert!(!g.mon(again).unwrap().is_tame(), "a pet the hero killed won't trust the hero");
}
