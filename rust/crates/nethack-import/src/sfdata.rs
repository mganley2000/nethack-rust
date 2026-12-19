//! The exportascii layout: field order from vanilla's generated readers
//! (`sfdata.txt`) and a reader that fills generic records from the lines.
//!
//! An exportascii file is one value per line, `counter|value`, with no
//! field names; each struct is read field by field in the order its
//! `sfi_x_*` function reads it.

use std::collections::HashMap;

use crate::ImportError;

/// Loop bounds used in the generated readers. The counts that depend on
/// the object and monster tables come from the catalog instead.
fn loop_bound(expr: &str) -> Option<usize> {
    Some(match expr {
        "A_MAX" => 6,
        "text_states" => 3,
        "FCSIZ" => 21 + 80,
        "BILLSZ" => 200,
        "(MAXNROFROOMS + 1) * 2" => 82,
        "MAX_SUBROOMS" => 24,
        "MTSZ" => 4,
        "CONVERT" => 2,
        "P_NUM_SKILLS" => 38,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Prim {
    /// Any signed or unsigned number written in decimal.
    Num,
    /// `coordxy` and `xint16`, written as unsigned shorts.
    Short16,
    Bool,
    /// Pointers only record whether they were set.
    Ptr,
    /// A character array on one line.
    Chars,
    /// `union any`: six numbers.
    Any,
    /// `yyyymmddhhmmss`.
    Time,
}

#[derive(Debug, Clone)]
enum Field {
    Prim { name: String, prim: Prim },
    Nested { name: String, ty: String },
    Loop { count: usize, field: Box<Field> },
}

impl Field {
    fn name(&self) -> &str {
        match self {
            Field::Prim { name, .. } | Field::Nested { name, .. } => name,
            Field::Loop { field, .. } => field.name(),
        }
    }
}

/// Every struct's fields in read order.
pub struct Schema {
    structs: HashMap<String, Vec<Field>>,
}

impl Schema {
    pub fn vanilla() -> Schema {
        Schema::parse(include_str!("sfdata.txt")).expect("sfdata.txt parses")
    }

    fn parse(text: &str) -> Result<Schema, String> {
        let mut structs: HashMap<String, Vec<Field>> = HashMap::new();
        let mut current: Option<String> = None;
        let mut pending_loop: Option<usize> = None;
        for line in text.lines() {
            let t = line.trim();
            if let Some(name) = line.strip_prefix("sfi_x_").and_then(|r| r.strip_suffix('(')) {
                current = Some(name.to_string());
                structs.insert(name.to_string(), Vec::new());
                continue;
            }
            let Some(cur) = current.as_ref() else { continue };
            if t.starts_with("for (") {
                let bound = t.split('<').nth(1).and_then(|r| r.split(';').next()).map(str::trim).ok_or(format!("bad loop: {t}"))?;
                pending_loop = Some(loop_bound(bound).ok_or(format!("unknown loop bound {bound}"))?);
                continue;
            }
            let Some(rest) = t.strip_prefix("sfi_") else { continue };
            let (func, args) = rest.split_once('(').ok_or(format!("bad read: {t}"))?;
            let name = args.split('"').nth(1).ok_or(format!("unnamed field: {t}"))?.to_string();
            let field = match func.strip_prefix("x_") {
                Some(ty) => Field::Nested { name, ty: ty.to_string() },
                None => {
                    let prim = match func {
                        "coordxy" | "xint16" => Prim::Short16,
                        "boolean" => Prim::Bool,
                        "genericptr" => Prim::Ptr,
                        "char" => Prim::Chars,
                        "any" => Prim::Any,
                        "time_t" => Prim::Time,
                        "aligntyp" | "bitfield" | "int" | "long" | "schar" | "short" | "size_t" | "uchar" | "ulong"
                        | "unsigned" | "ushort" | "xint8" => Prim::Num,
                        other => return Err(format!("unknown field type {other}")),
                    };
                    Field::Prim { name, prim }
                }
            };
            let field = match pending_loop.take() {
                Some(count) => Field::Loop { count, field: Box::new(field) },
                None => field,
            };
            structs.get_mut(cur).expect("current struct").push(field);
        }
        Ok(Schema { structs })
    }

    #[cfg(test)]
    pub fn field_names(&self, ty: &str) -> Vec<String> {
        self.structs.get(ty).map(|f| f.iter().map(|x| x.name().to_string()).collect()).unwrap_or_default()
    }
}

/// One field's value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Num(i64),
    Bool(bool),
    Ptr(bool),
    Chars(Vec<u8>),
    Any([i64; 6]),
    Time(String),
    Rec(Record),
    List(Vec<Value>),
}

impl Value {
    pub fn num(&self) -> i64 {
        match self {
            Value::Num(n) => *n,
            Value::Bool(b) | Value::Ptr(b) => *b as i64,
            _ => 0,
        }
    }
}

/// A struct read from the file, fields by name.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Record {
    pub fields: Vec<(String, Value)>,
}

impl Record {
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.fields.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }

    /// A number, boolean, or pointer-was-set as an integer; 0 if absent.
    pub fn n(&self, name: &str) -> i64 {
        self.get(name).map_or(0, Value::num)
    }

    pub fn flag(&self, name: &str) -> bool {
        self.n(name) != 0
    }

    pub fn rec(&self, name: &str) -> &Record {
        static EMPTY: Record = Record { fields: Vec::new() };
        match self.get(name) {
            Some(Value::Rec(r)) => r,
            _ => &EMPTY,
        }
    }

    pub fn list(&self, name: &str) -> &[Value] {
        match self.get(name) {
            Some(Value::List(v)) => v,
            _ => &[],
        }
    }

    /// A character array up to its first NUL.
    pub fn text(&self, name: &str) -> String {
        match self.get(name) {
            Some(Value::Chars(b)) => c_string(b),
            _ => String::new(),
        }
    }
}

pub fn c_string(b: &[u8]) -> String {
    let end = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}

/// Walks the lines of an exportascii file.
pub struct Reader<'a> {
    lines: std::str::Lines<'a>,
    line_no: usize,
    schema: &'a Schema,
}

impl<'a> Reader<'a> {
    pub fn new(text: &'a str, schema: &'a Schema) -> Reader<'a> {
        Reader { lines: text.lines(), line_no: 0, schema }
    }

    pub fn at_end(&self) -> bool {
        self.lines.clone().all(|l| l.trim().is_empty())
    }

    fn err(&self, what: impl std::fmt::Display) -> ImportError {
        ImportError::Format(format!("line {}: {what}", self.line_no))
    }

    /// The next value, after the record counter.
    fn field(&mut self) -> Result<&'a str, ImportError> {
        let line = self.lines.next().ok_or_else(|| ImportError::Format(format!("file ends after line {}", self.line_no)))?;
        self.line_no += 1;
        let line = line.strip_suffix('\r').unwrap_or(line);
        Ok(line.split_once('|').map_or(line, |(_, v)| v))
    }

    pub fn num(&mut self) -> Result<i64, ImportError> {
        let s = self.field()?.trim();
        s.parse::<i64>().or_else(|_| s.parse::<u64>().map(|u| u as i64)).map_err(|_| self.err(format!("expected a number, found {s:?}")))
    }

    pub fn short16(&mut self) -> Result<i64, ImportError> {
        Ok(self.num()? as u16 as i16 as i64)
    }

    pub fn boolean(&mut self) -> Result<bool, ImportError> {
        Ok(!self.field()?.trim().eq_ignore_ascii_case("false"))
    }

    pub fn chars(&mut self) -> Result<Vec<u8>, ImportError> {
        let s = self.field()?.as_bytes();
        let mut out = Vec::with_capacity(s.len());
        let mut i = 0;
        while i < s.len() {
            if s[i] == b'\\' && i + 3 < s.len() && s[i + 1..i + 4].iter().all(u8::is_ascii_digit) {
                let n = (s[i + 1] - b'0') as u32 * 100 + (s[i + 2] - b'0') as u32 * 10 + (s[i + 3] - b'0') as u32;
                out.push(n as u8);
                i += 4;
            } else {
                out.push(s[i]);
                i += 1;
            }
        }
        Ok(out)
    }

    pub fn text(&mut self) -> Result<String, ImportError> {
        Ok(c_string(&self.chars()?))
    }

    /// One struct, by its `sfi_x_*` name.
    pub fn record(&mut self, ty: &str) -> Result<Record, ImportError> {
        let schema = self.schema;
        let fields = schema.structs.get(ty).ok_or_else(|| self.err(format!("no layout for struct {ty}")))?;
        let mut rec = Record { fields: Vec::with_capacity(fields.len()) };
        for f in fields {
            let v = self.value(f).map_err(|e| match e {
                ImportError::Format(m) => ImportError::Format(format!("{m} (in {ty}.{})", f.name())),
                e => e,
            })?;
            rec.fields.push((f.name().to_string(), v));
        }
        Ok(rec)
    }

    fn value(&mut self, f: &Field) -> Result<Value, ImportError> {
        Ok(match f {
            Field::Prim { prim, .. } => match prim {
                Prim::Num => Value::Num(self.num()?),
                Prim::Short16 => Value::Num(self.short16()?),
                Prim::Bool => Value::Bool(self.boolean()?),
                Prim::Ptr => Value::Ptr(self.num()? != 0),
                Prim::Chars => Value::Chars(self.chars()?),
                Prim::Time => Value::Time(self.field()?.to_string()),
                Prim::Any => {
                    // `a_void` is written in hex, then the integer members.
                    let mut a = [0; 6];
                    let hex = self.field()?.trim();
                    a[0] = u64::from_str_radix(hex, 16).map_err(|_| self.err(format!("expected hex, found {hex:?}")))? as i64;
                    for x in a.iter_mut().skip(1) {
                        *x = self.num()?;
                    }
                    Value::Any(a)
                }
            },
            Field::Nested { ty, .. } => Value::Rec(self.record(ty)?),
            Field::Loop { count, field } => Value::List((0..*count).map(|_| self.value(field)).collect::<Result<_, _>>()?),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_has_every_struct_the_restore_sequence_reads() {
        let s = Schema::vanilla();
        for ty in [
            "version_info", "rm", "obj", "monst", "you", "trap", "stairway", "mkroom", "engr", "fe", "ls_t", "context_info",
            "flag", "dungeon", "branch", "linfo", "s_level", "q_score", "spell", "arti_info", "objclass", "fruit", "kinfo",
            "mvitals", "cemetery", "dest_area", "levelflags", "damage", "nhrect", "bubble", "nhcoord", "gamelog_line",
            "dgn_topology", "d_level", "mapseen_feat", "mapseen_flags", "mapseen_rooms", "edog", "eshk", "epri", "emin", "egd",
            "ebones",
        ] {
            assert!(!s.field_names(ty).is_empty(), "missing {ty}");
        }
        assert_eq!(s.field_names("version_info"), ["incarnation", "feature_set", "entity_count"]);
    }

    #[test]
    fn escapes_and_short_values_decode() {
        let s = Schema::vanilla();
        let mut r = Reader::new("0000001|Agent\\000Mon\n0000002|65535\n0000003|false\n", &s);
        assert_eq!(r.text().unwrap(), "Agent");
        assert_eq!(r.short16().unwrap(), -1);
        assert!(!r.boolean().unwrap());
        assert!(r.at_end());
    }
}
