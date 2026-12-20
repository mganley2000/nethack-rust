//! Timed hero properties and polymorph duration (`src/timeout.c`).

use nethack_content::Property;

use crate::command::EndKind;
use crate::game::Game;

/// `stoned_texts[]`, indexed by turns left.
const STONING: [&str; 5] = [
    "You are a statue.",
    "You have turned to stone.",
    "Your limbs have turned to stone.",
    "Your limbs are stiffening.",
    "You are slowing down.",
];

impl Game {
    /// `set_wounded_legs()`.
    pub(crate) fn wound_legs(&mut self, side: u8, turns: i32) {
        self.w.hero.wounded_legs |= side;
        self.w.hero.props.add_timeout(Property::WoundedLegs, turns);
    }

    /// `heal_legs()`.
    pub(crate) fn heal_legs(&mut self) {
        let both = self.w.hero.wounded_legs == crate::hero::LEFT_LEG | crate::hero::RIGHT_LEG;
        self.w.hero.props.set_timeout(Property::WoundedLegs, 0);
        self.w.hero.wounded_legs = 0;
        self.msg(if both { "Your legs feel better." } else { "Your leg feels better." });
    }

    /// `legs_in_no_shape()`.
    pub(crate) fn legs_in_no_shape(&mut self, for_what: &str) {
        let (side, part, verb) = match self.w.hero.wounded_legs {
            crate::hero::LEFT_LEG => ("left ", "leg", "is"),
            crate::hero::RIGHT_LEG => ("right ", "leg", "is"),
            3 => ("", "legs", "are"),
            _ => ("", "leg", "is"),
        };
        self.msg(format!("Your {side}{part} {verb} in no shape for {for_what}."));
    }

    /// `make_sick()`: `turns` 0 cures the `kind` of sickness.
    pub(crate) fn make_sick(&mut self, turns: i32, talk: bool, kind: u8) {
        let old = self.w.hero.props.timed(Property::Sick);
        if turns > 0 {
            if self.hero_has(Property::SickRes) {
                return;
            }
            if old == 0 {
                self.msg("You feel deathly sick.");
            } else if talk {
                self.msg(format!("You feel {} worse.", if turns <= old / 2 { "much" } else { "even" }));
            }
            self.w.hero.props.set_timeout(Property::Sick, turns);
            self.w.hero.sick_type |= kind;
            self.exercise(nethack_content::Attribute::Con, false);
        } else if old > 0 && self.w.hero.sick_type & kind != 0 {
            self.w.hero.sick_type &= !kind;
            if self.w.hero.sick_type != 0 {
                if talk {
                    self.msg("You feel somewhat better.");
                }
                self.w.hero.props.set_timeout(Property::Sick, old * 2);
            } else {
                if talk {
                    self.msg("You feel cured.  What a relief!");
                }
                self.w.hero.props.set_timeout(Property::Sick, 0);
                self.w.hero.sick_cause = None;
            }
        }
    }

    /// Record the delayed sickness killer (`make_sick()` `cause`).
    pub(crate) fn set_sick_cause(&mut self, cause: impl Into<String>) {
        self.w.hero.sick_cause = Some(cause.into());
    }

    /// `sickness_dialogue()`.
    fn sickness_dialogue(&mut self) {
        const TEXTS: [&str; 3] = ["Your illness feels worse.", "Your illness is severe.", "You are at Death's door."];
        let j = self.w.hero.props.timed(Property::Sick);
        let i = j / 2;
        if i > 0 && i as usize <= TEXTS.len() && j % 2 != 0 {
            let mut text = TEXTS[TEXTS.len() - i as usize].to_string();
            if self.w.hero.sick_type & crate::hero::SICK_NONVOMITABLE == 0 {
                text = text.replace("illness", "sickness");
            }
            self.msg(text);
        }
    }

    /// Count down every timed property once per turn.
    pub(crate) fn timeout_tick(&mut self) {
        if self.hero_has(Property::Sick) {
            self.sickness_dialogue();
        }
        let mut ended = Vec::new();
        for (p, t) in self.w.hero.props.timeouts.iter_mut() {
            *t -= 1;
            if *t <= 0 {
                ended.push(*p);
            }
        }
        for p in &ended {
            self.w.hero.props.timeouts.remove(p);
        }
        let h = &mut self.w.hero;
        if h.spell_prot_time > 0 {
            h.spell_prot_time -= 1;
            if h.spell_prot_time == 0 && h.protection > 0 {
                h.spell_prot_time = h.spell_prot_interval;
                h.protection -= 1;
                let left = h.protection > 0;
                if !self.blind() {
                    self.msg(format!("The golden haze around you {}.", if left { "becomes less dense" } else { "disappears" }));
                }
            }
        }
        let stoning = self.w.hero.props.timed(Property::Stoned);
        if (1..=4).contains(&stoning) {
            self.msg(STONING[stoning as usize]);
        }
        for p in ended {
            self.timeout_ended(p);
            if self.is_over() {
                return;
            }
        }
    }

    fn timeout_ended(&mut self, p: Property) {
        let still = self.hero_has(p);
        match p {
            Property::Stoned => {
                self.msg(STONING[0]);
                self.hero_dies("turned to stone", EndKind::Died);
            }
            Property::Slimed => {
                self.msg("You have become a green slime.");
                self.hero_dies("turned into green slime", EndKind::Died);
            }
            Property::Strangled => {
                self.msg("You die from suffocation.");
                self.hero_dies("strangled", EndKind::Died);
            }
            Property::Sick => {
                if self.w.hero.sick_type & crate::hero::SICK_NONVOMITABLE == 0
                    && self.rng().rn2(100) < self.w.hero.attr(nethack_content::Attribute::Con)
                {
                    self.msg("You have recovered from your illness.");
                    self.w.hero.sick_type = 0;
                    self.exercise(nethack_content::Attribute::Con, false);
                    let con = self.w.hero.attr_mut(nethack_content::Attribute::Con);
                    *con = (*con - 1).max(3);
                    return;
                }
                self.msg("You die from your illness.");
                let cause = match self.w.hero.sick_cause.clone() {
                    Some(name) if !name.is_empty() => format!("poisoned by {}", crate::naming::an(&name)),
                    _ => "died of illness".into(),
                };
                self.w.hero.sick_cause = None;
                self.hero_dies(&cause, EndKind::Died);
            }
            _ if still => {}
            Property::Blinded => self.msg("You can see again."),
            Property::Confusion => self.msg("You feel less confused now."),
            Property::Stunned => self.msg("You feel a bit steadier now."),
            Property::Halluc => self.msg("Everything looks SO boring now."),
            Property::Fast => self.msg("You feel yourself slowing down."),
            Property::Levitation => self.msg("You float gently to the floor."),
            Property::Invis => self.msg("You are no longer invisible."),
            Property::Deaf => self.msg("You can hear again."),
            Property::WoundedLegs => self.heal_legs(),
            Property::Glib => self.msg("Your fingers are no longer slippery."),
            Property::SeeInvis | Property::Telepat => {}
            _ => {}
        }
    }

    /// Polymorphed forms wear off.
    pub(crate) fn polymorph_tick(&mut self) {
        let Some(f) = self.w.hero.polymorph.as_mut() else { return };
        f.turns_left -= 1;
        if f.turns_left <= 0 {
            self.rehumanize();
        }
    }

    /// `rehumanize()`.
    pub(crate) fn rehumanize(&mut self) {
        self.w.hero.polymorph = None;
        let adj = self.cat.races[self.w.hero.race].adjective.clone();
        self.msg(format!("You return to {adj} form!"));
        if self.w.hero.hp < 1 {
            self.hero_dies("died after reverting form", EndKind::Died);
        }
    }
}
