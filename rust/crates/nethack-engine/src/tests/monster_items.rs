//! Monsters with items: generated gear, wielding and wearing, picking up,
//! using wands, potions, and missiles, and casting their spell lists.

use super::*;
use crate::entity::Buc;
use crate::gen::MakeOpts;
use crate::ids::MonsterId;

const HALL: &[&str] = &["-----------", "|.........|", "|.@.......|", "|.........|", "-----------"];

fn hostile(g: &mut Game, species: &str, pos: Pos) -> MonsterId {
    let k = g.cat.monster_id(species).unwrap_or_else(|| panic!("{species}"));
    let id = g.make_monster(k, pos, MakeOpts { peaceful: Some(false), asleep: Some(false), no_items: true, group: false, no_wait: true }).unwrap();
    g.update_vision();
    id
}

fn hand(g: &mut Game, id: MonsterId, kind: &str, spe: i32) -> ObjectId {
    let k = g.kind_of(kind);
    let o = g.make_object(k, false);
    if let Some(x) = g.obj_mut(o) {
        x.spe = spe;
        x.buc = Buc::Uncursed;
    }
    g.give_monster(o, id);
    o
}

/// Rest until a message containing `text` appears, healing the hero.
fn wait_for(g: &mut Game, text: &str, turns: usize) -> bool {
    for _ in 0..turns {
        let out = submit(g, Command::Rest);
        g.w.hero.hp = g.w.hero.hpmax;
        if said(&out, text) {
            return true;
        }
        if g.is_over() {
            return false;
        }
    }
    false
}

#[test]
fn soldiers_are_made_armed_and_armored() {
    let mut g = arena("Valkyrie", HALL);
    let k = g.cat.monster_id("SOLDIER").unwrap();
    let mut worn = 0;
    let mut armed = 0;
    for i in 0..8 {
        let id = g.make_monster(k, at(1 + i, 1), MakeOpts { peaceful: Some(false), asleep: Some(true), no_items: false, group: false, no_wait: true }).unwrap();
        let m = g.mon(id).unwrap().clone();
        worn += !m.worn.is_empty() as i32;
        armed += m.inventory.iter().any(|o| g.object_is_class(*o, nethack_content::ObjectClass::Weapon)) as i32;
        assert!(m.wielded.is_none(), "monsters wield when they first fight, not at creation");
        assert!(g.monster_ac(id) < g.cat.monster(k).ac, "soldier armor counts");
    }
    assert_eq!(worn, 8);
    assert!(armed >= 6, "{armed} of 8 soldiers armed");
}

#[test]
fn monsters_wield_before_fighting() {
    let mut g = arena("Valkyrie", HALL);
    let hero = g.w.hero.pos;
    let orc = hostile(&mut g, "HILL_ORC", hero.offset(2, 0));
    hand(&mut g, orc, "SCIMITAR", 0);
    assert!(wait_for(&mut g, "wields", 5), "the orc should arm itself");
    assert!(g.mon(orc).unwrap().wielded.is_some());
}

#[test]
fn hurt_monsters_drink_healing() {
    let mut g = arena("Valkyrie", HALL);
    let hero = g.w.hero.pos;
    let gnome = hostile(&mut g, "GNOME_LEADER", hero.offset(3, 0));
    hand(&mut g, gnome, "POT_EXTRA_HEALING", 0);
    if let Some(m) = g.mon_mut(gnome) {
        m.hpmax = 30;
        m.hp = 2;
    }
    assert!(wait_for(&mut g, "drinks", 10));
    assert!(g.mon(gnome).unwrap().hp > 2);
}

#[test]
fn monsters_zap_striking_and_learn_their_wands() {
    let mut g = arena("Valkyrie", HALL);
    let hero = g.w.hero.pos;
    let kobold = hostile(&mut g, "LARGE_KOBOLD", hero.offset(4, 0));
    hand(&mut g, kobold, "WAN_STRIKING", 8);
    assert!(wait_for(&mut g, "zaps", 4));
    assert!(g.mon(kobold).is_none_or(|m| m.wand_exp));
}

#[test]
fn the_first_attack_wand_shot_misses() {
    let mut g = arena("Valkyrie", HALL);
    let hero = g.w.hero.pos;
    let gnome = hostile(&mut g, "GNOME_LEADER", hero.offset(4, 0));
    hand(&mut g, gnome, "WAN_FIRE", 8);
    let mut whizzed = false;
    for _ in 0..4 {
        let out = submit(&mut g, Command::Rest);
        if said(&out, "zaps") {
            whizzed = said(&out, "whizzes by you") || said(&out, "bounces");
            break;
        }
    }
    assert!(whizzed, "a monster's first ray always misses");
    assert!(g.mon(gnome).is_none_or(|m| m.wand_exp), "the bounce may have killed it");
}

#[test]
fn monsters_throw_daggers() {
    let mut g = arena("Valkyrie", HALL);
    let hero = g.w.hero.pos;
    let orc = hostile(&mut g, "HILL_ORC", hero.offset(4, 0));
    let d = hand(&mut g, orc, "DAGGER", 0);
    g.obj_mut(d).unwrap().quantity = 4;
    assert!(wait_for(&mut g, "throws", 6));
}

#[test]
fn monsters_pick_up_what_they_like() {
    let mut g = arena("Valkyrie", HALL);
    let hero = g.w.hero.pos;
    let spot = hero.offset(6, 0);
    let orc = hostile(&mut g, "HILL_ORC", spot.offset(1, 0));
    let k = g.kind_of("LONG_SWORD");
    let sword = g.make_object(k, false);
    g.place_here(sword, spot);
    if let Some(m) = g.mon_mut(orc) {
        m.flee = 20;
        m.hero_seen_at = None;
    }
    for _ in 0..10 {
        submit(&mut g, Command::Rest);
        if g.obj(sword).is_some_and(|o| o.loc == crate::entity::ObjLoc::Monster(orc)) {
            return;
        }
    }
    panic!("the orc never picked up the long sword");
}

#[test]
fn spellcasters_use_their_list() {
    let mut g = arena("Valkyrie", HALL);
    let hero = g.w.hero.pos;
    let shaman = hostile(&mut g, "KOBOLD_SHAMAN", hero.offset(1, 0));
    if let Some(m) = g.mon_mut(shaman) {
        m.mlevel = 6;
    }
    assert!(wait_for(&mut g, "casts a spell", 30));
}

#[test]
fn life_saving_works_for_monsters() {
    let mut g = arena("Valkyrie", HALL);
    let hero = g.w.hero.pos;
    let orc = hostile(&mut g, "HILL_ORC", hero.offset(1, 0));
    let amulet = hand(&mut g, orc, "AMULET_OF_LIFE_SAVING", 0);
    g.mon_mut(orc).unwrap().worn.push(amulet);
    g.damage_monster(orc, 1000, crate::combat::Killer::Hero);
    assert!(g.mon(orc).is_some(), "the amulet saved it");
    assert!(g.obj(amulet).is_none(), "and crumbled");
    assert!(g.events.iter().any(|e| matches!(e, crate::event::GameEvent::Message(m) if m.contains("medallion begins to glow"))));
}
