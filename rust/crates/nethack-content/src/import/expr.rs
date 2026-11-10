//! Integer constant expressions over C tokens.

use std::collections::HashMap;

use super::cpp::Tok;

pub type Consts = HashMap<String, i64>;

const TYPE_WORDS: &[&str] = &[
    "char", "int", "long", "short", "unsigned", "signed", "const", "schar", "uchar", "xint16", "xint8",
    "boolean", "genericptr_t",
];

pub fn eval(toks: &[Tok], consts: &Consts) -> Result<i64, String> {
    let mut p = Parser { toks, pos: 0, consts, lenient: false };
    let v = p.ternary()?;
    if p.pos != toks.len() {
        return Err(format!("trailing tokens in {toks:?}"));
    }
    Ok(v)
}

/// Unknown identifiers evaluate to 0, as in `#if`.
pub fn eval_lenient(toks: &[Tok], consts: &Consts) -> i64 {
    let mut p = Parser { toks, pos: 0, consts, lenient: true };
    p.ternary().unwrap_or(0)
}

struct Parser<'a> {
    toks: &'a [Tok],
    pos: usize,
    consts: &'a Consts,
    lenient: bool,
}

impl Parser<'_> {
    fn peek_punct(&self) -> Option<&str> {
        match self.toks.get(self.pos) {
            Some(Tok::Punct(p)) => Some(p.as_str()),
            _ => None,
        }
    }

    fn eat(&mut self, p: &str) -> bool {
        if self.peek_punct() == Some(p) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn ternary(&mut self) -> Result<i64, String> {
        let c = self.binary(0)?;
        if self.eat("?") {
            let a = self.ternary()?;
            if !self.eat(":") {
                return Err("expected ':'".into());
            }
            let b = self.ternary()?;
            return Ok(if c != 0 { a } else { b });
        }
        Ok(c)
    }

    fn binary(&mut self, min_prec: u8) -> Result<i64, String> {
        let mut lhs = self.unary()?;
        loop {
            let Some(op) = self.peek_punct().map(str::to_string) else { break };
            let prec = match op.as_str() {
                "||" => 1,
                "&&" => 2,
                "|" => 3,
                "^" => 4,
                "&" => 5,
                "==" | "!=" => 6,
                "<" | ">" | "<=" | ">=" => 7,
                "<<" | ">>" => 8,
                "+" | "-" => 9,
                "*" | "/" | "%" => 10,
                _ => break,
            };
            if prec < min_prec {
                break;
            }
            self.pos += 1;
            let rhs = self.binary(prec + 1)?;
            lhs = match op.as_str() {
                "||" => (lhs != 0 || rhs != 0) as i64,
                "&&" => (lhs != 0 && rhs != 0) as i64,
                "|" => lhs | rhs,
                "^" => lhs ^ rhs,
                "&" => lhs & rhs,
                "==" => (lhs == rhs) as i64,
                "!=" => (lhs != rhs) as i64,
                "<" => (lhs < rhs) as i64,
                ">" => (lhs > rhs) as i64,
                "<=" => (lhs <= rhs) as i64,
                ">=" => (lhs >= rhs) as i64,
                "<<" => lhs << rhs,
                ">>" => lhs >> rhs,
                "+" => lhs + rhs,
                "-" => lhs - rhs,
                "*" => lhs * rhs,
                "/" => {
                    if rhs == 0 {
                        return Err("division by zero".into());
                    }
                    lhs / rhs
                }
                "%" => {
                    if rhs == 0 {
                        return Err("division by zero".into());
                    }
                    lhs % rhs
                }
                _ => unreachable!(),
            };
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> Result<i64, String> {
        if self.eat("-") {
            return Ok(-self.unary()?);
        }
        if self.eat("+") {
            return self.unary();
        }
        if self.eat("!") {
            return Ok((self.unary()? == 0) as i64);
        }
        if self.eat("~") {
            return Ok(!self.unary()?);
        }
        if self.peek_punct() == Some("(") && self.is_cast() {
            while !self.eat(")") {
                self.pos += 1;
            }
            return self.unary();
        }
        self.primary()
    }

    fn is_cast(&self) -> bool {
        let mut i = self.pos + 1;
        let mut saw_type = false;
        while let Some(t) = self.toks.get(i) {
            match t {
                Tok::Ident(s) if TYPE_WORDS.contains(&s.as_str()) => saw_type = true,
                Tok::Punct(p) if p == "*" => {}
                Tok::Punct(p) if p == ")" => return saw_type,
                _ => return false,
            }
            i += 1;
        }
        false
    }

    fn primary(&mut self) -> Result<i64, String> {
        let t = self.toks.get(self.pos).cloned().ok_or("unexpected end of expression")?;
        self.pos += 1;
        match t {
            Tok::Num(n) | Tok::Char(n) => Ok(n),
            Tok::Punct(p) if p == "(" => {
                let v = self.ternary()?;
                if !self.eat(")") {
                    return Err("expected ')'".into());
                }
                Ok(v)
            }
            Tok::Ident(name) => {
                if self.peek_punct() == Some("(") {
                    return Err(format!("unexpanded macro call {name}"));
                }
                match self.consts.get(&name) {
                    Some(v) => Ok(*v),
                    None if self.lenient => Ok(0),
                    None => Err(format!("unknown constant {name}")),
                }
            }
            other => Err(format!("unexpected token {other:?}")),
        }
    }
}

/// Identifiers OR'd together in a flag expression (`M1_FLY | M1_SWIM`), or
/// `None` if the expression is something else.
pub fn or_terms(toks: &[Tok]) -> Vec<&Tok> {
    let inner = strip_parens(toks);
    inner.split(|t| t.is_punct("|")).filter_map(|s| strip_parens(s).first()).collect()
}

pub fn strip_parens(toks: &[Tok]) -> &[Tok] {
    let mut t = toks;
    while t.len() >= 2 && t[0].is_punct("(") && t[t.len() - 1].is_punct(")") {
        // only strip if the parens enclose everything
        let mut depth = 0;
        let mut encloses = true;
        for (i, tok) in t.iter().enumerate() {
            if tok.is_punct("(") {
                depth += 1;
            } else if tok.is_punct(")") {
                depth -= 1;
                if depth == 0 && i != t.len() - 1 {
                    encloses = false;
                    break;
                }
            }
        }
        if !encloses {
            break;
        }
        t = &t[1..t.len() - 1];
    }
    t
}
