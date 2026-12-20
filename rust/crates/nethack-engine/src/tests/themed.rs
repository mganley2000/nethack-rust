//! Themed rooms on ordinary levels (`dat/themerms.lua`), and the level
//! script calls behind them and the special levels: drawbridges, teleport
//! regions, exclusions, named portals, gas clouds, timers, buried objects,
//! and the instruments that play the castle tune.

use std::sync::Arc;

use nethack_content::{Catalog, MonsterClass};

use super::*;
use crate::action::Arrival;
use crate::command::{PromptKind, TurnState};
use crate::entity::{Buc, ObjLoc};
use crate::game::default_data_dir;
use crate::geom::{Aim, Dir};
use crate::gen::MakeOpts;
use crate::magic::zap::Source;
use crate::world::{EngraveKind, ExclusionKind, LevelKey, LevelTimerKind, RoomKind, ShopKind, TrapKind};

fn vanilla(seed: u64) -> Option<Game> {
    let dat = default_data_dir()?;
    let cfg = NewGame { seed, role: Some("Valkyrie".into()), data_dir: Some(dat), pet: false, ..Default::default() };
    Some(Game::new(cfg, Arc::new(Catalog::builtin())).expect("new game").0)
}

/// A game whose next ordinary levels favor one themed room or fill.
fn themed(seed: u64, room: Option<&str>, fill: Option<&str>) -> Option<Game> {
    let mut g = vanilla(seed)?;
    g.w.flags.wizard_mode = true;
    g.w.flags.theme_room = room.map(Into::into);
    g.w.flags.theme_fill = fill.map(Into::into);
    Some(g)
}

/// Main-dungeon levels below the first that no special level claims.
fn ordinary_levels(g: &Game) -> Vec<LevelKey> {
    (2..=7u8).map(|l| LevelKey::new(0, l)).filter(|k| g.w.dungeon.special(*k).is_none()).collect()
}

/// Make the ordinary levels and return the first one `found` accepts.
fn first_level<T>(g: &mut Game, found: impl Fn(&Game, LevelKey) -> Option<T>) -> Option<(LevelKey, T)> {
    for k in ordinary_levels(g) {
        g.ensure_level(k);
        assert!(g.w.flags.script_errors.is_empty(), "{:#?}", g.w.flags.script_errors);
        if let Some(t) = found(g, k) {
            return Some((k, t));
        }
    }
    None
}

fn visit(g: &mut Game, key: LevelKey, pos: Pos) {
    g.w.hero.level = key;
    g.w.hero.pos = pos;
    g.update_vision();
    g.events.clear();
}

fn give(g: &mut Game, kind: &str, spe: i32) -> ObjectId {
    let k = g.kind_of(kind);
    let o = g.make_object(k, false);
    if let Some(x) = g.obj_mut(o) {
        x.spe = spe;
        x.buc = Buc::Uncursed;
    }
    g.give_hero(o)
}

/// Can the down stairs be walked to from the up stairs, counting secret
/// doors and corridors as open?
fn stairs_connected(lvl: &Level) -> bool {
    let (Some(up), Some(down)) = (lvl.stair(true), lvl.stair(false)) else { return true };
    let open = |p: Pos| {
        let t = lvl.terrain(p);
        t.is_walkable() || matches!(t, Terrain::Door(_) | Terrain::SecretDoor | Terrain::SecretCorridor) || t.is_liquid()
    };
    let mut seen = vec![up.pos];
    let mut stack = vec![up.pos];
    while let Some(p) = stack.pop() {
        if p == down.pos {
            return true;
        }
        for q in p.neighbors() {
            if q.is_ok() && open(q) && !seen.contains(&q) {
                seen.push(q);
                stack.push(q);
            }
        }
    }
    false
}

#[test]
fn themed_rooms_make_the_ordinary_levels() {
    let mut themed_seen = 0;
    for seed in 1..=3 {
        let Some(mut g) = vanilla(seed) else { return };
        for k in ordinary_levels(&g) {
            g.ensure_level(k);
            let lvl = g.level(k).unwrap();
            assert!(g.w.flags.script_errors.is_empty(), "seed {seed}: {:#?}", g.w.flags.script_errors);
            let top = lvl.rooms.iter().filter(|r| r.parent.is_none()).count();
            assert!(top >= 3, "seed {seed} {k:?}: {top} rooms");
            assert!(lvl.stair(true).is_some() && lvl.stair(false).is_some(), "seed {seed} {k:?}: stairs");
            assert!(stairs_connected(lvl), "seed {seed} {k:?}: stairs not connected");
            themed_seen += lvl.rooms.iter().filter(|r| r.themed || r.irregular || r.unfilled || r.parent.is_some()).count();
        }
    }
    assert!(themed_seen > 0, "no themed rooms in any level");
}

#[test]
fn buried_treasure_has_a_burned_hint() {
    let Some(mut g) = themed(4, None, Some("Buried treasure")) else { return };
    let found = first_level(&mut g, |g, k| {
        let chest = g.w.objects.iter().find(|(_, o)| matches!(o.loc, ObjLoc::Buried { level, .. } if level == k) && g.cat.object(o.kind).id == "CHEST");
        chest.map(|(id, o)| match o.loc {
            ObjLoc::Buried { pos, .. } => (id, pos),
            _ => unreachable!(),
        })
    });
    let (key, (chest, at)) = found.expect("a buried chest");
    let lvl = g.level(key).unwrap();
    let points_here = |e: &crate::world::Engraving| {
        let (tx, ty) = (at.x - e.pos.x, at.y - e.pos.y);
        let mut want = String::from("Dig");
        if tx == 0 && ty == 0 {
            want.push_str(" here");
        }
        if tx != 0 {
            want.push_str(&format!(" {} {}", tx.abs(), if tx > 0 { "east" } else { "west" }));
        }
        if ty != 0 {
            want.push_str(&format!(" {} {}", ty.abs(), if ty > 0 { "south" } else { "north" }));
        }
        e.kind == EngraveKind::Burn && e.text == want
    };
    let hints: Vec<&str> = lvl.engravings.iter().map(|e| e.text.as_str()).collect();
    assert!(lvl.engravings.iter().any(points_here), "no engraving leads to {at:?}: {hints:?}");
    visit(&mut g, key, at);
    g.unearth_objects(at);
    assert!(matches!(g.obj(chest).unwrap().loc, ObjLoc::Floor { pos, .. } if pos == at));
}

#[test]
fn cloud_rooms_hold_lasting_fog() {
    let Some(mut g) = themed(5, None, Some("Cloud room")) else { return };
    let (key, _) = first_level(&mut g, |g, k| (!g.level(k).unwrap().clouds.is_empty()).then_some(())).expect("a cloud room");
    let lvl = g.level(key).unwrap();
    assert!(lvl.clouds.iter().all(|c| c.ttl < 0 && c.damage == 0));
    let fog = g.w.monsters.iter().filter(|(_, m)| m.level == key && g.cat.monster(m.kind).id == "FOG_CLOUD").count();
    assert!(fog > 0);
    let cell = lvl.clouds[0].cells[0];
    visit(&mut g, key, cell);
    for _ in 0..5 {
        g.gas_cloud_tick();
    }
    assert!(!g.lvl().clouds.is_empty(), "fog does not thin out");
}

#[test]
fn ice_rooms_melt_into_moat() {
    let Some(mut g) = themed(6, None, Some("Ice room")) else { return };
    let (key, ice) = first_level(&mut g, |g, k| Pos::all().find(|p| g.level(k).unwrap().terrain(*p) == Terrain::Ice)).expect("an ice room");
    let far = Pos::all().find(|p| g.level(key).unwrap().is_empty_floor(*p) && p.dist2(ice) > 4).unwrap();
    visit(&mut g, key, far);
    let turn = g.w.turn;
    g.lvl_mut().timers.push(crate::world::LevelTimer { turn, kind: LevelTimerKind::MeltIce(ice) });
    g.run_level_timers();
    assert_eq!(g.lvl().terrain(ice), Terrain::Moat);
}

#[test]
fn teleportation_hubs_have_fixed_destinations() {
    let Some(mut g) = themed(7, None, Some("Teleportation hub")) else { return };
    let found = first_level(&mut g, |g, k| g.level(k).unwrap().traps.iter().find(|t| t.kind == TrapKind::Teleport && t.dest.is_some()).cloned());
    let (key, trap) = found.expect("a teleportation hub");
    let dest = trap.dest.unwrap();
    assert!(trap.seen);
    assert_ne!(dest, trap.pos);
    assert_eq!(g.level(key).unwrap().terrain(dest), Terrain::Room);
    visit(&mut g, key, trap.pos);
    for _ in 0..20 {
        g.w.hero.pos = trap.pos;
        g.hero_trap(trap.pos);
        if g.hero().pos != trap.pos {
            break;
        }
    }
    assert_eq!(g.hero().pos, dest);
}

#[test]
fn water_vaults_are_sealed_and_excluded() {
    let mut found = None;
    for seed in 8..=12 {
        let Some(mut g) = themed(seed, Some("Water-surrounded vault"), None) else { return };
        if let Some((k, _)) = first_level(&mut g, |g, k| (!g.level(k).unwrap().exclusions.is_empty()).then_some(())) {
            found = Some((g, k));
            break;
        }
    }
    let (g, key) = found.expect("a water-surrounded vault");
    let lvl = g.level(key).unwrap();
    let zone = lvl.exclusions[0];
    assert_eq!(zone.kind, ExclusionKind::Teleport);
    assert!(lvl.rooms.iter().any(|r| r.unjoined && r.irregular && r.themed));
    let chests = Pos::all()
        .filter(|p| crate::world::level::within(*p, zone.lo, zone.hi))
        .flat_map(|p| lvl.objects_at(p).to_vec())
        .filter(|o| g.is_kind(*o, "CHEST"))
        .count();
    assert_eq!(chests, 4);
}

#[test]
fn twin_businesses_open_two_shops() {
    let mut found = false;
    for seed in 13..=16 {
        let Some(mut g) = themed(seed, Some("Twin businesses"), None) else { return };
        let hit = first_level(&mut g, |g, k| {
            let lvl = g.level(k).unwrap();
            assert!(lvl.rooms.iter().all(|r| !r.themed || !matches!(r.kind, RoomKind::Shop(_))), "a themed room became a shop");
            (0..lvl.rooms.len()).find(|p| {
                let kids: Vec<_> = lvl.rooms.iter().filter(|r| r.parent == Some(*p)).collect();
                let shops = kids.iter().filter(|r| matches!(r.kind, RoomKind::Shop(ShopKind::Weapons | ShopKind::Armor)) && r.keeper.is_some()).count();
                lvl.rooms[*p].themed && kids.len() == 2 && shops == 2
            })
        });
        if hit.is_some() {
            found = true;
            break;
        }
    }
    assert!(found, "no level had the twin shops, each with a keeper");
}

#[test]
fn buried_zombies_rise_on_time() {
    let Some(mut g) = themed(9, None, Some("Buried zombies")) else { return };
    let (key, _) = first_level(&mut g, |g, k| g.level(k).unwrap().timers.iter().any(|t| matches!(t.kind, LevelTimerKind::Zombify(_))).then_some(())).expect("buried zombies");
    let far = Pos::all().find(|p| g.level(key).unwrap().is_empty_floor(*p)).unwrap();
    visit(&mut g, key, far);
    let turn = g.w.turn;
    for t in g.lvl_mut().timers.iter_mut() {
        t.turn = turn;
    }
    g.run_level_timers();
    let zombies = g.monsters_here().into_iter().filter(|m| g.mon(*m).is_some_and(|x| g.cat.monster(x.kind).class == MonsterClass::Zombie)).count();
    assert!(zombies > 0);
}

/// The castle, emptied of its garrison so the hero can work in peace.
fn castle(seed: u64) -> Option<(Game, LevelKey)> {
    let mut g = vanilla(seed)?;
    let key = g.w.dungeon.find_special("castle")?;
    g.ensure_level(key);
    assert!(g.w.flags.script_errors.is_empty(), "{:#?}", g.w.flags.script_errors);
    let garrison: Vec<_> = g.w.monsters.iter().filter(|(_, m)| m.level == key).map(|(id, _)| id).collect();
    for m in garrison {
        g.delete_monster(m, false);
    }
    Some((g, key))
}

#[test]
fn the_castle_drawbridge_is_raised_and_obeys_the_tune() {
    let Some((mut g, key)) = castle(3) else { return };
    let d = *g.level(key).unwrap().drawbridges.first().expect("a drawbridge");
    let lvl = g.level(key).unwrap();
    assert_eq!(lvl.terrain(d.wall), Terrain::DrawbridgeWall);
    assert_eq!(lvl.terrain(d.span), Terrain::Moat);
    let stand = d.span.neighbors().find(|p| *p != d.wall && lvl.terrain(*p).is_walkable()).expect("ground by the bridge");
    visit(&mut g, key, stand);
    let flute = give(&mut g, "WOODEN_FLUTE", 0);
    let tune = g.w.flags.tune.clone();
    let wrong: String = format!("{}{}", &tune[1..], &tune[..1]);
    let wrong = if wrong == tune { tune.chars().map(|c| if c == 'A' { 'B' } else { 'A' }).collect() } else { wrong };
    let out = submit(&mut g, Command::Apply { item: Some(flute), aim: None, target: None });
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text == "Improvise?"));
    let out = choose(&mut g, Choice::No).unwrap();
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.kind == PromptKind::Text));
    let out = choose(&mut g, Choice::Text(wrong)).unwrap();
    assert!(said(&out, "You extract a strange sound from"), "{:?}", messages(&out));
    assert!(messages(&out).iter().any(|m| m.contains("gear") || m.contains("tumbler")), "{:?}", messages(&out));
    assert_eq!(g.lvl().terrain(d.wall), Terrain::DrawbridgeWall);
    submit(&mut g, Command::Apply { item: Some(flute), aim: None, target: None });
    choose(&mut g, Choice::No).unwrap();
    let out = choose(&mut g, Choice::Text(tune.to_lowercase())).unwrap();
    assert!(said(&out, "drawbridge"), "{:?}", messages(&out));
    assert_eq!(g.lvl().terrain(d.span), Terrain::Drawbridge);
    assert_eq!(g.lvl().terrain(d.wall), Terrain::Door(DoorState::NoDoor));
    assert_eq!(g.w.flags.heard_tune, 2);
    assert!(g.w.flags.opened_drawbridge);
    let out = submit(&mut g, Command::Apply { item: Some(flute), aim: None, target: None });
    assert!(matches!(&out.state, TurnState::NeedChoice(_)));
    choose(&mut g, Choice::No).unwrap();
    let out = choose(&mut g, Choice::Yes).unwrap();
    assert!(said(&out, "up!"), "the passtune raises it again: {:?}", messages(&out));
    assert_eq!(g.lvl().terrain(d.wall), Terrain::DrawbridgeWall);
}

#[test]
fn wands_open_and_wreck_the_drawbridge() {
    let Some((mut g, key)) = castle(4) else { return };
    let d = *g.level(key).unwrap().drawbridges.first().expect("a drawbridge");
    let (dx, dy) = (d.wall.x - d.span.x, d.wall.y - d.span.y);
    let lvl = g.level(key).unwrap();
    let stand = (1..6).map(|n| d.span.offset(-dx * n, -dy * n)).find(|p| lvl.terrain(*p).is_walkable() && !lvl.terrain(*p).is_liquid()).expect("a spot facing the bridge");
    visit(&mut g, key, stand);
    let dir = Dir::ALL.iter().copied().find(|x| x.delta() == (dx, dy)).unwrap();
    g.beam("OPENING", Aim::Dir(dir), Source::Wand);
    assert_eq!(g.lvl().terrain(d.span), Terrain::Drawbridge, "{:?}", g.events);
    g.beam("LOCKING", Aim::Dir(dir), Source::Wand);
    assert_eq!(g.lvl().terrain(d.wall), Terrain::DrawbridgeWall);
    g.beam("STRIKING", Aim::Dir(dir), Source::Wand);
    assert_eq!(g.lvl().terrain(d.span), Terrain::Moat);
    assert_eq!(g.lvl().terrain(d.wall), Terrain::Door(DoorState::NoDoor));
    assert!(g.lvl().drawbridges.is_empty());
}

#[test]
fn a_rising_drawbridge_dumps_a_monster_in_the_moat() {
    let Some((mut g, key)) = castle(5) else { return };
    let d = *g.level(key).unwrap().drawbridges.first().unwrap();
    let far = Pos::all().find(|p| g.level(key).unwrap().is_empty_floor(*p) && p.dist2(d.span) > 50).unwrap();
    visit(&mut g, key, far);
    g.open_drawbridge(d);
    let kind = g.cat.monster_id("JACKAL").unwrap();
    let jackal = g.make_monster(kind, d.span, MakeOpts { peaceful: Some(false), asleep: Some(true), group: false, no_items: true, no_wait: true }).unwrap();
    g.close_drawbridge(d);
    let gone = g.mon(jackal).is_none_or(|m| m.pos != d.span || m.level != key);
    assert!(gone, "the jackal drowned or jumped clear");
    assert_eq!(g.lvl().terrain(d.span), Terrain::Moat);
}

#[test]
fn teleport_regions_steer_arrivals() {
    let Some((mut g, key)) = castle(6) else { return };
    for _ in 0..10 {
        let down = g.random_arrival(key, false);
        assert!((1..=10).contains(&down.x), "arriving from above lands west: {down:?}");
        let up = g.random_arrival(key, true);
        assert!((69..=79).contains(&up.x), "arriving from below lands east: {up:?}");
    }
}

#[test]
fn fake_wizard_towers_have_portals_to_the_real_one() {
    let Some(mut g) = vanilla(3) else { return };
    let (Some(fake), Some(real)) = (g.w.dungeon.find_special("fakewiz1"), g.w.dungeon.find_special("wizard3")) else { return };
    g.ensure_level(fake);
    g.ensure_level(real);
    assert!(g.w.flags.script_errors.is_empty(), "{:#?}", g.w.flags.script_errors);
    let (portal, dest) = *g.level(fake).unwrap().portals.first().expect("a portal on fakewiz1");
    assert_eq!(dest, real);
    assert!(g.level(fake).unwrap().trap_at(portal).is_some_and(|t| t.kind == TrapKind::MagicPortal));
    let back = g.level(real).unwrap().portals.iter().find(|(_, k)| *k == fake).map(|(p, _)| *p).expect("a portal back");
    visit(&mut g, fake, portal);
    g.change_level(real, Arrival::Portal { from: fake });
    assert_eq!((g.here(), g.hero().pos), (real, back));
}

#[test]
fn exclusions_and_non_passwall_squares_come_from_scripts() {
    let Some(mut g) = vanilla(9) else { return };
    let soko = g.w.dungeon.dungeon_named("Sokoban").unwrap();
    let entry = LevelKey::new(soko, g.w.dungeon.info(soko).unwrap().entry);
    g.ensure_level(entry);
    assert!(g.level(entry).unwrap().exclusions.iter().any(|z| z.kind == ExclusionKind::MonsterGeneration));
    let Some(tower) = g.w.dungeon.find_special("wizard1") else { return };
    g.ensure_level(tower);
    assert!(Pos::all().any(|p| g.level(tower).unwrap().cells.get(p).is_some_and(|c| c.nopasswall)));
}

#[test]
fn a_magic_flute_lulls_and_a_drum_shakes_the_floor() {
    let mut g = arena("Valkyrie", &["-----------", "|.........|", "|....@....|", "|.........|", "|.........|", "-----------"]);
    let kind = g.cat.monster_id("NEWT").unwrap();
    let newt = g.make_monster(kind, at(6, 2), MakeOpts { peaceful: Some(false), asleep: Some(false), group: false, no_items: true, no_wait: true }).unwrap();
    let flute = give(&mut g, "MAGIC_FLUTE", 3);
    let out = submit(&mut g, Command::Apply { item: Some(flute), aim: None, target: None });
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text == "Improvise?"));
    let out = choose(&mut g, Choice::Yes).unwrap();
    assert!(said(&out, "soft"), "{:?}", messages(&out));
    assert!(g.mon(newt).is_some_and(|m| m.asleep || m.frozen > 0));
    assert_eq!(g.obj(flute).unwrap().spe, 2);
    g.w.hero.xlevel = 30;
    let drum = give(&mut g, "DRUM_OF_EARTHQUAKE", 2);
    let out = submit(&mut g, Command::Apply { item: Some(drum), aim: None, target: None });
    assert!(said(&out, "The entire dungeon is shaking around you!"), "{:?}", messages(&out));
    assert!(g.lvl().traps.iter().any(|t| t.kind == TrapKind::Pit));
}
