//! Dungeon features the hero can use: fountains and sinks
//! (`src/fountain.c`), thrones (`src/sit.c`), altars and sacrifice
//! (`src/pray.c`), and engravings (`src/engrave.c`).

use nethack_content::{ArtifactFlag, ArtifactKind, Attribute, MonFlag, ObjectClass, Property};

use crate::command::{ItemOption, Prompt, PromptKind};
use crate::entity::Buc;
use crate::event::GameEvent;
use crate::game::{Act, Confirm, Game};
use crate::hero::Alignment;
use crate::ids::ObjectId;
use crate::naming::{an, capitalize};
use crate::world::{Engraving, Terrain};

/// Sacrifice value at which the god's patience is fully restored (`MAXVALUE`).
const MAXVALUE: i32 = 24;

impl Game {
    // ----- fountains and sinks -----

    /// The hero is on a fountain or sink and may drink from it.
    pub(crate) fn drink_here(&mut self) -> Option<Act> {
        let t = self.lvl().terrain(self.w.hero.pos);
        if !matches!(t, Terrain::Fountain | Terrain::Sink) || self.levitating() {
            return None;
        }
        if !self.confirmed(Confirm::DrinkFountain) {
            let what = if t == Terrain::Fountain { "fountain" } else { "sink" };
            return Some(Act::Confirm(Confirm::DrinkFountain, format!("Drink from the {what}?")));
        }
        if t == Terrain::Fountain {
            self.drink_fountain();
        } else {
            self.drink_sink();
        }
        Some(Act::Took)
    }

    /// `drinkfountain()`.
    fn drink_fountain(&mut self) {
        let fate = self.rng().rnd(30);
        let hero = self.w.hero.pos;
        match fate {
            ..=18 => {
                self.msg("The cool draught refreshes you.");
                let n = self.rng().rnd(10);
                self.w.hero.nutrition += n;
            }
            19 => {
                self.msg("You feel self-knowledgeable...");
                let e = self.enlightenment();
                self.msg(e);
            }
            20 => {
                self.msg("The water is foul!  You gag and vomit.");
                let n = self.rng().rn1(20, 11);
                self.w.hero.nutrition -= n;
            }
            21 => {
                self.msg("The water is contaminated!");
                if self.hero_has(Property::PoisonRes) {
                    self.msg("Perhaps it is runoff from the nearby farm.");
                    let d = self.rng().rnd(4);
                    self.hurt_hero(d, "contaminated water");
                } else {
                    let loss = self.rng().rn1(4, 3);
                    let a = self.w.hero.attr_mut(Attribute::Str);
                    *a = (*a - loss).max(3);
                    let d = self.rng().rnd(10);
                    self.hurt_hero(d, "contaminated water");
                }
            }
            22 => {
                self.msg("An endless stream of snakes pours forth!");
                if let Some(k) = self.cat.monster_id("WATER_MOCCASIN") {
                    for _ in 0..self.rng().rn1(5, 2) {
                        if let Some(p) = self.free_spot_near(hero) {
                            self.make_monster(k, p, crate::gen::MakeOpts { peaceful: Some(false), ..Default::default() });
                        }
                    }
                }
            }
            23 => {
                self.msg("You unleash a water demon!");
                if let (Some(k), Some(p)) = (self.cat.monster_id("WATER_DEMON"), self.free_spot_near(hero)) {
                    // dowaterdemon(): a grateful demon grants a wish and leaves.
                    let grateful = self.rng().rnd(100) > 80 + self.difficulty();
                    if grateful {
                        self.msg("Grateful for his release, he grants you a wish!");
                        self.request_wish();
                    } else {
                        self.make_monster(k, p, crate::gen::MakeOpts { peaceful: Some(false), asleep: Some(false), ..Default::default() });
                    }
                }
            }
            24 => {
                self.msg("This water's no good!");
                for o in self.w.hero.inventory.clone() {
                    if self.rng().rn2(5) == 0 {
                        if let Some(x) = self.obj_mut(o) {
                            x.buc = Buc::Cursed;
                        }
                    }
                }
            }
            25 => {
                self.msg("You see an image of someone stalking you.");
                self.msg("But it disappears.");
                self.w.hero.props.intrinsic.insert(Property::SeeInvis);
            }
            26 => {
                self.msg("You feel a strange sense of presence.");
                self.w.hero.props.add_timeout(Property::DetectMonsters, 2);
            }
            27 => {
                self.msg("This water gives you bad breath!");
                self.scare_visible_monsters();
            }
            28 => {
                self.msg("Water gushes forth from the overflowing fountain!");
            }
            _ => self.msg("This tepid water is tasteless."),
        }
        if self.rng().rn2(3) == 0 && self.lvl().terrain(hero) == Terrain::Fountain {
            self.lvl_mut().set_terrain(hero, Terrain::Room);
            self.event(GameEvent::TerrainChanged { pos: hero, terrain: Terrain::Room });
            self.msg("The fountain dries up!");
        }
    }

    /// `drinksink()`.
    fn drink_sink(&mut self) {
        let hero = self.w.hero.pos;
        match self.rng().rn2(20) {
            0 => self.msg("You take a sip of very cold water."),
            1 => self.msg("You take a sip of very warm water."),
            2 => {
                self.msg("You take a sip of scalding hot water.");
                if self.hero_has(Property::FireRes) {
                    self.msg("It seems quite tasty.");
                } else {
                    let d = self.rng().rnd(6);
                    self.hurt_hero(d, "sipping boiling water");
                }
            }
            3 => {
                self.msg("Eek!  There's a sewer rat in the sink!");
                if let (Some(k), Some(p)) = (self.cat.monster_id("SEWER_RAT"), self.free_spot_near(hero)) {
                    self.make_monster(k, p, crate::gen::MakeOpts { peaceful: Some(false), asleep: Some(false), ..Default::default() });
                }
            }
            4 => {
                if let Some(k) = self.random_object_of_class(ObjectClass::Potion) {
                    let p = self.make_object(k, true);
                    let color = self.w.discoveries.description(k).unwrap_or("murky").to_string();
                    self.msg(format!("Some {color} liquid flows from the faucet."));
                    self.potion_effect(p);
                    self.destroy_object(p);
                }
            }
            5 => {
                if let Some(r) = self.make_random_object(Some(ObjectClass::Ring)) {
                    self.msg("You find a ring in the sink!");
                    self.place_here(r, hero);
                }
            }
            6 => self.msg("Flaming water gushes out of the sink!"),
            _ => self.msg("You take a sip of very cold water."),
        }
    }

    // ----- thrones -----

    /// `#sit`.
    pub(crate) fn sit(&mut self) -> Act {
        let here = self.w.hero.pos;
        if self.levitating() {
            self.msg("You tumble in place.");
            return Act::Took;
        }
        if let Some((kind, _)) = self.w.hero.trapped {
            self.msg(format!("You sit down in the {}.", kind.name()));
            return Act::Took;
        }
        match self.lvl().terrain(here) {
            Terrain::Throne => self.sit_on_throne(),
            Terrain::Altar => self.msg("You sit on the altar."),
            Terrain::Fountain => self.msg("You sit on the edge of the fountain."),
            Terrain::Stairs { .. } => self.msg("You sit on the stairs."),
            _ if !self.lvl().objects_at(here).is_empty() => {
                let top = self.lvl().objects_at(here)[0];
                self.msg(format!("You sit on {}.", self.the_obj(top)));
            }
            _ => self.msg("Having fun sitting on the floor?"),
        }
        Act::Took
    }

    fn sit_on_throne(&mut self) {
        if self.rng().rnd(6) <= 4 {
            self.msg("You feel somehow out of place...");
            return;
        }
        match self.rng().rnd(13) {
            1 => {
                let a = self.rng().rn2(6) as usize;
                let loss = self.rng().rn1(4, 3);
                self.w.hero.attrs[a] = (self.w.hero.attrs[a] - loss).max(3);
                let d = self.rng().rnd(10);
                self.hurt_hero(d, "cursed throne");
            }
            2 => {
                let a = self.rng().rn2(6) as usize;
                let max = self.cat.races[self.w.hero.race].attr_max[a];
                self.w.hero.attrs[a] = (self.w.hero.attrs[a] + 1).min(max);
                self.msg("You feel much more capable!");
            }
            3 => {
                self.msg("A massive charge of electricity sweeps through your body!");
                let d = if self.hero_has(Property::ShockRes) { self.rng().rnd(6) } else { self.rng().rnd(30) };
                self.hurt_hero(d, "an electric chair");
            }
            4 => {
                self.msg("You feel much, much better!");
                let max = self.w.hero.hpmax;
                self.heal_hero(max, 0, true, true);
                self.w.hero.props.set_timeout(Property::Halluc, 0);
                self.w.hero.props.set_timeout(Property::Confusion, 0);
                self.w.hero.props.set_timeout(Property::Stunned, 0);
            }
            5 => {
                let gold = self.hero_gold();
                self.take_hero_gold(gold);
                self.msg("You feel a strange sense of loss.");
            }
            6 => {
                if self.luck() + self.rng().rn2(5) < 0 {
                    self.msg("You feel your luck is changing.");
                    self.w.hero.luck += 1;
                } else {
                    self.request_wish();
                }
            }
            7 => {
                self.msg("You hear a voice echo:");
                self.msg("\"Thy audience hath been summoned, Sire!\"");
                let hero = self.w.hero.pos;
                for _ in 0..self.rng().rnd(10) {
                    self.create_monster_near(hero);
                }
            }
            8 => {
                let title = if self.w.hero.gender == crate::hero::Gender::Female { "Dame" } else { "Sire" };
                self.msg("A voice echoes:");
                self.msg(format!("\"By thine Imperious order, {title}...\""));
                self.request_genocide(false, false);
            }
            9 => {
                self.msg("A curse upon thee for sitting upon this most holy throne!");
                if self.luck() > 0 {
                    let t = self.rng().rn1(100, 250);
                    self.w.hero.props.add_timeout(Property::Blinded, t);
                } else {
                    for o in self.w.hero.inventory.clone() {
                        if self.rng().rn2(3) == 0 {
                            if let Some(x) = self.obj_mut(o) {
                                x.buc = Buc::Cursed;
                            }
                        }
                    }
                }
            }
            10 => {
                self.msg("An image forms in your mind.");
                self.map_level();
            }
            11 => {
                if self.luck() < 0 {
                    self.msg("You feel threatened.");
                    self.w.hero.props.add_timeout(Property::AggravateMonster, 100);
                } else {
                    self.msg("You feel a wrenching sensation.");
                    self.teleport_hero();
                }
            }
            12 => {
                self.msg("You are granted an insight.");
                let unknown: Vec<ObjectId> = self.w.hero.inventory.iter().copied().filter(|o| !self.fully_identified(*o)).collect();
                for o in unknown.into_iter().take(self.rng().rn2(5) as usize + 1) {
                    self.identify(o);
                }
            }
            _ => {
                self.msg("Your mind turns into a pretzel!");
                let t = self.rng().rn1(7, 16);
                self.w.hero.props.add_timeout(Property::Confusion, t);
            }
        }
        let here = self.w.hero.pos;
        if self.rng().rn2(3) == 0 && self.lvl().terrain(here) == Terrain::Throne {
            self.lvl_mut().set_terrain(here, Terrain::Room);
            self.event(GameEvent::TerrainChanged { pos: here, terrain: Terrain::Room });
            self.msg("The throne vanishes in a puff of logic.");
        }
    }

    // ----- altars -----

    /// `doaltarobj()`: dropping something on an altar shows its BUC.
    pub(crate) fn drop_on_altar(&mut self, id: ObjectId) {
        if self.blind() {
            return;
        }
        let Some(o) = self.obj(id).cloned() else { return };
        let name = self.doname(id);
        match o.buc {
            Buc::Blessed | Buc::Cursed => {
                let color = if o.buc == Buc::Blessed { "amber" } else { "black" };
                self.msg(format!("There is {} flash as {name} hits the altar.", an(color)));
            }
            Buc::Uncursed => self.msg(format!("{} lands on the altar.", capitalize(&name))),
        }
        if !self.object_is_class(id, ObjectClass::Coin) {
            if let Some(x) = self.obj_mut(id) {
                x.buc_known = true;
            }
        }
    }

    fn altar_here(&self) -> Option<i32> {
        self.lvl().altar_at(self.w.hero.pos).map(|a| a.alignment)
    }

    /// `#offer`.
    pub(crate) fn offer(&mut self, item: Option<ObjectId>) -> Act {
        let Some(altar_align) = self.altar_here() else {
            self.msg("You are not standing on an altar.");
            return Act::Free;
        };
        let Some(id) = item else {
            let here = self.lvl().objects_at(self.w.hero.pos).to_vec();
            let mut options: Vec<ItemOption> = here
                .iter()
                .copied()
                .filter(|o| self.is_kind(*o, "CORPSE"))
                .take(1)
                .map(|o| ItemOption { id: o, letter: ',', label: format!("{} (on the altar)", self.doname(o)) })
                .collect();
            for o in self.w.hero.inventory.clone() {
                if self.is_kind(o, "CORPSE") || self.is_kind(o, "AMULET_OF_YENDOR") {
                    if let Some(letter) = self.obj(o).and_then(|x| x.inv_letter) {
                        options.push(ItemOption { id: o, letter, label: self.doname(o) });
                    }
                }
            }
            if options.is_empty() {
                self.msg("You have nothing to sacrifice.");
                return Act::Free;
            }
            return Act::Ask(Prompt { text: "What do you want to sacrifice?".into(), kind: PromptKind::Item { options } });
        };
        let here = self.lvl().objects_at(self.w.hero.pos).to_vec();
        if !self.carried(id) && !here.contains(&id) {
            return Act::Free;
        }
        if !self.is_kind(id, "CORPSE") {
            self.msg("Nothing happens.");
            return Act::Took;
        }
        self.sacrifice(id, altar_align);
        Act::Took
    }

    /// `dosacrifice()` for corpses.
    fn sacrifice(&mut self, corpse: ObjectId, altar_align: i32) {
        let Some(o) = self.obj(corpse).cloned() else { return };
        let Some(species) = o.corpse_of else { return };
        let def = self.cat.monster(species).clone();
        let fresh = self.w.turn.saturating_sub(o.age) <= 50 || def.id == "ACID_BLOB" || def.id == "LIZARD";
        let value = if fresh { def.difficulty + 1 } else { 0 };
        let my_align = self.w.hero.alignment;
        let god = self.god_name(my_align);
        let race_monster = self.cat.monster_id(&self.cat.races[self.w.hero.race].monster);
        let same_race = race_monster == Some(species) || (self.cat.races[self.w.hero.race].noun == "human" && def.has(MonFlag::Human));
        if same_race && my_align != Alignment::Chaotic {
            self.msg("You'll regret this infamous offense!");
            self.w.hero.alignment_record -= 5;
            self.w.hero.god_anger += 3;
            self.w.hero.luck -= 5;
            self.consume_sacrifice(corpse, false);
            return;
        }
        if value == 0 {
            self.msg("Nothing happens.");
            return;
        }
        let coaligned = altar_align == my_align.value();
        self.consume_sacrifice(corpse, coaligned);
        if !coaligned {
            // Converting a cross-aligned altar.
            let odds = 8 + self.w.hero.xlevel;
            if self.rng().rn2(odds) > 5 {
                self.msg(format!("You feel the power of {god} increase."));
                self.w.hero.luck += 1;
                let pos = self.w.hero.pos;
                if let Some(a) = self.lvl_mut().altars.iter_mut().find(|a| a.pos == pos) {
                    a.alignment = my_align.value();
                }
                self.msg("The altar glows with a soft light.");
            } else {
                self.msg(format!("Unluckily, you feel the power of {god} decrease."));
                self.w.hero.luck -= 1;
            }
            return;
        }
        let chaotic = my_align == Alignment::Chaotic;
        if self.w.hero.god_anger > 0 {
            self.w.hero.god_anger = (self.w.hero.god_anger - value * if chaotic { 2 } else { 3 } / MAXVALUE).max(0);
            if self.w.hero.god_anger == 0 {
                self.msg("You have a feeling of reconciliation.");
            } else {
                self.msg("You have a hopeful feeling.");
            }
        } else if self.w.hero.alignment_record < 0 {
            self.w.hero.alignment_record = (self.w.hero.alignment_record + value).min(0);
            self.msg("You have a feeling of hopefulness.");
        } else if self.w.hero.prayer_timeout > 0 {
            self.w.hero.prayer_timeout = (self.w.hero.prayer_timeout - value * if chaotic { 500 } else { 300 } / MAXVALUE).max(0);
            if self.w.hero.prayer_timeout > 0 {
                self.msg("You have a hopeful feeling.");
            } else {
                self.msg("You have a feeling of reconciliation.");
            }
        } else {
            let gifts = self.w.hero.artifact_gifts as i32;
            let existing = self.w.objects.iter().filter(|(_, o)| o.artifact.is_some()).count() as i32;
            if self.w.hero.xlevel > 2 && self.luck() >= 0 && self.rng().rn2(10 + 2 * gifts * existing.max(1)) == 0 {
                if self.gift_artifact() {
                    return;
                }
            }
            let before = self.w.hero.luck;
            self.w.hero.luck = (self.w.hero.luck + value * 10 / (MAXVALUE * 2)).min(10).max(0);
            if self.w.hero.luck != before {
                self.msg("You glimpse a four-leaf clover at your feet.");
            }
        }
    }

    fn consume_sacrifice(&mut self, corpse: ObjectId, coaligned: bool) {
        let name = self.xname(corpse);
        self.msg(if coaligned {
            format!("The {name} is consumed in a flash of fire!")
        } else {
            format!("The {name} vanishes.")
        });
        self.destroy_object(corpse);
    }

    /// An artifact of the hero's alignment appears (`mk_artifact()` gift).
    fn gift_artifact(&mut self) -> bool {
        let align = self.w.hero.alignment.value();
        let gifts = self.w.hero.artifact_gifts;
        let role = self.cat.roles[self.w.hero.role].name.clone();
        let candidates: Vec<ArtifactKind> = (0..self.cat.artifacts.len())
            .map(|i| ArtifactKind(i as u16))
            .filter(|k| {
                let a = self.cat.artifact(*k);
                let exists = self.w.objects.iter().any(|(_, o)| o.artifact == Some(*k));
                let aligned = a.alignment == Some(align) || (a.alignment.is_none() && gifts > 0);
                let role_ok = a.role.as_deref().is_none_or(|r| r.eq_ignore_ascii_case(&role));
                !exists && aligned && role_ok && !a.has(ArtifactFlag::NoGen)
            })
            .collect();
        let Some(&art) = self.rng().choose(&candidates) else { return false };
        let Some(base) = self.cat.object_id(&self.cat.artifact(art).base) else { return false };
        let o = self.make_object(base, false);
        let weapon = self.weapon_skill(Some(o));
        if let Some(x) = self.obj_mut(o) {
            x.artifact = Some(art);
            x.buc = Buc::Uncursed;
            x.erode_proof = true;
            if weapon.is_some() {
                x.buc = Buc::Blessed;
                x.eroded = 0;
                x.buc_known = true;
                x.spe = x.spe.max(1);
            }
        }
        let pos = self.w.hero.pos;
        self.place_here(o, pos);
        self.msg("An object appears at your feet!");
        self.w.hero.artifact_gifts += 1;
        self.w.hero.prayer_timeout = self.w.rng.rnz(300, self.w.hero.xlevel);
        if let Some(skill) = weapon {
            self.w.hero.skills.unrestrict(&skill);
        }
        self.add_skill_slots(1);
        true
    }

    /// Praying on a co-aligned altar blesses water on it (`water_prayer()`).
    pub(crate) fn bless_water_on_altar(&mut self) {
        let Some(align) = self.altar_here() else { return };
        if align != self.w.hero.alignment.value() {
            return;
        }
        let water: Vec<ObjectId> = self.lvl().objects_at(self.w.hero.pos).iter().copied().filter(|o| self.is_kind(*o, "POT_WATER")).collect();
        if water.is_empty() {
            return;
        }
        for w in &water {
            if let Some(x) = self.obj_mut(*w) {
                x.buc = Buc::Blessed;
                x.buc_known = true;
            }
        }
        self.msg("The potions on the altar glow light blue.");
    }

    // ----- engraving -----

    /// `E`: write in the dust with a fingertip.
    pub(crate) fn engrave(&mut self, text: Option<String>) -> Act {
        if self.levitating() {
            self.msg("You can't reach the floor!");
            return Act::Free;
        }
        let here = self.w.hero.pos;
        if !self.lvl().terrain(here).is_floor() && !self.lvl().terrain(here).is_door() {
            self.msg("You can't write on that.");
            return Act::Free;
        }
        let Some(text) = text else {
            return Act::Ask(Prompt { text: "What do you want to write in the dust here?".into(), kind: PromptKind::Text });
        };
        let text = text.trim().to_string();
        if text.is_empty() {
            self.msg("You write nothing.");
            return Act::Free;
        }
        self.msg("You write in the dust with your fingertip.");
        let lvl = self.lvl_mut();
        lvl.engravings.retain(|e| e.pos != here);
        lvl.engravings.push(Engraving { pos: here, text: text.clone() });
        let turns = (text.len() as i32) / 10;
        if turns > 0 {
            self.make_helpless(turns, "You finish writing in the dust.");
        }
        Act::Took
    }

    /// Elbereth on the hero's square scares most monsters (`onscary()`).
    pub(crate) fn hero_on_elbereth(&self) -> bool {
        self.lvl().engraving_at(self.w.hero.pos).is_some_and(|e| e.text.to_lowercase().contains("elbereth"))
    }

    pub(crate) fn scared_by_elbereth(&self, id: crate::ids::MonsterId) -> bool {
        let Some(m) = self.mon(id) else { return false };
        let def = self.cat.monster(m.kind);
        let immune = def.class == nethack_content::MonsterClass::Human
            || def.id == "MINOTAUR"
            || m.is_shopkeeper()
            || matches!(m.role, crate::entity::MonsterRole::Priest { .. } | crate::entity::MonsterRole::Watchman)
            || def.generated(nethack_content::GenFlag::Unique) && def.has(MonFlag::Pname);
        !immune && self.hero_on_elbereth()
    }

    /// Fighting while standing on a dust engraving smudges it away.
    pub(crate) fn wipe_engraving_here(&mut self) {
        let here = self.w.hero.pos;
        let erased = self.lvl().engraving_at(here).is_some();
        if erased {
            self.lvl_mut().engravings.retain(|e| e.pos != here);
        }
    }

    /// Reading what is written where the hero stands.
    pub(crate) fn read_engraving_here(&mut self) {
        if self.blind() {
            return;
        }
        if let Some(e) = self.lvl().engraving_at(self.w.hero.pos).cloned() {
            self.msg("Something is written here in the dust.");
            self.msg(format!("You read: \"{}\".", e.text));
        }
    }
}
