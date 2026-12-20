//! Prayer (`src/pray.c`).

use nethack_content::{Attribute, Property};

use crate::command::EndKind;
use crate::entity::Buc;
use crate::game::{Act, Confirm, Game, Occupation, OccupationKind};
use crate::hero::{Alignment, HungerState};

/// `ualign.record` thresholds.
const DEVOUT: i32 = 14;
const STRIDENT: i32 = 9;

/// What the god can fix, worst first (`in_trouble()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trouble {
    Stoned,
    Slimed,
    Strangled,
    Lava,
    Sick,
    Starving,
    Hit,
    // Minor troubles follow.
    Punished,
    CursedItems,
    Hungry,
    Poisoned,
    WoundedLegs,
    Blind,
    Stunned,
    Confused,
    Hallucinating,
}

impl Trouble {
    fn major(self) -> bool {
        (self as u8) <= (Trouble::Hit as u8)
    }
}

impl Game {
    pub(crate) fn praying(&self) -> bool {
        matches!(self.w.occupation.as_ref().map(|o| &o.kind), Some(OccupationKind::Praying { .. }))
    }

    /// Successful prayer outside Gehennom (`u.uinvulnerable`).
    pub(crate) fn prayer_invulnerable(&self) -> bool {
        let success = matches!(self.w.occupation.as_ref().map(|o| &o.kind), Some(OccupationKind::Praying { outcome: 2 }));
        success && !self.w.dungeon.info(self.here().dungeon).is_some_and(|d| d.hellish)
    }

    /// `align_gname()`.
    pub(crate) fn god_name(&self, align: Alignment) -> String {
        let gods = &self.cat.roles[self.w.hero.pantheon].gods;
        let i = match align {
            Alignment::Lawful => 0,
            Alignment::Neutral => 1,
            Alignment::Chaotic => 2,
        };
        gods[i].trim_start_matches('_').to_string()
    }

    fn troubles(&self) -> Vec<Trouble> {
        let h = &self.w.hero;
        let mut t = Vec::new();
        let timed = |p: Property| h.props.timed(p) > 0;
        if timed(Property::Stoned) {
            t.push(Trouble::Stoned);
        }
        if timed(Property::Slimed) {
            t.push(Trouble::Slimed);
        }
        if timed(Property::Strangled) {
            t.push(Trouble::Strangled);
        }
        if h.stuck_in_lava.is_some() {
            t.push(Trouble::Lava);
        }
        if timed(Property::Sick) {
            t.push(Trouble::Sick);
        }
        let hunger = self.hunger_state();
        if matches!(hunger, HungerState::Weak | HungerState::Fainting | HungerState::Starved) {
            t.push(Trouble::Starving);
        }
        let (hp, max) = h.current_hp();
        if hp <= 5 || hp * 7 <= max {
            t.push(Trouble::Hit);
        }
        if self.punished().is_some() {
            t.push(Trouble::Punished);
        }
        let cursed_worn = h.equipment.all().iter().any(|o| self.obj(*o).is_some_and(|x| x.buc == Buc::Cursed));
        let loadstone = h.inventory.iter().any(|o| self.is_kind(*o, "LOADSTONE") && self.obj(*o).is_some_and(|x| x.buc == Buc::Cursed));
        if cursed_worn || loadstone {
            t.push(Trouble::CursedItems);
        }
        if hunger == HungerState::Hungry {
            t.push(Trouble::Hungry);
        }
        if (0..6).any(|a| h.attrs[a] < h.attr_max[a]) {
            t.push(Trouble::Poisoned);
        }
        if timed(Property::WoundedLegs) {
            t.push(Trouble::WoundedLegs);
        }
        if timed(Property::Blinded) {
            t.push(Trouble::Blind);
        }
        if timed(Property::Stunned) {
            t.push(Trouble::Stunned);
        }
        if timed(Property::Confusion) {
            t.push(Trouble::Confused);
        }
        if timed(Property::Halluc) {
            t.push(Trouble::Hallucinating);
        }
        t
    }

    /// `can_pray(FALSE)` as enlightenment reports it.
    pub(crate) fn prayer_safe(&self) -> bool {
        self.prayer_outcome() == 2
    }

    /// `can_pray()`: -1 smitten, 0 too soon, 1 naughty, 2 answered.
    fn prayer_outcome(&self) -> i32 {
        let worst = self.troubles().first().copied();
        let timeout = self.w.hero.prayer_timeout;
        let too_soon = match worst {
            Some(t) if t.major() => timeout > 200,
            Some(_) => timeout > 100,
            None => timeout > 0,
        };
        if self.w.hero.god_anger > 0 {
            -1
        } else if too_soon {
            0
        } else if self.luck() < 0 || self.w.hero.alignment_record < 0 {
            1
        } else {
            2
        }
    }

    /// `#pray`.
    pub(crate) fn pray(&mut self) -> Act {
        if !self.confirmed(Confirm::Pray) {
            return Act::Confirm(Confirm::Pray, "Are you sure you want to pray?".into());
        }
        let outcome = self.prayer_outcome();
        let god = self.god_name(self.w.hero.alignment);
        self.msg(format!("You begin praying to {god}."));
        if outcome == 2 {
            self.msg("You are surrounded by a shimmering light.");
        }
        self.w.occupation = Some(Occupation { kind: OccupationKind::Praying { outcome }, turns_left: 3 });
        Act::Took
    }

    /// `prayer_done()`, after the three turns of prayer.
    pub(crate) fn finish_prayer(&mut self, outcome: i32) {
        self.w.occupation = None;
        self.msg("You finish your prayer.");
        match outcome {
            2 => self.god_pleased(),
            0 => {
                self.w.hero.luck -= 3;
                self.w.hero.god_anger += 1;
                self.angry_god();
            }
            _ => self.angry_god(),
        }
    }

    /// `pleased()`.
    fn god_pleased(&mut self) {
        let god = self.god_name(self.w.hero.alignment);
        let record = self.w.hero.alignment_record;
        let mood = if record >= DEVOUT {
            "well-pleased"
        } else if record >= STRIDENT {
            "pleased"
        } else {
            "satisfied"
        };
        self.msg(format!("You feel that {god} is {mood}."));
        self.bless_water_on_altar();
        let troubles = self.troubles();
        if record < 2 && troubles.is_empty() {
            self.w.hero.alignment_record += 1;
        }
        let pat_on_head = troubles.is_empty();
        if !troubles.is_empty() {
            let prayer_luck = self.luck().max(-1);
            let mut action = self.rng().rn1(prayer_luck + 2, 1).min(3);
            if record < STRIDENT {
                action = if record > 0 || self.w.rng.rnl(2, prayer_luck) == 0 { 1 } else { 0 };
            }
            match action {
                3 => {
                    self.fix_trouble(troubles[0]);
                    self.fix_major_troubles();
                }
                2 => self.fix_major_troubles(),
                1 if troubles[0].major() => self.fix_trouble(troubles[0]),
                _ => {}
            }
        }
        if pat_on_head {
            let boons = (self.luck() + 6) >> 1;
            let roll = self.rng().rn2(boons);
            if roll == 3 && self.castle_tune_hint(&god) {
                self.w.hero.prayer_timeout = self.w.rng.rnz(350, self.w.hero.xlevel);
                return;
            }
            match roll {
                1 => {
                    if let Some(w) = self.w.hero.equipment.weapon {
                        let name = self.your_obj(w);
                        if let Some(o) = self.obj_mut(w) {
                            o.buc = if o.buc == Buc::Cursed { Buc::Uncursed } else { Buc::Blessed };
                            o.buc_known = true;
                            o.eroded = 0;
                        }
                        self.msg(format!("{} softly glows amber.", crate::naming::capitalize(&name)));
                    }
                }
                2 | 3 => {
                    self.msg("You are surrounded by a golden glow.");
                    let h = &mut self.w.hero;
                    h.hpmax += 5;
                    h.hp = h.hpmax;
                    h.attrs[Attribute::Str as usize] = h.attrs[Attribute::Str as usize].max(h.attr_max[Attribute::Str as usize]);
                    if h.nutrition < 900 {
                        h.nutrition = 900;
                    }
                }
                n if n >= 4 => self.msg("You feel a feeling of hopefulness."),
                _ => {}
            }
        }
        self.w.hero.prayer_timeout = self.w.rng.rnz(350, self.w.hero.xlevel);
    }

    /// `pleased()` case 3: two hints toward the castle drawbridge tune,
    /// until it is opened or the hero has gone past the Valley.
    fn castle_tune_hint(&mut self, god: &str) -> bool {
        let below = self.w.levels.iter().any(|l| l.visited && self.w.dungeon.info(l.key.dungeon).is_some_and(|d| d.hellish));
        if self.w.flags.opened_drawbridge || below || self.w.flags.heard_tune >= 2 {
            return false;
        }
        if self.w.flags.heard_tune < 1 {
            self.msg(format!("The voice of {god} booms out:"));
            let who = if self.w.hero.polymorph.is_none() && self.cat.races[self.w.hero.race].noun == "human" { "mortal" } else { "creature" };
            self.msg(format!("\"Hark, {who}!\""));
            self.msg("\"To enter the castle, thou must play the right tune!\"");
        } else {
            self.msg("You hear a divine music...");
            self.msg(format!("It sounds like:  \"{}\".", self.w.flags.tune));
        }
        self.w.flags.heard_tune += 1;
        true
    }

    fn fix_major_troubles(&mut self) {
        for _ in 0..10 {
            match self.troubles().first().copied() {
                Some(t) if t.major() => self.fix_trouble(t),
                _ => break,
            }
        }
    }

    /// `fix_worst_trouble()`.
    fn fix_trouble(&mut self, t: Trouble) {
        let props = &mut self.w.hero.props;
        match t {
            Trouble::Stoned => {
                props.set_timeout(Property::Stoned, 0);
                self.msg("You feel more limber.");
            }
            Trouble::Slimed => {
                props.set_timeout(Property::Slimed, 0);
                self.msg("The slime disappears.");
            }
            Trouble::Strangled => {
                props.set_timeout(Property::Strangled, 0);
                if let Some(a) = self.w.hero.equipment.amulet {
                    self.destroy_object(a);
                }
                self.msg("Your amulet vanishes!");
            }
            Trouble::Lava => {
                self.w.hero.stuck_in_lava = None;
                self.teleport_hero_anywhere();
                self.rescued_from_lava();
            }
            Trouble::Sick => {
                self.msg("You feel better.");
                self.make_sick(0, false, crate::hero::SICK_VOMITABLE | crate::hero::SICK_NONVOMITABLE);
            }
            Trouble::Starving | Trouble::Hungry => {
                self.w.hero.nutrition = 900;
                self.msg("Your stomach feels content.");
            }
            Trouble::Hit => {
                let h = &mut self.w.hero;
                if h.hpmax < h.xlevel * 5 + 11 {
                    h.hpmax += self.w.rng.rnd(5);
                }
                if h.hpmax <= 5 {
                    h.hpmax = 6;
                }
                h.hp = h.hpmax;
                if let Some(f) = h.polymorph.as_mut() {
                    f.hp = f.hpmax;
                }
                self.msg("You feel much better.");
            }
            Trouble::Punished => {
                self.msg("Your chain disappears.");
                self.unpunish();
            }
            Trouble::CursedItems => {
                self.uncurse_items(false);
                for o in self.w.hero.equipment.all() {
                    if let Some(x) = self.obj_mut(o) {
                        x.buc_known = true;
                    }
                }
                self.msg("You feel like someone is helping you.");
            }
            Trouble::Poisoned => {
                let h = &mut self.w.hero;
                for a in 0..6 {
                    h.attrs[a] = h.attrs[a].max(h.attr_max[a]);
                }
                self.msg("You feel in good health again.");
            }
            Trouble::WoundedLegs => self.heal_legs(),
            Trouble::Blind => {
                props.set_timeout(Property::Blinded, 0);
                self.msg("Your eyes feel better.");
            }
            Trouble::Stunned => {
                props.set_timeout(Property::Stunned, 0);
                self.msg("You feel a bit steadier now.");
            }
            Trouble::Confused => {
                props.set_timeout(Property::Confusion, 0);
                self.msg("You feel less confused now.");
            }
            Trouble::Hallucinating => {
                props.set_timeout(Property::Halluc, 0);
                self.msg("Looks like you are back in Kansas.");
            }
        }
    }

    /// `angrygods()`.
    fn angry_god(&mut self) {
        let god = self.god_name(self.w.hero.alignment);
        let luck = self.luck();
        let record = self.w.hero.alignment_record;
        let bias = if luck > 0 || record >= STRIDENT { -luck / 3 } else { -luck };
        let maxanger = (3 * self.w.hero.god_anger + bias).clamp(1, 15);
        match self.rng().rn2(maxanger) {
            0 | 1 => self.msg(format!("You feel that {god} is displeased.")),
            2 | 3 => {
                let strayed = if self.w.hero.god_anger > 0 { "hast strayed from the path" } else { "art arrogant" };
                self.msg(format!("The voice of {god} booms out:"));
                self.msg(format!("\"Thou {strayed}, mortal.\""));
                self.msg("\"Thou must relearn thy lessons!\"");
                let wis = self.w.hero.attr_mut(Attribute::Wis);
                *wis = (*wis - 1).max(3);
                self.lose_level(None);
            }
            4 | 5 | 6 => {
                self.msg(format!("You feel that {god} is displeased."));
                let inv = self.w.hero.inventory.clone();
                let mut cursed = 0;
                for o in inv {
                    if self.rng().rn2(3) == 0 {
                        if let Some(x) = self.obj_mut(o) {
                            x.buc = Buc::Cursed;
                            cursed += 1;
                        }
                    }
                }
                if cursed > 0 {
                    self.msg("You feel as if you need some help.");
                }
            }
            _ => {
                self.msg("Suddenly, a bolt of lightning strikes you!");
                if self.hero_has(Property::Reflecting) {
                    self.msg("It reflects from you.");
                } else if self.hero_has(Property::ShockRes) {
                    self.msg("It seems not to affect you.");
                } else {
                    self.hero_dies(&format!("killed by the wrath of {god}"), EndKind::Died);
                    return;
                }
                self.msg("You are hit by a wide beam of disintegration!");
                if !self.hero_has(Property::DisintRes) {
                    self.hero_dies(&format!("killed by the wrath of {god}"), EndKind::Died);
                    return;
                }
            }
        }
        self.w.hero.prayer_timeout = self.w.rng.rnz(300, self.w.hero.xlevel);
    }
}
