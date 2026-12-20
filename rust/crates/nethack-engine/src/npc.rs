//! Talking to monsters (`src/sound.c`), temple priests (`src/priest.c`),
//! and the Oracle (`src/rumors.c`).

use nethack_content::{MonFlag, MonsterClass, Property};

use crate::entity::MonsterRole;
use crate::game::{Act, Confirm, Game};
use crate::geom::Dir;
use crate::ids::MonsterId;
use crate::naming::capitalize;
use crate::world::RoomKind;

impl Game {
    /// `#chat`.
    pub(crate) fn chat(&mut self, dir: Dir) -> Act {
        if self.w.hero.in_water {
            self.msg("Your speech is unintelligible underwater.");
            return Act::Free;
        }
        let p = self.w.hero.pos.step(dir);
        let Some(m) = self.monster_at(p).filter(|m| self.can_see_monster(*m)) else {
            let statue = self.lvl().objects_at(p).iter().any(|o| self.is_kind(*o, "STATUE"));
            let wall = self.lvl().terrain(p).is_wall() || self.lvl().terrain(p) == crate::world::Terrain::SecretDoor;
            if statue {
                self.msg("The statue seems not to notice you.");
            } else if wall {
                self.msg("It's like talking to a wall.");
            }
            return Act::Free;
        };
        let mon = self.mon(m).cloned().expect("monster");
        if mon.asleep {
            self.msg(format!("{} seems not to notice you.", capitalize(&self.mon_nam(m))));
            return Act::Took;
        }
        let species = self.cat.monster(mon.kind).id.clone();
        match &mon.role {
            MonsterRole::Shopkeeper(_) => self.shopkeeper_chat(m),
            MonsterRole::Priest { .. } => return self.priest_chat(m),
            MonsterRole::QuestLeader => self.quest_leader_chat(m),
            _ if species == "ORACLE" => return self.oracle_chat(m),
            _ => self.monster_noise(m),
        }
        Act::Took
    }

    /// `domonnoise()`, by the species' sound.
    fn monster_noise(&mut self, m: MonsterId) {
        let Some(mon) = self.mon(m).cloned() else { return };
        let name = capitalize(&self.mon_nam(m));
        let mut sound = self.cat.monster(mon.kind).sound.clone();
        let hostile = !mon.peaceful && !mon.is_tame();
        let def = self.cat.monster(mon.kind).clone();
        let races = [MonFlag::Human, MonFlag::Elf, MonFlag::Dwarf, MonFlag::Gnome, MonFlag::Orc];
        let form = self.cat.monster(self.hero_species()).clone();
        let own = self.cat.monster_id(&self.cat.races[self.w.hero.race].monster).map(|k| self.cat.monster(k).clone());
        let same_race = |other: &nethack_content::MonsterDef| races.iter().any(|r| def.has(*r) && other.has(*r));
        if sound == "MS_ORC" && (same_race(&form) || own.as_ref().is_some_and(same_race) || self.hero_has(Property::Halluc)) {
            sound = "MS_HUMANOID".into();
        }
        if sound == "MS_HUMANOID" && !hostile {
            self.peaceful_humanoid_talk(m);
            return;
        }
        match sound.as_str() {
            "MS_BRIBE" if mon.peaceful && !mon.is_tame() => {
                self.demon_talk(m);
                return;
            }
            "MS_BRIBE" | "MS_CUSS" => {
                if !mon.peaceful {
                    self.cuss(m);
                } else if self.is_lminion(m) {
                    self.msg(format!("{name} says: \"It's not too late.\""));
                } else {
                    self.msg(format!("{name} says: \"We're all doomed.\""));
                }
                return;
            }
            "MS_RIDER" => {
                let death = self.cat.monster(mon.kind).id == "DEATH";
                if death {
                    // The roll for a quote from the tribute file, which
                    // isn't shipped, so it always falls through.
                    self.rng().rn2(3);
                }
                if death && self.rng().rn2(10) == 0 {
                    self.msg(format!("{name} is busy reading a copy of Sandman #8."));
                } else {
                    self.msg(format!("{name} says: \"Who do you think you are, War?\""));
                }
                return;
            }
            _ => {}
        }
        let text = match sound.as_str() {
            "MS_BARK" => if hostile { "growls." } else { "barks." },
            "MS_MEW" => if mon.is_tame() { "purrs." } else if hostile { "hisses!" } else { "meows." },
            "MS_GROWL" => "growls!",
            "MS_ROAR" => "roars!",
            "MS_HISS" => "hisses!",
            "MS_BUZZ" => "buzzes!",
            "MS_SQEEK" => "squeaks.",
            "MS_SQAWK" => "squawks.",
            "MS_NEIGH" => "neighs.",
            "MS_WAIL" => "wails mournfully.",
            "MS_GURGLE" => "gurgles.",
            "MS_BURBLE" => "burbles.",
            "MS_SHRIEK" => "shrieks.",
            "MS_LAUGH" => "giggles.",
            "MS_GRUNT" => "grunts.",
            "MS_BONES" => "rattles noisily.",
            "MS_HOWL" => "howls.",
            "MS_MOO" => "moos.",
            "MS_SILENT" => "does not respond.",
            "MS_ORC" => "grunts.",
            "MS_HUMANOID" | "MS_DWARF" | "MS_LEADER" | "MS_GUARDIAN" => "threatens you.",
            "MS_SOLDIER" => {
                const FOE: [&str; 3] = ["Resistance is useless!", "You're dog meat!", "Surrender!"];
                const PAX: [&str; 3] =
                    ["What lousy pay we're getting here!", "The food's not fit for Orcs!", "My feet hurt, I've been on them all day!"];
                let i = self.rng().rn2(3) as usize;
                self.msg(format!("\"{}\"", if mon.peaceful { PAX[i] } else { FOE[i] }));
                return;
            }
            "MS_ARREST" => {
                if mon.peaceful {
                    let sir = if self.hero_gender() == crate::hero::Gender::Female { "Ma'am" } else { "Sir" };
                    self.msg(format!("\"Just the facts, {sir}.\""));
                } else {
                    const ARREST: [&str; 3] = ["Anything you say can be used against you.", "You're under arrest!", "Stop in the name of the Law!"];
                    let i = self.rng().rn2(3) as usize;
                    self.msg(format!("\"{}\"", ARREST[i]));
                }
                return;
            }
            _ => "doesn't seem to notice you.",
        };
        self.msg(format!("{name} {text}"));
    }

    /// `domonnoise()` for a peaceful `MS_HUMANOID`.
    fn peaceful_humanoid_talk(&mut self, m: MonsterId) {
        let Some(mon) = self.mon(m).cloned() else { return };
        let def = self.cat.monster(mon.kind).clone();
        let name = capitalize(&self.mon_nam(m));
        let say = |g: &mut Game, text: &str| g.msg(format!("\"{text}\""));
        if mon.flee > 0 {
            self.msg(format!("{name} wants nothing to do with you."));
        } else if mon.hp < mon.hpmax / 4 {
            self.msg(format!("{name} moans."));
        } else if mon.confused || mon.stunned {
            let t = if self.rng().rn2(3) == 0 { "Huh?" } else if self.rng().rn2(2) != 0 { "What?" } else { "Eh?" };
            say(self, t);
        } else if mon.blinded > 0 {
            say(self, "I can't see!");
        } else if mon.trapped.is_some() {
            if let Some(t) = self.lvl_mut().trap_at_mut(mon.pos) {
                t.seen = true;
            }
            say(self, "I'm trapped!");
        } else if mon.hp < mon.hpmax / 2 {
            self.msg(format!("{name} asks for a potion of healing."));
        } else if mon.is_tame() && mon.minion_align.is_none() && self.w.turn > mon.pet_food_turn {
            say(self, "I'm hungry.");
        } else if def.has(MonFlag::Elf) {
            self.msg(format!("{name} curses orcs."));
        } else if def.has(MonFlag::Dwarf) {
            self.msg(format!("{name} talks about mining."));
        } else if def.has(MonFlag::Magic) {
            self.msg(format!("{name} talks about spellcraft."));
        } else if def.class == nethack_content::MonsterClass::Centaur {
            self.msg(format!("{name} discusses hunting."));
        } else if def.has(MonFlag::Gnome) {
            let plan = if self.hero_has(Property::Halluc) { self.rng().rn2(4) } else { 0 };
            match plan {
                1 => say(self, "Phase one, collect underpants."),
                3 => say(self, "Phase three, profit!"),
                _ => say(self, "Many enter the dungeon, and few return to the sunlit lands."),
            }
        } else {
            match def.id.as_str() {
                "HOBBIT" => {
                    let hurt = mon.hp < mon.hpmax && (mon.hpmax <= 10 || mon.hp <= mon.hpmax - 10);
                    self.msg(format!("{name} {}", if hurt { "complains about unpleasant dungeon conditions." } else { "asks you about the One Ring." }));
                }
                "ARCHEOLOGIST" => self.msg(format!("{name} describes a recent article in \"Spelunker Today\" magazine.")),
                "TOURIST" => say(self, "Aloha."),
                _ => self.msg(format!("{name} discusses dungeon exploration.")),
            }
        }
    }

    // ----- temples -----

    /// `findpriest()`: the priest of `room`, only while they are in it.
    pub(crate) fn temple_priest(&self, room: usize) -> Option<MonsterId> {
        let bounds = self.lvl().rooms.get(room)?;
        self.monsters_here().into_iter().find(|m| {
            self.mon(*m).is_some_and(|x| matches!(x.role, MonsterRole::Priest { room: r, .. } if r == room) && bounds.contains(x.pos))
        })
    }

    fn priest_in_temple(&self, p: MonsterId) -> bool {
        self.mon(p).is_some_and(|m| match m.role {
            MonsterRole::Priest { room, .. } => self.lvl().rooms.get(room).is_some_and(|r| r.contains(m.pos)),
            _ => false,
        })
    }

    fn priest_voice(&self, p: MonsterId) -> String {
        if self.can_see_monster(p) {
            capitalize(&self.mon_nam(p))
        } else {
            "A nearby voice".into()
        }
    }

    /// `pri_move()`: mill around the altar while inside the temple.
    pub(crate) fn priest_turn(&mut self, p: MonsterId) {
        let Some(m) = self.mon(p).cloned() else { return };
        let MonsterRole::Priest { room, .. } = m.role else { return };
        let Some(r) = self.lvl().rooms.get(room).cloned() else { return };
        if !r.contains(m.pos) {
            return;
        }
        let altar = self.lvl().altars.iter().find(|a| r.contains(a.pos)).map(|a| a.pos).unwrap_or(m.pos);
        let mut gx = altar.x + self.rng().rn1(3, -1);
        let mut gy = altar.y + self.rng().rn1(3, -1);
        let hero = self.w.hero.pos;
        let hostile = !m.peaceful;
        if hostile {
            if m.pos.is_adjacent(hero) {
                self.monster_attacks_hero(p);
                return;
            }
            if self.lvl().room_at(hero) == Some(room) && m.blinded == 0 {
                gx = hero.x;
                gy = hero.y;
            }
        }
        let avoid = m.peaceful && !self.hero_has(nethack_content::Property::Invis);
        let goal = crate::geom::Pos::new(gx, gy);
        if m.pos == goal {
            return;
        }
        let step = m.pos.neighbors().filter(|q| {
            r.contains(*q)
                && self.lvl().is_empty_floor(*q)
                && *q != hero
                && self.monster_at(*q).is_none()
                && (!avoid || !q.is_adjacent(hero))
        }).min_by_key(|q| q.dist2(goal));
        if let Some(to) = step.filter(|q| q.dist2(goal) < m.pos.dist2(goal) || hostile) {
            self.move_monster(p, to);
            self.event(crate::event::GameEvent::MonsterMoved { id: p, from: m.pos, to });
        }
    }

    /// `intemple()`.
    pub(crate) fn enter_temple(&mut self, room: usize) {
        let altar = self.lvl().altars.iter().find(|a| self.lvl().rooms[room].contains(a.pos)).cloned();
        let Some(p) = self.temple_priest(room) else {
            match self.rng().rn2(4) {
                0 => self.msg("You have an eerie feeling..."),
                1 => self.msg("You feel like you are being watched."),
                2 => self.msg("A shiver runs down your spine."),
                _ => {}
            }
            return;
        };
        let high = altar.as_ref().is_some_and(|a| a.high);
        let in_sanctum = self.lvl().special.as_deref() == Some("sanctum");
        if high && in_sanctum {
            self.msg(format!("{} intones:", self.priest_voice(p)));
            if self.mon(p).is_some_and(|m| m.peaceful) {
                self.msg("\"Infidel, you have entered Moloch's Sanctum!\"");
                self.msg("\"Be gone!\"");
                if let Some(m) = self.mon_mut(p) {
                    m.peaceful = false;
                }
            } else {
                self.msg("\"You desecrate this place by your presence!\"");
            }
            return;
        }
        if self.mon(p).is_some_and(|m| !m.peaceful) {
            return;
        }
        self.msg(format!("{} intones:", self.priest_voice(p)));
        self.msg("\"Pilgrim, you enter a sacred place!\"");
        if high {
            return;
        }
        if altar.map(|a| a.alignment) == Some(self.w.hero.alignment.value()) && self.w.hero.alignment_record > -4 {
            self.msg("You experience a strange sense of peace.");
        } else {
            self.msg("You have a forbidding feeling...");
        }
    }

    /// `priest_talk()`: donations buy protection.
    fn priest_chat(&mut self, p: MonsterId) -> Act {
        let name = capitalize(&self.mon_nam(p));
        if !self.priest_in_temple(p) || self.mon(p).is_some_and(|m| !m.peaceful) {
            if let Some(m) = self.mon_mut(p) {
                m.peaceful = false;
            }
            const CRANKY: [&str; 3] = [
                "Thou wouldst have words, eh?  I'll give thee a word or two!",
                "Talk?  Here is what I have to say!",
                "Pilgrim, I would speak no longer with thee.",
            ];
            let i = self.rng().rn2(3) as usize;
            self.msg(format!("{name} says: \"{}\"", CRANKY[i]));
            return Act::Took;
        }
        let gold = self.hero_gold();
        if gold <= 0 {
            self.msg(format!("{name} is not interested."));
            return Act::Took;
        }
        let level = self.w.hero.xlevel.max(1) as i64;
        let suggested = level * self.rng().rn1(101, 150) as i64;
        let mut quan = gold / (suggested * 3).max(1);
        if quan < 1 {
            quan = 1;
        }
        self.msg(format!("{name} asks you for a contribution for the temple."));
        self.ask(
            crate::command::Prompt {
                text: format!("How much will you offer (suggested: {} or {})?", suggested * quan, suggested * quan * 2),
                kind: crate::command::PromptKind::Text,
            },
            crate::asks::PendingEffect::PriestDonate { priest: p, suggested, quan },
        );
        Act::Took
    }

    /// `bribe()` plus the rest of `priest_talk()`.
    pub(crate) fn answer_priest_donate(&mut self, p: MonsterId, suggested: i64, quan: i64, answer: Option<String>) {
        if self.mon(p).is_none() {
            return;
        }
        let asked: i64 = answer.as_deref().map(str::trim).and_then(|t| {
            let end = t.char_indices().find(|(i, c)| !(c.is_ascii_digit() || (*i == 0 && *c == '-'))).map_or(t.len(), |(i, _)| i);
            t[..end].parse().ok()
        }).unwrap_or(0);
        let cash = self.hero_gold();
        let offer = if asked <= 0 {
            self.msg("You refuse.");
            0
        } else if asked >= cash {
            self.msg("You give the priest all your gold.");
            cash
        } else {
            asked
        };
        if offer == 0 {
            self.msg("\"Thou shalt regret thine action!\"");
            return;
        }
        self.take_hero_gold(offer);
        let g = self.kind_of("GOLD_PIECE");
        let coins = self.make_object(g, false);
        if let Some(o) = self.obj_mut(coins) {
            o.quantity = offer as i32;
        }
        self.give_monster(coins, p);
        let gold_left = self.hero_gold();
        if offer < suggested * quan {
            self.msg(if gold_left > offer * 2 { "\"Cheapskate.\"" } else { "\"I thank thee for thy contribution.\"" });
        } else if offer < suggested * quan * 2 {
            self.msg("\"Thou art indeed a pious individual.\"");
        } else {
            let b = self.w.hero.blessed_ac;
            if b < 20 && (b < 9 || self.rng().rn2(b) == 0) {
                self.msg("\"Thou hast been rewarded for thy devotion.\"");
                self.w.hero.blessed_ac += 1;
            } else {
                self.msg("\"Selfless generosity is deeply appreciated.\"");
            }
        }
    }

    /// Put a priest in a temple room (`priestini()`).
    pub(crate) fn make_priest(&mut self, room: usize, alignment: i32) {
        let Some(r) = self.lvl().rooms.get(room).cloned() else { return };
        let center = crate::geom::Pos::new((r.lx + r.hx) / 2, (r.ly + r.hy) / 2);
        let existing = self.lvl().altars.iter().find(|a| r.contains(a.pos)).cloned();
        let (altar, high) = match existing {
            Some(a) => (a.pos, a.high),
            None => {
                self.lvl_mut().add_altar(center, alignment);
                (center, false)
            }
        };
        self.lvl_mut().rooms[room].kind = RoomKind::Temple;
        let Some(kind) = self.cat.monster_id(if high { "HIGH_CLERIC" } else { "ALIGNED_CLERIC" }) else { return };
        let start = self.rng().rn2(8) as usize;
        let ring: Vec<crate::geom::Pos> = altar.neighbors().collect();
        let spot = (0..ring.len()).map(|i| ring[(start + i) % ring.len()]).find(|p| r.contains(*p) && self.lvl().is_empty_floor(*p) && self.monster_at(*p).is_none());
        let Some(spot) = spot else { return };
        if high {
            self.w.uniques_made.retain(|u| *u != kind);
        }
        let Some(p) = self.make_monster(kind, spot, crate::gen::MakeOpts { peaceful: Some(true), asleep: Some(false), ..Default::default() }) else { return };
        if let Some(m) = self.mon_mut(p) {
            m.role = MonsterRole::Priest { room, alignment };
        }
        if high && alignment == -128 && self.lvl().special.as_deref() == Some("sanctum") {
            self.mongets(p, "AMULET_OF_YENDOR");
        }
        for _ in 0..self.rng().rn1(3, 2) {
            if let Some(book) = self.make_random_object(Some(nethack_content::ObjectClass::Spbook)) {
                if self.is_kind(book, "SPE_NOVEL") {
                    self.destroy_object(book);
                } else {
                    self.give_monster(book, p);
                }
            }
        }
    }

    // ----- the Oracle -----

    pub(crate) fn data_file_lines(&self, name: &str) -> Vec<String> {
        let Some(dir) = self.data_dir() else { return Vec::new() };
        std::fs::read_to_string(dir.join(name)).map(|s| s.lines().map(str::to_string).collect()).unwrap_or_default()
    }

    pub(crate) fn random_rumor(&mut self) -> String {
        let lines: Vec<String> = self.data_file_lines("rumors.tru").into_iter().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).collect();
        match self.rng().choose(&lines) {
            Some(l) => l.clone(),
            None => "They say that the Oracle knows all.".into(),
        }
    }

    fn random_oracle(&mut self) -> Vec<String> {
        let lines = self.data_file_lines("oracles.txt");
        let mut sections: Vec<Vec<String>> = vec![Vec::new()];
        for l in lines {
            if l.starts_with("-----") {
                sections.push(Vec::new());
            } else if !l.starts_with('#') {
                sections.last_mut().expect("section").push(l);
            }
        }
        // The first section is the file header.
        let sections: Vec<Vec<String>> = sections.into_iter().skip(1).filter(|s| s.iter().any(|l| !l.trim().is_empty())).collect();
        match self.rng().choose(&sections) {
            Some(s) => s.clone(),
            None => vec!["The Oracle's words are lost to the ages.".into()],
        }
    }

    /// `doconsult()`.
    fn oracle_chat(&mut self, oracle: MonsterId) -> Act {
        if self.mon(oracle).is_some_and(|m| !m.peaceful) {
            self.msg("The Oracle is in no mood for consultations.");
            return Act::Took;
        }
        let gold = self.hero_gold();
        if gold <= 0 {
            self.msg("You have no gold.");
            return Act::Free;
        }
        let minor = 50;
        let major = 500 + 50 * self.w.hero.xlevel as i64;
        let wants_major = gold >= major;
        if gold < minor {
            self.msg("You don't even have enough money for that!");
            return Act::Free;
        }
        if !self.confirmed(Confirm::Consult) {
            let text = if wants_major {
                format!("\"Wilt thou desire a major consultation?\" ({major} zorkmids)")
            } else {
                format!("\"Wilt thou settle for a minor consultation?\" ({minor} zorkmids)")
            };
            return Act::Confirm(Confirm::Consult, text);
        }
        if wants_major {
            self.take_hero_gold(major);
            self.msg("The Oracle meditates for a moment and then intones:");
            for line in self.random_oracle() {
                if !line.trim().is_empty() {
                    self.msg(line);
                }
            }
            let gain = major / if self.w.flags.oracle_major { 25 } else { 10 };
            self.w.flags.oracle_major = true;
            self.gain_experience(gain);
        } else {
            self.take_hero_gold(minor);
            let rumor = self.random_rumor();
            self.msg("True to her word, the Oracle says:");
            self.msg(format!("\"{rumor}\""));
            let gain = minor / if self.w.flags.oracle_minor { 25 } else { 10 };
            self.w.flags.oracle_minor = true;
            self.gain_experience(gain);
        }
        Act::Took
    }

    // ----- demons and angels (`src/minion.c`) -----

    /// `is_lminion()`: a minion of a lawful god.
    pub(crate) fn is_lminion(&self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id) else { return false };
        let def = self.cat.monster(m.kind);
        def.has(MonFlag::Minion) && m.minion_align.unwrap_or(def.alignment.signum()) > 0
    }

    /// `Amonnam()`.
    fn a_monnam_cap(&self, id: MonsterId) -> String {
        capitalize(&self.a_monnam(id))
    }

    /// `demon_talk()`: a peaceful demon wants gold for safe passage. True
    /// if it took the demon's move.
    pub(crate) fn demon_talk(&mut self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id).cloned() else { return false };
        let def = self.cat.monster(m.kind).clone();
        let holy = self.w.hero.equipment.weapon.and_then(|w| self.obj(w)).and_then(|o| o.artifact).is_some_and(|a| matches!(self.cat.artifact(a).id.as_str(), "EXCALIBUR" | "DEMONBANE"));
        if holy {
            if self.can_see_monster(id) {
                self.msg(format!("{} looks very angry.", self.a_monnam_cap(id)));
            } else {
                self.msg("You feel tension building.");
            }
            if let Some(mm) = self.mon_mut(id) {
                mm.peaceful = false;
                mm.tame = None;
            }
            return false;
        }
        self.interrupt();
        if def.has(MonFlag::Prince) && m.invisible {
            let unseen = !self.can_see_monster(id);
            if let Some(mm) = self.mon_mut(id) {
                mm.invisible = false;
            }
            if unseen && self.can_see_monster(id) {
                self.msg(format!("{} appears before you.", self.a_monnam_cap(id)));
            }
        }
        let deaf = self.hero_has(Property::Deaf);
        if self.cat.monster(self.hero_species()).class == MonsterClass::Demon {
            if !deaf {
                let kin = if self.w.hero.gender == crate::hero::Gender::Female { "Sister" } else { "Brother" };
                self.msg(format!("{} says, \"Good hunting, {kin}.\"", self.a_monnam_cap(id)));
            } else if self.can_see_monster(id) {
                self.msg(format!("{} seems to say something.", self.a_monnam_cap(id)));
            }
            if !self.teleport_blocked() {
                self.teleport_monster(id);
            }
            return true;
        }
        let cash = self.hero_gold();
        let at_home = self.w.dungeon.info(self.here().dungeon).is_some_and(|d| d.hellish) as i64;
        let coaligned = self.w.hero.alignment.value().signum() == def.alignment.signum();
        let mut demand = cash * (self.rng().rnd(80) as i64 + 20 * at_home) / (100 * (1 + coaligned as i64));
        if demand == 0 || self.w.helpless > 0 {
            if let Some(mm) = self.mon_mut(id) {
                mm.peaceful = false;
            }
            return false;
        }
        if self.mon_has_amulet(id) || deaf {
            demand = cash + self.rng().rn1(1000, 125) as i64;
        }
        if deaf {
            if self.can_see_monster(id) {
                self.msg(format!("{} seems to be demanding something.", self.a_monnam_cap(id)));
            }
            self.msg(format!("{} gets angry...", self.a_monnam_cap(id)));
            if let Some(mm) = self.mon_mut(id) {
                mm.peaceful = false;
            }
            return false;
        }
        let currency = if demand == 1 { "zorkmid" } else { "zorkmids" };
        self.msg(format!("{} demands {demand} {currency} for safe passage.", self.a_monnam_cap(id)));
        let prompt = crate::command::Prompt { text: "How much will you offer?".into(), kind: crate::command::PromptKind::Text };
        self.ask(prompt, crate::asks::PendingEffect::Bribe { demon: id, demand });
        true
    }

    /// `bribe()` and the end of `demon_talk()`: the hero's offer.
    pub(crate) fn answer_bribe(&mut self, id: MonsterId, demand: i64, answer: Option<String>) {
        if self.mon(id).is_none() {
            return;
        }
        let asked: i64 = answer.as_deref().map(str::trim).and_then(|t| {
            let end = t.char_indices().find(|(i, c)| !(c.is_ascii_digit() || (*i == 0 && *c == '-'))).map_or(t.len(), |(i, _)| i);
            t[..end].parse().ok()
        }).unwrap_or(0);
        let cash = self.hero_gold();
        let name = self.mon_nam(id);
        let offer = if asked < 0 {
            self.msg(format!("You try to shortchange {name}, but fumble."));
            0
        } else if asked == 0 {
            self.msg("You refuse.");
            0
        } else if asked >= cash {
            self.msg(format!("You give {name} all your gold."));
            cash
        } else {
            let currency = if asked == 1 { "zorkmid" } else { "zorkmids" };
            self.msg(format!("You give {name} {asked} {currency}."));
            asked
        };
        if offer > 0 {
            let paid = self.take_hero_gold(offer);
            if let Some(k) = self.cat.object_id("GOLD_PIECE") {
                let g = self.make_object(k, false);
                if let Some(o) = self.obj_mut(g) {
                    o.quantity = paid as i32;
                }
                self.give_monster_merged(g, id);
            }
        }
        let who = self.a_monnam_cap(id);
        let cha = self.w.hero.attr(nethack_content::Attribute::Cha);
        if offer >= demand {
            self.msg(format!("{who} vanishes, laughing about cowardly mortals."));
        } else if offer > 0 && (self.rng().rnd(5 * cha) as i64) > demand - offer {
            self.msg(format!("{who} scowls at you menacingly, then vanishes."));
        } else {
            self.msg(format!("{who} gets angry..."));
            if let Some(mm) = self.mon_mut(id) {
                mm.peaceful = false;
            }
            return;
        }
        self.delete_monster(id, false);
    }
}
