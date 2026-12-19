//! The quest (`src/quest.c`): the leader decides whether the hero is
//! ready, and takes back the quest artifact.

use crate::game::Game;
use crate::hero::QuestStatus;
use crate::ids::MonsterId;
use crate::naming::capitalize;

/// `MIN_QUEST_LEVEL` and `MIN_QUEST_ALIGN`.
const MIN_QUEST_LEVEL: i32 = 14;
const MIN_QUEST_ALIGN: i32 = 20;
/// Rejections before the leader expels the hero for good.
const MAX_REJECTIONS: u8 = 7;

impl Game {
    fn quest_artifact_name(&self) -> String {
        let role = &self.cat.roles[self.w.hero.role];
        self.cat.artifact_id(&role.quest_artifact).map_or("artifact".into(), |a| self.cat.artifact(a).name.clone())
    }

    pub(crate) fn carrying_quest_artifact(&self) -> bool {
        let role = &self.cat.roles[self.w.hero.role];
        let Some(art) = self.cat.artifact_id(&role.quest_artifact) else { return false };
        self.w.hero.inventory.iter().any(|o| self.obj(*o).is_some_and(|x| x.artifact == Some(art)))
    }

    /// `leader_speaks()`.
    pub(crate) fn quest_leader_chat(&mut self, leader: MonsterId) {
        let name = capitalize(&self.mon_nam(leader));
        let hero = self.w.hero.name.clone();
        let artifact = self.quest_artifact_name();
        let nemesis = {
            let role = &self.cat.roles[self.w.hero.role];
            self.cat.monster_id(&role.quest_nemesis).map_or("the nemesis".into(), |k| self.cat.monster(k).name.clone())
        };
        if self.mon(leader).is_some_and(|m| !m.peaceful) {
            self.msg(format!("{name} is in no mood to talk."));
            return;
        }
        match self.w.hero.quest {
            QuestStatus::Completed => self.msg(format!("{name} says: \"Thou hast done well, {hero}.  Go forth with my blessing.\"")),
            QuestStatus::Expelled => self.msg(format!("{name} says: \"Begone!  Thou art not welcome here.\"")),
            QuestStatus::Assigned | QuestStatus::ArtifactHeld if self.carrying_quest_artifact() => {
                self.msg(format!("{name} says: \"Thou hast recovered {artifact}!  Keep it, {hero}; thou wilt need it.\""));
                self.w.hero.quest = QuestStatus::Completed;
                if let Some(k) = self.cat.object_id("BELL_OF_OPENING") {
                    let bell = self.make_object(k, false);
                    let held = self.give_hero(bell);
                    self.msg(format!("{name} hands you {}.", self.doname(held)));
                }
                self.gain_experience(5000);
            }
            QuestStatus::Assigned | QuestStatus::ArtifactHeld => {
                self.msg(format!("{name} says: \"Go, {hero}, and recover {artifact} from {nemesis}!\""));
            }
            QuestStatus::NotStarted | QuestStatus::Rejected => {
                if self.w.hero.xlevel < MIN_QUEST_LEVEL {
                    self.w.flags.quest_rejections = self.w.flags.quest_rejections.saturating_add(1);
                    if self.w.flags.quest_rejections >= MAX_REJECTIONS {
                        self.msg(format!("{name} says: \"Thou hast tried my patience once too often.  Begone!\""));
                        self.w.hero.quest = QuestStatus::Expelled;
                    } else {
                        self.msg(format!(
                            "{name} says: \"Thou art not yet ready, {hero}.  Return when thou hast reached experience level {MIN_QUEST_LEVEL}.\""
                        ));
                        self.w.hero.quest = QuestStatus::Rejected;
                    }
                } else if self.w.hero.alignment_record < MIN_QUEST_ALIGN {
                    if self.w.hero.alignment_record < 0 {
                        self.msg(format!("{name} says: \"Thou hast strayed from the path.  Begone!\""));
                        self.w.hero.quest = QuestStatus::Expelled;
                    } else {
                        self.msg(format!("{name} says: \"Thou art not yet pure enough, {hero}.  Purify thyself and return.\""));
                        self.w.hero.quest = QuestStatus::Rejected;
                    }
                } else {
                    self.msg(format!("{name} says: \"{nemesis} has stolen {artifact}.  Go, {hero}, and bring it back!\""));
                    self.w.hero.quest = QuestStatus::Assigned;
                }
            }
        }
    }
}
