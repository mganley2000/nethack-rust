//! Tins (`start_tin()`, `consume_tin()` in `src/eat.c`) and the tinning
//! kit (`use_tinning_kit()` in `src/apply.c`).

use nethack_content::{Attribute, GenFlag, MonFlag, MonsterClass, MonsterKind, Property};

use crate::asks::PendingEffect;
use crate::command::{ItemOption, Prompt, PromptKind};
use crate::entity::{Buc, ObjLoc, Object};
use crate::game::{Act, Game, Occupation, OccupationKind};
use crate::ids::ObjectId;
use crate::naming::plural;

/// `tintxts[]`: description, nutrition, and whether it is greasy.
const TINS: &[(&str, i32, bool)] = &[
    ("rotten", -50, false),
    ("homemade", 50, false),
    ("soup made from", 20, false),
    ("french fried", 40, true),
    ("pickled", 40, false),
    ("boiled", 50, false),
    ("smoked", 50, false),
    ("dried", 55, false),
    ("deep fried", 60, true),
    ("szechuan", 70, false),
    ("broiled", 80, false),
    ("stir fried", 80, true),
    ("sauteed", 95, false),
    ("candied", 100, false),
    ("pureed", 500, false),
];
const ROTTEN: usize = 0;
const HOMEMADE: usize = 1;
/// `obj->spe` of a tin of spinach; other tins store `-(variety + 1)`.
const SPINACH: i32 = 1;

const DAGGERS: &[&str] = &["DAGGER", "SILVER_DAGGER", "ELVEN_DAGGER", "ORCISH_DAGGER", "ATHAME", "KNIFE", "STILETTO", "CRYSKNIFE"];

impl Game {
    /// `vegetarian()`: tins of these hold the creature itself, not its meat.
    pub(crate) fn vegetarian(&self, m: MonsterKind) -> bool {
        let d = self.cat.monster(m);
        match d.class {
            MonsterClass::Blob | MonsterClass::Jelly | MonsterClass::Fungus | MonsterClass::Vortex | MonsterClass::Light | MonsterClass::Ghost => true,
            MonsterClass::Elemental => d.id != "STALKER",
            MonsterClass::Golem => !matches!(d.id.as_str(), "FLESH_GOLEM" | "LEATHER_GOLEM"),
            MonsterClass::Pudding => d.id != "BLACK_PUDDING",
            _ => false,
        }
    }

    /// `nonrotting_corpse()`.
    fn nonrotting_corpse(&self, m: MonsterKind) -> bool {
        matches!(self.cat.monster(m).id.as_str(), "LIZARD" | "LICHEN" | "DEATH" | "PESTILENCE" | "FAMINE")
    }

    /// `mksobj()` for a tin: one in six holds spinach, the rest a random
    /// species prepared some random way.
    pub(crate) fn init_tin(&mut self, id: ObjectId) {
        if let Some(o) = self.obj_mut(id) {
            o.corpse_of = None;
            o.spe = 0;
        }
        if self.rng().rn2(6) == 0 {
            if let Some(o) = self.obj_mut(id) {
                o.spe = SPINACH;
            }
            return;
        }
        for _ in 0..200 {
            let Some(m) = self.random_monster_kind(false) else { continue };
            let d = self.cat.monster(m);
            if d.nutrition > 0 && !d.generated(GenFlag::NoCorpse) {
                if let Some(o) = self.obj_mut(id) {
                    o.corpse_of = Some(m);
                }
                self.set_tin_variety(id, None);
                return;
            }
        }
    }

    /// `set_tin_variety()`; `None` picks one at random.
    fn set_tin_variety(&mut self, id: ObjectId, force: Option<usize>) {
        let mnum = self.obj(id).and_then(|o| o.corpse_of);
        let r = match force {
            Some(r) => r,
            None => {
                let r = self.rng().rn2(TINS.len() as i32) as usize;
                if r == ROTTEN && mnum.is_some_and(|m| self.nonrotting_corpse(m)) {
                    HOMEMADE
                } else {
                    r
                }
            }
        };
        if let Some(o) = self.obj_mut(id) {
            o.spe = -(r as i32 + 1);
        }
    }

    /// `tin_variety()` when opening; `None` is spinach.
    fn tin_variety(&mut self, id: ObjectId) -> Option<usize> {
        let o = self.obj(id).cloned()?;
        if o.spe == SPINACH {
            return None;
        }
        let mut r = if o.buc == Buc::Cursed {
            ROTTEN
        } else if o.spe < 0 {
            ((-o.spe - 1) as usize).min(TINS.len() - 1)
        } else {
            self.rng().rn2(TINS.len() as i32) as usize
        };
        if r == HOMEMADE && o.buc != Buc::Blessed && self.rng().rn2(7) == 0 {
            r = ROTTEN;
        }
        if r == ROTTEN && o.corpse_of.is_some_and(|m| self.nonrotting_corpse(m)) {
            r = HOMEMADE;
        }
        Some(r)
    }

    /// `tin_details()`: "tin of spinach", "homemade tin of newt meat".
    pub(crate) fn tin_name(&self, o: &Object) -> String {
        if o.spe == SPINACH {
            return "tin of spinach".into();
        }
        let Some(m) = o.corpse_of else { return "empty tin".into() };
        let d = self.cat.monster(m);
        let what = if self.vegetarian(m) { d.name.clone() } else { format!("{} meat", d.name) };
        if o.spe >= 0 {
            return format!("tin of {what}");
        }
        let mut r = if o.buc == Buc::Cursed { ROTTEN } else { ((-o.spe - 1) as usize).min(TINS.len() - 1) };
        if r == ROTTEN && self.nonrotting_corpse(m) {
            r = HOMEMADE;
        }
        match r {
            ROTTEN | HOMEMADE => format!("{} tin of {what}", TINS[r].0),
            _ => format!("tin of {} {what}", TINS[r].0),
        }
    }

    /// `start_tin()`: tools open tins faster; bare hands take a while.
    pub(crate) fn start_tin(&mut self, tin: ObjectId) -> Act {
        let form = self.w.hero.polymorph.as_ref().map(|f| self.cat.monster(f.kind).clone());
        let blessed = self.obj(tin).is_some_and(|o| o.buc == Buc::Blessed);
        let weapon = self.w.hero.equipment.weapon;
        let wielding = |g: &Game, ids: &[&str]| weapon.is_some_and(|w| ids.iter().any(|k| g.is_kind(w, k)));
        let mut mesg = "You succeed in opening the tin.";
        let delay;
        if form.as_ref().is_some_and(|d| d.has(MonFlag::Metallivore)) {
            mesg = "You bite right into the metal tin...";
            delay = 0;
        } else if form.as_ref().is_some_and(|d| d.has(MonFlag::NoHands) || d.size == nethack_content::Size::Tiny) {
            self.msg("You cannot handle the tin properly to open it.");
            return Act::Took;
        } else if blessed {
            let magic = wielding(self, &["TIN_OPENER"]) && weapon.and_then(|w| self.obj(w)).is_some_and(|o| o.buc == Buc::Blessed);
            delay = if magic { 0 } else { self.rng().rn2(2) };
            if delay == 0 {
                mesg = "The tin opens like magic!";
            } else {
                self.msg("The tin seems easy to open.");
            }
        } else if let Some(w) = weapon.filter(|_| wielding(self, &["TIN_OPENER", "PICK_AXE", "AXE"]) || wielding(self, DAGGERS)) {
            delay = if self.is_kind(w, "TIN_OPENER") {
                mesg = "You easily open the tin.";
                let buc = self.obj(w).map_or(Buc::Uncursed, |o| o.buc);
                self.rng().rn2(match buc {
                    Buc::Cursed => 3,
                    Buc::Uncursed => 2,
                    Buc::Blessed => 1,
                })
            } else if wielding(self, DAGGERS) {
                3
            } else {
                6
            };
            self.msg(format!("Using {} you try to open the tin.", self.your_obj(w)));
        } else {
            self.msg("It is not so easy to open this tin.");
            if self.hero_has(Property::Glib) {
                let fingers = if self.w.hero.equipment.gloves.is_some() { "gloves" } else { "fingers" };
                self.msg(format!("The tin slips from your {fingers}."));
                self.drop_tin(tin);
                return Act::Took;
            }
            let effort = self.w.hero.attr(Attribute::Dex) + self.str_score();
            delay = self.rng().rn1(1 + 500 / effort.max(1), 10);
        }
        if delay == 0 {
            self.consume_tin(tin, mesg);
        } else {
            // `opentin()` gives up after 50 turns.
            let kind = OccupationKind::OpeningTin { tin, give_up: delay > 50 };
            self.w.occupation = Some(Occupation { kind, turns_left: delay.min(51) });
        }
        Act::Took
    }

    fn drop_tin(&mut self, tin: ObjectId) {
        let pos = self.w.hero.pos;
        if self.carried(tin) || self.obj(tin).is_some_and(|o| o.loc == ObjLoc::Limbo) {
            self.detach_object(tin);
            self.place_here(tin, pos);
        }
    }

    /// The last turn of `opentin()`.
    pub(crate) fn open_tin_done(&mut self, tin: ObjectId, give_up: bool) {
        let here = self.lvl().objects_at(self.w.hero.pos).contains(&tin);
        let limbo = self.obj(tin).is_some_and(|o| o.loc == ObjLoc::Limbo);
        if !self.carried(tin) && !here && !limbo {
            return;
        }
        if give_up {
            self.msg("You give up your attempt to open the tin.");
            if limbo {
                self.give_hero(tin);
            }
            return;
        }
        self.consume_tin(tin, "You succeed in opening the tin.");
    }

    /// `consume_tin()` up to "Eat it?".
    fn consume_tin(&mut self, tin: ObjectId, mesg: &str) {
        let variety = self.tin_variety(tin);
        let Some(o) = self.obj(tin).cloned() else { return };
        if o.buc == Buc::Cursed && variety != Some(HOMEMADE) && self.rng().rn2(8) == 0 {
            self.booby_trapped("tin");
            self.destroy_object(tin);
            return;
        }
        self.msg(mesg);
        let Some(r) = variety else {
            if o.buc == Buc::Cursed {
                self.msg(if self.blind() { "It contains some decaying substance." } else { "It contains some decaying green substance." });
            } else {
                self.msg("It contains spinach.");
                self.mark_tin_known(tin);
            }
            self.ask_eat_tin(tin, None);
            return;
        };
        let Some(m) = o.corpse_of else {
            self.msg(if self.hero_has(Property::Halluc) { "It's full of dehydrated water." } else { "It turns out to be empty." });
            self.mark_tin_known(tin);
            self.destroy_object(tin);
            return;
        };
        let d = self.cat.monster(m).clone();
        let what = if matches!(d.id.as_str(), "COCKATRICE" | "CHICKATRICE") && (self.hero_has(Property::StoneRes) || self.hero_has(Property::Halluc)) {
            "chicken".to_string()
        } else if d.generated(GenFlag::Unique) {
            if d.name.starts_with(|c: char| c.is_uppercase()) { d.name.clone() } else { format!("the {}", d.name) }
        } else {
            plural(&d.name)
        };
        self.msg(format!("It smells like {what}."));
        self.ask_eat_tin(tin, Some(r));
    }

    fn ask_eat_tin(&mut self, tin: ObjectId, variety: Option<usize>) {
        let prompt = Prompt { text: "Eat it?".into(), kind: PromptKind::YesNo };
        self.ask(prompt, PendingEffect::EatTin { tin, variety: variety.map(|r| r as u8) });
    }

    fn mark_tin_known(&mut self, tin: ObjectId) {
        if let Some(o) = self.obj_mut(tin) {
            o.known = true;
        }
    }

    /// The rest of `consume_tin()` once the hero has answered "Eat it?".
    pub(crate) fn finish_tin(&mut self, tin: ObjectId, variety: Option<u8>, eat: bool) {
        let Some(o) = self.obj(tin).cloned() else { return };
        if !eat {
            self.msg("You discard the open tin.");
            if !self.hero_has(Property::Halluc) {
                self.mark_tin_known(tin);
            }
            self.destroy_object(tin);
            return;
        }
        self.mark_tin_known(tin);
        let Some(r) = variety.map(|r| (r as usize).min(TINS.len() - 1)) else {
            if o.buc != Buc::Cursed {
                let who = if self.hero_has(Property::Halluc) {
                    "Swee'pea"
                } else if self.hero_has(Property::FixedAbil) {
                    if self.hero_gender() == crate::hero::Gender::Female { "Olive Oyl" } else { "Bluto" }
                } else {
                    "Popeye"
                };
                self.msg(format!("This makes you feel like {who}!"));
            }
            self.spinach_strength(o.buc == Buc::Cursed);
            let nut = match o.buc {
                Buc::Blessed => 600,
                Buc::Uncursed => 400 + self.rng().rnd(200),
                Buc::Cursed => 200 + self.rng().rnd(400),
            };
            self.destroy_object(tin);
            self.w.hero.nutrition += nut;
            return;
        };
        let Some(m) = o.corpse_of else {
            self.destroy_object(tin);
            return;
        };
        let d = self.cat.monster(m).clone();
        self.msg(format!("You consume {} {}.", TINS[r].0, d.name));
        if !self.corpse_prefix(m) {
            return;
        }
        self.corpse_after_meal(m);
        if self.is_over() {
            return;
        }
        let (_, nut, greasy) = TINS[r];
        if nut < 0 {
            let t = self.rng().rn1(15, 10);
            self.w.hero.props.set_timeout(Property::Vomiting, t);
        } else {
            let nut = if r == HOMEMADE { nut.min(d.nutrition as i32) } else { nut };
            self.destroy_object(tin);
            self.w.hero.nutrition += nut;
        }
        if self.obj(tin).is_some() {
            self.destroy_object(tin);
        }
        if greasy {
            let already = self.w.hero.props.timed(Property::Glib);
            let t = self.rng().rn1(11, 5);
            self.w.hero.props.set_timeout(Property::Glib, already + t);
            let fingers = if self.w.hero.equipment.gloves.is_some() { "gloves" } else { "fingers" };
            let how = if already > 0 { "even more" } else { "very" };
            self.msg(format!("Eating {} food made your {fingers} {how} slippery.", TINS[r].0));
        }
    }

    /// `gainstr()` with no fixed amount.
    fn spinach_strength(&mut self, cursed: bool) {
        let s = self.w.hero.attr(Attribute::Str);
        let n = if s < 18 {
            if self.rng().rn2(4) != 0 { 1 } else { self.rng().rnd(6) }
        } else if s < 18 + 85 {
            self.rng().rnd(10)
        } else {
            1
        };
        if self.hero_has(Property::FixedAbil) {
            return;
        }
        let max = self.cat.races[self.w.hero.race].attr_max[Attribute::Str as usize];
        let h = &mut self.w.hero;
        let new = if cursed { (s - n).max(3) } else { (s + n).min(max) };
        *h.attr_mut(Attribute::Str) = new;
        let i = Attribute::Str as usize;
        h.attr_max[i] = h.attr_max[i].max(new);
    }

    /// `b_trapped()`: a booby-trapped container or tin explodes.
    pub(crate) fn booby_trapped(&mut self, what: &str) {
        let lvl = self.difficulty();
        let dmg = self.rng().rnd(5 + if lvl < 5 { lvl } else { 2 + lvl / 2 });
        self.msg(format!("KABOOM!!  The {what} was booby-trapped!"));
        let dmg = if self.hero_has(Property::HalfPhdam) { (dmg + 1) / 2 } else { dmg };
        self.hurt_hero(dmg, "explosion");
        self.w.hero.props.add_timeout(Property::Stunned, dmg);
    }

    /// `use_tinning_kit()`: preserve a corpse from the floor or the pack.
    pub(crate) fn use_tinning_kit(&mut self, kit: ObjectId, target: Option<ObjectId>) -> Act {
        if self.obj(kit).is_some_and(|o| o.spe <= 0) {
            self.msg("You seem to be out of tins.");
            return Act::Took;
        }
        let Some(corpse) = target else {
            let mut options = Vec::new();
            if !self.levitating() {
                for &o in self.lvl().objects_at(self.w.hero.pos) {
                    if self.is_kind(o, "CORPSE") {
                        options.push(ItemOption { id: o, letter: ',', label: format!("{} (on the floor)", self.doname(o)) });
                    }
                }
            }
            for &o in &self.w.hero.inventory {
                if self.is_kind(o, "CORPSE") {
                    if let Some(letter) = self.obj(o).and_then(|x| x.inv_letter) {
                        options.push(ItemOption { id: o, letter, label: self.doname(o) });
                    }
                }
            }
            if options.is_empty() {
                self.msg("You don't have anything to tin.");
                return Act::Free;
            }
            return Act::Ask(Prompt { text: "What do you want to tin?".into(), kind: PromptKind::Item { options } });
        };
        let here = self.lvl().objects_at(self.w.hero.pos).contains(&corpse);
        if !self.is_kind(corpse, "CORPSE") || !(self.carried(corpse) || here) {
            return Act::Free;
        }
        let Some(c) = self.obj(corpse).cloned() else { return Act::Free };
        let Some(m) = c.corpse_of else { return Act::Free };
        let d = self.cat.monster(m).clone();
        if c.eaten > 0 {
            self.msg("You cannot tin something which is partly eaten.");
            return Act::Took;
        }
        if matches!(d.id.as_str(), "COCKATRICE" | "CHICKATRICE") && !self.hero_has(Property::StoneRes) && self.w.hero.equipment.gloves.is_none() {
            self.msg(format!("Tinning {} without wearing gloves is a fatal mistake...", crate::naming::an(&format!("{} corpse", d.name))));
            self.hero_dies(&format!("killed by trying to tin {} without gloves", crate::naming::an(&format!("{} corpse", d.name))), crate::command::EndKind::Died);
            return Act::Took;
        }
        if matches!(d.id.as_str(), "DEATH" | "PESTILENCE" | "FAMINE") {
            self.msg("Yes...  But War does not preserve its enemies...");
            return Act::Took;
        }
        if d.nutrition == 0 {
            self.msg("That's too insubstantial to tin.");
            return Act::Took;
        }
        self.usage_fee(kit, false);
        if let Some(o) = self.obj_mut(kit) {
            o.spe -= 1;
        }
        let kit_buc = self.obj(kit).map_or(Buc::Uncursed, |o| o.buc);
        let can = self.make_object(self.kind_of("TIN"), false);
        if let Some(o) = self.obj_mut(can) {
            o.corpse_of = Some(m);
            o.buc = kit_buc;
            o.known = true;
        }
        self.set_tin_variety(can, Some(HOMEMADE));
        if c.quantity > 1 {
            let one = self.split_object(corpse, 1);
            self.destroy_object(one);
        } else {
            self.destroy_object(corpse);
        }
        let held = self.give_hero(can);
        self.print_inventory_line(held);
        Act::Took
    }
}
