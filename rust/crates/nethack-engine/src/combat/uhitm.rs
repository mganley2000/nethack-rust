//! The hero hits a monster (`src/uhitm.c`).

use super::Killer;
use crate::event::{Actor, GameEvent};
use crate::game::Game;
use crate::ids::MonsterId;
use crate::naming::capitalize;

/// Roles whose bare hands are trained (`martial_bonus()`).
const MARTIAL: &[&str] = &["Monk", "Samurai"];

impl Game {
    /// Total enchantment of worn rings of one kind (`u.uhitinc`, `u.udaminc`).
    pub(crate) fn ring_bonus(&self, kind: &str) -> i32 {
        let e = &self.w.hero.equipment;
        [e.left_ring, e.right_ring].into_iter().flatten().filter(|r| self.is_kind(*r, kind)).filter_map(|r| self.obj(r)).map(|o| o.spe).sum()
    }

    /// `find_roll_to_hit()`: the hero hits if this beats `rnd(20)`.
    fn hero_to_hit(&self, id: MonsterId) -> i32 {
        let Some(m) = self.mon(id) else { return 0 };
        let mut tmp = 1 + self.luck() + self.hit_bonus_from_stats() + self.monster_ac(id) + self.w.hero.xlevel;
        if m.stunned || m.flee > 0 || m.asleep {
            tmp += 2;
        }
        if m.frozen > 0 {
            tmp += 4;
        }
        if let Some(w) = self.w.hero.equipment.weapon {
            if let Some(o) = self.obj(w) {
                let def = self.cat.object(o.kind);
                if def.class == nethack_content::ObjectClass::Weapon || def.skill.is_some() {
                    tmp += o.spe + def.oc1;
                }
            }
        } else if MARTIAL.contains(&self.cat.roles[self.w.hero.role].name.as_str()) {
            tmp += 2;
        }
        tmp += self.ring_bonus("RIN_INCREASE_ACCURACY");
        let enc = self.encumbrance();
        if enc > 0 {
            tmp -= enc * 2 - 1;
        }
        if self.w.hero.trapped.is_some() {
            tmp -= 3;
        }
        tmp
    }

    /// Melee attack on an adjacent monster (`attack()` / `hmon()`).
    pub(crate) fn hero_melee(&mut self, id: MonsterId) {
        let Some(m) = self.mon(id).cloned() else { return };
        self.wake_monster(id);
        if m.peaceful && !m.is_tame() {
            if let Some(mm) = self.mon_mut(id) {
                mm.peaceful = false;
                mm.angered = true;
            }
            self.w.hero.alignment_record -= 1;
        }
        let name = self.mon_nam(id);
        let roll = self.rng().rnd(20);
        if self.hero_to_hit(id) <= roll {
            self.msg(format!("You miss {name}."));
            self.event(GameEvent::Attack { attacker: Actor::Hero, defender: Actor::Monster(id), hit: false, damage: 0 });
            return;
        }
        let mut dmg = match self.w.hero.equipment.weapon {
            Some(w) => self.weapon_damage(w, m.kind),
            None => {
                let martial = MARTIAL.contains(&self.cat.roles[self.w.hero.role].name.as_str());
                if martial {
                    let dex = self.w.hero.attr(nethack_content::Attribute::Dex);
                    self.rng().rnd(4) + self.rng().rn2(dex / 3 + 1)
                } else {
                    self.rng().rnd(2)
                }
            }
        };
        dmg = (dmg + self.damage_bonus_from_str() + self.ring_bonus("RIN_INCREASE_DAMAGE")).max(1);
        self.event(GameEvent::Attack { attacker: Actor::Hero, defender: Actor::Monster(id), hit: true, damage: dmg });
        let dead = match self.mon_mut(id) {
            Some(mm) => {
                mm.hp -= dmg;
                mm.hp < 1
            }
            None => false,
        };
        if dead {
            self.monster_dies(id, Killer::Hero);
            return;
        }
        self.msg(format!("You hit {name}!"));
        if self.w.flags.confuse_touch {
            self.w.flags.confuse_touch = false;
            self.msg("Your hands stop glowing red.");
            if !self.monster_resists(id, self.w.hero.xlevel) {
                if let Some(mm) = self.mon_mut(id) {
                    mm.confused = true;
                }
                if self.can_see_monster(id) {
                    self.msg(format!("{} appears confused.", capitalize(&self.mon_nam(id))));
                }
            }
        }
        if self.mon(id).is_some_and(|mm| mm.hp < mm.hpmax / 4) && self.rng().rn2(3) == 0 {
            if let Some(mm) = self.mon_mut(id) {
                mm.flee = mm.flee.max(10);
            }
            if self.can_see_monster(id) {
                self.msg(format!("{} turns to flee.", capitalize(&self.mon_nam(id))));
            }
        }
    }
}
