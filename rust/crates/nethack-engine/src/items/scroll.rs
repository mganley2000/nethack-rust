//! Reading scrolls and studying spellbooks (`src/read.c`, `src/spell.c`).

use nethack_content::{Attribute, ObjectClass, Property};

use crate::command::{EndKind, ItemOption, Prompt, PromptKind};
use crate::entity::Buc;
use crate::game::{Act, Game, Occupation, OccupationKind};
use crate::hero::KnownSpell;
use crate::ids::{MonsterId, ObjectId};
use crate::naming::{capitalize, plural};

/// Spell retention after studying (`KEEN`).
const KEEN: i32 = 20000;

impl Game {
    /// `doread()`.
    pub(crate) fn read(&mut self, item: Option<ObjectId>, target: Option<ObjectId>, text: Option<String>) -> Act {
        let Some(id) = item else {
            return self.ask_item("What do you want to read?", "read", |g, id| {
                g.object_is_class(id, ObjectClass::Scroll) || g.object_is_class(id, ObjectClass::Spbook)
            });
        };
        if !self.carried(id) {
            return Act::Free;
        }
        if self.object_is_class(id, ObjectClass::Spbook) {
            return self.study(id);
        }
        if !self.object_is_class(id, ObjectClass::Scroll) {
            self.msg("That is a silly thing to read.");
            return Act::Free;
        }
        let known = self.otyp(id).is_some_and(|k| self.w.discoveries.is_known(&self.cat, k));
        if self.blind() && !known {
            self.msg("Being blind, you cannot read the formula on the scroll.");
            return Act::Free;
        }
        let kind_id = self.otyp(id).map(|k| self.cat.object(k).id.clone()).unwrap_or_default();
        // Charging asks before the scroll is used up; identify and genocide
        // ask afterwards, from the effect.
        if kind_id == "SCR_CHARGING" && target.is_none() && known && !self.confused() {
            if let Some(p) = self.charging_prompt() {
                return Act::Ask(p);
            }
        }
        let scroll = if self.obj(id).is_some_and(|o| o.quantity > 1) { self.split_object(id, 1) } else { id };
        self.detach_object(scroll);
        self.msg("As you read the scroll, it disappears.");
        let obvious = self.scroll_effect(scroll, target, text);
        if obvious {
            self.learn_type(scroll);
        }
        self.destroy_object(scroll);
        Act::Took
    }

    fn chargeable(&self, id: ObjectId) -> bool {
        self.otyp(id).is_some_and(|k| {
            let d = self.cat.object(k);
            d.class == ObjectClass::Wand || (d.charged && matches!(d.class, ObjectClass::Tool | ObjectClass::Ring))
        })
    }

    fn charging_prompt(&mut self) -> Option<Prompt> {
        let options: Vec<ItemOption> = self
            .w
            .hero
            .inventory
            .iter()
            .copied()
            .filter(|o| self.chargeable(*o))
            .filter_map(|o| Some(ItemOption { id: o, letter: self.obj(o)?.inv_letter?, label: self.doname(o) }))
            .collect();
        if options.is_empty() {
            return None;
        }
        Some(Prompt { text: "What do you want to charge?".into(), kind: PromptKind::Item { options } })
    }

    /// `seffects()`. Returns whether reading identified the scroll.
    fn scroll_effect(&mut self, scroll: ObjectId, target: Option<ObjectId>, text: Option<String>) -> bool {
        let Some(o) = self.obj(scroll).cloned() else { return false };
        let id = self.cat.object(o.kind).id.clone();
        let blessed = o.buc == Buc::Blessed;
        let cursed = o.buc == Buc::Cursed;
        let confused = self.confused();
        match id.as_str() {
            "SCR_IDENTIFY" => {
                self.msg("This is an identify scroll.");
                self.learn_type(scroll);
                if confused {
                    self.msg("You identify this as an identify scroll.");
                    return true;
                }
                // How many to identify; 0 is everything (`seffect_identify()`).
                let mut count = 1;
                if blessed || (!cursed && self.rng().rn2(5) == 0) {
                    count = self.rng().rn2(5) as u32;
                    if count == 1 && blessed && self.luck() > 0 {
                        count += 1;
                    }
                }
                self.request_identify(count);
            }
            "SCR_ENCHANT_WEAPON" => {
                let Some(w) = self.w.hero.equipment.weapon else {
                    self.msg("Your hands twitch.");
                    return false;
                };
                let spe = self.obj(w).map_or(0, |x| x.spe);
                if spe > 5 && !cursed && self.rng().rn2(3) != 0 {
                    let name = self.your_obj(w);
                    self.msg(format!("{} violently glows blue for a while and then evaporates.", capitalize(&name)));
                    self.destroy_object(w);
                    return true;
                }
                let amount = if cursed { -1 } else if blessed { self.rng().rnd((3 - spe / 3).max(1)) } else { 1 };
                let name = self.your_obj(w);
                let color = if amount < 0 { "black" } else { "blue" };
                self.msg(format!("{} glows {color} for {}.", capitalize(&name), if amount > 1 { "a while" } else { "a moment" }));
                if let Some(x) = self.obj_mut(w) {
                    x.spe += amount;
                    if amount > 0 && x.buc == Buc::Cursed {
                        x.buc = Buc::Uncursed;
                    }
                }
            }
            "SCR_ENCHANT_ARMOR" => {
                let worn: Vec<ObjectId> =
                    self.w.hero.equipment.worn().into_iter().filter(|a| self.object_is_class(*a, ObjectClass::Armor)).collect();
                let Some(&a) = self.rng().choose(&worn) else {
                    self.msg("Your skin glows then fades.");
                    return false;
                };
                let spe = self.obj(a).map_or(0, |x| x.spe);
                if spe > 3 && !cursed && self.rng().rn2(spe) != 0 {
                    let name = self.your_obj(a);
                    self.msg(format!("{} violently glows silver for a while, then evaporates.", capitalize(&name)));
                    self.w.hero.equipment.unequip(a);
                    self.destroy_object(a);
                    return true;
                }
                let amount = if cursed { -1 } else if blessed && spe < 3 { self.rng().rnd(3 - spe) } else { 1 };
                let name = self.your_obj(a);
                let color = if amount < 0 { "black" } else { "silver" };
                self.msg(format!("{} glows {color} for {}.", capitalize(&name), if amount > 1 { "a while" } else { "a moment" }));
                if let Some(x) = self.obj_mut(a) {
                    x.spe += amount;
                    if blessed {
                        x.buc = Buc::Blessed;
                    } else if !cursed && x.buc == Buc::Cursed {
                        x.buc = Buc::Uncursed;
                    }
                }
            }
            "SCR_REMOVE_CURSE" => {
                if cursed {
                    self.msg("You feel like you need some help.");
                    return true;
                }
                self.msg("You feel like someone is helping you.");
                self.uncurse_items(blessed);
                if !confused {
                    self.unpunish();
                }
            }
            "SCR_TELEPORTATION" => {
                if confused || cursed {
                    self.level_teleport_hero();
                } else {
                    self.scrolltele(blessed);
                }
            }
            "SCR_GOLD_DETECTION" => {
                if !self.detect_objects(|g, o| g.object_is_class(o, ObjectClass::Coin)) {
                    self.msg("You feel materially poor.");
                    return false;
                }
                self.msg("You feel very greedy, and sense gold!");
            }
            "SCR_FOOD_DETECTION" => {
                if !self.detect_objects(|g, o| g.object_is_class(o, ObjectClass::Food)) {
                    self.msg("Your nose twitches.");
                    return false;
                }
                self.msg("Your nose twitches, and you smell food.");
            }
            "SCR_MAGIC_MAPPING" => {
                if self.lvl().flags.no_magic_map {
                    self.mind_filled_with_crazy_lines();
                    return true;
                }
                self.msg("A map coalesces in your mind!");
                self.map_level();
                self.reveal_hidden(80);
            }
            "SCR_LIGHT" => {
                if cursed {
                    self.msg("Darkness surrounds you.");
                    self.light_area(false);
                } else {
                    self.msg("A lit field surrounds you!");
                    self.light_area(true);
                }
            }
            "SCR_FIRE" => {
                let cval = o.buc.sign();
                let dam = (2 * (self.rng().rn1(3, 3) + 2 * cval) + 1) / 3;
                if confused && self.w.hero.in_water {
                    self.msg("A little water around you vaporizes.");
                    return true;
                }
                if self.w.hero.in_water {
                    self.msg("The water around you vaporizes violently!");
                    let hero = self.w.hero.pos;
                    self.explode(hero, crate::event::Blast::Fire, dam, "tower of flame", crate::explode::ExplSource::Scroll, crate::combat::Killer::Hero);
                    return true;
                }
                if confused {
                    let resists = self.hero_has(Property::FireRes);
                    self.monsters_see_resist(crate::entity::monster::seen::FIRE, resists);
                    if !resists {
                        self.msg("The scroll catches fire and you burn your hands.");
                        self.hurt_hero(1, "a scroll of fire");
                    } else if self.blind() {
                        self.msg("You feel a pleasant warmth in your hands.");
                    } else {
                        self.msg("Oh, look, what a pretty fire in your hands.");
                    }
                    return true;
                }
                if blessed {
                    if !self.w.discoveries.is_known(&self.cat, o.kind) {
                        self.msg("This is a scroll of fire!");
                    }
                    self.msg("Where do you want to center the explosion?");
                    let prompt = crate::command::Prompt { text: "Pick the desired position.".into(), kind: crate::command::PromptKind::Position { start: self.w.hero.pos } };
                    self.ask(prompt, crate::asks::PendingEffect::FireScroll { dam: dam * 5 });
                    return true;
                }
                let hero = self.w.hero.pos;
                self.scroll_fire_at(hero, dam);
            }
            "SCR_EARTH" => self.scroll_of_earth(blessed, cursed),
            "SCR_CREATE_MONSTER" => {
                let n = if confused || cursed { 12 + self.rng().rnd(4) } else { 1 };
                let hero = self.w.hero.pos;
                for _ in 0..n {
                    self.create_monster_near(hero);
                }
            }
            "SCR_GENOCIDE" => {
                let _ = text;
                self.request_genocide(blessed, cursed);
            }
            "SCR_CONFUSE_MONSTER" => {
                if cursed {
                    self.msg("Your hands twitch.");
                    return false;
                }
                self.msg("Your hands begin to glow red.");
                self.w.flags.confuse_touch = true;
            }
            "SCR_SCARE_MONSTER" => {
                if confused || cursed {
                    self.msg("You hear sad wailing close by.");
                    return true;
                }
                if self.scare_visible_monsters() == 0 {
                    self.msg("You hear maniacal laughter in the distance.");
                }
            }
            "SCR_DESTROY_ARMOR" => {
                let order = [self.w.hero.equipment.cloak, self.w.hero.equipment.suit, self.w.hero.equipment.shirt];
                let worn: Vec<ObjectId> = self.w.hero.equipment.worn().into_iter().filter(|a| self.object_is_class(*a, ObjectClass::Armor)).collect();
                let target = order.iter().flatten().copied().next().or_else(|| worn.first().copied());
                let Some(a) = target else {
                    self.msg("Your skin itches.");
                    return false;
                };
                let name = self.your_obj(a);
                self.msg(format!("{} crumbles and turns to dust!", capitalize(&name)));
                self.w.hero.equipment.unequip(a);
                self.destroy_object(a);
            }
            "SCR_AMNESIA" => {
                self.msg("Who was that Maud person anyway?");
                let key = self.here();
                if let Some(l) = self.level_mut(key) {
                    l.memory = crate::geom::Grid::new(Default::default());
                }
                let forget: Vec<_> = self.w.discoveries.known.iter().copied().collect();
                for k in forget {
                    if self.rng().rn2(3) == 0 {
                        self.w.discoveries.known.remove(&k);
                    }
                }
                let n = self.rng().rnd(if blessed { 3 } else { 5 });
                self.drain_skills(n);
                self.update_vision();
                return false;
            }
            "SCR_TAMING" => {
                let around: Vec<MonsterId> = self.w.hero.pos.neighbors().filter_map(|p| self.monster_at(p)).collect();
                let mut changed = 0;
                for m in around {
                    if !cursed && self.tame_monster(m) {
                        changed += 1;
                    } else if cursed {
                        if let Some(mm) = self.mon_mut(m) {
                            mm.peaceful = false;
                            mm.tame = None;
                            changed += 1;
                        }
                    }
                }
                if changed == 0 {
                    self.msg("Nothing interesting seems to happen.");
                    return false;
                }
            }
            "SCR_CHARGING" => {
                if confused {
                    self.msg(if cursed { "You feel discharged." } else { "You feel charged up!" });
                    let h = &mut self.w.hero;
                    h.pw = if cursed { 0 } else { h.pwmax.max(h.pw + 5) };
                    h.pwmax = h.pwmax.max(h.pw);
                    return true;
                }
                self.msg("This is a charging scroll.");
                match target.filter(|t| self.carried(*t) && self.chargeable(*t)) {
                    Some(t) => self.recharge(t, o.buc),
                    None => self.msg("You have a feeling of loss."),
                }
            }
            "SCR_STINKING_CLOUD" => {
                let known = self.w.discoveries.is_known(&self.cat, o.kind);
                if !known {
                    self.msg("You have found a scroll of stinking cloud!");
                }
                let text = format!("Where do you want to center the {}cloud?", if known { "stinking " } else { "" });
                let prompt = crate::command::Prompt { text, kind: crate::command::PromptKind::Position { start: self.w.hero.pos } };
                self.ask(prompt, crate::asks::PendingEffect::StinkingCloud { sign: o.buc.sign() });
            }
            "SCR_PUNISHMENT" => {
                if blessed || confused {
                    self.msg("You feel guilty.");
                } else {
                    self.punish(cursed);
                }
            }
            "SCR_BLANK_PAPER" => {
                self.msg("This scroll seems to be blank.");
            }
            "SCR_MAIL" => {
                self.msg("This seems to be junk mail addressed to the finder of the Eye of Larn.");
            }
            _ => return false,
        }
        true
    }

    /// The end of `seffect_fire()`: the tower of flame at `center`.
    pub(crate) fn scroll_fire_at(&mut self, center: crate::geom::Pos, dam: i32) {
        if center == self.w.hero.pos {
            self.msg("The scroll erupts in a tower of flame!");
        }
        self.explode(center, crate::event::Blast::Fire, dam, "tower of flame", crate::explode::ExplSource::Scroll, crate::combat::Killer::Hero);
    }

    /// `drop_boulder_on_player()` and the boulders around it.
    fn scroll_of_earth(&mut self, blessed: bool, cursed: bool) {
        self.msg("The ceiling rumbles above you!");
        let hero = self.w.hero.pos;
        let k = self.kind_of("BOULDER");
        if !cursed {
            for p in hero.neighbors().collect::<Vec<_>>() {
                if !self.lvl().terrain(p).is_walkable() {
                    continue;
                }
                if let Some(m) = self.monster_at(p) {
                    let d = self.rng().rnd(20);
                    self.damage_monster(m, d, crate::combat::Killer::Hero);
                }
                let b = self.make_object(k, false);
                self.place_here(b, p);
            }
        }
        if !blessed {
            let hard_hat = self.w.hero.equipment.helm.is_some_and(|h| {
                self.obj(h).is_some_and(|o| self.cat.object(o.kind).material.is_metallic())
            });
            let dmg = if hard_hat { 2 } else { self.rng().rnd(20) };
            if hard_hat {
                self.msg("Fortunately, you are wearing a hard hat.");
            } else {
                self.msg("You are hit by a boulder!");
            }
            let b = self.make_object(k, false);
            self.place_here(b, hero);
            self.hurt_hero(dmg, "a scroll of earth");
        }
    }

    /// Genocide one species by name. False if the answer named nothing
    /// that can be genocided, so the prompt should ask again.
    pub(crate) fn genocide_by_name(&mut self, name: String, cursed: bool) -> bool {
        let wanted = name.trim().to_lowercase();
        let singular = wanted.trim_end_matches('s');
        let kind = self.cat.monster_named(&wanted).or_else(|| self.cat.monster_named(singular));
        let Some(kind) = kind else {
            self.msg("Such creatures do not exist in this world.");
            return false;
        };
        let def = self.cat.monster(kind).clone();
        if !def.generated(nethack_content::GenFlag::Genocidable) {
            self.msg(format!("You aren't permitted to genocide such {}.", plural(&def.name)));
            return false;
        }
        if cursed {
            let hero = self.w.hero.pos;
            for _ in 0..self.rng().rn1(3, 4) {
                if let Some(p) = self.free_spot_near(hero) {
                    self.make_monster(kind, p, crate::gen::MakeOpts::default());
                }
            }
            self.msg(format!("Sent in some {}.", plural(&def.name)));
            return true;
        }
        self.genocide(kind);
        self.msg(format!("Wiped out all {}.", plural(&def.name)));
        let own = self.cat.monster_id(&self.cat.roles[self.w.hero.role].monster) == Some(kind)
            || self.cat.monster_id(&self.cat.races[self.w.hero.race].monster) == Some(kind);
        if own {
            self.hero_dies("killed by genocidal confusion", EndKind::Died);
        }
        true
    }

    /// `recharge()` for wands and charged tools and rings.
    pub(crate) fn recharge(&mut self, id: ObjectId, how: Buc) {
        let Some(o) = self.obj(id).cloned() else { return };
        let def = self.cat.object(o.kind).clone();
        let name = self.your_obj(id);
        if how == Buc::Cursed {
            if let Some(x) = self.obj_mut(id) {
                x.spe = x.spe.min(0);
            }
            self.msg(format!("{} vibrates briefly.", capitalize(&name)));
            return;
        }
        if def.class == ObjectClass::Wand {
            if o.recharged as i32 > self.rng().rn2(7) {
                self.msg(format!("{} vibrates violently, and explodes!", capitalize(&name)));
                let d = self.rng().d(o.spe.max(0) + 2, 6);
                self.destroy_object(id);
                self.hurt_hero(d, "exploding wand");
                return;
            }
            let lim = if def.id == "WAN_WISHING" {
                3
            } else if def.zap_style() == Some(nethack_content::ZapStyle::NoDirection) {
                15
            } else {
                8
            };
            let mut n = if lim == 3 { 3 } else { self.rng().rn1(5, lim + 1 - 5) };
            if how != Buc::Blessed {
                n = self.rng().rnd(n);
            }
            if let Some(x) = self.obj_mut(id) {
                x.spe = if x.spe < n { n } else { x.spe + 1 };
                x.recharged = x.recharged.saturating_add(1);
            }
            self.msg(format!("{} glows {}.", capitalize(&name), if how == Buc::Blessed { "blue" } else { "white" }));
        } else {
            let add = if how == Buc::Blessed { self.rng().rn1(5, 10) } else { self.rng().rn1(5, 5) };
            if let Some(x) = self.obj_mut(id) {
                x.spe = (x.spe + add).min(if def.class == ObjectClass::Ring { 7 } else { 50 });
            }
            self.msg(format!("{} glows briefly.", capitalize(&name)));
        }
    }

    /// Start studying a spellbook (`study_book()`).
    fn study(&mut self, book: ObjectId) -> Act {
        let Some(o) = self.obj(book).cloned() else { return Act::Free };
        let def = self.cat.object(o.kind).clone();
        match def.id.as_str() {
            "SPE_BLANK_PAPER" => {
                self.msg("This spellbook is all blank.");
                self.learn_type(book);
                return Act::Took;
            }
            "SPE_NOVEL" => {
                self.msg("You read a few pages of a novel.  It's quite entertaining.");
                self.learn_type(book);
                return Act::Took;
            }
            "SPE_BOOK_OF_THE_DEAD" => return self.read_book_of_the_dead(book),
            _ => {}
        }
        if self.blind() {
            self.msg("You can't see the words on the page.");
            return Act::Free;
        }
        let level = def.spell_level().max(1);
        let known = self.w.hero.spells.iter().position(|s| s.book == o.kind);
        if let Some(i) = known {
            if self.w.hero.spells[i].retention > KEEN / 10 && !self.confirmed(crate::game::Confirm::RefreshSpell) {
                let name = def.name.clone().unwrap_or_default();
                self.msg(format!("You know \"{name}\" quite well already."));
                self.learn_type(book);
                return Act::Confirm(crate::game::Confirm::RefreshSpell, "Refresh your memory anyway?".into());
            }
        }
        // Too difficult unless blessed (`read_ability`).
        if o.buc != Buc::Blessed {
            let lenses = self.w.hero.equipment.blindfold.is_some_and(|b| self.is_kind(b, "LENSES"));
            let ability = self.w.hero.attr(Attribute::Int) + 4 + self.w.hero.xlevel / 2 - 2 * level + if lenses { 2 } else { 0 };
            let wizard = self.cat.roles[self.w.hero.role].name == "Wizard";
            if o.buc != Buc::Cursed && wizard && ability < 20 && !self.confused() && !self.confirmed(crate::game::Confirm::DifficultBook) {
                let very = if ability < 12 { "very " } else { "" };
                return Act::Confirm(crate::game::Confirm::DifficultBook, format!("This spellbook is {very}difficult to comprehend.  Continue?"));
            }
            let fails = o.buc == Buc::Cursed || self.rng().rnd(20) > ability;
            if fails {
                self.cursed_book(level);
                if self.rng().rn2(3) == 0 {
                    self.msg("The spellbook crumbles to dust!");
                    self.use_up(book);
                }
                return Act::Took;
            }
        }
        let delay = match level {
            1 | 2 => def.delay,
            3 | 4 => (level - 1) * def.delay,
            5 | 6 => level * def.delay,
            _ => 8 * def.delay,
        };
        self.usage_fee(book, false);
        self.msg("You begin to memorize the runes.");
        self.w.occupation = Some(Occupation { kind: OccupationKind::Studying { book }, turns_left: delay.max(1) });
        Act::Took
    }

    /// The last turn of studying (`learn()`).
    pub(crate) fn finish_study(&mut self, book: ObjectId) {
        self.exercise(nethack_content::Attribute::Wis, true);
        let Some(kind) = self.otyp(book) else { return };
        let name = self.cat.object(kind).name.clone().unwrap_or_default();
        let studied = self.obj(book).map_or(0, |o| o.studied);
        let known = self.w.hero.spells.iter().position(|s| s.book == kind);
        // A re-read book lasts one reading longer than a new one: a
        // polymorphed book arrives partly used.
        let worn_out = match known {
            Some(_) => studied > crate::entity::object::MAX_SPELL_STUDY,
            None => studied >= crate::entity::object::MAX_SPELL_STUDY,
        };
        if worn_out {
            self.msg(if known.is_some() { "This spellbook is too faint to be read any more." } else { "This spellbook is too faint to read even once." });
            let blank = self.kind_of("SPE_BLANK_PAPER");
            let left = if studied > 0 { self.rng().rn2(studied) } else { 0 };
            if let Some(o) = self.obj_mut(book) {
                o.kind = blank;
                o.studied = left;
            }
            return;
        }
        match known {
            Some(i) => {
                let restored = self.w.hero.spells[i].retention <= 0;
                self.w.hero.spells[i].retention = KEEN;
                self.msg(format!("Your knowledge of {name} is {}.", if restored { "restored" } else { "keener" }));
                self.exercise(nethack_content::Attribute::Wis, true);
            }
            None => {
                self.w.hero.spells.push(KnownSpell { book: kind, retention: KEEN });
                self.msg(format!("You learn \"{name}\"."));
            }
        }
        if let Some(o) = self.obj_mut(book) {
            o.studied += 1;
        }
        self.learn_type(book);
    }

    /// `flip_through_book()`: applying a spellbook shows how faded it is.
    pub(crate) fn flip_through_book(&mut self, book: ObjectId) -> crate::game::Act {
        if self.w.hero.in_water {
            self.msg("You don't want to get the pages even more soggy, do you?");
            return crate::game::Act::Free;
        }
        self.msg(format!("You flip through the pages of {}.", self.the_obj(book)));
        let kind = self.kind_id(book);
        let halluc = self.hero_has(Property::Halluc);
        if kind == "SPE_BOOK_OF_THE_DEAD" {
            if !self.hero_has(Property::Deaf) {
                self.msg(format!("You hear the pages make an unpleasant {} sound.", if halluc { "chuckling" } else { "rustling" }));
            } else if !self.blind() {
                self.msg("You see the pages glow faintly red.");
            } else {
                self.msg("You feel the pages tremble.");
            }
        } else if self.blind() {
            self.msg(format!("The pages feel {}.", if halluc { "freshly picked" } else { "rough and dry" }));
        } else if kind == "SPE_BLANK_PAPER" {
            self.msg(format!("This spellbook {}.", if halluc { "doesn't have much of a plot" } else { "has nothing written in it" }));
            self.learn_type(book);
        } else if halluc {
            self.msg("You enjoy the animated initials.");
        } else if kind == "SPE_NOVEL" {
            self.msg("This looks like it might be interesting to read.");
        } else {
            const FADENESS: [&str; 4] = ["fresh", "slightly faded", "very faded", "extremely faded"];
            let studied = self.obj(book).map_or(0, |o| o.studied).clamp(0, crate::entity::object::MAX_SPELL_STUDY) as usize;
            let magic = if self.otyp(book).is_some_and(|k| self.cat.object(k).magic) { " magical" } else { "" };
            self.msg(format!("The{magic} ink in this spellbook is {}.", FADENESS[studied]));
        }
        crate::game::Act::Took
    }

    /// `cursed_book()`: what a failed study does.
    fn cursed_book(&mut self, level: i32) {
        match self.rng().rn2(level.max(1)) {
            0 => {
                self.msg("You feel a wrenching sensation.");
                self.teleport_hero();
            }
            1 => {
                self.msg("You feel threatened by aggressive behavior.");
                self.w.hero.props.add_timeout(Property::AggravateMonster, 100);
            }
            2 => {
                self.msg("You can't see!");
                let t = self.rng().rn1(100, 250);
                self.w.hero.props.add_timeout(Property::Blinded, t);
            }
            3 => {
                let gold = self.hero_gold();
                if gold > 0 {
                    let lost = self.rng().rnd(100) as i64 * 2;
                    self.take_hero_gold(gold.min(lost));
                    self.msg("Your purse feels lighter.");
                } else {
                    self.msg("You feel a strange sense of loss.");
                }
            }
            4 => {
                self.msg("These runes were just too much to comprehend.");
                let t = self.rng().rn1(7, 16);
                self.w.hero.props.add_timeout(Property::Confusion, t);
            }
            5 => {
                self.msg("The book was coated with contact poison!");
                if !self.hero_has(Property::PoisonRes) {
                    let a = self.w.hero.attr_mut(Attribute::Str);
                    *a = (*a - 2).max(3);
                    let d = self.rng().rnd(10);
                    self.hurt_hero(d, "contact-poisoned spellbook");
                }
            }
            _ => {
                self.msg("As you read the book, it radiates explosive energy in your face!");
                let d = 2 * self.rng().rnd(10) + 5;
                self.hurt_hero(d, "exploding rune");
            }
        }
    }
}
