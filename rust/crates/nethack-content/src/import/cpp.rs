//! Just enough of a C preprocessor to read NetHack's X-macro tables:
//! comments, line continuations, `#if`/`#ifdef` chains, object- and
//! function-like `#define` with argument pre-expansion, `#`, and `##`.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Ident(String),
    Num(i64),
    Str(String),
    Char(i64),
    Punct(String),
}

impl Tok {
    pub fn is_punct(&self, p: &str) -> bool {
        matches!(self, Tok::Punct(q) if q == p)
    }

    pub fn ident(&self) -> Option<&str> {
        match self {
            Tok::Ident(s) => Some(s),
            _ => None,
        }
    }

    fn text(&self) -> String {
        match self {
            Tok::Ident(s) | Tok::Punct(s) => s.clone(),
            Tok::Num(n) => n.to_string(),
            Tok::Str(s) => format!("{s:?}"),
            Tok::Char(c) => format!("'\\{c:o}'"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Macro {
    pub params: Option<Vec<String>>,
    pub body: Vec<Tok>,
}

pub type Error = String;

pub fn strip_comments(src: &str) -> String {
    let b: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == '/' && b.get(i + 1) == Some(&'*') {
            i += 2;
            while i < b.len() && !(b[i] == '*' && b.get(i + 1) == Some(&'/')) {
                if b[i] == '\n' {
                    out.push('\n');
                }
                i += 1;
            }
            i += 2;
            out.push(' ');
        } else if c == '/' && b.get(i + 1) == Some(&'/') {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
        } else if c == '"' || c == '\'' {
            out.push(c);
            i += 1;
            while i < b.len() && b[i] != c {
                if b[i] == '\\' && i + 1 < b.len() {
                    out.push(b[i]);
                    i += 1;
                }
                out.push(b[i]);
                i += 1;
            }
            if i < b.len() {
                out.push(c);
            }
            i += 1;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

pub fn lex(src: &str) -> Result<Vec<Tok>, Error> {
    let b: Vec<char> = src.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_alphabetic() || c == '_' {
            let s = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == '_') {
                i += 1;
            }
            toks.push(Tok::Ident(b[s..i].iter().collect()));
        } else if c.is_ascii_digit() {
            let s = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric()) {
                i += 1;
            }
            let raw: String = b[s..i].iter().collect();
            let digits = raw.trim_end_matches(['L', 'l', 'U', 'u']);
            let n = if let Some(h) = digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0X")) {
                i64::from_str_radix(h, 16)
            } else if digits.len() > 1 && digits.starts_with('0') {
                i64::from_str_radix(&digits[1..], 8)
            } else {
                digits.parse()
            }
            .map_err(|e| format!("bad number {raw}: {e}"))?;
            toks.push(Tok::Num(n));
        } else if c == '"' {
            i += 1;
            let mut s = String::new();
            while i < b.len() && b[i] != '"' {
                if b[i] == '\\' {
                    i += 1;
                    let (ch, used) = unescape(&b[i..]);
                    s.push(char::from_u32(ch as u32).unwrap_or('?'));
                    i += used;
                } else {
                    s.push(b[i]);
                    i += 1;
                }
            }
            i += 1;
            toks.push(Tok::Str(s));
        } else if c == '\'' {
            i += 1;
            let v = if b[i] == '\\' {
                i += 1;
                let (ch, used) = unescape(&b[i..]);
                i += used;
                ch
            } else {
                let v = b[i] as i64;
                i += 1;
                v
            };
            i += 1;
            toks.push(Tok::Char(v));
        } else {
            const THREE: [&str; 2] = ["<<=", ">>="];
            const TWO: [&str; 12] = ["##", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "->", "++", "--"];
            let rest: String = b[i..(i + 3).min(b.len())].iter().collect();
            if let Some(p) = THREE.iter().find(|p| rest.starts_with(**p)) {
                toks.push(Tok::Punct(p.to_string()));
                i += 3;
            } else if let Some(p) = TWO.iter().find(|p| rest.starts_with(**p)) {
                toks.push(Tok::Punct(p.to_string()));
                i += 2;
            } else {
                toks.push(Tok::Punct(c.to_string()));
                i += 1;
            }
        }
    }
    Ok(toks)
}

fn unescape(s: &[char]) -> (i64, usize) {
    match s.first() {
        Some('n') => (10, 1),
        Some('t') => (9, 1),
        Some('0'..='7') => {
            let mut v = 0i64;
            let mut n = 0;
            while n < 3 && n < s.len() && ('0'..='7').contains(&s[n]) {
                v = v * 8 + (s[n] as i64 - '0' as i64);
                n += 1;
            }
            (v, n)
        }
        Some(c) => (*c as i64, 1),
        None => (0, 0),
    }
}

/// Result of preprocessing one file.
#[derive(Debug, Default)]
pub struct Preprocessed {
    /// Non-directive text from active regions, macro-expanded.
    pub tokens: Vec<Tok>,
    pub macros: HashMap<String, Macro>,
}

pub struct Preprocessor {
    pub macros: HashMap<String, Macro>,
    /// Names whose `#define` is ignored so their invocations survive
    /// expansion as structural calls.
    pub keep: HashSet<String>,
}

impl Preprocessor {
    pub fn new(defined: &[&str], keep: &[&str]) -> Preprocessor {
        let mut macros = HashMap::new();
        for d in defined {
            macros.insert(d.to_string(), Macro { params: None, body: vec![Tok::Num(1)] });
        }
        Preprocessor { macros, keep: keep.iter().map(|s| s.to_string()).collect() }
    }

    pub fn run(&mut self, src: &str) -> Result<Vec<Tok>, Error> {
        let text = strip_comments(src).replace("\\\r\n", " ").replace("\\\n", " ");
        // Each element: (taking_this_branch, some_branch_taken, parent_active)
        let mut stack: Vec<(bool, bool, bool)> = Vec::new();
        let mut body = String::new();
        let mut out = Vec::new();
        let active = |s: &Vec<(bool, bool, bool)>| s.last().map_or(true, |t| t.0 && t.2);
        for line in text.lines() {
            let t = line.trim_start();
            if let Some(d) = t.strip_prefix('#') {
                let d = d.trim_start();
                let (kw, rest) = d.split_at(d.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(d.len()));
                let rest = rest.trim();
                match kw {
                    "if" | "ifdef" | "ifndef" => {
                        let parent = active(&stack);
                        let cond = parent
                            && match kw {
                                "ifdef" => self.macros.contains_key(rest),
                                "ifndef" => !self.macros.contains_key(rest),
                                _ => self.eval_condition(rest)?,
                            };
                        stack.push((cond, cond, parent));
                    }
                    "elif" => {
                        let top = stack.last_mut().ok_or("#elif without #if")?;
                        let parent = top.2;
                        let taken = top.1;
                        let cond = parent && !taken && self.eval_condition(rest)?;
                        let top = stack.last_mut().unwrap();
                        top.0 = cond;
                        top.1 = taken || cond;
                    }
                    "else" => {
                        let top = stack.last_mut().ok_or("#else without #if")?;
                        top.0 = !top.1;
                        top.1 = true;
                    }
                    "endif" => {
                        stack.pop().ok_or("#endif without #if")?;
                    }
                    "define" if active(&stack) => {
                        if !body.is_empty() {
                            out.extend(self.expand(lex(&body)?));
                            body.clear();
                        }
                        self.define(rest)?;
                    }
                    "undef" if active(&stack) => {
                        if !body.is_empty() {
                            out.extend(self.expand(lex(&body)?));
                            body.clear();
                        }
                        self.macros.remove(rest);
                    }
                    _ => {}
                }
            } else if active(&stack) {
                body.push_str(line);
                body.push('\n');
            }
        }
        out.extend(self.expand(lex(&body)?));
        Ok(out)
    }

    fn define(&mut self, rest: &str) -> Result<(), Error> {
        let name_end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
        let name = &rest[..name_end];
        if self.keep.contains(name) {
            return Ok(());
        }
        let after = &rest[name_end..];
        let m = if let Some(p) = after.strip_prefix('(') {
            let close = p.find(')').ok_or("unterminated macro params")?;
            let params = p[..close]
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            Macro { params: Some(params), body: lex(&p[close + 1..])? }
        } else {
            Macro { params: None, body: lex(after)? }
        };
        self.macros.insert(name.to_string(), m);
        Ok(())
    }

    fn eval_condition(&self, expr: &str) -> Result<bool, Error> {
        let toks = lex(expr)?;
        let mut resolved = Vec::new();
        let mut i = 0;
        while i < toks.len() {
            if toks[i].ident() == Some("defined") {
                let (name, used) = if toks.get(i + 1).is_some_and(|t| t.is_punct("(")) {
                    (toks.get(i + 2).and_then(|t| t.ident()).unwrap_or(""), 4)
                } else {
                    (toks.get(i + 1).and_then(|t| t.ident()).unwrap_or(""), 2)
                };
                resolved.push(Tok::Num(self.macros.contains_key(name) as i64));
                i += used;
            } else {
                resolved.push(toks[i].clone());
                i += 1;
            }
        }
        let expanded = self.expand(resolved);
        let consts = HashMap::new();
        Ok(crate::import::expr::eval_lenient(&expanded, &consts) != 0)
    }

    pub fn expand(&self, toks: Vec<Tok>) -> Vec<Tok> {
        let empty: Rc<BTreeSet<String>> = Rc::new(BTreeSet::new());
        let input = toks.into_iter().map(|t| (t, empty.clone())).collect();
        self.expand_ptoks(input).into_iter().map(|(t, _)| t).collect()
    }

    fn expand_ptoks(&self, input: Vec<(Tok, Rc<BTreeSet<String>>)>) -> Vec<(Tok, Rc<BTreeSet<String>>)> {
        let mut stack: Vec<_> = input.into_iter().rev().collect();
        let mut out = Vec::new();
        while let Some((tok, hide)) = stack.pop() {
            let name = match &tok {
                Tok::Ident(n) if !hide.contains(n) => n.clone(),
                _ => {
                    out.push((tok, hide));
                    continue;
                }
            };
            let Some(m) = self.macros.get(&name) else {
                out.push((tok, hide));
                continue;
            };
            let mut new_hide = (*hide).clone();
            new_hide.insert(name.clone());
            let new_hide = Rc::new(new_hide);
            match &m.params {
                None => {
                    for t in m.body.iter().rev() {
                        stack.push((t.clone(), new_hide.clone()));
                    }
                }
                Some(params) => {
                    if !stack.last().is_some_and(|(t, _)| t.is_punct("(")) {
                        out.push((tok, hide));
                        continue;
                    }
                    stack.pop();
                    let mut args: Vec<Vec<(Tok, Rc<BTreeSet<String>>)>> = vec![Vec::new()];
                    let mut depth = 0;
                    while let Some((t, h)) = stack.pop() {
                        if t.is_punct("(") {
                            depth += 1;
                        } else if t.is_punct(")") {
                            if depth == 0 {
                                break;
                            }
                            depth -= 1;
                        } else if t.is_punct(",") && depth == 0 {
                            args.push(Vec::new());
                            continue;
                        }
                        args.last_mut().unwrap().push((t, h));
                    }
                    if params.is_empty() && args.len() == 1 && args[0].is_empty() {
                        args.clear();
                    }
                    let raw: Vec<Vec<Tok>> = args.iter().map(|a| a.iter().map(|(t, _)| t.clone()).collect()).collect();
                    let expanded: Vec<Vec<Tok>> =
                        args.into_iter().map(|a| self.expand_ptoks(a).into_iter().map(|(t, _)| t).collect()).collect();
                    let param_index = |s: &str| params.iter().position(|p| p == s);
                    let mut result: Vec<Tok> = Vec::new();
                    let body = &m.body;
                    let mut j = 0;
                    while j < body.len() {
                        let t = &body[j];
                        if t.is_punct("#") {
                            if let Some(pi) = body.get(j + 1).and_then(|n| n.ident()).and_then(param_index) {
                                let text: Vec<String> = raw.get(pi).map(|a| a.iter().map(Tok::text).collect()).unwrap_or_default();
                                result.push(Tok::Str(text.join(" ")));
                                j += 2;
                                continue;
                            }
                        }
                        if body.get(j + 1).is_some_and(|n| n.is_punct("##")) {
                            let left = t.ident().and_then(param_index).map(|pi| raw.get(pi).cloned().unwrap_or_default()).unwrap_or_else(|| vec![t.clone()]);
                            let r = &body[j + 2];
                            let right = r.ident().and_then(param_index).map(|pi| raw.get(pi).cloned().unwrap_or_default()).unwrap_or_else(|| vec![r.clone()]);
                            let pasted = format!(
                                "{}{}",
                                left.iter().map(Tok::text).collect::<String>(),
                                right.iter().map(Tok::text).collect::<String>()
                            );
                            result.extend(lex(&pasted).unwrap_or_default());
                            j += 3;
                            continue;
                        }
                        match t.ident().and_then(param_index) {
                            Some(pi) => result.extend(expanded.get(pi).cloned().unwrap_or_default()),
                            None => result.push(t.clone()),
                        }
                        j += 1;
                    }
                    for t in result.into_iter().rev() {
                        stack.push((t, new_hide.clone()));
                    }
                }
            }
        }
        out
    }
}

/// A top-level `NAME(args...)` found in a token stream.
#[derive(Debug, Clone)]
pub struct Call {
    pub name: String,
    pub args: Vec<Vec<Tok>>,
}

/// Find every top-level `IDENT ( ... )` in `toks`, ignoring separators.
pub fn top_level_calls(toks: &[Tok]) -> Vec<Call> {
    let mut calls = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if let (Some(name), true) = (toks[i].ident(), toks.get(i + 1).is_some_and(|t| t.is_punct("("))) {
            let (args, end) = split_group(toks, i + 1);
            calls.push(Call { name: name.to_string(), args });
            i = end;
        } else {
            i += 1;
        }
    }
    calls
}

/// `toks[open]` is `(` or `{`. Returns the comma-separated contents and
/// the index after the closing bracket.
pub fn split_group(toks: &[Tok], open: usize) -> (Vec<Vec<Tok>>, usize) {
    let mut args = vec![Vec::new()];
    let mut depth = 0;
    let mut i = open + 1;
    while i < toks.len() {
        let t = &toks[i];
        if t.is_punct("(") || t.is_punct("{") {
            depth += 1;
        } else if t.is_punct(")") || t.is_punct("}") {
            if depth == 0 {
                break;
            }
            depth -= 1;
        } else if t.is_punct(",") && depth == 0 {
            args.push(Vec::new());
            i += 1;
            continue;
        }
        args.last_mut().unwrap().push(t.clone());
        i += 1;
    }
    if args.last().is_some_and(|a| a.is_empty()) {
        args.pop();
    }
    (args, i + 1)
}

/// `NAME(args)` if `toks` is exactly one call.
pub fn as_call(toks: &[Tok]) -> Option<Call> {
    let name = toks.first()?.ident()?;
    if !toks.get(1)?.is_punct("(") {
        return None;
    }
    let (args, end) = split_group(toks, 1);
    (end == toks.len()).then(|| Call { name: name.to_string(), args })
}

/// Contents of `{ ... }` if `toks` is exactly one brace group.
pub fn as_brace(toks: &[Tok]) -> Option<Vec<Vec<Tok>>> {
    if !toks.first()?.is_punct("{") {
        return None;
    }
    let (items, end) = split_group(toks, 0);
    (end == toks.len()).then_some(items)
}

/// Concatenated string literal, `None` for a null pointer (`0`, `(char *) 0`).
pub fn as_string(toks: &[Tok]) -> Result<Option<String>, Error> {
    if toks.iter().all(|t| matches!(t, Tok::Str(_))) && !toks.is_empty() {
        return Ok(Some(toks.iter().map(|t| if let Tok::Str(s) = t { s.as_str() } else { "" }).collect()));
    }
    if toks.last().is_some_and(|t| *t == Tok::Num(0)) {
        return Ok(None);
    }
    Err(format!("expected string, found {toks:?}"))
}
