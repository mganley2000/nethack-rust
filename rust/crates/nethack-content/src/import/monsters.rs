use super::cpp::{self, Preprocessor, Tok};
use super::expr::Consts;
use super::{color, decompose, flag_table, ident, int, int32, CSources};
use crate::monster::*;

pub fn import(src: &CSources, consts: &Consts) -> Result<Vec<MonsterDef>, String> {
    let text = src.read("include/monsters.h").map_err(|e| e.to_string())?;
    let mut pp = Preprocessor::new(&["MAIL_STRUCTURES"], &[]);
    let toks = pp.run(&text)?;
    let m1 = flag_table(MonFlag::ALL, MonFlag::c_name, consts, "M1_");
    let m2 = flag_table(MonFlag::ALL, MonFlag::c_name, consts, "M2_");
    let m3 = flag_table(MonFlag::ALL, MonFlag::c_name, consts, "M3_");
    let mr = flag_table(Resist::ALL, Resist::c_name, consts, "MR");
    let gen = flag_table(GenFlag::ALL, GenFlag::c_name, consts, "G_");
    let mut out = Vec::new();
    for call in cpp::top_level_calls(&toks).into_iter().filter(|c| c.name == "MON") {
        let a = &call.args;
        if a.len() != 14 {
            return Err(format!("MON with {} args", a.len()));
        }
        let id = ident(&a[13]).ok_or("monster without enum name")?.to_string();
        let ctx = |e: String| format!("{id}: {e}");
        let names = cpp::as_call(&a[0]).ok_or_else(|| ctx("bad name".into()))?;
        let (name, male_name, female_name) = match names.name.as_str() {
            "NAM" => (cpp::as_string(&names.args[0])?.unwrap_or_default(), None, None),
            "NAMS" => (
                cpp::as_string(&names.args[2])?.unwrap_or_default(),
                cpp::as_string(&names.args[0])?,
                cpp::as_string(&names.args[1])?,
            ),
            other => return Err(ctx(format!("unknown name macro {other}"))),
        };
        let class = ident(&a[1]).and_then(MonsterClass::from_c_name).ok_or_else(|| ctx("bad class".into()))?;
        let lvl = cpp::as_call(&a[2]).filter(|c| c.name == "LVL").ok_or_else(|| ctx("bad LVL".into()))?;
        let genv = int(&a[3], consts).map_err(ctx)?;
        let attacks = parse_attacks(&a[4], consts).map_err(ctx)?;
        let siz = cpp::as_call(&a[5]).filter(|c| c.name == "SIZ").ok_or_else(|| ctx("bad SIZ".into()))?;
        let size_v = int(&siz.args[3], consts).map_err(ctx)?;
        let size = Size::ALL
            .iter()
            .copied()
            .find(|s| consts.get(s.c_name()) == Some(&size_v))
            .ok_or_else(|| ctx(format!("bad size {size_v}")))?;
        out.push(MonsterDef {
            id: id.clone(),
            name,
            male_name,
            female_name,
            class,
            level: int32(&lvl.args[0], consts).map_err(ctx)?,
            speed: int32(&lvl.args[1], consts).map_err(ctx)?,
            ac: int32(&lvl.args[2], consts).map_err(ctx)?,
            mr: int32(&lvl.args[3], consts).map_err(ctx)?,
            alignment: int32(&lvl.args[4], consts).map_err(ctx)?,
            generation: decompose(genv & !7, &gen).map_err(ctx)?,
            frequency: (genv & 7) as u8,
            attacks,
            weight: int(&siz.args[0], consts).map_err(ctx)? as u32,
            nutrition: int(&siz.args[1], consts).map_err(ctx)? as u32,
            sound: match ident(&siz.args[2]) {
                Some(s) => s.to_string(),
                None if int(&siz.args[2], consts).map_err(ctx)? == 0 => "MS_SILENT".to_string(),
                None => return Err(ctx("bad sound".into())),
            },
            size,
            resists: decompose(int(&a[6], consts).map_err(ctx)?, &mr).map_err(ctx)?,
            conveys: decompose(int(&a[7], consts).map_err(ctx)?, &mr).map_err(ctx)?,
            flags: [
                decompose(int(&a[8], consts).map_err(ctx)?, &m1).map_err(ctx)?,
                decompose(int(&a[9], consts).map_err(ctx)?, &m2).map_err(ctx)?,
                decompose(int(&a[10], consts).map_err(ctx)?, &m3).map_err(ctx)?,
            ]
            .concat(),
            difficulty: int32(&a[11], consts).map_err(ctx)?,
            color: color(&a[12], consts).map_err(ctx)?,
        });
    }
    Ok(out)
}

fn parse_attacks(toks: &[Tok], consts: &Consts) -> Result<Vec<Attack>, String> {
    let a = cpp::as_call(toks).filter(|c| c.name == "A").ok_or("bad attack list")?;
    let mut out = Vec::new();
    for slot in &a.args {
        if ident(slot) == Some("NO_ATTK") {
            continue;
        }
        let at = cpp::as_call(slot).filter(|c| c.name == "ATTK").ok_or("bad ATTK")?;
        let at_v = int(&at.args[0], consts)?;
        let ad_v = int(&at.args[1], consts)?;
        out.push(Attack {
            at: AttackType::ALL
                .iter()
                .copied()
                .find(|t| consts.get(t.c_name()) == Some(&at_v))
                .ok_or_else(|| format!("bad attack type {at_v}"))?,
            ad: DamageType::ALL
                .iter()
                .copied()
                .find(|t| consts.get(t.c_name()) == Some(&ad_v))
                .ok_or_else(|| format!("bad damage type {ad_v}"))?,
            dice: int(&at.args[2], consts)? as u8,
            sides: int(&at.args[3], consts)? as u8,
        });
    }
    Ok(out)
}
