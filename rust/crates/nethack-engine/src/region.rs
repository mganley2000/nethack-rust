//! Gas clouds (`src/region.c`): poison clouds from scrolls of stinking
//! cloud that block sight, choke what is inside, and thin out over time.

use nethack_content::{MonFlag, Property, Resist};
use serde::{Deserialize, Serialize};

use crate::combat::Killer;
use crate::geom::Pos;
use crate::ids::MonsterId;
use crate::naming::capitalize;

/// `MAX_CLOUD_SIZE`.
const MAX_CLOUD_SIZE: usize = 150;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GasCloud {
    pub cells: Vec<Pos>,
    /// Turns left (`ttl`); negative never runs out.
    pub ttl: i32,
    /// Damage per turn to those inside; 0 for harmless steam.
    pub damage: i32,
    /// Made by the hero, who gets the blame for what it kills.
    pub by_hero: bool,
}

impl crate::game::Game {
    pub(crate) fn gas_at(&self, p: Pos) -> bool {
        self.lvl().clouds.iter().any(|c| c.cells.contains(&p))
    }

    /// `valid_cloud_pos()`.
    fn valid_cloud_pos(&self, p: Pos) -> bool {
        if !p.is_ok() {
            return false;
        }
        let t = self.lvl().terrain(p);
        t.is_walkable() || t.is_liquid()
    }

    /// `can_center_cloud()`.
    pub(crate) fn can_center_cloud(&self, p: Pos) -> bool {
        self.valid_cloud_pos(p) && self.can_see(p) && p.dist2(self.w.hero.pos) < 32
    }

    fn hero_in_gas(&self) -> bool {
        self.lvl().clouds.iter().any(|c| c.damage > 0 && c.cells.contains(&self.w.hero.pos))
    }

    /// `create_gas_cloud()`: spread from `center` through up to `size`
    /// squares by a randomized breadth-first search.
    pub(crate) fn create_gas_cloud(&mut self, center: Pos, size: usize, damage: i32, by_hero: bool) {
        let size = size.clamp(1, MAX_CLOUD_SIZE);
        let was_inside = self.hero_in_gas();
        let mut cells = vec![center];
        let mut i = 0;
        while i < cells.len() && cells.len() < size {
            let here = cells[i];
            i += 1;
            let mut dirs = [(0, -1), (0, 1), (-1, 0), (1, 0)];
            for k in (1..=4).rev() {
                let j = self.rng().rn2(k as i32) as usize;
                dirs.swap(j, k - 1);
            }
            let mut nvalid = 0;
            for (dx, dy) in dirs {
                let p = here.offset(dx, dy);
                if self.valid_cloud_pos(p) {
                    nvalid += 1;
                    if nvalid == 4 && self.rng().rn2(2) == 0 {
                        continue;
                    }
                    if !cells.contains(&p) {
                        cells.push(p);
                    }
                }
                if cells.len() >= size {
                    break;
                }
            }
        }
        let base = self.rng().rn1(3, 4);
        let ttl = base * size as i32 / cells.len() as i32;
        self.lvl_mut().clouds.push(GasCloud { cells, ttl, damage, by_hero });
        if !was_inside && self.lvl().clouds.iter().any(|c| c.cells.contains(&self.w.hero.pos)) {
            self.msg(format!("You are enveloped in a cloud of {}!", if damage > 0 { "noxious gas" } else { "steam" }));
        }
        self.update_vision();
    }

    /// `run_regions()` for gas clouds, once a turn: age them, then choke
    /// whatever is inside.
    pub(crate) fn gas_cloud_tick(&mut self) {
        if self.lvl().clouds.is_empty() {
            return;
        }
        let mut changed = false;
        let mut clouds = std::mem::take(&mut self.lvl_mut().clouds);
        clouds.retain_mut(|c| {
            if c.ttl < 0 {
                return true;
            }
            c.ttl -= 1;
            if c.ttl > 0 {
                return true;
            }
            if c.damage >= 5 {
                c.damage /= 2;
                c.ttl = 2;
                return true;
            }
            changed = true;
            false
        });
        self.lvl_mut().clouds = clouds.clone();
        for c in &clouds {
            if c.damage < 1 {
                continue;
            }
            if c.cells.contains(&self.w.hero.pos) {
                self.hero_in_gas_cloud(c.damage);
                if self.is_over() {
                    return;
                }
            }
            let victims: Vec<MonsterId> = c.cells.iter().filter_map(|p| self.monster_at(*p)).collect();
            for v in victims {
                self.monster_in_gas_cloud(v, c.damage, c.by_hero);
            }
        }
        if changed {
            self.update_vision();
        }
    }

    /// `inside_gas_cloud()` for the hero.
    fn hero_in_gas_cloud(&mut self, dam: i32) {
        let breathless = self.hero_has(Property::MagicalBreathing)
            || self.w.hero.polymorph.as_ref().is_some_and(|f| self.cat.monster(f.kind).has(MonFlag::Breathless));
        if breathless {
            return;
        }
        if !self.blind() {
            self.msg("Your eyes sting.");
            self.w.hero.props.add_timeout(Property::Blinded, 1);
        }
        if self.hero_has(Property::PoisonRes) {
            self.msg("You cough!");
            return;
        }
        self.msg("Something is burning your lungs!");
        self.msg("You cough and spit blood!");
        let mut d = self.rng().rnd(dam) + 5;
        if self.hero_has(Property::HalfPhdam) {
            d = (d + 1) / 2;
        }
        self.hurt_hero(d, "a gas cloud");
    }

    /// `inside_gas_cloud()` for a monster.
    fn monster_in_gas_cloud(&mut self, id: MonsterId, dam: i32, by_hero: bool) {
        let Some(m) = self.mon(id).cloned() else { return };
        let d = self.cat.monster(m.kind).clone();
        if d.has(MonFlag::Breathless) {
            return;
        }
        if self.can_see_monster(id) || m.pos.dist2(self.w.hero.pos) < 8 {
            self.msg(format!("{} coughs!", capitalize(&self.mon_nam(id))));
        }
        self.wake_monster(id);
        if by_hero && m.peaceful {
            self.anger(id);
        }
        if !d.has(MonFlag::NoEyes) {
            if let Some(mm) = self.mon_mut(id) {
                mm.blinded = mm.blinded.max(1);
            }
        }
        if d.resists(Resist::Poison) {
            return;
        }
        let hurt = self.rng().rnd(dam) + 5;
        self.damage_monster(id, hurt, if by_hero { Killer::Hero } else { Killer::Trap });
    }
}
