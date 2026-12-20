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

    /// Count down every timed property once per turn.
    pub(crate) fn timeout_tick(&mut self) {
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
                self.msg("You die from your illness.");
                self.hero_dies("died of illness", EndKind::Died);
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
