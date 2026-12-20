//! Lamps, candles, the Candelabrum, and burning oil running out of fuel
//! (`burn_object()` and `begin_burn()` in `src/timeout.c`, `use_lamp()`
//! and `light_cocktail()` in `src/apply.c`).

use crate::entity::ObjLoc;
use crate::game::{Act, Game};
use crate::geom::Pos;
use crate::ids::ObjectId;
use crate::naming::{an, capitalize, possessive};

/// `MAX_OIL_IN_FLASK`.
pub(crate) const MAX_OIL_IN_FLASK: i32 = 400;

/// Where a burning object is, for its messages.
enum Holder {
    Hero,
    Monster(String),
    Floor,
}

impl Game {
    /// Things whose light uses up fuel (magic lamps burn forever).
    pub(crate) fn burns_fuel(&self, id: ObjectId) -> bool {
        matches!(self.kind_id(id).as_str(), "OIL_LAMP" | "BRASS_LANTERN" | "WAX_CANDLE" | "TALLOW_CANDLE" | "CANDELABRUM_OF_INVOCATION" | "POT_OIL")
    }

    fn is_candle(&self, id: ObjectId) -> bool {
        matches!(self.kind_id(id).as_str(), "WAX_CANDLE" | "TALLOW_CANDLE")
    }

    /// Lit objects on this level, carried or not.
    fn burning_here(&self) -> Vec<ObjectId> {
        let here = self.here();
        self.w
            .objects
            .iter()
            .filter(|(_, o)| o.lit)
            .filter(|(_, o)| match o.loc {
                ObjLoc::Hero => true,
                ObjLoc::Floor { level, .. } => level == here,
                ObjLoc::Monster(m) => self.mon(m).is_some_and(|mm| mm.level == here),
                _ => false,
            })
            .map(|(id, _)| id)
            .filter(|id| self.burns_fuel(*id))
            .collect()
    }

    fn holder(&self, id: ObjectId) -> Option<(Holder, Pos)> {
        let o = self.obj(id)?;
        Some(match o.loc {
            ObjLoc::Hero => (Holder::Hero, self.w.hero.pos),
            ObjLoc::Monster(m) => (Holder::Monster(capitalize(&possessive(&self.mon_nam(m)))), self.mon(m)?.pos),
            ObjLoc::Floor { pos, .. } => (Holder::Floor, pos),
            _ => return None,
        })
    }

    /// One turn of burning for everything lit on this level.
    pub(crate) fn burn_tick(&mut self) {
        for id in self.burning_here() {
            let Some(o) = self.obj_mut(id) else { continue };
            o.fuel -= 1;
            let left = o.fuel;
            self.burn_messages(id, left);
        }
    }

    /// `burn_object()`'s messages at the "magic times", and what happens
    /// when the fuel is gone.
    fn burn_messages(&mut self, id: ObjectId, left: i32) {
        let Some((holder, pos)) = self.holder(id) else { return };
        let kind = self.kind_id(id);
        let seen = !self.blind() && self.can_see(pos);
        let touch = matches!(holder, Holder::Hero) && kind != "BRASS_LANTERN";
        let whose = match &holder {
            Holder::Hero => "Your ".to_string(),
            Holder::Monster(m) => format!("{m} "),
            Holder::Floor => String::new(),
        };
        let yname = capitalize(format!("{whose}{}", self.xname(id)).trim_start());
        let o = self.obj(id).cloned().expect("burning object");
        let menorah = kind == "CANDELABRUM_OF_INVOCATION";
        let many = if menorah { o.spe > 1 } else { o.quantity > 1 };
        match kind.as_str() {
            "POT_OIL" if left <= 0 => {
                if seen {
                    match holder {
                        Holder::Floor => self.msg("You see a burning potion of oil go out."),
                        _ => self.msg(format!("{whose}potion of oil has burnt away.")),
                    }
                }
                self.destroy_object(id);
            }
            "OIL_LAMP" | "BRASS_LANTERN" => {
                let lantern = kind == "BRASS_LANTERN";
                match left {
                    150 | 100 | 50 | 25 if seen => {
                        let text = match (&holder, lantern) {
                            (Holder::Hero, true) => "Your lantern is getting dim.".to_string(),
                            (Holder::Monster(m), true) => format!("{m} lantern is getting dim."),
                            (Holder::Floor, true) => "You see a lantern getting dim.".to_string(),
                            (Holder::Floor, false) if left == 25 => format!("You see {} about to go out.", an(&self.xname(id))),
                            (Holder::Floor, false) => format!("You see {} flicker{}.", an(&self.xname(id)), if left == 50 { " considerably" } else { "" }),
                            (_, false) if left == 25 => format!("{yname} seems about to go out."),
                            (_, false) => format!("{yname} flickers{}.", if left == 50 { " considerably" } else { "" }),
                        };
                        self.msg(text);
                    }
                    ..=0 => {
                        if seen || touch {
                            let text = match (&holder, lantern) {
                                (Holder::Floor, true) => "You see a lantern run out of power.".to_string(),
                                (Holder::Floor, false) => format!("You see {} go out.", an(&self.xname(id))),
                                (_, true) => format!("{whose}lantern has run out of power."),
                                (_, false) => format!("{yname} has gone out."),
                            };
                            self.msg(text);
                        }
                        if let Some(x) = self.obj_mut(id) {
                            x.lit = false;
                            x.fuel = 0;
                        }
                        self.update_vision();
                    }
                    _ => {}
                }
            }
            _ => {
                let what = if menorah { "candelabrum's " } else { "" };
                match left {
                    75 if seen => self.msg(match holder {
                        Holder::Floor => format!("You see {}candle{} getting short.", if menorah { "a candelabrum's " } else if many { "some " } else { "a " }, if many { "s" } else { "" }),
                        _ => format!("{whose}{what}candle{} getting short.", if many { "s are" } else { " is" }),
                    }),
                    15 if seen => self.msg(match holder {
                        Holder::Floor => format!(
                            "You see {}candle{} flame{} flicker low!",
                            if menorah { "a candelabrum's " } else if many { "some " } else { "a " },
                            if many { "s'" } else { "'s" },
                            if many { "s" } else { "" }
                        ),
                        _ => format!("{whose}{what}candle{} flame{} flicker{} low!", if many { "s'" } else { "'s" }, if many { "s" } else { "" }, if many { "" } else { "s" }),
                    }),
                    ..=0 => {
                        if seen || touch {
                            if menorah {
                                self.msg(match holder {
                                    Holder::Floor => format!("You see a candelabrum's flame{} die.", if many { "s" } else { "" }),
                                    _ => format!("{whose}candelabrum's flame{}.", if many { "s die" } else { " dies" }),
                                });
                            } else {
                                self.msg(match holder {
                                    Holder::Floor if many => format!("You see some {} consumed!", crate::naming::plural(&self.xname(id))),
                                    Holder::Floor => format!("You see {} consumed!", an(&self.xname(id))),
                                    _ => format!("{yname} {} consumed!", if many { "are" } else { "is" }),
                                });
                                if !self.blind() {
                                    self.msg(if many { "Their flames die." } else { "Its flame dies." });
                                }
                            }
                        }
                        if menorah {
                            if let Some(x) = self.obj_mut(id) {
                                x.lit = false;
                                x.spe = 0;
                                x.fuel = 0;
                            }
                        } else {
                            self.destroy_object(id);
                        }
                        self.update_vision();
                    }
                    _ => {}
                }
            }
        }
    }

    /// `burn_object()`'s "timeout while away": lights left burning on a
    /// level the hero comes back to have burned all along.
    pub(crate) fn burn_while_away(&mut self, elapsed: u64) {
        let elapsed = elapsed.min(i32::MAX as u64) as i32;
        let away: Vec<ObjectId> = self.burning_here().into_iter().filter(|o| self.obj(*o).is_some_and(|x| x.loc != ObjLoc::Hero)).collect();
        for id in away {
            let menorah = self.is_kind(id, "CANDELABRUM_OF_INVOCATION");
            let consumed = self.is_candle(id) || self.is_kind(id, "POT_OIL");
            let Some(o) = self.obj_mut(id) else { continue };
            if elapsed < o.fuel {
                o.fuel -= elapsed;
                continue;
            }
            o.fuel = 0;
            o.lit = false;
            if menorah {
                o.spe = 0;
            } else if consumed {
                self.destroy_object(id);
            }
        }
    }

    /// `use_lamp()`: turn a lamp, lantern, or candles on or off.
    pub(crate) fn toggle_light(&mut self, id: ObjectId) -> Act {
        let Some(o) = self.obj(id).cloned() else { return Act::Free };
        let name = self.your_obj(id);
        if o.lit {
            if let Some(x) = self.obj_mut(id) {
                x.lit = false;
            }
            self.msg(format!("{} is now off.", capitalize(&name)));
            self.update_vision();
            return Act::Took;
        }
        let kind = self.kind_id(id);
        if self.w.hero.in_water {
            if self.is_candle(id) {
                self.msg("Sorry, fire and water don't mix.");
            } else {
                self.msg("This is not a diving lamp.");
            }
            return Act::Free;
        }
        if (!self.is_candle(id) && kind != "MAGIC_LAMP" && o.fuel <= 0) || (kind == "MAGIC_LAMP" && o.spe == 0) {
            if kind == "BRASS_LANTERN" {
                self.msg("Your lantern is out of power.");
            } else {
                self.msg(format!("This {} has no oil.", self.xname(id)));
            }
            return Act::Took;
        }
        if o.buc == crate::entity::Buc::Cursed && self.rng().rn2(2) == 0 {
            if !self.blind() {
                let s = if o.quantity > 1 { "" } else { "s" };
                self.msg(format!("{} flicker{s} for a moment, then die{s}.", capitalize(&name)));
            }
            return Act::Took;
        }
        self.usage_fee(id, false);
        if let Some(x) = self.obj_mut(id) {
            x.lit = true;
        }
        self.msg(format!("{} is now on.", capitalize(&name)));
        self.update_vision();
        Act::Took
    }

    /// `light_cocktail()`: light (or snuff) a potion of oil.
    pub(crate) fn light_potion(&mut self, id: ObjectId) -> Act {
        let Some(o) = self.obj(id).cloned() else { return Act::Free };
        if o.lit {
            self.msg("You snuff the lit potion.");
            if let Some(x) = self.obj_mut(id) {
                x.lit = false;
            }
            self.update_vision();
            return Act::Took;
        }
        if self.w.hero.in_water {
            self.msg("There is not enough oxygen to sustain a fire.");
            return Act::Free;
        }
        let whose = if o.unpaid { "the " } else { "your " };
        self.msg(format!("You light {whose}potion.{}", if self.blind() { "" } else { "  It gives off a dim light." }));
        self.learn_type(id);
        let one = if o.quantity > 1 { self.split_object(id, 1) } else { id };
        if let Some(x) = self.obj_mut(one) {
            x.lit = true;
            if x.diluted {
                x.fuel = (3 * x.fuel + 2) / 4;
            }
        }
        if one != id {
            self.give_hero(one);
        }
        self.update_vision();
        Act::Took
    }
}
