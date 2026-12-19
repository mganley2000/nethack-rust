//! `#dip` (`dodip()`, `potion_dip()`, `H2Opotion_dip()`, `mixtype()` in
//! `src/potion.c`; `dipfountain()` in `src/fountain.c`).

use nethack_content::{Attribute, Material, ObjectClass, Property};

use crate::asks::PendingEffect;
use crate::command::{ItemOption, Prompt, PromptKind};
use crate::destroy::Soaked;
use crate::entity::Buc;
use crate::event::GameEvent;
use crate::game::{Act, Game};
use crate::ids::ObjectId;
use crate::naming::{an, capitalize, plural};
use crate::world::Terrain;

/// `mixtype()`: what two potions (or a unicorn horn or amethyst and a
/// potion) make, if anything definite.
fn mixtype(a: &str, b: &str) -> Option<&'static str> {
    let swap = matches!(b, "POT_GAIN_LEVEL" | "POT_GAIN_ENERGY" | "POT_HEALING" | "POT_EXTRA_HEALING" | "POT_FULL_HEALING" | "POT_ENLIGHTENMENT" | "POT_FRUIT_JUICE")
        && a.starts_with("POT_");
    let (o1, o2) = if swap { (b, a) } else { (a, b) };
    let horn = |o2: &str| match o2 {
        "POT_SICKNESS" => Some("POT_FRUIT_JUICE"),
        "POT_HALLUCINATION" | "POT_BLINDNESS" | "POT_CONFUSION" => Some("POT_WATER"),
        _ => None,
    };
    match o1 {
        "POT_HEALING" if o2 == "POT_SPEED" => Some("POT_EXTRA_HEALING"),
        "POT_HEALING" | "POT_EXTRA_HEALING" | "POT_FULL_HEALING" if matches!(o2, "POT_GAIN_LEVEL" | "POT_GAIN_ENERGY") => Some(match o1 {
            "POT_HEALING" => "POT_EXTRA_HEALING",
            "POT_EXTRA_HEALING" => "POT_FULL_HEALING",
            _ => "POT_GAIN_ABILITY",
        }),
        "POT_HEALING" | "POT_EXTRA_HEALING" | "POT_FULL_HEALING" | "UNICORN_HORN" => horn(o2),
        "AMETHYST" if o2 == "POT_BOOZE" => Some("POT_FRUIT_JUICE"),
        "POT_GAIN_LEVEL" | "POT_GAIN_ENERGY" => match o2 {
            "POT_HEALING" => Some("POT_EXTRA_HEALING"),
            "POT_EXTRA_HEALING" => Some("POT_FULL_HEALING"),
            "POT_FULL_HEALING" => Some("POT_GAIN_ABILITY"),
            "POT_FRUIT_JUICE" => Some("POT_SEE_INVISIBLE"),
            "POT_BOOZE" => Some("POT_HALLUCINATION"),
            _ => None,
        },
        "POT_FRUIT_JUICE" => match o2 {
            "POT_SICKNESS" => Some("POT_SICKNESS"),
            "POT_ENLIGHTENMENT" | "POT_SPEED" => Some("POT_BOOZE"),
            "POT_GAIN_LEVEL" | "POT_GAIN_ENERGY" => Some("POT_SEE_INVISIBLE"),
            _ => None,
        },
        "POT_ENLIGHTENMENT" => match o2 {
            "POT_FRUIT_JUICE" => Some("POT_BOOZE"),
            "POT_BOOZE" => Some("POT_CONFUSION"),
            _ => None,
        },
        _ => None,
    }
}

impl Game {
    /// The water feature under the hero that `#dip` offers.
    fn dip_feature(&self) -> Option<&'static str> {
        if self.levitating() {
            return None;
        }
        match self.lvl().terrain(self.w.hero.pos) {
            Terrain::Fountain => Some("fountain"),
            Terrain::Pool => Some("pool of water"),
            Terrain::Moat => Some("moat"),
            Terrain::Water => Some("water"),
            _ => None,
        }
    }

    /// `dodip()`.
    pub(crate) fn dip(&mut self, item: Option<ObjectId>, into: Option<ObjectId>) -> Act {
        let Some(id) = item else {
            return self.ask_item("What do you want to dip?", "dip", |g, id| !g.object_is_class(id, ObjectClass::Coin));
        };
        if !self.carried(id) {
            return Act::Free;
        }
        match into {
            Some(p) => {
                if !self.carried(p) {
                    return Act::Free;
                }
                self.potion_dip(id, p)
            }
            None => {
                if let Some(feature) = self.dip_feature() {
                    let text = format!("Dip {} into the {feature}?", self.the_obj(id));
                    self.ask(Prompt { text, kind: PromptKind::YesNo }, PendingEffect::DipHere { item: id });
                    return Act::Free;
                }
                let question = format!("What do you want to dip {} into?", self.the_obj(id));
                self.ask_item(&question, "dip into", |g, o| g.object_is_class(o, ObjectClass::Potion))
            }
        }
    }

    /// Declined the fountain or pool: ask for a potion instead.
    pub(crate) fn ask_dip_into(&mut self, item: ObjectId) {
        let options: Vec<ItemOption> = self
            .w
            .hero
            .inventory
            .iter()
            .copied()
            .filter(|o| self.object_is_class(*o, ObjectClass::Potion))
            .filter_map(|o| Some(ItemOption { id: o, letter: self.obj(o)?.inv_letter?, label: self.doname(o) }))
            .collect();
        if options.is_empty() {
            self.msg("You don't have anything to dip into.");
            return;
        }
        let text = format!("What do you want to dip {} into?", self.the_obj(item));
        self.ask(Prompt { text, kind: PromptKind::Item { options } }, PendingEffect::DipInto { item });
    }

    /// The answer to the potion question asked by [`Game::ask_dip_into`].
    pub(crate) fn dip_into(&mut self, item: ObjectId, potion: ObjectId) {
        if self.carried(item) && self.carried(potion) && self.potion_dip(item, potion) == Act::Took {
            self.effect_took = true;
        }
    }

    /// Dipping into the fountain or pool here.
    pub(crate) fn dip_here(&mut self, item: ObjectId) {
        if !self.carried(item) {
            return;
        }
        self.effect_took = true;
        if self.lvl().terrain(self.w.hero.pos) == Terrain::Fountain {
            self.dip_fountain(item);
        } else if self.w.hero.equipment.gloves == Some(item) {
            self.wash_hands();
        } else {
            self.water_damage(item, true);
        }
    }

    /// `wash_hands()`.
    fn wash_hands(&mut self) {
        let glib = self.w.hero.props.timed(Property::Glib) > 0;
        self.msg(format!("You wash your {}{}.", if self.w.hero.equipment.gloves.is_some() { "gloved " } else { "" }, "hands"));
        if glib {
            self.w.hero.props.set_timeout(Property::Glib, 0);
            self.msg("Your fingers are no longer slippery.");
        }
    }

    /// The water's glow (`H2Opotion_dip()`): holy water blesses or
    /// uncurses, unholy water curses or unblesses, plain water soaks.
    /// Returns whether the potion was used.
    fn holy_water_dip(&mut self, water: ObjectId, target: ObjectId) -> bool {
        let Some(w) = self.obj(water).map(|o| o.buc) else { return false };
        let Some(t) = self.obj(target).map(|o| o.buc) else { return false };
        let (new, color, aura) = match (w, t) {
            (Buc::Blessed, Buc::Cursed) => (Buc::Uncursed, "amber", false),
            (Buc::Blessed, Buc::Uncursed) => (Buc::Blessed, "light blue", true),
            (Buc::Cursed, Buc::Blessed) => (Buc::Uncursed, "brown", false),
            (Buc::Cursed, Buc::Uncursed) => (Buc::Cursed, "black", true),
            (Buc::Uncursed, _) => return self.water_damage(target, true) != Soaked::Nothing,
            _ => return false,
        };
        let name = capitalize(&self.your_obj(target));
        let seen = !self.blind();
        if seen {
            if aura {
                self.msg(format!("{name} glows with {} aura.", an(color)));
            } else {
                self.msg(format!("{name} glows {color}."));
            }
        }
        if let Some(x) = self.obj_mut(target) {
            x.buc = new;
            x.buc_known = seen;
        }
        true
    }

    /// `poof()`: the dipped-into potion is used up.
    fn poof(&mut self, potion: ObjectId) {
        self.use_up(potion);
    }

    /// `potion_dip()`.
    fn potion_dip(&mut self, obj: ObjectId, potion: ObjectId) -> Act {
        let pk = self.kind_id(potion);
        if !self.object_is_class(potion, ObjectClass::Potion) {
            self.msg("That is a silly thing to dip into.");
            return Act::Free;
        }
        if potion == obj && self.obj(obj).is_some_and(|o| o.quantity == 1) {
            self.msg("That is a potion bottle, not a Klein bottle!");
            return Act::Free;
        }
        let ok = self.kind_id(obj);
        if pk == "POT_WATER" && self.holy_water_dip(potion, obj) {
            self.poof(potion);
            return Act::Took;
        }
        if self.object_is_class(obj, ObjectClass::Potion) && ok != pk {
            self.mix_potions(obj, potion);
            return Act::Took;
        }
        if pk == "POT_ACID" && ok == "CORPSE" && self.obj(obj).and_then(|o| o.corpse_of).is_some_and(|c| self.cat.monster(c).id == "LICHEN") {
            let color = if self.blind() { "wrinkled" } else if self.obj(potion).is_some_and(|p| p.diluted) { "orange" } else { "red" };
            self.msg(format!("The {} turns {color} around the edges.", self.xname(obj)));
            return Act::Took;
        }
        if pk == "POT_WATER" && ok == "TOWEL" {
            self.msg("The towel soaks it up!");
            self.poof(potion);
            return Act::Took;
        }
        if self.is_poisonable(obj) {
            let poisoned = self.obj(obj).is_some_and(|o| o.poisoned);
            if pk == "POT_SICKNESS" && !poisoned {
                let which = if self.obj(potion).is_some_and(|p| p.quantity > 1) { format!("One of the {}", plural(&self.xname(potion))) } else { format!("The {}", self.xname(potion)) };
                self.msg(format!("{which} forms a coating on the {}.", self.xname(obj)));
                if let Some(x) = self.obj_mut(obj) {
                    x.poisoned = true;
                }
                self.poof(potion);
                return Act::Took;
            }
            if poisoned && !self.permapoisoned(obj) && matches!(pk.as_str(), "POT_HEALING" | "POT_EXTRA_HEALING" | "POT_FULL_HEALING") {
                self.msg(format!("A coating wears off the {}.", self.xname(obj)));
                if let Some(x) = self.obj_mut(obj) {
                    x.poisoned = false;
                }
                self.poof(potion);
                return Act::Took;
            }
        }
        if pk == "POT_ACID" && self.corrode_object(obj) {
            self.poof(potion);
            return Act::Took;
        }
        let weapon = self.object_is_class(obj, ObjectClass::Weapon) || self.otyp(obj).is_some_and(|k| self.cat.object(k).skill.is_some() && self.cat.object(k).class == ObjectClass::Tool);
        if pk == "POT_OIL" && (self.obj(potion).is_some_and(|p| p.lit || p.buc == Buc::Cursed) || weapon) {
            self.oil_dip(obj, potion);
            return Act::Took;
        }
        if matches!(ok.as_str(), "OIL_LAMP" | "MAGIC_LAMP") && pk == "POT_OIL" {
            self.refill_lamp(obj, potion);
            return Act::Took;
        }
        if matches!(ok.as_str(), "UNICORN_HORN" | "AMETHYST") {
            if let Some(mix) = mixtype(&ok, &pk) {
                self.transform_potion(obj, potion, mix);
                return Act::Took;
            }
        }
        self.msg("Interesting...");
        Act::Took
    }

    /// Mixing two different potions (`potion_dip()`'s alchemy).
    fn mix_potions(&mut self, obj: ObjectId, potion: ObjectId) {
        let (ok, pk) = (self.kind_id(obj), self.kind_id(potion));
        let mixture = mixtype(&ok, &pk);
        let magic = match mixture {
            Some(m) => self.cat.object_id(m).is_some_and(|k| self.cat.object(k).magic),
            None => [obj, potion].iter().any(|o| self.otyp(*o).is_some_and(|k| self.cat.object(k).magic)),
        };
        let o = self.obj(obj).cloned().expect("dipped potion");
        let mut amt = o.quantity;
        let cap = if o.diluted { 2 } else if magic { 3 } else { 7 };
        let mut lead = "The".to_string();
        let mut obj = obj;
        if amt > cap {
            amt = if o.diluted {
                2
            } else if magic {
                self.rng().rnd(amt.min(8) - 2) + 2
            } else {
                self.rng().rnd(amt - 6) + 6
            };
            if amt < o.quantity {
                obj = self.split_object(obj, amt);
                lead = format!("{amt} of the");
            }
        }
        let names = if amt > 1 { plural(&self.xname(obj)) } else { self.xname(obj) };
        let one_of = if self.obj(potion).is_some_and(|p| p.quantity > 1) { "one of " } else { "" };
        self.msg(format!("{lead} {names} mix{} with {one_of}the {}...", if amt > 1 { "" } else { "es" }, self.xname(potion)));
        self.use_up(potion);
        let smock = self.w.hero.equipment.cloak.is_some_and(|c| self.is_kind(c, "ALCHEMY_SMOCK"));
        let explodes = o.buc == Buc::Cursed || ok == "POT_ACID" || (ok == "POT_OIL" && o.lit) || self.rng().rn2(if smock { 30 } else { 10 }) == 0;
        if explodes {
            self.msg(if self.hero_has(Property::Deaf) { "They explode!" } else { "BOOM!  They explode!" });
            self.wake_nearto(self.w.hero.pos, 81);
            self.exercise(Attribute::Str, false);
            self.potion_vapors(&ok);
            self.detach_object(obj);
            self.destroy_object(obj);
            let d = amt + self.rng().rnd(9);
            self.hurt_hero(d, "an alchemic blast");
            return;
        }
        let new_kind = match mixture {
            Some(m) => Some(m.to_string()),
            None => match if o.diluted { 1 } else { self.rng().rnd(8) } {
                1 => Some("POT_WATER".to_string()),
                2 | 3 => Some("POT_SICKNESS".to_string()),
                4 => self.random_object_of_class(ObjectClass::Potion).map(|k| self.cat.object(k).id.clone()),
                _ => None,
            },
        };
        let Some(new_kind) = new_kind else {
            self.detach_object(obj);
            self.destroy_object(obj);
            self.msg(format!("The mixture {}evaporates.", if self.blind() { "" } else { "glows brightly and " }));
            return;
        };
        let k = self.kind_of(&new_kind);
        let blind = self.blind();
        if let Some(x) = self.obj_mut(obj) {
            x.kind = k;
            x.buc = Buc::Uncursed;
            x.buc_known = false;
            x.diluted = new_kind != "POT_WATER";
            if blind {
                x.desc_known = false;
            }
            if new_kind == "POT_OIL" {
                x.fuel = crate::light::MAX_OIL_IN_FLASK;
            }
        }
        if new_kind == "POT_WATER" {
            self.msg(format!("The mixture bubbles{}.", if blind { "" } else { ", then clears" }));
        } else if !blind {
            let color = self.w.discoveries.description(k).unwrap_or("strange").to_string();
            self.msg(format!("The mixture looks {color}."));
        }
        self.detach_object(obj);
        self.give_hero(obj);
    }

    /// `erode_obj(..., ERODE_CORRODE, ...)` for a dip in acid.
    fn corrode_object(&mut self, id: ObjectId) -> bool {
        let Some(o) = self.obj(id).cloned() else { return false };
        let mat = self.cat.object(o.kind).material;
        if !matches!(mat, Material::Iron | Material::Copper) {
            return false;
        }
        let name = capitalize(&self.your_obj(id));
        if o.erode_proof {
            self.msg(format!("Somehow, {} is not affected.", self.your_obj(id)));
            return true;
        }
        if o.eroded >= 3 {
            self.msg(format!("{name} looks completely corroded."));
            return true;
        }
        let degree = ["", " further", " completely"][o.eroded as usize];
        self.msg(format!("{name} corrode{}{degree}.", if o.quantity > 1 { "" } else { "s" }));
        if let Some(x) = self.obj_mut(id) {
            x.eroded += 1;
        }
        true
    }

    /// Dipping a weapon into oil, or into burning or cursed oil.
    fn oil_dip(&mut self, obj: ObjectId, potion: ObjectId) {
        let p = self.obj(potion).cloned().expect("oil");
        let name = capitalize(&self.your_obj(obj));
        let mut wise = false;
        if p.lit {
            self.msg(format!("{name} is engulfed in flames!"));
            self.destroy_items(None, crate::destroy::Element::Fire, 1);
        } else if p.buc == Buc::Cursed {
            self.msg(format!("The potion spills and covers your {} with oil.", if self.w.hero.equipment.gloves.is_some() { "gloves" } else { "fingers" }));
            let t = self.w.hero.props.timed(Property::Glib) + self.rng().d(2, 10);
            self.w.hero.props.set_timeout(Property::Glib, t);
        } else {
            let o = self.obj(obj).cloned().expect("dipped");
            let def = self.cat.object(o.kind).clone();
            let fixable = matches!(def.material, Material::Iron | Material::Copper) && !def.is_ammo() && o.eroded > 0;
            if !fixable {
                self.msg(if self.blind() { format!("{name} feels oily.") } else { format!("{name} gleams with an oily sheen.") });
            } else {
                let what = if def.material == Material::Copper { "corroded" } else { "rusty" };
                self.msg(format!("{name} is less {what}."));
                if let Some(x) = self.obj_mut(obj) {
                    x.eroded -= 1;
                }
                wise = true;
            }
        }
        self.exercise(Attribute::Wis, wise);
        self.learn_type(potion);
        self.use_up(potion);
    }

    /// Filling an oil lamp (or an empty magic lamp) from a potion of oil.
    fn refill_lamp(&mut self, lamp: ObjectId, potion: ObjectId) {
        let (l, p) = (self.obj(lamp).cloned().expect("lamp"), self.obj(potion).cloned().expect("oil"));
        if l.lit || p.lit {
            self.use_up(potion);
            let d = self.rng().d(6, 6);
            let hero = self.w.hero.pos;
            self.explode(hero, crate::event::Blast::Fire, d, "fireball", crate::explode::ExplSource::Spell, crate::combat::Killer::Hero);
            self.exercise(Attribute::Wis, false);
            return;
        }
        if self.is_kind(lamp, "MAGIC_LAMP") && l.spe == 0 {
            let k = self.kind_of("OIL_LAMP");
            if let Some(x) = self.obj_mut(lamp) {
                x.kind = k;
                x.fuel = 0;
            }
        }
        let fuel = self.obj(lamp).map_or(0, |o| o.fuel);
        if fuel > 1000 {
            self.msg(format!("{} is full.", capitalize(&self.your_obj(lamp))));
        } else {
            self.msg(format!("You fill {} with oil.", self.your_obj(lamp)));
            let add = if p.diluted { 3 } else { 4 } * p.fuel / 2;
            if let Some(x) = self.obj_mut(lamp) {
                x.fuel = (x.fuel + add).min(1500);
            }
            self.use_up(potion);
            self.exercise(Attribute::Wis, true);
        }
        self.learn_type(potion);
        if let Some(x) = self.obj_mut(lamp) {
            x.spe = 1;
        }
    }

    /// A unicorn horn or amethyst changes one of the potions.
    fn transform_potion(&mut self, obj: ObjectId, potion: ObjectId, mix: &str) {
        let several = self.obj(potion).is_some_and(|p| p.quantity > 1);
        let old_color = self.obj(potion).filter(|p| p.desc_known).and_then(|p| self.w.discoveries.description(p.kind)).map(|d| format!("{d} "));
        let one = if several { self.split_object(potion, 1) } else { potion };
        let k = self.kind_of(mix);
        let cursed = self.obj(obj).is_some_and(|o| o.buc == Buc::Cursed);
        if let Some(x) = self.obj_mut(one) {
            x.kind = k;
            x.buc = if mix != "POT_WATER" && cursed { Buc::Cursed } else { Buc::Uncursed };
            if mix == "POT_WATER" {
                x.diluted = false;
            }
            x.buc_known = false;
        }
        if !self.blind() {
            let new = if mix == "POT_WATER" { "clears".to_string() } else { format!("turns {}", self.w.discoveries.description(k).unwrap_or("strange")) };
            self.msg(format!("The {}potion{} {new}.", old_color.unwrap_or_default(), if several { " that you dipped into" } else { "" }));
        }
        if one != potion {
            self.give_hero(one);
        }
    }

    /// `dipfountain()`.
    fn dip_fountain(&mut self, obj: ObjectId) {
        let hero = self.w.hero.pos;
        let excalibur = self.cat.artifact_id("EXCALIBUR");
        let o = self.obj(obj).cloned().expect("dipped");
        let made = excalibur.is_some_and(|a| self.w.objects.iter().any(|(_, x)| x.artifact == Some(a)));
        let knight = self.cat.roles[self.w.hero.role].name == "Knight";
        if self.is_kind(obj, "LONG_SWORD") && self.w.hero.xlevel >= 5 && self.rng().rn2(if knight { 6 } else { 30 }) == 0 && o.quantity == 1 && o.artifact.is_none() && !made {
            if self.w.hero.alignment != crate::hero::Alignment::Lawful {
                self.msg("A freezing mist rises from the water and envelopes the sword.");
                self.msg("The fountain disappears!");
                let drop = self.rng().rn2(3) == 0;
                if let Some(x) = self.obj_mut(obj) {
                    x.buc = Buc::Cursed;
                    if x.spe > -6 && drop {
                        x.spe -= 1;
                    }
                    x.erode_proof = false;
                }
                self.exercise(Attribute::Wis, false);
            } else {
                self.msg("From the murky depths, a hand reaches up to bless the sword.");
                self.msg("As the hand retreats, the fountain disappears!");
                if let Some(x) = self.obj_mut(obj) {
                    x.artifact = excalibur;
                    x.buc = Buc::Blessed;
                    x.eroded = 0;
                    x.erode_proof = true;
                }
                self.exercise(Attribute::Wis, true);
            }
            self.lvl_mut().set_terrain(hero, Terrain::Room);
            self.event(GameEvent::TerrainChanged { pos: hero, terrain: Terrain::Room });
            return;
        }
        let er = if self.w.hero.equipment.gloves == Some(obj) {
            self.wash_hands();
            Soaked::Nothing
        } else {
            self.water_damage(obj, true)
        };
        if er == Soaked::Destroyed || (er != Soaked::Nothing && self.rng().rn2(2) == 0) {
            return;
        }
        match self.rng().rnd(30) {
            16 => {
                if let Some(x) = self.obj_mut(obj) {
                    x.buc = Buc::Cursed;
                }
            }
            17..=20 => {
                if self.obj(obj).is_some_and(|x| x.buc == Buc::Cursed) {
                    if !self.blind() {
                        self.msg("The water glows for a moment.");
                    }
                    if let Some(x) = self.obj_mut(obj) {
                        x.buc = Buc::Uncursed;
                    }
                } else {
                    self.msg("A feeling of loss comes over you.");
                }
            }
            21 => {
                self.msg("You unleash a water demon!");
                if let (Some(k), Some(p)) = (self.cat.monster_id("WATER_DEMON"), self.free_spot_near(hero)) {
                    if self.rng().rnd(100) > 80 + self.difficulty() {
                        self.msg("Grateful for his release, he grants you a wish!");
                        self.request_wish();
                    } else {
                        self.make_monster(k, p, crate::gen::MakeOpts { peaceful: Some(false), asleep: Some(false), ..Default::default() });
                    }
                }
            }
            22 => {
                let made = self.cat.monster_id("WATER_NYMPH").zip(self.free_spot_near(hero)).and_then(|(k, p)| self.make_monster(k, p, crate::gen::MakeOpts { asleep: Some(false), ..Default::default() }));
                self.msg(if made.is_some() { "You attract a water nymph!" } else { "A large bubble rises to the surface and pops." });
            }
            23 => {
                self.msg(if self.blind() { "You hear something hissing!" } else { "An endless stream of snakes pours forth!" });
                if let Some(k) = self.cat.monster_id("WATER_MOCCASIN") {
                    for _ in 0..self.rng().rn1(5, 2) {
                        if let Some(p) = self.free_spot_near(hero) {
                            self.make_monster(k, p, crate::gen::MakeOpts { peaceful: Some(false), ..Default::default() });
                        }
                    }
                }
            }
            24 => {
                self.msg(if self.blind() { "You feel a gem here!" } else { "You spot a gem in the sparkling waters!" });
                if let Some(k) = self.random_object_of_class(ObjectClass::Gem) {
                    let gem = self.make_object(k, true);
                    self.place_here(gem, hero);
                }
                self.exercise(Attribute::Wis, true);
            }
            25 => self.msg("Water gushes forth from the overflowing fountain!"),
            26 => self.msg("A strange tingling runs up your arm."),
            27 => self.msg("You feel a sudden chill."),
            28 => {
                self.msg("An urge to take a bath overwhelms you.");
                let money = self.hero_gold();
                if money > 10 {
                    let lose = (crate::steal::some_gold(self, money) / 10).max(1);
                    self.take_hero_gold(lose);
                    self.msg("You lost some of your gold in the fountain!");
                    self.exercise(Attribute::Wis, false);
                }
            }
            29 => {
                let key = self.here();
                let levels = self.w.dungeon.info(key.dungeon).map_or(1, |d| d.levels as i32);
                let n = self.rng().rnd((levels - key.level as i32 + 1).max(1) * 2) + 5;
                self.make_gold_at(hero, n);
                if !self.blind() {
                    self.msg("Far below you, you see coins glistening in the water.");
                }
                self.exercise(Attribute::Wis, true);
            }
            _ => {
                if er == Soaked::Nothing {
                    self.msg("Nothing seems to happen.");
                }
            }
        }
        if self.rng().rn2(3) == 0 && self.lvl().terrain(hero) == Terrain::Fountain {
            self.lvl_mut().set_terrain(hero, Terrain::Room);
            self.event(GameEvent::TerrainChanged { pos: hero, terrain: Terrain::Room });
            self.msg("The fountain dries up!");
        }
    }
}
