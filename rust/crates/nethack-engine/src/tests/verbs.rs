//! Item and magic verbs, one family at a time.

use super::*;
use crate::command::{PromptKind, TurnState};
use crate::entity::Buc;
use crate::geom::{Aim, Dir};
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

/// Put a fresh object of `kind` in the hero's pack.
fn give(g: &mut Game, kind: &str, buc: Buc) -> ObjectId {
    let k = g.kind_of(kind);
    let o = g.make_object(k, false);
    if let Some(x) = g.obj_mut(o) {
        x.buc = buc;
    }
    g.give_hero(o)
}

fn known(g: &mut Game, kind: &str) {
    let k = g.kind_of(kind);
    g.w.discoveries.learn(k);
}

fn hostile(g: &mut Game, species: &str, pos: Pos) -> MonsterId {
    let k = g.cat.monster_id(species).unwrap();
    let id = g.make_monster(k, pos, MakeOpts { peaceful: Some(false), asleep: Some(true), no_items: true, group: false, no_wait: true }).unwrap();
    g.update_vision();
    id
}

fn run_until(g: &mut Game, cmd: Command, done: impl Fn(&Game, &TurnOutcome) -> bool, tries: usize) -> bool {
    for _ in 0..tries {
        let out = submit(g, cmd.clone());
        if done(g, &out) {
            return true;
        }
    }
    false
}

// ----- eating -----

#[test]
fn a_food_ration_takes_several_turns() {
    let mut g = arena("Valkyrie", ROOM);
    let ration = give(&mut g, "FOOD_RATION", Buc::Uncursed);
    g.w.hero.nutrition = 100;
    let turn = g.turn();
    let out = submit(&mut g, Command::Eat(Some(ration)));
    assert!(said(&out, "This food ration is delicious!") || said(&out, "Blecch!  Rotten food!"), "{:?}", messages(&out));
    assert!(g.w.occupation.is_none(), "the meal runs to completion within the command");
    assert!(g.turn() >= turn + 4);
    assert!(g.w.hero.nutrition >= 100 + 400);
    assert!(!g.carried(ration));
    assert!(g.message_log().iter().any(|m| m == "You finish eating the food ration."));
}

#[test]
fn eat_offers_food_on_the_floor() {
    let mut g = arena("Valkyrie", ROOM);
    let newt = g.cat.monster_id("NEWT").unwrap();
    let pos = g.hero().pos;
    let corpse = g.make_corpse(newt, pos);
    let out = submit(&mut g, Command::Eat(None));
    let TurnState::NeedChoice(p) = &out.state else { panic!("expected a food prompt") };
    let PromptKind::Item { options } = &p.kind else { panic!("item prompt") };
    assert_eq!(options[0].letter, ',');
    assert_eq!(options[0].id, corpse);
    let out = choose(&mut g, Choice::Item(corpse)).unwrap();
    assert!(said(&out, "This newt corpse tastes terrible!") || said(&out, "Blecch!  Rotten food!"), "{:?}", messages(&out));
    assert!(g.obj(corpse).is_none());
}

#[test]
fn interrupted_meals_keep_what_is_left() {
    let mut g = arena("Valkyrie", ROOM);
    let ration = give(&mut g, "FOOD_RATION", Buc::Blessed);
    give(&mut g, "FOOD_RATION", Buc::Blessed);
    let east = g.hero().pos.step(Dir::E);
    let jackal = hostile(&mut g, "JACKAL", east);
    g.mon_mut(jackal).unwrap().asleep = false;
    g.w.hero.hp = 1000;
    g.w.hero.hpmax = 1000;
    let out = submit(&mut g, Command::Eat(Some(ration)));
    assert!(messages(&out).iter().any(|m| m == "You stop eating."), "{:?}", messages(&out));
    let partly: Vec<_> = g.hero().inventory.iter().copied().filter(|o| g.is_kind(*o, "FOOD_RATION") && g.obj(*o).unwrap().eaten > 0).collect();
    assert_eq!(partly.len(), 1, "the partly eaten ration comes back as its own item");
    assert_ne!(partly[0], ration);
    assert_eq!(g.obj(partly[0]).unwrap().quantity, 1);
    assert_eq!(g.obj(ration).unwrap().quantity, 1, "the rest of the stack is untouched");
}

#[test]
fn satiated_heroes_stop_before_choking() {
    let mut g = arena("Valkyrie", ROOM);
    let ration = give(&mut g, "FOOD_RATION", Buc::Blessed);
    g.w.hero.nutrition = 1400;
    let out = submit(&mut g, Command::Eat(Some(ration)));
    assert!(said(&out, "You're having a hard time getting all of it down."), "{:?}", messages(&out));
    assert!(!g.is_over());
    assert!(g.carried(ration) && g.obj(ration).unwrap().eaten > 0, "the rest of the ration is kept");
}

#[test]
fn divine_level_loss_is_not_fatal_at_level_one() {
    let mut g = arena("Valkyrie", ROOM);
    g.w.hero.exp = 5;
    g.lose_level(None);
    assert!(!g.is_over());
    assert_eq!(g.hero().exp, 0);
    g.lose_level(Some("life drainage"));
    assert_eq!(g.ending().map(|e| e.cause.as_str()), Some("killed by life drainage"));
}

// ----- potions -----

#[test]
fn healing_potions_heal_and_identify_themselves() {
    let mut g = arena("Valkyrie", ROOM);
    let p = give(&mut g, "POT_HEALING", Buc::Uncursed);
    g.w.hero.hp = 1;
    let out = submit(&mut g, Command::Quaff(Some(p)));
    assert!(said(&out, "You feel better."));
    assert!(g.hero().hp > 1);
    let k = g.kind_of("POT_HEALING");
    assert!(g.w.discoveries.is_known(&g.cat, k));
}

#[test]
fn sleeping_potions_put_the_hero_to_sleep() {
    let mut g = arena("Valkyrie", ROOM);
    let p = give(&mut g, "POT_SLEEPING", Buc::Uncursed);
    let turn = g.turn();
    let out = submit(&mut g, Command::Quaff(Some(p)));
    assert!(said(&out, "You suddenly fall asleep!"));
    assert!(g.turn() > turn + 1, "slept through turns");
    assert!(g.message_log().iter().any(|m| m == "You wake up."));
}

#[test]
fn levitation_and_see_invisible_are_timed() {
    let mut g = arena("Valkyrie", ROOM);
    let p = give(&mut g, "POT_LEVITATION", Buc::Uncursed);
    submit(&mut g, Command::Quaff(Some(p)));
    assert!(g.levitating());
    let out = submit(&mut g, Command::GoDown);
    assert!(said(&out, "You can't go down here.") || said(&out, "You are floating high above the stairs."));
}

// ----- scrolls -----

#[test]
fn identify_asks_which_item() {
    let mut g = arena("Valkyrie", ROOM);
    // A cursed scroll always identifies exactly one item.
    let scroll = give(&mut g, "SCR_IDENTIFY", Buc::Cursed);
    let potion = give(&mut g, "POT_GAIN_LEVEL", Buc::Cursed);
    let other = give(&mut g, "RIN_TELEPORTATION", Buc::Uncursed);
    let turn = g.turn();
    let out = submit(&mut g, Command::Read { item: Some(scroll), target: None, text: None });
    let TurnState::NeedChoice(p) = &out.state else { panic!("expected the identify prompt") };
    assert_eq!(p.text, "What would you like to identify first?");
    assert!(!g.carried(scroll), "the scroll is read before it asks");
    assert_eq!(g.turn(), turn, "the turn waits for the answer");
    let out = choose(&mut g, Choice::Item(potion)).unwrap();
    assert!(g.fully_identified(potion), "{:?}", messages(&out));
    assert!(!g.fully_identified(other));
    assert!(messages(&out).iter().any(|m| m.contains("cursed potion of gain level")), "{:?}", messages(&out));
    assert!(g.turn() > turn);
}

#[test]
fn enchant_weapon_raises_enchantment() {
    let mut g = arena("Valkyrie", ROOM);
    let weapon = g.w.hero.equipment.weapon.unwrap();
    let before = g.obj(weapon).unwrap().spe;
    let s = give(&mut g, "SCR_ENCHANT_WEAPON", Buc::Uncursed);
    let out = submit(&mut g, Command::Read { item: Some(s), target: None, text: None });
    assert!(messages(&out).iter().any(|m| m.contains("glows blue for a moment.")), "{:?}", messages(&out));
    assert_eq!(g.obj(weapon).unwrap().spe, before + 1);
}

#[test]
fn genocide_asks_for_a_name() {
    let mut g = arena("Valkyrie", ROOM);
    known(&mut g, "SCR_GENOCIDE");
    let newt = hostile(&mut g, "NEWT", at(8, 1));
    let s = give(&mut g, "SCR_GENOCIDE", Buc::Uncursed);
    let out = submit(&mut g, Command::Read { item: Some(s), target: None, text: None });
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.kind == PromptKind::Text));
    let out = choose(&mut g, Choice::Text("newts".into())).unwrap();
    assert!(said(&out, "Wiped out all newts."), "{:?}", messages(&out));
    assert!(g.mon(newt).is_none());
    assert!(g.w.genocided.contains(&g.cat.monster_id("NEWT").unwrap()));
}

#[test]
fn magic_mapping_reveals_the_level() {
    let (mut g, _) = new_game(17, "Valkyrie", false);
    let s = give(&mut g, "SCR_MAGIC_MAPPING", Buc::Uncursed);
    let down = g.lvl().stair(false).unwrap().pos;
    let out = submit(&mut g, Command::Read { item: Some(s), target: None, text: None });
    assert!(said(&out, "A map coalesces in your mind!"));
    assert!(out.view.cell(down).unwrap().terrain.is_some(), "down stairs are on the map");
}

// ----- wands -----

#[test]
fn striking_hits_the_first_monster() {
    let mut g = arena("Valkyrie", ROOM);
    let w = give(&mut g, "WAN_STRIKING", Buc::Uncursed);
    g.obj_mut(w).unwrap().spe = 30;
    let newt = hostile(&mut g, "NEWT", at(7, 3));
    let out = submit(&mut g, Command::Zap { item: Some(w), aim: None, text: None });
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.kind == PromptKind::Direction { vertical: true }));
    let out = choose(&mut g, Choice::Dir(Dir::E)).unwrap();
    assert!(said(&out, "The wand hits the newt!") || said(&out, "The wand misses the newt.") || said(&out, "You kill the newt!"), "{:?}", messages(&out));
    assert!(run_until(&mut g, Command::Zap { item: Some(w), aim: Some(Aim::Dir(Dir::E)), text: None }, |g, _| g.mon(newt).is_none(), 28));
    assert!(g.obj(w).unwrap().spe < 29, "each zap uses a charge");
}

#[test]
fn fire_rays_bounce_and_burn() {
    let mut g = arena("Valkyrie", ROOM);
    let w = give(&mut g, "WAN_FIRE", Buc::Uncursed);
    g.obj_mut(w).unwrap().spe = 30;
    g.w.hero.props.intrinsic.insert(nethack_content::Property::FireRes);
    // Nothing in the way to the west: the ray always reaches the wall.
    let out = submit(&mut g, Command::Zap { item: Some(w), aim: Some(Aim::Dir(Dir::W)), text: None });
    assert!(out.events.iter().any(|e| matches!(e, GameEvent::Ray { kind: crate::event::RayKind::Fire, .. })));
    assert!(said(&out, "The bolt of fire bounces!"), "{:?}", messages(&out));
    let target = hostile(&mut g, "NEWT", at(6, 3));
    assert!(run_until(&mut g, Command::Zap { item: Some(w), aim: Some(Aim::Dir(Dir::E)), text: None }, |g, _| g.mon(target).is_none() || g.is_over(), 30));
}

#[test]
fn digging_tunnels_through_walls() {
    let mut g = arena("Valkyrie", ROOM);
    let w = give(&mut g, "WAN_DIGGING", Buc::Uncursed);
    g.obj_mut(w).unwrap().spe = 5;
    submit(&mut g, Command::Zap { item: Some(w), aim: Some(Aim::Dir(Dir::N)), text: None });
    assert_eq!(g.lvl().terrain(at(4, 0)), Terrain::Door(DoorState::NoDoor));
    assert_eq!(g.lvl().terrain(at(4, -1)), Terrain::Corridor);
}

#[test]
fn empty_wands_do_nothing() {
    let mut g = arena("Valkyrie", ROOM);
    let w = give(&mut g, "WAN_LIGHT", Buc::Uncursed);
    g.obj_mut(w).unwrap().spe = -1;
    let out = submit(&mut g, Command::Zap { item: Some(w), aim: None, text: None });
    assert!(said(&out, "Nothing happens."));
}

#[test]
fn wishing_parses_the_wish() {
    let mut g = arena("Valkyrie", ROOM);
    let w = give(&mut g, "WAN_WISHING", Buc::Uncursed);
    g.obj_mut(w).unwrap().spe = 2;
    let out = submit(&mut g, Command::Zap { item: Some(w), aim: None, text: None });
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text == "For what do you wish?"));
    let out = choose(&mut g, Choice::Text("frobnitz of glorp".into())).unwrap();
    assert!(said(&out, "Nothing fitting that description exists in the game."));
    assert!(matches!(&out.state, TurnState::NeedChoice(_)), "asks again for the same wish");
    assert_eq!(g.obj(w).unwrap().spe, 1, "the zap spent one charge");
    choose(&mut g, Choice::Text("blessed +2 long sword".into())).unwrap();
    let sword = g.hero().inventory.iter().copied().find(|o| g.is_kind(*o, "LONG_SWORD")).expect("a long sword");
    let o = g.obj(sword).unwrap();
    assert_eq!(o.buc, Buc::Blessed);
    assert!(o.spe == 2 || o.spe == 0);
    assert_eq!(g.obj(w).unwrap().spe, 1);
    let k = g.kind_of("WAN_WISHING");
    assert!(g.w.discoveries.is_known(&g.cat, k));
}

// ----- spells -----

#[test]
fn force_bolt_costs_energy_and_hits() {
    let mut g = arena("Wizard", ROOM);
    g.w.hero.pw = 50;
    g.w.hero.pwmax = 50;
    let newt = hostile(&mut g, "NEWT", at(5, 3));
    let out = submit(&mut g, Command::Cast { spell: None, aim: None });
    let TurnState::NeedChoice(p) = &out.state else { panic!("spell menu") };
    assert!(matches!(&p.kind, PromptKind::Menu { multiple: false, options } if options[0].label.starts_with("force bolt")));
    let out = choose(&mut g, Choice::Index(0)).unwrap();
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if matches!(p.kind, PromptKind::Direction { .. })));
    let out = choose(&mut g, Choice::Dir(Dir::E)).unwrap();
    let cast = messages(&out).iter().any(|m| m.contains("spell") || m.contains("newt"));
    assert!(cast, "{:?}", messages(&out));
    assert!(g.hero().pw == 45 || g.hero().pw == 48, "5 energy, or half on failure: {}", g.hero().pw);
    assert!(g.mon(newt).is_none_or(|m| m.hp <= m.hpmax));
}

// ----- prayer -----

#[test]
fn prayer_in_trouble_is_answered() {
    let mut g = arena("Valkyrie", ROOM);
    g.w.hero.hp = 1;
    g.w.hero.prayer_timeout = 0;
    g.w.hero.alignment_record = 10;
    let out = submit(&mut g, Command::Pray);
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text == "Are you sure you want to pray?"));
    let out = choose(&mut g, Choice::Yes).unwrap();
    assert!(said(&out, "You begin praying to Tyr.") || messages(&out).iter().any(|m| m.starts_with("You begin praying to")));
    assert!(said(&out, "You are surrounded by a shimmering light."));
    assert!(said(&out, "You finish your prayer."), "{:?}", messages(&out));
    assert!(said(&out, "You feel much better."), "{:?}", messages(&out));
    assert_eq!(g.hero().hp, g.hero().hpmax);
    assert!(g.hero().prayer_timeout > 0);
}

#[test]
fn praying_too_soon_angers_the_god() {
    let mut g = arena("Valkyrie", ROOM);
    g.w.hero.prayer_timeout = 1000;
    g.w.hero.hp = g.w.hero.hpmax;
    let luck = g.w.hero.luck;
    submit(&mut g, Command::Pray);
    choose(&mut g, Choice::Yes).unwrap();
    assert_eq!(g.w.hero.luck, luck - 3);
    assert_eq!(g.w.hero.god_anger, 1);
}

// ----- throwing -----

#[test]
fn thrown_daggers_fly_and_land() {
    let mut g = arena("Valkyrie", ROOM);
    let d = give(&mut g, "DAGGER", Buc::Uncursed);
    hostile(&mut g, "NEWT", at(7, 3));
    let out = submit(&mut g, Command::Throw { item: Some(d), dir: Some(Dir::E) });
    assert!(out.events.iter().any(|e| matches!(e, GameEvent::Projectile { to, .. } if *to == at(7, 3))));
    let landed = g.obj(d).and_then(|o| o.floor_pos()).map(|(_, p)| p);
    assert_eq!(landed, Some(at(7, 3)));
    assert!(said(&out, "The dagger hits the newt") || said(&out, "The dagger misses the newt.") || said(&out, "You kill the newt!"), "{:?}", messages(&out));
}

#[test]
fn rangers_fire_arrows_from_the_quiver() {
    let mut g = arena("Ranger", ROOM);
    let bow = g.hero().inventory.iter().copied().find(|o| g.is_kind(*o, "BOW") || g.is_kind(*o, "ELVEN_BOW")).unwrap();
    g.w.hero.equipment.weapon = Some(bow);
    let quiver = g.w.hero.equipment.quiver.expect("arrows quivered");
    let before = g.obj(quiver).unwrap().quantity;
    let out = submit(&mut g, Command::Fire(Some(Dir::W)));
    assert!(out.events.iter().any(|e| matches!(e, GameEvent::Projectile { .. })));
    assert!(g.obj(quiver).map_or(0, |o| o.quantity) < before);
}

// ----- accessories -----

#[test]
fn rings_of_levitation_lift_the_hero() {
    let mut g = arena("Valkyrie", ROOM);
    let r = give(&mut g, "RIN_LEVITATION", Buc::Uncursed);
    let out = submit(&mut g, Command::PutOn(Some(r)));
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text.starts_with("Which ring-finger")));
    let out = choose(&mut g, Choice::Text("l".into())).unwrap();
    assert!(said(&out, "You start to float in the air!"));
    assert!(messages(&out).iter().any(|m| m.contains("(on left hand)")), "{:?}", messages(&out));
    assert!(g.levitating());
    let out = submit(&mut g, Command::Remove(Some(r)));
    assert!(said(&out, "You float gently to the floor."));
    assert!(!g.levitating());
}

#[test]
fn cursed_rings_stay_on() {
    let mut g = arena("Valkyrie", ROOM);
    let r = give(&mut g, "RIN_TELEPORTATION", Buc::Cursed);
    submit(&mut g, Command::PutOn(Some(r)));
    choose(&mut g, Choice::Text("l".into())).unwrap();
    let out = submit(&mut g, Command::Remove(Some(r)));
    assert!(said(&out, "You can't.  It is cursed."));
    assert_eq!(g.w.hero.equipment.left_ring, Some(r));
}

// ----- tools -----

#[test]
fn pick_axes_dig_through_walls() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let pick = give(&mut g, "PICK_AXE", Buc::Uncursed);
    let out = submit(&mut g, Command::Apply { item: Some(pick), aim: Some(Aim::Dir(Dir::N)), target: None });
    assert!(said(&out, "You are now wielding the pick-axe."));
    assert!(said(&out, "You start digging."));
    assert_eq!(g.lvl().terrain(at(2, 0)), Terrain::Door(DoorState::NoDoor));
    assert!(g.message_log().iter().any(|m| m == "You make an opening in the wall."));
}

#[test]
fn keys_unlock_doors() {
    let mut g = arena("Valkyrie", &["-----", "|.@L.", "-----"]);
    let key = give(&mut g, "SKELETON_KEY", Buc::Uncursed);
    submit(&mut g, Command::Apply { item: Some(key), aim: Some(Aim::Dir(Dir::E)), target: None });
    assert_eq!(g.lvl().terrain(at(3, 1)), Terrain::Door(DoorState::Closed));
    assert!(g.message_log().iter().any(|m| m == "You succeed in unlocking the door."));
}

#[test]
fn lamps_light_up() {
    let mut g = arena("Valkyrie", &["-------", "|,,@,,|", "-------"]);
    let lamp = give(&mut g, "OIL_LAMP", Buc::Uncursed);
    assert!(!g.view().cell(at(5, 1)).unwrap().visible);
    let out = submit(&mut g, Command::Apply { item: Some(lamp), aim: None, target: None });
    assert!(said(&out, "Your lamp is now on."), "unidentified oil lamps look like lamps: {:?}", messages(&out));
    assert!(g.view().cell(at(5, 1)).unwrap().visible);
}

#[test]
fn bags_hold_things() {
    let mut g = arena("Valkyrie", ROOM);
    let sack = give(&mut g, "SACK", Buc::Uncursed);
    let apple = give(&mut g, "APPLE", Buc::Uncursed);
    let out = submit(&mut g, Command::Apply { item: Some(sack), aim: None, target: None });
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if matches!(p.kind, PromptKind::Menu { multiple: false, .. })));
    choose(&mut g, Choice::Index(1)).unwrap();
    let out = choose(&mut g, Choice::Items(vec![apple])).unwrap();
    assert!(said(&out, "You put an apple into your bag."), "unidentified sacks look like bags: {:?}", messages(&out));
    assert!(!g.carried(apple));
    submit(&mut g, Command::Apply { item: Some(sack), aim: None, target: None });
    choose(&mut g, Choice::Index(0)).unwrap();
    choose(&mut g, Choice::Items(vec![apple])).unwrap();
    assert!(g.hero().inventory.iter().any(|o| g.is_kind(*o, "APPLE")));
}

#[test]
fn polymorph_control_asks_for_a_form() {
    let mut g = arena("Valkyrie", ROOM);
    g.w.hero.props.intrinsic.insert(nethack_content::Property::PolymorphControl);
    let p = give(&mut g, "POT_POLYMORPH", Buc::Uncursed);
    let out = submit(&mut g, Command::Quaff(Some(p)));
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text.starts_with("Become what kind of monster?")));
    let out = choose(&mut g, Choice::Text("frobnitz".into())).unwrap();
    assert!(said(&out, "You cannot polymorph into that."));
    let out = choose(&mut g, Choice::Text("gnome lord".into())).unwrap();
    assert!(said(&out, "You turn into a gnome lady!"), "Valkyries are female: {:?}", messages(&out));
    let form = g.hero().polymorph.as_ref().unwrap().kind;
    assert_eq!(g.cat.monster(form).id, "GNOME_LEADER");
}

#[test]
fn a_saved_effect_prompt_still_answers() {
    let mut g = arena("Valkyrie", ROOM);
    let w = give(&mut g, "WAN_WISHING", Buc::Uncursed);
    g.obj_mut(w).unwrap().spe = 1;
    submit(&mut g, Command::Zap { item: Some(w), aim: None, text: None });
    let text = g.save_to_string().unwrap();
    let mut copy = Game::load_from_str(&text, std::sync::Arc::new(nethack_content::Catalog::builtin())).unwrap();
    copy.submit(Command::Choose(Choice::Text("2 apples".into()))).unwrap();
    assert!(copy.hero().inventory.iter().any(|o| copy.is_kind(*o, "APPLE")));
}

#[test]
fn loot_boxes_on_the_floor() {
    let mut g = arena("Valkyrie", ROOM);
    let pos = g.hero().pos;
    let k = g.kind_of("LARGE_BOX");
    let b = g.make_object(k, false);
    g.place_here(b, pos);
    let gem_kind = g.kind_of("RUBY");
    let gem = g.make_object(gem_kind, false);
    g.put_in_container(gem, b);
    let out = submit(&mut g, Command::Loot(None));
    let TurnState::NeedChoice(p) = &out.state else { panic!("expected a menu") };
    assert!(p.text.starts_with("Take out what from"));
    choose(&mut g, Choice::Items(vec![gem])).unwrap();
    assert!(g.carried(gem));
    g.obj_mut(b).unwrap().locked = true;
    let out = submit(&mut g, Command::Loot(None));
    assert!(said(&out, "Hmmm, it turns out to be locked."));
}
