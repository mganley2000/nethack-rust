//! Talking to monsters (`src/sound.c`), temple priests (`src/priest.c`),
//! and the Oracle (`src/rumors.c`).

use crate::entity::MonsterRole;
use crate::game::{Act, Confirm, Game};
use crate::geom::Dir;
use crate::ids::MonsterId;
use crate::naming::capitalize;
use crate::world::RoomKind;

impl Game {
    /// `#chat`.
    pub(crate) fn chat(&mut self, dir: Dir) -> Act {
        let p = self.w.hero.pos.step(dir);
        let Some(m) = self.monster_at(p).filter(|m| self.can_see_monster(*m)) else {
            self.msg("I see nobody there.");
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
        let sound = self.cat.monster(mon.kind).sound.clone();
        let hostile = !mon.peaceful && !mon.is_tame();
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
            "MS_CUSS" => "curses at you!",
            "MS_SILENT" => "does not respond.",
            "MS_HUMANOID" | "MS_DWARF" | "MS_ORC" | "MS_LEADER" | "MS_GUARDIAN" => {
                if hostile { "threatens you." } else { "talks about spelunking." }
            }
            "MS_SOLDIER" | "MS_ARREST" => {
                self.msg(format!("{name} says: \"Resistance is useless!\""));
                return;
            }
            _ => "doesn't seem to notice you.",
        };
        self.msg(format!("{name} {text}"));
    }

    // ----- temples -----

    pub(crate) fn temple_priest(&self, room: usize) -> Option<MonsterId> {
        self.monsters_here().into_iter().find(|m| self.mon(*m).is_some_and(|x| matches!(x.role, MonsterRole::Priest { room: r, .. } if r == room)))
    }

    /// `intemple()`.
    pub(crate) fn enter_temple(&mut self, room: usize) {
        let altar = self.lvl().altars.iter().find(|a| self.lvl().rooms[room].contains(a.pos)).cloned();
        let Some(p) = self.temple_priest(room) else { return };
        let high = altar.as_ref().is_some_and(|a| a.high);
        let in_sanctum = self.lvl().special.as_deref() == Some("sanctum");
        if high && in_sanctum {
            self.msg(format!("{} intones:", capitalize(&self.mon_nam(p))));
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
        self.msg(format!("{} intones:", capitalize(&self.mon_nam(p))));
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
        if self.mon(p).is_some_and(|m| !m.peaceful) {
            self.msg(format!("{name} says: \"Thou wouldst have words, eh?  I'll give thee a word or two!\""));
            return Act::Took;
        }
        let gold = self.hero_gold();
        if gold <= 0 {
            self.msg(format!("{name} asks you for a contribution for the temple."));
            return Act::Took;
        }
        let level = self.w.hero.xlevel as i64;
        let offer = gold.min(400 * level);
        if !self.confirmed(Confirm::Donate) {
            return Act::Confirm(Confirm::Donate, format!("{name} asks for a contribution.  Donate {offer} gold pieces?"));
        }
        self.take_hero_gold(offer);
        let g = self.kind_of("GOLD_PIECE");
        let coins = self.make_object(g, false);
        if let Some(o) = self.obj_mut(coins) {
            o.quantity = offer as i32;
        }
        self.give_monster(coins, p);
        if offer < 200 * level {
            self.msg(if gold > offer * 2 { "\"Cheapskate.\"" } else { "\"I thank thee for thy contribution.\"" });
        } else if offer < 400 * level {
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
        Act::Took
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
            self.msg("You have no money.");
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
}
