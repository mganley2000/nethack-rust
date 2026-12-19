use super::cpp::{self, Preprocessor, Tok};
use super::expr::Consts;
use super::{ident, int, int32, CSources};
use crate::common::Attribute;
use crate::object::ObjectClass;
use crate::role::{Advance, Blessing, RaceDef, RankTitle, RoleDef, StartingItem};

const STR18: &str = "#define STR18(x) (18 + (x))\n";

const RACES: &[(&str, &str)] = &[("human", "MH_HUMAN"), ("elf", "MH_ELF"), ("dwarf", "MH_DWARF"), ("gnome", "MH_GNOME"), ("orc", "MH_ORC")];
const GENDERS: &[(&str, &str)] = &[("male", "ROLE_MALE"), ("female", "ROLE_FEMALE"), ("neuter", "ROLE_NEUTER")];
const ALIGNS: &[(&str, &str)] = &[("lawful", "ROLE_LAWFUL"), ("neutral", "ROLE_NEUTRAL"), ("chaotic", "ROLE_CHAOTIC")];

/// Which `u_init.c` array each role starts with. Barbarians pick one of two
/// kits at random in C; the catalog records the first.
const ROLE_KITS: &[(&str, &str)] = &[
    ("Archeologist", "Archeologist"),
    ("Barbarian", "Barbarian_0"),
    ("Caveman", "Cave_man"),
    ("Healer", "Healer"),
    ("Knight", "Knight"),
    ("Monk", "Monk"),
    ("Priest", "Priest"),
    ("Rogue", "Rogue"),
    ("Ranger", "Ranger"),
    ("Samurai", "Samurai"),
    ("Tourist", "Tourist"),
    ("Valkyrie", "Valkyrie"),
    ("Wizard", "Wizard"),
];

/// Which `Skill_*[]` table each role uses (`skills_for_role()`).
const ROLE_SKILLS: &[(&str, &str)] = &[
    ("Archeologist", "A"),
    ("Barbarian", "B"),
    ("Caveman", "C"),
    ("Healer", "H"),
    ("Knight", "K"),
    ("Monk", "Mon"),
    ("Priest", "P"),
    ("Rogue", "R"),
    ("Ranger", "Ran"),
    ("Samurai", "S"),
    ("Tourist", "T"),
    ("Valkyrie", "V"),
    ("Wizard", "W"),
];

pub fn import(src: &CSources, consts: &Consts) -> Result<(Vec<RoleDef>, Vec<RaceDef>), String> {
    let role_c = cpp::strip_comments(&src.read("src/role.c").map_err(|e| e.to_string())?);
    let u_init = cpp::strip_comments(&src.read("src/u_init.c").map_err(|e| e.to_string())?);
    let pp = Preprocessor::new(&[], &[]);

    let kits = parse_kits(&u_init, &pp, consts)?;
    let mut roles = Vec::new();
    for entry in initializer(&role_c, "const struct Role roles[", &pp)? {
        let Some(f) = cpp::as_brace(&entry) else { continue };
        if f.len() < 32 || cpp::as_brace(&f[0]).is_none() {
            continue;
        }
        let (name, female_name) = name_pair(&f[0])?;
        let ctx = |e: String| format!("role {name}: {e}");
        let ranks = cpp::as_brace(&f[1])
            .ok_or_else(|| ctx("bad ranks".into()))?
            .iter()
            .map(|r| name_pair(r).map(|(male, female)| RankTitle { male, female }))
            .collect::<Result<Vec<_>, _>>()?;
        let s = |i: usize| -> Result<String, String> { Ok(cpp::as_string(&f[i])?.unwrap_or_default()) };
        let pm = |i: usize| -> Option<String> { ident(&f[i]).filter(|s| *s != "NON_PM").map(|s| s.trim_start_matches("PM_").to_string()) };
        let req = |i: usize| pm(i).ok_or_else(|| ctx(format!("field {i} needs a monster")));
        let allow = int(&f[18], consts).map_err(ctx)?;
        let kit_name = ROLE_KITS.iter().find(|(r, _)| *r == name).map(|(_, k)| *k).ok_or_else(|| ctx("no starting kit".into()))?;
        roles.push(RoleDef {
            name: name.clone(),
            female_name,
            ranks,
            gods: [s(2)?, s(3)?, s(4)?],
            filecode: s(5)?,
            homebase: s(6)?,
            intermediate: s(7)?,
            monster: req(8)?,
            pet: pm(9),
            quest_leader: req(10)?,
            quest_guardian: req(11)?,
            quest_nemesis: req(12)?,
            quest_enemy1: pm(13),
            quest_enemy2: pm(14),
            quest_enemy1_class: ident(&f[15]).unwrap_or("").to_string(),
            quest_enemy2_class: ident(&f[16]).unwrap_or("").to_string(),
            quest_artifact: ident(&f[17]).ok_or_else(|| ctx("quest artifact".into()))?.trim_start_matches("ART_").to_string(),
            allowed_races: mask_names(allow, RACES, consts),
            allowed_genders: mask_names(allow, GENDERS, consts),
            allowed_alignments: mask_names(allow, ALIGNS, consts),
            attr_base: six(&f[19], consts).map_err(ctx)?,
            attr_dist: six(&f[20], consts).map_err(ctx)?,
            hp: advance(&f[21], consts).map_err(ctx)?,
            energy: advance(&f[22], consts).map_err(ctx)?,
            xlev: int32(&f[23], consts).map_err(ctx)?,
            initial_alignment_record: int32(&f[24], consts).map_err(ctx)?,
            spell_base: int32(&f[25], consts).map_err(ctx)?,
            spell_heal: int32(&f[26], consts).map_err(ctx)?,
            spell_shield: int32(&f[27], consts).map_err(ctx)?,
            spell_armor: int32(&f[28], consts).map_err(ctx)?,
            spell_stat: ident(&f[29]).and_then(Attribute::from_c_name).ok_or_else(|| ctx("spell stat".into()))?,
            special_spell: ident(&f[30]).unwrap_or("").to_string(),
            special_spell_bonus: int32(&f[31], consts).map_err(ctx)?,
            starting_inventory: kits.iter().find(|(k, _)| k == kit_name).map(|(_, v)| v.clone()).unwrap_or_default(),
            skills: match ROLE_SKILLS.iter().find(|(r, _)| *r == name) {
                Some((_, table)) => parse_skills(&u_init, table, &pp, consts).map_err(ctx)?,
                None => Vec::new(),
            },
        });
    }

    let mut races = Vec::new();
    for entry in initializer(&role_c, "const struct Race races[", &pp)? {
        let Some(f) = cpp::as_brace(&entry) else { continue };
        if f.len() < 16 {
            continue;
        }
        let noun = cpp::as_string(&f[0])?.unwrap_or_default();
        let ctx = |e: String| format!("race {noun}: {e}");
        let s = |i: usize| -> Result<String, String> { Ok(cpp::as_string(&f[i])?.unwrap_or_default()) };
        let individual = cpp::as_brace(&f[4]).ok_or_else(|| ctx("individual".into()))?;
        let pm = |i: usize| ident(&f[i]).unwrap_or("").trim_start_matches("PM_").to_string();
        let allow = int(&f[8], consts).map_err(ctx)?;
        races.push(RaceDef {
            noun: noun.clone(),
            adjective: s(1)?,
            collective: s(2)?,
            filecode: s(3)?,
            individual_male: cpp::as_string(&individual[0])?,
            individual_female: cpp::as_string(&individual[1])?,
            monster: pm(5),
            mummy: pm(6),
            zombie: pm(7),
            allowed_genders: mask_names(allow, GENDERS, consts),
            allowed_alignments: mask_names(allow, ALIGNS, consts),
            loves: mask_names(int(&f[10], consts).map_err(ctx)?, RACES, consts),
            hates: mask_names(int(&f[11], consts).map_err(ctx)?, RACES, consts),
            attr_min: six(&f[12], consts).map_err(ctx)?,
            attr_max: six(&f[13], consts).map_err(ctx)?,
            hp: advance(&f[14], consts).map_err(ctx)?,
            energy: advance(&f[15], consts).map_err(ctx)?,
        });
    }
    Ok((roles, races))
}

/// Top-level entries of the brace initializer that follows `marker`.
fn initializer(src: &str, marker: &str, _pp: &Preprocessor) -> Result<Vec<Vec<Tok>>, String> {
    let start = src.find(marker).ok_or_else(|| format!("missing {marker}"))?;
    let open = start + src[start..].find('{').ok_or("no initializer")?;
    let mut depth = 0;
    let mut end = open;
    for (i, c) in src[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = open + i;
                    break;
                }
            }
            _ => {}
        }
    }
    let mut pp = Preprocessor::new(&[], &[]);
    pp.run(STR18)?;
    let toks = pp.run(&src[open..=end])?;
    cpp::as_brace(&toks).ok_or_else(|| "bad initializer".to_string())
}

fn parse_kits(src: &str, pp: &Preprocessor, consts: &Consts) -> Result<Vec<(String, Vec<StartingItem>)>, String> {
    let mut kits = Vec::new();
    for (_, name) in ROLE_KITS {
        let marker = format!("static const struct trobj {name}[]");
        let mut items = Vec::new();
        for entry in initializer(src, &marker, pp)? {
            let f = cpp::as_brace(&entry).ok_or("bad trobj")?;
            let otyp = ident(&f[0]);
            if otyp.is_none() && int(&f[0], consts)? == 0 && int(&f[2], consts).unwrap_or(0) == 0 {
                break;
            }
            let class = ident(&f[2]).and_then(ObjectClass::from_c_name).ok_or("bad trobj class")?;
            let spe = match ident(&f[1]) {
                Some("UNDEF_SPE") => None,
                _ => match int(&f[1], consts)? {
                    127 => None,
                    v => Some(v as i32),
                },
            };
            let blessing = match ident(&f[5]) {
                Some("UNDEF_BLESS") => Blessing::Random,
                _ => match int(&f[5], consts)? {
                    1 => Blessing::Blessed,
                    -1 => Blessing::Cursed,
                    2 => Blessing::Random,
                    _ => Blessing::Uncursed,
                },
            };
            items.push(StartingItem {
                object: otyp.filter(|o| *o != "UNDEF_TYP").map(str::to_string),
                class,
                spe,
                quantity_min: int32(&f[3], consts)?,
                quantity_max: int32(&f[4], consts)?,
                blessing,
            });
        }
        kits.push((name.to_string(), items));
    }
    Ok(kits)
}

/// `static const struct def_skill Skill_X[] = { { P_DAGGER, P_BASIC }, ... }`.
fn parse_skills(src: &str, table: &str, pp: &Preprocessor, consts: &Consts) -> Result<Vec<(String, u8)>, String> {
    let marker = format!("static const struct def_skill Skill_{table}[]");
    let mut out = Vec::new();
    for entry in initializer(src, &marker, pp)? {
        let f = cpp::as_brace(&entry).ok_or("bad def_skill")?;
        let Some(skill) = ident(&f[0]) else { continue };
        if skill == "P_NONE" {
            break;
        }
        out.push((skill.to_string(), int(&f[1], consts)? as u8));
    }
    Ok(out)
}

fn name_pair(toks: &[Tok]) -> Result<(String, Option<String>), String> {
    let p = cpp::as_brace(toks).ok_or_else(|| format!("expected {{name, name}}, found {toks:?}"))?;
    Ok((cpp::as_string(&p[0])?.unwrap_or_default(), cpp::as_string(&p[1])?))
}

fn six(toks: &[Tok], consts: &Consts) -> Result<[i32; 6], String> {
    let v = cpp::as_brace(toks).ok_or("expected 6 values")?;
    let mut out = [0; 6];
    for (i, t) in v.iter().take(6).enumerate() {
        out[i] = int32(t, consts)?;
    }
    Ok(out)
}

fn advance(toks: &[Tok], consts: &Consts) -> Result<Advance, String> {
    let a = six(toks, consts)?;
    Ok(Advance { init_fix: a[0], init_rnd: a[1], low_fix: a[2], low_rnd: a[3], high_fix: a[4], high_rnd: a[5] })
}

fn mask_names(mask: i64, table: &[(&str, &str)], consts: &Consts) -> Vec<String> {
    table
        .iter()
        .filter(|(_, c)| consts.get(*c).is_some_and(|v| mask & v != 0))
        .map(|(n, _)| n.to_string())
        .collect()
}
