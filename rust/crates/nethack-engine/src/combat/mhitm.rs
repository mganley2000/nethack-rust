//! One monster attacks another (`src/mhitm.c`); pets use this.

use nethack_content::AttackType;

use super::Killer;
use crate::event::{Actor, GameEvent};
use crate::game::Game;
use crate::ids::MonsterId;
use crate::naming::capitalize;

impl Game {
    /// `mattackm()`: melee attacks of `attacker` against `defender`.
    pub(crate) fn monster_attacks_monster(&mut self, attacker: MonsterId, defender: MonsterId) {
        let (Some(a), Some(_)) = (self.mon(attacker).cloned(), self.mon(defender)) else { return };
        let attacks = self.cat.monster(a.kind).attacks.clone();
        self.wake_monster(defender);
        for (i, atk) in attacks.iter().enumerate() {
            let Some(d) = self.mon(defender).cloned() else { return };
            if !matches!(
                atk.at,
                AttackType::Claw
                    | AttackType::Bite
                    | AttackType::Kick
                    | AttackType::Butt
                    | AttackType::Touch
                    | AttackType::Sting
                    | AttackType::Hug
                    | AttackType::Tentacle
                    | AttackType::Weapon
            ) {
                continue;
            }
            let mut tmp = self.monster_ac(defender) + a.mlevel;
            if !d.can_act() {
                tmp += 4;
            }
            if d.invisible && !self.cat.monster(a.kind).has(nethack_content::MonFlag::SeeInvis) {
                tmp -= 2;
            }
            let seen = self.can_see_monster(attacker) || self.can_see_monster(defender);
            let (an, dn) = (capitalize(&self.mon_nam(attacker)), self.mon_nam(defender));
            if tmp <= self.rng().rnd(20 + i as i32) {
                if seen {
                    self.msg(format!("{an} misses {dn}."));
                }
                self.event(GameEvent::Attack { attacker: Actor::Monster(attacker), defender: Actor::Monster(defender), hit: false, damage: 0 });
                continue;
            }
            let mut dmg = self.attack_damage(a.mlevel, atk);
            if atk.at == AttackType::Weapon {
                if let Some(w) = a.wielded {
                    dmg += self.weapon_damage(w, d.kind);
                }
            }
            if seen {
                let verb = match atk.at {
                    AttackType::Bite => "bites",
                    AttackType::Kick => "kicks",
                    AttackType::Sting => "stings",
                    AttackType::Butt => "butts",
                    AttackType::Touch => "touches",
                    _ => "hits",
                };
                self.msg(format!("{an} {verb} {dn}."));
            }
            self.event(GameEvent::Attack { attacker: Actor::Monster(attacker), defender: Actor::Monster(defender), hit: true, damage: dmg });
            let dead = match self.mon_mut(defender) {
                Some(m) => {
                    m.hp -= dmg;
                    m.hp < 1
                }
                None => true,
            };
            if dead {
                self.monster_dies(defender, Killer::Monster(attacker));
                return;
            }
        }
    }
}
