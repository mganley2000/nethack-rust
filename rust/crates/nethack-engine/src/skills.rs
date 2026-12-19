//! Weapon and spell skills and `#enhance` (`src/weapon.c`).

use std::collections::BTreeMap;

use nethack_content::ObjectClass;
use serde::{Deserialize, Serialize};

use crate::command::{MenuOption, Prompt, PromptKind};
use crate::game::{Act, Game};
use crate::ids::ObjectId;

pub const RESTRICTED: u8 = 0;
pub const UNSKILLED: u8 = 1;
pub const BASIC: u8 = 2;
pub const SKILLED: u8 = 3;
pub const EXPERT: u8 = 4;

/// `P_SKILL_LIMIT`.
const SKILL_LIMIT: usize = 60;

pub const BARE_HANDED: &str = "P_BARE_HANDED_COMBAT";
pub const TWO_WEAPON: &str = "P_TWO_WEAPON_COMBAT";
pub const RIDING: &str = "P_RIDING";

/// Every skill in `P_*` order with its `P_NAME()`.
pub const SKILLS: &[(&str, &str)] = &[
    ("P_DAGGER", "dagger"),
    ("P_KNIFE", "knife"),
    ("P_AXE", "axe"),
    ("P_PICK_AXE", "pick-axe"),
    ("P_SHORT_SWORD", "short sword"),
    ("P_BROAD_SWORD", "broadsword"),
    ("P_LONG_SWORD", "long sword"),
    ("P_TWO_HANDED_SWORD", "two-handed sword"),
    ("P_SABER", "saber"),
    ("P_CLUB", "club"),
    ("P_MACE", "mace"),
    ("P_MORNING_STAR", "morning star"),
    ("P_FLAIL", "flail"),
    ("P_HAMMER", "hammer"),
    ("P_QUARTERSTAFF", "quarterstaff"),
    ("P_POLEARMS", "polearms"),
    ("P_SPEAR", "spear"),
    ("P_TRIDENT", "trident"),
    ("P_LANCE", "lance"),
    ("P_BOW", "bow"),
    ("P_SLING", "sling"),
    ("P_CROSSBOW", "crossbow"),
    ("P_DART", "dart"),
    ("P_SHURIKEN", "shuriken"),
    ("P_BOOMERANG", "boomerang"),
    ("P_WHIP", "whip"),
    ("P_UNICORN_HORN", "unicorn horn"),
    ("P_ATTACK_SPELL", "attack spells"),
    ("P_HEALING_SPELL", "healing spells"),
    ("P_DIVINATION_SPELL", "divination spells"),
    ("P_ENCHANTMENT_SPELL", "enchantment spells"),
    ("P_CLERIC_SPELL", "clerical spells"),
    ("P_ESCAPE_SPELL", "escape spells"),
    ("P_MATTER_SPELL", "matter spells"),
    (BARE_HANDED, "bare handed combat"),
    (TWO_WEAPON, "two weapon combat"),
    (RIDING, "riding"),
];

/// Index of the last weapon skill in [`SKILLS`] (`P_LAST_WEAPON`).
const LAST_WEAPON: usize = 26;
const FIRST_SPELL: usize = 27;
const LAST_SPELL: usize = 33;

/// Roles whose bare hands are trained (`martial_bonus()`).
pub const MARTIAL: &[&str] = &["Monk", "Samurai"];

fn canonical(name: &str) -> &str {
    if name == "P_MARTIAL_ARTS" {
        BARE_HANDED
    } else {
        name
    }
}

/// `practice_needed_to_advance()`.
fn practice_needed(level: u8) -> i32 {
    let l = level as i32;
    l * l * 20
}

fn level_name(level: u8) -> &'static str {
    match level {
        RESTRICTED => "Restricted",
        UNSKILLED => "Unskilled",
        BASIC => "Basic",
        SKILLED => "Skilled",
        EXPERT => "Expert",
        5 => "Master",
        _ => "Grand Master",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Skill {
    pub level: u8,
    pub max: u8,
    /// Practice so far (`P_ADVANCE`).
    pub advance: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Skills {
    /// Unrestricted skills; anything missing is restricted.
    pub table: BTreeMap<String, Skill>,
    /// Unused skill slots (`u.weapon_slots`).
    pub slots: i32,
    /// Skills advanced, oldest first (`u.skill_record`).
    pub record: Vec<String>,
}

impl Skills {
    pub fn level(&self, skill: &str) -> u8 {
        self.table.get(canonical(skill)).map_or(RESTRICTED, |s| s.level)
    }

    fn index(skill: &str) -> usize {
        SKILLS.iter().position(|(s, _)| *s == skill).unwrap_or(usize::MAX)
    }

    /// `slots_required()`.
    fn slots_required(&self, skill: &str) -> i32 {
        let tmp = self.level(skill) as i32;
        if Self::index(skill) <= LAST_WEAPON || skill == TWO_WEAPON {
            tmp
        } else {
            (tmp + 1) / 2
        }
    }

    /// `could_advance()`: enough practice, slots aside.
    fn could_advance(&self, skill: &str) -> bool {
        let Some(s) = self.table.get(skill) else { return false };
        s.level != RESTRICTED && s.level < s.max && self.record.len() < SKILL_LIMIT && s.advance >= practice_needed(s.level)
    }

    /// `can_advance()`.
    pub fn can_advance(&self, skill: &str) -> bool {
        self.could_advance(skill) && self.slots >= self.slots_required(skill)
    }

    /// `peaked_skill()`.
    fn peaked(&self, skill: &str) -> bool {
        self.table.get(skill).is_some_and(|s| s.level != RESTRICTED && s.level >= s.max && s.advance >= practice_needed(s.level))
    }

    fn advanceable(&self) -> usize {
        SKILLS.iter().filter(|(s, _)| self.can_advance(s)).count()
    }

    /// `unrestrict_weapon_skill()`.
    pub fn unrestrict(&mut self, skill: &str) {
        let skill = canonical(skill);
        if Self::index(skill) == usize::MAX {
            return;
        }
        self.table.entry(skill.to_string()).or_insert(Skill { level: UNSKILLED, max: BASIC, advance: 0 });
    }
}

impl Game {
    /// `skill_init()`: restricted everywhere except the role's table, with
    /// Basic in the starting weapons and the role's own magic.
    pub(crate) fn init_skills(&mut self) {
        let role = self.cat.roles[self.w.hero.role].clone();
        let mut sk = Skills { slots: 2, ..Skills::default() };
        let mut preset: Vec<String> = Vec::new();
        for &id in &self.w.hero.inventory {
            let Some(o) = self.obj(id) else { continue };
            let def = self.cat.object(o.kind);
            if def.is_ammo() {
                continue;
            }
            if let Some(s) = self.weapon_skill(Some(id)) {
                preset.push(s);
            }
        }
        match role.name.as_str() {
            "Healer" | "Monk" => preset.push("P_HEALING_SPELL".into()),
            "Priest" => preset.push("P_CLERIC_SPELL".into()),
            "Wizard" => preset.extend(["P_ATTACK_SPELL".to_string(), "P_ENCHANTMENT_SPELL".to_string()]),
            _ => {}
        }
        for (skill, max) in &role.skills {
            let skill = canonical(skill);
            let level = if preset.iter().any(|p| p == skill) { BASIC } else { UNSKILLED };
            sk.table.insert(skill.to_string(), Skill { level, max: *max, advance: 0 });
        }
        if let Some(b) = sk.table.get_mut(BARE_HANDED) {
            if b.max > EXPERT {
                b.level = BASIC;
            }
        }
        if role.pet.as_deref() == Some("PONY") {
            if let Some(r) = sk.table.get_mut(RIDING) {
                r.level = BASIC;
            }
        }
        for s in sk.table.values_mut() {
            s.max = s.max.max(s.level);
            s.advance = practice_needed(s.level - 1);
        }
        if let Some(book) = self.cat.object_id(&role.special_spell) {
            if let Some(school) = self.cat.object(book).skill.clone() {
                sk.unrestrict(&school);
            }
        }
        self.w.hero.skills = sk;
    }

    /// `weapon_type()`: the skill an object trains, `None` for things that
    /// are not weapons. Bare hands train bare-handed combat.
    pub(crate) fn weapon_skill(&self, item: Option<ObjectId>) -> Option<String> {
        let Some(id) = item else { return Some(BARE_HANDED.to_string()) };
        let def = self.cat.object(self.obj(id)?.kind);
        if !matches!(def.class, ObjectClass::Weapon | ObjectClass::Tool | ObjectClass::Gem) {
            return None;
        }
        def.skill.clone()
    }

    pub(crate) fn martial(&self) -> bool {
        MARTIAL.contains(&self.cat.roles[self.w.hero.role].name.as_str())
    }

    fn skill_name(&self, skill: &str) -> &'static str {
        if skill == BARE_HANDED && self.martial() {
            return "martial arts";
        }
        SKILLS.iter().find(|(s, _)| *s == skill).map_or("no skill", |(_, n)| *n)
    }

    /// `weapon_hit_bonus()`. Restricted counts as unskilled.
    pub(crate) fn weapon_hit_bonus(&self, weapon: Option<ObjectId>) -> i32 {
        let Some(skill) = self.weapon_skill(weapon) else { return 0 };
        let level = self.w.hero.skills.level(&skill);
        if skill == BARE_HANDED {
            let b = level.max(UNSKILLED) as i32 - 1;
            return ((b + 2) * if self.martial() { 2 } else { 1 }) / 2;
        }
        match level {
            RESTRICTED | UNSKILLED => -4,
            BASIC => 0,
            SKILLED => 2,
            _ => 3,
        }
    }

    /// `weapon_dam_bonus()`.
    pub(crate) fn weapon_dam_bonus(&self, weapon: Option<ObjectId>) -> i32 {
        let Some(skill) = self.weapon_skill(weapon) else { return 0 };
        let level = self.w.hero.skills.level(&skill);
        if skill == BARE_HANDED {
            let b = level.max(UNSKILLED) as i32 - 1;
            return ((b + 1) * if self.martial() { 3 } else { 1 }) / 2;
        }
        match level {
            RESTRICTED | UNSKILLED => -2,
            BASIC => 0,
            SKILLED => 1,
            _ => 2,
        }
    }

    /// `use_skill()`: practice, with a hint when it becomes advanceable.
    pub(crate) fn use_skill(&mut self, skill: &str, degree: i32) {
        let skill = canonical(skill);
        let before = self.w.hero.skills.can_advance(skill);
        let Some(s) = self.w.hero.skills.table.get_mut(skill) else { return };
        s.advance += degree;
        if !before && self.w.hero.skills.can_advance(skill) {
            self.may_advance_msg(Some(skill));
        }
    }

    fn may_advance_msg(&mut self, skill: Option<&str>) {
        let kind = match skill.map(Skills::index) {
            None => "",
            Some(i) if i <= LAST_WEAPON => "weapon ",
            Some(i) if (FIRST_SPELL..=LAST_SPELL).contains(&i) => "spell casting ",
            Some(_) => "fighting ",
        };
        self.msg(format!("You feel more confident in your {kind}skills."));
    }

    /// `add_weapon_skill()`: new slots from experience or a god.
    pub(crate) fn add_skill_slots(&mut self, n: i32) {
        let before = self.w.hero.skills.advanceable();
        self.w.hero.skills.slots += n;
        if self.w.hero.skills.advanceable() > before {
            self.may_advance_msg(None);
        }
    }

    /// `lose_weapon_skill()`: unused slots go first, then the newest advance.
    pub(crate) fn lose_skill_slots(&mut self, n: i32) {
        let sk = &mut self.w.hero.skills;
        for _ in 0..n {
            if sk.slots > 0 {
                sk.slots -= 1;
            } else if let Some(skill) = sk.record.pop() {
                if let Some(s) = sk.table.get_mut(&skill) {
                    s.level = s.level.saturating_sub(1).max(UNSKILLED);
                }
                sk.slots = sk.slots_required(&skill) - 1;
            }
        }
    }

    /// `drain_weapon_skill()`: forget random advances (a mind flayer's
    /// tentacles).
    pub(crate) fn drain_skills(&mut self, n: i32) {
        let mut forgot: Vec<String> = Vec::new();
        for _ in 0..n {
            if self.w.hero.skills.record.is_empty() {
                break;
            }
            let len = self.w.hero.skills.record.len() as i32;
            let i = self.rng().rn2(len) as usize;
            let skill = self.w.hero.skills.record.remove(i);
            let Some(s) = self.w.hero.skills.table.get(&skill).copied() else { continue };
            let level = s.level.saturating_sub(1).max(UNSKILLED);
            let cur = practice_needed(level);
            let prev = practice_needed(level.saturating_sub(1));
            let advance = if s.advance >= cur { prev + self.rng().rn2((cur - prev).max(1)) } else { s.advance };
            let sk = &mut self.w.hero.skills;
            if let Some(e) = sk.table.get_mut(&skill) {
                e.level = level;
                e.advance = advance;
            }
            sk.slots += sk.slots_required(&skill);
            if !forgot.contains(&skill) {
                forgot.push(skill);
            }
        }
        for skill in forgot {
            let some = if self.w.hero.skills.level(&skill) >= BASIC { "some of " } else { "" };
            let name = self.skill_name(&skill);
            self.msg(format!("You forget {some}your training in {name}."));
        }
    }

    fn skill_advance(&mut self, skill: &str) {
        let sk = &mut self.w.hero.skills;
        sk.slots -= sk.slots_required(skill);
        let Some(s) = sk.table.get_mut(skill) else { return };
        s.level += 1;
        let most = s.level >= s.max;
        sk.record.push(skill.to_string());
        let name = self.skill_name(skill);
        self.msg(format!("You are now {} skilled in {name}.", if most { "most" } else { "more" }));
    }

    /// `#enhance`: pick a skill to advance, or list skills when none can be.
    pub(crate) fn enhance(&mut self, pick: Option<usize>) -> Act {
        if let Some(i) = pick {
            let Some((skill, _)) = SKILLS.get(i) else { return Act::Free };
            if !self.w.hero.skills.can_advance(skill) {
                return Act::Free;
            }
            self.skill_advance(skill);
            if self.w.hero.skills.advanceable() > 0 {
                self.msg("You feel you could be more dangerous!");
            }
            return Act::Free;
        }
        let sk = &self.w.hero.skills;
        let line = |g: &Game, s: &str| format!("{} [{}]", g.skill_name(s), level_name(sk.level(s)));
        if sk.advanceable() > 0 {
            let options = SKILLS
                .iter()
                .enumerate()
                .filter(|(_, (s, _))| sk.can_advance(s))
                .map(|(index, (s, _))| MenuOption { index, object: None, label: line(self, s) })
                .collect();
            return Act::Ask(Prompt { text: "Pick a skill to advance:".into(), kind: PromptKind::Menu { options, multiple: false } });
        }
        let mut lines = vec!["Current skills:".to_string()];
        for (s, _) in SKILLS.iter().filter(|(s, _)| sk.table.contains_key(*s)) {
            let mark = if sk.could_advance(s) {
                "* "
            } else if sk.peaked(s) {
                "# "
            } else {
                "  "
            };
            lines.push(format!("{mark}{}", line(self, s)));
        }
        for l in lines {
            self.msg(l);
        }
        Act::Free
    }
}
