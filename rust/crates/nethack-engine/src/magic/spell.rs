//! Casting known spells (`spelleffects()` in `src/spell.c`).

use nethack_content::{Attribute, Property, ZapStyle};

use super::zap::{effect_name, Source};
use crate::command::{MenuOption, Prompt, PromptKind};
use crate::game::{Act, Game};
use crate::geom::{Aim, Pos};
use crate::world::Terrain;

impl Game {
    /// `docast()`.
    pub(crate) fn cast(&mut self, spell: Option<usize>, aim: Option<Aim>) -> Act {
        if self.w.hero.spells.is_empty() {
            self.msg("You don't know any spells right now.");
            return Act::Free;
        }
        let Some(i) = spell else {
            let options = (0..self.w.hero.spells.len())
                .map(|i| {
                    let book = self.cat.object(self.w.hero.spells[i].book);
                    let label = format!(
                        "{} (level {}, {}% fail)",
                        book.name.clone().unwrap_or_default(),
                        book.spell_level(),
                        100 - self.spell_success(i)
                    );
                    MenuOption { index: i, object: None, label }
                })
                .collect();
            return Act::Ask(Prompt { text: "Choose which spell to cast".into(), kind: PromptKind::Menu { options, multiple: false } });
        };
        let Some(known) = self.w.hero.spells.get(i).cloned() else { return Act::Free };
        let def = self.cat.object(known.book).clone();
        let level = def.spell_level().max(1);
        if known.retention <= 0 {
            self.msg("Your knowledge of this spell is twisted.");
            self.msg("It invokes nightmarish images in your mind...");
            let duration = (level + 1) * 3;
            let split = self.rng().rn2(duration + 1);
            self.w.hero.props.add_timeout(Property::Confusion, split);
            self.w.hero.props.add_timeout(Property::Stunned, duration - split);
            return Act::Took;
        }
        let energy = level * 5;
        if self.w.hero.pw < energy {
            self.msg("You don't have enough energy to cast that spell.");
            return Act::Free;
        }
        let effect = effect_name(&def.id).to_string();
        let healing = matches!(effect.as_str(), "HEALING" | "EXTRA_HEALING" | "CURE_BLINDNESS" | "CURE_SICKNESS" | "RESTORE_ABILITY" | "REMOVE_CURSE");
        if self.w.hero.nutrition <= 10 && !healing {
            self.msg("You are too hungry to cast!");
            return Act::Free;
        }
        let thrown = matches!(def.id.as_str(), "SPE_FIREBALL" | "SPE_CONE_OF_COLD")
            && def.skill.as_ref().is_some_and(|s| self.w.hero.skills.level(s) >= crate::skills::SKILLED);
        let directional = matches!(def.zap_style(), Some(ZapStyle::Immediate | ZapStyle::Ray)) && !thrown;
        if directional && aim.is_none() {
            return Act::Ask(Prompt { text: "In what direction?".into(), kind: PromptKind::Direction { vertical: true } });
        }
        if self.hero_has_amulet() && self.w.hero.pw >= energy {
            self.msg("You feel the amulet draining your energy away.");
            let drain = self.rng().rnd(2 * energy);
            self.w.hero.pw = (self.w.hero.pw - drain).max(0);
            if self.w.hero.pw < energy {
                self.msg("You don't have enough energy to cast that spell.");
                return Act::Took;
            }
        }
        if self.rng().rnd(100) > self.spell_success(i) {
            self.msg("You fail to cast the spell correctly.");
            self.w.hero.pw -= energy / 2;
            return Act::Took;
        }
        self.w.hero.pw -= energy;
        self.exercise(Attribute::Wis, true);
        self.w.hero.nutrition -= self.casting_hunger(energy);
        if let Some(school) = def.skill.clone() {
            self.use_skill(&school, level);
        }
        if thrown {
            self.throw_spell(def.id == "SPE_CONE_OF_COLD");
        } else if directional {
            self.beam(&effect, aim.unwrap_or(Aim::Myself), Source::Spell);
        } else {
            self.spell_without_direction(&effect);
        }
        Act::Took
    }

    /// `cast_protection()`: less gain the more you have and the better
    /// your natural AC; fades a point every 10 turns (20 at Expert).
    fn cast_protection(&mut self) {
        let mut l = self.w.hero.xlevel;
        let mut loglev = 0;
        while l > 0 {
            loglev += 1;
            l /= 2;
        }
        let prot = self.w.hero.protection;
        let natac = (10 - (self.hero_ac() + prot)) / 10;
        let gain = loglev - prot / (4 - natac.min(3));
        if gain <= 0 {
            self.msg("Your skin feels warm for a moment.");
            return;
        }
        if !self.blind() {
            self.msg(if prot > 0 {
                "The golden haze around you becomes more dense."
            } else {
                "The air around you begins to shimmer with a golden haze."
            });
        }
        let school = self.cat.object_id("SPE_PROTECTION").and_then(|k| self.cat.object(k).skill.clone()).unwrap_or_default();
        let h = &mut self.w.hero;
        h.protection += gain;
        h.spell_prot_interval = if h.skills.level(&school) == crate::skills::EXPERT { 20 } else { 10 };
        if h.spell_prot_time == 0 {
            h.spell_prot_time = h.spell_prot_interval;
        }
    }

    /// `spell_damage_bonus()`: Intelligence and level adjust spell damage.
    pub(crate) fn spell_damage_bonus(&self, dmg: i32) -> i32 {
        let int = self.w.hero.attr(Attribute::Int);
        let lvl = self.w.hero.xlevel;
        if int <= 9 {
            if dmg > 1 {
                if dmg <= 3 { 1 } else { dmg - 3 }
            } else {
                dmg
            }
        } else if int <= 13 || lvl < 5 {
            dmg
        } else if int <= 18 {
            dmg + 1
        } else if int <= 24 || lvl < 14 {
            dmg + 2
        } else {
            dmg + 3
        }
    }

    /// `throwspell()`: a fireball or cone of cold cast at Skilled asks
    /// where to land.
    fn throw_spell(&mut self, cold: bool) {
        if self.w.hero.in_water {
            self.msg("You're joking!  In this weather?");
            return;
        }
        if self.lvl().special.as_deref() == Some("water") {
            self.msg("You had better wait for the sun to come out.");
            return;
        }
        self.msg("Where do you want to cast the spell?");
        let prompt = Prompt { text: "Pick the desired position.".into(), kind: PromptKind::Position { start: self.w.hero.pos } };
        self.ask(prompt, crate::asks::PendingEffect::ThrowSpell { cold });
    }

    /// The rest of `throwspell()` and the explosions of `spelleffects()`:
    /// 2 to 9 blasts at the spot, each but the first nudged a square
    /// around it.
    pub(crate) fn throw_spell_at(&mut self, at: Pos, cold: bool) {
        let hero = self.w.hero.pos;
        let stwall = |t: Terrain| matches!(t, Terrain::Stone | Terrain::Wall(_) | Terrain::DrawbridgeWall);
        if at.dist(hero) > 10 {
            self.msg("The spell dissipates over the distance!");
            return;
        }
        let spotted = self.monster_at(at).is_some_and(|m| self.can_see_monster(m));
        if (at != hero && !self.can_see(at) && !spotted) || stwall(self.lvl().terrain(at)) {
            self.msg("Your mind fails to lock onto that location!");
            return;
        }
        let zap_pos = |g: &Game, p: Pos| p.is_ok() && !matches!(g.lvl().terrain(p), Terrain::Stone | Terrain::Wall(_) | Terrain::Tree | Terrain::SecretDoor | Terrain::SecretCorridor | Terrain::DrawbridgeWall);
        let center = crate::geom::walk_path(hero, at, |p| zap_pos(self, p));
        let (blast, what) = if cold { (crate::event::Blast::Cold, "ball of cold") } else { (crate::event::Blast::Fire, "fireball") };
        let n = self.rng().rnd(8) + 1;
        let mut spot = center;
        for _ in 0..n {
            if spot == self.w.hero.pos {
                self.beam(if cold { "COLD" } else { "FIRE" }, Aim::Myself, Source::Spell);
            } else {
                let dam = self.spell_damage_bonus(self.w.hero.xlevel / 2 + 1);
                self.explode(spot, blast, dam, what, crate::explode::ExplSource::Spell, crate::combat::Killer::Hero);
            }
            if self.is_over() {
                return;
            }
            spot = center.offset(self.rng().rnd(3) - 2, self.rng().rnd(3) - 2);
            if !spot.is_ok() || !self.can_see(spot) || stwall(self.lvl().terrain(spot)) {
                spot = center;
            }
        }
    }

    /// Wizards with a high Intelligence burn less nutrition casting.
    fn casting_hunger(&self, energy: i32) -> i32 {
        let hunger = energy * 2;
        if self.cat.roles[self.w.hero.role].name != "Wizard" {
            return hunger;
        }
        match self.w.hero.attr(Attribute::Int) {
            i if i >= 17 => 0,
            16 => hunger / 4,
            15 => hunger / 2,
            _ => hunger,
        }
    }

    fn spell_without_direction(&mut self, effect: &str) {
        let hero = self.w.hero.pos;
        match effect {
            "LIGHT" | "SECRET_DOOR_DETECTION" | "CREATE_MONSTER" => {
                if !self.no_direction_effect(effect) {
                    self.msg("You feel a strange sense of loss.");
                }
            }
            "CURE_BLINDNESS" => {
                if self.blind() {
                    self.w.hero.props.set_timeout(Property::Blinded, 0);
                    self.msg("You can see again.");
                }
            }
            "CURE_SICKNESS" => {
                let was_sick = self.w.hero.props.timed(Property::Sick) > 0;
                let was_slimed = self.hero_has(Property::Slimed);
                self.w.hero.props.set_timeout(Property::Sick, 0);
                self.w.hero.sick_type = 0;
                if was_sick || !was_slimed {
                    self.msg(format!("You are {} ill.", if was_sick { "no longer" } else { "not" }));
                }
                if was_slimed {
                    self.w.hero.props.set_timeout(Property::Slimed, 0);
                    self.msg("The slime disappears!");
                }
            }
            "RESTORE_ABILITY" => {
                let h = &mut self.w.hero;
                for a in 0..6 {
                    h.attrs[a] = h.attrs[a].max(h.attr_max[a]);
                }
                self.msg("Wow!  This makes you feel great!");
            }
            "DETECT_MONSTERS" => {
                self.msg("You sense the presence of monsters.");
                self.w.hero.props.add_timeout(Property::DetectMonsters, 2);
            }
            "DETECT_FOOD" => {
                let found = self.detect_objects(|g, o| g.object_is_class(o, nethack_content::ObjectClass::Food));
                self.msg(if found { "Your nose twitches, and you smell food." } else { "Your nose twitches." });
            }
            "DETECT_TREASURE" => {
                if !self.detect_objects(|_, _| true) {
                    self.msg("You have a strange feeling for a moment, then it passes.");
                } else {
                    self.msg("You detect the presence of objects.");
                }
            }
            "CLAIRVOYANCE" => {
                self.msg("You have a vision of your surroundings.");
                self.map_around(8);
            }
            "MAGIC_MAPPING" if self.lvl().flags.no_magic_map => self.mind_filled_with_crazy_lines(),
            "MAGIC_MAPPING" => {
                self.msg("A map coalesces in your mind!");
                self.map_level();
            }
            "IDENTIFY" => {
                // As an uncursed scroll: usually one item, sometimes more.
                let count = if self.rng().rn2(5) == 0 { self.rng().rn2(5) as u32 } else { 1 };
                self.request_identify(count);
            }
            "REMOVE_CURSE" => {
                self.msg("You feel like someone is helping you.");
                self.uncurse_items(false);
            }
            "HASTE_SELF" => {
                self.msg("You are suddenly moving much faster.");
                let t = self.rng().rn1(10, 100);
                self.w.hero.props.add_timeout(Property::Fast, t);
            }
            "LEVITATION" => {
                self.msg("You start to float in the air!");
                let t = self.rng().rn1(140, 10);
                self.w.hero.props.add_timeout(Property::Levitation, t);
            }
            "INVISIBILITY" => {
                self.msg("Gee!  All of a sudden, you can't see yourself.");
                let t = self.rng().rn1(15, 31);
                self.w.hero.props.add_timeout(Property::Invis, t);
            }
            "PROTECTION" => self.cast_protection(),
            "CONFUSE_MONSTER" => {
                self.msg("Your hands begin to glow red.");
                self.w.flags.confuse_touch = true;
            }
            "CAUSE_FEAR" => {
                if self.scare_visible_monsters() == 0 {
                    self.msg("You hear maniacal laughter in the distance.");
                }
            }
            "CHARM_MONSTER" => {
                let around: Vec<_> = hero.neighbors().filter_map(|p| self.monster_at(p)).collect();
                let tamed = around.into_iter().filter(|m| self.tame_monster(*m)).count();
                if tamed == 0 {
                    self.msg("Nothing interesting seems to happen.");
                }
            }
            "CREATE_FAMILIAR" => {
                let kind = ["KITTEN", "LITTLE_DOG"][self.rng().rn2(2) as usize];
                let spot = self.free_spot_near(hero);
                if let (Some(k), Some(p)) = (self.cat.monster_id(kind), spot) {
                    if let Some(id) = self.make_monster(k, p, crate::gen::MakeOpts::quiet()) {
                        self.tame_monster(id);
                    }
                }
            }
            "JUMPING" => self.msg("You can't jump very far without practice."),
            "STONE_TO_FLESH" => self.msg("You feel a strange sense of loss."),
            _ => self.msg("You feel a strange sense of loss."),
        }
    }

    /// Clairvoyance: remember the terrain within `radius`.
    pub(crate) fn map_around(&mut self, radius: i32) {
        let hero = self.w.hero.pos;
        let key = self.here();
        let cells: Vec<_> = crate::geom::Pos::all()
            .filter(|p| p.dist(hero) <= radius)
            .map(|p| (p, crate::vision::apparent(self.lvl(), p)))
            .filter(|(_, t)| *t != crate::world::Terrain::Stone)
            .collect();
        if let Some(l) = self.level_mut(key) {
            for (p, t) in cells {
                l.memory[p].terrain = Some(t);
            }
        }
    }
}
