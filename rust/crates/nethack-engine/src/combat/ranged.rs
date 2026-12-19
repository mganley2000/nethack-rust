//! Monster attacks that are not plain melee: breath, spit, gaze, and spells
//! (`src/mthrowu.c`, `src/mcastu.c`, `gazemu()` in `src/mhitu.c`), and the
//! passive defenses the hero triggers by hitting (`passive()` in
//! `src/uhitm.c`).

use nethack_content::{Attack, AttackType, DamageType, MonsterDef, Property};

use super::Killer;
use crate::command::EndKind;
use crate::event::{GameEvent, RayKind};
use crate::game::Game;
use crate::geom::Dir;
use crate::ids::MonsterId;
use crate::naming::capitalize;

/// `BOLT_LIM`.
const BOLT_LIM: i32 = 8;

fn breath_ray(ad: DamageType) -> Option<(RayKind, &'static str)> {
    Some(match ad {
        DamageType::MagicMissile => (RayKind::MagicMissile, "blast of missiles"),
        DamageType::Fire => (RayKind::Fire, "blast of fire"),
        DamageType::Cold => (RayKind::Cold, "blast of frost"),
        DamageType::Sleep => (RayKind::Sleep, "blast of sleep gas"),
        DamageType::Disintegrate => (RayKind::Disintegration, "blast of disintegration"),
        DamageType::Elec => (RayKind::Lightning, "blast of lightning"),
        DamageType::DrainStr => (RayKind::PoisonGas, "blast of poison gas"),
        DamageType::Acid => (RayKind::Acid, "blast of acid"),
        _ => return None,
    })
}

impl Game {
    /// The hero is in a straight line from the monster, in range, in sight.
    fn lined_up(&self, id: MonsterId) -> Option<Dir> {
        let m = self.mon(id)?;
        let hero = self.w.hero.pos;
        let (dx, dy) = (hero.x - m.pos.x, hero.y - m.pos.y);
        let straight = dx == 0 || dy == 0 || dx.abs() == dy.abs();
        if !straight || m.pos.dist(hero) > BOLT_LIM || !self.clear_line(m.pos, hero) {
            return None;
        }
        m.pos.dir_to(hero)
    }

    /// Breath, spit, and gaze from a distance. Returns true if the monster
    /// used its move.
    pub(crate) fn monster_ranged(&mut self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id).cloned() else { return false };
        if m.cancelled {
            return false;
        }
        let def = self.cat.monster(m.kind).clone();
        let Some(dir) = self.lined_up(id) else { return false };
        for a in &def.attacks {
            match a.at {
                AttackType::Breath if m.spec_cooldown == 0 && self.rng().rn2(3) == 0 => {
                    let ad = if a.ad == DamageType::RandomBreath {
                        [DamageType::MagicMissile, DamageType::Fire, DamageType::Cold, DamageType::Sleep, DamageType::Disintegrate, DamageType::Elec, DamageType::DrainStr, DamageType::Acid]
                            [self.rng().rn2(8) as usize]
                    } else {
                        a.ad
                    };
                    let Some((kind, name)) = breath_ray(ad) else { continue };
                    if self.can_see_monster(id) {
                        self.msg(format!("{} breathes {}!", capitalize(&self.mon_nam(id)), name.trim_start_matches("blast of ")));
                    }
                    let cooldown = 10 + self.rng().rn2(20);
                    if let Some(mm) = self.mon_mut(id) {
                        mm.spec_cooldown = cooldown;
                    }
                    self.buzz(m.pos, kind, dir, m.mlevel / 2 + 1, name, m.mlevel, Killer::Monster(id));
                    return true;
                }
                AttackType::Spit if self.rng().rn2(3) == 0 => {
                    self.monster_spits(id, a);
                    return true;
                }
                AttackType::Gaze => {
                    if self.monster_gazes(id, a) {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    fn monster_spits(&mut self, id: MonsterId, a: &Attack) {
        let Some(m) = self.mon(id).cloned() else { return };
        let venom = if a.ad == DamageType::Blind { "blinding venom" } else { "acid venom" };
        let name = capitalize(&self.mon_nam(id));
        self.msg(format!("{name} spits venom!"));
        self.event(GameEvent::Projectile { from: m.pos, to: self.w.hero.pos, object: venom.into() });
        let ac = self.hero_ac();
        if ac + 8 <= self.rng().rnd(20) {
            self.msg(format!("The {venom} misses you."));
            return;
        }
        if a.ad == DamageType::Blind {
            self.msg("The blinding venom blinds you!");
            let t = self.rng().d(a.dice.max(1) as i32, a.sides.max(1) as i32).max(5);
            self.w.hero.props.add_timeout(Property::Blinded, t);
        } else if self.hero_has(Property::AcidRes) {
            self.msg("The acid venom hits you, but it doesn't hurt.");
        } else {
            self.msg("The acid venom hits you!");
            let d = self.rng().d(2, 6);
            let k = self.killer_name(id);
            self.hurt_hero(d, &k);
        }
    }

    /// `gazemu()`. Returns true if the gaze did something.
    pub(crate) fn monster_gazes(&mut self, id: MonsterId, a: &Attack) -> bool {
        if self.blind() || !self.can_see_monster(id) {
            return false;
        }
        let name = self.mon_nam(id);
        match a.ad {
            DamageType::Stone => {
                if self.hero_has(Property::Reflecting) {
                    self.msg(format!("{}'s gaze is reflected by you.", capitalize(&name)));
                    return true;
                }
                self.msg(format!("You meet {name}'s gaze."));
                if !self.hero_has(Property::StoneRes) {
                    self.msg("You turn to stone...");
                    self.hero_dies(&format!("killed by catching {name}'s gaze"), EndKind::Died);
                }
                true
            }
            DamageType::Confuse if self.rng().rn2(5) == 0 => {
                self.msg(format!("You are confused by {name}'s gaze!"));
                let t = self.rng().d(3, 4);
                self.w.hero.props.add_timeout(Property::Confusion, t);
                true
            }
            DamageType::Fire if self.rng().rn2(5) == 0 => {
                self.msg(format!("{} attacks you with a fiery gaze!", capitalize(&name)));
                if self.hero_has(Property::FireRes) {
                    self.msg("The fire doesn't feel hot!");
                } else {
                    let d = self.rng().d(a.dice.max(1) as i32, a.sides.max(1) as i32);
                    let k = self.killer_name(id);
                    self.hurt_hero(d, &k);
                }
                true
            }
            _ => false,
        }
    }

    /// `castmu()`: a spellcaster's melee-range spell.
    pub(crate) fn monster_casts(&mut self, id: MonsterId, a: &Attack) {
        let Some(m) = self.mon(id).cloned() else { return };
        let name = capitalize(&self.mon_nam(id));
        let ml = m.mlevel;
        if m.cancelled || ml == 0 || self.rng().rn2(ml * 10) < if m.confused { 100 } else { 20 } {
            if self.can_see_monster(id) {
                self.msg(format!("The air crackles around {}.", self.mon_nam(id)));
            }
            return;
        }
        if self.can_see_monster(id) {
            self.msg(format!("{name} casts a spell!"));
        }
        let mut dmg = self.rng().d(ml / 2 + 1, 6);
        if self.hero_has(Property::Antimagic) {
            dmg = (dmg + 1) / 2;
        }
        match a.ad {
            DamageType::ClericSpell => self.msg("Your skin itches badly for a moment."),
            _ => self.msg(if dmg > 15 { "Your brain is on fire!" } else { "You get a bad headache!" }),
        }
        let k = self.killer_name(id);
        self.hurt_hero(dmg, &k);
    }

    /// `passive()`: what hitting a monster does back to the hero.
    pub(crate) fn passive_defense(&mut self, def: &MonsterDef, mlevel: i32, hit: bool, alive: bool, name: &str, bare_handed: bool) {
        for a in def.attacks.iter().filter(|a| a.at == AttackType::None) {
            let tmp = self.rng().d(mlevel + 1, a.sides.max(1) as i32).min(127);
            match a.ad {
                DamageType::Acid if hit && self.rng().rn2(2) == 0 => {
                    if self.hero_has(Property::AcidRes) {
                        self.msg(format!("You are splashed by {name}'s acid, but it doesn't hurt."));
                    } else {
                        self.msg(format!("You are splashed by {name}'s acid!"));
                        self.hurt_hero(tmp, &format!("{name}'s acid"));
                    }
                }
                DamageType::Stone if hit && bare_handed && !self.hero_has(Property::StoneRes) => {
                    self.msg(format!("You touch {name} with your bare hands."));
                    self.msg("You turn to stone...");
                    self.hero_dies(&format!("killed by touching {name}"), EndKind::Died);
                    return;
                }
                _ if !alive || self.rng().rn2(3) == 0 => {}
                DamageType::Paralyze if def.id == "FLOATING_EYE" && !self.blind() => {
                    if self.hero_has(Property::Reflecting) {
                        self.msg(format!("{}'s gaze is reflected by you.", capitalize(name)));
                    } else if self.hero_has(Property::FreeAction) {
                        self.msg(format!("You momentarily stiffen in {name}'s gaze!"));
                    } else {
                        self.msg(format!("You are frozen by {name}'s gaze!"));
                        let wise = self.w.hero.attr(nethack_content::Attribute::Wis) > 12 || self.rng().rn2(4) != 0;
                        self.make_helpless(if wise { tmp } else { 127 }, "You can move again.");
                    }
                }
                DamageType::Cold => {
                    if self.hero_has(Property::ColdRes) {
                        self.msg("You feel a mild chill.");
                    } else {
                        self.msg("You are suddenly very cold!");
                        self.hurt_hero(tmp, name);
                    }
                }
                DamageType::Fire => {
                    if self.hero_has(Property::FireRes) {
                        self.msg("You feel mildly warm.");
                    } else {
                        self.msg("You are suddenly very hot!");
                        self.hurt_hero(tmp, name);
                    }
                }
                DamageType::Elec => {
                    if self.hero_has(Property::ShockRes) {
                        self.msg("You feel a mild tingle.");
                    } else {
                        self.msg("You are jolted with electricity!");
                        self.hurt_hero(tmp, name);
                    }
                }
                DamageType::Stun => {
                    self.msg("You stagger...");
                    self.w.hero.props.add_timeout(Property::Stunned, tmp);
                }
                _ => {}
            }
        }
    }
}
