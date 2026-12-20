//! What the hero can see (`src/vision.c`, simplified to line-of-sight plus
//! lighting) and the [`PlayerView`] built from it.

use nethack_content::{Attribute, MonFlag, Property};

use crate::entity::Disguise;
use crate::game::Game;
use crate::geom::{line, Grid, Pos, COLNO, ROWNO};
use crate::ids::MonsterId;
use crate::view::{CellView, InventoryEntry, MonsterView, PlayerView, Remembered, SpellView, StatusView};
use crate::world::{Level, Terrain, WallKind};

/// Clear line between two points: every cell strictly between them lets
/// light through. Checked both ways so sight is symmetric.
pub fn clear_path(level: &Level, a: Pos, b: Pos, blocked: &dyn Fn(Pos) -> bool) -> bool {
    let ok = |from: Pos, to: Pos| {
        let pts = line(from, to);
        pts.iter().take(pts.len().saturating_sub(1)).all(|p| level.terrain(*p).is_clear() && !blocked(*p))
    };
    ok(a, b) || ok(b, a)
}

/// The terrain the hero perceives (secret doors look like wall).
pub fn apparent(level: &Level, p: Pos) -> Terrain {
    match level.terrain(p) {
        Terrain::SecretDoor => {
            let horizontal = level.terrain(p.offset(-1, 0)).is_wall() || level.terrain(p.offset(1, 0)).is_wall();
            Terrain::Wall(if horizontal { WallKind::Horizontal } else { WallKind::Vertical })
        }
        Terrain::SecretCorridor => Terrain::Stone,
        t => t,
    }
}

impl Game {
    /// Recompute the visible area and refresh the hero's map memory.
    pub(crate) fn update_vision(&mut self) {
        let mut vis = Grid::new(false);
        let hero = self.w.hero.pos;
        let blind = self.blind();
        let light_radius = self.light_radius();
        if let Some(spots) = self.underwater_vision() {
            for p in spots {
                vis[p] = !blind || p == hero;
            }
            self.vision = vis;
            self.refresh_memory();
            return;
        }
        {
            let level = self.lvl();
            let boulder = |p: Pos| self.boulder_at(p).is_some() || self.gas_at(p);
            if !blind {
                for y in 0..ROWNO {
                    for x in 0..COLNO {
                        let p = Pos::new(x, y);
                        let near = p.dist(hero) <= light_radius.max(1);
                        if p == hero || ((level.is_lit(p) || near) && clear_path(level, hero, p, &boulder)) {
                            vis[p] = true;
                        }
                    }
                }
            }
            vis[hero] = true;
        }
        self.vision = vis;
        self.refresh_memory();
    }

    fn light_radius(&self) -> i32 {
        let lamp = self.w.hero.inventory.iter().any(|o| self.obj(*o).is_some_and(|o| o.lit));
        if lamp {
            2
        } else {
            1
        }
    }

    /// `feel_newsym()`: the hero knows this square's terrain even while blind.
    pub(crate) fn remember_terrain(&mut self, p: Pos) {
        let key = self.here();
        let terrain = {
            let level = self.lvl();
            apparent(level, p)
        };
        if let Some(level) = self.level_mut(key) {
            level.memory[p].terrain = Some(terrain);
        }
    }

    fn refresh_memory(&mut self) {
        let key = self.here();
        let mut updates: Vec<(Pos, Remembered)> = Vec::new();
        {
            let level = self.lvl();
            for (p, seen) in self.vision.iter() {
                if !*seen || !p.is_ok() {
                    continue;
                }
                let mut top = level.objects_at(p).first().and_then(|o| self.object_glyph(*o));
                let mut terrain = apparent(level, p);
                match self.disguise_at(p) {
                    Some(Disguise::Object { kind, species }) => top = Some(self.disguise_glyph(kind, species)),
                    Some(Disguise::Furniture(t)) => terrain = t,
                    _ => {}
                }
                let trap = level.trap_at(p).filter(|t| t.seen).map(|t| t.kind);
                updates.push((p, Remembered { terrain: Some(terrain), object: top, trap }));
            }
        }
        if let Some(level) = self.level_mut(key) {
            for (p, r) in updates {
                level.memory[p] = r;
            }
        }
    }

    /// Line of sight on the current level, with boulders blocking.
    pub(crate) fn clear_line(&self, a: Pos, b: Pos) -> bool {
        let boulder = |p: Pos| self.boulder_at(p).is_some() || self.gas_at(p);
        clear_path(self.lvl(), a, b, &boulder)
    }

    pub(crate) fn boulder_at(&self, p: Pos) -> Option<crate::ids::ObjectId> {
        self.lvl().objects_at(p).iter().copied().find(|o| self.is_kind(*o, "BOULDER"))
    }

    pub(crate) fn can_see(&self, p: Pos) -> bool {
        self.vision.get(p).copied().unwrap_or(false)
    }

    /// The hero perceives this monster by sight or by sense.
    pub(crate) fn can_see_monster(&self, id: MonsterId) -> bool {
        self.sense_monster(id).is_some()
    }

    /// Some(false) if seen, Some(true) if only sensed, None if imperceptible.
    pub(crate) fn sense_monster(&self, id: MonsterId) -> Option<bool> {
        let m = self.mon(id)?;
        if m.level != self.here() {
            return None;
        }
        let def = self.cat.monster(m.kind);
        let invisible_to_hero = m.invisible && !self.hero_has(Property::SeeInvis);
        if !invisible_to_hero && !self.is_concealed(id) {
            if self.can_see(m.pos) {
                return Some(false);
            }
            if !self.blind()
                && def.has(MonFlag::Infravisible)
                && self.hero_has(Property::Infravision)
                && self.clear_line(self.w.hero.pos, m.pos)
            {
                return Some(false);
            }
        }
        if self.hero_has(Property::DetectMonsters) {
            return Some(true);
        }
        if self.blind() && self.hero_has(Property::Telepat) && !def.has(MonFlag::Mindless) {
            return Some(true);
        }
        if m.pos.is_adjacent(self.w.hero.pos) && self.w.hero.held_by == Some(id) {
            return Some(true);
        }
        None
    }

    pub fn view(&self) -> PlayerView {
        let level = self.lvl();
        let mut cells = Vec::with_capacity((COLNO * ROWNO) as usize);
        for y in 0..ROWNO {
            for x in 0..COLNO {
                let p = Pos::new(x, y);
                let visible = self.can_see(p);
                let mem = &level.memory[p];
                cells.push(CellView {
                    terrain: mem.terrain,
                    object: mem.object.clone(),
                    trap: mem.trap,
                    visible,
                    lit: mem.terrain.is_some() && level.is_lit(p),
                    gas: visible && level.clouds.iter().any(|c| c.cells.contains(&p)),
                });
            }
        }
        let mut monsters = Vec::new();
        for id in self.monsters_here() {
            let Some(sensed) = self.sense_monster(id) else { continue };
            let m = self.mon(id).expect("monster");
            let shown = match m.disguise {
                Some(Disguise::Monster(k)) if !sensed => Some(k),
                _ => None,
            };
            let def = self.cat.monster(shown.unwrap_or(m.kind));
            let name = match shown {
                Some(_) => def.name.clone(),
                None => m.name.clone().unwrap_or_else(|| self.species_name(id)),
            };
            monsters.push(MonsterView {
                id,
                pos: m.pos,
                species: def.id.clone(),
                name,
                symbol: def.symbol(),
                color: def.color,
                peaceful: m.peaceful,
                tame: m.is_tame(),
                sensed,
            });
        }
        PlayerView {
            level: self.here(),
            level_name: self.w.dungeon.level_name(self.here()),
            width: COLNO,
            height: ROWNO,
            cells,
            hero: self.w.hero.pos,
            monsters,
            status: self.status(),
            inventory: self.inventory_view(),
            spells: self.spell_view(),
        }
    }

    pub(crate) fn inventory_view(&self) -> Vec<InventoryEntry> {
        self.w
            .hero
            .inventory
            .iter()
            .filter_map(|id| {
                let o = self.obj(*id)?;
                Some(InventoryEntry {
                    id: *id,
                    letter: o.inv_letter.unwrap_or('?'),
                    class: self.cat.object(o.kind).class,
                    name: self.doname(*id),
                    quantity: o.quantity,
                    weight: self.obj_weight(*id),
                    equipped: self.equipped_label(*id),
                })
            })
            .collect()
    }

    fn spell_view(&self) -> Vec<SpellView> {
        self.w
            .hero
            .spells
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let def = self.cat.object(s.book);
                SpellView {
                    index: i,
                    name: def.name.clone().unwrap_or_default(),
                    level: def.spell_level(),
                    school: def.skill.clone().unwrap_or_default().trim_start_matches("P_").to_lowercase(),
                    failure_percent: 100 - self.spell_success(i),
                    retention_percent: (s.retention * 100 / 20000).clamp(0, 100),
                }
            })
            .collect()
    }

    fn status(&self) -> StatusView {
        let h = &self.w.hero;
        let role = &self.cat.roles[h.role];
        let race = &self.cat.races[h.race];
        let mut conditions = Vec::new();
        for (p, label) in [
            (Property::Stoned, "Stone"),
            (Property::Slimed, "Slime"),
            (Property::Strangled, "Strngl"),
            (Property::Blinded, "Blind"),
            (Property::Deaf, "Deaf"),
            (Property::Stunned, "Stun"),
            (Property::Confusion, "Conf"),
            (Property::Halluc, "Hallu"),
            (Property::Levitation, "Lev"),
            (Property::Flying, "Fly"),
        ] {
            if self.hero_has(p) {
                conditions.push(label.to_string());
            }
        }
        if self.hero_has(Property::Sick) {
            let at = conditions.iter().position(|c| c == "Blind").unwrap_or(conditions.len());
            if h.sick_type & crate::hero::SICK_NONVOMITABLE != 0 {
                conditions.insert(at, "TermIll".into());
            }
            if h.sick_type & crate::hero::SICK_NONVOMITABLE == 0 || h.sick_type & crate::hero::SICK_VOMITABLE != 0 {
                conditions.insert(at, "FoodPois".into());
            }
        }
        let (hp, hpmax) = h.current_hp();
        StatusView {
            name: h.name.clone(),
            title: self.hero_title(),
            role: role.name.clone(),
            race: race.noun.clone(),
            alignment: h.alignment.name().to_string(),
            strength: h.strength_text(),
            intelligence: h.attr(Attribute::Int),
            wisdom: h.attr(Attribute::Wis),
            dexterity: h.attr(Attribute::Dex),
            constitution: h.attr(Attribute::Con),
            charisma: h.attr(Attribute::Cha),
            dungeon: self.w.dungeon.info(self.here().dungeon).map_or(String::new(), |d| d.name.clone()),
            depth: self.depth(),
            gold: self.hero_gold(),
            hp,
            hpmax,
            pw: h.pw,
            pwmax: h.pwmax,
            ac: self.hero_ac(),
            xlevel: h.xlevel,
            exp: h.exp,
            turn: self.w.turn,
            hunger: match self.hunger_state() {
                crate::hero::HungerState::NotHungry => None,
                s => Some(format!("{s:?}")),
            },
            encumbrance: match self.encumbrance() {
                0 => None,
                1 => Some("Burdened".into()),
                2 => Some("Stressed".into()),
                3 => Some("Strained".into()),
                4 => Some("Overtaxed".into()),
                _ => Some("Overloaded".into()),
            },
            conditions,
            form: h.polymorph.as_ref().map(|f| self.cat.monster(f.kind).name.clone()),
        }
    }

    /// Reveal the whole level map (magic mapping).
    pub(crate) fn map_level(&mut self) {
        let key = self.here();
        let mut updates = Vec::new();
        {
            let level = self.lvl();
            for p in Pos::all() {
                let t = apparent(level, p);
                if t == Terrain::Stone {
                    continue;
                }
                let interesting = !matches!(t, Terrain::Wall(_))
                    || p.neighbors().any(|q| !matches!(level.terrain(q), Terrain::Stone | Terrain::Wall(_)));
                if interesting {
                    updates.push((p, t));
                }
            }
        }
        if let Some(level) = self.level_mut(key) {
            for (p, t) in updates {
                level.memory[p].terrain = Some(t);
            }
        }
        self.exercise(nethack_content::Attribute::Wis, true);
    }
}
