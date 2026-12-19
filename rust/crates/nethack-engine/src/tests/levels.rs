//! Special levels from the vanilla `dat/*.lua` scripts.

use std::sync::Arc;

use nethack_content::Catalog;

use super::*;
use crate::entity::MonsterRole;
use crate::game::default_data_dir;
use crate::world::{LevelKey, RoomKind};

fn vanilla(seed: u64, role: &str) -> Option<Game> {
    let dat = default_data_dir()?;
    let cfg = NewGame { seed, role: Some(role.into()), data_dir: Some(dat), pet: false, ..Default::default() };
    Some(Game::new(cfg, Arc::new(Catalog::builtin())).expect("new game").0)
}

fn special(g: &Game, base: &str) -> Option<LevelKey> {
    g.w.dungeon.find_special(base)
}

#[test]
fn every_special_level_script_runs() {
    let Some(mut g) = vanilla(3, "Valkyrie") else { return };
    let specials = g.w.dungeon.specials.clone();
    for (key, name) in &specials {
        g.ensure_level(*key);
        let lvl = g.level(*key).unwrap();
        assert_eq!(lvl.special.as_deref(), Some(name.as_str()), "{name} fell back: {:?}", g.w.flags.script_errors);
    }
    assert!(g.w.flags.script_errors.is_empty(), "{:#?}", g.w.flags.script_errors);
    assert!(specials.len() > 20, "{} specials", specials.len());
}

#[test]
fn several_seeds_and_roles_build_cleanly() {
    for (seed, role) in [(1, "Wizard"), (7, "Samurai"), (12, "Archeologist"), (20, "Priest"), (33, "Tourist")] {
        let Some(mut g) = vanilla(seed, role) else { return };
        for (key, _) in g.w.dungeon.specials.clone() {
            g.ensure_level(key);
        }
        // The Mines filler runs as a script too.
        let mines = g.w.dungeon.dungeon_named("The Gnomish Mines").unwrap();
        for l in 1..=3u8 {
            g.ensure_level(LevelKey::new(mines, l));
        }
        assert!(g.w.flags.script_errors.is_empty(), "seed {seed} {role}: {:#?}", g.w.flags.script_errors);
    }
}

#[test]
fn the_oracle_sits_among_fountains() {
    let Some(mut g) = vanilla(5, "Valkyrie") else { return };
    let key = special(&g, "oracle").unwrap();
    g.ensure_level(key);
    let lvl = g.level(key).unwrap();
    let oracle = g.w.monsters.iter().find(|(_, m)| m.level == key && g.cat.monster(m.kind).id == "ORACLE").map(|(_, m)| m.clone());
    let oracle = oracle.expect("the Oracle is there");
    assert!(oracle.peaceful);
    assert!(matches!(oracle.role, MonsterRole::Oracle));
    let fountains = oracle.pos.neighbors().filter(|p| lvl.terrain(*p) == Terrain::Fountain).count();
    assert_eq!(fountains, 4);
    assert!(lvl.rooms.iter().any(|r| r.kind == RoomKind::Delphi));
    assert!(lvl.stair(true).is_some() && lvl.stair(false).is_some());
}

#[test]
fn sokoban_is_premapped_with_boulders_and_pits() {
    let Some(mut g) = vanilla(9, "Valkyrie") else { return };
    let soko = g.w.dungeon.dungeon_named("Sokoban").unwrap();
    let entry = g.w.dungeon.info(soko).unwrap().entry;
    let key = LevelKey::new(soko, entry);
    g.ensure_level(key);
    let lvl = g.level(key).unwrap().clone();
    assert!(lvl.flags.sokoban && lvl.flags.no_teleport && lvl.flags.hard_floor);
    let boulders = Pos::all().filter(|p| lvl.objects_at(*p).iter().any(|o| g.is_kind(*o, "BOULDER"))).count();
    assert!(boulders >= 8, "{boulders} boulders");
    assert!(lvl.traps.iter().filter(|t| t.kind.is_pit() || t.kind.is_hole()).count() >= 5);
    assert!(Pos::all().filter(|p| lvl.memory[*p].terrain.is_some()).count() > 100, "premapped");
    let up = lvl.stair(true).expect("up stairs");
    assert!(up.dest.is_some());
    let (_, from) = lvl.branch.expect("the branch stairs back to the Oracle level");
    assert_eq!(from.dungeon, 0);
}

#[test]
fn minetown_has_shops_and_a_temple() {
    let Some(mut g) = vanilla(14, "Valkyrie") else { return };
    let key = special(&g, "minetn").unwrap();
    g.ensure_level(key);
    let lvl = g.level(key).unwrap();
    let shops = lvl.rooms.iter().filter(|r| matches!(r.kind, RoomKind::Shop(_))).count();
    let temples = lvl.rooms.iter().filter(|r| r.kind == RoomKind::Temple).count();
    // Orcish Town has dead shopkeepers and no priest; every other town has both.
    if lvl.special.as_deref() != Some("minetn-1") {
        assert!(shops > 0, "{:?}", lvl.special);
        assert!(temples > 0, "{:?}", lvl.special);
        let keepers = g.w.monsters.iter().filter(|(_, m)| m.level == key && m.is_shopkeeper()).count();
        assert!(keepers > 0);
    }
    assert!(!lvl.altars.is_empty());
}

#[test]
fn quest_portal_leads_home_to_the_leader() {
    let Some(mut g) = vanilla(6, "Valkyrie") else { return };
    let quest = g.w.dungeon.dungeon_named("The Quest").unwrap();
    let portal = g.w.dungeon.branches.iter().find(|b| b.to.dungeon == quest).unwrap().clone();
    g.ensure_level(portal.from);
    let (spot, dest) = g.level(portal.from).unwrap().branch.expect("magic portal on the fork level");
    assert_eq!(dest, portal.to);
    assert!(g.level(portal.from).unwrap().trap_at(spot).is_some_and(|t| t.kind == crate::world::TrapKind::MagicPortal));
    g.ensure_level(portal.to);
    let home = g.level(portal.to).unwrap();
    assert_eq!(home.special.as_deref(), Some("Val-strt"));
    let leader = g.w.monsters.iter().find(|(_, m)| m.level == portal.to && matches!(m.role, MonsterRole::QuestLeader));
    assert!(leader.is_some_and(|(_, m)| m.peaceful), "the Norn waits at home");
    assert!(home.branch.is_some(), "a portal back");
}

#[test]
fn the_quest_from_portal_to_bell() {
    let Some(mut g) = vanilla(6, "Valkyrie") else { return };
    let quest = g.w.dungeon.dungeon_named("The Quest").unwrap();
    let portal = g.w.dungeon.branches.iter().find(|b| b.to.dungeon == quest).unwrap().clone();
    g.ensure_level(portal.from);
    // Arrive through the portal.
    let from = portal.from;
    g.w.hero.level = from;
    g.change_level(portal.to, crate::action::Arrival::Portal { from });
    assert_eq!(g.here(), portal.to);
    let arrival = g.message_log().iter().find(|m| m.starts_with("You materialize at the base of a snowy hill.")).cloned();
    let arrival = arrival.expect("the Valkyrie firsttime text from quest.lua");
    assert!(arrival.contains(&g.cat.roles[g.hero().role].homebase), "{arrival}");
    assert!(!arrival.contains('%'), "codes are expanded: {arrival}");
    // Too weak: rejected and sent back through the portal.
    let leader = g.w.monsters.iter().find(|(_, m)| m.level == portal.to && matches!(m.role, MonsterRole::QuestLeader)).map(|(id, _)| id).unwrap();
    let spot = g.free_spot_near(g.mon(leader).unwrap().pos).unwrap();
    g.w.hero.pos = spot;
    g.update_vision();
    let dir = spot.dir_to(g.mon(leader).unwrap().pos).unwrap();
    submit(&mut g, Command::Chat(Some(dir)));
    assert_eq!(g.hero().quest, crate::hero::QuestStatus::Rejected);
    assert_eq!(g.here(), portal.from, "expelled to the Dungeons of Doom");
    // Ready now: assigned, and the stairs down open.
    g.change_level(portal.to, crate::action::Arrival::Portal { from: portal.from });
    let spot = g.free_spot_near(g.mon(leader).unwrap().pos).unwrap();
    g.w.hero.pos = spot;
    g.update_vision();
    g.w.hero.xlevel = 14;
    g.w.hero.alignment_record = 20;
    let dir = spot.dir_to(g.mon(leader).unwrap().pos).unwrap();
    submit(&mut g, Command::Chat(Some(dir)));
    assert_eq!(g.hero().quest, crate::hero::QuestStatus::Assigned);
    // The goal level holds the Orb of Fate.
    let goal = g.w.dungeon.find_special("Val-goal").unwrap();
    g.ensure_level(goal);
    let orb = g.cat.artifact_id("ORB_OF_FATE").unwrap();
    let on_goal = g.w.objects.iter().any(|(_, o)| o.artifact == Some(orb) && o.floor_pos().is_some_and(|(k, _)| k == goal));
    assert!(on_goal, "the artifact waits on the goal level");
    let nemesis = g.w.monsters.iter().find(|(_, m)| m.level == goal && matches!(m.role, MonsterRole::QuestNemesis)).map(|(_, m)| m.clone());
    let nemesis = nemesis.expect("the nemesis guards the goal");
    assert!(nemesis.inventory.iter().any(|o| g.is_kind(*o, "BELL_OF_OPENING")), "the nemesis carries the Bell");
    // Bring it home.
    let (id, _) = g.w.objects.iter().find(|(_, o)| o.artifact == Some(orb)).unwrap();
    g.give_hero(id);
    g.quest_event_artifact();
    assert_eq!(g.hero().quest, crate::hero::QuestStatus::ArtifactHeld);
    let spot = g.free_spot_near(g.mon(leader).unwrap().pos).unwrap();
    g.w.hero.pos = spot;
    g.update_vision();
    let dir = spot.dir_to(g.mon(leader).unwrap().pos).unwrap();
    submit(&mut g, Command::Chat(Some(dir)));
    assert_eq!(g.hero().quest, crate::hero::QuestStatus::Completed);
    assert!(!g.hero().inventory.iter().any(|o| g.is_kind(*o, "BELL_OF_OPENING")), "the leader has no Bell to give");
}

#[test]
fn the_quest_home_stairs_need_the_assignment() {
    let Some(mut g) = vanilla(6, "Valkyrie") else { return };
    let quest = g.w.dungeon.dungeon_named("The Quest").unwrap();
    let portal = g.w.dungeon.branches.iter().find(|b| b.to.dungeon == quest).unwrap().clone();
    g.ensure_level(portal.from);
    g.w.hero.level = portal.from;
    g.change_level(portal.to, crate::action::Arrival::Portal { from: portal.from });
    g.w.hero.pos = g.lvl().stair(false).unwrap().pos;
    let out = submit(&mut g, Command::GoDown);
    assert!(said(&out, "A mysterious force prevents you from descending."));
    g.w.hero.quest = crate::hero::QuestStatus::Assigned;
    submit(&mut g, Command::GoDown);
    assert_ne!(g.here(), portal.to);
}
