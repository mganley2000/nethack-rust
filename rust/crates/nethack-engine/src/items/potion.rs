//! Drinking potions (`src/potion.c`).

use nethack_content::{Attribute, ObjectClass, Property};

use crate::action::Arrival;
use crate::entity::Buc;
use crate::game::{Act, Game};
use crate::ids::ObjectId;

const ATTR_GAIN: [&str; 6] = ["strong", "smart", "wise", "agile", "tough", "charismatic"];

/// `fmt_elapsed_time()`: " 2 minutes and 5 seconds", or " none".
pub(crate) fn fmt_elapsed_time(secs: u64) -> String {
    let eseconds = secs % 60;
    let etim = secs / 60;
    let eminutes = etim % 60;
    let ehours = (etim / 60) % 24;
    let edays = etim / 60 / 24;
    let mut fieldcnt = (edays > 0) as i32 + (ehours > 0) as i32 + (eminutes > 0) as i32 + (eseconds > 0) as i32;
    if fieldcnt == 0 {
        return " none".into();
    }
    let mut out = String::new();
    let plur = |n: u64, w: &str| if n == 1 { w.to_string() } else { format!("{w}s") };
    if edays > 0 {
        out.push_str(&format!(" {edays} {}", plur(edays, "day")));
        if fieldcnt > 1 {
            out.push_str(if fieldcnt == 2 { " and" } else { "," });
        }
        fieldcnt -= 1;
    }
    if ehours > 0 {
        out.push_str(&format!(" {ehours} {}", plur(ehours, "hour")));
        if fieldcnt > 1 {
            out.push_str(if fieldcnt == 2 { " and" } else { "," });
        }
        fieldcnt -= 1;
    }
    if eminutes > 0 {
        out.push_str(&format!(" {eminutes} {}", plur(eminutes, "minute")));
        if fieldcnt > 1 {
            out.push_str(" and");
        }
    }
    if eseconds > 0 {
        out.push_str(&format!(" {eseconds} {}", plur(eseconds, "second")));
    }
    out
}

impl Game {
    /// `dodrink()`.
    pub(crate) fn quaff(&mut self, item: Option<ObjectId>) -> Act {
        let Some(id) = item else {
            return self.ask_item("What do you want to drink?", "drink", |g, id| g.object_is_class(id, ObjectClass::Potion));
        };
        if !self.carried(id) || !self.object_is_class(id, ObjectClass::Potion) {
            self.msg("That is a silly thing to drink.");
            return Act::Free;
        }
        let potion = if self.obj(id).is_some_and(|o| o.quantity > 1) { self.split_object(id, 1) } else { id };
        self.detach_object(potion);
        let obvious = self.potion_effect(potion);
        if obvious {
            self.learn_type(potion);
        }
        self.destroy_object(potion);
        Act::Took
    }

    /// `peffects()`. Returns whether the hero could tell what it was.
    pub(crate) fn potion_effect(&mut self, potion: ObjectId) -> bool {
        let Some(o) = self.obj(potion).cloned() else { return false };
        let id = self.cat.object(o.kind).id.clone();
        let bc = o.buc.sign();
        let blessed = o.buc == Buc::Blessed;
        let cursed = o.buc == Buc::Cursed;
        let props = |g: &mut Game, p: Property, t: i32| g.w.hero.props.add_timeout(p, t);
        match id.as_str() {
            "POT_WATER" if !blessed && !cursed => {
                self.msg("This tastes like water.");
                self.w.hero.nutrition += self.rng().rnd(10);
                return false;
            }
            "POT_WATER" => {
                let form = self.hero_species();
                let fd = self.cat.monster(form);
                let hates = fd.has(nethack_content::MonFlag::Undead) || fd.has(nethack_content::MonFlag::Demon);
                let half = |g: &Game, d: i32| if g.hero_has(Property::HalfPhdam) { (d + 1) / 2 } else { d };
                if hates || self.w.hero.alignment == crate::hero::Alignment::Chaotic {
                    if blessed {
                        self.msg("This burns like acid!");
                        self.exercise(Attribute::Con, false);
                        let d = self.rng().d(2, 6);
                        let d = half(self, d);
                        self.hurt_hero_as(d, "killed by a potion of holy water");
                    } else {
                        self.msg("You feel quite proud of yourself.");
                        let d = self.rng().d(2, 6);
                        self.heal_hero(d, 0, false, false);
                        self.exercise(Attribute::Con, true);
                    }
                } else if blessed {
                    self.msg("You feel full of awe.");
                    self.make_sick(0, true, crate::hero::SICK_VOMITABLE | crate::hero::SICK_NONVOMITABLE);
                    self.exercise(Attribute::Wis, true);
                    self.exercise(Attribute::Con, true);
                } else {
                    if self.w.hero.alignment == crate::hero::Alignment::Lawful {
                        self.msg("This burns like acid!");
                        let d = self.rng().d(2, 6);
                        let d = half(self, d);
                        self.hurt_hero_as(d, "killed by a potion of unholy water");
                    } else {
                        self.msg("You feel full of dread.");
                    }
                    self.exercise(Attribute::Con, false);
                }
                return false;
            }
            "POT_FRUIT_JUICE" | "POT_SEE_INVISIBLE" => {
                let juice = id == "POT_FRUIT_JUICE";
                let diluted = o.diluted;
                let fruit = if diluted { "reconstituted slime mold juice" } else { "slime mold juice" };
                if cursed && !juice {
                    self.msg(if self.hero_has(Property::Halluc) { "Yecch!  This tastes overripe." } else { "Yecch!  This tastes rotten." });
                } else if self.hero_has(Property::Halluc) {
                    self.msg(format!("This tastes like 10% real {fruit} all-natural beverage."));
                } else {
                    self.msg(format!("This tastes like {fruit}."));
                }
                self.w.hero.nutrition += if blessed { 10 } else { 0 } + 10 * (2 + bc);
                if !juice && !cursed {
                    if blessed {
                        self.w.hero.props.intrinsic.insert(Property::SeeInvis);
                    } else {
                        let t = self.rng().rn1(100, 750);
                        props(self, Property::SeeInvis, t);
                    }
                    self.w.hero.props.set_timeout(Property::Blinded, 0);
                }
                return false;
            }
            "POT_BOOZE" => {
                self.msg("Ooph!  This tastes like liquid fire!");
                let t = self.rng().d(3, 8);
                props(self, Property::Confusion, t);
                self.w.hero.nutrition += 10 * (2 + bc);
                if !blessed {
                    self.heal_hero(1, 0, false, false);
                }
                if cursed {
                    self.msg("You pass out.");
                    let t = self.rng().rnd(15);
                    self.make_helpless(t, "You awake with a headache.");
                }
            }
            "POT_HEALING" => {
                self.msg("You feel better.");
                let amount = self.rng().d(6 + 2 * bc, 4);
                self.heal_hero(amount, if blessed { 1 } else { 0 }, !cursed, false);
            }
            "POT_EXTRA_HEALING" => {
                self.msg("You feel much better.");
                let amount = self.rng().d(6 + 2 * bc, 8);
                self.heal_hero(amount, if blessed { 5 } else if cursed { 0 } else { 2 }, !cursed, true);
                self.w.hero.props.set_timeout(Property::Halluc, 0);
            }
            "POT_FULL_HEALING" => {
                self.msg("You feel completely healed.");
                self.heal_hero(400, 4 + 4 * bc, !cursed, true);
                self.w.hero.props.set_timeout(Property::Halluc, 0);
            }
            "POT_GAIN_ENERGY" => {
                self.msg("Magical energy courses through your body.");
                let dice = if blessed { 3 } else if cursed { 1 } else { 2 };
                let mut num = self.rng().d(dice, 6);
                if cursed {
                    num = -num;
                }
                let h = &mut self.w.hero;
                h.pwmax = (h.pwmax + num).max(0);
                h.pw = (h.pw + 3 * num).clamp(0, h.pwmax);
            }
            "POT_GAIN_LEVEL" => {
                if cursed {
                    let up = self.w.dungeon.stairs_dest(self.here(), true);
                    match up {
                        Some(dest) => {
                            self.msg("You rise up, through the ceiling!");
                            self.change_level(dest, Arrival::Random);
                        }
                        None => self.msg("You have an uneasy feeling."),
                    }
                } else {
                    self.msg("You feel more experienced.");
                    let need = crate::hero::exp_for_level(self.w.hero.xlevel) - self.w.hero.exp;
                    self.gain_experience(need.max(0));
                }
            }
            "POT_GAIN_ABILITY" => {
                if cursed {
                    self.msg("Ulch!  That potion tasted foul!");
                    return false;
                }
                let attrs: Vec<usize> = if blessed { (0..6).collect() } else { vec![self.rng().rn2(6) as usize] };
                let race_max = self.cat.races[self.w.hero.race].attr_max;
                let mut any = false;
                for a in attrs {
                    if self.w.hero.attrs[a] < race_max[a] {
                        self.w.hero.attrs[a] += 1;
                        self.w.hero.attr_max[a] = self.w.hero.attr_max[a].max(self.w.hero.attrs[a]);
                        self.msg(format!("You feel {}!", ATTR_GAIN[a]));
                        any = true;
                    }
                }
                if !any {
                    self.msg("You feel that wasn't very nourishing.");
                    return false;
                }
            }
            "POT_RESTORE_ABILITY" => {
                if cursed {
                    self.msg("Ulch!  This makes you feel mediocre!");
                    return false;
                }
                self.msg("Wow!  This makes you feel great!");
                let h = &mut self.w.hero;
                for a in 0..6 {
                    h.attrs[a] = h.attrs[a].max(h.attr_max[a]);
                }
            }
            "POT_CONFUSION" => {
                self.msg("Huh, What?  Where am I?");
                let t = self.rng().rn1(7, 16 - 8 * bc);
                props(self, Property::Confusion, t);
            }
            "POT_HALLUCINATION" => {
                self.msg("Oh wow!  Everything seems so cosmic!");
                let t = self.rng().rn1(200, 600 - 300 * bc);
                props(self, Property::Halluc, t);
            }
            "POT_BLINDNESS" => {
                self.msg("It suddenly gets dark.");
                let t = self.rng().rn1(200, 250 - 125 * bc);
                props(self, Property::Blinded, t);
            }
            "POT_SLEEPING" => {
                if self.hero_has(Property::SleepRes) || self.hero_has(Property::FreeAction) {
                    self.msg("You yawn.");
                    return false;
                }
                self.msg("You suddenly fall asleep!");
                let t = self.rng().rnd(13 - 6 * bc);
                self.make_helpless(t, "You wake up.");
            }
            "POT_PARALYSIS" => {
                if self.hero_has(Property::FreeAction) {
                    self.msg("You stiffen momentarily.");
                    return false;
                }
                self.msg(if self.levitating() { "You are motionlessly suspended." } else { "Your feet are frozen to the floor!" });
                let t = self.rng().rn1(10, 25 - 12 * bc);
                self.make_helpless(t, "You can move again.");
            }
            "POT_SPEED" if self.hero_has(Property::WoundedLegs) && !cursed => self.heal_legs(),
            "POT_SPEED" => {
                self.msg("You are suddenly moving much faster.");
                let t = self.rng().rn1(10, 100 + 60 * bc);
                props(self, Property::Fast, t);
            }
            "POT_LEVITATION" => {
                if cursed {
                    self.msg("You hit your head on the ceiling.");
                    let d = self.rng().rnd(10);
                    self.hurt_hero(d, "colliding with the ceiling");
                    props(self, Property::Levitation, 1);
                } else {
                    self.msg("You start to float in the air!");
                    let t = if blessed { self.rng().rn1(50, 250) } else { self.rng().rn1(140, 10) };
                    props(self, Property::Levitation, t);
                }
            }
            "POT_INVISIBILITY" => {
                self.msg("Gee!  All of a sudden, you can't see yourself.");
                if blessed {
                    self.w.hero.props.intrinsic.insert(Property::Invis);
                } else {
                    let t = self.rng().rn1(15, 31);
                    props(self, Property::Invis, t);
                }
                if cursed {
                    self.msg("For some reason, you feel your presence is known.");
                    self.w.hero.props.add_timeout(Property::AggravateMonster, 100);
                }
            }
            "POT_MONSTER_DETECTION" => {
                let others = self.monsters_here().len();
                if others == 0 && !blessed {
                    self.msg("You feel threatened.");
                    return false;
                }
                self.msg("You sense the presence of monsters.");
                let t = if blessed { self.rng().rn1(40, 21) } else { 2 };
                props(self, Property::DetectMonsters, t);
            }
            "POT_OBJECT_DETECTION" => {
                if !self.detect_objects(|_, _| true) {
                    self.msg("You have a strange feeling for a moment, then it passes.");
                    return false;
                }
                self.msg("You detect the presence of objects.");
            }
            "POT_ENLIGHTENMENT" => {
                if cursed {
                    self.msg("You have an uneasy feeling...");
                    return false;
                }
                self.msg("You feel self-knowledgeable...");
                let a = self.w.hero.attr_mut(Attribute::Int);
                *a = (*a + if blessed { 1 } else { 0 }).min(25);
                self.enlightenment();
            }
            "POT_SICKNESS" => {
                self.msg("Yecch!  This stuff tastes like poison.");
                if self.hero_has(Property::PoisonRes) {
                    self.msg("(But in fact it was mildly stale fruit juice.)");
                    let d = self.rng().rnd(10);
                    self.hurt_hero(d, "contaminated potion");
                } else {
                    let loss = if blessed { 1 } else { self.rng().rn1(4, 3) };
                    let a = self.w.hero.attr_mut(Attribute::Str);
                    *a = (*a - loss).max(3);
                    let d = self.rng().rnd(10) + 5 * (cursed as i32);
                    self.hurt_hero(d, "contaminated potion");
                }
            }
            "POT_ACID" => {
                if self.hero_has(Property::AcidRes) {
                    self.msg("This tastes sour.");
                } else {
                    self.msg(format!("This burns{}!", if blessed { " a little" } else if cursed { " a lot" } else { "" }));
                    let d = self.rng().d(if cursed { 2 } else { 1 }, if blessed { 5 } else { 10 });
                    self.hurt_hero(d, "potion of acid");
                }
                if self.w.hero.props.timed(Property::Stoned) > 0 {
                    self.w.hero.props.set_timeout(Property::Stoned, 0);
                    self.msg("You feel limber!");
                }
            }
            "POT_OIL" => {
                self.msg("That was smooth!");
                return false;
            }
            "POT_POLYMORPH" => {
                self.msg("You feel a little strange.");
                if !self.hero_has(Property::Unchanging) {
                    // Blessed + original form: `POLY_CONTROLLED|POLY_LOW_CTRL`.
                    if blessed && self.w.hero.polymorph.is_none() {
                        self.polyself_with(true, true);
                    } else {
                        self.polyself();
                    }
                }
            }
            _ => {
                self.msg("This tastes like water.");
                return false;
            }
        }
        true
    }

    /// `enlightenment(MAGICENLIGHTENMENT)`: the status and attributes
    /// sections, one line each.
    pub(crate) fn enlightenment(&mut self) {
        let role = &self.cat.roles[self.w.hero.role];
        let title = if self.w.hero.gender == crate::hero::Gender::Female { role.female_name.clone().unwrap_or(role.name.clone()) } else { role.name.clone() };
        let name = crate::naming::capitalize(&self.w.hero.name);
        let mut out = vec![format!("{name} the {title}'s attributes:"), String::new(), "Status:".into()];
        let has = |g: &Game, p: Property| g.hero_has(p);
        if self.w.hero.polymorph.is_some() {
            out.push("You are transformed.".into());
        }
        if self.levitating() {
            out.push("You are levitating.".into());
        } else if self.flying() {
            out.push("You are flying.".into());
        }
        if self.w.hero.in_water {
            out.push("You are underwater.".into());
        }
        for (p, text) in [
            (Property::Stoned, "You are turning to stone."),
            (Property::Slimed, "You are turning into slime."),
            (Property::Strangled, "You are being strangled."),
            (Property::Sick, "You are terminally sick from illness."),
            (Property::Vomiting, "You are nauseated."),
        ] {
            if has(self, p) {
                out.push(text.into());
            }
        }
        if self.stunned() {
            out.push("You are stunned.".into());
        }
        if self.confused() {
            out.push("You are confused.".into());
        }
        if has(self, Property::Halluc) {
            out.push("You are hallucinating.".into());
        }
        if self.blind() {
            out.push("You are blind.".into());
        }
        if has(self, Property::Deaf) {
            out.push("You are deaf.".into());
        }
        if let Some((t, _)) = self.w.hero.trapped {
            out.push(format!("You are trapped in a {}.", t.name()));
        }
        if has(self, Property::WoundedLegs) {
            out.push(match self.w.hero.wounded_legs {
                crate::hero::LEFT_LEG => "You have a wounded left leg.".into(),
                crate::hero::RIGHT_LEG => "You have a wounded right leg.".into(),
                _ => "You have wounded legs.".into(),
            });
        }
        if has(self, Property::Glib) {
            out.push(format!("You have slippery {}.", if self.w.hero.equipment.gloves.is_some() { "gloves" } else { "fingers" }));
        }
        if has(self, Property::Fumbling) {
            out.push("You fumble.".into());
        }
        if has(self, Property::Sleepy) {
            out.push("You fall asleep uncontrollably.".into());
        }
        if has(self, Property::Hunger) {
            out.push("You hunger rapidly.".into());
        }
        out.push(match self.hunger_state() {
            crate::hero::HungerState::Satiated => "You are satiated.".into(),
            crate::hero::HungerState::NotHungry => "You are not hungry.".into(),
            crate::hero::HungerState::Hungry => "You are hungry.".into(),
            crate::hero::HungerState::Weak => "You are weak from severe hunger.".into(),
            crate::hero::HungerState::Fainting | crate::hero::HungerState::Starved => "You are fainting due to starvation.".into(),
        });
        match self.encumbrance() {
            0 => {}
            1 => out.push("You are burdened; your movement is slightly slowed.".into()),
            2 => out.push("You are stressed; your movement is slowed.".into()),
            3 => out.push("You are strained; your movement is very slow.".into()),
            4 => out.push("You are overtaxed; you can barely move a bit.".into()),
            _ => out.push("You are overloaded; you can't move at all.".into()),
        }

        out.push(String::new());
        out.push("Attributes:".into());
        for (p, text) in [
            (Property::Invulnerable, "You are invulnerable."),
            (Property::Antimagic, "You are magic-protected."),
            (Property::FireRes, "You are fire resistant."),
            (Property::ColdRes, "You are cold resistant."),
            (Property::SleepRes, "You are sleep resistant."),
            (Property::DisintRes, "You are disintegration resistant."),
            (Property::ShockRes, "You are shock resistant."),
            (Property::PoisonRes, "You are poison resistant."),
            (Property::AcidRes, "You are acid resistant."),
            (Property::DrainRes, "You are level-drain resistant."),
            (Property::SickRes, "You are immune to sickness."),
            (Property::StoneRes, "You are petrification resistant."),
            (Property::HallucRes, "You resist hallucinations."),
            (Property::SeeInvis, "You see invisible."),
            (Property::Telepat, "You are telepathic."),
            (Property::Warning, "You are warned."),
            (Property::WarnUndead, "You are warned of undead."),
            (Property::Searching, "You have automatic searching."),
            (Property::Clairvoyant, "You are clairvoyant."),
            (Property::Infravision, "You have infravision."),
            (Property::Invis, "You are invisible."),
            (Property::Displaced, "You are displaced."),
            (Property::Stealth, "You are stealthy."),
            (Property::AggravateMonster, "You aggravate monsters."),
            (Property::Conflict, "You cause conflict."),
            (Property::Jumping, "You can jump."),
            (Property::Teleport, "You can teleport."),
            (Property::TeleportControl, "You have teleport control."),
            (Property::Wwalking, "You can walk on water."),
            (Property::Swimming, "You can swim."),
            (Property::MagicalBreathing, "You can survive without air."),
            (Property::PassesWalls, "You can walk through walls."),
            (Property::Regeneration, "You regenerate."),
            (Property::SlowDigestion, "You have slower digestion."),
            (Property::HalfPhdam, "You take reduced damage from physical attacks."),
            (Property::HalfSpdam, "You take reduced damage from spells."),
            (Property::ProtFromShapeChangers, "You are protected from shape changers."),
            (Property::Unchanging, "You can not change from your current form."),
            (Property::Polymorph, "You are polymorphing."),
            (Property::PolymorphControl, "You have polymorph control."),
            (Property::Reflecting, "You have reflection."),
            (Property::FreeAction, "You have free action."),
            (Property::FixedAbil, "You have fixed abilities."),
            (Property::Lifesaved, "Your life will be saved."),
        ] {
            if has(self, p) {
                out.push(text.into());
            }
        }
        if self.very_fast() {
            out.push("You are very fast.".into());
        } else if has(self, Property::Fast) {
            out.push("You are fast.".into());
        }
        let luck = self.luck();
        if luck != 0 {
            let l = luck.abs();
            let how = if l >= 10 { "extremely " } else if l >= 5 { "very " } else { "" };
            out.push(format!("You are {how}{}lucky.", if luck < 0 { "un" } else { "" }));
        }
        let god = self.god_name(self.w.hero.alignment);
        let anger = self.w.hero.god_anger;
        if anger > 0 {
            let how = if anger > 6 { "extremely " } else if anger > 3 { "very " } else { "" };
            out.push(format!("{god} is {how}angry with you."));
        } else {
            let safe = self.prayer_safe();
            out.push(format!("You can {}safely pray.", if safe { "" } else { "not " }));
        }
        out.push(String::new());
        out.push("Miscellaneous:".into());
        out.push(format!("Total elapsed playing time is{}.", fmt_elapsed_time(self.elapsed_seconds())));
        for line in out {
            self.msg(line);
        }
    }
}

#[cfg(test)]
mod elapsed_tests {
    use super::fmt_elapsed_time;

    #[test]
    fn elapsed_time_matches_vanilla() {
        assert_eq!(fmt_elapsed_time(0), " none");
        assert_eq!(fmt_elapsed_time(5), " 5 seconds");
        assert_eq!(fmt_elapsed_time(1), " 1 second");
        assert_eq!(fmt_elapsed_time(125), " 2 minutes and 5 seconds");
        assert_eq!(fmt_elapsed_time(3665), " 1 hour, 1 minute and 5 seconds");
        assert_eq!(fmt_elapsed_time(90061), " 1 day, 1 hour, 1 minute and 1 second");
    }
}
