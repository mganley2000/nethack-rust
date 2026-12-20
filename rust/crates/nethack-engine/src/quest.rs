//! The quest (`src/quest.c`, `src/questpgr.c`): the leader decides whether
//! the hero is ready, the quest texts of `dat/quest.lua`, and the artifact.

use crate::action::Arrival;
use crate::game::Game;
use crate::hero::{Gender, QuestStatus};
use crate::ids::MonsterId;
use crate::naming::{an, capitalize, plural};
use crate::world::LevelKey;

/// `MIN_QUEST_LEVEL` and `MIN_QUEST_ALIGN`.
pub(crate) const MIN_QUEST_LEVEL: i32 = 14;
const MIN_QUEST_ALIGN: i32 = 20;
/// Impure visits before the leader expels the hero for good.
const MAX_QUEST_TRIES: u8 = 7;

impl Game {
    fn quest_dungeon(&self) -> Option<u8> {
        self.w.dungeon.dungeon_named("The Quest")
    }

    /// The quest's home level, where the leader waits.
    pub(crate) fn quest_home(&self) -> Option<LevelKey> {
        let d = self.quest_dungeon()?;
        Some(LevelKey::new(d, self.w.dungeon.info(d)?.entry))
    }

    fn monster_name_of(&self, id: &str) -> String {
        self.cat.monster_id(id).map_or_else(|| id.to_lowercase(), |k| self.cat.monster(k).name.clone())
    }

    fn quest_artifact_name(&self) -> String {
        let role = &self.cat.roles[self.w.hero.role];
        self.cat.artifact_id(&role.quest_artifact).map_or("the artifact".into(), |a| self.cat.artifact(a).name.clone())
    }

    pub(crate) fn carrying_quest_artifact(&self) -> bool {
        let role = &self.cat.roles[self.w.hero.role];
        let Some(art) = self.cat.artifact_id(&role.quest_artifact) else { return false };
        self.w.hero.inventory.iter().any(|o| self.obj(*o).is_some_and(|x| x.artifact == Some(art)))
    }

    /// The `%x` codes of `questpgr.c`.
    fn quest_code(&self, c: char) -> Option<String> {
        let role = &self.cat.roles[self.w.hero.role];
        let female = self.w.hero.gender == Gender::Female;
        let rank_at = |lvl: i32| {
            let idx = if lvl < 3 { 0 } else { ((lvl - 2) / 4 + 1).min(8) as usize };
            let r = &role.ranks[idx.min(role.ranks.len().saturating_sub(1))];
            if female { r.female.clone().unwrap_or(r.male.clone()) } else { r.male.clone() }
        };
        let align_name = |a: i32| match a {
            1 => "lawful",
            -1 => "chaotic",
            _ => "neutral",
        };
        Some(match c {
            'p' => self.w.hero.name.clone(),
            'c' => if female { role.female_name.clone().unwrap_or(role.name.clone()) } else { role.name.clone() },
            'r' => rank_at(self.w.hero.xlevel),
            'R' => rank_at(MIN_QUEST_LEVEL),
            's' => if female { "sister".into() } else { "brother".into() },
            'S' => if female { "daughter".into() } else { "son".into() },
            'l' => self.monster_name_of(&role.quest_leader),
            'i' => role.intermediate.clone(),
            'o' => self.quest_artifact_name(),
            'O' => self.quest_artifact_name().trim_start_matches("The ").to_string(),
            'n' => self.monster_name_of(&role.quest_nemesis),
            'g' => self.monster_name_of(&role.quest_guardian),
            'G' | 'd' => self.god_name(self.w.hero.alignment),
            'H' => role.homebase.clone(),
            'a' | 'A' => capitalize(align_name(self.w.hero.alignment.value())),
            'D' => self.god_name(crate::hero::Alignment::Lawful),
            'C' => "chaotic".into(),
            'N' => "neutral".into(),
            'L' => "lawful".into(),
            'x' => if self.blind() { "sense".into() } else { "see".into() },
            'Z' => "The Dungeons of Doom".into(),
            '%' => "%".into(),
            _ => return None,
        })
    }

    /// Expand `%` codes and their suffixes (`convert_line()`).
    fn quest_substitute(&self, text: &str) -> String {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::new();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] != '%' || i + 1 >= chars.len() {
                out.push(chars[i]);
                i += 1;
                continue;
            }
            let Some(mut word) = self.quest_code(chars[i + 1]) else {
                out.push(chars[i]);
                i += 1;
                continue;
            };
            i += 2;
            if let Some(&suffix) = chars.get(i) {
                let applied = match suffix {
                    'A' => Some(capitalize(&an(&word))),
                    'C' => Some(capitalize(&word)),
                    'p' => Some(plural(&word)),
                    'P' => Some(capitalize(&plural(&word))),
                    's' => Some(if word.ends_with('s') { format!("{word}'") } else { format!("{word}'s") }),
                    'S' => Some(capitalize(&if word.ends_with('s') { format!("{word}'") } else { format!("{word}'s") })),
                    't' => Some(word.strip_prefix("the ").unwrap_or(&word).to_string()),
                    'h' => Some("he".into()),
                    'H' => Some("He".into()),
                    'i' => Some("him".into()),
                    'I' => Some("Him".into()),
                    'j' => Some("his".into()),
                    'J' => Some("His".into()),
                    _ => None,
                };
                if let Some(w) = applied {
                    word = w;
                    i += 1;
                }
            }
            out.push_str(&word);
        }
        out
    }

    /// Show a quest message by id. False if `quest.lua` has none.
    pub(crate) fn quest_message(&mut self, id: &str) -> bool {
        let Some(dat) = self.data_dir() else { return false };
        let code = self.cat.roles[self.w.hero.role].filecode.clone();
        let Some(text) = crate::lua::quest_text(&dat, &code, id) else { return false };
        let text = self.quest_substitute(&text);
        // Paragraphs become messages; lines within one are rejoined.
        for para in text.split("\n\n") {
            let line = para.split_whitespace().collect::<Vec<_>>().join(" ");
            if !line.is_empty() {
                self.msg(line);
            }
        }
        true
    }

    /// `com_pager()` on a list of alternatives: one of them, at random.
    /// False if `quest.lua` has no such list.
    pub(crate) fn quest_random_line(&mut self, id: &str) -> bool {
        let Some(dat) = self.data_dir() else { return false };
        let code = self.cat.roles[self.w.hero.role].filecode.clone();
        let Some(lines) = crate::lua::quest_lines(&dat, &code, id) else { return false };
        let i = if lines.len() < 2 { 0 } else { self.rng().rn2(lines.len() as i32) as usize };
        let line = self.quest_substitute(&lines[i]);
        self.msg(line);
        true
    }

    fn quest_say(&mut self, id: &str, fallback: String) {
        if !self.quest_message(id) {
            self.msg(fallback);
        }
    }

    /// Sent back to the Dungeons of Doom by the leader (`expulsion()`).
    fn expel_from_quest(&mut self, permanent: bool) {
        if permanent {
            self.w.hero.quest = QuestStatus::Expelled;
        }
        if Some(self.here()) != self.quest_home() {
            return;
        }
        let Some(portal) = self.w.dungeon.branches.iter().find(|b| Some(b.to.dungeon) == self.quest_dungeon()).cloned() else { return };
        let from = self.here();
        self.change_level(portal.from, Arrival::Portal { from });
    }

    /// `chat_with_leader()`.
    pub(crate) fn quest_leader_chat(&mut self, leader: MonsterId) {
        let name = capitalize(&self.mon_nam(leader));
        let hero = self.w.hero.name.clone();
        let artifact = self.quest_artifact_name();
        let nemesis = self.quest_code('n').unwrap_or_default();
        if self.mon(leader).is_some_and(|m| !m.peaceful) {
            self.msg(format!("{name} is in no mood to talk."));
            return;
        }
        match self.w.hero.quest {
            QuestStatus::Completed => self.quest_say("posthanks", format!("{name} says: \"Thou hast done well, {hero}.\"")),
            QuestStatus::Expelled => self.quest_say("leader_last", format!("{name} says: \"Begone!  Thou art not welcome here.\"")),
            QuestStatus::Assigned | QuestStatus::ArtifactHeld if self.carrying_quest_artifact() => {
                self.quest_say("offeredit", format!("{name} says: \"Thou hast recovered {artifact}!  Keep it, {hero}.\""));
                self.w.hero.quest = QuestStatus::Completed;
                if !self.hero_carries("BELL_OF_OPENING") {
                    self.quest_message("quest_complete_no_bell");
                }
                self.gain_experience(5000);
            }
            QuestStatus::Assigned | QuestStatus::ArtifactHeld => {
                self.quest_say("encourage", format!("{name} says: \"Go, {hero}, and recover {artifact} from {nemesis}!\""));
            }
            QuestStatus::NotStarted | QuestStatus::Rejected => {
                if !self.w.flags.quest_met_leader {
                    self.w.flags.quest_met_leader = true;
                    self.quest_message("leader_first");
                } else {
                    self.quest_message("leader_next");
                }
                if self.w.hero.xlevel < MIN_QUEST_LEVEL {
                    self.quest_say(
                        "badlevel",
                        format!("{name} says: \"Thou art not yet ready, {hero}.  Return when thou hast reached experience level {MIN_QUEST_LEVEL}.\""),
                    );
                    self.w.hero.quest = QuestStatus::Rejected;
                    self.expel_from_quest(false);
                } else if self.w.hero.alignment_record < 0 {
                    self.quest_say("badalign", format!("{name} says: \"Thou hast strayed from the path.  Begone!\""));
                    self.expel_from_quest(true);
                } else if self.w.hero.alignment_record < MIN_QUEST_ALIGN {
                    self.quest_say("badalign", format!("{name} says: \"Thou art not yet pure enough, {hero}.  Purify thyself and return.\""));
                    self.w.flags.quest_rejections = self.w.flags.quest_rejections.saturating_add(1);
                    if self.w.flags.quest_rejections >= MAX_QUEST_TRIES {
                        self.quest_message("leader_last");
                        self.expel_from_quest(true);
                    } else {
                        self.w.hero.quest = QuestStatus::Rejected;
                        self.expel_from_quest(false);
                    }
                } else {
                    self.quest_say("assignquest", format!("{name} says: \"{nemesis} has stolen {artifact}.  Go, {hero}, and bring it back!\""));
                    self.w.hero.quest = QuestStatus::Assigned;
                }
            }
        }
    }

    /// The stairs below the quest home stay closed until the quest is given.
    pub(crate) fn quest_blocks_descent(&self) -> bool {
        Some(self.here()) == self.quest_home()
            && !matches!(self.w.hero.quest, QuestStatus::Assigned | QuestStatus::ArtifactHeld | QuestStatus::Completed)
    }

    /// First arrival on a quest level (`onquest()`).
    pub(crate) fn quest_level_arrival(&mut self, special: &str, first: bool) {
        let id = match (special.rsplit_once('-').map(|(_, s)| s), first) {
            (Some("strt"), true) => "firsttime",
            (Some("strt"), false) => "nexttime",
            (Some("loca"), true) => "locate_first",
            (Some("loca"), false) => "locate_next",
            (Some("goal"), true) => "goal_first",
            (Some("goal"), false) => "goal_next",
            _ => return,
        };
        if self.here().dungeon == self.quest_dungeon().unwrap_or(u8::MAX) {
            self.quest_message(id);
        }
    }

    /// Reaching the quest's experience level brings the leader's call.
    pub(crate) fn quest_calls(&mut self) {
        if self.w.hero.xlevel == MIN_QUEST_LEVEL && matches!(self.w.hero.quest, QuestStatus::NotStarted | QuestStatus::Rejected) {
            self.quest_message("quest_portal");
        }
    }

    /// Picking up the quest artifact, or killing the nemesis.
    pub(crate) fn quest_event_artifact(&mut self) {
        if self.carrying_quest_artifact() && self.w.hero.quest == QuestStatus::Assigned {
            self.w.hero.quest = QuestStatus::ArtifactHeld;
            self.quest_message("gotit");
        }
    }

    pub(crate) fn quest_event_nemesis_killed(&mut self) {
        self.quest_message("killed_nemesis");
    }
}
