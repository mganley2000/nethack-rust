//! Vaults, niches, and vault guards (`src/vault.c`; `create_vault()`,
//! `makeniche()`, and `mk_knox_portal()` in `src/mklev.c`).

use nethack_content::Property;
use serde::{Deserialize, Serialize};

use crate::entity::MonsterRole;
use crate::game::Game;
use crate::geom::Pos;
use crate::ids::MonsterId;
use crate::mapgen::rooms::{self, RoomSpec};
use crate::naming::capitalize;
use crate::world::{DoorState, EngraveKind, Engraving, LinkKind, RoomKind, Terrain, TrapKind};

/// `VAULT_GUARD_TIME`.
const VAULT_GUARD_TIME: u32 = 30;

/// A vault guard's errand (`struct egd`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuardState {
    pub vault: usize,
    /// Squares dug for the way out, with what was there before.
    pub fake: Vec<(Pos, Terrain)>,
    /// The real corridor the guard leads to.
    pub goal: Pos,
    /// Warnings given to a hero who keeps the gold.
    pub warncnt: i32,
    /// The hero answered the guard's question.
    pub spoken: bool,
}

/// Names that make the guard leave (`Croesus` and friends).
const CROESUS_NAMES: &[&str] = &["croesus", "kroisos", "creosote"];

impl Game {
    // ----- creation -----

    /// `create_vault()` and `fill_vault`: a sealed 2x2 room of gold, maybe
    /// the Fort Ludios portal, and maybe a teleporter niche leading in.
    pub(crate) fn make_vault(&mut self) {
        if self.lvl().rooms.len() < 6 || self.rng().rn2(2) == 0 {
            return;
        }
        let depth = self.depth();
        let spec = RoomSpec { w: Some(2), h: Some(2), lit: Some(true), kind: Some(RoomKind::Vault), absolute: true, ..Default::default() };
        let key = self.here();
        let Some(li) = self.level_index(key) else { return };
        let w = &mut self.w;
        let Some(room) = rooms::create_room(&mut w.levels[li], &mut w.rng, &spec, depth) else { return };
        let r = self.lvl().rooms[room].clone();
        for p in r.cells().collect::<Vec<_>>() {
            let amount = self.rng().rn1(depth.abs() * 100, 51);
            self.make_gold_at(p, amount);
        }
        self.knox_portal(Pos::new(r.hx, r.hy));
        if !self.teleport_blocked() && self.rng().rn2(3) == 0 {
            self.make_niche(Some(TrapKind::Teleport));
        }
    }

    /// `mk_knox_portal()`: the Fort Ludios portal, deep in the main
    /// dungeon, one vault in three until it is placed.
    fn knox_portal(&mut self, p: Pos) {
        if self.w.flags.knox_placed || self.here().dungeon != 0 || self.lvl().branch.is_some() {
            return;
        }
        let Some(knox) = self.w.dungeon.dungeon_named("Fort Ludios") else { return };
        let Some(bi) = self.w.dungeon.branches.iter().position(|b| b.to.dungeon == knox) else { return };
        if self.rng().rn2(3) != 0 {
            return;
        }
        let depth = self.depth();
        let medusa = self.w.dungeon.find_special("medusa").map_or(21, |k| self.w.dungeon.depth(k));
        if depth <= 10 || depth >= medusa {
            return;
        }
        let here = self.here();
        self.w.dungeon.branches[bi].from = here;
        let to = self.w.dungeon.branches[bi].to;
        self.lvl_mut().add_trap(TrapKind::MagicPortal, p);
        self.lvl_mut().branch = Some((p, to));
        self.w.flags.knox_placed = true;
    }

    /// The Ludios branch exists only once a vault has its portal.
    pub(crate) fn knox_unplaced(&self, from: crate::world::LevelKey) -> bool {
        let Some(knox) = self.w.dungeon.dungeon_named("Fort Ludios") else { return false };
        !self.w.flags.knox_placed && self.w.dungeon.branches.iter().any(|b| b.from == from && b.to.dungeon == knox && b.kind == LinkKind::Portal)
    }

    /// `make_niches()`: hidden alcoves off room walls.
    pub(crate) fn make_niches(&mut self) {
        let n = self.lvl().rooms.len() as i32;
        let mut ct = self.rng().rnd(n / 2 + 1);
        let depth = self.depth();
        let mut ltptr = !self.teleport_blocked() && depth > 15;
        let mut vamp = depth > 5 && depth < 25;
        while ct > 0 {
            ct -= 1;
            if ltptr && self.rng().rn2(6) == 0 {
                ltptr = false;
                self.make_niche(Some(TrapKind::LevelTeleport));
            } else if vamp && self.rng().rn2(6) == 0 {
                vamp = false;
                self.make_niche(Some(TrapKind::TrapDoor));
            } else {
                self.make_niche(None);
            }
        }
    }

    /// `makeniche()`.
    fn make_niche(&mut self, trap: Option<TrapKind>) {
        for _ in 0..8 {
            let n = self.lvl().rooms.len();
            if n == 0 {
                return;
            }
            let ri = self.rng().rn2(n as i32) as usize;
            let room = self.lvl().rooms[ri].clone();
            if room.kind != RoomKind::Ordinary || room.themed || room.parent.is_some() || (room.doors.len() == 1 && self.rng().rn2(5) != 0) {
                continue;
            }
            let dy = if self.rng().rn2(2) != 0 { 1 } else { -1 };
            let wall_y = if dy == 1 { room.hy + 1 } else { room.ly - 1 };
            let xs: Vec<i32> = (room.lx..=room.hx).filter(|x| self.lvl().terrain(Pos::new(*x, wall_y)).is_wall()).collect();
            let Some(&x) = self.rng().choose(&xs) else { continue };
            let door = Pos::new(x, wall_y);
            let niche = Pos::new(x, wall_y + dy);
            let inside = Pos::new(x, wall_y - dy);
            if !niche.is_ok() || self.lvl().terrain(niche) != Terrain::Stone {
                continue;
            }
            let t_in = self.lvl().terrain(inside);
            if t_in.is_liquid() || matches!(t_in, Terrain::Fountain | Terrain::Throne | Terrain::Sink | Terrain::Altar | Terrain::Grave) {
                continue;
            }
            if trap.is_some() || self.rng().rn2(4) == 0 {
                self.lvl_mut().set_terrain(niche, Terrain::SecretCorridor);
                if let Some(mut kind) = trap {
                    if kind.is_hole() && self.w.dungeon.below(self.here()).is_none() {
                        kind = TrapKind::FallingRock;
                    }
                    self.lvl_mut().add_trap(kind, niche);
                    if kind != TrapKind::FallingRock {
                        if let Some(t) = self.lvl_mut().trap_at_mut(niche) {
                            t.once = true;
                        }
                    }
                    let text = match kind {
                        TrapKind::TrapDoor => Some("Vlad was here"),
                        TrapKind::Teleport | TrapKind::LevelTeleport => Some("ad aerarium"),
                        _ => None,
                    };
                    if let Some(text) = text {
                        self.lvl_mut().engravings.push(Engraving { pos: inside, text: text.into(), kind: EngraveKind::Dust });
                        self.wipe_engraving_at(inside, 5, false);
                    }
                }
                self.set_room_door(ri, door, Terrain::SecretDoor);
            } else {
                self.lvl_mut().set_terrain(niche, Terrain::Corridor);
                if self.rng().rn2(7) != 0 {
                    if self.rng().rn2(5) != 0 {
                        self.set_room_door(ri, door, Terrain::SecretDoor);
                    } else {
                        let key = self.here();
                        if let Some(li) = self.level_index(key) {
                            let w = &mut self.w;
                            rooms::add_door(&mut w.levels[li], &mut w.rng, door, Some(ri), 0);
                        }
                    }
                } else {
                    if self.rng().rn2(5) == 0 {
                        self.lvl_mut().set_terrain(door, Terrain::IronBars);
                        if self.rng().rn2(3) != 0 {
                            if let Some(k) = self.random_kind_of_class(nethack_content::MonsterClass::Human) {
                                self.make_corpse(k, niche);
                            }
                        }
                    }
                    if !self.teleport_blocked() {
                        let k = self.kind_of("SCR_TELEPORTATION");
                        let o = self.make_object(k, true);
                        self.place_here(o, niche);
                    }
                    if self.rng().rn2(3) == 0 {
                        if let Some(o) = self.make_random_object(None) {
                            self.place_here(o, niche);
                        }
                    }
                }
            }
            return;
        }
    }

    fn set_room_door(&mut self, room: usize, p: Pos, t: Terrain) {
        let lvl = self.lvl_mut();
        lvl.set_terrain(p, t);
        if let Some(r) = lvl.rooms.get_mut(room) {
            if !r.doors.contains(&p) {
                r.doors.push(p);
            }
        }
    }

    /// `vault_tele()`: a niche's teleporter drops the hero into the vault.
    pub(crate) fn vault_teleport(&mut self) {
        let vault = self.lvl().rooms.iter().find(|r| r.kind == RoomKind::Vault).cloned();
        let spot = vault.and_then(|r| {
            let free: Vec<Pos> = r.cells().filter(|p| self.monster_at(*p).is_none()).collect();
            self.rng().choose(&free).copied()
        });
        match spot {
            Some(p) => {
                let from = self.w.hero.pos;
                self.w.hero.pos = p;
                self.ball_follows();
                self.event(crate::event::GameEvent::HeroMoved { from, to: p });
                self.hero_crossed(from, p);
                self.update_vision();
            }
            None => {
                self.teleport_hero();
            }
        }
    }

    // ----- the guard -----

    fn vault_room_at(&self, p: Pos) -> Option<usize> {
        let r = self.lvl().room_at(p)?;
        (self.lvl().rooms.get(r)?.kind == RoomKind::Vault).then_some(r)
    }

    fn guard_state(&self, id: MonsterId) -> Option<GuardState> {
        match &self.mon(id)?.role {
            MonsterRole::VaultGuard(s) => Some(s.clone()),
            _ => None,
        }
    }

    fn set_guard_state(&mut self, id: MonsterId, s: GuardState) {
        if let Some(m) = self.mon_mut(id) {
            m.role = MonsterRole::VaultGuard(s);
        }
    }

    fn vault_guard_here(&self) -> Option<MonsterId> {
        self.monsters_here().into_iter().find(|m| matches!(self.mon(*m).map(|x| &x.role), Some(MonsterRole::VaultGuard(_))))
    }

    /// `invault()`, once a turn: linger in a vault and a guard comes.
    pub(crate) fn vault_tick(&mut self) {
        if !self.lvl().fake_corridor.is_empty() {
            let mut fake = std::mem::take(&mut self.lvl_mut().fake_corridor);
            self.clear_fake_corridor(&mut fake, false);
            self.lvl_mut().fake_corridor = fake;
        }
        let Some(vault) = self.vault_room_at(self.w.hero.pos) else {
            self.w.flags.vault_turns = 0;
            return;
        };
        self.w.flags.vault_turns += 1;
        if self.w.flags.vault_turns % VAULT_GUARD_TIME != 0 || self.vault_guard_here().is_some() {
            return;
        }
        let Some(goal) = self.find_guard_dest(vault) else { return };
        let mut p = self.w.hero.pos;
        while self.vault_room_at(p) == Some(vault) {
            let dx = (goal.x - p.x).signum();
            let dy = (goal.y - p.y).signum();
            if (goal.x - p.x).abs() >= (goal.y - p.y).abs() {
                p = p.offset(dx, 0);
            } else {
                p = p.offset(0, dy);
            }
        }
        let Some(k) = self.cat.monster_id("GUARD") else { return };
        let before = self.lvl().terrain(p);
        self.lvl_mut().set_terrain(p, Terrain::Door(DoorState::NoDoor));
        let opts = crate::gen::MakeOpts { peaceful: Some(true), asleep: Some(false), no_items: false, group: false, no_wait: false };
        let Some(guard) = self.make_monster(k, p, opts) else {
            self.lvl_mut().set_terrain(p, before);
            return;
        };
        self.set_guard_state(guard, GuardState { vault, fake: vec![(p, before)], goal, warncnt: 0, spoken: false });
        self.update_vision();
        if self.can_see_monster(guard) {
            self.msg("Suddenly one of the Vault's guards enters!");
        } else {
            self.msg("Someone else has entered the Vault.");
        }
        self.stop_occupation();
        if self.w.helpless > 0 || self.hero_has(Property::Strangled) {
            self.msg("\"I'll be back when you're ready to speak to me!\"");
            self.guard_gone(guard);
            return;
        }
        let prompt = crate::command::Prompt { text: "\"Hello stranger, who are you?\" -".into(), kind: crate::command::PromptKind::Text };
        self.ask(prompt, crate::asks::PendingEffect::VaultGuard { guard });
    }

    /// `find_guard_dest()`: the nearest ordinary corridor.
    fn find_guard_dest(&self, vault: usize) -> Option<Pos> {
        let hero = self.w.hero.pos;
        Pos::all()
            .filter(|p| self.lvl().terrain(*p) == Terrain::Corridor && self.lvl().room_at(*p) != Some(vault))
            .min_by_key(|p| p.dist2(hero))
    }

    /// The hero's answer to "who are you?".
    pub(crate) fn answer_vault_guard(&mut self, guard: MonsterId, answer: Option<String>) {
        let Some(mut s) = self.guard_state(guard) else { return };
        let name = answer.unwrap_or_default();
        let name = name.trim();
        let hero = self.w.hero.name.clone();
        if self.w.hero.alignment == crate::hero::Alignment::Lawful && !name.to_lowercase().starts_with(&hero.to_lowercase()) {
            self.w.hero.alignment_record -= 1;
        }
        if CROESUS_NAMES.contains(&name.to_lowercase().as_str()) {
            let croesus = self.cat.monster_id("CROESUS");
            let dead = croesus.is_some_and(|k| self.w.uniques_made.contains(&k) && !self.w.monsters.iter().any(|(_, m)| m.kind == k));
            if !dead {
                self.msg("\"Oh, yes, of course.  Sorry to have disturbed you.\"");
                self.guard_gone(guard);
            } else {
                self.msg("\"Back from the dead, are you?  I'll remedy that!\"");
                self.anger(guard);
                if let Some(m) = self.mon_mut(guard) {
                    m.weapon_check = crate::monitems::WeaponCheck::NoWeaponWanted;
                }
            }
            return;
        }
        self.msg("\"I don't know you.\"");
        if self.hero_gold() > 0 {
            self.msg("\"Most likely all your gold was stolen from this vault.\"");
            self.msg("\"Please drop that gold and follow me.\"");
        } else {
            self.msg("\"Please follow me.\"");
        }
        s.spoken = true;
        s.warncnt = 1;
        self.set_guard_state(guard, s);
    }

    /// `gd_move()`: lead the hero out once the gold is left behind.
    pub(crate) fn vault_guard_turn(&mut self, guard: MonsterId) {
        let Some(mut s) = self.guard_state(guard) else { return };
        if !s.spoken {
            return;
        }
        let hero = self.w.hero.pos;
        let in_vault = self.vault_room_at(hero) == Some(s.vault);
        let in_fake = s.fake.iter().any(|(p, _)| *p == hero);
        if !in_vault && !in_fake {
            self.guard_gone(guard);
            return;
        }
        if self.hero_gold() > 0 {
            s.warncnt += 1;
            if s.warncnt == 3 {
                self.msg("\"I repeat, drop that money and follow me!\"");
            }
            if s.warncnt >= 7 {
                self.msg("\"You've been warned, knave!\"");
                self.restore_fake_corridor(&s, hero);
                if let Some(m) = self.mon_mut(guard) {
                    m.role = MonsterRole::None;
                }
                self.anger(guard);
                return;
            }
            self.set_guard_state(guard, s);
            return;
        }
        let vault_cells: Vec<Pos> = self.lvl().rooms[s.vault].cells().collect();
        let mut picked = false;
        for p in vault_cells {
            let gold: Vec<_> = self.lvl().objects_at(p).iter().copied().filter(|o| self.object_is_class(*o, nethack_content::ObjectClass::Coin)).collect();
            for g in gold {
                self.give_monster_merged(g, guard);
                picked = true;
            }
        }
        if picked && self.can_see_monster(guard) {
            self.msg(format!("{} picks up the gold.", capitalize(&self.mon_nam(guard))));
        }
        let Some(gpos) = self.mon(guard).map(|m| m.pos) else { return };
        if gpos == s.goal || gpos.dist2(hero) > 2 {
            self.set_guard_state(guard, s);
            return;
        }
        let dx = (s.goal.x - gpos.x).signum();
        let dy = (s.goal.y - gpos.y).signum();
        let next = if (s.goal.x - gpos.x).abs() >= (s.goal.y - gpos.y).abs() { gpos.offset(dx, 0) } else { gpos.offset(0, dy) };
        if next == hero || self.monster_at(next).is_some() {
            self.set_guard_state(guard, s);
            return;
        }
        let t = self.lvl().terrain(next);
        if t.is_solid() || matches!(t, Terrain::SecretCorridor | Terrain::SecretDoor) {
            s.fake.push((next, t));
            self.lvl_mut().set_terrain(next, Terrain::Corridor);
        }
        self.move_monster(guard, next);
        self.event(crate::event::GameEvent::MonsterMoved { id: guard, from: gpos, to: next });
        self.update_vision();
        self.clear_fake_corridor(&mut s.fake, false);
        self.set_guard_state(guard, s);
    }

    /// `clear_fcorr()`: close the dug passage from the vault end, stopping
    /// at a square the hero is on or can see (unless `force`) or the
    /// guard is on. Returns whether all of it is gone.
    fn clear_fake_corridor(&mut self, fake: &mut Vec<(Pos, Terrain)>, force: bool) -> bool {
        let hero = self.w.hero.pos;
        let mut saw = false;
        while let Some(&(p, t)) = fake.first() {
            let ball = self.w.hero.punished.as_ref().is_some_and(|b| self.obj(b.ball).is_some_and(|o| o.loc == crate::entity::ObjLoc::Floor { level: self.here(), pos: p }));
            if p == hero || (!force && self.clear_line(hero, p)) || ball {
                return false;
            }
            if let Some(m) = self.monster_at(p) {
                if matches!(self.mon(m).map(|x| &x.role), Some(MonsterRole::VaultGuard(_))) {
                    return false;
                }
                self.teleport_monster(m);
                if self.monster_at(p) == Some(m) {
                    return false;
                }
            }
            if self.lvl().terrain(p) == Terrain::Corridor && self.can_see(p) {
                saw = true;
            }
            self.lvl_mut().set_terrain(p, t);
            if t.is_solid() {
                self.lvl_mut().remove_trap(p);
            }
            self.lvl_mut().engravings.retain(|e| e.pos != p);
            self.lvl_mut().memory[p].terrain = Some(crate::vision::apparent(self.lvl(), p));
            self.event(crate::event::GameEvent::TerrainChanged { pos: p, terrain: t });
            fake.remove(0);
        }
        if saw {
            self.msg("The corridor disappears.");
        }
        self.update_vision();
        true
    }

    fn restore_fake_corridor(&mut self, s: &GuardState, keep: Pos) {
        for (p, t) in s.fake.iter().rev() {
            if *p == keep || self.monster_at(*p).is_some() {
                continue;
            }
            self.lvl_mut().set_terrain(*p, *t);
        }
        self.update_vision();
    }

    /// The guard's errand is over and it leaves; the dug passage closes
    /// behind the hero as it goes out of sight.
    fn guard_gone(&mut self, guard: MonsterId) {
        let seen = self.can_see_monster(guard);
        let s = self.guard_state(guard);
        self.delete_monster(guard, false);
        if let Some(s) = s {
            let mut fake = std::mem::take(&mut self.lvl_mut().fake_corridor);
            fake.extend(s.fake);
            self.clear_fake_corridor(&mut fake, false);
            self.lvl_mut().fake_corridor = fake;
        }
        if seen {
            self.msg("Suddenly, the guard disappears.");
        }
    }
}
