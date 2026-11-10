//! Builds the catalogs from the C sources of this repository.
//!
//! Run `cargo run -p nethack-content --bin import-c-content` to regenerate
//! `rust/content/`. The parity test in `tests/parity.rs` re-runs the import
//! and compares counts against the checked-in RON so drift between the C
//! tables and the Rust catalogs is visible.

pub mod cpp;
pub mod expr;
mod items;
mod monsters;
mod roles;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use cpp::{Preprocessor, Tok};
use expr::Consts;

use crate::{Catalog, ContentError, MonsterClass, ObjectClass};

/// Paths into the C source tree.
pub struct CSources {
    pub root: PathBuf,
}

impl CSources {
    pub fn new(root: impl Into<PathBuf>) -> CSources {
        CSources { root: root.into() }
    }

    /// The NetHack source tree that contains this crate (`rust/crates/..`).
    pub fn this_repository() -> CSources {
        CSources::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."))
    }

    pub fn read(&self, rel: &str) -> Result<String, ContentError> {
        let path = self.root.join(rel);
        std::fs::read_to_string(&path).map_err(|e| ContentError::Parse {
            file: path.display().to_string(),
            message: e.to_string(),
        })
    }
}

pub fn import_all(src: &CSources) -> Result<Catalog, ContentError> {
    let consts = harvest_constants(src)?;
    let monsters = monsters::import(src, &consts).map_err(|m| err("include/monsters.h", m))?;
    let objects = items::import_objects(src, &consts).map_err(|m| err("include/objects.h", m))?;
    let artifacts = items::import_artifacts(src, &consts).map_err(|m| err("include/artilist.h", m))?;
    let (roles, races) = roles::import(src, &consts).map_err(|m| err("src/role.c", m))?;
    Catalog::new(monsters, objects, artifacts, roles, races)
}

fn err(file: &str, message: String) -> ContentError {
    ContentError::Parse { file: file.to_string(), message }
}

const CONSTANT_HEADERS: &[&str] = &[
    "include/align.h",
    "include/artifact.h",
    "include/attrib.h",
    "include/color.h",
    "include/monattk.h",
    "include/monflag.h",
    "include/objclass.h",
    "include/prop.h",
    "include/skills.h",
    "include/weight.h",
    "include/you.h",
];

/// Integer values of `#define`s and enumerators in the headers the tables use.
pub fn harvest_constants(src: &CSources) -> Result<Consts, ContentError> {
    let mut pending: Vec<(String, Vec<Tok>)> = Vec::new();
    for h in CONSTANT_HEADERS {
        let text = src.read(h)?;
        let mut pp = Preprocessor::new(&[], &[]);
        let body = pp.run(&text).map_err(|m| err(h, m))?;
        for (name, m) in &pp.macros {
            if m.params.is_none() && !m.body.is_empty() {
                pending.push((name.clone(), m.body.clone()));
            }
        }
        collect_enums(&body, &mut pending);
    }
    let mut consts: Consts = HashMap::new();
    for (i, c) in MonsterClass::ALL.iter().enumerate() {
        consts.insert(c.c_name().to_string(), i as i64 + 1);
    }
    for c in ObjectClass::ALL {
        consts.insert(c.c_name().to_string(), c.c_index());
    }
    consts.insert("NON_PM".into(), -1);
    loop {
        let before = pending.len();
        pending.retain(|(name, body)| match expr::eval(body, &consts) {
            Ok(v) => {
                consts.insert(name.clone(), v);
                false
            }
            Err(_) => true,
        });
        if pending.len() == before {
            break;
        }
    }
    Ok(consts)
}

/// Turns `enum x { A = 1, B, C = A + 3 };` into `(name, value-expression)` pairs.
fn collect_enums(toks: &[Tok], out: &mut Vec<(String, Vec<Tok>)>) {
    let mut i = 0;
    while i < toks.len() {
        if toks[i].ident() == Some("enum") {
            let mut j = i + 1;
            while j < toks.len() && !toks[j].is_punct("{") && !toks[j].is_punct(";") {
                j += 1;
            }
            if j < toks.len() && toks[j].is_punct("{") {
                let (items, end) = cpp::split_group(toks, j);
                let mut prev: Option<String> = None;
                for item in items {
                    let Some(name) = item.first().and_then(|t| t.ident()) else { continue };
                    let value = if item.get(1).is_some_and(|t| t.is_punct("=")) {
                        item[2..].to_vec()
                    } else if let Some(p) = &prev {
                        vec![Tok::Ident(p.clone()), Tok::Punct("+".into()), Tok::Num(1)]
                    } else {
                        vec![Tok::Num(0)]
                    };
                    out.push((name.to_string(), value));
                    prev = Some(name.to_string());
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
}

/// Splits a bitmask into named flags. Each flag owns the bits of its mask
/// not covered by smaller flags in the same set, so composites such as
/// `M1_NOLIMBS` (which includes `M1_NOHANDS`) decompose correctly.
pub(crate) fn decompose<T: Copy>(value: i64, table: &[(T, i64)]) -> Result<Vec<T>, String> {
    let owned: Vec<(T, i64)> = table
        .iter()
        .map(|&(f, mask)| {
            let sub: i64 = table
                .iter()
                .filter(|(_, m)| *m != mask && (m & mask) == *m)
                .fold(0, |acc, (_, m)| acc | m);
            (f, mask & !sub)
        })
        .collect();
    let mut flags = Vec::new();
    let mut covered = 0;
    for &(f, bits) in &owned {
        if bits != 0 && (value & bits) == bits {
            flags.push(f);
            covered |= bits;
        }
    }
    if value & !covered != 0 {
        return Err(format!("unexplained bits {:#x} in {value:#x}", value & !covered));
    }
    Ok(flags)
}

/// `(variant, value)` for every variant whose C name is a known constant.
pub(crate) fn flag_table<T: Copy>(all: &[T], name: impl Fn(T) -> &'static str, consts: &Consts, prefix: &str) -> Vec<(T, i64)> {
    all.iter()
        .filter(|f| name(**f).starts_with(prefix))
        .filter_map(|&f| consts.get(name(f)).map(|&v| (f, v)))
        .collect()
}

pub(crate) fn int(toks: &[Tok], consts: &Consts) -> Result<i64, String> {
    expr::eval(toks, consts)
}

pub(crate) fn int32(toks: &[Tok], consts: &Consts) -> Result<i32, String> {
    int(toks, consts).map(|v| v as i32)
}

/// Single identifier, if `toks` is one (ignoring surrounding parens).
pub(crate) fn ident(toks: &[Tok]) -> Option<&str> {
    match expr::strip_parens(toks) {
        [t] => t.ident(),
        _ => None,
    }
}

pub(crate) fn color(toks: &[Tok], consts: &Consts) -> Result<crate::Color, String> {
    let v = int(toks, consts)?;
    crate::Color::from_index(v).ok_or_else(|| format!("bad color {v}"))
}
