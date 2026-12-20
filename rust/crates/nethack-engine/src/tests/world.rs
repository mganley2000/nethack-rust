//! Traps, kicking, dungeon features, shops, temples, pets, polyself, and
//! monsters' special attacks.

use super::*;
use crate::command::{PromptKind, TurnState};
use crate::entity::{Buc, MonsterRole};
use crate::geom::Dir;
use crate::gen::MakeOpts;
use crate::hero::QuestStatus;
use crate::ids::MonsterId;
use crate::world::{Room, RoomKind, ShopKind, TrapKind};

const ROOM: &[&str] = &[
    "-----------",
    "|.........|",
    "|.........|",
    "|...@.....|",
    "|.........|",
    "-----------",
];

fn give(g: &mut Game, kind: &str) -> ObjectId {
    let k = g.kind_of(kind);
    let o = g.make_object(k, false);
    g.give_hero(o)
}

fn monster(g: &mut Game, species: &str, pos: Pos, peaceful: bool) -> MonsterId {
    let k = g.cat.monster_id(species).unwrap();
    let id = g.make_monster(k, pos, MakeOpts { peaceful: Some(peaceful), asleep: Some(false), no_items: true, group: false, no_wait: true }).unwrap();
    g.update_vision();
    id
}

/// Register the interior `lx..=hx, ly..=hy` of a drawn map as a room.
fn add_room(g: &mut Game, (lx, ly): (i32, i32), (hx, hy): (i32, i32), doors: Vec<Pos>) -> usize {
    let (a, b) = (at(lx, ly), at(hx, hy));
    let lvl = g.lvl_mut();
    let idx = lvl.rooms.len();
    lvl.rooms.push(Room { lx: a.x, ly: a.y, hx: b.x, hy: b.y, lit: true, kind: RoomKind::Ordinary, doors, ..Default::default() });
    for y in a.y..=b.y {
        for x in a.x..=b.x {
            if let Some(c) = lvl.cells.get_mut(Pos::new(x, y)) {
                c.room = Some(idx as u8);
            }
        }
    }
    idx
}

// ----- traps -----

#[test]
fn bear_traps_hold_the_hero() {
    let mut g = arena("Valkyrie", ROOM);
    let east = g.hero().pos.step(Dir::E);
    g.lvl_mut().add_trap(TrapKind::BearTrap, east);
    let out = submit(&mut g, Command::Move(Dir::E));
    assert!(said(&out, "A bear trap closes on your foot!"), "{:?}", messages(&out));
    let out = submit(&mut g, Command::Move(Dir::E));
    assert!(said(&out, "You cannot pull your foot out of the bear trap."));
    assert_eq!(g.hero().pos, east);
    assert!(g.view().cell(east).unwrap().trap.is_some(), "the trap is now known");
}

#[test]
fn trap_doors_drop_the_hero_deeper() {
    let Some(dat) = crate::game::default_data_dir() else { return };
    let cfg = NewGame { seed: 4, role: Some("Valkyrie".into()), data_dir: Some(dat), pet: false, ..Default::default() };
    let (mut g, _) = Game::new(cfg, std::sync::Arc::new(nethack_content::Catalog::builtin())).unwrap();
    let start = g.here();
    let spot = Dir::ALL.iter().map(|d| g.hero().pos.step(*d)).find(|p| g.lvl().is_empty_floor(*p)).unwrap();
    g.lvl_mut().add_trap(TrapKind::TrapDoor, spot);
    let dir = g.hero().pos.dir_to(spot).unwrap();
    let out = submit(&mut g, Command::Move(dir));
    assert!(said(&out, "A trap door opens up under you!"), "{:?}", messages(&out));
    assert!(g.depth() > 1);
    assert_ne!(g.here(), start);
}

#[test]
fn monsters_spring_traps() {
    let mut g = arena("Valkyrie", ROOM);
    let p = at(7, 1);
    let newt = monster(&mut g, "NEWT", p, false);
    g.lvl_mut().add_trap(TrapKind::Pit, p);
    g.monster_trap(newt);
    assert_eq!(g.mon(newt).unwrap().trapped, Some(TrapKind::Pit));
}

// ----- kicking -----

#[test]
fn kicking_doors_and_walls() {
    let mut g = arena("Valkyrie", &["-----", "|.@L.", "-----"]);
    let mut opened = false;
    for _ in 0..40 {
        let out = submit(&mut g, Command::Kick(Some(Dir::E)));
        if said(&out, "As you kick the door, it crashes open!") || said(&out, "As you kick the door, it shatters to pieces!") {
            opened = true;
            break;
        }
        assert!(said(&out, "Whammm!!") || said(&out, "Thwack!!"), "{:?}", messages(&out));
    }
    assert!(opened);
    let out = submit(&mut g, Command::Kick(Some(Dir::N)));
    assert!(said(&out, "Ouch!  That hurts!"));
}

// ----- engraving -----

#[test]
fn elbereth_scares_but_fighting_smudges_it() {
    let mut g = arena("Valkyrie", ROOM);
    let out = submit(&mut g, Command::Engrave { with: None, text: None });
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if matches!(p.kind, PromptKind::Menu { .. })));
    let out = choose(&mut g, Choice::Index('-' as usize)).unwrap();
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.kind == PromptKind::Text), "{:?}", out.state);
    assert!(said(&out, "You write in the dust with your fingertip."), "{:?}", messages(&out));
    choose(&mut g, Choice::Text("Elbereth".into())).unwrap();
    let here = g.w.hero.pos;
    // Dust garbles a letter in 25; settle the text so the scaring is what's tested.
    g.lvl_mut().engravings.iter_mut().find(|e| e.pos == here).expect("engraved").text = "Elbereth".into();
    assert!(g.hero_on_elbereth());
    let east = g.hero().pos.step(Dir::E);
    let jackal = monster(&mut g, "JACKAL", east, false);
    assert!(g.scared_by_elbereth(jackal));
    let watchman = monster(&mut g, "WATCHMAN", at(6, 1), false);
    assert!(!g.scared_by_elbereth(watchman), "@ humans ignore Elbereth");
    submit(&mut g, Command::Fight(Dir::E));
    assert!(!g.hero_on_elbereth(), "attacking while standing on it erases it");
}

// ----- fountains, thrones, altars -----

#[test]
fn drinking_from_fountains_asks_first() {
    let mut g = arena("Valkyrie", ROOM);
    let here = g.hero().pos;
    g.lvl_mut().set_terrain(here, Terrain::Fountain);
    let out = submit(&mut g, Command::Quaff(None));
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text == "Drink from the fountain?"));
    let out = choose(&mut g, Choice::Yes).unwrap();
    assert!(!messages(&out).is_empty());
}

#[test]
fn thrones_do_something_eventually() {
    let mut g = arena("Valkyrie", ROOM);
    let here = g.hero().pos;
    let mut special = false;
    for _ in 0..30 {
        g.lvl_mut().set_terrain(here, Terrain::Throne);
        let out = submit(&mut g, Command::Sit);
        if g.is_over() {
            return;
        }
        special |= !said(&out, "You feel somehow out of place...");
        if let TurnState::NeedChoice(p) = &out.state {
            // A wish or a genocide: thrones can grant both.
            assert!(p.kind == PromptKind::Text, "{}", p.text);
            g.submit(Command::Cancel).unwrap();
        }
    }
    assert!(special);
}

#[test]
fn altars_reveal_curses() {
    let mut g = arena("Valkyrie", ROOM);
    let here = g.hero().pos;
    g.lvl_mut().add_altar(here, 1);
    let dagger = give(&mut g, "DAGGER");
    g.obj_mut(dagger).unwrap().buc = Buc::Cursed;
    let out = submit(&mut g, Command::Drop(Some(dagger)));
    assert!(messages(&out).iter().any(|m| m.starts_with("There is a black flash as")), "{:?}", messages(&out));
    assert!(g.obj(dagger).unwrap().buc_known);
}

#[test]
fn sacrifice_on_a_coaligned_altar() {
    let mut g = arena("Valkyrie", ROOM);
    let here = g.hero().pos;
    let align = g.hero().alignment.value();
    g.lvl_mut().add_altar(here, align);
    g.w.hero.prayer_timeout = 100;
    let jackal = g.cat.monster_id("JACKAL").unwrap();
    let corpse = g.make_corpse(jackal, here);
    let out = submit(&mut g, Command::Offer(Some(corpse)));
    assert!(said(&out, "The jackal corpse is consumed in a flash of fire!"), "{:?}", messages(&out));
    assert!(g.hero().prayer_timeout < 100);
}

// ----- shops -----

const SHOP: &[&str] = &[
    "-------",
    "|.....|",
    "|.....|",
    "|.....|",
    "---+---",
    "   .   ",
    "   @   ",
];

fn shop_game() -> (Game, MonsterId) {
    let mut g = arena("Valkyrie", SHOP);
    let room = add_room(&mut g, (1, 1), (5, 3), vec![at(3, 4)]);
    g.lvl_mut().set_terrain(at(3, 4), Terrain::Door(crate::world::DoorState::NoDoor));
    assert!(g.make_shop(room, ShopKind::General));
    let keeper = g.lvl().rooms[room].keeper.unwrap();
    g.update_vision();
    (g, keeper)
}

#[test]
fn shopkeepers_greet_sell_and_buy() {
    let (mut g, keeper) = shop_game();
    let name = g.mon(keeper).unwrap().name.clone().unwrap();
    g.give_hero_gold(5000);
    submit(&mut g, Command::Move(Dir::N));
    submit(&mut g, Command::Move(Dir::N));
    assert_ne!(g.mon(keeper).unwrap().pos, at(3, 3), "a shopkeeper steps aside for customers");
    let out = submit(&mut g, Command::Move(Dir::N));
    assert_eq!(g.hero().pos, at(3, 3));
    assert!(g.message_log().iter().any(|m| m.contains(&format!(", Agent!  Welcome to {name}'s general store!\""))), "{:?}", messages(&out));
    let here = g.hero().pos;
    let goods = g.lvl().objects_at(here).first().copied().or_else(|| {
        let k = g.kind_of("DAGGER");
        let o = g.make_object(k, false);
        g.place_here(o, here);
        Some(o)
    });
    let item = goods.unwrap();
    assert!(g.sale_price(item).is_some());
    let out = submit(&mut g, Command::PickUp(Some(vec![item])));
    assert!(messages(&out).iter().any(|m| m.contains("zorkmids for this")), "{:?}", messages(&out));
    assert!(g.obj(item).map_or(true, |o| o.unpaid) || g.hero().inventory.iter().any(|o| g.obj(*o).unwrap().unpaid));
    let gold = g.hero_gold();
    let out = submit(&mut g, Command::Pay);
    assert!(messages(&out).iter().any(|m| m.starts_with("You bought")), "{:?}", messages(&out));
    assert!(g.hero_gold() < gold);
    assert!(!g.hero().inventory.iter().any(|o| g.obj(*o).unwrap().unpaid));

    // The square just inside the door is not for sale; sell from further in.
    let further = [at(1, 1), at(5, 1), at(1, 2), at(5, 2)].into_iter().find(|p| g.monster_at(*p).is_none()).unwrap();
    g.w.hero.pos = further;
    let sack = give(&mut g, "SACK");
    let out = submit(&mut g, Command::Drop(Some(sack)));
    let TurnState::NeedChoice(p) = &out.state else { panic!("expected an offer") };
    assert!(p.text.contains(&format!("{name} offers")), "{}", p.text);
    let gold = g.hero_gold();
    choose(&mut g, Choice::Yes).unwrap();
    assert!(g.hero_gold() > gold);

    // Declining an offer still drops the item, kept as the hero's own.
    let lamp = give(&mut g, "OIL_LAMP");
    submit(&mut g, Command::Drop(Some(lamp)));
    choose(&mut g, Choice::No).unwrap();
    assert!(!g.carried(lamp));
    assert!(g.obj(lamp).unwrap().no_charge);
    assert!(g.sale_price(lamp).is_none(), "not for sale");
}

#[test]
fn paying_several_unpaid_items_asks_itemized_billing() {
    let (mut g, _) = shop_game();
    g.give_hero_gold(5000);
    let spot = at(1, 1);
    g.w.hero.pos = spot;
    let dagger = {
        let k = g.kind_of("DAGGER");
        let o = g.make_object(k, false);
        g.place_here(o, spot);
        o
    };
    let dart = {
        let k = g.kind_of("DART");
        let o = g.make_object(k, false);
        g.place_here(o, spot);
        o
    };
    submit(&mut g, Command::PickUp(Some(vec![dagger, dart])));
    let unpaid: Vec<_> = g.hero().inventory.iter().copied().filter(|o| g.obj(*o).is_some_and(|x| x.unpaid)).collect();
    assert_eq!(unpaid.len(), 2, "two unpaid goods");
    let out = submit(&mut g, Command::Pay);
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text == "Itemized billing?"), "{:?}", messages(&out));
    let out = choose(&mut g, Choice::Yes).unwrap();
    let TurnState::NeedChoice(p) = &out.state else { panic!("expected a per-item Pay? {:?}", messages(&out)) };
    assert!(p.text.ends_with(" Pay?"), "{}", p.text);
    let first_name = p.text.clone();
    choose(&mut g, Choice::Yes).unwrap();
    let out = choose(&mut g, Choice::No).unwrap();
    assert!(!matches!(out.state, TurnState::NeedChoice(_)), "no more billed items");
    let still: Vec<_> = g.hero().inventory.iter().copied().filter(|o| g.obj(*o).is_some_and(|x| x.unpaid)).collect();
    assert_eq!(still.len(), 1, "skipping the second item leaves it unpaid");
    assert!(g.message_log().iter().any(|m| m.starts_with("You bought")), "{first_name}");
    assert!(g.message_log().iter().any(|m| m.contains("Thank you for shopping")), "{:?}", g.message_log());
}

#[test]
fn declining_itemized_billing_pays_everything() {
    let (mut g, _) = shop_game();
    g.give_hero_gold(5000);
    let spot = at(1, 1);
    g.w.hero.pos = spot;
    for kind in ["DAGGER", "DART"] {
        let k = g.kind_of(kind);
        let o = g.make_object(k, false);
        g.place_here(o, spot);
        submit(&mut g, Command::PickUp(Some(vec![o])));
    }
    let out = submit(&mut g, Command::Pay);
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text == "Itemized billing?"));
    let out = choose(&mut g, Choice::No).unwrap();
    assert!(said(&out, "You bought") && said(&out, "Thank you for shopping"), "{:?}", messages(&out));
    assert!(!g.hero().inventory.iter().any(|o| g.obj(*o).is_some_and(|x| x.unpaid)));
}

#[test]
fn shopkeepers_quote_prices_and_welcome_back() {
    let (mut g, keeper) = shop_game();
    let name = g.mon(keeper).unwrap().name.clone().unwrap();
    for _ in 0..3 {
        submit(&mut g, Command::Move(Dir::N));
    }
    let k = g.kind_of("DAGGER");
    let o = g.make_object(k, false);
    let here = g.hero().pos;
    for x in g.lvl().objects_at(here).to_vec() {
        g.detach_object(x);
    }
    g.place_here(o, here);
    let out = submit(&mut g, Command::Chat(None));
    assert!(said(&out, ", price ") && said(&out, " zorkmids"), "{:?}", messages(&out));
    submit(&mut g, Command::Move(Dir::S));
    submit(&mut g, Command::Move(Dir::S));
    let out = submit(&mut g, Command::Move(Dir::N));
    let back = submit(&mut g, Command::Move(Dir::N));
    let all: Vec<String> = messages(&out).into_iter().chain(messages(&back)).collect();
    assert!(all.iter().any(|m| m.contains(&format!("Welcome again to {name}'s general store!"))), "{all:?}");
}

#[test]
fn leaving_without_paying_angers_the_shopkeeper() {
    let (mut g, keeper) = shop_game();
    let inside = at(1, 1);
    let k = g.kind_of("DAGGER");
    let d = g.make_object(k, false);
    g.place_here(d, inside);
    g.w.hero.pos = inside;
    submit(&mut g, Command::PickUp(Some(vec![d])));
    g.hero_crossed(inside, at(3, 6));
    assert!(g.message_log().iter().any(|m| m == "You escaped the shop without paying!"));
    assert!(g.message_log().iter().any(|m| m.starts_with("You stole")));
    assert!(g.mon(keeper).unwrap().shopkeeper().unwrap().angry);
    assert!(!g.mon(keeper).unwrap().peaceful);
}

#[test]
fn walking_out_the_door_calls_the_kops_and_appeasing_sends_them_home() {
    let (mut g, keeper) = shop_game();
    let inside = at(3, 3);
    let k = g.kind_of("DAGGER");
    let d = g.make_object(k, false);
    g.place_here(d, inside);
    g.w.hero.pos = inside;
    submit(&mut g, Command::PickUp(Some(vec![d])));
    g.mon_mut(keeper).unwrap().frozen = 50;
    let away = at(5, 1);
    g.move_monster(keeper, away);
    let out = submit(&mut g, Command::Move(Dir::S));
    assert!(said(&out, "Please pay before leaving."), "{:?}", messages(&out));
    let out = submit(&mut g, Command::Move(Dir::S));
    assert!(said(&out, "An alarm sounds!") && said(&out, "The Keystone Kops appear!"), "{:?}", messages(&out));
    let kop = |g: &Game| g.monsters_here().into_iter().any(|m| g.cat.monster(g.mon(m).unwrap().kind).class == nethack_content::MonsterClass::Kop);
    assert!(kop(&g));
    assert!(g.mon(keeper).unwrap().shopkeeper().unwrap().following);
    g.give_hero_gold(1000);
    let next = g.mon(keeper).unwrap().pos;
    g.w.hero.pos = next.step(Dir::S);
    let out = submit(&mut g, Command::Pay);
    assert!(said(&out, "You try to appease"), "{:?}", messages(&out));
    assert!(!kop(&g), "the Kops go home");
    assert!(g.mon(keeper).unwrap().peaceful);
}

#[test]
fn credit_from_gold_and_sales() {
    let (mut g, keeper) = shop_game();
    let name = g.mon(keeper).unwrap().name.clone().unwrap();
    let spot = at(1, 1);
    g.w.hero.pos = spot;
    g.give_hero_gold(100);
    let gold = *g.hero().inventory.iter().find(|o| g.is_kind(**o, "GOLD_PIECE")).unwrap();
    let out = submit(&mut g, Command::Drop(Some(gold)));
    assert!(said(&out, "You have established 100 zorkmids credit."), "{:?}", messages(&out));
    // A shopkeeper without gold offers credit instead.
    let coins: Vec<_> = g.mon(keeper).unwrap().inventory.clone();
    for c in coins {
        g.destroy_object(c);
    }
    let sack = give(&mut g, "SACK");
    let out = submit(&mut g, Command::Drop(Some(sack)));
    assert!(said(&out, &format!("{name} cannot pay you at present.")), "{:?}", messages(&out));
    let out = choose(&mut g, Choice::Yes).unwrap();
    assert!(said(&out, "zorkmids in additional credit."), "{:?}", messages(&out));
    let credit = g.mon(keeper).unwrap().shopkeeper().unwrap().credit;
    assert!(credit > 100);
    // Credit pays for goods.
    let k = g.kind_of("DAGGER");
    let d = g.make_object(k, false);
    g.place_here(d, spot);
    submit(&mut g, Command::PickUp(Some(vec![d])));
    let out = submit(&mut g, Command::Pay);
    assert!(said(&out, "The price is deducted from your credit."), "{:?}", messages(&out));
    assert!(g.mon(keeper).unwrap().shopkeeper().unwrap().credit < credit);
}

#[test]
fn zapping_an_unpaid_wand_costs_a_fee() {
    let (mut g, keeper) = shop_game();
    let spot = at(1, 1);
    g.w.hero.pos = spot;
    let k = g.kind_of("WAN_LIGHT");
    let w = g.make_object(k, false);
    g.obj_mut(w).unwrap().spe = 10;
    g.place_here(w, spot);
    submit(&mut g, Command::PickUp(Some(vec![w])));
    let held = *g.hero().inventory.iter().find(|o| g.is_kind(**o, "WAN_LIGHT")).unwrap();
    let out = submit(&mut g, Command::Zap { item: Some(held), aim: None, text: None });
    assert!(said(&out, "Usage fee"), "{:?}", messages(&out));
    assert!(g.mon(keeper).unwrap().shopkeeper().unwrap().debit > 0);
}

// ----- vaults -----

const VAULT: &[&str] = &[
    "--------",
    "|......|",
    "--------",
    "----    ",
    "|@.|    ",
    "|..|    ",
    "----  ##",
];

fn vault_game() -> Game {
    let mut g = arena("Valkyrie", VAULT);
    let room = add_room(&mut g, (1, 4), (2, 5), vec![]);
    g.lvl_mut().rooms[room].kind = RoomKind::Vault;
    g.w.flags.vault_turns = 29;
    g
}

#[test]
fn a_vault_guard_leads_the_hero_out_once_the_gold_is_dropped() {
    let mut g = vault_game();
    g.give_hero_gold(250);
    let out = submit(&mut g, Command::Rest);
    assert!(said(&out, "Suddenly one of the Vault's guards enters!"), "{:?}", messages(&out));
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.kind == PromptKind::Text));
    let out = choose(&mut g, Choice::Text("Agent".into())).unwrap();
    assert!(said(&out, "\"I don't know you.\"") && said(&out, "\"Please drop that gold and follow me.\""), "{:?}", messages(&out));
    let guard = g.monsters_here().into_iter().find(|m| g.cat.monster(g.mon(*m).unwrap().kind).id == "GUARD").unwrap();
    let gold = *g.hero().inventory.iter().find(|o| g.is_kind(**o, "GOLD_PIECE")).unwrap();
    submit(&mut g, Command::Drop(Some(gold)));
    // Follow the guard out along the passage it digs.
    let mut dug = false;
    for _ in 0..40 {
        let Some(gp) = g.mon(guard).map(|m| m.pos) else { break };
        let hero = g.hero().pos;
        let step = hero.dir_to(gp).filter(|_| hero.dist(gp) > 1);
        match step {
            Some(d) => {
                submit(&mut g, Command::Move(d));
            }
            None => {
                submit(&mut g, Command::Rest);
            }
        }
        if let Some(crate::entity::MonsterRole::VaultGuard(s)) = g.mon(guard).map(|m| m.role.clone()) {
            dug |= s.fake.len() > 1;
            if g.mon(guard).unwrap().pos == s.goal {
                let goal = s.goal;
                g.w.hero.pos = goal.offset(1, 0);
                submit(&mut g, Command::Rest);
            }
        }
    }
    assert!(dug, "the guard dug a way out");
    assert!(g.mon(guard).is_none(), "and left once the hero was out");
    assert!(g.message_log().iter().any(|m| m == "Suddenly, the guard disappears."));
    assert!(g.mon(guard).is_none());
    // The passage closes from the vault end once the hero can't see it.
    g.w.hero.pos = at(1, 1);
    g.update_vision();
    for _ in 0..3 {
        submit(&mut g, Command::Rest);
    }
    assert_eq!(g.lvl().terrain(at(3, 4)), Terrain::Wall(crate::world::WallKind::Vertical), "the wall closes again");
    assert!(g.lvl().fake_corridor.is_empty());
}

#[test]
fn claiming_to_be_croesus_sends_the_guard_away() {
    let mut g = vault_game();
    submit(&mut g, Command::Rest);
    let out = choose(&mut g, Choice::Text("Croesus".into())).unwrap();
    assert!(said(&out, "Oh, yes, of course.  Sorry to have disturbed you."), "{:?}", messages(&out));
    assert!(!g.monsters_here().into_iter().any(|m| g.cat.monster(g.mon(m).unwrap().kind).id == "GUARD"));
}

#[test]
fn ordinary_levels_sometimes_have_sealed_vaults_of_gold() {
    let mut found = false;
    for seed in 0..12 {
        let (mut g, _) = crate::tests::new_game(seed, "Valkyrie", false);
        for level in 2..8 {
            let key = crate::world::LevelKey::new(0, level);
            g.ensure_level(key);
            let lvl = g.level(key).unwrap().clone();
            for r in lvl.rooms.iter().filter(|r| r.kind == RoomKind::Vault) {
                found = true;
                assert!(r.doors.is_empty(), "vaults are sealed");
                assert!(r.cells().all(|p| lvl.objects_at(p).iter().any(|o| g.is_kind(*o, "GOLD_PIECE"))), "every square has gold");
            }
        }
    }
    assert!(found);
}

// ----- special rooms -----

#[test]
fn nests_holes_halls_and_swamps() {
    let mut g = arena("Valkyrie", ROOM);
    let room = add_room(&mut g, (1, 1), (7, 3), vec![]);
    g.fill_zoo(room, RoomKind::CockatriceNest);
    let species: Vec<String> = g.monsters_here().into_iter().map(|m| g.cat.monster(g.mon(m).unwrap().kind).id.clone()).collect();
    assert!(!species.is_empty() && species.iter().all(|s| s == "COCKATRICE"), "{species:?}");
    for m in g.monsters_here() {
        g.delete_monster(m, false);
    }
    g.lvl_mut().rooms[room].kind = RoomKind::Ordinary;
    g.lvl_mut().stairs.clear();
    for _ in 0..20 {
        g.make_swamp();
        if g.lvl().rooms[room].kind == RoomKind::Swamp {
            break;
        }
    }
    assert_eq!(g.lvl().rooms[room].kind, RoomKind::Swamp);
    assert!(g.lvl().rooms[room].cells().any(|p| g.lvl().terrain(p) == Terrain::Pool), "a checkerboard of pools");
}

#[test]
fn using_up_unpaid_goods_runs_a_bill() {
    let (mut g, keeper) = shop_game();
    let inside = at(1, 1);
    let k = g.kind_of("POT_WATER");
    let p = g.make_object(k, false);
    g.place_here(p, inside);
    g.w.hero.pos = inside;
    submit(&mut g, Command::PickUp(Some(vec![p])));
    let held = *g.hero().inventory.iter().find(|o| g.is_kind(**o, "POT_WATER")).unwrap();
    submit(&mut g, Command::Quaff(Some(held)));
    assert!(g.mon(keeper).unwrap().shopkeeper().unwrap().debit > 0);
    assert!(g.message_log().iter().any(|m| m.starts_with("You owe")));
}

// ----- temples and the Oracle -----

#[test]
fn priests_reward_generous_donations() {
    let mut g = arena("Valkyrie", ROOM);
    let room = add_room(&mut g, (1, 1), (9, 4), vec![]);
    g.make_priest(room, g.hero().alignment.value());
    let priest = g.temple_priest(room).unwrap();
    let spot = g.free_spot_near(g.mon(priest).unwrap().pos).unwrap();
    g.w.hero.pos = spot;
    g.give_hero_gold(100_000);
    g.update_vision();
    let dir = spot.dir_to(g.mon(priest).unwrap().pos).unwrap();
    let out = submit(&mut g, Command::Chat(Some(dir)));
    assert!(said(&out, "asks you for a contribution for the temple."), "{:?}", messages(&out));
    assert!(matches!(&out.state, TurnState::NeedChoice(p) if p.text.starts_with("How much will you offer")), "{:?}", out.state);
    let out = choose(&mut g, Choice::Text("100000".into())).unwrap();
    assert!(said(&out, "\"Thou hast been rewarded for thy devotion.\"") || said(&out, "\"Selfless generosity is deeply appreciated.\""), "{:?}", messages(&out));
    assert!(g.hero().blessed_ac >= 1);
}

#[test]
fn the_oracle_takes_payment() {
    let mut g = arena("Valkyrie", ROOM);
    let east = g.hero().pos.step(Dir::E);
    monster(&mut g, "ORACLE", east, true);
    g.give_hero_gold(100);
    submit(&mut g, Command::Chat(Some(Dir::E)));
    let out = choose(&mut g, Choice::Yes).unwrap();
    assert!(said(&out, "True to her word, the Oracle says:"), "{:?}", messages(&out));
    assert_eq!(g.hero_gold(), 50);
    assert!(g.hero().exp >= 5);
}

#[test]
fn quest_leaders_check_readiness() {
    let mut g = arena("Valkyrie", ROOM);
    let east = g.hero().pos.step(Dir::E);
    let leader = monster(&mut g, "NORN", east, true);
    g.mon_mut(leader).unwrap().role = MonsterRole::QuestLeader;
    g.mon_mut(leader).unwrap().frozen = 100;
    let out = submit(&mut g, Command::Chat(Some(Dir::E)));
    assert!(messages(&out).iter().any(|m| m.contains("not yet ready")), "{:?}", messages(&out));
    assert_eq!(g.hero().quest, QuestStatus::Rejected);
    g.w.hero.xlevel = 14;
    g.w.hero.alignment_record = 20;
    let out = submit(&mut g, Command::Chat(Some(Dir::E)));
    assert_eq!(g.hero().quest, QuestStatus::Assigned, "{:?}", messages(&out));
}

// ----- pets -----

#[test]
fn pets_eat_food_they_stand_on() {
    let mut g = arena("Valkyrie", ROOM);
    let p = at(7, 1);
    let dog = monster(&mut g, "LITTLE_DOG", p, true);
    g.tame_monster(dog);
    let k = g.kind_of("TRIPE_RATION");
    let tripe = g.make_object(k, false);
    g.place_here(tripe, p);
    let before = g.mon(dog).unwrap().pet_food_turn;
    assert!(g.pet_eats_here(dog));
    assert!(g.obj(tripe).is_none());
    assert!(g.mon(dog).unwrap().pet_food_turn > before);
}

#[test]
fn starving_pets_get_confused_then_die() {
    let mut g = arena("Valkyrie", ROOM);
    let dog = monster(&mut g, "LITTLE_DOG", at(7, 1), true);
    g.tame_monster(dog);
    g.w.turn = 2000;
    g.mon_mut(dog).unwrap().pet_food_turn = 2000 - 600;
    g.pet_hunger_tick();
    assert!(g.message_log().iter().any(|m| m == "The little dog is confused from hunger."));
    g.mon_mut(dog).unwrap().pet_food_turn = 2000 - 800;
    g.pet_hunger_tick();
    assert!(g.mon(dog).is_none());
    assert!(g.message_log().iter().any(|m| m == "The little dog starves."));
}

#[test]
fn pets_grow_up_from_kills() {
    let mut g = arena("Valkyrie", ROOM);
    let kitten = monster(&mut g, "KITTEN", at(7, 1), true);
    g.tame_monster(kitten);
    let housecat = g.cat.monster_id("HOUSECAT").unwrap();
    for _ in 0..200 {
        let victim = monster(&mut g, "NEWT", at(8, 1), false);
        g.mon_mut(victim).unwrap().mlevel = 5;
        g.pet_grows_from_kill(kitten, victim);
        g.delete_monster(victim, false);
        if g.mon(kitten).unwrap().kind == housecat {
            assert!(g.message_log().iter().any(|m| m == "Your kitten grows up into a housecat."));
            return;
        }
    }
    panic!("the kitten never grew up");
}

#[test]
fn thrown_tripe_tames_domestic_dogs_only() {
    let mut g = arena("Valkyrie", ROOM);
    let dog = monster(&mut g, "LITTLE_DOG", at(7, 3), false);
    let tripe = give(&mut g, "TRIPE_RATION");
    let out = submit(&mut g, Command::Throw { item: Some(tripe), dir: Some(Dir::E) });
    assert!(said(&out, "The little dog devours a tripe ration."), "{:?}", messages(&out));
    assert!(g.mon(dog).unwrap().is_tame());
    let jackal = monster(&mut g, "JACKAL", at(7, 1), false);
    let tripe = give(&mut g, "TRIPE_RATION");
    g.w.hero.pos = at(4, 1);
    submit(&mut g, Command::Throw { item: Some(tripe), dir: Some(Dir::E) });
    assert!(g.mon(jackal).is_none_or(|m| !m.is_tame()), "jackals are not domestic");
}

// ----- special attacks and polyself -----

#[test]
fn floating_eyes_paralyze_those_who_hit_them() {
    let mut g = arena("Valkyrie", ROOM);
    g.w.hero.hpmax = 500;
    g.w.hero.hp = 500;
    for _ in 0..50 {
        let east = g.hero().pos.step(Dir::E);
        if g.monster_at(east).is_none() {
            let eye = monster(&mut g, "FLOATING_EYE", east, false);
            g.mon_mut(eye).unwrap().hp = 200;
            g.mon_mut(eye).unwrap().hpmax = 200;
        }
        let out = submit(&mut g, Command::Fight(Dir::E));
        if said(&out, "You are frozen by the floating eye's gaze!") {
            return;
        }
    }
    panic!("never frozen");
}

#[test]
fn dragons_breathe_from_a_distance() {
    let mut g = arena("Valkyrie", ROOM);
    g.w.hero.props.intrinsic.insert(nethack_content::Property::FireRes);
    g.w.hero.hpmax = 500;
    g.w.hero.hp = 500;
    let dragon = monster(&mut g, "RED_DRAGON", at(8, 3), false);
    for _ in 0..30 {
        g.mon_mut(dragon).unwrap().spec_cooldown = 0;
        if g.monster_ranged(dragon) {
            assert!(g.events.iter().any(|e| matches!(e, GameEvent::Ray { kind: crate::event::RayKind::Fire, .. })));
            assert!(g.message_log().iter().any(|m| m == "The red dragon breathes fire!"));
            return;
        }
    }
    panic!("the dragon never breathed");
}

#[test]
fn polyself_changes_form() {
    let mut g = arena("Valkyrie", ROOM);
    g.w.hero.attrs[nethack_content::Attribute::Con as usize] = 25;
    for _ in 0..30 {
        g.polyself();
        if g.hero().polymorph.is_some() {
            assert!(g.message_log().iter().any(|m| m.starts_with("You turn into")));
            g.rehumanize();
            assert!(g.hero().polymorph.is_none());
            return;
        }
    }
    panic!("never polymorphed");
}

#[test]
fn chatting_with_animals() {
    let mut g = arena("Valkyrie", ROOM);
    let east = g.hero().pos.step(Dir::E);
    let dog = monster(&mut g, "LITTLE_DOG", east, true);
    g.tame_monster(dog);
    let out = submit(&mut g, Command::Chat(Some(Dir::E)));
    assert!(said(&out, "The little dog barks."), "{:?}", messages(&out));
}

// ----- generation -----

#[test]
fn ordinary_levels_get_shops() {
    let Some(dat) = crate::game::default_data_dir() else { return };
    let mut shops = 0;
    for seed in 30..33 {
        let cfg = NewGame { seed, role: Some("Valkyrie".into()), data_dir: Some(dat.clone()), pet: false, ..Default::default() };
        let (mut g, _) = Game::new(cfg, std::sync::Arc::new(nethack_content::Catalog::builtin())).unwrap();
        for level in 2..=12u8 {
            let key = crate::world::LevelKey::new(0, level);
            g.ensure_level(key);
            let lvl = g.level(key).unwrap();
            shops += lvl.rooms.iter().filter(|r| matches!(r.kind, RoomKind::Shop(_)) && r.keeper.is_some()).count();
        }
    }
    assert!(shops >= 3, "{shops} shops in three games' first eleven levels");
}

