//! Questions an effect asks partway through an action: wishes, genocide,
//! polymorph control, identification, and container menus.
//!
//! Effect code calls [`Game::ask`]; the turn then waits on the prompt, and
//! the answer goes to [`Game::resolve_effect`] instead of re-running the
//! command. Time the action took passes once the effect is settled.

use nethack_content::{GenFlag, MonsterClass};
use serde::{Deserialize, Serialize};

use crate::command::{Choice, ItemOption, MenuOption, Prompt, PromptKind};
use crate::game::Game;
use crate::ids::ObjectId;
use crate::naming::plural;

/// Wish and polymorph prompts give up after this many bad answers
/// (`MAXWISHTRY`).
const MAX_TRIES: u8 = 5;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PendingEffect {
    Wish { tries: u8 },
    /// `class`: blessed scroll (a whole class); `reverse`: cursed scroll.
    Genocide { class: bool, reverse: bool, tries: u8 },
    PolymorphControl {
        tries: u8,
        #[serde(default)]
        low_control: bool,
        #[serde(default)]
        force_control: bool,
    },
    /// `Which ring-finger, Right or Left?`
    RingFinger { item: crate::ids::ObjectId },
    /// `To what level do you want to teleport?`
    LevelTeleport { tries: u8 },
    /// `Where do you want to be teleported?`
    TeleportHere,
    /// Items still to identify; 0 means everything.
    Identify { left: u32 },
    BagAction { bag: ObjectId },
    TakeOut { container: ObjectId },
    PutIn { container: ObjectId },
    /// An open tin; `variety` is `None` for spinach.
    EatTin { tin: ObjectId, variety: Option<u8> },
    /// "Do you want to add to the current engraving?"
    EngraveAdd(crate::engrave::EngraveSetup),
    /// What to write.
    EngraveText(crate::engrave::EngraveSetup),
    /// Where to put a stinking cloud; `sign` is the scroll's -1/0/+1.
    StinkingCloud { sign: i32 },
    /// A vault guard asks the hero's name.
    VaultGuard { guard: crate::ids::MonsterId },
    /// Playing an instrument: improvise, which tune, or where to blow.
    Music { instr: ObjectId, step: crate::items::music::MusicStep },
    /// "Attach the candles to the Candelabrum?"
    AttachCandles { candle: ObjectId },
    /// Where a blessed scroll of fire explodes.
    FireScroll { dam: i32 },
    /// Where a fireball or cone of cold cast at Skilled lands
    /// (`throwspell()`).
    ThrowSpell { cold: bool },
    /// "You did N zorkmids worth of damage!  Pay?"
    PayDamage { keeper: crate::ids::MonsterId, cost: i64 },
    /// "Dip it into the fountain?" (or pool).
    DipHere { item: ObjectId },
    /// What to dip `item` into.
    DipInto { item: ObjectId },
    /// "Itemized billing?" for several unpaid shop items.
    ItemizedBilling {
        keeper: crate::ids::MonsterId,
        items: Vec<ObjectId>,
        paid: bool,
    },
    /// "X for N zorkmids.  Pay?" for one billed item.
    PayBillItem {
        keeper: crate::ids::MonsterId,
        items: Vec<ObjectId>,
        index: usize,
        paid: bool,
    },
    /// "How much will you offer?" to a demon demanding `demand`.
    Bribe { demon: crate::ids::MonsterId, demand: i64 },
    /// Temple donation (`priest_talk()` / `bribe()`).
    PriestDonate { priest: crate::ids::MonsterId, suggested: i64, quan: i64 },
    /// What to write on `paper` with the magic marker `pen`.
    Write { pen: ObjectId, paper: ObjectId },
    /// "Continue eating?" when already satiated; `resume` when asked
    /// from a later bite, so the meal goes on once answered.
    ContinueEating {
        food: ObjectId,
        #[serde(default)]
        resume: bool,
    },
}

fn text_prompt(text: &str) -> Prompt {
    Prompt { text: text.into(), kind: PromptKind::Text }
}

impl Game {
    /// Ask `prompt`; the answer settles `effect`.
    pub(crate) fn ask(&mut self, prompt: Prompt, effect: PendingEffect) {
        self.deferred = Some((prompt, effect));
    }

    /// `makewish()`.
    pub(crate) fn request_wish(&mut self) {
        self.ask(text_prompt("For what do you wish?"), PendingEffect::Wish { tries: 0 });
    }

    /// `do_genocide()` from a scroll or throne.
    pub(crate) fn request_genocide(&mut self, class: bool, reverse: bool) {
        let text = if class { "What class of monsters do you wish to genocide?" } else { "What monster do you want to genocide? [type the name]" };
        self.ask(text_prompt(text), PendingEffect::Genocide { class, reverse, tries: 0 });
    }

    fn identify_options(&self) -> Vec<ItemOption> {
        self.w
            .hero
            .inventory
            .iter()
            .copied()
            .filter(|o| !self.fully_identified(*o))
            .filter_map(|o| Some(ItemOption { id: o, letter: self.obj(o)?.inv_letter?, label: self.doname(o) }))
            .collect()
    }

    /// `identify_pack()`: identify `count` items of the hero's choice, or
    /// everything when `count` is 0.
    pub(crate) fn request_identify(&mut self, count: u32) {
        let options = self.identify_options();
        if options.is_empty() {
            self.msg("You have already identified all of your possessions.");
            return;
        }
        if count == 0 || count as usize >= options.len() {
            for o in options {
                self.identify(o.id);
                self.print_inventory_line(o.id);
            }
            return;
        }
        let prompt = Prompt { text: "What would you like to identify first?".into(), kind: PromptKind::Item { options } };
        self.ask(prompt, PendingEffect::Identify { left: count });
    }

    /// The `#loot` / apply menu for a carried container.
    pub(crate) fn request_bag_action(&mut self, bag: ObjectId) {
        let name = self.your_obj(bag);
        let options = vec![
            MenuOption { index: 0, object: None, label: format!("take something out of {name}") },
            MenuOption { index: 1, object: None, label: format!("put something into {name}") },
        ];
        let prompt = Prompt { text: format!("Do what with {name}?"), kind: PromptKind::Menu { options, multiple: false } };
        self.ask(prompt, PendingEffect::BagAction { bag });
    }

    fn items_menu(&mut self, title: String, items: Vec<ObjectId>, effect: PendingEffect) {
        let options = items.iter().enumerate().map(|(index, id)| MenuOption { index, object: Some(*id), label: self.doname(*id) }).collect();
        self.ask(Prompt { text: title, kind: PromptKind::Menu { options, multiple: true } }, effect);
    }

    /// Settle an effect with the player's answer (`None` if cancelled).
    pub(crate) fn resolve_effect(&mut self, effect: PendingEffect, answer: Option<Choice>) {
        let text = match &answer {
            Some(Choice::Text(t)) => Some(t.trim().to_string()),
            _ => None,
        };
        match effect {
            PendingEffect::Wish { tries } => match text {
                None => {}
                Some(t) if t.eq_ignore_ascii_case("nothing") || t.is_empty() => {}
                Some(t) if self.wish_understood(&t) => self.grant_wish(&t),
                Some(_) if tries + 1 < MAX_TRIES => {
                    self.msg("Nothing fitting that description exists in the game.");
                    self.ask(text_prompt("For what do you wish?"), PendingEffect::Wish { tries: tries + 1 });
                }
                Some(_) => {
                    self.msg("That's enough tries!");
                    if let Some(o) = self.make_random_object(None) {
                        let held = self.give_hero(o);
                        self.print_inventory_line(held);
                    }
                }
            },
            PendingEffect::Genocide { class, reverse, tries } => {
                let Some(t) = text.filter(|t| !t.is_empty()) else { return };
                let done = if class { self.genocide_class(&t, reverse) } else { self.genocide_by_name(t, reverse) };
                if !done {
                    if tries + 1 < MAX_TRIES {
                        self.request_genocide_again(class, reverse, tries + 1);
                    } else {
                        self.msg("That's enough tries!");
                    }
                }
            }
            PendingEffect::PolymorphControl { tries, low_control, force_control } => {
                let Some(t) = text else {
                    if force_control {
                        self.msg("Never mind.");
                    } else {
                        self.random_polymorph();
                    }
                    return;
                };
                if t == "*" || t.eq_ignore_ascii_case("random") {
                    self.random_polymorph();
                    if low_control {
                        self.shorten_poly_duration();
                    }
                    return;
                }
                let kind = self.cat.monster_named(&t).or_else(|| self.cat.monster_named(t.trim_end_matches('s')));
                match kind {
                    Some(k) if self.polymorph_ok(k) => {
                        self.polymon(k);
                        if low_control {
                            self.shorten_poly_duration();
                        }
                    }
                    _ if tries + 1 < MAX_TRIES => {
                        self.msg("You cannot polymorph into that.");
                        self.ask(
                            text_prompt("Become what kind of monster? [type the name]"),
                            PendingEffect::PolymorphControl { tries: tries + 1, low_control, force_control },
                        );
                    }
                    _ => {
                        self.msg("That's enough tries!");
                        self.random_polymorph();
                    }
                }
            }
            PendingEffect::LevelTeleport { tries } => match text {
                None => {}
                Some(t) => self.answer_level_teleport(&t, tries),
            },
            PendingEffect::TeleportHere => {
                let dest = match answer {
                    Some(Choice::Pos(p)) => Some(p),
                    _ => None,
                };
                self.answer_teleport_here(dest);
            },
            PendingEffect::RingFinger { item } => {
                let Some(t) = text.filter(|t| !t.is_empty()) else { return };
                let left = matches!(t.chars().next(), Some('l' | 'L'));
                let right = matches!(t.chars().next(), Some('r' | 'R'));
                if !left && !right {
                    self.ask(text_prompt("Which ring-finger, Right or Left?"), PendingEffect::RingFinger { item });
                    return;
                }
                self.finish_put_on_ring(item, left);
            }
            PendingEffect::Identify { left } => {
                let Some(Choice::Item(id)) = answer else { return };
                self.identify(id);
                self.print_inventory_line(id);
                if left > 1 {
                    let options = self.identify_options();
                    if !options.is_empty() {
                        let prompt = Prompt { text: "What would you like to identify next?".into(), kind: PromptKind::Item { options } };
                        self.ask(prompt, PendingEffect::Identify { left: left - 1 });
                    }
                }
            }
            PendingEffect::BagAction { bag } => match answer {
                Some(Choice::Index(0)) => {
                    let contents = self.obj(bag).map(|o| o.contents.clone()).unwrap_or_default();
                    if contents.is_empty() {
                        self.msg(format!("{} is empty.", crate::naming::capitalize(&self.your_obj(bag))));
                    } else {
                        let title = format!("Take out what from {}?", self.your_obj(bag));
                        self.items_menu(title, contents, PendingEffect::TakeOut { container: bag });
                    }
                }
                Some(Choice::Index(1)) => {
                    let worn = self.w.hero.equipment.worn();
                    let items: Vec<ObjectId> = self.w.hero.inventory.iter().copied().filter(|o| *o != bag && !worn.contains(o)).collect();
                    if items.is_empty() {
                        self.msg("You don't have anything to put in.");
                    } else {
                        let title = format!("Put in what into {}?", self.your_obj(bag));
                        self.items_menu(title, items, PendingEffect::PutIn { container: bag });
                    }
                }
                _ => {}
            },
            PendingEffect::TakeOut { container } => {
                let Some(Choice::Items(ids)) = answer else { return };
                let contents = self.obj(container).map(|o| o.contents.clone()).unwrap_or_default();
                for id in ids.into_iter().filter(|i| contents.contains(i)) {
                    let before = self.encumbrance();
                    let held = self.give_hero(id);
                    self.print_inventory_line(held);
                    self.encumbrance_message(before);
                }
            }
            PendingEffect::PutIn { container } => {
                let Some(Choice::Items(ids)) = answer else { return };
                for id in ids {
                    if self.obj(container).is_none() {
                        break;
                    }
                    self.put_into_bag(container, id);
                }
            }
            PendingEffect::EatTin { tin, variety } => self.finish_tin(tin, variety, answer == Some(Choice::Yes)),
            e @ (PendingEffect::EngraveAdd(_) | PendingEffect::EngraveText(_)) => self.resolve_engraving(e, answer),
            PendingEffect::VaultGuard { guard } => self.answer_vault_guard(guard, text),
            PendingEffect::Music { instr, step } => self.resolve_music(instr, step, answer),
            PendingEffect::AttachCandles { candle } => match answer {
                Some(Choice::Yes) => self.attach_candles(candle, true),
                Some(Choice::No) => self.attach_candles(candle, false),
                _ => self.msg("Never mind."),
            },
            PendingEffect::StinkingCloud { sign } => match answer {
                Some(Choice::Pos(p)) if self.can_center_cloud(p) => {
                    self.create_gas_cloud(p, (15 + 10 * sign).max(1) as usize, 8 + 4 * sign, true);
                }
                Some(Choice::Pos(_)) => {
                    if self.hero_has(nethack_content::Property::Halluc) {
                        self.msg("Ugh... someone cut the cheese.");
                    } else {
                        self.msg("The scroll crumbles with a whiff of rotten eggs.");
                    }
                }
                _ => self.msg("Never mind."),
            },
            PendingEffect::FireScroll { dam } => match answer {
                Some(Choice::Pos(p)) if self.can_center_cloud(p) => self.scroll_fire_at(p, dam),
                _ => {
                    let hero = self.w.hero.pos;
                    self.scroll_fire_at(hero, dam);
                }
            },
            PendingEffect::ThrowSpell { cold } => match answer {
                Some(Choice::Pos(p)) => self.throw_spell_at(p, cold),
                _ => {}
            },
            PendingEffect::PayDamage { keeper, cost } => self.answer_damage_bill(keeper, cost, answer != Some(Choice::No)),
            PendingEffect::ItemizedBilling { keeper, items, paid } => self.answer_itemized_billing(keeper, items, paid, answer),
            PendingEffect::PayBillItem { keeper, items, index, paid } => self.answer_pay_bill_item(keeper, items, index, paid, answer),
            PendingEffect::DipHere { item } => match answer {
                Some(Choice::Yes) => self.dip_here(item),
                Some(Choice::No) => self.ask_dip_into(item),
                _ => self.msg("Never mind."),
            },
            PendingEffect::DipInto { item } => match answer {
                Some(Choice::Item(p)) => self.dip_into(item, p),
                _ => self.msg("Never mind."),
            },
            PendingEffect::Bribe { demon, demand } => self.answer_bribe(demon, demand, text),
            PendingEffect::PriestDonate { priest, suggested, quan } => self.answer_priest_donate(priest, suggested, quan, text),
            PendingEffect::Write { pen, paper } => self.finish_writing(pen, paper, text),
            PendingEffect::ContinueEating { food, resume } => {
                if answer == Some(Choice::Yes) {
                    if resume {
                        self.run_until_hero_ready();
                    }
                } else {
                    self.w.occupation = None;
                    if self.obj(food).is_some_and(|o| o.loc == crate::entity::ObjLoc::Limbo) {
                        self.give_hero(food);
                    }
                }
            }
        }
    }

    fn request_genocide_again(&mut self, class: bool, reverse: bool, tries: u8) {
        let text = if class { "What class of monsters do you wish to genocide?" } else { "What monster do you want to genocide? [type the name]" };
        self.ask(text_prompt(text), PendingEffect::Genocide { class, reverse, tries });
    }

    /// Blessed genocide: every genocidable species of one class.
    fn genocide_class(&mut self, answer: &str, reverse: bool) -> bool {
        let class = answer.chars().next().and_then(MonsterClass::from_symbol).or_else(|| {
            self.cat.monster_named(answer).map(|k| self.cat.monster(k).class)
        });
        let Some(class) = class else {
            self.msg("Such creatures do not exist in this world.");
            return false;
        };
        if reverse {
            let hero = self.w.hero.pos;
            for _ in 0..self.rng().rn1(3, 4) {
                if let Some(k) = self.random_kind_of_class(class) {
                    if let Some(p) = self.free_spot_near(hero) {
                        self.make_monster(k, p, crate::gen::MakeOpts::default());
                    }
                }
            }
            self.msg("Sent in some monsters.");
            return true;
        }
        let kinds: Vec<_> = self
            .cat
            .monster_kinds()
            .filter(|k| {
                let d = self.cat.monster(*k);
                d.class == class && d.generated(GenFlag::Genocidable) && !self.w.genocided.contains(k)
            })
            .collect();
        if kinds.is_empty() {
            self.msg("All such monsters are already nonexistent.");
            return true;
        }
        let own = [self.cat.monster_id(&self.cat.roles[self.w.hero.role].monster), self.cat.monster_id(&self.cat.races[self.w.hero.race].monster)];
        for k in kinds {
            let name = plural(&self.cat.monster(k).name);
            self.genocide(k);
            self.msg(format!("Wiped out all {name}."));
            if own.contains(&Some(k)) {
                self.hero_dies("killed by genocidal confusion", crate::command::EndKind::Died);
                return true;
            }
        }
        true
    }
}
