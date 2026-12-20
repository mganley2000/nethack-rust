//! Level timers (`src/timeout.c`) and buried objects: ice that melts
//! away, and buried corpses that rise as zombies (`dig.c`, `do.c`).

use nethack_content::{MonFlag, MonsterClass, MonsterKind};

use crate::entity::ObjLoc;
use crate::game::Game;
use crate::gen::MakeOpts;
use crate::geom::Pos;
use crate::ids::ObjectId;
use crate::naming::capitalize;
use crate::world::{LevelTimerKind, Terrain};

impl Game {
    /// `bury_an_obj()`: out of sight under the floor at `p`.
    pub(crate) fn bury_object(&mut self, id: ObjectId, p: Pos) {
        self.detach_object(id);
        let level = self.here();
        if let Some(o) = self.obj_mut(id) {
            o.loc = ObjLoc::Buried { level, pos: p };
        }
    }

    pub(crate) fn buried_at(&self, p: Pos) -> Vec<ObjectId> {
        let key = self.here();
        self.w.objects.iter().filter(|(_, o)| o.loc == ObjLoc::Buried { level: key, pos: p }).map(|(id, _)| id).collect()
    }

    /// `unearth_objs()`: digging here brings buried things up.
    pub(crate) fn unearth_objects(&mut self, p: Pos) {
        for id in self.buried_at(p) {
            self.place_here(id, p);
        }
    }

    /// `run_timers()` for the hero's level.
    pub(crate) fn run_level_timers(&mut self) {
        let turn = self.w.turn;
        if !self.lvl().timers.iter().any(|t| t.turn <= turn) {
            return;
        }
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.lvl_mut().timers).into_iter().partition(|t| t.turn <= turn);
        self.lvl_mut().timers = later;
        for t in due {
            match t.kind {
                LevelTimerKind::MeltIce(p) => self.melt_ice(p, "Some ice melts away."),
                LevelTimerKind::Zombify(id) => self.zombify(id),
                LevelTimerKind::Revive(id) => self.revive_rider(id),
            }
            if self.is_over() {
                return;
            }
        }
    }

    /// `melt_ice()`: ice made by a script melts into moat; whatever is on
    /// it goes into the water.
    pub(crate) fn melt_ice(&mut self, p: Pos, msg: &str) {
        if self.lvl().terrain(p) != Terrain::Ice {
            return;
        }
        self.lvl_mut().set_terrain(p, Terrain::Moat);
        self.lvl_mut().timers.retain(|t| t.kind != LevelTimerKind::MeltIce(p));
        self.unearth_objects(p);
        self.event(crate::event::GameEvent::TerrainChanged { pos: p, terrain: Terrain::Moat });
        if self.can_see(p) || self.w.hero.pos == p {
            self.msg(msg);
        }
        if self.w.hero.pos == p {
            self.hero_in_liquid();
        } else if let Some(m) = self.monster_at(p) {
            self.monster_in_liquid(m);
        }
        self.update_vision();
    }

    /// `zombie_form()`.
    pub(crate) fn zombie_form(&self, kind: MonsterKind) -> Option<MonsterKind> {
        let d = self.cat.monster(kind);
        let id = match d.class {
            MonsterClass::Kobold => "KOBOLD_ZOMBIE",
            MonsterClass::Orc => "ORC_ZOMBIE",
            MonsterClass::Giant if d.id == "ETTIN" => "ETTIN_ZOMBIE",
            MonsterClass::Giant => "GIANT_ZOMBIE",
            MonsterClass::Human | MonsterClass::Kop if d.has(MonFlag::Elf) => "ELF_ZOMBIE",
            MonsterClass::Human | MonsterClass::Kop => "HUMAN_ZOMBIE",
            MonsterClass::Humanoid if d.has(MonFlag::Dwarf) => "DWARF_ZOMBIE",
            MonsterClass::Gnome => "GNOME_ZOMBIE",
            _ => return None,
        };
        self.cat.monster_id(id)
    }

    /// `zombify_mon()`: the corpse rises as its zombie form, clawing its
    /// way out if buried; otherwise it just rots away.
    fn zombify(&mut self, corpse: ObjectId) {
        let Some(o) = self.obj(corpse).cloned() else { return };
        let here = self.here();
        let (pos, buried) = match o.loc {
            ObjLoc::Buried { level, pos } if level == here => (pos, true),
            ObjLoc::Floor { level, pos } if level == here => (pos, false),
            _ => return,
        };
        let zombie = o.corpse_of.and_then(|k| self.zombie_form(k)).filter(|k| !self.w.genocided.contains(k));
        self.destroy_object(corpse);
        let Some(kind) = zombie else { return };
        let spot = if self.monster_at(pos).is_none() && self.w.hero.pos != pos { Some(pos) } else { self.free_spot_near(pos) };
        let Some(spot) = spot else { return };
        let Some(id) = self.make_monster(kind, spot, MakeOpts { peaceful: Some(false), group: false, no_items: true, asleep: Some(false), no_wait: false }) else { return };
        if buried {
            if self.can_see(spot) {
                self.msg(format!("{} claws itself out of the ground!", capitalize(&crate::naming::an(&self.species_name(id)))));
            } else if spot.dist2(self.w.hero.pos) < 25 {
                self.msg("You hear scratching noises.");
            }
        } else if self.can_see(spot) {
            self.msg(format!("{} rises from the dead!", capitalize(&self.mon_nam(id))));
        }
    }
}
