//! Explosions, poisoned weapons, undead turning, and monsters keeping
//! their distance.

use nethack_content::Attribute;

use super::*;
use crate::command::PromptKind;
use crate::entity::Buc;
use crate::event::Blast;
use crate::gen::MakeOpts;
use crate::geom::{Aim, Dir};
use crate::hero::KnownSpell;
use crate::ids::MonsterId;
use crate::command::TurnState;
use crate::monmove::Approach;

fn state_is_prompt(out: &TurnOutcome, ok: impl Fn(&PromptKind) -> bool) -> bool {
    matches!(&out.state, TurnState::NeedChoice(p) if ok(&p.kind))
}

const HALL: &[&str] = &[
    "-----------------",
    "|...............|",
    "|.@.............|",
    "|...............|",
    "-----------------",
];

fn hostile(g: &mut Game, species: &str, pos: Pos) -> MonsterId {
    let k = g.cat.monster_id(species).unwrap_or_else(|| panic!("{species}"));
    let id = g.make_monster(k, pos, MakeOpts { peaceful: Some(false), asleep: Some(false), no_items: true, group: false, no_wait: true }).unwrap();
    g.update_vision();
    id
}

fn item(g: &mut Game, kind: &str) -> ObjectId {
    let k = g.kind_of(kind);
    let o = g.make_object(k, false);
    if let Some(x) = g.obj_mut(o) {
        x.buc = Buc::Uncursed;
    }
    o
}

fn carry(g: &mut Game, kind: &str) -> ObjectId {
    let o = item(g, kind);
    g.give_hero(o)
}

fn corpse(g: &mut Game, species: &str) -> ObjectId {
    let o = item(g, "CORPSE");
    let k = g.cat.monster_id(species).unwrap();
    g.obj_mut(o).unwrap().corpse_of = Some(k);
    o
}

/// A hero who knows `book` at `skill` with energy to spare.
fn caster(book: &str, skill: u8) -> Game {
    let mut g = arena("Wizard", HALL);
    let k = g.kind_of(book);
    g.w.hero.spells = vec![KnownSpell { book: k, retention: 20000 }];
    g.w.hero.skills.table.insert("P_ATTACK_SPELL".into(), crate::skills::Skill { level: skill, max: 4, advance: 0 });
    g.w.hero.xlevel = 14;
    *g.w.hero.attr_mut(Attribute::Int) = 18;
    g
}

/// Cast spell 0 until it doesn't fail; returns the outcome.
fn cast(g: &mut Game) -> TurnOutcome {
    for _ in 0..40 {
        g.w.hero.pw = 200;
        let out = submit(g, Command::Cast { spell: Some(0), aim: None });
        if !said(&out, "fail to cast") {
            return out;
        }
    }
    panic!("the spell kept failing");
}

#[test]
fn skilled_fireballs_are_aimed_and_explode() {
    let mut g = caster("SPE_FIREBALL", crate::skills::SKILLED);
    let hero = g.w.hero.pos;
    let target = hero.offset(5, 0);
    let troll = hostile(&mut g, "TROLL", target);
    g.mon_mut(troll).unwrap().hp = 500;
    let out = cast(&mut g);
    assert!(state_is_prompt(&out, |k| matches!(k, PromptKind::Position { .. })), "{:?}", out.state);
    let out = choose(&mut g, Choice::Pos(target)).unwrap();
    let blasts = out.events.iter().filter(|e| matches!(e, GameEvent::Explosion { blast: Blast::Fire, .. })).count();
    assert!((2..=9).contains(&blasts), "{blasts} explosions");
    assert!(said(&out, "is caught in the fireball"));
    assert!(g.mon(troll).is_none_or(|m| m.hp < 500));
}

#[test]
fn basic_fireballs_are_still_rays() {
    let mut g = caster("SPE_FIREBALL", crate::skills::BASIC);
    let out = cast(&mut g);
    assert!(state_is_prompt(&out, |k| matches!(k, PromptKind::Direction { .. })));
}

#[test]
fn aimed_spells_have_a_range() {
    let mut g = caster("SPE_CONE_OF_COLD", crate::skills::EXPERT);
    let hero = g.w.hero.pos;
    cast(&mut g);
    let out = choose(&mut g, Choice::Pos(hero.offset(12, 0))).unwrap();
    assert!(said(&out, "dissipates over the distance"));
    assert!(!out.events.iter().any(|e| matches!(e, GameEvent::Explosion { .. })));
}

#[test]
fn gas_spores_explode_when_killed() {
    let mut g = arena("Valkyrie", HALL);
    let hero = g.w.hero.pos;
    let spore = hostile(&mut g, "GAS_SPORE", hero.offset(1, 0));
    let jackal = hostile(&mut g, "JACKAL", hero.offset(2, 0));
    g.w.hero.hp = 200;
    g.w.hero.hpmax = 200;
    g.damage_monster(spore, 100, crate::combat::Killer::Hero);
    let said_all = |t: &str| g.events.iter().any(|e| matches!(e, GameEvent::Message(m) if m.contains(t)));
    assert!(said_all("You are caught in the gas spore's explosion!"));
    assert!(g.events.iter().any(|e| matches!(e, GameEvent::Explosion { blast: Blast::Physical, .. })));
    assert!(g.w.hero.hp < 200);
    assert!(g.mon(jackal).is_none(), "the blast killed the jackal next to it");
    let here = g.lvl().objects_at(hero.offset(1, 0)).iter().any(|o| g.is_kind(*o, "CORPSE"));
    assert!(!here, "gas spores leave no corpse");
}

#[test]
fn spheres_explode_at_the_hero() {
    let mut g = arena("Valkyrie", HALL);
    let hero = g.w.hero.pos;
    let sphere = hostile(&mut g, "FLAMING_SPHERE", hero.offset(1, 0));
    g.w.hero.hp = 200;
    g.w.hero.hpmax = 200;
    let mut exploded = false;
    for _ in 0..10 {
        let out = submit(&mut g, Command::Rest);
        if said(&out, "explodes!") {
            exploded = true;
            assert!(said(&out, "caught in the flaming sphere's explosion"));
            break;
        }
    }
    assert!(exploded);
    assert!(g.mon(sphere).is_none());
}

#[test]
fn poisoned_weapons_are_named_and_kept_apart() {
    let mut g = arena("Valkyrie", HALL);
    let a = carry(&mut g, "DART");
    assert_eq!(g.xname(a), "dart");
    let b = item(&mut g, "DART");
    g.obj_mut(b).unwrap().poisoned = true;
    assert_eq!(g.xname(b), "poisoned dart");
    assert!(!g.mergeable(a, b));
    let k = g.kind_of("LONG_SWORD");
    let sword = g.make_object(k, false);
    g.obj_mut(sword).unwrap().poisoned = true;
    assert_eq!(g.xname(sword), "long sword", "only missiles and ammunition take poison");
}

#[test]
fn orcs_carry_poisoned_arrows() {
    let mut g = arena("Valkyrie", HALL);
    let hero = g.w.hero.pos;
    let orc = hostile(&mut g, "HILL_ORC", hero.offset(3, 0));
    g.m_initthrow(orc, "ORCISH_ARROW", 12);
    let arrows = g.mon(orc).unwrap().inventory[0];
    assert!(g.obj(arrows).unwrap().poisoned);
}

#[test]
fn wishes_can_ask_for_poison() {
    let mut g = arena("Valkyrie", HALL);
    g.grant_wish("3 poisoned darts");
    let darts = g.w.hero.inventory.iter().copied().find(|o| g.is_kind(*o, "DART")).unwrap();
    assert!(g.obj(darts).unwrap().poisoned);
}

#[test]
fn lawful_heroes_feel_like_cowards_using_poison() {
    let mut g = arena("Knight", HALL);
    let hero = g.w.hero.pos;
    let target = hero.offset(2, 0);
    let ogre = hostile(&mut g, "OGRE", target);
    g.mon_mut(ogre).unwrap().hp = 500;
    g.mon_mut(ogre).unwrap().frozen = 1000;
    let darts = carry(&mut g, "DART");
    g.obj_mut(darts).unwrap().quantity = 30;
    g.obj_mut(darts).unwrap().poisoned = true;
    let record = g.w.hero.alignment_record;
    for _ in 0..30 {
        let Some(d) = g.w.hero.inventory.iter().copied().find(|o| g.is_kind(*o, "DART")) else { break };
        let out = submit(&mut g, Command::Throw { item: Some(d), dir: Some(Dir::E) });
        if said(&out, "poisoned dart hits") {
            assert!(said(&out, "You feel like an evil coward for using a poisoned weapon."));
            // A deadly dose kills a hostile, which earns the point back.
            let killed = said(&out, "The poison was deadly...");
            assert_eq!(g.w.hero.alignment_record, record - 1 + killed as i32, "{:?}", messages(&out));
            return;
        }
    }
    panic!("no dart hit the ogre");
}

#[test]
fn poison_takes_strength_or_hit_points() {
    let mut g = arena("Valkyrie", HALL);
    let str_before = g.w.hero.attr(Attribute::Str);
    g.poisoned("dart", Attribute::Str, "little dart", 0, true);
    assert!(g.events.iter().any(|e| matches!(e, GameEvent::Message(m) if m == "The dart was poisoned!")));
    assert_eq!(g.w.hero.attr(Attribute::Str), str_before - 1);
    assert!(g.events.iter().any(|e| matches!(e, GameEvent::Message(m) if m == "You feel weaker!")));

    g.w.hero.props.intrinsic.insert(nethack_content::Property::PoisonRes);
    g.events.clear();
    g.poisoned("poisoned arrow", Attribute::Str, "arrow", 10, true);
    assert!(g.events.iter().any(|e| matches!(e, GameEvent::Message(m) if m == "The poison doesn't seem to affect you.")));
    assert!(!g.events.iter().any(|e| matches!(e, GameEvent::Message(m) if m.contains("was poisoned"))));
}

#[test]
fn deadly_poison_names_its_source() {
    for seed in 0..200 {
        let mut g = arena("Valkyrie", HALL);
        g.w.rng = crate::rng::Rng::new(seed);
        g.w.hero.hp = 1;
        g.poisoned("dart", Attribute::Con, "little dart", 10, true);
        if let Some(end) = g.ending() {
            assert_eq!(end.cause, "poisoned by a little dart");
            return;
        }
    }
    panic!("the poison never killed");
}

#[test]
fn monsters_throw_poisoned_darts() {
    let mut g = arena("Valkyrie", HALL);
    let hero = g.w.hero.pos;
    let kobold = hostile(&mut g, "LARGE_KOBOLD", hero.offset(4, 0));
    let k = g.kind_of("DART");
    let d = g.make_object(k, false);
    if let Some(x) = g.obj_mut(d) {
        x.quantity = 10;
        x.poisoned = true;
    }
    g.give_monster(d, kobold);
    for _ in 0..8 {
        let out = submit(&mut g, Command::Rest);
        g.w.hero.hp = g.w.hero.hpmax;
        if said(&out, "throws") {
            assert!(said(&out, "poisoned dart"));
            return;
        }
    }
    panic!("the kobold never threw its darts");
}

#[test]
fn undead_turning_revives_corpses_in_its_path() {
    let mut g = arena("Valkyrie", HALL);
    let hero = g.w.hero.pos;
    let c = corpse(&mut g, "JACKAL");
    g.place_here(c, hero.offset(3, 0));
    let wand = carry(&mut g, "WAN_UNDEAD_TURNING");
    g.obj_mut(wand).unwrap().spe = 5;
    let out = submit(&mut g, Command::Zap { item: Some(wand), aim: Some(Aim::Dir(Dir::E)), text: None });
    assert!(said(&out, "glows iridescently"));
    assert!(said(&out, "is resurrected!"));
    assert!(g.obj(c).is_none());
    let jackal = g.cat.monster_id("JACKAL").unwrap();
    assert!(g.monsters_here().iter().any(|m| g.mon(*m).is_some_and(|mm| mm.kind == jackal)));
}

#[test]
fn zapping_yourself_revives_what_you_carry() {
    let mut g = arena("Valkyrie", HALL);
    let c = corpse(&mut g, "NEWT");
    g.give_hero(c);
    let wand = carry(&mut g, "WAN_UNDEAD_TURNING");
    g.obj_mut(wand).unwrap().spe = 5;
    let out = submit(&mut g, Command::Zap { item: Some(wand), aim: Some(Aim::Myself), text: None });
    assert!(said(&out, "It suddenly comes alive!"), "{:?}", messages(&out));
    assert!(said(&out, "You shudder in dread."));
    assert!(!g.w.hero.inventory.iter().any(|o| g.is_kind(*o, "CORPSE")));
}

#[test]
fn monsters_zap_undead_turning_at_corpse_carriers() {
    let mut g = arena("Valkyrie", HALL);
    let hero = g.w.hero.pos;
    let c = corpse(&mut g, "LICHEN");
    g.give_hero(c);
    let kobold = hostile(&mut g, "LARGE_KOBOLD", hero.offset(4, 0));
    let wand = item(&mut g, "WAN_UNDEAD_TURNING");
    g.obj_mut(wand).unwrap().spe = 5;
    g.give_monster(wand, kobold);
    for _ in 0..6 {
        let out = submit(&mut g, Command::Rest);
        g.w.hero.hp = g.w.hero.hpmax;
        if said(&out, "zaps") {
            assert!(said(&out, "suddenly comes alive!"), "{:?}", messages(&out));
            assert!(g.obj(c).is_none());
            return;
        }
    }
    panic!("the kobold never zapped");
}

#[test]
fn hostiles_with_ranged_attacks_hold_back() {
    let mut g = arena("Valkyrie", HALL);
    let hero = g.w.hero.pos;
    let archer = hostile(&mut g, "HILL_ORC", hero.offset(3, 0));
    let bow = item(&mut g, "ORCISH_BOW");
    g.give_monster(bow, archer);
    g.mon_mut(archer).unwrap().wielded = Some(bow);
    let arrows = item(&mut g, "ORCISH_ARROW");
    g.obj_mut(arrows).unwrap().quantity = 10;
    g.give_monster(arrows, archer);
    assert_eq!(g.balks_at_approaching(archer, hero), Some(Approach::Away));

    let thrower = hostile(&mut g, "HILL_ORC", hero.offset(0, 1));
    let aklys = item(&mut g, "AKLYS");
    g.give_monster(aklys, thrower);
    g.mon_mut(thrower).unwrap().wielded = Some(aklys);
    assert_eq!(g.balks_at_approaching(thrower, hero), Some(Approach::Keep { min: 4, max: 16 }));

    g.w.hero.props.intrinsic.insert(nethack_content::Property::Invis);
    assert_eq!(g.balks_at_approaching(archer, hero), None, "it can't see the hero to hold back from");
}
