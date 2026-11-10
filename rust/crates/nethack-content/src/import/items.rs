use super::cpp::{self, Preprocessor, Tok};
use super::expr::Consts;
use super::{color, decompose, flag_table, ident, int, int32, CSources};
use crate::artifact::{ArtifactDef, ArtifactEffect, ArtifactFlag};
use crate::common::Property;
use crate::monster::DamageType;
use crate::object::{ArmorCategory, Material, ObjectClass, ObjectDef};

pub fn import_objects(src: &CSources, consts: &Consts) -> Result<Vec<ObjectDef>, String> {
    let text = src.read("include/objects.h").map_err(|e| e.to_string())?;
    let mut pp = Preprocessor::new(&["MAIL_STRUCTURES"], &[]);
    let toks = pp.run(&text)?;
    let mut out = Vec::new();
    for call in cpp::top_level_calls(&toks).into_iter().filter(|c| c.name == "OBJECT") {
        let a = &call.args;
        if a.len() != 15 {
            return Err(format!("OBJECT with {} args", a.len()));
        }
        let id = ident(&a[14]).ok_or("object without enum name")?.to_string();
        let ctx = |e: String| format!("{id}: {e}");
        let obj = cpp::as_call(&a[0]).filter(|c| c.name == "OBJ").ok_or_else(|| ctx("bad OBJ".into()))?;
        let bits = cpp::as_call(&a[1]).filter(|c| c.name == "BITS").ok_or_else(|| ctx("bad BITS".into()))?;
        let b = |i: usize| int(&bits.args[i], consts).map(|v| v != 0).map_err(ctx);
        let class = ident(&a[3])
            .and_then(ObjectClass::from_c_name)
            .ok_or_else(|| ctx("bad class".into()))?;
        let sub = &bits.args[11];
        let sub_ident = sub.iter().find_map(|t| t.ident().filter(|s| s.starts_with("P_") || s.starts_with("ARM_")));
        let skill = sub_ident.filter(|s| s.starts_with("P_") && *s != "P_NONE").map(str::to_string);
        let armor = if class == ObjectClass::Armor {
            let v = int(sub, consts).map_err(ctx)?;
            ArmorCategory::ALL.iter().copied().find(|c| consts.get(c.c_name()) == Some(&v))
        } else {
            None
        };
        let material = match ident(&bits.args[12]) {
            Some(name) => Material::from_c_name(name),
            None => Material::from_c_index(int(&bits.args[12], consts).map_err(ctx)?),
        }
        .ok_or_else(|| ctx("bad material".into()))?;
        let property = match ident(&a[2]) {
            Some(name) => Some(Property::from_c_name(name).ok_or_else(|| ctx(format!("bad property {name}")))?),
            None => {
                let v = int(&a[2], consts).map_err(ctx)?;
                (v != 0).then(|| Property::ALL.get(v as usize - 1).copied()).flatten()
            }
        };
        out.push(ObjectDef {
            id: id.clone(),
            name: cpp::as_string(&obj.args[0]).map_err(ctx)?,
            description: cpp::as_string(&obj.args[1]).map_err(ctx)?,
            class,
            pre_known: b(0)?,
            mergeable: b(1)?,
            uses_known: b(2)?,
            container: b(3)?,
            magic: b(4)?,
            charged: b(5)?,
            unique: b(6)?,
            no_wish: b(7)?,
            big: b(8)?,
            tough: b(9)?,
            dir: int32(&bits.args[10], consts).map_err(ctx)?,
            ammo: skill.is_some() && sub.first().is_some_and(|t| t.is_punct("-")),
            skill,
            armor,
            material,
            property,
            probability: int32(&a[4], consts).map_err(ctx)?,
            delay: int32(&a[5], consts).map_err(ctx)?,
            weight: int32(&a[6], consts).map_err(ctx)?,
            cost: int32(&a[7], consts).map_err(ctx)?,
            small_damage: int32(&a[8], consts).map_err(ctx)?,
            large_damage: int32(&a[9], consts).map_err(ctx)?,
            oc1: int32(&a[10], consts).map_err(ctx)?,
            oc2: int32(&a[11], consts).map_err(ctx)?,
            nutrition: int32(&a[12], consts).map_err(ctx)?,
            color: color(&a[13], consts).map_err(ctx)?,
        });
    }
    Ok(out)
}

pub fn import_artifacts(src: &CSources, consts: &Consts) -> Result<Vec<ArtifactDef>, String> {
    let text = src.read("include/artilist.h").map_err(|e| e.to_string())?;
    let mut pp = Preprocessor::new(&[], &["A"]);
    let toks = pp.run(&text)?;
    let spfx = flag_table(ArtifactFlag::ALL, ArtifactFlag::c_name, consts, "SPFX_");
    let mut out = Vec::new();
    for call in cpp::top_level_calls(&toks).into_iter().filter(|c| c.name == "A") {
        let a = &call.args;
        if a.len() != 17 {
            return Err(format!("A() with {} args", a.len()));
        }
        let id = ident(&a[16]).ok_or("artifact without enum name")?.to_string();
        if id == "NONARTIFACT" || id == "TERMINATOR" {
            continue;
        }
        let ctx = |e: String| format!("{id}: {e}");
        let opt_ident = |t: &[Tok]| -> Option<String> { ident(t).map(str::to_string) };
        let pm = |t: &[Tok]| opt_ident(t).filter(|s| s != "NON_PM").map(|s| s.trim_start_matches("PM_").to_string());
        let alignment = match ident(&a[9]) {
            Some("A_NONE") => None,
            _ => Some(int32(&a[9], consts).map_err(ctx)?),
        };
        out.push(ArtifactDef {
            id: id.clone(),
            name: cpp::as_string(&a[0]).map_err(ctx)?.unwrap_or_default(),
            base: ident(&a[1]).ok_or_else(|| ctx("bad base".into()))?.to_string(),
            flags: decompose(int(&a[2], consts).map_err(ctx)?, &spfx).map_err(ctx)?,
            carried_flags: decompose(int(&a[3], consts).map_err(ctx)?, &spfx).map_err(ctx)?,
            target: opt_ident(&a[4]),
            attack: effect(&a[5], consts).map_err(ctx)?,
            defense: effect(&a[6], consts).map_err(ctx)?,
            carried: effect(&a[7], consts).map_err(ctx)?,
            invoke: opt_ident(&a[8]),
            alignment,
            role: pm(&a[10]),
            race: pm(&a[11]),
            gen_spe: int32(&a[12], consts).map_err(ctx)?,
            gift_value: int32(&a[13], consts).map_err(ctx)?,
            cost: int(&a[14], consts).map_err(ctx)?,
            color: color(&a[15], consts).map_err(ctx)?,
        });
    }
    Ok(out)
}

fn effect(toks: &[Tok], consts: &Consts) -> Result<Option<ArtifactEffect>, String> {
    let items = cpp::as_brace(toks).ok_or_else(|| format!("expected {{..}}, got {toks:?}"))?;
    if items.len() != 4 {
        return Err("effect needs 4 fields".into());
    }
    if items[1] == [Tok::Num(0)] && items[2] == [Tok::Num(0)] && items[3] == [Tok::Num(0)] {
        return Ok(None);
    }
    let ad_v = int(&items[1], consts)?;
    let ad = DamageType::ALL
        .iter()
        .copied()
        .find(|t| consts.get(t.c_name()) == Some(&ad_v))
        .ok_or_else(|| format!("bad damage type {ad_v}"))?;
    Ok(Some(ArtifactEffect { ad, dice: int(&items[2], consts)? as u8, sides: int(&items[3], consts)? as u8 }))
}
