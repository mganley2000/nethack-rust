//! Inventory actions, monsters on the move, and the three melee paths.

use super::*;
use crate::command::{PromptKind, TurnState};
use crate::event::Actor;
use crate::geom::Dir;
use crate::gen::MakeOpts;
use crate::ids::MonsterId;

const ROOM: &[&str] = &[
    "-----------",
    "|.........|",
    "|.........|",
    "|...@.....|",
    "|.........|",
    "-----------",
];

fn drop_object(g: &mut Game, id: &str, pos: Pos) -> ObjectId {
    let k = g.kind_of(id);
    let o = g.make_object(k, false);
    g.place_here(o, pos);
    o
}

fn hostile(g: &mut Game, species: &str, pos: Pos) -> MonsterId {
    let k = g.cat.monster_id(species).unwrap();
    let id = g.make_monster(k, pos, MakeOpts { peaceful: Some(false), asleep: Some(false), no_items: true, group: false, no_wait: true }).unwrap();
    g.update_vision();
    id
}

#[test]
fn pick_up_a_lone_object() {
    let mut g = arena("Valkyrie", ROOM);
    let here = g.hero().pos;
    let dagger = drop_object(&mut g, "DAGGER", here);
    let out = submit(&mut g, Command::PickUp(None));
    assert!(messages(&out).iter().any(|m| m.ends_with(" - a dagger.")), "{:?}", messages(&out));
    assert!(g.carried(dagger) || g.hero().inventory.iter().any(|o| g.is_kind(*o, "DAGGER")));
    assert!(g.lvl().objects_at(here).is_empty());
    let out = submit(&mut g, Command::PickUp(None));
    assert!(said(&out, "There is nothing here to pick up."));
}

#[test]
fn pick_up_from_a_menu() {
    let mut g = arena("Valkyrie", ROOM);
    let here = g.hero().pos;
    let apple = drop_object(&mut g, "APPLE", here);
    let rock = drop_object(&mut g, "ROCK", here);
    let out = submit(&mut g, Command::PickUp(None));
    let TurnState::NeedChoice(p) = &out.state else { panic!("expected a menu") };
    assert!(matches!(&p.kind, PromptKind::Menu { multiple: true, options } if options.len() == 2));
    choose(&mut g, Choice::Items(vec![apple])).unwrap();
    assert!(g.carried(apple));
    assert_eq!(g.lvl().objects_at(here), &[rock]);
}

#[test]
fn walking_onto_objects_describes_them() {
    let mut g = arena("Valkyrie", ROOM);
    let east = g.hero().pos.step(Dir::E);
    drop_object(&mut g, "DAGGER", east);
    let out = submit(&mut g, Command::Move(Dir::E));
    assert!(said(&out, "You see here a dagger."), "{:?}", messages(&out));
}

#[test]
fn drop_asks_then_drops() {
    let mut g = arena("Valkyrie", ROOM);
    let out = submit(&mut g, Command::Drop(None));
    let TurnState::NeedChoice(p) = &out.state else { panic!("expected an item prompt") };
    let PromptKind::Item { options } = &p.kind else { panic!("expected item options") };
    let shield = g.w.hero.equipment.shield.expect("valkyries start with a shield");
    assert!(options.iter().any(|o| o.id == shield));
    let out = choose(&mut g, Choice::Item(shield)).unwrap();
    assert!(said(&out, "You cannot drop something you are wearing."));
    let weapon = g.w.hero.equipment.weapon.unwrap();
    submit(&mut g, Command::Drop(Some(weapon)));
    assert_eq!(g.lvl().objects_at(g.hero().pos), &[weapon]);
    assert_eq!(g.w.hero.equipment.weapon, None);
}

#[test]
fn wield_and_change_armor() {
    let mut g = arena("Valkyrie", ROOM);
    let here = g.hero().pos;
    drop_object(&mut g, "DAGGER", here);
    submit(&mut g, Command::PickUp(None));
    let dagger = *g.hero().inventory.iter().find(|o| g.is_kind(**o, "DAGGER")).unwrap();
    let out = submit(&mut g, Command::Wield(Some(dagger)));
    assert!(messages(&out).iter().any(|m| m.contains("dagger (weapon in hand)")), "{:?}", messages(&out));
    assert_eq!(g.w.hero.equipment.weapon, Some(dagger));
    let out = submit(&mut g, Command::Wield(Some(dagger)));
    assert!(said(&out, "You are already wielding that!"));

    let shield = g.w.hero.equipment.shield.unwrap();
    let ac = g.hero_ac();
    let out = submit(&mut g, Command::TakeOff(Some(shield)));
    assert!(said(&out, "You were wearing an uncursed +3 small shield."), "{:?}", messages(&out));
    assert!(g.hero_ac() > ac);
    let out = submit(&mut g, Command::Wear(Some(shield)));
    assert!(said(&out, "You are now wearing a small shield."));
    assert_eq!(g.hero_ac(), ac);
}

#[test]
fn hero_kills_a_monster_and_gains_experience() {
    let mut g = arena("Valkyrie", ROOM);
    let east = g.hero().pos.step(Dir::E);
    let newt = hostile(&mut g, "NEWT", east);
    let mut killed = false;
    for _ in 0..40 {
        let out = submit(&mut g, Command::Fight(Dir::E));
        if said(&out, "You kill the newt!") {
            assert!(out.events.iter().any(|e| matches!(e, GameEvent::Killed { victim: Actor::Monster(m), .. } if *m == newt)));
            killed = true;
            break;
        }
    }
    assert!(killed);
    assert!(g.mon(newt).is_none());
    assert!(g.hero().exp > 0);
}

#[test]
fn hostile_monsters_approach_and_bite() {
    let mut g = arena("Valkyrie", ROOM);
    let far = at(8, 1);
    let jackal = hostile(&mut g, "JACKAL", far);
    let start = g.mon(jackal).unwrap().pos.dist(g.hero().pos);
    let mut attacked = false;
    for _ in 0..30 {
        let out = submit(&mut g, Command::Rest);
        if out.events.iter().any(|e| matches!(e, GameEvent::Attack { attacker: Actor::Monster(m), defender: Actor::Hero, .. } if *m == jackal)) {
            attacked = true;
            assert!(said(&out, "The jackal bites!") || said(&out, "The jackal misses!") || said(&out, "The jackal just misses!"), "{:?}", messages(&out));
            break;
        }
    }
    assert!(start > 1);
    assert!(attacked, "the jackal reached the hero and attacked");
}

#[test]
fn monsters_can_kill_the_hero() {
    let mut g = arena("Valkyrie", ROOM);
    g.w.hero.hp = 1;
    let east = g.hero().pos.step(Dir::E);
    hostile(&mut g, "JACKAL", east);
    for _ in 0..200 {
        let Ok(out) = g.submit(Command::Rest) else { break };
        if let TurnState::GameOver(end) = &out.state {
            assert_eq!(end.cause, "killed by a jackal");
            assert!(said(&out, "You die..."));
            return;
        }
    }
    panic!("the jackal never landed a bite");
}

#[test]
fn pets_fight_hostiles() {
    let mut g = arena("Valkyrie", ROOM);
    let dog_kind = g.cat.monster_id("LITTLE_DOG").unwrap();
    let dog = g.make_monster(dog_kind, at(7, 2), MakeOpts::quiet()).unwrap();
    g.mon_mut(dog).unwrap().tame = Some(10);
    let newt = hostile(&mut g, "NEWT", at(8, 2));
    g.mon_mut(newt).unwrap().asleep = true;
    for _ in 0..100 {
        submit(&mut g, Command::Rest);
        if g.mon(newt).is_none() {
            assert_eq!(g.hero().exp, 0, "the pet's kill gives the hero nothing");
            return;
        }
        if g.mon(dog).is_none() {
            break;
        }
    }
    panic!("the dog never killed the newt");
}

#[test]
fn experience_levels_raise_hit_points() {
    let mut g = arena("Valkyrie", ROOM);
    let hpmax = g.hero().hpmax;
    g.gain_experience(20);
    assert_eq!(g.hero().xlevel, 2);
    assert!(g.hero().hpmax > hpmax);
    assert!(g.message_log().iter().any(|m| m == "Welcome to experience level 2."));
}
