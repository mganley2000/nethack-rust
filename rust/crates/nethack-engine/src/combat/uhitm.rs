//! The hero hits a monster (`src/uhitm.c`).

use nethack_content::AttackType;

use super::Killer;
use crate::event::{Actor, GameEvent};
use crate::game::Game;
use crate::ids::MonsterId;
use crate::naming::capitalize;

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
        let eq = &self.w.hero.equipment;
        if self.cat.roles[self.w.hero.role].name == "Monk" && self.w.hero.polymorph.is_none() {
            if eq.suit.is_some() {
                tmp -= self.cat.roles[self.w.hero.role].spell_armor;
            } else if eq.weapon.is_none() && eq.shield.is_none() {
                tmp += self.w.hero.xlevel / 3 + 2;
            }
        }
        if let Some(w) = eq.weapon {
            if let Some(o) = self.obj(w) {
                let def = self.cat.object(o.kind);
                if def.class == nethack_content::ObjectClass::Weapon || def.skill.is_some() {
                    tmp += o.spe + def.oc1;
                }
            }
        }
        if self.weapon_form_attack() {
            tmp += self.weapon_hit_bonus(eq.weapon);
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

    /// The hero attacks with a weapon or hands rather than a monster
    /// form's claws and bites (`AT_WEAP`), so skills apply.
    fn weapon_form_attack(&self) -> bool {
        self.w.hero.polymorph.as_ref().is_none_or(|f| self.cat.monster(f.kind).attacks.iter().any(|a| a.at == AttackType::Weapon))
    }

    /// Melee attack on an adjacent monster (`attack()` / `hmon()`).
    pub(crate) fn hero_melee(&mut self, id: MonsterId) {
        let Some(m) = self.mon(id).cloned() else { return };
        let def = self.cat.monster(m.kind).clone();
        self.hypocrite_check(id);
        self.wakeup(id);
        self.wipe_engraving_here(3);
        if m.is_tame() {
            // abuse_dog(): hitting a pet wears its loyalty thin.
            if let Some(mm) = self.mon_mut(id) {
                mm.abuse += 1;
                let t = mm.tame.unwrap_or(1) - 1;
                if t <= 0 {
                    mm.tame = None;
                    mm.peaceful = false;
                } else {
                    mm.tame = Some(t);
                }
            }
        } else if m.peaceful {
            self.anger(id);
            self.w.hero.alignment_record -= 1;
        }
        let name = self.mon_nam(id);
        let bare = self.w.hero.equipment.weapon.is_none() && self.w.hero.equipment.gloves.is_none();
        self.exercise(nethack_content::Attribute::Str, true);
        let roll = self.rng().rnd(20);
        let to_hit = self.hero_to_hit(id);
        if to_hit > roll {
            self.exercise(nethack_content::Attribute::Dex, true);
        }
        if to_hit <= roll {
            self.msg(format!("You miss {name}."));
            self.event(GameEvent::Attack { attacker: Actor::Hero, defender: Actor::Monster(id), hit: false, damage: 0 });
            self.passive_defense(&def, m.mlevel, false, true, &name, bare);
            return;
        }
        let form_attack = self.w.hero.polymorph.as_ref().and_then(|f| {
            self.cat.monster(f.kind).attacks.iter().copied().find(|a| !matches!(a.at, AttackType::None | AttackType::Weapon | AttackType::Magic))
        });
        let weapon = self.w.hero.equipment.weapon;
        let (mut dmg, trains) = match (weapon, form_attack) {
            (Some(w), _) => {
                let d = self.weapon_damage(w, m.kind);
                (d, d > 1 && self.weapon_skill(Some(w)).is_some())
            }
            (None, Some(a)) => {
                let lvl = self.w.hero.polymorph.as_ref().map_or(1, |f| self.cat.monster(f.kind).level);
                (self.attack_damage(lvl, &a), false)
            }
            _ => {
                let martial = self.martial();
                let d = self.rng().rnd(if martial { 4 } else { 2 });
                let extra = if martial {
                    let dex = self.w.hero.attr(nethack_content::Attribute::Dex);
                    self.rng().rn2(dex / 3 + 1)
                } else {
                    0
                };
                (d + extra, d > 1)
            }
        };
        if trains {
            dmg += self.weapon_dam_bonus(weapon);
            if let Some(skill) = self.weapon_skill(weapon) {
                self.use_skill(&skill, 1);
            }
        }
        dmg = (dmg + self.damage_bonus_from_str() + self.ring_bonus("RIN_INCREASE_DAMAGE")).max(1);
        let poison = weapon.filter(|w| self.is_poisoned(*w)).map(|w| (w, self.hero_weapon_poison(w, id, &mut dmg)));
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
            if let Some((w, p)) = poison {
                self.weapon_poison_messages(super::poison::WeaponPoison { wore_off: p.wore_off, ..Default::default() }, w, id);
            }
            self.passive_defense(&def, m.mlevel, true, false, &name, bare);
            return;
        }
        let verb = match weapon.and_then(|w| self.otyp(w)).map(|k| self.cat.object(k)) {
            Some(d) if d.armor == Some(nethack_content::ArmorCategory::Shield) || d.id == "HEAVY_IRON_BALL" => "bash",
            Some(d) if d.skill.as_deref() == Some("P_WHIP") => "lash",
            _ if self.cat.roles[self.w.hero.role].name == "Barbarian" => "smite",
            _ => "hit",
        };
        let punct = if self.can_see_monster(id) && dmg > 4 { "!" } else { "." };
        self.msg(format!("You {verb} {name}{punct}"));
        if let Some((w, p)) = poison {
            if self.weapon_poison_messages(p, w, id) {
                self.passive_defense(&def, m.mlevel, true, false, &name, bare);
                return;
            }
        }
        self.passive_defense(&def, m.mlevel, true, true, &name, bare);
        if self.is_over() || self.mon(id).is_none() {
            return;
        }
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
