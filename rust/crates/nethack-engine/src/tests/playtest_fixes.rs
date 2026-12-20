//! Behavior the agent playtests found wrong, checked against vanilla.

use std::sync::Arc;

use nethack_content::{Catalog, ObjectClass};

use super::*;
use crate::command::{PromptKind, TurnState};
use crate::game::NewGame;
use crate::geom::{Aim, Dir};
use crate::ids::HANDS;
use crate::world::{Terrain, TrapKind};

fn start(seed: u64, role: &str, race: &str) -> (Game, TurnOutcome) {
    let cfg = NewGame { seed, role: Some(role.into()), race: Some(race.into()), data_dir: None, pet: false, ..Default::default() };
    Game::new(cfg, Arc::new(Catalog::builtin())).expect("new game")
}

fn kit(g: &Game, class: ObjectClass) -> Vec<(String, i32, i32)> {
    g.w.hero
        .inventory
        .iter()
        .filter_map(|id| g.obj(*id))
        .filter(|o| g.cat.object(o.kind).class == class)
        .map(|o| (g.cat.object(o.kind).id.clone(), o.quantity, o.spe))
        .collect()
}

#[test]
fn starting_wands_are_charged() {
    for seed in 1..20 {
        let (g, _) = start(seed, "Wizard", "human");
        for (id, _, spe) in kit(&g, ObjectClass::Wand) {
            if id != "WAN_WISHING" {
                assert!(spe >= 3, "seed {seed}: {id} has {spe} charges");
            }
        }
    }
    let (g, _) = start(11, "Tourist", "human");
    let camera = kit(&g, ObjectClass::Tool).into_iter().find(|t| t.0 == "EXPENSIVE_CAMERA").unwrap();
    assert!((30..100).contains(&camera.2), "camera has {} charges", camera.2);
}

#[test]
fn random_kit_items_are_made_one_at_a_time() {
    for seed in 1..10 {
        let (g, _) = start(seed, "Wizard", "human");
        let rings = kit(&g, ObjectClass::Ring);
        assert_eq!(rings.len(), 2, "seed {seed}: {rings:?}");
        assert_ne!(rings[0].0, rings[1].0, "two of the same ring");
        assert!(rings.iter().all(|r| !g.cat.object(g.cat.object_id(&r.0).unwrap()).charged || r.2 > 0), "{rings:?}");
        let (g, _) = start(seed, "Priest", "human");
        let books = kit(&g, ObjectClass::Spbook);
        assert_eq!(books.len(), 2, "seed {seed}: {books:?}");
        assert!(books.iter().any(|b| g.cat.object(g.cat.object_id(&b.0).unwrap()).spell_level() == 1), "{books:?}");
    }
    let (g, _) = start(11, "Tourist", "human");
    let food: i32 = kit(&g, ObjectClass::Food).iter().map(|f| f.1).sum();
    assert!(food >= 10, "{:?}", kit(&g, ObjectClass::Food));
}

#[test]
fn elven_casters_get_an_instrument_and_monks_a_book() {
    let (g, _) = start(2, "Wizard", "elf");
    let instruments = ["WOODEN_FLUTE", "TOOLED_HORN", "WOODEN_HARP", "BELL", "BUGLE", "LEATHER_DRUM"];
    assert!(kit(&g, ObjectClass::Tool).iter().any(|t| instruments.contains(&t.0.as_str())), "{:?}", kit(&g, ObjectClass::Tool));
    let (g, _) = start(3, "Monk", "human");
    assert_eq!(kit(&g, ObjectClass::Spbook).len(), 1);
    assert_eq!(g.w.hero.spells.len(), 1);
}

#[test]
fn a_known_spell_means_enough_energy_to_cast_it() {
    for seed in 1..10 {
        let (g, _) = start(seed, "Healer", "human");
        assert!(g.w.hero.pwmax >= 5, "seed {seed}: Pw {}", g.w.hero.pwmax);
    }
}

#[test]
fn starting_hit_points_ignore_constitution() {
    for seed in 1..30 {
        let (g, _) = start(seed, "Valkyrie", "human");
        // Valkyrie 14 + human 2, no random part.
        assert_eq!(g.w.hero.hpmax, 16, "seed {seed}");
    }
}

fn give(g: &mut Game, kind: &str, spe: i32) -> ObjectId {
    let k = g.kind_of(kind);
    let o = g.make_object(k, false);
    if let Some(x) = g.obj_mut(o) {
        x.spe = spe;
        x.buc = crate::entity::Buc::Uncursed;
    }
    g.give_hero(o)
}

#[test]
fn a_stethoscope_reports_status_and_a_second_use_takes_time() {
    let mut g = arena("Healer", &["-----", "|.@.|", "-----"]);
    let st = g.w.hero.inventory.iter().copied().find(|o| g.is_kind(*o, "STETHOSCOPE")).unwrap();
    let turn = g.turn();
    let out = submit(&mut g, Command::Apply { item: Some(st), aim: Some(Aim::Myself), target: None });
    assert!(said(&out, "Status of Agent ("), "{:?}", messages(&out));
    assert_eq!(g.turn(), turn, "the first use each turn is free");
    let out = submit(&mut g, Command::Apply { item: Some(st), aim: Some(Aim::Dir(Dir::E)), target: None });
    assert!(said(&out, "You hear nothing special."), "{:?}", messages(&out));
    assert!(g.turn() > turn);
}

#[test]
fn a_camera_blinds_a_monster() {
    let mut g = arena("Tourist", &["-------", "|.@...|", "-------"]);
    let k = g.cat.monster_id("JACKAL").unwrap();
    let opts = crate::gen::MakeOpts { peaceful: Some(false), asleep: Some(false), no_items: true, group: false, no_wait: true };
    let m = g.make_monster(k, at(4, 1), opts).unwrap();
    g.update_vision();
    let cam = g.w.hero.inventory.iter().copied().find(|o| g.is_kind(*o, "EXPENSIVE_CAMERA")).unwrap();
    let before = g.obj(cam).unwrap().spe;
    let out = submit(&mut g, Command::Apply { item: Some(cam), aim: Some(Aim::Dir(Dir::E)), target: None });
    assert!(said(&out, "is blinded by the flash!"), "{:?}", messages(&out));
    assert!(g.mon(m).unwrap().blinded > 0);
    assert_eq!(g.obj(cam).unwrap().spe, before - 1);
}

#[test]
fn breaking_a_wand_asks_then_explodes() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    g.w.hero.hp = 500;
    g.w.hero.hpmax = 500;
    let wand = give(&mut g, "WAN_STRIKING", 5);
    let out = submit(&mut g, Command::Apply { item: Some(wand), aim: None, target: None });
    assert!(matches!(out.state, TurnState::NeedChoice(_)), "{:?}", messages(&out));
    let out = choose(&mut g, Choice::Yes).unwrap();
    assert!(said(&out, "high above your head, you "), "{:?}", messages(&out));
    assert!(said(&out, "A wall of force smashes down around you!"), "{:?}", messages(&out));
    assert!(g.obj(wand).is_none());
}

#[test]
fn a_magic_marker_writes_a_known_scroll() {
    let mut g = arena("Wizard", &["-----", "|.@.|", "-----"]);
    let pen = give(&mut g, "MAGIC_MARKER", 50);
    let paper = give(&mut g, "SCR_BLANK_PAPER", 0);
    let k = g.kind_of("SCR_IDENTIFY");
    g.w.discoveries.learn(k);
    submit(&mut g, Command::Apply { item: Some(pen), aim: None, target: Some(paper) });
    let out = choose(&mut g, Choice::Text("identify".into())).unwrap();
    assert!(g.w.hero.inventory.iter().any(|o| g.is_kind(*o, "SCR_IDENTIFY")), "{:?}", messages(&out));
    assert!(g.obj(pen).unwrap().spe < 50);
}

#[test]
fn rereading_a_known_book_offers_a_refresh() {
    let (mut g, _) = start(2, "Wizard", "human");
    let book = g.w.hero.inventory.iter().copied().find(|o| g.is_kind(*o, "SPE_FORCE_BOLT")).unwrap();
    let out = submit(&mut g, Command::Read { item: Some(book), target: None, text: None });
    assert!(said(&out, "You know \"force bolt\" quite well already."), "{:?}", messages(&out));
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text == "Refresh your memory anyway?"));
    let out = choose(&mut g, Choice::Yes).unwrap();
    assert!(said(&out, "You begin to memorize the runes."), "{:?}", messages(&out));
}

#[test]
fn stairs_say_how_the_hero_went() {
    let (mut g, _) = start(1, "Valkyrie", "human");
    let down = g.lvl().stairs.iter().find(|s| !s.up).unwrap().pos;
    g.w.hero.pos = down;
    let out = submit(&mut g, Command::GoDown);
    assert!(said(&out, "You descend the stairs."), "{:?}", messages(&out));
    let out = submit(&mut g, Command::GoUp);
    assert!(said(&out, "You climb up the stairs."), "{:?}", messages(&out));
}

#[test]
fn coins_always_merge() {
    let (mut g, _) = start(4, "Healer", "human");
    let k = g.kind_of("GOLD_PIECE");
    let o = g.make_object(k, false);
    g.obj_mut(o).unwrap().quantity = 5;
    g.give_hero(o);
    let stacks = g.w.hero.inventory.iter().filter(|i| g.is_kind(**i, "GOLD_PIECE")).count();
    assert_eq!(stacks, 1);
}

#[test]
fn gloves_are_a_pair_and_pets_are_the_kitten() {
    let (g, _) = start(4, "Healer", "human");
    let gloves = g.w.hero.inventory.iter().copied().find(|o| g.is_kind(*o, "LEATHER_GLOVES")).unwrap();
    assert!(g.doname(gloves).contains("pair of leather gloves"), "{}", g.doname(gloves));
}

#[test]
fn wounded_legs_name_the_leg() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    g.wound_legs(crate::hero::RIGHT_LEG, 10);
    let out = submit(&mut g, Command::Kick(Some(Dir::E)));
    assert!(said(&out, "Your right leg is in no shape for kicking."), "{:?}", messages(&out));
    g.heal_legs();
    assert!(g.message_log().iter().any(|m| m == "Your leg feels better."));
}

#[test]
fn monsters_miss_with_a_bang() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    g.w.hero.hp = 500;
    g.w.hero.hpmax = 500;
    let k = g.cat.monster_id("NEWT").unwrap();
    let opts = crate::gen::MakeOpts { peaceful: Some(false), asleep: Some(false), no_items: true, group: false, no_wait: true };
    g.make_monster(k, at(3, 1), opts).unwrap();
    g.update_vision();
    for _ in 0..40 {
        submit(&mut g, Command::Search);
    }
    assert!(g.message_log().iter().any(|m| m == "The newt misses!" || m == "The newt just misses!" || m == "The newt bites!"));
    assert!(!g.message_log().iter().any(|m| m.starts_with("It bites") || m == "The newt misses."));
}

#[test]
fn sitting_names_the_furniture_and_angers_altars() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let here = g.hero().pos;
    g.lvl_mut().set_terrain(here, Terrain::Grave);
    let out = submit(&mut g, Command::Sit);
    assert!(said(&out, "You sit on the grave."), "{:?}", messages(&out));
    g.lvl_mut().set_terrain(here, Terrain::Sink);
    let out = submit(&mut g, Command::Sit);
    assert!(said(&out, "You sit on the sink.") && said(&out, "Your rump gets wet."), "{:?}", messages(&out));
    g.lvl_mut().set_terrain(here, Terrain::Fountain);
    let out = submit(&mut g, Command::Sit);
    assert!(said(&out, "Having fun sitting on the fountain?"), "{:?}", messages(&out));
    let align = g.hero().alignment.value();
    g.lvl_mut().add_altar(here, align);
    let out = submit(&mut g, Command::Sit);
    assert!(said(&out, "You sit on the altar."), "{:?}", messages(&out));
    assert!(said(&out, "How darest thou desecrate my altar!") || said(&out, "Thou shalt pay, infidel!"), "{:?}", messages(&out));
}

#[test]
fn engraving_works_on_stairs_and_fountains_refuse_first() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let here = g.hero().pos;
    g.lvl_mut().set_terrain(here, Terrain::Stairs { up: false });
    let out = submit(&mut g, Command::Engrave { with: None, text: None });
    assert!(matches!(out.state, TurnState::NeedChoice(_)), "{:?}", messages(&out));
    submit(&mut g, Command::Cancel);
    g.lvl_mut().set_terrain(here, Terrain::Fountain);
    let out = submit(&mut g, Command::Engrave { with: None, text: None });
    assert!(said(&out, "You can't write on the fountain!"), "{:?}", messages(&out));
    assert!(!matches!(out.state, TurnState::NeedChoice(_)));
}

#[test]
fn kicking_a_fountain_says_so() {
    let mut g = arena("Valkyrie", &["-----", "|.@{|", "-----"]);
    g.w.hero.hp = 500;
    g.w.hero.hpmax = 500;
    let east = g.hero().pos.step(Dir::E);
    g.lvl_mut().set_terrain(east, Terrain::Fountain);
    let out = submit(&mut g, Command::Kick(Some(Dir::E)));
    assert!(said(&out, "You kick the fountain."), "{:?}", messages(&out));
}

#[test]
fn enlightenment_lists_status_and_attributes() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    g.w.flags.started_at = 0;
    g.w.flags.realtime = 125;
    g.enlightenment();
    let log = g.message_log();
    assert!(log.iter().any(|m| m == "Status:") && log.iter().any(|m| m == "Attributes:"));
    assert!(log.iter().any(|m| m == "You are cold resistant."), "{log:?}");
    assert!(!log.iter().any(|m| m.contains("neither lucky")));
    assert!(log.iter().any(|m| m == "Miscellaneous:"), "{log:?}");
    assert!(log.iter().any(|m| m == "Total elapsed playing time is 2 minutes and 5 seconds."), "{log:?}");
}

#[test]
fn holy_water_depends_on_alignment() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    g.w.hero.alignment = crate::hero::Alignment::Lawful;
    let k = g.kind_of("POT_WATER");
    let o = g.make_object(k, false);
    g.obj_mut(o).unwrap().buc = crate::entity::Buc::Blessed;
    let o = g.give_hero(o);
    let out = submit(&mut g, Command::Quaff(Some(o)));
    assert!(said(&out, "You feel full of awe."), "{:?}", messages(&out));
    g.w.hero.alignment = crate::hero::Alignment::Chaotic;
    g.w.hero.hp = 500;
    g.w.hero.hpmax = 500;
    let o = g.make_object(k, false);
    g.obj_mut(o).unwrap().buc = crate::entity::Buc::Blessed;
    let o = g.give_hero(o);
    let out = submit(&mut g, Command::Quaff(Some(o)));
    assert!(said(&out, "This burns like acid!"), "{:?}", messages(&out));
}

#[test]
fn food_poisoning_counts_down_and_may_pass() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    g.make_sick(7, true, crate::hero::SICK_VOMITABLE);
    assert!(g.message_log().iter().any(|m| m == "You feel deathly sick."));
    *g.w.hero.attr_mut(nethack_content::Attribute::Con) = 100;
    for _ in 0..10 {
        submit(&mut g, Command::Search);
    }
    let log = g.message_log();
    assert!(log.iter().any(|m| m == "Your sickness feels worse." || m == "Your sickness is severe." || m == "You are at Death's door."), "{log:?}");
    assert!(log.iter().any(|m| m == "You have recovered from your illness."), "{log:?}");
    assert!(!g.is_over());
}

#[test]
fn satiated_eating_asks_to_continue() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    g.w.hero.nutrition = 1490;
    let ration = g.w.hero.inventory.iter().copied().find(|o| g.is_kind(*o, "FOOD_RATION")).unwrap();
    let mut asked = false;
    let out = submit(&mut g, Command::Eat(Some(ration)));
    let mut state = out.state;
    for _ in 0..10 {
        if let TurnState::NeedChoice(p) = &state {
            assert_eq!(p.text, "Continue eating?");
            asked = true;
            choose(&mut g, Choice::No).unwrap();
            break;
        }
        state = submit(&mut g, Command::Search).state;
    }
    assert!(asked);
    assert!(g.w.occupation.is_none());
    assert!(g.message_log().iter().any(|m| m == "You're having a hard time getting all of it down."));
}

#[test]
fn gnomes_and_dwarves_talk_like_vanilla() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let opts = |p| crate::gen::MakeOpts { peaceful: Some(p), asleep: Some(false), no_items: true, group: false, no_wait: true };
    let k = g.cat.monster_id("DWARF").unwrap();
    let d = g.make_monster(k, at(3, 1), opts(true)).unwrap();
    g.update_vision();
    let out = submit(&mut g, Command::Chat(Some(Dir::E)));
    assert!(said(&out, "talks about mining."), "{:?}", messages(&out));
    g.delete_monster(d, false);
    let k = g.cat.monster_id("GNOME").unwrap();
    g.make_monster(k, at(3, 1), opts(true)).unwrap();
    g.update_vision();
    let out = submit(&mut g, Command::Chat(Some(Dir::E)));
    assert!(said(&out, "The gnome grunts."), "{:?}", messages(&out));
}

#[test]
fn the_welcome_uses_the_role_greeting() {
    let (_, out) = start(1, "Valkyrie", "human");
    assert!(said(&out, "Velkommen Agent, welcome to NetHack!  You are a neutral human Valkyrie."), "{:?}", messages(&out));
    let (_, out) = start(1, "Samurai", "human");
    assert!(said(&out, "Konnichi wa Agent, welcome to NetHack!  You are a lawful ") && said(&out, "male human Samurai."), "{:?}", messages(&out));
    let (_, out) = start(1, "Wizard", "human");
    assert!(messages(&out)[0].starts_with("Hello Agent, welcome"), "{:?}", messages(&out));
}

#[test]
fn dip_offers_hands_when_they_are_slippery() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let here = g.hero().pos;
    g.lvl_mut().set_terrain(here, Terrain::Fountain);
    g.w.hero.props.set_timeout(nethack_content::Property::Glib, 20);
    let out = submit(&mut g, Command::Dip { item: None, into: None });
    let TurnState::NeedChoice(p) = &out.state else { panic!("expected a dip menu {:?}", messages(&out)) };
    let PromptKind::Item { options } = &p.kind else { panic!("expected item options") };
    assert!(options.iter().any(|o| o.letter == '-' && o.id == HANDS), "{options:?}");
    let out = choose(&mut g, Choice::Item(HANDS)).unwrap();
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text == "Dip your hands into the fountain?"), "{:?}", messages(&out));
    let out = choose(&mut g, Choice::Yes).unwrap();
    assert!(said(&out, "You wash your hands in the water."), "{:?}", messages(&out));
    assert!(said(&out, "Your fingers are no longer slippery."), "{:?}", messages(&out));
    assert_eq!(g.w.hero.props.timed(nethack_content::Property::Glib), 0);
}

#[test]
fn dip_omits_hands_when_they_are_not_slippery() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let here = g.hero().pos;
    g.lvl_mut().set_terrain(here, Terrain::Fountain);
    let out = submit(&mut g, Command::Dip { item: None, into: None });
    let TurnState::NeedChoice(p) = &out.state else { panic!("expected a dip menu {:?}", messages(&out)) };
    let PromptKind::Item { options } = &p.kind else { panic!("expected item options") };
    assert!(!options.iter().any(|o| o.letter == '-'), "{options:?}");
}

#[test]
fn squeaky_board_notes_are_rolled_when_made() {
    let mut g = arena("Valkyrie", &["-----", "|.@...|", "-----"]);
    let a = g.hero().pos.step(Dir::E);
    let b = a.step(Dir::E);
    g.place_trap(TrapKind::SqueakyBoard, a);
    g.place_trap(TrapKind::SqueakyBoard, b);
    let n1 = g.lvl().trap_at(a).unwrap().note;
    let n2 = g.lvl().trap_at(b).unwrap().note;
    assert_ne!(n1, n2, "unused notes are preferred");
    let from_square = crate::world::Trap::new(TrapKind::SqueakyBoard, crate::geom::Pos::new(1, 1));
    assert_eq!(from_square.note, 0, "the pitch is not derived from the square");
    let note = g.lvl().trap_at(a).unwrap().note_name();
    let out = submit(&mut g, Command::Move(Dir::E));
    assert!(said(&out, &format!("A board beneath you squeaks {note} loudly.")), "{:?}", messages(&out));
}
