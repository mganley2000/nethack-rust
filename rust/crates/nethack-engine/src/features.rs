//! Dungeon features the hero can use: fountains and sinks
//! (`src/fountain.c`), thrones (`src/sit.c`), and altars and sacrifice
//! (`src/pray.c`).

use nethack_content::{ArtifactFlag, ArtifactKind, Attribute, MonFlag, ObjectClass, Property};

use crate::command::{ItemOption, Prompt, PromptKind};
use crate::entity::Buc;
use crate::event::GameEvent;
use crate::game::{Act, Confirm, Game};
use crate::hero::Alignment;
use crate::ids::ObjectId;
use crate::naming::{an, capitalize};
use crate::world::Terrain;

/// Sacrifice value at which the god's patience is fully restored (`MAXVALUE`).
const MAXVALUE: i32 = 24;

impl Game {
    // ----- fountains and sinks -----

    /// The hero is on a fountain or sink and may drink from it.
    pub(crate) fn drink_here(&mut self) -> Option<Act> {
        let t = self.lvl().terrain(self.w.hero.pos);
        if self.w.hero.in_water && !matches!(t, Terrain::Fountain | Terrain::Sink) {
            if !self.confirmed(Confirm::DrinkFountain) {
                return Some(Act::Confirm(Confirm::DrinkFountain, "Drink the water around you?".into()));
            }
            self.msg("Do you know what lives in this water?");
            return Some(Act::Took);
        }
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
        if let Some((escape, depth)) = self.w.hero.stuck_in_lava {
            self.msg("You sit in the molten lava!");
            let more = self.rng().rnd(4);
            self.w.hero.stuck_in_lava = Some((escape + more, depth));
            let dice = if self.hero_has(Property::FireRes) { 1 } else { 10 };
            let d = self.rng().d(dice, 10);
            self.hurt_hero(d, "sitting in lava");
            return Act::Took;
        }
        if self.w.hero.in_water {
            self.msg("You sit down on the muddy bottom.");
            return Act::Took;
        }
        if let Some(&top) = self.lvl().objects_at(here).first() {
            let kind = self.kind_id(top);
            if kind == "TOWEL" {
                self.msg("It's probably not a good time for a picnic...");
            } else {
                self.msg(format!("You sit on {}.", self.the_obj(top)));
                let squishy = self.obj(top).and_then(|o| o.corpse_of).is_some_and(|s| self.cat.monster(s).has(MonFlag::Amorphous));
                let def = self.otyp(top).map(|k| self.cat.object(k).clone());
                if kind == "CORPSE" && squishy {
                    self.msg("It's squishy...");
                } else if kind == "CREAM_PIE" {
                    if !self.hero_has(Property::Deaf) {
                        self.msg("Squelch!");
                    }
                    self.destroy_object(top);
                } else if !(matches!(kind.as_str(), "LARGE_BOX" | "CHEST" | "ICE_BOX")
                    || def.is_some_and(|d| d.material == nethack_content::Material::Cloth))
                {
                    self.msg("It's not very comfortable...");
                }
            }
            return Act::Took;
        }
        if let Some(t) = self.lvl().trap_at(here).map(|t| t.kind) {
            self.msg(if self.flying() { "You land." } else { "You sit down." });
            self.hero_trap(here);
            let _ = t;
            return Act::Took;
        }
        match self.lvl().terrain(here) {
            Terrain::Pool | Terrain::Moat | Terrain::Water => self.msg("You sit in the water."),
            Terrain::Sink => {
                self.msg("You sit on the sink.");
                self.msg("Your rump gets wet.");
            }
            Terrain::Altar => {
                self.msg("You sit on the altar.");
                self.altar_wrath(here);
            }
            Terrain::Grave => self.msg("You sit on the grave."),
            Terrain::Stairs { .. } => self.msg("You sit on the stairs."),
            Terrain::Ladder { .. } => self.msg("You sit on the ladder."),
            Terrain::Lava => {
                self.msg("You sit on the lava.");
                self.msg("The lava burns you!");
                let n = if self.hero_has(Property::FireRes) { 2 } else { 10 };
                let d = self.rng().d(n, 10);
                self.hurt_hero(d, "sitting on lava");
            }
            Terrain::Ice => {
                self.msg("You sit on the ice.");
                if !self.hero_has(Property::ColdRes) {
                    self.msg("The ice feels cold.");
                }
            }
            Terrain::Drawbridge => self.msg("You sit on the drawbridge."),
            Terrain::Throne => {
                self.msg("You sit on the opulent throne.");
                self.sit_on_throne();
            }
            _ => {
                let surface = self.surface(here);
                self.msg(format!("Having fun sitting on the {surface}?"));
            }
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

    /// `altar_wrath()`: sitting on or kicking an altar.
    pub(crate) fn altar_wrath(&mut self, p: crate::geom::Pos) {
        let Some(align) = self.lvl().altar_at(p).map(|a| a.alignment) else { return };
        let god = self.altar_god(align);
        let record = self.w.hero.alignment_record;
        if self.w.hero.alignment.value() == align && record > -self.rng().rn2(4) {
            const VOICES: [&str; 4] = ["booms out", "thunders", "rings out", "booms"];
            let voice = VOICES[self.rng().rn2(4) as usize];
            self.msg(format!("The voice of {god} {voice}: \"How darest thou desecrate my altar!\""));
            let wis = self.w.hero.attr_mut(Attribute::Wis);
            *wis = (*wis - 1).max(3);
            self.w.hero.alignment_record -= 1;
        } else {
            let deaf = self.hero_has(Property::Deaf);
            self.msg(format!(
                "{} {god}{}:",
                if deaf { "Despite your deafness, you seem to hear" } else { "A voice (could it be" },
                if deaf { " say" } else { "?) whispers" }
            ));
            self.msg("\"Thou shalt pay, infidel!\"");
            let luck = self.w.hero.luck;
            if luck > -5 && self.rng().rn2(luck + 6) != 0 {
                let loss = if self.rng().rn2(20) != 0 { 1 } else { 2 };
                self.w.hero.luck = (luck - loss).max(-10);
            }
        }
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
                if self.is_kind(o, "CORPSE") || self.is_kind(o, "AMULET_OF_YENDOR") || self.is_kind(o, "FAKE_AMULET_OF_YENDOR") {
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
        if self.is_kind(id, "AMULET_OF_YENDOR") || self.is_kind(id, "FAKE_AMULET_OF_YENDOR") {
            return self.offer_amulet(id);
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
        self.exercise(Attribute::Wis, true);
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
}
