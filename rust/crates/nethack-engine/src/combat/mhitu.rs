//! A monster attacks the hero (`src/mhitu.c`).

use nethack_content::{Attack, AttackType, Attribute, DamageType, Property};

use crate::event::{Actor, GameEvent};
use crate::game::Game;
use crate::ids::MonsterId;
use crate::naming::capitalize;

/// `AC_VALUE()`: negative AC helps by a random amount.
fn ac_value(ac: i32, rng: &mut crate::rng::Rng) -> i32 {
    if ac >= 0 {
        ac
    } else {
        -rng.rnd(-ac)
    }
}

fn hit_verb(at: AttackType) -> &'static str {
    match at {
        AttackType::Bite => "bites!",
        AttackType::Kick => "kicks!",
        AttackType::Sting => "stings!",
        AttackType::Butt => "butts!",
        AttackType::Touch => "touches you!",
        AttackType::Tentacle => "tentacles suck you!",
        AttackType::Hug => "squeezes you!",
        _ => "hits!",
    }
}

impl Game {
    /// `could_seduce()` for a monster's attack on the hero.
    fn could_seduce(&self, id: MonsterId, ad: DamageType) -> bool {
        let Some(m) = self.mon(id) else { return false };
        let d = self.cat.monster(m.kind);
        if d.has(nethack_content::MonFlag::Animal) {
            return false;
        }
        if m.invisible && !self.hero_has(Property::SeeInvis) && ad == DamageType::Seduce {
            return false;
        }
        let nymph = d.class == nethack_content::MonsterClass::Nymph;
        if !(nymph || d.id == "AMOROUS_DEMON") || !matches!(ad, DamageType::Seduce | DamageType::SuccubusSeduce | DamageType::StealItem) {
            return false;
        }
        let hero_female = self.hero_gender() == crate::hero::Gender::Female;
        m.female != hero_female || nymph
    }

    /// `mattacku()`: every melee attack in the monster's table.
    pub(crate) fn monster_attacks_hero(&mut self, id: MonsterId) {
        if self.hero_out_of_reach_underwater(id) {
            return;
        }
        if self.prayer_invulnerable() {
            if self.w.hero.held_by == Some(id) {
                self.msg(format!("{} loosens its grip slightly.", crate::naming::capitalize(&self.mon_nam(id))));
            } else if self.can_see_monster(id) {
                self.msg(format!("{} starts to attack you, but pulls back.", crate::naming::capitalize(&self.mon_nam(id))));
            } else {
                self.msg("You feel something move nearby.");
            }
            return;
        }
        let Some(m) = self.mon(id).cloned() else { return };
        if self.monster_attacks_with_item(id) {
            return;
        }
        let attacks = self.cat.monster(m.kind).attacks.clone();
        for (i, a) in attacks.iter().enumerate() {
            if self.is_over() || self.mon(id).is_none_or(|mm| !mm.pos.is_adjacent(self.w.hero.pos)) {
                return;
            }
            match a.at {
                AttackType::Gaze => {
                    self.monster_gazes(id, a);
                    continue;
                }
                AttackType::Magic => {
                    self.castmu(id, a, true, true);
                    continue;
                }
                AttackType::Explode => {
                    self.monster_explodes_at_hero(id, a);
                    continue;
                }
                AttackType::Weapon => {
                    let mm = self.mon(id).cloned().expect("attacker");
                    if mm.weapon_check == crate::monitems::WeaponCheck::NeedWeapon || mm.wielded.is_none() {
                        if let Some(x) = self.mon_mut(id) {
                            x.weapon_check = crate::monitems::WeaponCheck::NeedHth;
                        }
                        if self.mon_wield_item(id) {
                            return;
                        }
                    }
                }
                _ => {}
            }
            let melee = matches!(
                a.at,
                AttackType::Claw
                    | AttackType::Bite
                    | AttackType::Kick
                    | AttackType::Butt
                    | AttackType::Touch
                    | AttackType::Sting
                    | AttackType::Hug
                    | AttackType::Tentacle
                    | AttackType::Weapon
            );
            if !melee {
                continue;
            }
            let ac = self.hero_ac();
            let mut tmp = ac_value(ac, &mut self.w.rng) + 10 + m.mlevel;
            if self.w.helpless > 0 {
                tmp += 4;
            }
            if self.hero_has(Property::Invis) && !self.cat.monster(m.kind).has(nethack_content::MonFlag::SeeInvis) {
                tmp -= 2;
            }
            if m.trapped.is_some() {
                tmp -= 2;
            }
            if a.at == AttackType::Weapon {
                if let Some(o) = m.wielded.and_then(|w| self.obj(w)) {
                    tmp += o.spe + self.cat.object(o.kind).oc1;
                }
            }
            let roll = self.rng().rnd(20 + i as i32);
            let name = capitalize(&self.mon_nam(id));
            if tmp.max(1) <= roll {
                let seducer = !m.cancelled && self.could_seduce(id, a.ad);
                if seducer {
                    self.msg(format!("{name} pretends to be friendly."));
                } else {
                    self.msg(format!("{name} {}misses!", if tmp == roll { "just " } else { "" }));
                }
                self.interrupt();
                self.event(GameEvent::Attack { attacker: Actor::Monster(id), defender: Actor::Hero, hit: false, damage: 0 });
                continue;
            }
            self.monster_hits_hero(id, a, &name);
        }
    }

    /// `hitmu()`.
    fn monster_hits_hero(&mut self, id: MonsterId, a: &Attack, name: &str) {
        let was_hidden = self.mon(id).is_some_and(|m| m.hidden);
        self.hidden_attacker_found(id);
        let found = if was_hidden { capitalize(&self.mon_nam(id)) } else { name.to_string() };
        let name = found.as_str();
        let Some(m) = self.mon(id).cloned() else { return };
        let mut dmg = self.attack_damage(m.mlevel, a);
        if a.at == AttackType::Weapon {
            if let Some(w) = m.wielded {
                let hero_kind = self.hero_species();
                dmg += self.weapon_damage(w, hero_kind);
                if self.can_see_monster(id) {
                    self.msg(format!("{name} swings {}.", self.monster_weapon_name(id, w)));
                }
            }
        }
        let rider = matches!(a.ad, DamageType::Death | DamageType::Famine | DamageType::Pestilence);
        let animal = self.cat.monster(m.kind).has(nethack_content::MonFlag::Animal);
        let charms = matches!(a.ad, DamageType::Seduce | DamageType::StealItem) && !animal;
        if !rider && !charms {
            self.msg(format!("{name} {}", hit_verb(a.at)));
        }
        match a.ad {
            DamageType::Seduce | DamageType::StealItem => {
                self.seduce_attack(id);
                return;
            }
            DamageType::StealGold if !m.cancelled => {
                let same = self.cat.monster(self.hero_species()).class == self.cat.monster(m.kind).class;
                if !same {
                    self.steal_gold(id);
                }
            }
            _ => {}
        }
        let resisted = |g: &Game, p: Property| g.hero_has(p);
        let element = match a.ad {
            DamageType::Fire => Some(crate::destroy::Element::Fire),
            DamageType::Cold => Some(crate::destroy::Element::Cold),
            DamageType::Elec => Some(crate::destroy::Element::Elec),
            _ => None,
        };
        if let Some(el) = element.filter(|_| !m.cancelled) {
            if m.mlevel > self.rng().rn2(20) {
                self.destroy_items(None, el, dmg);
                if self.is_over() {
                    return;
                }
            }
        }
        let mut permdmg = false;
        match a.ad {
            DamageType::StealAmulet => {
                if self.rng().rn2(20) == 0 {
                    self.steal_amulet(id);
                }
            }
            DamageType::Death => {
                self.msg(format!("{name} reaches out with its deadly touch."));
                let undead = self.w.hero.polymorph.as_ref().is_some_and(|f| self.cat.monster(f.kind).has(nethack_content::MonFlag::Undead));
                if undead {
                    self.msg("Was that the touch of death?");
                } else {
                    match self.rng().rn2(20) {
                        17..=19 if !resisted(self, Property::Antimagic) => {
                            self.touch_of_death(id);
                            return;
                        }
                        5..=19 => {
                            self.msg("You feel your life force draining away...");
                            permdmg = true;
                        }
                        _ => {
                            self.msg("Lucky for you, it didn't work!");
                            dmg = 0;
                        }
                    }
                }
            }
            DamageType::Famine => {
                self.msg(format!("{name} reaches out, and your body shrivels."));
                let n = self.rng().rn1(40, 40);
                self.w.hero.nutrition -= n;
            }
            DamageType::Pestilence => {
                self.msg(format!("{name} reaches out, and you feel fever and chills."));
                if resisted(self, Property::SickRes) {
                    self.msg("You feel a slight illness.");
                } else {
                    let sick = self.w.hero.props.timed(Property::Sick);
                    let con = self.w.hero.attr(Attribute::Con);
                    let t = if sick > 0 { sick / 3 + 1 } else { self.rng().rn1(con, 20) };
                    self.msg("You feel very sick.");
                    self.make_sick(t, true, crate::hero::SICK_NONVOMITABLE);
                    self.set_sick_cause(self.cat.monster(m.kind).name.clone());
                }
            }
            DamageType::Stick if !m.cancelled && self.w.hero.held_by.is_none() => self.set_ustuck(id),
            DamageType::Fire if resisted(self, Property::FireRes) => {
                self.msg("You're not affected.");
                dmg = 0;
            }
            DamageType::Cold if resisted(self, Property::ColdRes) => {
                self.msg("You're not affected.");
                dmg = 0;
            }
            DamageType::Elec if resisted(self, Property::ShockRes) => {
                self.msg("You're not affected.");
                dmg = 0;
            }
            DamageType::Acid => {
                if resisted(self, Property::AcidRes) {
                    dmg = 0;
                } else {
                    self.msg("You are covered in acid!  It burns!");
                }
            }
            DamageType::Sleep => {
                if !resisted(self, Property::SleepRes) && self.w.helpless == 0 && self.rng().rn2(5) == 0 {
                    self.msg("You are put to sleep!");
                    let t = self.rng().rnd(10);
                    self.make_helpless(t, "You wake up.");
                }
            }
            DamageType::Paralyze => {
                if self.w.helpless == 0 && self.rng().rn2(3) == 0 {
                    if resisted(self, Property::FreeAction) {
                        self.msg("You momentarily stiffen.");
                    } else {
                        self.msg("You are frozen!");
                        let t = self.rng().rnd(10);
                        self.make_helpless(t, "You can move again.");
                    }
                }
            }
            DamageType::Stun => {
                let t = self.rng().rnd(4);
                self.w.hero.props.add_timeout(Property::Stunned, t);
                self.msg("You stagger...");
            }
            DamageType::Confuse => {
                if self.rng().rn2(4) == 0 {
                    let t = self.rng().rn1(3, 2);
                    self.w.hero.props.add_timeout(Property::Confusion, t);
                    self.msg("You feel confused!");
                }
            }
            DamageType::Blind => {
                if !self.blind() {
                    self.msg("You can't see!");
                }
                self.w.hero.props.add_timeout(Property::Blinded, dmg.max(1));
                dmg = 0;
            }
            DamageType::DrainStr => {
                if self.rng().rn2(8) == 0 {
                    self.poison_hero(id, a, Attribute::Str);
                }
            }
            DamageType::DrainDex => {
                if self.rng().rn2(8) == 0 {
                    self.poison_hero(id, a, Attribute::Dex);
                }
            }
            DamageType::DrainCon => {
                if self.rng().rn2(8) == 0 {
                    self.poison_hero(id, a, Attribute::Con);
                }
            }
            DamageType::Stone => {
                if self.rng().rn2(3) == 0 {
                    self.msg("You hear a hissing!");
                    if !resisted(self, Property::StoneRes) && self.w.hero.props.timed(Property::Stoned) == 0 && self.rng().rn2(10) == 0 {
                        self.w.hero.props.set_timeout(Property::Stoned, 5);
                    }
                }
            }
            DamageType::DrainLife => {
                if self.rng().rn2(3) == 0 && !resisted(self, Property::DrainRes) {
                    self.lose_level(Some("life drainage"));
                }
            }
            DamageType::DrainInt => {
                if let Some(h) = self.w.hero.equipment.helm.filter(|_| self.rng().rn2(8) != 0) {
                    self.msg(format!("Your {} blocks the attack to your head.", self.xname(h)));
                    return;
                }
                self.eat_hero_brain(id, dmg);
                return;
            }
            _ => {}
        }
        if self.hero_has(Property::HalfPhdam) && a.ad == DamageType::Phys {
            dmg = (dmg + 1) / 2;
        }
        if permdmg {
            let perm = self.rng().rn2(dmg / 2 + 1);
            let floor = self.w.hero.xlevel;
            let h = &mut self.w.hero;
            h.hpmax = if h.hpmax - perm > floor { h.hpmax - perm } else { h.hpmax.min(floor) };
            h.hp = h.hp.min(h.hpmax);
        }
        self.event(GameEvent::Attack { attacker: Actor::Monster(id), defender: Actor::Hero, hit: true, damage: dmg });
        let killer = self.killer_name(id);
        self.hurt_hero(dmg, &killer);
    }

    /// A mind flayer's tentacles (`mhitm_ad_drin()` and `eat_brains()`).
    fn eat_hero_brain(&mut self, id: MonsterId, dmg: i32) {
        let dmg = if self.hero_has(Property::HalfPhdam) { (dmg + 1) / 2 } else { dmg };
        self.event(GameEvent::Attack { attacker: Actor::Monster(id), defender: Actor::Hero, hit: true, damage: dmg });
        let killer = self.killer_name(id);
        self.hurt_hero(dmg, &killer);
        if self.is_over() {
            return;
        }
        self.msg("Your brain is eaten!");
        if self.w.hero.attr(Attribute::Int) <= 3 {
            self.msg("Your last thought fades away.");
            self.hero_dies("killed by brainlessness", crate::command::EndKind::Died);
            return;
        }
        let loss = self.rng().rnd(2);
        let int = self.w.hero.attr_mut(Attribute::Int);
        *int = (*int - loss).max(3);
        self.msg("You feel stupid!");
        if self.rng().rn2(5) == 0 && !self.w.hero.spells.is_empty() {
            let total = self.w.hero.spells.len();
            let n = self.rng().rn2(total as i32 + 1) as usize;
            for s in self.w.hero.spells.iter_mut().skip(total - n) {
                s.retention = 0;
            }
        }
        if self.rng().rn2(5) == 0 {
            let n = self.rng().rnd(2);
            self.drain_skills(n);
        }
    }

    pub(crate) fn hero_species(&self) -> nethack_content::MonsterKind {
        match &self.w.hero.polymorph {
            Some(f) => f.kind,
            None => {
                let id = &self.cat.races[self.w.hero.race].monster;
                self.cat.monster_id(id).unwrap_or(nethack_content::MonsterKind(0))
            }
        }
    }

    /// "her dagger", for "The gnome swings her dagger."
    fn monster_weapon_name(&self, id: MonsterId, w: crate::ids::ObjectId) -> String {
        let whose = match self.pronoun(id) {
            "she" => "her",
            "he" => "his",
            _ => "its",
        };
        format!("{whose} {}", self.xname(w))
    }

    /// `AD_DRST` and kin: `poisoned()` by the attack (`mpoisons_subj()`).
    fn poison_hero(&mut self, id: MonsterId, a: &Attack, attr: Attribute) {
        let subj = match a.at {
            AttackType::Weapon => {
                if self.mon(id).and_then(|m| m.wielded).is_some_and(|w| self.is_poisoned(w)) {
                    "weapon"
                } else {
                    "attack"
                }
            }
            AttackType::Touch => "contact",
            AttackType::Gaze => "gaze",
            AttackType::Bite => "bite",
            _ => "sting",
        };
        let reason = format!("{}'s {subj}", capitalize(&self.mon_nam(id)));
        let species = self.species_name(id);
        self.poisoned(&reason, attr, &species, 30, false);
    }

    /// `losexp()`: at level 1 a `drainer` kills; without one, experience
    /// just resets.
    pub(crate) fn lose_level(&mut self, drainer: Option<&str>) {
        let h = &mut self.w.hero;
        if h.xlevel <= 1 {
            match drainer {
                Some(d) => self.hero_dies(&format!("killed by {d}"), crate::command::EndKind::Died),
                None => h.exp = 0,
            }
            return;
        }
        let old = h.xlevel;
        h.xlevel -= 1;
        h.exp = crate::hero::exp_for_level(h.xlevel) - 1;
        let hp_loss = (h.hpmax / old).max(1);
        h.hpmax = (h.hpmax - hp_loss).max(1);
        h.hp = h.hp.min(h.hpmax);
        self.msg(format!("Goodbye level {old}."));
        self.lose_skill_slots(1);
    }
}
