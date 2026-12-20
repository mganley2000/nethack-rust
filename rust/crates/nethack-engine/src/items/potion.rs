//! Drinking potions (`src/potion.c`).

use nethack_content::{Attribute, ObjectClass, Property};

use crate::action::Arrival;
use crate::entity::Buc;
use crate::game::{Act, Game};
use crate::ids::ObjectId;

const ATTR_GAIN: [&str; 6] = ["strong", "smart", "wise", "agile", "tough", "charismatic"];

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
            "POT_WATER" => {
                self.msg("This tastes like water.");
                self.w.hero.nutrition += self.rng().rnd(10);
                return false;
            }
            "POT_FRUIT_JUICE" | "POT_SEE_INVISIBLE" => {
                let juice = id == "POT_FRUIT_JUICE";
                self.msg(if cursed && !juice { "Yecch!  This tastes rotten." } else { "This tastes like fruit juice." });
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
                self.msg("You sense the presence of objects.");
            }
            "POT_ENLIGHTENMENT" => {
                if cursed {
                    self.msg("You have an uneasy feeling...");
                    return false;
                }
                self.msg("You feel self-knowledgeable...");
                let a = self.w.hero.attr_mut(Attribute::Int);
                *a = (*a + if blessed { 1 } else { 0 }).min(25);
                self.msg(self.enlightenment());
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
                    self.polyself();
                }
            }
            _ => {
                self.msg("This tastes like water.");
                return false;
            }
        }
        true
    }

    /// A short summary of the hero's state for enlightenment.
    pub(crate) fn enlightenment(&self) -> String {
        let mut parts = Vec::new();
        for (p, text) in [
            (Property::FireRes, "fire resistant"),
            (Property::ColdRes, "cold resistant"),
            (Property::SleepRes, "sleep resistant"),
            (Property::ShockRes, "shock resistant"),
            (Property::PoisonRes, "poison resistant"),
            (Property::DisintRes, "disintegration resistant"),
            (Property::Telepat, "telepathic"),
            (Property::SeeInvis, "able to see invisible"),
            (Property::Fast, "fast"),
            (Property::Stealth, "stealthy"),
            (Property::Teleport, "teleportitis-afflicted"),
            (Property::TeleportControl, "in control of teleportation"),
        ] {
            if self.hero_has(p) {
                parts.push(text);
            }
        }
        let luck = match self.luck() {
            l if l > 0 => "lucky",
            l if l < 0 => "unlucky",
            _ => "neither lucky nor unlucky",
        };
        if parts.is_empty() {
            format!("You are {luck}.")
        } else {
            format!("You are {luck}, and you are {}.", parts.join(", "))
        }
    }
}
