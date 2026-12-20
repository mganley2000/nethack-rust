//! Explosions (`src/explode.c`): fireballs and cones of cold cast at
//! Skilled, gas spores, spheres and lights, and scrolls of fire.

use nethack_content::{Attack, DamageType, Property, Resist};

use crate::combat::Killer;
use crate::event::{Blast, GameEvent};
use crate::game::Game;
use crate::geom::Pos;
use crate::ids::MonsterId;
use crate::naming::{an, capitalize, possessive};
use crate::world::{Terrain, TrapKind};

/// Where an explosion came from (`explode()`'s `olet`), which sets the
/// messages, the blame, and how hard monsters find it to resist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExplSource {
    /// The hero's spell (`olet` 0).
    Spell,
    /// A scroll of fire.
    Scroll,
    /// A gas spore or sphere (`MON_EXPLODE`).
    Monster,
    /// A broken wand (`WAND_CLASS`, the "retributive strike").
    Wand,
}

fn element(blast: Blast) -> Option<crate::destroy::Element> {
    match blast {
        Blast::Fire => Some(crate::destroy::Element::Fire),
        Blast::Cold => Some(crate::destroy::Element::Cold),
        Blast::Lightning => Some(crate::destroy::Element::Elec),
        _ => None,
    }
}

impl Game {
    fn hero_resists_blast(&self, blast: Blast) -> bool {
        let p = match blast {
            Blast::Magic => Property::Antimagic,
            Blast::Fire => Property::FireRes,
            Blast::Cold => Property::ColdRes,
            Blast::Disintegration => Property::DisintRes,
            Blast::Lightning => Property::ShockRes,
            Blast::Poison => Property::PoisonRes,
            Blast::Acid => Property::AcidRes,
            Blast::Physical => return false,
        };
        self.hero_has(p)
    }

    fn monster_resists_blast(&self, id: MonsterId, blast: Blast) -> bool {
        let Some(m) = self.mon(id) else { return false };
        let d = self.cat.monster(m.kind);
        match blast {
            Blast::Magic => self.monster_resists_magic(id),
            Blast::Fire => d.resists(Resist::Fire),
            Blast::Cold => d.resists(Resist::Cold),
            Blast::Disintegration => d.resists(Resist::Disint),
            Blast::Lightning => d.resists(Resist::Elec),
            Blast::Poison => d.resists(Resist::Poison),
            Blast::Acid => d.resists(Resist::Acid),
            Blast::Physical => false,
        }
    }

    /// `wake_nearto()`: monsters within squared distance `dist2` wake.
    pub(crate) fn wake_nearto(&mut self, center: Pos, dist2: i32) {
        for m in self.monsters_here() {
            if self.mon(m).is_some_and(|mm| mm.pos.dist2(center) < dist2) {
                self.wake_monster(m);
            }
        }
    }

    /// `zap_over_floor()` for what an explosion does to the ground.
    fn blast_floor(&mut self, p: Pos, blast: Blast) {
        let seen = self.can_see(p);
        let new = match (blast, self.lvl().terrain(p)) {
            (Blast::Fire, Terrain::Ice) => Some((Terrain::Pool, "The ice crackles and melts.")),
            (Blast::Cold, Terrain::Pool | Terrain::Moat) => Some((Terrain::Ice, "The water freezes.")),
            (Blast::Cold, Terrain::Lava) => Some((Terrain::Room, "The lava cools and solidifies.")),
            _ => None,
        };
        if let Some((t, text)) = new {
            self.lvl_mut().set_terrain(p, t);
            self.event(GameEvent::TerrainChanged { pos: p, terrain: t });
            if seen {
                self.msg(text);
            }
        }
        if blast == Blast::Fire && self.lvl().trap_at(p).is_some_and(|t| t.kind == TrapKind::Web) {
            self.lvl_mut().remove_trap(p);
            if seen {
                self.msg("A web bursts into flames!");
            }
        }
    }

    /// `explode()`: `what` ("fireball", "gas spore's explosion") fills the
    /// squares around `center`, doing `dam` to everything not resistant.
    /// `by` takes the credit for monsters it kills.
    pub(crate) fn explode(&mut self, center: Pos, blast: Blast, dam: i32, what: &str, source: ExplSource, by: Killer) {
        let cells: Vec<Pos> = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| center.offset(dx, dy))).filter(|p| p.is_ok()).collect();
        let visible = cells.iter().any(|p| self.can_see(*p));
        let deaf = self.hero_has(Property::Deaf);
        let mut what = what.to_string();
        let mut told = false;
        if visible {
            self.event(GameEvent::Explosion { center, blast });
        } else {
            if source == ExplSource::Monster {
                what = "explosion".into();
            }
            if !deaf && source != ExplSource::Scroll {
                self.msg("You hear a blast.");
                told = true;
            }
        }
        if !deaf && !told {
            self.msg("Boom!");
        }

        let hero = self.w.hero.pos;
        let mut hero_hurt = None;
        let level = match source {
            ExplSource::Scroll => 9,
            _ => self.w.hero.xlevel,
        };
        if dam > 0 {
            for &p in &cells {
                if p == hero {
                    hero_hurt = Some(!self.hero_resists_blast(blast));
                }
                self.blast_floor(p, blast);
                let Some(m) = self.monster_at(p) else { continue };
                let seen = self.can_see(p);
                let name = self.mon_nam(m);
                if seen {
                    self.msg(format!("{} is caught in the {what}!", capitalize(&name)));
                }
                let itemdmg = match element(blast) {
                    Some(el) => self.destroy_items(Some(m), el, dam),
                    None => 0,
                };
                if self.monster_resists_blast(m, blast) {
                    if by == Killer::Hero && self.mon(m).is_some_and(|mm| mm.peaceful && !mm.is_tame()) {
                        self.anger(m);
                    }
                    self.wake_monster(m);
                    if itemdmg > 0 {
                        self.damage_monster(m, itemdmg, by);
                    }
                    continue;
                }
                let mut mdam = dam;
                if self.monster_resists(m, level) {
                    if seen {
                        self.msg(format!("{} resists the {what}!", capitalize(&name)));
                    }
                    mdam = (dam + 1) / 2;
                }
                let def = self.mon(m).map(|mm| self.cat.monster(mm.kind).clone()).expect("monster");
                if (blast == Blast::Fire && def.resists(Resist::Cold)) || (blast == Blast::Cold && def.resists(Resist::Fire)) {
                    mdam *= 2;
                }
                self.damage_monster(m, mdam + itemdmg, by);
            }
        }

        if let Some(harmed) = hero_hurt {
            if source != ExplSource::Scroll {
                self.msg(format!("You are caught in the {what}!"));
            }
            use crate::entity::monster::seen;
            let bit = match blast {
                Blast::Magic => Some(seen::MAGR),
                Blast::Fire => Some(seen::FIRE),
                Blast::Cold => Some(seen::COLD),
                Blast::Lightning => Some(seen::ELEC),
                Blast::Acid => Some(seen::ACID),
                _ => None,
            };
            if let Some(bit) = bit {
                self.monsters_see_resist(bit, !harmed);
            }
            if let Some(el) = element(blast) {
                self.destroy_items(None, el, dam);
                if self.is_over() {
                    return;
                }
            }
            if harmed {
                let mut damu = dam;
                if source == ExplSource::Wand {
                    match self.cat.roles[self.w.hero.role].name.as_str() {
                        "Priest" | "Monk" | "Wizard" => damu /= 5,
                        "Healer" | "Knight" => damu /= 2,
                        _ => {}
                    }
                }
                if matches!(blast, Blast::Physical | Blast::Acid) && self.hero_has(Property::HalfPhdam) {
                    damu = (damu + 1) / 2;
                }
                let him = if self.hero_gender() == crate::hero::Gender::Female { ("her", "her") } else { ("him", "his") };
                let cause = match source {
                    ExplSource::Spell | ExplSource::Wand => format!("caught {}self in {} own {what}", him.0, him.1),
                    ExplSource::Monster | ExplSource::Scroll => format!("killed by {}", an(&what)),
                };
                let fatal = self.w.hero.polymorph.is_none() && self.w.hero.hp - damu < 1;
                if fatal && !self.praying() {
                    self.msg(if source == ExplSource::Scroll { format!("The {what} is fatal.") } else { "It is fatal.".to_string() });
                }
                self.hurt_hero_as(damu, &cause);
            }
        }
        self.wake_nearto(center, (dam * dam).max(50));
    }

    /// `mon_explodes()`: a gas spore or sphere bursts at `pos`. The monster
    /// is already gone; `species` names it for the messages.
    pub(crate) fn monster_bursts(&mut self, species: &str, pos: Pos, level: i32, a: &Attack, by: Killer) {
        let dmg = if a.dice > 0 {
            self.rng().d(a.dice as i32, a.sides as i32)
        } else if a.sides > 0 {
            self.rng().d(level + 1, a.sides as i32)
        } else {
            0
        };
        let blast = match a.ad {
            DamageType::Fire => Blast::Fire,
            DamageType::Cold => Blast::Cold,
            DamageType::Elec => Blast::Lightning,
            DamageType::Acid => Blast::Acid,
            DamageType::DrainStr => Blast::Poison,
            DamageType::MagicMissile => Blast::Magic,
            _ => Blast::Physical,
        };
        let what = format!("{} explosion", possessive(species));
        self.explode(pos, blast, dmg, &what, ExplSource::Monster, by);
    }

    /// `explmu()`: a sphere or light throws itself at the hero.
    pub(crate) fn monster_explodes_at_hero(&mut self, id: MonsterId, a: &Attack) {
        let Some(m) = self.mon(id).cloned() else { return };
        if m.cancelled {
            return;
        }
        let def = self.cat.monster(m.kind).clone();
        let tmp = self.rng().d(a.dice as i32, a.sides as i32);
        let seen = self.can_see_monster(id);
        self.msg(format!("{} explodes!", if seen { capitalize(&self.mon_nam(id)) } else { "It".to_string() }));
        match a.ad {
            DamageType::Cold | DamageType::Fire | DamageType::Elec => {
                let species = def.name.clone();
                let pos = m.pos;
                self.monster_dies_msg(id, Killer::Trap, false);
                if self.mon(id).is_none() {
                    self.monster_bursts(&species, pos, def.level, a, Killer::Trap);
                }
                return;
            }
            DamageType::Blind => {
                if !self.blind() {
                    let mut tmp = tmp;
                    let blinded = seen || {
                        tmp /= 2;
                        tmp > 0 && self.rng().rnd(tmp) > self.w.hero.xlevel
                    };
                    if blinded {
                        self.msg("You are blinded by a blast of light!");
                        self.w.hero.props.add_timeout(Property::Blinded, tmp.max(1));
                    } else {
                        self.msg("You get the impression it was not terribly bright.");
                    }
                }
            }
            DamageType::Hallucinate => {
                let immune = self.blind() || self.hero_has(Property::HallucRes);
                self.monster_dies_msg(id, Killer::Trap, false);
                if !immune {
                    let already = self.hero_has(Property::Halluc);
                    if !already {
                        self.msg("You are caught in a blast of kaleidoscopic light!");
                    }
                    self.w.hero.props.add_timeout(Property::Halluc, tmp);
                    self.msg(if already { "You seem unaffected." } else { "You are freaked out." });
                }
                return;
            }
            _ => {}
        }
        if self.mon(id).is_some() {
            self.monster_dies_msg(id, Killer::Trap, false);
        }
    }
}
