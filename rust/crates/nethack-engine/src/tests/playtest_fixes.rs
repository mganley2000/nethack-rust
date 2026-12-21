//! Behavior the agent playtests found wrong, checked against vanilla.

use std::sync::Arc;

use nethack_content::{Catalog, ObjectClass};

use super::*;
use crate::command::{Choice, Command, PromptKind, TurnState};
use crate::entity::Buc;
use crate::game::NewGame;
use crate::gen::MakeOpts;
use crate::geom::{Aim, Dir};
use crate::ids::{MonsterId, HANDS};
use crate::world::{Room, RoomKind, ShopKind, Terrain, TrapKind};

fn start(seed: u64, role: &str, race: &str) -> (Game, TurnOutcome) {
    let cfg = NewGame { seed, role: Some(role.into()), race: Some(race.into()), data_dir: None, pet: false, ..Default::default() };
    Game::new(cfg, Arc::new(Catalog::builtin())).expect("new game")
}

/// Same setup as `nethack-headless` play: pet on, `dat/` if present.
fn start_play(seed: u64, role: &str, race: &str) -> (Game, TurnOutcome) {
    let cfg = NewGame { seed, role: Some(role.into()), race: Some(race.into()), data_dir: crate::game::default_data_dir(), pet: true, ..Default::default() };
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

fn kit_id(g: &Game, kind: &str) -> crate::ids::ObjectId {
    g.w.hero.inventory.iter().copied().find(|o| g.is_kind(*o, kind)).unwrap_or_else(|| panic!("missing {kind}"))
}

#[test]
fn valkyrie_starts_with_an_alternate_weapon() {
    let (g, out) = start(1, "Valkyrie", "human");
    let spear = kit_id(&g, "SPEAR");
    let dagger = kit_id(&g, "DAGGER");
    assert_eq!(g.w.hero.equipment.weapon, Some(spear));
    assert_eq!(g.w.hero.equipment.swap_weapon, Some(dagger));
    assert_ne!(g.w.hero.equipment.quiver, Some(dagger));
    let line = out.view.inventory.iter().find(|e| e.id == dagger).unwrap();
    assert_eq!(line.equipped.as_deref(), Some("alternate weapon; not wielded"));
}

#[test]
fn swap_exchanges_primary_and_alternate() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let spear = g.w.hero.equipment.weapon.unwrap();
    let dagger = g.w.hero.equipment.swap_weapon.expect("valkyrie dagger");
    let out = submit(&mut g, Command::SwapWeapons);
    assert_eq!(g.w.hero.equipment.weapon, Some(dagger));
    assert_eq!(g.w.hero.equipment.swap_weapon, Some(spear));
    assert!(messages(&out).iter().any(|m| m.contains("dagger (weapon in hand)")), "{:?}", messages(&out));
    assert!(messages(&out).iter().any(|m| m.contains("spear") && m.contains("alternate weapon; not wielded")), "{:?}", messages(&out));
    let out = submit(&mut g, Command::SwapWeapons);
    assert_eq!(g.w.hero.equipment.weapon, Some(spear));
    assert_eq!(g.w.hero.equipment.swap_weapon, Some(dagger));
    assert!(messages(&out).iter().any(|m| m.contains("spear") && m.contains("weapon in hand")), "{:?}", messages(&out));
}

#[test]
fn wielding_the_alternate_weapon_swaps() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let spear = g.w.hero.equipment.weapon.unwrap();
    let dagger = g.w.hero.equipment.swap_weapon.unwrap();
    let out = submit(&mut g, Command::Wield(Some(dagger)));
    assert_eq!(g.w.hero.equipment.weapon, Some(dagger));
    assert_eq!(g.w.hero.equipment.swap_weapon, Some(spear));
    assert!(messages(&out).iter().any(|m| m.contains("dagger (weapon in hand)")), "{:?}", messages(&out));
}

#[test]
fn ranger_readies_bow_as_alternate_and_arrows_in_quiver() {
    let (g, _) = start(1, "Ranger", "human");
    let dagger = kit_id(&g, "DAGGER");
    let bow = g.w.hero.inventory.iter().copied().find(|o| g.is_kind(*o, "BOW") || g.is_kind(*o, "ELVEN_BOW")).expect("bow");
    let arrows = g.w.hero.equipment.quiver.expect("arrows");
    assert!(g.is_kind(arrows, "ARROW") || g.is_kind(arrows, "ELVEN_ARROW"));
    assert_eq!(g.w.hero.equipment.weapon, Some(dagger));
    assert_eq!(g.w.hero.equipment.swap_weapon, Some(bow));
}

#[test]
fn tourist_darts_go_in_the_quiver() {
    let (g, _) = start(1, "Tourist", "human");
    let darts = kit_id(&g, "DART");
    assert_eq!(g.w.hero.equipment.quiver, Some(darts));
    assert_eq!(g.w.hero.equipment.weapon, None);
    assert_eq!(g.w.hero.equipment.swap_weapon, None);
}

#[test]
fn a_welded_weapon_refuses_to_swap() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let spear = g.w.hero.equipment.weapon.unwrap();
    let dagger = g.w.hero.equipment.swap_weapon.unwrap();
    g.obj_mut(spear).unwrap().buc = crate::entity::Buc::Cursed;
    let out = submit(&mut g, Command::SwapWeapons);
    assert!(said(&out, "welded to your hand"), "{:?}", messages(&out));
    assert_eq!(g.w.hero.equipment.weapon, Some(spear));
    assert_eq!(g.w.hero.equipment.swap_weapon, Some(dagger));
}

#[test]
fn swapping_from_empty_hands_reports_no_secondary() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let spear = g.w.hero.equipment.weapon.unwrap();
    let dagger = g.w.hero.equipment.swap_weapon.unwrap();
    submit(&mut g, Command::Drop(Some(spear)));
    assert_eq!(g.w.hero.equipment.weapon, None);
    let out = submit(&mut g, Command::SwapWeapons);
    assert_eq!(g.w.hero.equipment.weapon, Some(dagger));
    assert_eq!(g.w.hero.equipment.swap_weapon, None);
    assert!(said(&out, "You have no secondary weapon readied."), "{:?}", messages(&out));
}

#[test]
fn dropping_the_alternate_weapon_clears_the_slot() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let spear = g.w.hero.equipment.weapon.unwrap();
    let dagger = g.w.hero.equipment.swap_weapon.unwrap();
    let out = submit(&mut g, Command::Drop(Some(dagger)));
    assert!(!said(&out, "You cannot drop something you are wearing."), "{:?}", messages(&out));
    assert_eq!(g.w.hero.equipment.weapon, Some(spear));
    assert_eq!(g.w.hero.equipment.swap_weapon, None);
    assert_eq!(g.lvl().objects_at(g.hero().pos), &[dagger]);
}

#[test]
fn swapping_with_no_alternate_empties_the_hands() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let spear = g.w.hero.equipment.weapon.unwrap();
    let dagger = g.w.hero.equipment.swap_weapon.unwrap();
    submit(&mut g, Command::Drop(Some(dagger)));
    let out = submit(&mut g, Command::SwapWeapons);
    assert_eq!(g.w.hero.equipment.weapon, None);
    assert_eq!(g.w.hero.equipment.swap_weapon, Some(spear));
    assert!(said(&out, "You are bare handed."), "{:?}", messages(&out));
    assert!(messages(&out).iter().any(|m| m.contains("spear") && m.contains("alternate weapon; not wielded")), "{:?}", messages(&out));
}

#[test]
fn wielding_a_new_weapon_does_not_push_the_old_one() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let spear = g.w.hero.equipment.weapon.unwrap();
    let dagger = g.w.hero.equipment.swap_weapon.unwrap();
    let axe = give(&mut g, "AXE", 0);
    let out = submit(&mut g, Command::Wield(Some(axe)));
    assert_eq!(g.w.hero.equipment.weapon, Some(axe));
    assert_eq!(g.w.hero.equipment.swap_weapon, Some(dagger), "pushweapon is off");
    assert!(g.hero().inventory.contains(&spear));
    assert!(messages(&out).iter().any(|m| m.contains("axe (weapon in hand)")), "{:?}", messages(&out));
}

#[test]
fn a_two_handed_swap_fails_while_wearing_a_shield() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let spear = g.w.hero.equipment.weapon.unwrap();
    assert!(g.w.hero.equipment.shield.is_some());
    let heavy = give(&mut g, "TWO_HANDED_SWORD", 0);
    g.w.hero.equipment.swap_weapon = Some(heavy);
    let out = submit(&mut g, Command::SwapWeapons);
    assert!(said(&out, "You cannot wield a two-handed weapon while wearing a shield."), "{:?}", messages(&out));
    assert_eq!(g.w.hero.equipment.weapon, Some(spear));
    assert_eq!(g.w.hero.equipment.swap_weapon, Some(heavy));
}

#[test]
fn rogue_daggers_are_the_alternate_and_plural() {
    let (g, out) = start(1, "Rogue", "human");
    let sword = kit_id(&g, "SHORT_SWORD");
    let daggers = kit_id(&g, "DAGGER");
    assert_eq!(g.w.hero.equipment.weapon, Some(sword));
    assert_eq!(g.w.hero.equipment.swap_weapon, Some(daggers));
    assert!(g.obj(daggers).unwrap().quantity > 1);
    let line = out.view.inventory.iter().find(|e| e.id == daggers).unwrap();
    assert_eq!(line.equipped.as_deref(), Some("alternate weapons; not wielded"));
}

#[test]
fn samurai_and_knight_ready_a_secondary_weapon() {
    let (g, _) = start(1, "Samurai", "human");
    assert_eq!(g.w.hero.equipment.weapon, Some(kit_id(&g, "KATANA")));
    assert_eq!(g.w.hero.equipment.swap_weapon, Some(kit_id(&g, "SHORT_SWORD")));
    let ya = kit_id(&g, "YA");
    assert_eq!(g.w.hero.equipment.quiver, Some(ya));
    let yumi = kit_id(&g, "YUMI");
    assert!(!g.w.hero.equipment.is_equipped(yumi), "a third weapon stays in the pack");

    let (g, _) = start(1, "Knight", "human");
    assert_eq!(g.w.hero.equipment.weapon, Some(kit_id(&g, "LONG_SWORD")));
    assert_eq!(g.w.hero.equipment.swap_weapon, Some(kit_id(&g, "LANCE")));
}

#[test]
fn the_alternate_weapon_survives_saving_and_old_saves() {
    let (g, _) = start(1, "Valkyrie", "human");
    let dagger = g.w.hero.equipment.swap_weapon.expect("valkyrie dagger");
    let text = g.save_to_string().unwrap();
    let cat = Arc::new(Catalog::builtin());
    let copy = Game::load_from_str(&text, cat.clone()).unwrap();
    assert_eq!(copy.w.hero.equipment.swap_weapon, Some(dagger));
    assert_eq!(copy.w.hero.equipment.weapon, g.w.hero.equipment.weapon);

    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["data"]["hero"]["equipment"].as_object_mut().unwrap().remove("swap_weapon");
    let old = Game::load_from_str(&v.to_string(), cat).unwrap();
    assert_eq!(old.w.hero.equipment.swap_weapon, None, "missing field defaults empty");
}

#[test]
fn digging_down_deals_fall_damage() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    g.w.hero.hp = 50;
    g.w.hero.hpmax = 50;
    let wand = give(&mut g, "WAN_DIGGING", 8);
    let from = g.here();
    let hp = g.w.hero.hp;
    let out = submit(&mut g, Command::Zap { item: Some(wand), aim: Some(Aim::Down), text: None });
    assert!(said(&out, "You fall through..."), "{:?}", messages(&out));
    assert_ne!(g.here(), from, "the hole leads to another level");
    let lost = hp - g.w.hero.hp;
    assert!((1..=6).contains(&lost), "d(1,6) fall damage, lost {lost}");
}

#[test]
fn a_trap_door_deals_fall_damage() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    g.w.hero.hp = 80;
    g.w.hero.hpmax = 80;
    let p = g.w.hero.pos;
    g.lvl_mut().add_trap(TrapKind::TrapDoor, p);
    let from = g.here();
    let hp = g.w.hero.hp;
    g.hero_trap(p);
    assert_ne!(g.here(), from);
    assert!(g.message_log().iter().any(|m| m.contains("A trap door opens up under you")));
    assert!(g.w.hero.hp < hp, "hp {hp} -> {}", g.w.hero.hp);
}

#[test]
fn level_teleport_says_you_materialize() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let hp = g.w.hero.hp;
    let from = g.here();
    g.level_teleport_hero();
    assert_ne!(g.here(), from);
    assert_eq!(g.w.hero.hp, hp, "level teleport is not a fall");
    assert!(g.message_log().iter().any(|m| m == "You materialize on a different level!"));
}

#[test]
fn blessed_potion_of_polymorph_asks_for_a_form() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    g.w.hero.attrs[nethack_content::Attribute::Con as usize] = 3;
    let p = give(&mut g, "POT_POLYMORPH", 0);
    g.obj_mut(p).unwrap().buc = Buc::Blessed;
    let out = submit(&mut g, Command::Quaff(Some(p)));
    assert!(said(&out, "You feel a little strange."), "{:?}", messages(&out));
    assert!(matches!(&out.state, TurnState::NeedChoice(q) if q.text.starts_with("Become what kind of monster?")), "{:?}", out.state);
    let out = choose(&mut g, Choice::Text("jackal".into())).unwrap();
    assert!(said(&out, "You turn into a jackal!"), "{:?}", messages(&out));
    assert_eq!(g.cat.monster(g.hero().polymorph.as_ref().unwrap().kind).id, "JACKAL");
    assert!(!messages(&out).iter().any(|m| m.contains("system shock") || m.contains("shudder")));
}

#[test]
fn python_poly_drops_the_cloak_instead_of_destroying_it() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let cloak = give(&mut g, "CLOAK_OF_MAGIC_RESISTANCE", 0);
    g.w.hero.equipment.cloak = Some(cloak);
    let python = g.cat.monster_id("PYTHON").unwrap();
    g.polymon(python);
    assert!(g.message_log().iter().any(|m| m.contains("clasp on your cloak breaks open")), "{:?}", g.message_log());
    assert_ne!(g.w.hero.equipment.cloak, Some(cloak));
    assert!(g.obj(cloak).is_some(), "the cloak is dropped, not destroyed");
}

#[test]
fn coyote_poly_shrinks_out_of_the_cloak() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let cloak = give(&mut g, "CLOAK_OF_MAGIC_RESISTANCE", 0);
    g.w.hero.equipment.cloak = Some(cloak);
    let coyote = g.cat.monster_id("COYOTE").unwrap();
    g.polymon(coyote);
    assert!(g.message_log().iter().any(|m| m.contains("You shrink out of your cloak")), "{:?}", g.message_log());
    assert_ne!(g.w.hero.equipment.cloak, Some(cloak));
    assert!(g.obj(cloak).is_some());
}

#[test]
fn stone_golem_poly_uses_golemhp_and_scales_duration() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    g.w.hero.xlevel = 1;
    let golem = g.cat.monster_id("STONE_GOLEM").unwrap();
    g.polymon(golem);
    let f = g.hero().polymorph.as_ref().expect("stone golem");
    assert_eq!(f.hpmax, 100);
    assert_eq!(f.hp, 100);
    assert!((35..=71).contains(&f.turns_left), "XL1 vs mlevel 14 scales rn1(500,500), got {}", f.turns_left);
}

#[test]
fn putting_on_a_ring_asks_which_finger() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let r = give(&mut g, "RIN_PROTECTION", 1);
    let out = submit(&mut g, Command::PutOn(Some(r)));
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text.starts_with("Which ring-finger")), "{:?}", out.state);
    let out = choose(&mut g, Choice::Text("r".into())).unwrap();
    assert_eq!(g.w.hero.equipment.right_ring, Some(r));
    assert!(messages(&out).iter().any(|m| m.contains("(on right hand)")), "{:?}", messages(&out));
}

#[test]
fn ring_of_polymorph_fires_while_worn() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    g.w.hero.attrs[nethack_content::Attribute::Con as usize] = 25;
    g.w.hero.hp = 80;
    g.w.hero.hpmax = 80;
    let r = give(&mut g, "RIN_POLYMORPH", 0);
    submit(&mut g, Command::PutOn(Some(r)));
    choose(&mut g, Choice::Text("l".into())).unwrap();
    assert!(g.hero_has(nethack_content::Property::Polymorph));
    for _ in 0..2500 {
        submit(&mut g, Command::Rest);
        if g.hero().polymorph.is_some() || g.message_log().iter().any(|m| m.contains("You feel like a new")) {
            return;
        }
    }
    panic!("a worn ring of polymorph never fired");
}

#[test]
fn pet_polymorph_says_your_kitten() {
    let mut g = arena("Valkyrie", &["-------", "|.@...|", "-------"]);
    let k = g.cat.monster_id("KITTEN").unwrap();
    let kit = g
        .make_monster(k, at(3, 1), MakeOpts { peaceful: Some(true), asleep: Some(false), no_items: true, group: false, no_wait: true })
        .unwrap();
    g.tame_monster(kit);
    g.update_vision();
    let wand = give(&mut g, "WAN_POLYMORPH", 8);
    let out = submit(&mut g, Command::Zap { item: Some(wand), aim: Some(Aim::Dir(Dir::E)), text: None });
    assert!(
        g.message_log().iter().any(|m| m.contains("Your kitten turns into")) || said(&out, "Your kitten turns into"),
        "{:?}",
        messages(&out)
    );
}

#[test]
fn oracle_chat_with_no_gold_says_gold() {
    let mut g = arena("Valkyrie", &["-------", "|.@...|", "-------"]);
    let k = g.cat.monster_id("ORACLE").unwrap();
    g.make_monster(k, at(3, 1), MakeOpts { peaceful: Some(true), asleep: Some(false), no_items: true, group: false, no_wait: true });
    g.update_vision();
    let out = submit(&mut g, Command::Chat(Some(Dir::E)));
    assert!(said(&out, "You have no gold."), "{:?}", messages(&out));
    assert!(!said(&out, "You have no money."));
}

#[test]
fn chat_at_an_empty_square_is_silent() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let out = submit(&mut g, Command::Chat(Some(Dir::E)));
    assert!(!said(&out, "I see nobody there."), "{:?}", messages(&out));
    let out = submit(&mut g, Command::Chat(Some(Dir::N)));
    assert!(said(&out, "It's like talking to a wall."), "{:?}", messages(&out));
}

#[test]
fn a_hole_trap_uses_the_gaping_hole_line() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    g.w.hero.hp = 80;
    g.w.hero.hpmax = 80;
    let p = g.w.hero.pos;
    g.lvl_mut().add_trap(TrapKind::Hole, p);
    g.hero_trap(p);
    assert!(g.message_log().iter().any(|m| m.contains("There's a gaping hole under you")), "{:?}", g.message_log());
    assert!(!g.message_log().iter().any(|m| m == "You fall through a hole!"));
}

#[test]
fn wand_of_opening_unlocks_a_locked_chest() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let chest = g.make_object(g.kind_of("CHEST"), false);
    g.obj_mut(chest).unwrap().locked = true;
    g.place_here(chest, g.w.hero.pos);
    let wand = give(&mut g, "WAN_OPENING", 8);
    let out = submit(&mut g, Command::Zap { item: Some(wand), aim: Some(Aim::Down), text: None });
    assert!(said(&out, "Klick!"), "{:?}", messages(&out));
    assert!(!g.obj(chest).unwrap().locked);
    assert_eq!(g.obj(wand).unwrap().spe, 7);
}

#[test]
fn tagged_specials_follow_vanilla_bones_rules() {
    let Some(dat) = crate::game::default_data_dir() else { return };
    let cfg = NewGame { seed: 1, role: Some("Valkyrie".into()), race: Some("human".into()), data_dir: Some(dat), pet: false, ..Default::default() };
    let (g, _) = Game::new(cfg, Arc::new(Catalog::builtin())).expect("new game");
    let castle = g.w.dungeon.find_special("castle").expect("castle");
    assert!(g.no_bones_level(castle), "Castle has no bonetag");
    let oracle = g.w.dungeon.find_special("oracle").expect("oracle");
    assert!(!g.no_bones_level(oracle), "Oracle has bonetag O and is not a branch");
    let town = g.w.dungeon.find_special("minetn").expect("minetown");
    assert!(!g.no_bones_level(town), "Mine Town has bonetag T and is not a branch");
    let valley = g.w.dungeon.find_special("valley").expect("valley");
    assert!(!g.no_bones_level(valley), "Valley is Gehennom 1 with bonetag V");
}

#[test]
fn starvation_kills_without_draining_hp() {
    // Vanilla 5.0 `eat.c`: once nutrition < -(100+10*Con), `done(STARVING)`
    // with no `losehp`. The tombstone can still show full HP.
    let mut g = arena("Valkyrie", &["---", "|@|", "---"]);
    let hp = g.w.hero.hp;
    let con = g.w.hero.attr(nethack_content::Attribute::Con);
    g.w.hero.nutrition = -(100 + 10 * con) - 1;
    let mut over = false;
    for _ in 0..40 {
        let Ok(out) = g.submit(Command::Rest) else { break };
        if let TurnState::GameOver(end) = &out.state {
            assert_eq!(end.kind, crate::command::EndKind::Died);
            assert_eq!(end.cause, "starvation");
            over = true;
            break;
        }
    }
    assert!(over, "should die of starvation");
    assert_eq!(g.w.hero.hp, hp, "vanilla starvation does not drain HP");
    assert!(g.message_log().iter().any(|m| m == "You die from starvation."), "{:?}", g.message_log());
    assert!(!g.message_log().iter().any(|m| m == "You die..."), "{:?}", g.message_log());
}

fn vanilla_with_control(seed: u64) -> Option<Game> {
    let dat = crate::game::default_data_dir()?;
    let cfg = NewGame { seed, role: Some("Valkyrie".into()), race: Some("human".into()), data_dir: Some(dat), pet: false, ..Default::default() };
    let (mut g, _) = Game::new(cfg, Arc::new(Catalog::builtin())).expect("new game");
    g.w.hero.props.intrinsic.insert(nethack_content::Property::TeleportControl);
    Some(g)
}

fn read_cursed_teleport(g: &mut Game) -> crate::game::TurnOutcome {
    let s = give(g, "SCR_TELEPORTATION", 0);
    g.obj_mut(s).unwrap().buc = Buc::Cursed;
    submit(g, Command::Read { item: Some(s), target: None, text: None })
}

#[test]
fn teleport_control_asks_for_a_level() {
    let Some(mut g) = vanilla_with_control(1) else { return };
    let out = read_cursed_teleport(&mut g);
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text.starts_with("To what level do you want to teleport?")), "{:?}", out.state);
}

#[test]
fn teleport_control_valley_by_name() {
    let Some(mut g) = vanilla_with_control(1) else { return };
    let hp = g.w.hero.hp;
    let out = read_cursed_teleport(&mut g);
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text.starts_with("To what level")), "{:?}", out.state);
    let out = choose(&mut g, Choice::Text("valley".into())).unwrap();
    let dest = g.here();
    assert_eq!(g.w.dungeon.info(dest.dungeon).map(|d| d.name.as_str()), Some("Gehennom"));
    assert_eq!(dest.level, 1);
    assert_eq!(g.w.dungeon.special(dest), Some("valley"));
    assert!(said(&out, "You materialize on a different level!"), "{:?}", messages(&out));
    assert_eq!(g.w.hero.hp, hp, "controlled levelport is not a fall");
}

#[test]
fn teleport_control_castle_by_name() {
    let Some(mut g) = vanilla_with_control(1) else { return };
    let out = read_cursed_teleport(&mut g);
    assert!(matches!(&out.state, TurnState::NeedChoice(_)), "{:?}", out.state);
    choose(&mut g, Choice::Text("castle".into())).unwrap();
    let castle = g.w.dungeon.find_special("castle").expect("castle");
    assert_eq!(g.here(), castle);
}

#[test]
fn teleport_control_past_doom_reaches_hell() {
    let Some(mut g) = vanilla_with_control(1) else { return };
    let info = g.w.dungeon.info(g.here().dungeon).unwrap().clone();
    let past = info.depth_start + info.levels as i32;
    let out = read_cursed_teleport(&mut g);
    assert!(matches!(&out.state, TurnState::NeedChoice(_)), "{:?}", out.state);
    choose(&mut g, Choice::Text(past.to_string())).unwrap();
    assert_eq!(g.w.dungeon.info(g.here().dungeon).map(|d| d.name.as_str()), Some("Gehennom"));
    assert_eq!(g.here().level, 1);
}

#[test]
fn teleport_control_cancel_stays_put() {
    let Some(mut g) = vanilla_with_control(1) else { return };
    let from = g.here();
    let out = read_cursed_teleport(&mut g);
    assert!(matches!(&out.state, TurnState::NeedChoice(_)), "{:?}", out.state);
    submit(&mut g, Command::Cancel);
    assert_eq!(g.here(), from);
}

fn wear_teleport_control(g: &mut Game) {
    let ring = g.w.hero.inventory.iter().copied().find(|o| g.is_kind(*o, "RIN_TELEPORT_CONTROL")).expect("teleport control ring");
    submit(g, Command::PutOn(Some(ring)));
    choose(g, Choice::Text("r".into())).unwrap();
}

fn read_uncursed_teleport(g: &mut Game) -> crate::game::TurnOutcome {
    let s = g.w.hero.inventory.iter().copied().find(|o| g.is_kind(*o, "SCR_TELEPORTATION")).unwrap_or_else(|| {
        let s = give(g, "SCR_TELEPORTATION", 0);
        g.obj_mut(s).unwrap().buc = Buc::Uncursed;
        s
    });
    submit(g, Command::Read { item: Some(s), target: None, text: None })
}

fn empty_landing(g: &Game) -> crate::geom::Pos {
    crate::geom::Pos::all()
        .find(|p| *p != g.w.hero.pos && g.lvl().is_empty_floor(*p) && g.lvl().trap_at(*p).is_none())
        .expect("an empty landing square")
}

#[test]
fn teleport_control_asks_where_on_the_same_level() {
    // Wizard seed 76 starts with teleport control and an uncursed teleport scroll.
    let (mut g, _) = start_play(76, "Wizard", "human");
    wear_teleport_control(&mut g);
    let from = g.w.hero.pos;
    let out = read_uncursed_teleport(&mut g);
    assert!(
        matches!(&out.state, TurnState::NeedChoice(p) if p.text.starts_with("Where do you want to be teleported?") && matches!(p.kind, PromptKind::Position { .. })),
        "{:?}",
        out.state
    );
    assert_eq!(g.w.hero.pos, from, "the hop waits for a square");
    let dest = empty_landing(&g);
    let out = choose(&mut g, Choice::Pos(dest)).unwrap();
    assert_eq!(g.w.hero.pos, dest);
    assert_eq!(g.here().level, 1);
    assert!(said(&out, "You materialize in a different location!"), "{:?}", messages(&out));
}

#[test]
fn blessed_teleport_scroll_asks_where_without_control() {
    let mut g = arena("Wizard", &["-----------", "|.........|", "|...@.....|", "|.........|", "-----------"]);
    let s = give(&mut g, "SCR_TELEPORTATION", 0);
    g.obj_mut(s).unwrap().buc = Buc::Blessed;
    let out = submit(&mut g, Command::Read { item: Some(s), target: None, text: None });
    assert!(
        matches!(&out.state, TurnState::NeedChoice(p) if p.text.starts_with("Where do you want to be teleported?")),
        "{:?}",
        out.state
    );
}

#[test]
fn same_level_teleport_cancel_stays_put() {
    let mut g = arena("Wizard", &["-----------", "|.........|", "|...@.....|", "|.........|", "-----------"]);
    g.w.hero.props.intrinsic.insert(nethack_content::Property::TeleportControl);
    let from = g.w.hero.pos;
    let s = give(&mut g, "SCR_TELEPORTATION", 0);
    let out = submit(&mut g, Command::Read { item: Some(s), target: None, text: None });
    assert!(matches!(&out.state, TurnState::NeedChoice(_)), "{:?}", out.state);
    submit(&mut g, Command::Cancel);
    assert_eq!(g.w.hero.pos, from);
}

#[test]
fn same_level_teleport_bad_square_says_sorry() {
    let mut g = arena("Wizard", &["-----------", "|.........|", "|...@.....|", "|.........|", "-----------"]);
    g.w.hero.props.intrinsic.insert(nethack_content::Property::TeleportControl);
    let s = give(&mut g, "SCR_TELEPORTATION", 0);
    submit(&mut g, Command::Read { item: Some(s), target: None, text: None });
    let wall = crate::geom::Pos::all().find(|p| g.lvl().terrain(*p).is_wall()).expect("a wall");
    let out = choose(&mut g, Choice::Pos(wall)).unwrap();
    assert!(said(&out, "Sorry..."), "{:?}", messages(&out));
    assert!(said(&out, "You materialize in "), "{:?}", messages(&out));
}

#[test]
fn uncursed_teleport_without_control_stays_on_the_level() {
    let mut g = arena("Wizard", &["-----------", "|.........|", "|...@.....|", "|.........|", "-----------"]);
    let from = g.here();
    let s = give(&mut g, "SCR_TELEPORTATION", 0);
    let out = submit(&mut g, Command::Read { item: Some(s), target: None, text: None });
    assert!(!matches!(out.state, TurnState::NeedChoice(_)), "{:?}", out.state);
    assert_eq!(g.here(), from);
    assert!(said(&out, "You materialize in "), "{:?}", messages(&out));
}

fn cloak_poly(form: &str) -> Game {
    let (mut g, _) = start_play(8, "Wizard", "human");
    let cloak = g.w.hero.equipment.cloak.expect("Wizard starts with a cloak");
    let potion = g
        .w
        .hero
        .inventory
        .iter()
        .copied()
        .find(|o| g.is_kind(*o, "POT_POLYMORPH") && g.obj(*o).is_some_and(|x| x.buc == Buc::Blessed))
        .expect("seed 8 blessed polymorph");
    let out = submit(&mut g, Command::Quaff(Some(potion)));
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text.starts_with("Become what kind of monster?")), "{:?}", out.state);
    let out = choose(&mut g, Choice::Text(form.into())).unwrap();
    assert!(said(&out, "The clasp on your cloak breaks open!"), "{:?}", messages(&out));
    assert_ne!(g.w.hero.equipment.cloak, Some(cloak));
    assert!(g.obj(cloak).is_some(), "the cloak is dropped, not destroyed");
    g
}

#[test]
fn stone_golem_poly_drops_the_cloak() {
    let g = cloak_poly("stone golem");
    assert_eq!(g.cat.monster(g.hero().polymorph.as_ref().unwrap().kind).id, "STONE_GOLEM");
}

#[test]
fn ogre_poly_drops_the_cloak() {
    let g = cloak_poly("ogre");
    assert_eq!(g.cat.monster(g.hero().polymorph.as_ref().unwrap().kind).id, "OGRE");
}

const SHOP_MAP: &[&str] = &["-------", "|.....|", "|.....|", "|.....|", "---+---", "   .   ", "   @   "];

fn shop_arena() -> (Game, MonsterId) {
    let mut g = arena("Valkyrie", SHOP_MAP);
    g.lvl_mut().flags.no_monster_generation = true;
    let (a, b) = (at(1, 1), at(5, 3));
    let idx = g.lvl().rooms.len();
    g.lvl_mut().rooms.push(Room { lx: a.x, ly: a.y, hx: b.x, hy: b.y, lit: true, kind: RoomKind::Ordinary, doors: vec![at(3, 4)], ..Default::default() });
    for y in a.y..=b.y {
        for x in a.x..=b.x {
            g.lvl_mut().cells.get_mut(crate::geom::Pos::new(x, y)).unwrap().room = Some(idx as u8);
        }
    }
    g.lvl_mut().set_terrain(at(3, 4), Terrain::Door(crate::world::DoorState::NoDoor));
    assert!(g.make_shop(idx, ShopKind::General));
    for o in g.lvl().objects.iter().flat_map(|(_, v)| v.clone()).collect::<Vec<_>>() {
        g.destroy_object(o);
    }
    let keeper = g.lvl().rooms[idx].keeper.unwrap();
    g.update_vision();
    (g, keeper)
}

fn rob_the_shop(g: &mut Game) {
    let inside = at(1, 1);
    let d = g.make_object(g.kind_of("DAGGER"), false);
    g.place_here(d, inside);
    g.w.hero.pos = inside;
    submit(g, Command::PickUp(Some(vec![d])));
    g.w.hero.hp = 80;
    g.w.hero.hpmax = 80;
    g.hero_crossed(inside, at(3, 6));
    g.w.hero.pos = at(3, 6);
    g.update_vision();
}

#[test]
fn walk_out_robbery_does_not_say_the_shopkeeper_gets_angry() {
    let (mut g, keeper) = shop_arena();
    rob_the_shop(&mut g);
    assert!(g.message_log().iter().any(|m| m == "You escaped the shop without paying!"), "{:?}", g.message_log());
    assert!(g.message_log().iter().any(|m| m.starts_with("You stole")), "{:?}", g.message_log());
    assert!(g.mon(keeper).unwrap().shopkeeper().unwrap().angry);
    assert!(!g.message_log().iter().any(|m| m.contains("gets angry!")), "{:?}", g.message_log());
}

#[test]
fn pay_when_the_shopkeeper_is_visible_but_not_adjacent() {
    let (mut g, keeper) = shop_arena();
    rob_the_shop(&mut g);
    let name = g.keeper_name(keeper);
    assert!(g.can_see_monster(keeper), "the keeper should still be in view");
    assert!(g.mon(keeper).unwrap().pos.dist(g.w.hero.pos) > 1);
    let out = submit(&mut g, Command::Pay);
    assert!(said(&out, &format!("{name} is not near enough to receive your payment.")), "{:?}", messages(&out));
    assert!(!said(&out, "no shopkeeper here"), "{:?}", messages(&out));
}

#[test]
fn wand_polymorph_is_silent_when_the_species_does_not_change() {
    let mut g = arena("Wizard", &["-------", "|.@...|", "-------"]);
    let bug = g.cat.monster_id("GRID_BUG").unwrap();
    for k in g.cat.monster_kinds().collect::<Vec<_>>() {
        if k != bug {
            g.genocide(k);
        }
    }
    let id = g
        .make_monster(bug, at(3, 1), MakeOpts { peaceful: Some(false), asleep: Some(false), no_items: true, group: false, no_wait: true })
        .unwrap();
    g.update_vision();
    let wand = give(&mut g, "WAN_POLYMORPH", 8);
    for _ in 0..30 {
        if g.mon(id).is_none() {
            break;
        }
        let out = submit(&mut g, Command::Zap { item: Some(wand), aim: Some(Aim::Dir(Dir::E)), text: None });
        if g.mon(id).is_some_and(|m| m.kind == bug) && !said(&out, "shudders!") {
            assert!(!said(&out, "turns into a grid bug"), "{:?}", messages(&out));
            assert!(!g.message_log().iter().any(|m| m.contains("turns into a grid bug")), "{:?}", g.message_log());
            return;
        }
        if g.obj(wand).is_none_or(|o| o.spe <= 0) {
            break;
        }
    }
    panic!("never observed a same-species polymorph: {:?}", g.message_log());
}

fn add_room(g: &mut Game, (lx, ly): (i32, i32), (hx, hy): (i32, i32), doors: Vec<crate::geom::Pos>) -> usize {
    let (a, b) = (at(lx, ly), at(hx, hy));
    let lvl = g.lvl_mut();
    let idx = lvl.rooms.len();
    lvl.rooms.push(Room { lx: a.x, ly: a.y, hx: b.x, hy: b.y, lit: true, kind: RoomKind::Ordinary, doors, ..Default::default() });
    for y in a.y..=b.y {
        for x in a.x..=b.x {
            if let Some(c) = lvl.cells.get_mut(crate::geom::Pos::new(x, y)) {
                c.room = Some(idx as u8);
            }
        }
    }
    idx
}

fn shop_game() -> (Game, MonsterId) {
    let mut g = arena("Valkyrie", &["-------", "|.....|", "|.....|", "|.....|", "|.....|", "---+---", "   .   ", "   @   "]);
    let room = add_room(&mut g, (1, 1), (5, 4), vec![at(3, 5)]);
    g.lvl_mut().set_terrain(at(3, 5), Terrain::Door(crate::world::DoorState::NoDoor));
    assert!(g.make_shop(room, ShopKind::General));
    let keeper = g.lvl().rooms[room].keeper.unwrap();
    g.update_vision();
    (g, keeper)
}

#[test]
fn object_detection_says_detect() {
    let mut g = arena("Wizard", &["-----", "|.@.|", "-----"]);
    let k = g.kind_of("DAGGER");
    let dagger = g.make_object(k, false);
    g.place_here(dagger, at(3, 1));
    let o = give(&mut g, "POT_OBJECT_DETECTION", 0);
    let out = submit(&mut g, Command::Quaff(Some(o)));
    assert!(said(&out, "You detect the presence of objects."), "{:?}", messages(&out));
    assert!(!said(&out, "You sense the presence of objects."), "{:?}", messages(&out));
}

#[test]
fn blank_paper_is_an_unlabeled_scroll() {
    let mut g = arena("Wizard", &["-----", "|.@.|", "-----"]);
    let paper = give(&mut g, "SCR_BLANK_PAPER", 0);
    if let Some(o) = g.obj_mut(paper) {
        o.known = false;
        o.desc_known = true;
    }
    let name = g.doname(paper);
    assert!(name.contains("unlabeled scroll"), "{name}");
    assert!(!name.contains("labeled unlabeled"), "{name}");
}

#[test]
fn fruit_juice_uses_the_fruit_name() {
    let mut g = arena("Wizard", &["-----", "|.@.|", "-----"]);
    let o = give(&mut g, "POT_FRUIT_JUICE", 0);
    let out = submit(&mut g, Command::Quaff(Some(o)));
    assert!(said(&out, "This tastes like slime mold juice."), "{:?}", messages(&out));
}

#[test]
fn hallucinated_see_invisible_tastes_like_a_beverage() {
    let mut g = arena("Wizard", &["-----", "|.@.|", "-----"]);
    g.w.hero.props.add_timeout(nethack_content::Property::Halluc, 20);
    let o = give(&mut g, "POT_SEE_INVISIBLE", 0);
    let out = submit(&mut g, Command::Quaff(Some(o)));
    assert!(said(&out, "This tastes like 10% real slime mold juice all-natural beverage."), "{:?}", messages(&out));
}

#[test]
fn food_poisoning_death_is_poisoned_by_the_rotted_corpse() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    g.make_sick(2, true, crate::hero::SICK_VOMITABLE);
    g.set_sick_cause("rotted newt corpse");
    *g.w.hero.attr_mut(nethack_content::Attribute::Con) = 0;
    for _ in 0..8 {
        if g.is_over() {
            break;
        }
        submit(&mut g, Command::Search);
    }
    assert!(g.is_over(), "{:?}", g.message_log());
    let cause = match &g.w.state {
        TurnState::GameOver(e) => e.cause.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(cause, "poisoned by a rotted newt corpse");
}

#[test]
fn too_soon_prayer_does_not_block_damage() {
    let mut g = arena("Valkyrie", &["-----", "|...|", "|.@.|", "|...|", "-----"]);
    g.w.hero.prayer_timeout = 1000;
    g.w.hero.hp = 8;
    g.w.hero.hpmax = 16;
    let kobold = g.cat.monster_id("KOBOLD").unwrap();
    g.make_monster(kobold, at(2, 1), MakeOpts { peaceful: Some(false), asleep: Some(false), no_items: true, group: false, no_wait: true }).unwrap();
    g.update_vision();
    submit(&mut g, Command::Pray);
    let out = choose(&mut g, Choice::Yes).unwrap();
    assert!(!said(&out, "You are unharmed."), "{:?}", messages(&out));
    assert!(!said(&out, "shimmering light"), "{:?}", messages(&out));
    assert!(g.hero().hp < 8 || g.is_over(), "hp {} {:?}", g.hero().hp, messages(&out));
}

#[test]
fn successful_prayer_makes_monsters_pull_back() {
    let mut g = arena("Valkyrie", &["-----", "|...|", "|.@.|", "|...|", "-----"]);
    g.w.hero.hp = 1;
    g.w.hero.prayer_timeout = 0;
    g.w.hero.alignment_record = 10;
    let kobold = g.cat.monster_id("KOBOLD").unwrap();
    g.make_monster(kobold, at(2, 1), MakeOpts { peaceful: Some(false), asleep: Some(false), no_items: true, group: false, no_wait: true }).unwrap();
    g.update_vision();
    submit(&mut g, Command::Pray);
    let out = choose(&mut g, Choice::Yes).unwrap();
    assert!(said(&out, "shimmering light"), "{:?}", messages(&out));
    assert!(g.message_log().iter().any(|m| m.contains("pulls back")), "{:?}", g.message_log());
    assert!(!g.is_over());
}

#[test]
fn temple_priest_stays_in_the_temple() {
    let mut g = arena("Valkyrie", &["-----------", "|.........|", "|.........|", "|...@.....|", "|.........|", "-----------"]);
    let room = add_room(&mut g, (1, 1), (9, 4), vec![]);
    g.make_priest(room, g.hero().alignment.value());
    let priest = g.temple_priest(room).unwrap();
    for _ in 0..40 {
        submit(&mut g, Command::Search);
        let pos = g.mon(priest).expect("priest").pos;
        assert!(g.lvl().rooms[room].contains(pos), "priest left the temple at {pos:?}");
    }
}

#[test]
fn temple_entry_without_the_priest_is_untended() {
    let mut g = arena("Valkyrie", &["-----------", "|.........|", "|.........|", "|...@.....|", "|.........|", "-----------"]);
    let room = add_room(&mut g, (1, 1), (9, 4), vec![]);
    g.lvl_mut().rooms[room].kind = RoomKind::Temple;
    g.make_priest(room, -1);
    let priest = g.temple_priest(room).unwrap();
    g.move_monster(priest, at(0, 0));
    g.enter_temple(room);
    let log = g.message_log();
    assert!(!log.iter().any(|m| m.contains("Pilgrim, you enter a sacred place!")), "{log:?}");
    assert!(!log.iter().any(|m| m.contains("intones:")), "{log:?}");
}

#[test]
fn unseen_temple_priest_is_a_nearby_voice() {
    let mut g = arena("Valkyrie", &["-----------", "|.........|", "|.........|", "|...@.....|", "|.........|", "-----------"]);
    let room = add_room(&mut g, (1, 1), (9, 4), vec![]);
    g.make_priest(room, g.hero().alignment.value());
    g.w.hero.props.add_timeout(nethack_content::Property::Blinded, 20);
    g.update_vision();
    g.enter_temple(room);
    assert!(g.message_log().iter().any(|m| m == "A nearby voice intones:"), "{:?}", g.message_log());
}

#[test]
fn chatting_a_priest_outside_the_temple_angers_them() {
    let mut g = arena("Valkyrie", &["-----------", "|.........|", "|.........|", "|...@.....|", "|.........|", "-----------"]);
    let room = add_room(&mut g, (1, 1), (9, 4), vec![]);
    g.make_priest(room, g.hero().alignment.value());
    let priest = g.temple_priest(room).unwrap();
    let outside = at(0, 0);
    g.move_monster(priest, outside);
    let spot = g.free_spot_near(outside).unwrap();
    g.w.hero.pos = spot;
    g.give_hero_gold(80);
    g.update_vision();
    let dir = spot.dir_to(outside).unwrap();
    let out = submit(&mut g, Command::Chat(Some(dir)));
    assert!(!said(&out, "Donate"), "{:?}", messages(&out));
    assert!(!said(&out, "contribution"), "{:?}", messages(&out));
    assert!(messages(&out).iter().any(|m| m.contains("Thou wouldst have words") || m.contains("Talk?  Here is what") || m.contains("speak no longer")), "{:?}", messages(&out));
    assert!(!g.mon(priest).unwrap().peaceful);
}

#[test]
fn priest_donation_asks_how_much_and_can_be_refused() {
    let mut g = arena("Valkyrie", &["-----------", "|.........|", "|.........|", "|...@.....|", "|.........|", "-----------"]);
    let room = add_room(&mut g, (1, 1), (9, 4), vec![]);
    g.make_priest(room, g.hero().alignment.value());
    let priest = g.temple_priest(room).unwrap();
    let spot = g.free_spot_near(g.mon(priest).unwrap().pos).unwrap();
    g.w.hero.pos = spot;
    g.give_hero_gold(80);
    g.update_vision();
    let dir = spot.dir_to(g.mon(priest).unwrap().pos).unwrap();
    let out = submit(&mut g, Command::Chat(Some(dir)));
    assert!(said(&out, "asks you for a contribution for the temple."), "{:?}", messages(&out));
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text.starts_with("How much will you offer")), "{:?}", out.state);
    let out = choose(&mut g, Choice::Text("0".into())).unwrap();
    assert!(said(&out, "You refuse."), "{:?}", messages(&out));
    assert!(said(&out, "Thou shalt regret thine action!"), "{:?}", messages(&out));
}

#[test]
fn paying_with_no_gold_says_so() {
    let (mut g, _) = shop_game();
    let inside = at(1, 1);
    let k = g.kind_of("DAGGER");
    let d = g.make_object(k, false);
    g.place_here(d, inside);
    g.w.hero.pos = inside;
    submit(&mut g, Command::PickUp(Some(vec![d])));
    let out = submit(&mut g, Command::Pay);
    assert!(said(&out, "You have no gold or credit."), "{:?}", messages(&out));
    assert!(!said(&out, "Itemized billing?"), "{:?}", messages(&out));
    assert!(!said(&out, "Thank you for shopping"), "{:?}", messages(&out));
}

#[test]
fn unpaid_food_bill_says_for_it() {
    let (mut g, keeper) = shop_game();
    let inside = at(1, 1);
    let k = g.kind_of("FOOD_RATION");
    let food = g.make_object(k, false);
    g.place_here(food, inside);
    g.w.hero.pos = inside;
    submit(&mut g, Command::PickUp(Some(vec![food])));
    let held = *g.hero().inventory.iter().find(|o| g.is_kind(**o, "FOOD_RATION") && g.obj(**o).is_some_and(|x| x.unpaid)).unwrap();
    submit(&mut g, Command::Eat(Some(held)));
    for _ in 0..20 {
        if g.w.occupation.is_none() {
            break;
        }
        submit(&mut g, Command::Rest);
    }
    let name = g.keeper_name(keeper);
    assert!(g.message_log().iter().any(|m| m.contains(&format!("You owe {name}")) && m.contains("for it!")), "{:?}", g.message_log());
}

#[test]
fn chat_price_quote_omits_for_sale() {
    let (mut g, _) = shop_game();
    let inside = at(2, 2);
    g.w.hero.pos = inside;
    let k = g.kind_of("DAGGER");
    let d = g.make_object(k, false);
    for x in g.lvl().objects_at(inside).to_vec() {
        g.detach_object(x);
    }
    g.place_here(d, inside);
    g.update_vision();
    let out = submit(&mut g, Command::Chat(None));
    assert!(said(&out, "price"), "{:?}", messages(&out));
    assert!(!said(&out, "for sale"), "{:?}", messages(&out));
}

#[test]
fn shop_thank_you_is_quoted_and_only_after_paying() {
    let (mut g, keeper) = shop_game();
    g.give_hero_gold(5000);
    let inside = at(1, 1);
    let k = g.kind_of("DAGGER");
    let d = g.make_object(k, false);
    g.place_here(d, inside);
    g.w.hero.pos = inside;
    submit(&mut g, Command::PickUp(Some(vec![d])));
    let out = submit(&mut g, Command::Pay);
    let name = g.keeper_name(keeper);
    assert!(said(&out, &format!("\"Thank you for shopping in {name}'s general store!\"")), "{:?}", messages(&out));
}

#[test]
fn too_soon_prayer_at_record_zero_says_arrogant() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    g.w.hero.alignment_record = 0;
    g.w.hero.god_anger = 0;
    g.w.hero.prayer_timeout = 300;
    let mut saw = false;
    for _ in 0..40 {
        g.w.hero.god_anger = 2;
        g.finish_prayer(0);
        if g.message_log().iter().any(|m| m.contains("Thou art arrogant")) {
            saw = true;
            break;
        }
        assert!(!g.message_log().iter().any(|m| m.contains("hast strayed from the path")), "{:?}", g.message_log());
    }
    assert!(saw, "{:?}", g.message_log());
}

#[test]
fn god_anger_curse_uses_malignant_aura() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let mut saw = false;
    for _ in 0..60 {
        g.w.hero.god_anger = 5;
        g.finish_prayer(1);
        let log = g.message_log();
        if log.iter().any(|m| m.contains("malignant aura") || m.contains("Thou hast angered me")) {
            assert!(!log.iter().any(|m| m.contains("need some help")), "{log:?}");
            saw = true;
            break;
        }
    }
    assert!(saw, "{:?}", g.message_log());
}

#[test]
fn partial_non_itemized_bill_does_not_thank() {
    let (mut g, keeper) = shop_game();
    let inside = at(1, 1);
    g.w.hero.pos = inside;
    let cheap = {
        let k = g.kind_of("DAGGER");
        let o = g.make_object(k, false);
        g.place_here(o, inside);
        o
    };
    let dear = {
        let k = g.kind_of("TWO_HANDED_SWORD");
        let o = g.make_object(k, false);
        g.place_here(o, inside);
        o
    };
    submit(&mut g, Command::PickUp(Some(vec![cheap, dear])));
    let cheap_price = g.unit_price(cheap);
    g.give_hero_gold(cheap_price);
    submit(&mut g, Command::Pay);
    let out = choose(&mut g, Choice::No).unwrap();
    let name = g.keeper_name(keeper);
    assert!(said(&out, "You bought") || g.message_log().iter().any(|m| m.starts_with("You bought")), "{:?}", messages(&out));
    assert!(g.message_log().iter().any(|m| m.contains("gold enough to pay")), "{:?}", g.message_log());
    assert!(!g.message_log().iter().any(|m| m.contains(&format!("Thank you for shopping in {name}"))), "{:?}", g.message_log());
}

#[test]
fn plunging_through_a_seen_hole() {
    let mut g = arena("Wizard", &["-----", "|.@.|", "-----"]);
    g.w.hero.hp = 80;
    g.w.hero.hpmax = 80;
    let hole = at(2, 1);
    g.place_trap(TrapKind::Hole, hole);
    if let Some(t) = g.lvl_mut().trap_at_mut(hole) {
        t.seen = true;
    }
    g.w.hero.pos = hole;
    let from = g.here();
    let out = submit(&mut g, Command::GoDown);
    assert!(!said(&out, "You can't go down here."), "{:?}", messages(&out));
    assert!(!said(&out, "There's a gaping hole under you!"), "{:?}", messages(&out));
    assert_ne!(g.here(), from, "the plunge should drop the hero");
}

#[test]
fn a_hole_keeps_the_destination_rolled_when_it_was_made() {
    let mut g = arena("Wizard", &["-----", "|.@.|", "-----"]);
    g.w.hero.hp = 80;
    g.w.hero.hpmax = 80;
    let hole = g.w.hero.pos;
    g.place_trap(TrapKind::Hole, hole);
    let stored = g.lvl().trap_at(hole).and_then(|t| t.fall_to).expect("hole destination");
    for _ in 0..40 {
        let _ = g.submit(Command::Rest);
    }
    assert_eq!(g.lvl().trap_at(hole).and_then(|t| t.fall_to), Some(stored), "resting must not reroll the landing");
    g.hero_plunge(hole);
    assert_eq!(g.here(), stored, "the fall uses the stored landing");
}

#[test]
fn wear_offers_a_carried_blindfold() {
    let mut g = arena("Wizard", &["-----", "|.@.|", "-----"]);
    let blindfold = give(&mut g, "BLINDFOLD", 0);
    let out = submit(&mut g, Command::Wear(None));
    assert!(!said(&out, "You don't have anything to wear."), "{:?}", messages(&out));
    let TurnState::NeedChoice(p) = &out.state else { panic!("expected a wear menu {:?}", messages(&out)) };
    let PromptKind::Item { options } = &p.kind else { panic!("expected item options") };
    assert!(options.iter().any(|o| o.id == blindfold), "{options:?}");
    let out = choose(&mut g, Choice::Item(blindfold)).unwrap();
    assert!(said(&out, "You can't see any more."), "{:?}", messages(&out));
    assert_eq!(g.w.hero.equipment.blindfold, Some(blindfold));
}

#[test]
fn closing_a_door_while_blind_updates_memory() {
    let mut g = arena("Wizard", &["-----", "|.@'|", "-----"]);
    let door = at(3, 1);
    g.lvl_mut().set_terrain(door, Terrain::Door(crate::world::DoorState::Open));
    g.w.hero.props.add_timeout(nethack_content::Property::Blinded, 40);
    g.update_vision();
    g.lvl_mut().memory[door].terrain = Some(Terrain::Door(crate::world::DoorState::Open));
    let mut closed = false;
    for _ in 0..40 {
        if g.lvl().terrain(door) == Terrain::Door(crate::world::DoorState::Closed) {
            closed = true;
            break;
        }
        let out = submit(&mut g, Command::Close(Some(Dir::E)));
        if said(&out, "The door closes.") {
            closed = true;
            break;
        }
    }
    assert!(closed, "the door never closed");
    assert_eq!(g.lvl().terrain(door), Terrain::Door(crate::world::DoorState::Closed));
    assert_eq!(g.lvl().memory[door].terrain, Some(Terrain::Door(crate::world::DoorState::Closed)));
}

#[test]
fn opening_a_door_while_blind_updates_memory() {
    let mut g = arena("Wizard", &["-----", "|.@+|", "-----"]);
    let door = at(3, 1);
    g.lvl_mut().set_terrain(door, Terrain::Door(crate::world::DoorState::Closed));
    g.w.hero.props.add_timeout(nethack_content::Property::Blinded, 20);
    g.update_vision();
    g.lvl_mut().memory[door].terrain = Some(Terrain::Door(crate::world::DoorState::Closed));
    let out = submit(&mut g, Command::Open(Some(Dir::E)));
    assert!(said(&out, "The door opens.") || said(&out, "The door resists!"), "{:?}", messages(&out));
    if said(&out, "The door opens.") {
        assert_eq!(g.lvl().memory[door].terrain, Some(Terrain::Door(crate::world::DoorState::Open)));
    }
}

#[test]
fn rotten_food_blindness_uses_vanilla_duration() {
    let mut g = arena("Wizard", &["-----", "|.@.|", "-----"]);
    let mut blinded = false;
    for _ in 0..80 {
        g.w.hero.props.set_timeout(nethack_content::Property::Blinded, 0);
        g.rotten_effect();
        let t = g.w.hero.props.timed(nethack_content::Property::Blinded);
        if t > 0 {
            blinded = true;
            assert!((2..=20).contains(&t), "blind timeout {t}");
        }
    }
    assert!(blinded, "never rolled the blindness branch");
}

#[test]
fn magic_missile_kill_of_a_seen_kobold_is_not_duplicated() {
    let mut g = arena("Wizard", &["-------", "|.....|", "|..@..|", "|.....|", "-------"]);
    let kobold = g.cat.monster_id("KOBOLD").unwrap();
    for id in g.monsters_here() {
        g.delete_monster(id, false);
    }
    let m = g.make_monster(kobold, at(2, 2), MakeOpts { peaceful: Some(false), asleep: Some(false), no_items: true, group: false, no_wait: true }).expect("kobold");
    if let Some(mm) = g.mon_mut(m) {
        mm.hp = 1;
        mm.hpmax = 1;
    }
    g.update_vision();
    let wand = give(&mut g, "WAN_MAGIC_MISSILE", 8);
    let out = submit(&mut g, Command::Zap { item: Some(wand), aim: Some(Aim::Dir(Dir::W)), text: None });
    let kills: Vec<_> = messages(&out).into_iter().filter(|m| m.starts_with("You kill")).collect();
    if g.mon(m).is_none() {
        assert_eq!(kills, vec!["You kill the kobold!".to_string()], "{:?}", messages(&out));
    }
}

#[test]
fn poisoned_dart_trap_death_announces_and_ends() {
    let mut died = 0;
    for seed in 0..400 {
        let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
        g.w.rng = crate::rng::Rng::new(seed);
        g.w.hero.hp = 1;
        let east = g.hero().pos.step(Dir::E);
        g.lvl_mut().add_trap(TrapKind::Dart, east);
        let out = submit(&mut g, Command::Move(Dir::E));
        if !said(&out, "hit by") && !said(&out, "little dart") {
            continue;
        }
        if g.is_over() {
            died += 1;
            let msgs = messages(&out);
            assert!(said(&out, "You die...") || said(&out, "poison was deadly"), "seed {seed}: {msgs:?}");
            match &out.state {
                TurnState::GameOver(end) => {
                    assert!(end.cause.contains("dart") || end.cause.contains("poison"), "seed {seed}: {}", end.cause);
                }
                other => panic!("seed {seed}: {other:?} {msgs:?}"),
            }
            let _ = g.view();
            let _ = g.score_entry();
            assert_eq!(g.hero().hp, 0, "seed {seed}: dead hero HP should be 0");
        }
    }
    assert!(died > 0, "no dart-trap death in 400 seeds");
}

#[test]
fn real_level_one_dart_trap_death_still_returns_a_view() {
    let mut found = 0;
    for seed in 1..80 {
        let (mut g, _) = start_play(seed, "Valkyrie", "human");
        let traps: Vec<_> = g.lvl().traps.iter().filter(|t| t.kind == TrapKind::Dart).map(|t| t.pos).collect();
        if traps.is_empty() {
            continue;
        }
        found += 1;
        let trap = traps[0];
        // Stand next to the trap if possible, then step on.
        let stand = [Dir::E, Dir::W, Dir::N, Dir::S, Dir::NE, Dir::NW, Dir::SE, Dir::SW]
            .into_iter()
            .map(|d| (d, trap.step(d)))
            .find(|(_, p)| p.is_ok() && g.lvl().terrain(*p).is_walkable() && g.monster_at(*p).is_none());
        let Some((from_dir, stand_pos)) = stand else { continue };
        g.w.hero.pos = stand_pos;
        g.w.hero.hp = 1;
        g.update_vision();
        let step = match from_dir {
            Dir::E => Dir::W,
            Dir::W => Dir::E,
            Dir::N => Dir::S,
            Dir::S => Dir::N,
            Dir::NE => Dir::SW,
            Dir::NW => Dir::SE,
            Dir::SE => Dir::NW,
            Dir::SW => Dir::NE,
        };
        let out = g.submit(Command::Move(step)).expect("move onto dart trap");
        let _ = out.view.hero;
        if g.is_over() {
            assert!(g.score_entry().is_some());
            assert_eq!(g.hero().hp, 0);
            let msgs = messages(&out);
            assert!(
                msgs.iter().any(|m| m.contains("die") || m.contains("deadly") || m.contains("poison")),
                "seed {seed}: {msgs:?}"
            );
            return;
        }
    }
    panic!("no real level-1 dart death in seeds 1..80 (dart levels found: {found})");
}
