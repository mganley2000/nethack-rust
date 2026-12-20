//! Reading NetHack's Lua data files: `dat/dungeon.lua` here, and special
//! level scripts in [`levels`].

pub(crate) mod levels;
mod selection;

use std::path::Path;

use mlua::{Lua, Table, Value};

use crate::world::dungeon::{BranchSpec, LevelSpec};
use crate::world::DungeonSpec;

fn int(t: &Table, key: &str) -> i32 {
    t.get::<Option<i64>>(key).ok().flatten().unwrap_or(0) as i32
}

fn string(t: &Table, key: &str) -> Option<String> {
    t.get::<Option<String>>(key).ok().flatten()
}

/// `flags` may be a single string or a list of strings.
fn flags(t: &Table) -> Vec<String> {
    match t.get::<Value>("flags") {
        Ok(Value::String(s)) => vec![s.to_string_lossy().to_string()],
        Ok(Value::Table(list)) => list.sequence_values::<String>().filter_map(Result::ok).collect(),
        _ => Vec::new(),
    }
}

fn list(t: &Table, key: &str) -> Vec<Table> {
    match t.get::<Option<Table>>(key) {
        Ok(Some(l)) => l.sequence_values::<Table>().filter_map(Result::ok).collect(),
        _ => Vec::new(),
    }
}

/// Parse the `dungeon` table of a `dungeon.lua` script.
pub fn parse_dungeon_specs(source: &str) -> Result<Vec<DungeonSpec>, String> {
    let lua = Lua::new();
    lua.load(source).set_name("dungeon.lua").exec().map_err(|e| e.to_string())?;
    let root: Table = lua.globals().get("dungeon").map_err(|e| format!("dungeon.lua: no dungeon table: {e}"))?;
    let mut out = Vec::new();
    for d in root.sequence_values::<Table>() {
        let d = d.map_err(|e| e.to_string())?;
        let levels = list(&d, "levels")
            .iter()
            .map(|l| LevelSpec {
                name: string(l, "name").unwrap_or_default(),
                base: int(l, "base"),
                range: int(l, "range"),
                chance: int(l, "chance"),
                nlevels: int(l, "nlevels"),
                chainlevel: string(l, "chainlevel"),
                boneid: string(l, "bonetag"),
            })
            .collect();
        let branches = list(&d, "branches")
            .iter()
            .map(|b| BranchSpec {
                name: string(b, "name").unwrap_or_default(),
                base: int(b, "base"),
                range: int(b, "range"),
                chainlevel: string(b, "chainlevel"),
                branchtype: string(b, "branchtype").unwrap_or_else(|| "stairs".into()),
                up: string(b, "direction").as_deref() == Some("up"),
            })
            .collect();
        out.push(DungeonSpec {
            name: string(&d, "name").unwrap_or_default(),
            base: int(&d, "base"),
            range: int(&d, "range"),
            entry: int(&d, "entry"),
            flags: flags(&d),
            lvlfill: string(&d, "lvlfill"),
            protofile: string(&d, "protofile"),
            themerooms: string(&d, "themerooms"),
            boneid: string(&d, "bonetag"),
            levels,
            branches,
        });
    }
    if out.is_empty() {
        return Err("dungeon.lua defines no dungeons".into());
    }
    Ok(out)
}

/// One message of `dat/quest.lua`: the role's own text, else the common
/// one, following `msg_fallbacks`.
pub(crate) fn quest_text(dat: &Path, role_code: &str, id: &str) -> Option<String> {
    let source = std::fs::read_to_string(dat.join("quest.lua")).ok()?;
    let lua = Lua::new();
    lua.load(&source).set_name("quest.lua").exec().ok()?;
    let root: Table = lua.globals().get("questtext").ok()?;
    let lookup = |section: &str, key: &str| -> Option<String> {
        let sec: Table = root.get(section).ok()?;
        let msg: Table = sec.get(key).ok()?;
        msg.get::<Option<String>>("text").ok().flatten()
    };
    let fallback = root.get::<Table>("msg_fallbacks").ok().and_then(|f| f.get::<Option<String>>(id).ok().flatten());
    lookup(role_code, id)
        .or_else(|| lookup("common", id))
        .or_else(|| fallback.as_deref().and_then(|f| lookup(role_code, f).or_else(|| lookup("common", f))))
}

/// A `dat/quest.lua` message that is a list of alternatives
/// (`angel_cuss`, `demon_cuss`): the role's own list, else the common one.
pub(crate) fn quest_lines(dat: &Path, role_code: &str, id: &str) -> Option<Vec<String>> {
    let source = std::fs::read_to_string(dat.join("quest.lua")).ok()?;
    let lua = Lua::new();
    lua.load(&source).set_name("quest.lua").exec().ok()?;
    let root: Table = lua.globals().get("questtext").ok()?;
    let lookup = |section: &str| -> Option<Vec<String>> {
        let sec: Table = root.get(section).ok()?;
        let msg: Table = sec.get(id).ok()?;
        let lines: Vec<String> = msg.sequence_values::<String>().filter_map(|v| v.ok()).collect();
        (!lines.is_empty()).then_some(lines)
    };
    lookup(role_code).or_else(|| lookup("common"))
}

/// Load `dungeon.lua` from NetHack's `dat/` directory.
pub fn load_dungeon_specs(dat: &Path) -> Result<Vec<DungeonSpec>, String> {
    let path = dat.join("dungeon.lua");
    let source = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_dungeon_specs(&source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_vanilla_dungeon_lua() {
        let Some(dat) = crate::game::default_data_dir() else { return };
        let specs = load_dungeon_specs(&dat).unwrap();
        assert_eq!(specs[0].name, "The Dungeons of Doom");
        assert!(specs.iter().any(|d| d.name == "The Gnomish Mines" && d.flags.contains(&"mazelike".to_string())));
        let sokoban = specs[0].branches.iter().find(|b| b.name == "Sokoban").unwrap();
        assert!(sokoban.up);
        assert_eq!(sokoban.chainlevel.as_deref(), Some("oracle"));
        let gehennom = specs.iter().find(|d| d.name == "Gehennom").unwrap();
        assert_eq!(gehennom.lvlfill.as_deref(), Some("hellfill"));
        assert!(gehennom.flags.contains(&"hellish".to_string()));
    }
}
