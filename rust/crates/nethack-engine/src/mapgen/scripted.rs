//! Levels built by `dat/*.lua` scripts: run the script, then make what it
//! asked for (`sp_lev.c` after the script returns).

use nethack_content::{MonsterClass, MonsterKind, ObjectClass};

use crate::entity::{Buc, MonsterRole};
use crate::game::Game;
use crate::gen::MakeOpts;
use crate::geom::Pos;
use crate::ids::ObjectId;
use crate::lua::levels::{self, Built, HeroInfo, LevRegion, MonsterSpec, ObjectSpec, Rect};
use crate::world::{Level, LevelKey, LinkKind, RoomKind, Stairway, Terrain, TrapKind};

impl Game {
    /// The script for `key`: its special level, or its dungeon's filler.
    fn level_script(&self, key: LevelKey) -> Option<String> {
        self.w.dungeon.special(key).map(str::to_string).or_else(|| self.w.dungeon.info(key.dungeon).and_then(|d| d.fill.clone()))
    }

    /// Build `key` from its script. False if there is none or it failed,
    /// in which case ordinary generation takes over.
    pub(crate) fn try_scripted_level(&mut self, key: LevelKey) -> bool {
        let (Some(dat), Some(name)) = (self.data_dir(), self.level_script(key)) else { return false };
        if !dat.join(format!("{name}.lua")).exists() {
            return false;
        }
        let role = &self.cat.roles[self.w.hero.role];
        let hero = HeroInfo {
            role: role.name.clone(),
            race: self.cat.races[self.w.hero.race].noun.clone(),
            female: self.w.hero.gender == crate::hero::Gender::Female,
            alignment: self.w.hero.alignment.value(),
            level: self.w.hero.xlevel,
            turn: self.w.turn,
        };
        let depth = self.w.dungeon.depth(key);
        match levels::build(&dat, &name, key, depth, self.w.rng.clone(), &hero) {
            Ok((level, built, rng)) => {
                self.w.rng = rng;
                self.finish_scripted(level, built);
                true
            }
            Err(e) => {
                self.w.flags.script_errors.push(e);
                false
            }
        }
    }

    fn finish_scripted(&mut self, mut level: Level, built: Built) {
        let key = level.key;
        level.fix_walls();
        if built.solidify {
            for p in Pos::all() {
                if level.terrain(p).is_solid() {
                    if let Some(c) = level.cells.get_mut(p) {
                        c.nondiggable = true;
                    }
                }
            }
        }
        if !built.messages.is_empty() {
            level.arrival_message = Some(built.messages.join("  "));
        }
        self.place_scripted_stairs(&mut level, &built.regions);
        self.w.levels.push(level);

        let (saved_level, saved_pos) = (self.w.hero.level, self.w.hero.pos);
        self.w.hero.level = key;
        self.w.hero.pos = Pos::new(0, 0);
        for sr in &built.special_rooms {
            let Some(r) = self.lvl().rooms.iter().position(|r| r.lx == sr.at.x && r.ly == sr.at.y) else { continue };
            self.lvl_mut().rooms[r].kind = sr.kind;
            if !sr.filled {
                continue;
            }
            match sr.kind {
                RoomKind::Shop(k) => {
                    self.make_shop(r, k);
                }
                RoomKind::Temple => {
                    let altar = self.lvl().altars.iter().find(|a| self.lvl().rooms[r].contains(a.pos)).map(|a| a.alignment);
                    let align = match altar {
                        Some(a) => a,
                        None => self.rng().rn2(3) - 1,
                    };
                    self.make_priest(r, align);
                }
                RoomKind::Zoo
                | RoomKind::Court
                | RoomKind::Morgue
                | RoomKind::Barracks
                | RoomKind::Beehive
                | RoomKind::LeprechaunHall
                | RoomKind::AntHole
                | RoomKind::CockatriceNest => self.fill_zoo(r, sr.kind),
                _ => {}
            }
        }
        for t in &built.traps {
            let Some(p) = t.pos.or_else(|| self.spec_spot(t.area, |l, p| l.terrain(p).is_floor() && l.trap_at(p).is_none() && l.stair_at(p).is_none())) else {
                continue;
            };
            match t.kind.as_deref().and_then(TrapKind::from_name) {
                Some(k) => self.lvl_mut().add_trap(k, p),
                None => self.make_random_trap(p),
            }
        }
        for o in &built.objects {
            if o.buried {
                continue;
            }
            let Some(id) = self.object_from_spec(o) else { continue };
            let spot = o.pos.or_else(|| self.spec_spot(o.area, |l, p| l.terrain(p).is_walkable() && !l.terrain(p).is_liquid()));
            match spot {
                Some(p) => self.place_here(id, p),
                None => self.destroy_object(id),
            }
        }
        for m in &built.monsters {
            self.monster_from_spec(m);
        }
        for g in &built.gold {
            let Some(p) = g.pos.or_else(|| self.spec_spot(g.area, |l, p| l.terrain(p).is_floor())) else { continue };
            let amount = g.amount.unwrap_or_else(|| self.random_gold_amount());
            self.make_gold_at(p, amount);
        }
        if built.premapped {
            self.reveal_level_map();
        }
        self.w.hero.level = saved_level;
        self.w.hero.pos = saved_pos;
    }

    /// A random square in `area` (or anywhere) that satisfies `ok`.
    fn spec_spot(&mut self, area: Option<Rect>, ok: impl Fn(&Level, Pos) -> bool) -> Option<Pos> {
        let level = self.lvl().clone();
        let r = area.unwrap_or(Rect { lo: Pos::new(1, 0), hi: Pos::new(crate::geom::COLNO - 1, crate::geom::ROWNO - 1) });
        let cells: Vec<Pos> = r.cells().filter(|p| p.is_ok() && ok(&level, *p)).collect();
        if cells.is_empty() && area.is_some() {
            return self.spec_spot(None, ok);
        }
        self.rng().choose(&cells).copied()
    }

    fn monster_kind_from(&mut self, what: Option<&str>) -> Option<MonsterKind> {
        match what {
            None => {
                let hell = self.w.dungeon.info(self.here().dungeon).is_some_and(|d| d.hellish);
                self.random_monster_kind(hell)
            }
            Some(s) if s.chars().count() == 1 => {
                let class = MonsterClass::from_symbol(s.chars().next()?)?;
                self.random_kind_of_class(class)
            }
            Some(s) => self.cat.monster_named(s).or_else(|| self.cat.monster_id(&s.to_uppercase().replace(' ', "_"))),
        }
    }

    fn monster_from_spec(&mut self, spec: &MonsterSpec) {
        let Some(kind) = self.monster_kind_from(spec.what.as_deref()) else { return };
        let pos = match spec.pos {
            Some(p) if self.lvl().is_empty_floor(p) || self.can_monster_occupy(kind, p) && self.monster_at(p).is_none() => Some(p),
            Some(p) => self.free_spot_near(p),
            None => self.spec_spot(spec.area, |l, p| l.is_empty_floor(p)),
        };
        let Some(pos) = pos else { return };
        let species = self.cat.monster(kind).id.clone();
        let role = &self.cat.roles[self.w.hero.role];
        let job = if species == role.quest_leader {
            MonsterRole::QuestLeader
        } else if species == role.quest_guardian {
            MonsterRole::QuestGuardian
        } else if species == role.quest_nemesis {
            MonsterRole::QuestNemesis
        } else if species == "ORACLE" {
            MonsterRole::Oracle
        } else if species == "WATCHMAN" || species == "WATCH_CAPTAIN" {
            MonsterRole::Watchman
        } else {
            MonsterRole::None
        };
        let friendly = matches!(job, MonsterRole::QuestLeader | MonsterRole::QuestGuardian | MonsterRole::Oracle | MonsterRole::Watchman);
        let peaceful = spec.peaceful.or(friendly.then_some(true)).or(matches!(job, MonsterRole::QuestNemesis).then_some(false));
        let opts = MakeOpts { peaceful, asleep: spec.asleep, group: false, no_items: !spec.inventory.is_empty() };
        let Some(id) = self.make_monster(kind, pos, opts) else { return };
        if let Some(m) = self.mon_mut(id) {
            m.role = job;
            if let Some(n) = &spec.name {
                m.name = Some(n.clone());
            }
            if let Some(f) = spec.female {
                m.female = f;
            }
            m.invisible |= spec.invisible;
        }
        for o in &spec.inventory {
            if let Some(item) = self.object_from_spec(o) {
                self.give_monster(item, id);
                let class = self.otyp(item).map(|k| self.cat.object(k).class);
                if let Some(m) = self.mon_mut(id) {
                    match class {
                        Some(ObjectClass::Weapon) if m.wielded.is_none() => m.wielded = Some(item),
                        Some(ObjectClass::Armor) => m.worn.push(item),
                        _ => {}
                    }
                }
            }
        }
    }

    /// Make the object a spec describes, without placing it.
    fn object_from_spec(&mut self, spec: &ObjectSpec) -> Option<ObjectId> {
        let id = match spec.what.as_deref() {
            None => self.make_random_object(None)?,
            Some(s) if s.chars().count() == 1 => {
                let class = ObjectClass::from_symbol(s.chars().next()?)?;
                self.make_random_object(Some(class))?
            }
            Some(s) => {
                let name = s.to_lowercase();
                let kind = self.object_for_name(&name).or_else(|| self.cat.object_named(&name))?;
                self.make_object(kind, true)
            }
        };
        let artifact = spec.name.as_deref().and_then(|n| self.cat.artifacts.iter().position(|a| a.name.eq_ignore_ascii_case(n)));
        let species = spec.montype.as_deref().and_then(|m| self.monster_kind_from(Some(m)));
        let buc = spec.buc.as_deref().map(|b| match b {
            "blessed" => Some(Buc::Blessed),
            "cursed" => Some(Buc::Cursed),
            "uncursed" => Some(Buc::Uncursed),
            _ => None,
        });
        let o = self.obj_mut(id)?;
        match buc {
            Some(Some(b)) => o.buc = b,
            Some(None) if spec.buc.as_deref() == Some("not-cursed") && o.buc == Buc::Cursed => o.buc = Buc::Uncursed,
            _ => {}
        }
        if let Some(spe) = spec.spe {
            o.spe = spe;
        }
        if let Some(q) = spec.quantity {
            o.quantity = q.max(1);
        }
        if species.is_some() {
            o.corpse_of = species;
        }
        if let Some(l) = spec.locked {
            o.locked = l;
        }
        match (artifact, &spec.name) {
            (Some(a), _) => o.artifact = Some(nethack_content::ArtifactKind(a as u16)),
            (None, Some(n)) => o.name = Some(n.clone()),
            _ => {}
        }
        if let Some(contents) = &spec.contents {
            let old = self.obj(id).map(|o| o.contents.clone()).unwrap_or_default();
            for c in old {
                self.destroy_object(c);
            }
            for c in contents {
                if let Some(inner) = self.object_from_spec(c) {
                    self.put_in_container(inner, id);
                }
            }
        }
        Some(id)
    }

    /// Stairs for a scripted level: give the script's stairs destinations,
    /// and add any the dungeon needs that the script left out.
    fn place_scripted_stairs(&mut self, level: &mut Level, regions: &[LevRegion]) {
        let key = level.key;
        let d = self.w.dungeon.clone();
        let up_dest = d.stairs_dest(key, true);
        let down_dest = d.stairs_dest(key, false);
        let top = key == LevelKey::new(0, 1);
        for s in level.stairs.iter_mut() {
            s.dest = if s.up { up_dest } else { down_dest };
        }
        let dead_ends: Vec<Pos> = level.stairs.iter().filter(|s| s.dest.is_none() && !(s.up && top)).map(|s| s.pos).collect();
        for p in dead_ends {
            level.stairs.retain(|s| s.pos != p);
            level.set_terrain(p, Terrain::Room);
        }
        let mut rng = self.w.rng.clone();
        let spot = |level: &Level, rng: &mut crate::rng::Rng, kinds: &[&str]| -> Option<Pos> {
            let free = |p: Pos| level.terrain(p).is_floor() && level.stair_at(p).is_none() && level.trap_at(p).is_none();
            for r in regions.iter().filter(|r| kinds.contains(&r.kind.as_str())) {
                let cells: Vec<Pos> = r.area.cells().filter(|p| p.is_ok() && free(*p) && !r.exclude.is_some_and(|x| x.contains(*p))).collect();
                if let Some(&p) = rng.choose(&cells) {
                    return Some(p);
                }
            }
            level.random_pos(rng, free)
        };
        // Stairs into another dungeon are the branch connection and go in
        // the script's "branch" region.
        let crosses = |dest: Option<LevelKey>| dest.is_some_and(|k| k.dungeon != key.dungeon);
        for (up, dest) in [(true, up_dest), (false, down_dest)] {
            let needed = dest.is_some() || (up && top);
            if !needed || level.stair(up).is_some() {
                if crosses(dest) {
                    if let Some(s) = level.stair(up) {
                        level.branch = Some((s.pos, dest.expect("dest")));
                    }
                }
                continue;
            }
            let kinds: &[&str] = match (crosses(dest), up) {
                (true, _) => &["branch"],
                (false, true) => &["stair-up"],
                (false, false) => &["stair-down"],
            };
            if let Some(p) = spot(level, &mut rng, kinds) {
                level.set_terrain(p, Terrain::Stairs { up });
                level.stairs.push(Stairway { pos: p, up, ladder: false, dest });
                if crosses(dest) {
                    level.branch = dest.map(|k| (p, k));
                }
            }
        }
        let branch = d.branch_from(key).cloned();
        let arriving_portal = d.branches.iter().find(|b| b.to == key && b.kind == LinkKind::Portal).cloned();
        match &branch {
            Some(b) if b.kind == LinkKind::Stairs => {
                if let Some(p) = spot(level, &mut rng, &["branch"]) {
                    level.set_terrain(p, Terrain::Stairs { up: b.up });
                    level.stairs.push(Stairway { pos: p, up: b.up, ladder: false, dest: Some(b.to) });
                    level.branch = Some((p, b.to));
                }
            }
            Some(b) if b.kind == LinkKind::Portal => {
                if let Some(p) = spot(level, &mut rng, &["branch", "portal"]) {
                    level.add_trap(TrapKind::MagicPortal, p);
                    level.branch = Some((p, b.to));
                }
            }
            _ => {}
        }
        if let Some(b) = arriving_portal {
            if let Some(p) = spot(level, &mut rng, &["branch", "portal"]) {
                level.add_trap(TrapKind::MagicPortal, p);
                level.branch = Some((p, b.from));
            }
        }
        self.w.rng = rng;
    }

    /// `premapped` levels (Sokoban) show their whole layout and boulders.
    fn reveal_level_map(&mut self) {
        let key = self.here();
        let updates: Vec<(Pos, Terrain, Option<crate::view::ObjectGlyph>)> = Pos::all()
            .filter_map(|p| {
                let t = crate::vision::apparent(self.lvl(), p);
                if t == Terrain::Stone {
                    return None;
                }
                let boulder = self.boulder_at(p).and_then(|b| self.object_glyph(b));
                Some((p, t, boulder))
            })
            .collect();
        if let Some(l) = self.level_mut(key) {
            for (p, t, b) in updates {
                l.memory[p].terrain = Some(t);
                if b.is_some() {
                    l.memory[p].object = b;
                }
            }
        }
    }
}
