//! Movement, doors, vision, the speed clock, hunger, and stairs.

use nethack_content::Property;

use super::*;
use crate::command::{EndKind, TurnState};
use crate::geom::Dir;
use crate::gen::MakeOpts;

#[test]
fn step_moves_hero_and_takes_a_turn() {
    let mut g = arena("Valkyrie", &["-----", "|.@.|", "-----"]);
    let out = submit(&mut g, Command::Move(Dir::E));
    assert_eq!(g.hero().pos, at(3, 1));
    assert!(out.events.contains(&GameEvent::HeroMoved { from: at(2, 1), to: at(3, 1) }));
    assert_eq!(g.turn(), 2);
    assert_eq!(out.view.hero, at(3, 1));
}

#[test]
fn walls_cost_nothing() {
    let mut g = arena("Valkyrie", &["---", "|@|", "---"]);
    for d in Dir::ALL {
        let out = submit(&mut g, Command::Move(d));
        assert!(out.events.is_empty(), "{d:?}: {:?}", out.events);
    }
    assert_eq!(g.turn(), 1);
}

#[test]
fn walking_into_a_closed_door_opens_it() {
    let mut g = arena("Valkyrie", &["-----", "|.@+.", "-----"]);
    let mut opened = false;
    for _ in 0..20 {
        let out = submit(&mut g, Command::Move(Dir::E));
        if said(&out, "The door opens.") {
            opened = true;
            break;
        }
        assert!(said(&out, "The door is stuck."));
    }
    assert!(opened);
    assert_eq!(g.hero().pos, at(2, 1), "opening does not step through");
    submit(&mut g, Command::Move(Dir::E));
    assert_eq!(g.hero().pos, at(3, 1));
}

#[test]
fn locked_doors_and_doorway_diagonals() {
    let mut g = arena("Valkyrie", &["-----", "|..L.", "|.@.|", "-----"]);
    let out = submit(&mut g, Command::Move(Dir::NE));
    assert!(out.events.is_empty(), "no diagonal into a doorway");
    submit(&mut g, Command::Move(Dir::E));
    let out = submit(&mut g, Command::Move(Dir::N));
    assert!(said(&out, "This door is locked."));
    assert_eq!(g.hero().pos, at(3, 2));
}

#[test]
fn close_and_reopen() {
    let mut g = arena("Valkyrie", &["-----", "|.@'.", "-----"]);
    let mut closed = false;
    for _ in 0..20 {
        let out = submit(&mut g, Command::Close(Some(Dir::E)));
        if said(&out, "The door closes.") {
            closed = true;
            assert!(out.events.contains(&GameEvent::TerrainChanged { pos: at(3, 1), terrain: Terrain::Door(DoorState::Closed) }));
            break;
        }
    }
    assert!(closed);
    let out = submit(&mut g, Command::Close(Some(Dir::E)));
    assert!(said(&out, "This door is already closed."));
}

#[test]
fn boulders_move_until_blocked() {
    let mut g = arena("Valkyrie", &["------", "|@0..|", "------"]);
    g.lvl_mut().flags.no_monster_generation = true;
    let out = submit(&mut g, Command::Move(Dir::E));
    assert!(said(&out, "With great effort you move the boulder."));
    assert_eq!(g.hero().pos, at(2, 1));
    assert!(g.boulder_at(at(3, 1)).is_some());
    submit(&mut g, Command::Move(Dir::E));
    let out = submit(&mut g, Command::Move(Dir::E));
    assert!(said(&out, "You try to move the boulder, but in vain."));
    assert_eq!(g.hero().pos, at(3, 1));
}

#[test]
fn water_is_avoided() {
    let mut g = arena("Valkyrie", &["-----", "|@}.|", "-----"]);
    let out = submit(&mut g, Command::Move(Dir::E));
    assert!(said(&out, "You avoid stepping into the pool of water."));
    assert_eq!(g.hero().pos, at(1, 1));
    assert_eq!(g.turn(), 1);
}

#[test]
fn closed_door_hides_the_next_room() {
    let map = ["---------", "|.......|", "|..@+...|", "|.......|", "---------"];
    let mut g = arena("Valkyrie", &map);
    // The right-hand room is separated by a wall in column 4.
    for row in [1, 3] {
        g.lvl_mut().set_terrain(at(4, row), Terrain::Wall(WallKind::Vertical));
    }
    g.update_vision();
    let beyond = at(6, 2);
    assert!(!g.view().cell(beyond).unwrap().visible);
    assert_eq!(g.view().cell(beyond).unwrap().terrain, None, "never seen");
    loop {
        let out = submit(&mut g, Command::Open(Some(Dir::E)));
        if said(&out, "The door opens.") {
            let c = out.view.cell(beyond).unwrap();
            assert!(c.visible);
            assert_eq!(c.terrain, Some(Terrain::Room));
            break;
        }
    }
}

#[test]
fn dark_floor_is_seen_only_adjacent() {
    let mut g = arena("Valkyrie", &["-------", "|,,@,,|", "-------"]);
    let v = g.view();
    assert!(v.cell(at(4, 1)).unwrap().visible);
    assert!(!v.cell(at(5, 1)).unwrap().visible);
    submit(&mut g, Command::Move(Dir::E));
    let v = g.view();
    assert!(v.cell(at(5, 1)).unwrap().visible);
    assert_eq!(v.cell(at(2, 1)).unwrap().terrain, Some(Terrain::Room), "remembered");
    assert!(!v.cell(at(2, 1)).unwrap().visible);
}

#[test]
fn intrinsic_speed_gives_extra_moves() {
    let mut normal = arena("Valkyrie", &["---", "|@|", "---"]);
    let mut fast = arena("Valkyrie", &["---", "|@|", "---"]);
    fast.w.hero.props.intrinsic.insert(Property::Fast);
    for _ in 0..60 {
        submit(&mut normal, Command::Rest);
        submit(&mut fast, Command::Rest);
    }
    assert_eq!(normal.turn(), 61);
    assert!(fast.turn() < 55, "fast hero used {} turns for 60 moves", fast.turn());
}

#[test]
fn hunger_counts_down_and_warns() {
    let mut g = arena("Valkyrie", &["---", "|@|", "---"]);
    g.w.hero.nutrition = 152;
    let mut warned = false;
    for _ in 0..5 {
        let out = submit(&mut g, Command::Rest);
        warned |= said(&out, "You are beginning to feel hungry.");
    }
    assert!(warned);
    assert!(g.w.hero.nutrition <= 147);
    assert_eq!(g.view().status.hunger.as_deref(), Some("Hungry"));
}

#[test]
fn searching_finds_secret_doors() {
    let mut g = arena("Valkyrie", &["-----", "|.@S.", "-----"]);
    let mut found = false;
    for _ in 0..200 {
        let out = submit(&mut g, Command::Search);
        if said(&out, "You find a hidden door.") {
            found = true;
            break;
        }
    }
    assert!(found);
    assert_eq!(g.lvl().terrain(at(3, 1)), Terrain::Door(DoorState::Closed));
    assert_eq!(g.view().cell(at(3, 1)).unwrap().terrain, Some(Terrain::Door(DoorState::Closed)));
}

#[test]
fn pets_swap_places() {
    let mut g = arena("Valkyrie", &["------", "|.@..|", "------"]);
    let dog = g.cat.monster_id("LITTLE_DOG").unwrap();
    let id = g.make_monster(dog, at(3, 1), MakeOpts::quiet()).unwrap();
    g.mon_mut(id).unwrap().tame = Some(10);
    g.update_vision();
    let out = submit(&mut g, Command::Move(Dir::E));
    assert!(said(&out, "You swap places with your little dog."), "{:?}", messages(&out));
    assert_eq!(g.hero().pos, at(3, 1));
    assert!(out.events.contains(&GameEvent::MonsterMoved { id, from: at(3, 1), to: at(2, 1) }));
}

#[test]
fn peaceful_monsters_need_confirmation() {
    let mut g = arena("Valkyrie", &["------", "|.@..|", "------"]);
    let kind = g.cat.monster_id("NEWT").unwrap();
    let id = g.make_monster(kind, at(3, 1), MakeOpts { peaceful: Some(true), ..MakeOpts::quiet() }).unwrap();
    g.update_vision();
    let out = submit(&mut g, Command::Move(Dir::E));
    let TurnState::NeedChoice(p) = &out.state else { panic!("expected confirmation") };
    assert_eq!(p.text, "Really attack the newt?");
    let out = choose(&mut g, Choice::No).unwrap();
    assert!(said(&out, "Never mind."));
    assert_eq!(g.turn(), 1);
    assert!(g.mon(id).is_some());
}

#[test]
fn stairs_connect_levels_and_pets_follow() {
    let (mut g, _) = new_game(11, "Valkyrie", true);
    let start = g.here();
    let down = g.lvl().stair(false).unwrap().pos;
    let pet = g.monsters_here().into_iter().find(|m| g.mon(*m).unwrap().is_tame()).unwrap();
    g.w.hero.pos = down;
    let spot = g.free_spot_near(down).unwrap();
    g.move_monster(pet, spot);

    let out = submit(&mut g, Command::GoDown);
    let below = g.here();
    assert_ne!(below, start);
    assert!(out.events.contains(&GameEvent::LevelChanged { from: start, to: below }));
    let up = g.lvl().stair(true).unwrap();
    assert_eq!(g.hero().pos, up.pos);
    assert_eq!(up.dest, Some(start));
    assert_eq!(g.mon(pet).unwrap().level, below, "adjacent pet came along");
    assert_eq!(out.view.status.depth, 2);

    submit(&mut g, Command::GoUp);
    assert_eq!(g.here(), start);
    assert_eq!(g.hero().pos, down);
}

#[test]
fn stairs_only_where_they_are() {
    let mut g = arena("Valkyrie", &["---", "|@|", "---"]);
    let out = submit(&mut g, Command::GoDown);
    assert!(said(&out, "You can't go down here."));
    let out = submit(&mut g, Command::GoUp);
    assert!(said(&out, "You can't go up here."));
}

#[test]
fn leaving_the_dungeon_asks_then_ends_the_game() {
    let (mut g, _) = new_game(2, "Valkyrie", false);
    let out = submit(&mut g, Command::GoUp);
    let TurnState::NeedChoice(p) = &out.state else { panic!("expected confirmation") };
    assert!(p.text.starts_with("Beware, there will be no return!"));
    let out = choose(&mut g, Choice::Yes).unwrap();
    let TurnState::GameOver(end) = &out.state else { panic!("expected game over") };
    assert_eq!(end.kind, EndKind::Escaped);
    assert_eq!(g.submit(Command::Rest), Err(CommandError::GameOver));
}

#[test]
fn starving_ends_the_game() {
    let mut g = arena("Valkyrie", &["---", "|@|", "---"]);
    g.w.hero.nutrition = -(100 + 10 * g.w.hero.attr(nethack_content::Attribute::Con)) + 1;
    let mut over = false;
    for _ in 0..40 {
        let Ok(out) = g.submit(Command::Rest) else { break };
        if let TurnState::GameOver(end) = &out.state {
            assert_eq!(end.kind, EndKind::Died);
            over = true;
            break;
        }
    }
    assert!(over);
}
