//! Wands, spells, wishes, and prayer (`src/zap.c`, `src/spell.c`,
//! `src/objnam.c` wishing, `src/pray.c`).

mod pray;
mod spell;
mod wish;
pub(crate) mod zap;

pub(crate) use zap::{effect_name, ray_name, Source};

use crate::game::Game;

/// Spells that get the role's healing bonus (`spelheal`).
const HEALING_SPELLS: &[&str] =
    &["SPE_HEALING", "SPE_EXTRA_HEALING", "SPE_CURE_BLINDNESS", "SPE_CURE_SICKNESS", "SPE_RESTORE_ABILITY", "SPE_REMOVE_CURSE"];

fn isqrt(n: i32) -> i32 {
    (n.max(0) as f64).sqrt() as i32
}

impl Game {
    fn worn_metallic(&self, slot: Option<crate::ids::ObjectId>) -> bool {
        slot.and_then(|o| self.otyp(o)).is_some_and(|k| self.cat.object(k).material.is_metallic())
    }

    /// `percent_success()`: chance in percent to cast known spell `index`.
    pub(crate) fn spell_success(&self, index: usize) -> i32 {
        let Some(spell) = self.w.hero.spells.get(index) else { return 0 };
        let book = self.cat.object(spell.book);
        let role = &self.cat.roles[self.w.hero.role];
        let eq = &self.w.hero.equipment;
        let robe = eq.cloak.is_some_and(|c| self.is_kind(c, "ROBE"));

        let mut caster = role.spell_base;
        if self.worn_metallic(eq.suit) {
            caster += if robe { role.spell_armor / 2 } else { role.spell_armor };
        } else if robe {
            caster -= role.spell_armor;
        }
        if eq.shield.is_some() {
            caster += role.spell_shield;
        }
        if self.worn_metallic(eq.helm) && !eq.helm.is_some_and(|h| self.is_kind(h, "HELM_OF_BRILLIANCE")) {
            caster += 4;
        }
        if self.worn_metallic(eq.gloves) {
            caster += 6;
        }
        if self.worn_metallic(eq.boots) {
            caster += 2;
        }
        if book.id == role.special_spell {
            caster += role.special_spell_bonus;
        }
        if HEALING_SPELLS.contains(&book.id.as_str()) {
            caster += role.spell_heal;
        }
        caster = caster.min(20);

        let level = book.spell_level().max(1);
        let mut chance = 11 * self.w.hero.attr(role.spell_stat) / 2;
        let school = book.skill.as_deref().unwrap_or("");
        let skill = self.w.hero.skills.level(school).max(crate::skills::UNSKILLED) as i32 - 1;
        let difficulty = (level - 1) * 4 - (skill * 6 + self.w.hero.xlevel / 3 + 1);
        if difficulty > 0 {
            chance -= isqrt(900 * difficulty + 2000);
        } else {
            chance += (15 * -difficulty / level).min(20);
        }
        chance = chance.clamp(0, 120);
        if let Some(shield) = eq.shield {
            let small = self.cat.object_id("SMALL_SHIELD").map_or(30, |k| self.cat.object(k).weight);
            if self.obj_weight(shield) > small {
                chance /= if book.id == role.special_spell { 2 } else { 4 };
            }
        }
        chance = chance * (20 - caster) / 15 - caster;
        chance.clamp(0, 100)
    }
}
