//! Exercising and abusing attributes (`exercise()`, `exerper()`,
//! `exerchk()`, and `adjattrib()` in `src/attrib.c`).

use nethack_content::{Attribute, Property};

use crate::game::Game;

/// `AVAL`: how much exercise or abuse can build up.
const AVAL: i32 = 50;

const ATTRS: [Attribute; 6] = [Attribute::Str, Attribute::Int, Attribute::Wis, Attribute::Dex, Attribute::Con, Attribute::Cha];

/// `plusattr[]` and `minusattr[]`.
fn feel(attr: Attribute, up: bool) -> &'static str {
    match (attr, up) {
        (Attribute::Str, true) => "strong",
        (Attribute::Int, true) => "smart",
        (Attribute::Wis, true) => "wise",
        (Attribute::Dex, true) => "agile",
        (Attribute::Con, true) => "tough",
        (Attribute::Cha, true) => "charismatic",
        (Attribute::Str, false) => "weak",
        (Attribute::Int, false) => "stupid",
        (Attribute::Wis, false) => "foolish",
        (Attribute::Dex, false) => "clumsy",
        (Attribute::Con, false) => "fragile",
        (Attribute::Cha, false) => "repulsive",
    }
}

/// `exertext[]`: "You must have been ..." / "You haven't been ...".
fn exertext(attr: Attribute, up: bool) -> &'static str {
    match (attr, up) {
        (Attribute::Str, true) => "exercising diligently",
        (Attribute::Str, false) => "exercising properly",
        (Attribute::Wis, true) => "very observant",
        (Attribute::Wis, false) => "paying attention",
        (Attribute::Dex, true) => "working on your reflexes",
        (Attribute::Dex, false) => "working on reflexes lately",
        (Attribute::Con, true) => "leading a healthy life-style",
        _ => "watching your health",
    }
}

impl Game {
    /// `exercise()`: use (`up`) or abuse of an attribute builds toward a
    /// change at the next check. Gains come harder at higher values.
    pub(crate) fn exercise(&mut self, attr: Attribute, up: bool) {
        if matches!(attr, Attribute::Int | Attribute::Cha) {
            return;
        }
        if self.w.hero.polymorph.is_some() && attr != Attribute::Wis {
            return;
        }
        let i = attr as usize;
        if self.w.hero.exercise[i].abs() < AVAL {
            let cur = self.w.hero.attr(attr);
            let step = if up { (self.rng().rn2(19) > cur) as i32 } else { -self.rng().rn2(2) };
            self.w.hero.exercise[i] += step;
        }
    }

    /// `adjattrib()` by one point with its "You feel ..." message. Returns
    /// whether the attribute changed.
    pub(crate) fn adjust_attribute(&mut self, attr: Attribute, up: bool) -> bool {
        let i = attr as usize;
        let race = &self.cat.races[self.w.hero.race];
        let (min, max) = (race.attr_min[i].max(3), race.attr_max[i]);
        let h = &mut self.w.hero;
        if up {
            if h.attrs[i] >= h.attr_max[i] && h.attr_max[i] >= max {
                return false;
            }
            h.attrs[i] += 1;
            if h.attrs[i] > h.attr_max[i] {
                h.attr_max[i] = h.attrs[i].min(max);
                h.attrs[i] = h.attr_max[i];
            }
        } else {
            if h.attrs[i] <= min {
                return false;
            }
            h.attrs[i] -= 1;
        }
        self.msg(format!("You feel {}!", feel(attr, up)));
        true
    }

    /// `exerper()`: hunger, load, and ailments exercise or abuse the body.
    fn exercise_periodic(&mut self) {
        if self.w.turn % 10 == 0 {
            let monk = self.cat.roles[self.w.hero.role].name == "Monk";
            match self.w.hero.nutrition {
                n if n > 1000 => {
                    self.exercise(Attribute::Dex, false);
                    if monk {
                        self.exercise(Attribute::Wis, false);
                    }
                }
                n if n > 150 => self.exercise(Attribute::Con, true),
                n if n > 50 => {}
                n if n > 0 => {
                    self.exercise(Attribute::Str, false);
                    if monk {
                        self.exercise(Attribute::Wis, true);
                    }
                }
                _ => self.exercise(Attribute::Con, false),
            }
            match self.encumbrance() {
                2 => self.exercise(Attribute::Str, true),
                3 => {
                    self.exercise(Attribute::Str, true);
                    self.exercise(Attribute::Dex, false);
                }
                4 => {
                    self.exercise(Attribute::Dex, false);
                    self.exercise(Attribute::Con, false);
                }
                _ => {}
            }
        }
        if self.w.turn % 5 == 0 {
            let p = &self.w.hero.props;
            let innate = |q: Property| p.intrinsic.contains(&q) || p.timed(q) > 0;
            let (clairvoyant, regenerating) = (innate(Property::Clairvoyant), innate(Property::Regeneration));
            if clairvoyant {
                self.exercise(Attribute::Wis, true);
            }
            if regenerating {
                self.exercise(Attribute::Str, true);
            }
            if self.hero_has(Property::Sick) || self.hero_has(Property::Vomiting) {
                self.exercise(Attribute::Con, false);
            }
            if self.confused() || self.hero_has(Property::Halluc) {
                self.exercise(Attribute::Wis, false);
            }
            if self.hero_has(Property::WoundedLegs) || self.hero_has(Property::Fumbling) || self.w.hero.props.timed(Property::Stunned) > 0 {
                self.exercise(Attribute::Dex, false);
            }
        }
    }

    /// `exerchk()`: every 800 to 1000 turns, built-up exercise may raise an
    /// attribute (and abuse lower it); either way half of it wears off.
    pub(crate) fn exercise_check(&mut self) {
        self.exercise_periodic();
        if self.w.turn < self.w.flags.next_attrib_check || self.w.helpless > 0 {
            return;
        }
        for attr in ATTRS {
            let i = attr as usize;
            let ax = self.w.hero.exercise[i];
            if ax == 0 {
                continue;
            }
            let up = ax > 0;
            let race = &self.cat.races[self.w.hero.race];
            let (lo, hi) = (race.attr_min[i].max(3), race.attr_max[i].min(18));
            let base = self.w.hero.attrs[i];
            let blocked = if up { base >= hi } else { base <= lo } || (self.w.hero.polymorph.is_some() && attr != Attribute::Wis);
            let mut left = ax;
            if !blocked {
                let need = if attr != Attribute::Wis { ax.abs() * 2 / 3 } else { ax.abs() };
                if self.rng().rn2(AVAL) <= need && self.adjust_attribute(attr, up) {
                    left = 0;
                    let lead = if up { "must have been" } else { "haven't been" };
                    self.msg(format!("You {lead} {}.", exertext(attr, up)));
                }
            }
            self.w.hero.exercise[i] = (left.abs() / 2) * left.signum();
        }
        let next = self.rng().rn1(200, 800) as u64;
        self.w.flags.next_attrib_check += next;
    }
}
