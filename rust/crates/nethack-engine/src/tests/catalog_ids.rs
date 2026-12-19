//! Every catalog id written in the engine source names a real entry, so a
//! renamed monster or object cannot make a lookup quietly return nothing.

use std::path::Path;

use nethack_content::Catalog;

/// Quoted ids following any of `markers`, e.g. `monster_id("NEWT")`.
fn ids_after(text: &str, markers: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for m in markers {
        let mut rest = text;
        while let Some(i) = rest.find(m) {
            rest = &rest[i + m.len()..];
            // Skip to the first string literal within the call.
            let Some(q) = rest.find('"') else { break };
            if rest[..q].contains(')') || rest[..q].contains('\n') {
                continue;
            }
            let lit = &rest[q + 1..];
            let Some(end) = lit.find('"') else { break };
            let id = &lit[..end];
            if !id.is_empty() && id.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
                out.push(id.to_string());
            }
        }
    }
    out
}

fn sources(dir: &Path, out: &mut Vec<(String, String)>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            if !p.ends_with("tests") {
                sources(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push((p.display().to_string(), std::fs::read_to_string(&p).unwrap()));
        }
    }
}

#[test]
fn hard_coded_ids_exist_in_the_catalog() {
    let cat = Catalog::builtin();
    let mut files = Vec::new();
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    let mut missing = Vec::new();
    for (path, text) in &files {
        for id in ids_after(text, &["monster_id(", "monster_name_of("]) {
            if cat.monster_id(&id).is_none() {
                missing.push(format!("{path}: monster {id}"));
            }
        }
        for id in ids_after(text, &["kind_of(", "object_id(", "is_kind(", "Item("]) {
            if cat.object_id(&id).is_none() {
                missing.push(format!("{path}: object {id}"));
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

#[test]
fn growth_and_mines_tables_name_real_monsters() {
    let cat = Catalog::builtin();
    for (path, text) in [("pets.rs", include_str!("../pets.rs")), ("mapgen/mod.rs", include_str!("../mapgen/mod.rs"))] {
        let table = match text.find("GROWS_INTO").or_else(|| text.find("DWELLERS")) {
            Some(i) => &text[i..text[i..].find(';').map_or(text.len(), |j| i + j)],
            None => continue,
        };
        for chunk in table.split('"').skip(1).step_by(2) {
            assert!(cat.monster_id(chunk).is_some(), "{path}: {chunk}");
        }
    }
}
