//! Tins (varieties, opening, the tinning kit) and engraving (styluses,
//! occupations, erosion).

use super::*;
use crate::command::{PromptKind, TurnState};
use crate::entity::Buc;
use crate::world::EngraveKind;

const ROOM: &[&str] = &["-------", "|.....|", "|..@..|", "|.....|", "-------"];

fn give(g: &mut Game, kind: &str, buc: Buc, spe: i32) -> ObjectId {
    let k = g.kind_of(kind);
    let o = g.make_object(k, false);
    if let Some(x) = g.obj_mut(o) {
        x.buc = buc;
        x.spe = spe;
    }
    g.give_hero(o)
}

fn letter(g: &Game, id: ObjectId) -> char {
    g.obj(id).and_then(|o| o.inv_letter).expect("inventory letter")
}

fn newt_tin(g: &mut Game, spe: i32) -> ObjectId {
    let tin = give(g, "TIN", Buc::Uncursed, spe);
    let newt = g.cat.monster_id("NEWT");
    g.obj_mut(tin).unwrap().corpse_of = newt;
    tin
}

// ----- tins -----

#[test]
fn generated_tins_hold_spinach_or_some_species() {
    let (mut g, _) = new_game(5, "Valkyrie", false);
    let k = g.kind_of("TIN");
    let (mut spinach, mut meat) = (0, 0);
    for _ in 0..300 {
        let o = g.make_object(k, true);
        let t = g.obj(o).unwrap().clone();
        if t.spe == 1 {
            assert!(t.corpse_of.is_none());
            spinach += 1;
        } else if t.corpse_of.is_some() {
            assert!(t.spe < 0, "a variety is chosen");
            meat += 1;
        }
    }
    assert!(spinach > 20 && meat > 200, "spinach {spinach}, meat {meat}");
}

#[test]
fn bare_hands_take_a_while_then_ask_to_eat() {
    let mut g = arena("Valkyrie", ROOM);
    g.w.hero.equipment.weapon = None;
    let tin = newt_tin(&mut g, -6);
    let turn = g.w.turn;
    let out = submit(&mut g, Command::Eat(Some(tin)));
    assert!(said(&out, "It is not so easy to open this tin."));
    assert!(said(&out, "You succeed in opening the tin."), "{:?}", messages(&out));
    assert!(said(&out, "It smells like newts."));
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text == "Eat it?"));
    assert!(g.w.turn >= turn + 10, "opening by hand takes ten or more turns");
    let before = g.w.hero.nutrition;
    let out = choose(&mut g, Choice::Yes).unwrap();
    assert!(said(&out, "You consume boiled newt."), "{:?}", messages(&out));
    assert!(g.obj(tin).is_none());
    assert!(g.w.hero.nutrition > before + 30);
}

#[test]
fn a_tin_opener_works_fast_and_tins_can_be_discarded() {
    let mut g = arena("Valkyrie", ROOM);
    let opener = give(&mut g, "TIN_OPENER", Buc::Blessed, 0);
    g.w.hero.equipment.weapon = Some(opener);
    let tin = newt_tin(&mut g, -6);
    let out = submit(&mut g, Command::Eat(Some(tin)));
    assert!(said(&out, "You easily open the tin."), "{:?}", messages(&out));
    let out = choose(&mut g, Choice::No).unwrap();
    assert!(said(&out, "You discard the open tin."));
    assert!(g.obj(tin).is_none());
}

#[test]
fn spinach_makes_you_strong() {
    let mut g = arena("Valkyrie", ROOM);
    *g.w.hero.attr_mut(nethack_content::Attribute::Str) = 12;
    let tin = give(&mut g, "TIN", Buc::Blessed, 1);
    let mut out = submit(&mut g, Command::Eat(Some(tin)));
    if !matches!(out.state, TurnState::NeedChoice(_)) {
        panic!("{:?}", messages(&out));
    }
    assert!(said(&out, "It contains spinach."));
    out = choose(&mut g, Choice::Yes).unwrap();
    assert!(said(&out, "This makes you feel like Popeye!"));
    assert!(g.w.hero.attr(nethack_content::Attribute::Str) > 12);
}

#[test]
fn the_tinning_kit_makes_homemade_tins() {
    let mut g = arena("Valkyrie", ROOM);
    let kit = give(&mut g, "TINNING_KIT", Buc::Uncursed, 3);
    let k = g.kind_of("CORPSE");
    let corpse = g.make_object(k, false);
    g.obj_mut(corpse).unwrap().corpse_of = g.cat.monster_id("NEWT");
    let here = g.w.hero.pos;
    g.place_here(corpse, here);
    let out = submit(&mut g, Command::Apply { item: Some(kit), aim: None, target: None });
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if matches!(p.kind, PromptKind::Item { .. })));
    choose(&mut g, Choice::Item(corpse)).unwrap();
    assert!(g.obj(corpse).is_none());
    assert_eq!(g.obj(kit).unwrap().spe, 2);
    let tin = g.w.hero.inventory.iter().copied().find(|o| g.is_kind(*o, "TIN")).expect("a tin");
    assert_eq!(g.doname(tin).trim_start_matches(|c: char| c.is_ascii_alphabetic() && c != 'h').trim(), "homemade tin of newt meat");
}

// ----- engraving -----

#[test]
fn burned_engravings_resist_smudging() {
    let mut g = arena("Valkyrie", ROOM);
    let wand = give(&mut g, "WAN_FIRE", Buc::Uncursed, 4);
    let l = letter(&g, wand);
    let out = submit(&mut g, Command::Engrave { with: Some(l), text: Some("Elbereth".into()) });
    assert!(said(&out, "is a wand of fire!"), "{:?}", messages(&out));
    assert!(said(&out, "Flames fly from the wand."));
    let e = g.lvl().engraving_at(g.w.hero.pos).cloned().expect("engraved");
    assert_eq!((e.text.as_str(), e.kind), ("Elbereth", EngraveKind::Burn));
    assert_eq!(g.obj(wand).unwrap().spe, 3);
    for _ in 0..20 {
        g.wipe_engraving_here(5);
    }
    assert!(g.hero_on_elbereth(), "fire-burned text does not smudge");
}

#[test]
fn dust_smudges() {
    let mut g = arena("Valkyrie", ROOM);
    submit(&mut g, Command::Engrave { with: Some('-'), text: Some("Elbereth".into()) });
    let here = g.w.hero.pos;
    // Dust garbles a letter in 25; settle the text so the rubbing is what's tested.
    let e = g.lvl_mut().engravings.iter_mut().find(|e| e.pos == here).expect("engraved");
    e.text = "Elbereth".into();
    assert!(g.hero_on_elbereth());
    g.wipe_engraving_here(5);
    assert!(!g.hero_on_elbereth(), "five rubbed-out letters");
}

#[test]
fn blades_carve_slowly_and_dull() {
    let mut g = arena("Valkyrie", ROOM);
    let dagger = give(&mut g, "DAGGER", Buc::Uncursed, 2);
    let l = letter(&g, dagger);
    let turn = g.w.turn;
    let out = submit(&mut g, Command::Engrave { with: Some(l), text: Some("Elb".into()) });
    assert!(said(&out, "You engrave in the floor with"), "{:?}", messages(&out));
    assert!(said(&out, "gets dull."));
    assert!(said(&out, "You finish engraving."), "{:?}", messages(&out));
    assert!(g.w.turn >= turn + 2, "one letter a turn");
    let e = g.lvl().engraving_at(g.w.hero.pos).cloned().expect("engraved");
    assert_eq!((e.text.as_str(), e.kind), ("Elb", EngraveKind::Engrave));
    assert_eq!(g.obj(dagger).unwrap().spe, 1, "a point on the first letter; the last is free");
}

#[test]
fn adding_to_an_engraving() {
    let mut g = arena("Valkyrie", ROOM);
    submit(&mut g, Command::Engrave { with: Some('-'), text: Some("Elb".into()) });
    let out = submit(&mut g, Command::Engrave { with: Some('-'), text: None });
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text == "Do you want to add to the current engraving?"));
    let out = choose(&mut g, Choice::Yes).unwrap();
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text == "What do you want to add to the writing in the dust here?"), "{:?}", out.state);
    choose(&mut g, Choice::Text("ereth".into())).unwrap();
    let text = g.lvl().engraving_at(g.w.hero.pos).map(|e| e.text.clone()).unwrap_or_default();
    assert_eq!(text.len(), 8, "{text}");
}

#[test]
fn attacking_from_elbereth_is_hypocritical() {
    let mut g = arena("Valkyrie", ROOM);
    let wand = give(&mut g, "WAN_FIRE", Buc::Uncursed, 4);
    let l = letter(&g, wand);
    submit(&mut g, Command::Engrave { with: Some(l), text: Some("Elbereth".into()) });
    let east = g.w.hero.pos.step(crate::geom::Dir::E);
    let k = g.cat.monster_id("JACKAL").unwrap();
    let opts = crate::gen::MakeOpts { peaceful: Some(false), asleep: Some(false), no_items: true, group: false, no_wait: true };
    g.make_monster(k, east, opts).unwrap();
    g.w.hero.alignment_record = 10;
    let record = g.w.hero.alignment_record;
    let out = submit(&mut g, Command::Fight(crate::geom::Dir::E));
    assert!(said(&out, "You feel like a hypocrite."), "{:?}", messages(&out));
    assert!(!g.hero_on_elbereth(), "even burned Elbereth fades");
    assert!(g.w.hero.alignment_record < record);
}
