//! Monster spellcasting (`src/mcastu.c`): the mage and cleric spell lists,
//! undirected spells cast while not attacking, and ranged spell rays
//! (`buzzmu()`).

use nethack_content::{Attack, AttackType, Attribute, DamageType, MonFlag, MonsterClass, ObjectClass, Property};

use crate::command::EndKind;
use crate::entity::monster::seen;
use crate::entity::Buc;
use crate::event::RayKind;
use crate::game::Game;
use crate::ids::MonsterId;
use crate::naming::capitalize;

/// `enum mcast_spells` with each spell's level and flags (`mcastu.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Spell {
    PsiBolt,
    OpenWounds,
    CureSelf,
    HasteSelf,
    ConfuseYou,
    StunYou,
    Disappear,
    Paralyze,
    BlindYou,
    WeakenYou,
    DestroyArmor,
    Insects,
    CurseItems,
    Lightning,
    FirePillar,
    Geyser,
    Aggravation,
    SummonMonsters,
    CloneWizard,
    DeathTouch,
}

const INDIRECT: u8 = 1;
const SIGHT: u8 = 2;
const HOSTILE: u8 = 4;

impl Spell {
    fn level(self) -> i32 {
        use Spell::*;
        match self {
            PsiBolt | OpenWounds => 0,
            CureSelf => 1,
            HasteSelf | ConfuseYou => 2,
            StunYou => 3,
            Disappear | Paralyze => 4,
            BlindYou | WeakenYou => 6,
            DestroyArmor | Insects => 8,
            CurseItems => 10,
            Lightning => 11,
            FirePillar => 12,
            Geyser | Aggravation => 13,
            SummonMonsters => 15,
            CloneWizard => 18,
            DeathTouch => 20,
        }
    }

    fn flags(self) -> u8 {
        use Spell::*;
        match self {
            CureSelf | HasteSelf | Disappear => INDIRECT,
            Insects | SummonMonsters | CloneWizard | Aggravation => HOSTILE | INDIRECT | SIGHT,
            _ => HOSTILE | SIGHT,
        }
    }

    fn undirected(self) -> bool {
        self.flags() & INDIRECT != 0
    }
}

/// `mon_cleric_spells[]` and `mon_wizard_spells[]`.
const CLERIC: &[Spell] = &[
    Spell::OpenWounds,
    Spell::CureSelf,
    Spell::ConfuseYou,
    Spell::Paralyze,
    Spell::BlindYou,
    Spell::Insects,
    Spell::CurseItems,
    Spell::Lightning,
    Spell::FirePillar,
    Spell::Geyser,
];
const WIZARD: &[Spell] = &[
    Spell::PsiBolt,
    Spell::CureSelf,
    Spell::HasteSelf,
    Spell::StunYou,
    Spell::Disappear,
    Spell::WeakenYou,
    Spell::DestroyArmor,
    Spell::CurseItems,
    Spell::Aggravation,
    Spell::SummonMonsters,
    Spell::CloneWizard,
    Spell::DeathTouch,
];

/// `nasties[]` in `src/wizard.c`.
const NASTIES: &[&str] = &[
    "COCKATRICE", "ETTIN", "STALKER", "MINOTAUR", "OWLBEAR", "PURPLE_WORM", "XAN", "UMBER_HULK", "XORN", "ZRUTY", "LEOCROTTA",
    "BALUCHITHERIUM", "CARNIVOROUS_APE", "FIRE_ELEMENTAL", "JABBERWOCK", "IRON_GOLEM", "OCHRE_JELLY", "GREEN_SLIME",
    "DISPLACER_BEAST", "GENETIC_ENGINEER", "BLACK_DRAGON", "RED_DRAGON", "ARCH_LICH", "VAMPIRE_LEADER", "MASTER_MIND_FLAYER",
    "DISENCHANTER", "WINGED_GARGOYLE", "STORM_GIANT", "OLOG_HAI", "ELF_NOBLE", "ELVEN_MONARCH", "OGRE_TYRANT", "CAPTAIN",
    "GREMLIN", "SILVER_DRAGON", "ORANGE_DRAGON", "GREEN_DRAGON", "YELLOW_DRAGON", "GUARDIAN_NAGA", "FIRE_GIANT", "ALEAX",
    "COUATL", "HORNED_DEVIL", "BARBED_DEVIL",
];

impl Game {
    /// `cursetxt()`.
    fn cursetxt(&mut self, id: MonsterId, undirected: bool) {
        let Some(m) = self.mon(id) else { return };
        if self.can_see_monster(id) && self.clear_line(m.pos, self.w.hero.pos) {
            let point = if undirected {
                "all around, then curses"
            } else if self.hero_has(Property::Invis) && !self.cat.monster(m.kind).has(MonFlag::SeeInvis) {
                "and curses in your general direction"
            } else {
                "at you, then curses"
            };
            self.msg(format!("{} points {point}.", capitalize(&self.mon_nam(id))));
        } else if self.w.turn % 4 == 0 || self.rng().rn2(4) == 0 {
            self.msg("You hear a mumbled curse.");
        }
    }

    fn is_wizard_of_yendor(&self, id: MonsterId) -> bool {
        self.mon(id).is_some_and(|m| self.cat.monster(m.kind).id == "WIZARD_OF_YENDOR")
    }

    /// `spell_would_be_useless()`.
    fn spell_useless(&mut self, id: MonsterId, spell: Spell) -> bool {
        let Some(m) = self.mon(id).cloned() else { return true };
        if spell.flags() & HOSTILE != 0 && m.peaceful {
            return true;
        }
        if spell.flags() & SIGHT != 0 && !self.clear_line(m.pos, self.w.hero.pos) {
            return true;
        }
        match spell {
            Spell::DeathTouch => (self.hero_has(Property::Antimagic) || self.hero_has(Property::Halluc)) && self.rng().rn2(2) == 0,
            Spell::Geyser => self.rng().rn2(5) == 0,
            Spell::CloneWizard => {
                let wizards = self.w.monsters.iter().filter(|(_, x)| self.cat.monster(x.kind).id == "WIZARD_OF_YENDOR").count();
                !self.is_wizard_of_yendor(id) || wizards > 1
            }
            Spell::Aggravation => {
                let sleepers = self.monsters_here().into_iter().any(|o| o != id && self.mon(o).is_some_and(|x| x.asleep || x.frozen > 0));
                !sleepers && self.rng().rn2(100) != 0
            }
            Spell::HasteSelf => m.speed_mod == crate::entity::SpeedMod::Fast,
            Spell::Disappear => m.invisible || (m.peaceful && !self.hero_has(Property::SeeInvis)),
            Spell::CureSelf => m.hp == m.hpmax,
            Spell::BlindYou => self.w.hero.props.timed(Property::Blinded) > 0,
            _ => false,
        }
    }

    /// `choose_monster_spell()`.
    fn choose_spell(&mut self, id: MonsterId, ad: DamageType) -> Spell {
        let list = match ad {
            DamageType::MageSpell => WIZARD,
            DamageType::ClericSpell => CLERIC,
            _ => return Spell::PsiBolt,
        };
        let maxlev = list[list.len() - 1].level();
        let ml = self.mon(id).map_or(1, |m| m.mlevel.max(1));
        let mut spellval = self.rng().rn2(ml);
        if spellval > maxlev && self.rng().rn2(maxlev) != 0 {
            spellval = self.rng().rn2(maxlev);
        }
        for &s in list.iter().rev() {
            if s.level() <= spellval && !self.spell_useless(id, s) {
                return s;
            }
        }
        list[0]
    }

    fn seen_bit(ad: DamageType) -> u16 {
        match ad {
            DamageType::Fire => seen::FIRE,
            DamageType::Cold => seen::COLD,
            DamageType::MagicMissile => seen::MAGR,
            _ => 0,
        }
    }

    /// `castmu()`. `thinks_found`: it means to attack the hero; `found`: it
    /// knows exactly where the hero is. Returns true if a spell went off.
    pub(crate) fn castmu(&mut self, id: MonsterId, a: &Attack, thinks_found: bool, found: bool) -> bool {
        let Some(m) = self.mon(id).cloned() else { return false };
        let ml = m.mlevel;
        let mut spell = Spell::PsiBolt;
        let listed = matches!(a.ad, DamageType::MageSpell | DamageType::ClericSpell);
        if listed && ml > 0 {
            let mut cnt = 40;
            loop {
                spell = self.choose_spell(id, a.ad);
                if !thinks_found {
                    if !spell.undirected() || self.spell_useless(id, spell) {
                        return false;
                    }
                    break;
                }
                cnt -= 1;
                if cnt == 0 || !self.spell_useless(id, spell) {
                    break;
                }
            }
            if cnt == 0 {
                return false;
            }
        }
        let bit = Self::seen_bit(a.ad);
        if m.cancelled || m.spec_cooldown > 0 || ml == 0 || (bit != 0 && self.m_seenres(id, bit)) {
            self.cursetxt(id, spell.undirected());
            return false;
        }
        if listed {
            if let Some(mm) = self.mon_mut(id) {
                mm.spec_cooldown = if ml < 8 { 10 - ml } else { 2 };
            }
        }
        if !found && thinks_found && !spell.undirected() {
            let who = if self.can_see_monster(id) { capitalize(&self.mon_nam(id)) } else { "Something".into() };
            self.msg(format!("{who} casts a spell at thin air!"));
            return false;
        }
        if self.rng().rn2(ml * 10) < if m.confused { 100 } else { 20 } {
            if self.can_see_monster(id) {
                self.msg(format!("The air crackles around {}.", self.mon_nam(id)));
            }
            return false;
        }
        if self.can_see_monster(id) || !spell.undirected() {
            let who = if self.can_see_monster(id) { capitalize(&self.mon_nam(id)) } else { "Something".into() };
            self.msg(format!("{who} casts a spell{}!", if spell.undirected() { "" } else { " at you" }));
        }
        let mut dmg = if !found {
            0
        } else if a.sides > 0 {
            self.rng().d(ml / 2 + a.dice as i32, a.sides as i32)
        } else {
            self.rng().d(ml / 2 + 1, 6)
        };
        if self.hero_has(Property::HalfSpdam) {
            dmg = (dmg + 1) / 2;
        }
        match a.ad {
            DamageType::Fire => {
                self.msg("You're enveloped in flames.");
                let res = self.hero_has(Property::FireRes);
                self.monsters_see_resist(seen::FIRE, res);
                if res {
                    self.msg("But you resist the effects.");
                    dmg = 0;
                }
            }
            DamageType::Cold => {
                self.msg("You're covered in frost.");
                let res = self.hero_has(Property::ColdRes);
                self.monsters_see_resist(seen::COLD, res);
                if res {
                    self.msg("But you resist the effects.");
                    dmg = 0;
                }
            }
            DamageType::MagicMissile => {
                self.msg("You are hit by a shower of missiles!");
                let res = self.hero_has(Property::Antimagic);
                self.monsters_see_resist(seen::MAGR, res);
                if res {
                    self.msg("The missiles bounce off!");
                    dmg = 0;
                } else {
                    dmg = self.rng().d(ml / 2 + 1, 6);
                }
            }
            DamageType::MageSpell | DamageType::ClericSpell => {
                self.cast_spell(id, dmg, spell);
                dmg = 0;
            }
            _ => {}
        }
        if dmg > 0 {
            self.mdamageu(id, dmg);
        }
        true
    }

    fn mdamageu(&mut self, id: MonsterId, dmg: i32) {
        let k = self.killer_name(id);
        self.hurt_hero(dmg, &k);
    }

    /// `mcast_spell()`.
    fn cast_spell(&mut self, id: MonsterId, dmg: i32, spell: Spell) {
        let ml = self.mon(id).map_or(1, |m| m.mlevel);
        let antimagic = self.hero_has(Property::Antimagic);
        let half = self.hero_has(Property::HalfSpdam);
        let mut dmg = dmg;
        match spell {
            Spell::DeathTouch => {
                dmg = 0;
                self.msg(format!("Oh no, {}'s using the touch of death!", self.pronoun(id)));
                let nonliving = self.w.hero.polymorph.as_ref().is_some_and(|f| {
                    let d = self.cat.monster(f.kind);
                    d.has(MonFlag::Undead) || d.has(MonFlag::Demon) || d.class == MonsterClass::Golem
                });
                if nonliving {
                    self.msg("You seem no deader than before.");
                } else if !antimagic && self.rng().rn2(ml.max(1)) > 12 {
                    if self.hero_has(Property::Halluc) {
                        self.msg("You have an out of body experience.");
                    } else {
                        self.touch_of_death(id);
                    }
                    self.monsters_see_resist(seen::MAGR, false);
                } else {
                    if antimagic {
                        self.monsters_see_resist(seen::MAGR, true);
                    }
                    self.msg("Lucky for you, it didn't work!");
                }
            }
            Spell::CloneWizard => {
                dmg = 0;
                if self.is_wizard_of_yendor(id) {
                    self.msg("Double Trouble...");
                    if let (Some(k), Some(p)) = (self.cat.monster_id("WIZARD_OF_YENDOR"), self.free_spot_near(self.w.hero.pos)) {
                        self.w.uniques_made.retain(|u| *u != k);
                        if let Some(clone) = self.make_monster(k, p, crate::gen::MakeOpts { peaceful: Some(false), asleep: Some(false), ..Default::default() }) {
                            if let Some(c) = self.mon_mut(clone) {
                                c.tame = None;
                            }
                        }
                    }
                }
            }
            Spell::SummonMonsters => {
                dmg = 0;
                let count = self.summon_nasties(id);
                if count > 0 {
                    if self.is_wizard_of_yendor(id) {
                        self.msg(format!("\"Destroy the thief, my pet{}!\"", if count == 1 { "" } else { "s" }));
                    } else {
                        self.msg(if count == 1 { "A monster appears from nowhere!" } else { "Monsters appear from nowhere!" });
                    }
                }
            }
            Spell::Aggravation => {
                dmg = 0;
                self.msg("You feel that monsters are aware of your presence.");
                self.aggravate();
            }
            Spell::CurseItems => {
                dmg = 0;
                self.msg("You feel as if you need some help.");
                self.rndcurse();
            }
            Spell::DestroyArmor => {
                dmg = 0;
                if antimagic {
                    self.monsters_see_resist(seen::MAGR, true);
                    self.msg("A field of force surrounds you!");
                } else if !self.destroy_arm() {
                    self.msg("Your skin itches.");
                } else {
                    self.monsters_see_resist(seen::MAGR, false);
                }
            }
            Spell::WeakenYou => {
                dmg = 0;
                if antimagic {
                    self.monsters_see_resist(seen::MAGR, true);
                    self.msg("You feel momentarily weakened.");
                } else {
                    self.msg("You suddenly feel weaker!");
                    let mut n = (ml - 6).max(1);
                    if half {
                        n = (n + 1) / 2;
                    }
                    let loss = self.rng().rnd(n);
                    let s = self.w.hero.attr_mut(Attribute::Str);
                    *s = (*s - loss).max(3);
                    self.monsters_see_resist(seen::MAGR, false);
                }
            }
            Spell::Disappear => {
                dmg = 0;
                let seen_before = self.can_see_monster(id);
                let name = self.mon_nam(id);
                if let Some(m) = self.mon_mut(id) {
                    m.invisible = true;
                }
                if seen_before {
                    let how = if self.hero_has(Property::SeeInvis) { "becomes transparent" } else { "disappears" };
                    self.msg(format!("{} suddenly {how}!", capitalize(&name)));
                }
            }
            Spell::StunYou => {
                dmg = 0;
                if antimagic || self.hero_has(Property::FreeAction) {
                    self.monsters_see_resist(seen::MAGR, true);
                    if self.w.hero.props.timed(Property::Stunned) == 0 {
                        self.msg("You feel momentarily disoriented.");
                    }
                    self.w.hero.props.add_timeout(Property::Stunned, 1);
                } else {
                    let already = self.w.hero.props.timed(Property::Stunned) > 0;
                    self.msg(if already { "You struggle to keep your balance." } else { "You reel..." });
                    let dice = if self.w.hero.attr(Attribute::Dex) < 12 { 6 } else { 4 };
                    let mut t = self.rng().d(dice, 4);
                    if half {
                        t = (t + 1) / 2;
                    }
                    self.w.hero.props.add_timeout(Property::Stunned, t);
                    self.monsters_see_resist(seen::MAGR, false);
                }
            }
            Spell::HasteSelf => {
                dmg = 0;
                self.monster_speeds_up(id, None);
            }
            Spell::CureSelf => {
                if self.mon(id).is_some_and(|m| m.hp < m.hpmax) {
                    if self.can_see_monster(id) {
                        self.msg(format!("{} looks better.", capitalize(&self.mon_nam(id))));
                    }
                    let n = self.rng().d(3, 6);
                    self.heal_monster(id, n, 0);
                    dmg = 0;
                }
            }
            Spell::PsiBolt | Spell::OpenWounds => {
                if antimagic {
                    self.monsters_see_resist(seen::MAGR, true);
                    dmg = (dmg + 1) / 2;
                } else {
                    self.monsters_see_resist(seen::MAGR, false);
                }
                let text = if spell == Spell::PsiBolt {
                    match dmg {
                        ..=5 => "You get a slight headache.",
                        6..=10 => "Your brain is on fire!",
                        11..=20 => "Your head suddenly aches painfully!",
                        _ => "Your head suddenly aches very painfully!",
                    }
                } else {
                    match dmg {
                        ..=5 => "Your skin itches badly for a moment.",
                        6..=10 => "Wounds appear on your body!",
                        11..=20 => "Severe wounds appear on your body!",
                        _ => "Your body is covered with painful wounds!",
                    }
                };
                self.msg(text);
            }
            Spell::Geyser => {
                self.msg("A sudden geyser slams into you from nowhere!");
                dmg = self.rng().d(8, 6);
                if self.hero_has(Property::HalfPhdam) {
                    dmg = (dmg + 1) / 2;
                }
            }
            Spell::FirePillar => {
                self.msg("A pillar of fire strikes all around you!");
                dmg = self.rng().d(8, 6);
                let res = self.hero_has(Property::FireRes);
                self.monsters_see_resist(seen::FIRE, res);
                if res {
                    dmg = 0;
                }
                if half {
                    dmg = (dmg + 1) / 2;
                }
                self.burn_hero_armor();
            }
            Spell::Lightning => {
                self.msg("A bolt of lightning strikes down at you from above!");
                if self.hero_has(Property::Reflecting) {
                    self.msg("It bounces off you.");
                    self.monsters_see_resist(seen::REFL, true);
                    return;
                }
                dmg = self.rng().d(8, 6);
                let res = self.hero_has(Property::ShockRes);
                self.monsters_see_resist(seen::ELEC, res);
                if res {
                    dmg = 0;
                }
                if half {
                    dmg = (dmg + 1) / 2;
                }
                if !self.blind() {
                    self.msg("You are blinded by the flash!");
                    let t = self.rng().rnd(100);
                    self.w.hero.props.add_timeout(Property::Blinded, t);
                }
            }
            Spell::Insects => {
                dmg = 0;
                self.summon_insects(id);
            }
            Spell::BlindYou => {
                dmg = 0;
                if self.w.hero.props.timed(Property::Blinded) == 0 {
                    self.msg("Scales cover your eyes!");
                    self.w.hero.props.add_timeout(Property::Blinded, if half { 100 } else { 200 });
                }
            }
            Spell::Paralyze => {
                if antimagic || self.hero_has(Property::FreeAction) {
                    self.monsters_see_resist(seen::MAGR, true);
                    if self.w.helpless == 0 {
                        self.msg("You stiffen briefly.");
                    }
                    self.make_helpless(1, "You can move again.");
                } else {
                    if self.w.helpless == 0 {
                        self.msg("You are frozen in place!");
                    }
                    let mut t = 4 + ml;
                    if half {
                        t = (t + 1) / 2;
                    }
                    self.make_helpless(t, "You can move again.");
                    self.monsters_see_resist(seen::MAGR, false);
                }
                dmg = 0;
            }
            Spell::ConfuseYou => {
                dmg = 0;
                if antimagic {
                    self.monsters_see_resist(seen::MAGR, true);
                    self.msg("You feel momentarily dizzy.");
                } else {
                    let already = self.hero_has(Property::Confusion);
                    let mut t = ml;
                    if half {
                        t = (t + 1) / 2;
                    }
                    self.w.hero.props.add_timeout(Property::Confusion, t.max(1));
                    self.msg(format!("You feel {}confused!", if already { "more " } else { "" }));
                    self.monsters_see_resist(seen::MAGR, false);
                }
            }
        }
        if dmg > 0 {
            self.mdamageu(id, dmg);
        }
    }

    /// `touch_of_death()`.
    fn touch_of_death(&mut self, id: MonsterId) {
        let mut dmg = 50 + self.rng().d(8, 6);
        let drain = dmg / 2;
        self.msg("You feel drained...");
        let name = self.cat.monster(self.mon(id).expect("caster").kind).name.clone();
        let reason = format!("the touch of death inflicted by {}", crate::naming::an(&name));
        if self.w.hero.polymorph.is_some() {
            self.rehumanize();
            return;
        }
        if drain >= self.w.hero.hpmax {
            self.hero_dies(&format!("killed by {reason}"), EndKind::Died);
            return;
        }
        let h = &mut self.w.hero;
        let old_hp = h.hp;
        h.hpmax = (h.hpmax - drain).max(h.xlevel.max(1) * 3);
        h.hp = h.hp.min(h.hpmax);
        dmg -= old_hp - h.hp;
        self.hurt_hero(dmg.max(0), &reason);
    }

    /// `nasty()`: summon creatures from `nasties[]` around the hero.
    fn summon_nasties(&mut self, caster: MonsterId) -> usize {
        let Some(c) = self.mon(caster).cloned() else { return 0 };
        let cd = self.cat.monster(c.kind).clone();
        let difcap = cd.difficulty;
        let castalign = cd.alignment.signum();
        let tmp = if self.w.hero.xlevel > 3 { self.w.hero.xlevel / 3 } else { 1 };
        let mut count = 0;
        let rounds = self.rng().rnd(tmp);
        'outer: for _ in 0..rounds {
            for _ in 0..20 {
                if count >= 10 {
                    break 'outer;
                }
                let mut pick = None;
                for _ in 0..10 {
                    let roll = self.rng().rn2(NASTIES.len() as i32) as usize;
                    let k = self.cat.monster_id(NASTIES[roll]);
                    let Some(k) = k else { continue };
                    let d = self.cat.monster(k);
                    let caster_class_clash = (cd.class == MonsterClass::Demon && d.class == MonsterClass::Angel)
                        || (cd.class == MonsterClass::Angel && d.class == MonsterClass::Demon);
                    if (d.difficulty >= difcap && d.attack(AttackType::Magic).is_some()) || caster_class_clash || self.w.genocided.contains(&k) {
                        continue;
                    }
                    pick = Some(k);
                    break;
                }
                let Some(k) = pick else { continue };
                let target = c.hero_seen_at.unwrap_or(self.w.hero.pos);
                let Some(p) = self.free_spot_near(target) else { continue };
                let opts = crate::gen::MakeOpts { peaceful: Some(false), asleep: Some(false), ..Default::default() };
                if let Some(n) = self.make_monster(k, p, opts) {
                    count += 1;
                    let d = self.cat.monster(k).clone();
                    let spec = self.rng().rnd(4);
                    if let Some(x) = self.mon_mut(n) {
                        x.tame = None;
                        x.spec_cooldown = spec;
                    }
                    if d.alignment == 0 || d.alignment.signum() == castalign {
                        break;
                    }
                }
            }
        }
        if count > 0 {
            self.update_vision();
        }
        count
    }

    /// `mcast_insects()`: ants, or snakes when no ants are left.
    fn summon_insects(&mut self, id: MonsterId) {
        let Some(m) = self.mon(id).cloned() else { return };
        let class = if self.random_kind_of_class(MonsterClass::Ant).is_some() { MonsterClass::Ant } else { MonsterClass::Snake };
        let quan = if m.mlevel < 2 { 1 } else { self.rng().rnd(m.mlevel / 2) }.max(3);
        let target = m.hero_seen_at.unwrap_or(self.w.hero.pos);
        let mut made = 0;
        for _ in 0..=quan {
            let Some(p) = self.free_spot_near(target) else { break };
            let Some(k) = self.random_kind_of_class(class) else { continue };
            let opts = crate::gen::MakeOpts { peaceful: Some(false), asleep: Some(false), group: false, ..Default::default() };
            if let Some(n) = self.make_monster(k, p, opts) {
                if let Some(x) = self.mon_mut(n) {
                    x.tame = None;
                }
                made += 1;
            }
        }
        let what = if class == MonsterClass::Snake { "snakes" } else { "insects" };
        let name = capitalize(&self.mon_nam(id));
        if !self.can_see_monster(id) {
            self.msg(format!("You hear someone summoning {what}."));
        } else if made == 0 {
            self.msg(format!("{name} casts at a clump of sticks, but nothing happens."));
        } else if class == MonsterClass::Snake {
            self.msg(format!("{name} transforms a clump of sticks into {what}!"));
        } else {
            self.msg(format!("{name} summons {what}!"));
        }
        self.update_vision();
    }

    /// `aggravate()`: every monster on the level wakes.
    pub(crate) fn aggravate(&mut self) {
        for id in self.monsters_here() {
            let unfreeze = self.rng().rn2(5) == 0;
            if let Some(m) = self.mon_mut(id) {
                m.asleep = false;
                if m.frozen > 0 && unfreeze {
                    m.frozen = 0;
                }
            }
        }
    }

    /// `rndcurse()`: a few carried items become cursed.
    pub(crate) fn rndcurse(&mut self) {
        let magicbane = self.w.hero.equipment.weapon.and_then(|w| self.obj(w)).and_then(|o| o.artifact).is_some_and(|a| self.cat.artifact(a).id == "MAGICBANE");
        if magicbane && self.rng().rn2(20) != 0 {
            self.msg("You feel a malignant aura surround the magic-absorbing blade.");
            return;
        }
        self.msg("You feel a malignant aura surround you.");
        let items: Vec<_> = self.w.hero.inventory.iter().copied().filter(|o| !self.object_is_class(*o, ObjectClass::Coin)).collect();
        if items.is_empty() {
            return;
        }
        let div = self.hero_has(Property::Antimagic) as i32 + self.hero_has(Property::HalfSpdam) as i32 + 1;
        let cnt = self.rng().rnd(6 / div);
        for _ in 0..cnt {
            let o = items[self.rng().rn2(items.len() as i32) as usize];
            let Some(x) = self.obj(o).cloned() else { continue };
            if x.buc == Buc::Cursed {
                continue;
            }
            let intelligent = x.artifact.is_some_and(|a| self.cat.artifact(a).has(nethack_content::ArtifactFlag::Intelligent));
            if intelligent && self.rng().rn2(10) < 8 {
                self.msg(format!("{} resists!", capitalize(&self.your_obj(o))));
                continue;
            }
            if let Some(x) = self.obj_mut(o) {
                x.buc = if x.buc == Buc::Blessed { Buc::Uncursed } else { Buc::Cursed };
            }
        }
    }

    fn hero_worn_armor(&self) -> Vec<crate::ids::ObjectId> {
        let e = &self.w.hero.equipment;
        [e.suit, e.cloak, e.helm, e.shield, e.gloves, e.boots, e.shirt].into_iter().flatten().collect()
    }

    /// `erode_obj()` on a piece of the hero's armor. Returns true if
    /// something happened.
    fn erode_hero_armor(&mut self, o: crate::ids::ObjectId) -> bool {
        use nethack_content::Material::*;
        let Some(x) = self.obj(o).cloned() else { return false };
        let mat = self.cat.object(x.kind).material;
        let (verb, burn) = match mat {
            Cloth | Leather | Wood | Paper | Wax | Veggy | Flesh | Plastic => ("burns", true),
            Iron => ("rusts", false),
            Copper => ("corrodes", false),
            _ => return false,
        };
        let _ = burn;
        let name = self.your_obj(o);
        if x.erode_proof {
            self.msg(format!("Somehow, {name} is not affected."));
            return false;
        }
        if x.eroded < 3 {
            let level = x.eroded + 1;
            if let Some(y) = self.obj_mut(o) {
                y.eroded = level;
            }
            let how = match level {
                1 => "",
                2 => " further",
                _ => " completely",
            };
            self.msg(format!("{}{verb}{how}!", capitalize(&format!("{name} "))));
            return true;
        }
        self.msg(format!("{} crumbles and turns to dust!", capitalize(&name)));
        self.destroy_object(o);
        true
    }

    /// `destroy_arm()`: erode a few random pieces of worn armor.
    fn destroy_arm(&mut self) -> bool {
        let armor = self.hero_worn_armor();
        if armor.is_empty() {
            return false;
        }
        let hits = self.rng().rn2(4) + 1;
        let mut any = false;
        for _ in 0..hits {
            let pieces = self.hero_worn_armor();
            if pieces.is_empty() {
                break;
            }
            let o = pieces[self.rng().rn2(pieces.len() as i32) as usize];
            let before = self.obj(o).is_some();
            if self.erode_hero_armor(o) {
                any = true;
                if before && self.obj(o).is_none() {
                    break;
                }
            }
        }
        if any {
            self.stop_occupation();
        }
        any
    }

    /// `burnarmor()`: one random flammable piece of armor burns.
    fn burn_hero_armor(&mut self) {
        let flammable: Vec<_> = self
            .hero_worn_armor()
            .into_iter()
            .filter(|o| {
                self.otyp(*o).is_some_and(|k| {
                    use nethack_content::Material::*;
                    matches!(self.cat.object(k).material, Cloth | Leather | Wood | Paper | Wax | Veggy | Flesh | Plastic)
                })
            })
            .collect();
        if let Some(&o) = self.rng().choose(&flammable) {
            self.erode_hero_armor(o);
        }
    }

    /// `buzzmu()`: a ray spell at range.
    pub(crate) fn buzzmu(&mut self, id: MonsterId, a: &Attack) -> bool {
        let kind = match a.ad {
            DamageType::MagicMissile => RayKind::MagicMissile,
            DamageType::Fire => RayKind::Fire,
            DamageType::Cold => RayKind::Cold,
            DamageType::Sleep => RayKind::Sleep,
            DamageType::Disintegrate => RayKind::Disintegration,
            DamageType::Elec => RayKind::Lightning,
            DamageType::DrainStr => RayKind::PoisonGas,
            DamageType::Acid => RayKind::Acid,
            _ => return false,
        };
        let cancelled = self.mon(id).is_some_and(|m| m.cancelled);
        let bit = Self::seen_bit(a.ad);
        if cancelled || (bit != 0 && self.m_seenres(id, bit)) {
            self.cursetxt(id, false);
            return false;
        }
        let Some(dir) = self.m_lined_up(id) else { return false };
        if self.rng().rn2(3) == 0 {
            return false;
        }
        let name = crate::magic::ray_name(kind, crate::magic::Source::Spell);
        if self.can_see_monster(id) {
            self.msg(format!("{} zaps you with a {name}!", capitalize(&self.mon_nam(id))));
        }
        let Some(m) = self.mon(id).cloned() else { return false };
        self.buzz(m.pos, kind, dir, a.dice.max(1) as i32, name, m.mlevel, super::Killer::Monster(id));
        true
    }

    /// Undirected spells cast while not attacking (`dochug()`). Returns true
    /// if one went off.
    pub(crate) fn monster_casts_undirected(&mut self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id).cloned() else { return false };
        let attacks = self.cat.monster(m.kind).attacks.clone();
        for a in attacks.iter().filter(|a| a.at == AttackType::Magic && matches!(a.ad, DamageType::MageSpell | DamageType::ClericSpell)) {
            if self.castmu(id, a, false, false) {
                return true;
            }
        }
        false
    }
}
