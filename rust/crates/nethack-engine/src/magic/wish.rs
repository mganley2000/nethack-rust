//! Turning wish text into an object (`readobjnam()` in `src/objnam.c`,
//! `makewish()` in `src/zap.c`).

use nethack_content::{ArtifactKind, ObjectClass, ObjectKind};

use crate::entity::Buc;
use crate::game::Game;

#[derive(Debug, Clone, PartialEq)]
struct Wish {
    kind: ObjectKind,
    quantity: i32,
    buc: Option<Buc>,
    /// Requested enchantment, if any (`+2`, `-1`).
    spe: Option<i32>,
    proof: bool,
    poisoned: bool,
    artifact: Option<ArtifactKind>,
}

const CLASS_PREFIXES: &[(&str, ObjectClass)] = &[
    ("potions of ", ObjectClass::Potion),
    ("potion of ", ObjectClass::Potion),
    ("scrolls of ", ObjectClass::Scroll),
    ("scroll of ", ObjectClass::Scroll),
    ("wands of ", ObjectClass::Wand),
    ("wand of ", ObjectClass::Wand),
    ("rings of ", ObjectClass::Ring),
    ("ring of ", ObjectClass::Ring),
    ("spellbooks of ", ObjectClass::Spbook),
    ("spellbook of ", ObjectClass::Spbook),
];

/// Undo the common English plurals NetHack names use.
fn singular(s: &str) -> String {
    if let Some((head, tail)) = s.split_once(" of ") {
        return format!("{} of {tail}", singular(head));
    }
    for (p, sg) in [("knives", "knife"), ("staves", "staff"), ("teeth", "tooth"), ("feet", "foot"), ("men", "man")] {
        if let Some(stem) = s.strip_suffix(p) {
            return format!("{stem}{sg}");
        }
    }
    if let Some(stem) = s.strip_suffix("ies") {
        return format!("{stem}y");
    }
    for suffix in ["ches", "shes", "sses", "xes"] {
        if s.ends_with(suffix) {
            return s[..s.len() - 2].to_string();
        }
    }
    s.strip_suffix('s').unwrap_or(s).to_string()
}

impl Game {
    fn class_object_named(&self, class: ObjectClass, name: &str) -> Option<ObjectKind> {
        self.cat.objects_of_class(class).find(|k| self.cat.object(*k).name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(name)))
    }

    /// The object type a name refers to, by real name or by appearance.
    pub(crate) fn object_for_name(&self, name: &str) -> Option<ObjectKind> {
        for (prefix, class) in CLASS_PREFIXES {
            if let Some(rest) = name.strip_prefix(prefix) {
                return self.class_object_named(*class, rest);
            }
        }
        let exact = self
            .cat
            .object_kinds()
            .filter(|k| !self.cat.object(*k).is_generic())
            .find(|k| self.cat.object(*k).name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(name)));
        if exact.is_some() {
            return exact;
        }
        // Appearances: "bubbly potion", "scroll labeled FOO", "oak wand".
        for k in self.cat.object_kinds() {
            let def = self.cat.object(k);
            let Some(desc) = self.w.discoveries.description(k) else { continue };
            let desc = desc.to_lowercase();
            let forms = match def.class {
                ObjectClass::Potion => vec![format!("{desc} potion")],
                ObjectClass::Scroll => vec![format!("scroll labeled {desc}"), format!("{desc} scroll")],
                ObjectClass::Wand => vec![format!("{desc} wand")],
                ObjectClass::Ring => vec![format!("{desc} ring")],
                ObjectClass::Spbook => vec![format!("{desc} spellbook")],
                ObjectClass::Amulet => vec![format!("{desc} amulet")],
                _ => vec![desc.clone()],
            };
            if forms.iter().any(|f| f == name) {
                return Some(k);
            }
        }
        None
    }

    fn parse_wish(&self, text: &str) -> Option<Wish> {
        let mut s = text.trim().to_lowercase();
        for article in ["a ", "an ", "the "] {
            if let Some(rest) = s.strip_prefix(article) {
                s = rest.to_string();
            }
        }
        let mut quantity = 0;
        if let Some((num, rest)) = s.split_once(' ') {
            if let Ok(n) = num.parse::<i32>() {
                quantity = n;
                s = rest.to_string();
            }
        }
        let (mut buc, mut spe, mut proof, mut poisoned) = (None, None, false, false);
        loop {
            let before = s.clone();
            for (word, b) in [("blessed ", Buc::Blessed), ("holy ", Buc::Blessed), ("cursed ", Buc::Cursed), ("unholy ", Buc::Cursed), ("uncursed ", Buc::Uncursed)] {
                if let Some(rest) = s.strip_prefix(word) {
                    buc = Some(b);
                    s = rest.to_string();
                }
            }
            if let Some(rest) = s.strip_prefix("poisoned ") {
                poisoned = true;
                s = rest.to_string();
            }
            for word in ["fixed ", "rustproof ", "fireproof ", "erodeproof ", "corrodeproof ", "rotproof ", "greased "] {
                if let Some(rest) = s.strip_prefix(word) {
                    proof |= word != "greased ";
                    s = rest.to_string();
                }
            }
            if s.starts_with('+') || s.starts_with('-') {
                if let Some((num, rest)) = s.split_once(' ') {
                    if let Ok(n) = num.parse::<i32>() {
                        spe = Some(n);
                        s = rest.to_string();
                    }
                }
            }
            if s == before {
                break;
            }
        }
        if s == "water" && buc.is_some() {
            return Some(Wish { kind: self.cat.object_id("POT_WATER")?, quantity, buc, spe, proof, poisoned, artifact: None });
        }
        if let Some((i, art)) = self.cat.artifacts.iter().enumerate().find(|(_, a)| {
            let n = a.name.to_lowercase();
            n == s || n.strip_prefix("the ") == Some(s.as_str())
        }) {
            let kind = self.cat.object_id(&art.base)?;
            return Some(Wish { kind, quantity: 1, buc, spe, proof, poisoned, artifact: Some(ArtifactKind(i as u16)) });
        }
        let kind = self.object_for_name(&s).or_else(|| self.object_for_name(&singular(&s)))?;
        let def = self.cat.object(kind);
        if def.no_wish || def.unique {
            return None;
        }
        Some(Wish { kind, quantity, buc, spe, proof, poisoned, artifact: None })
    }

    pub(crate) fn wish_understood(&self, text: &str) -> bool {
        self.parse_wish(text).is_some()
    }

    /// `makewish()`: make the object, within the limits a wish allows.
    pub(crate) fn grant_wish(&mut self, text: &str) {
        let Some(w) = self.parse_wish(text) else {
            self.msg("Nothing fitting that description exists in the game.");
            return;
        };
        if let Some(a) = w.artifact {
            let exists = self.w.objects.iter().any(|(_, o)| o.artifact == Some(a));
            if exists {
                self.msg("For a moment, you feel something in your hands, but it disappears!");
                return;
            }
        }
        let def = self.cat.object(w.kind).clone();
        let id = self.make_object(w.kind, true);
        let luck = self.luck();
        let generated_spe = self.obj(id).map_or(0, |o| o.spe);
        let missile = def.ammo || def.skill.as_deref().is_some_and(|s| s.contains("DART") || s.contains("SHURIKEN"));
        let small_stack = w.quantity > 1 && (w.quantity < self.rng().rnd(6) || (w.quantity <= 20 && missile));
        let o = self.obj_mut(id).expect("wished object");
        if def.mergeable && small_stack {
            o.quantity = w.quantity;
        } else if w.quantity == 1 || !def.mergeable {
            o.quantity = 1;
        }
        match w.buc {
            Some(Buc::Cursed) => o.buc = Buc::Cursed,
            Some(Buc::Uncursed) => o.buc = Buc::Uncursed,
            Some(Buc::Blessed) => o.buc = if luck >= 0 { Buc::Blessed } else { Buc::Uncursed },
            None => {}
        }
        if let Some(mut spe) = w.spe {
            let enchantable = matches!(def.class, ObjectClass::Weapon | ObjectClass::Armor) || (def.class == ObjectClass::Ring && def.charged);
            if enchantable {
                if spe > self.w.rng.rnd(5) && spe > generated_spe {
                    spe = 0;
                }
                if spe > 2 && luck < 0 {
                    spe = -spe;
                }
            } else {
                // Charges and other numbers cannot be wished higher.
                spe = spe.min(generated_spe);
            }
            if let Some(o) = self.obj_mut(id) {
                o.spe = spe;
            }
        }
        if let Some(o) = self.obj_mut(id) {
            o.erode_proof |= w.proof;
            o.artifact = w.artifact;
            o.desc_known = true;
        }
        if w.poisoned && self.is_poisonable(id) {
            if let Some(o) = self.obj_mut(id) {
                o.poisoned = luck >= 0;
            }
        }
        if self.inventory_full() {
            let name = self.doname(id);
            let pos = self.w.hero.pos;
            self.place_here(id, pos);
            self.msg(format!("Oops!  {} drops to the floor!", crate::naming::capitalize(&name)));
            return;
        }
        let held = self.give_hero(id);
        self.print_inventory_line(held);
    }
}

#[cfg(test)]
mod tests {
    use super::singular;

    #[test]
    fn singulars() {
        assert_eq!(singular("daggers"), "dagger");
        assert_eq!(singular("potions of healing"), "potion of healing");
        assert_eq!(singular("knives"), "knife");
        assert_eq!(singular("rubies"), "ruby");
        assert_eq!(singular("boxes"), "box");
    }
}
