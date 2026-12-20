//! Object and monster names as the hero would say them (`src/objnam.c`,
//! `src/do_name.c`).

use nethack_content::{MonFlag, ObjectClass};

use crate::entity::Buc;
use crate::game::Game;
use crate::hero::Gender;
use crate::ids::{MonsterId, ObjectId};
use crate::view::ObjectGlyph;

/// "a" or "an" for a word.
pub fn an(word: &str) -> String {
    let lower = word.to_lowercase();
    let vowel = lower.starts_with(['a', 'e', 'i', 'o', 'u'])
        && !lower.starts_with("one")
        && !lower.starts_with("uni")
        && !lower.starts_with("use");
    if vowel {
        format!("an {word}")
    } else {
        format!("a {word}")
    }
}

/// `s_suffix()`: "gas spore's", "Medusa's", "dogs'".
pub fn possessive(s: &str) -> String {
    if s.ends_with('s') {
        format!("{s}'")
    } else {
        format!("{s}'s")
    }
}

pub fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// `makeplural()` for the forms NetHack names use.
pub fn plural(name: &str) -> String {
    for sep in [" of ", " labeled ", " called ", " named "] {
        if let Some((head, tail)) = name.split_once(sep) {
            return format!("{}{sep}{tail}", plural(head));
        }
    }
    if let Some(rest) = name.strip_prefix("pair of ") {
        return format!("pairs of {rest}");
    }
    let (prefix, last) = match name.rsplit_once(' ') {
        Some((p, l)) => (format!("{p} "), l),
        None => (String::new(), name),
    };
    const IRREGULAR: &[(&str, &str)] = &[
        ("foot", "feet"),
        ("tooth", "teeth"),
        ("mouse", "mice"),
        ("louse", "lice"),
        ("knife", "knives"),
        ("staff", "staves"),
        ("loaf", "loaves"),
        ("leaf", "leaves"),
        ("wolf", "wolves"),
        ("dwarf", "dwarves"),
        ("elf", "elves"),
        ("man", "men"),
        ("woman", "women"),
        ("child", "children"),
        ("ox", "oxen"),
        ("cookie", "cookies"),
        ("die", "dice"),
        ("goose", "geese"),
    ];
    if let Some((_, p)) = IRREGULAR.iter().find(|(s, _)| *s == last) {
        return format!("{prefix}{p}");
    }
    if last.ends_with("man") && last.len() > 3 {
        return format!("{prefix}{}men", &last[..last.len() - 3]);
    }
    const UNCHANGED: &[&str] = &["sheep", "fish", "deer", "moose", "gold", "ninja", "ronin", "samurai", "tuna", "lembas"];
    if UNCHANGED.contains(&last) || last.ends_with("ese") {
        return name.to_string();
    }
    let l = last;
    let p = if l.ends_with('s') || l.ends_with('x') || l.ends_with('z') || l.ends_with("ch") || l.ends_with("sh") {
        format!("{l}es")
    } else if l.ends_with('y') && !l.ends_with("ay") && !l.ends_with("ey") && !l.ends_with("oy") && !l.ends_with("uy") {
        format!("{}ies", &l[..l.len() - 1])
    } else {
        format!("{l}s")
    };
    format!("{prefix}{p}")
}

impl Game {
    /// `Hello()`: the role's greeting, to a shopkeeper or otherwise.
    pub(crate) fn hello(&self, to_shopkeeper: bool) -> &'static str {
        match self.cat.roles[self.w.hero.role].name.as_str() {
            "Knight" => "Salutations",
            "Samurai" if to_shopkeeper => "Irasshaimase",
            "Samurai" => "Konnichi wa",
            "Tourist" => "Aloha",
            "Valkyrie" => "Velkommen",
            _ => "Hello",
        }
    }

    /// `xname()`: the type name without quantity, BUC, or enchantment.
    pub(crate) fn xname(&self, id: ObjectId) -> String {
        let Some(o) = self.obj(id) else { return "something".into() };
        self.xname_of(o, Some(id))
    }

    /// [`Game::xname`] for an object that may not exist in the world, such
    /// as what a mimic pretends to be.
    pub(crate) fn xname_of(&self, o: &crate::entity::Object, id: Option<ObjectId>) -> String {
        let def = self.cat.object(o.kind);
        let known = self.w.discoveries.is_known(&self.cat, o.kind);
        let desc = self.w.discoveries.description(o.kind).map(str::to_string);
        let actual = def.name.clone().unwrap_or_else(|| "strange object".into());
        let called = self.w.discoveries.called(o.kind).map(|c| format!(" called {c}"));
        if let Some(a) = o.artifact {
            if o.desc_known && known {
                let art = self.cat.artifact(a);
                return art.name.clone();
            }
        }
        let seen = o.desc_known;
        let base = match def.class {
            ObjectClass::Potion => {
                if known && seen {
                    if def.id == "POT_WATER" && o.buc_known && o.buc != Buc::Uncursed {
                        if o.buc == Buc::Blessed { "potion of holy water".into() } else { "potion of unholy water".into() }
                    } else {
                        format!("potion of {actual}")
                    }
                } else if let (true, Some(d)) = (seen, &desc) {
                    format!("{d} potion{}", called.clone().unwrap_or_default())
                } else {
                    "potion".into()
                }
            }
            ObjectClass::Scroll => {
                if known && seen {
                    format!("scroll of {actual}")
                } else if let (true, Some(d)) = (seen, &desc) {
                    if def.magic {
                        format!("scroll labeled {d}{}", called.clone().unwrap_or_default())
                    } else {
                        format!("{d} scroll{}", called.clone().unwrap_or_default())
                    }
                } else {
                    "scroll".into()
                }
            }
            ObjectClass::Wand => {
                if known && seen {
                    format!("wand of {actual}")
                } else if let (true, Some(d)) = (seen, &desc) {
                    format!("{d} wand{}", called.clone().unwrap_or_default())
                } else {
                    "wand".into()
                }
            }
            ObjectClass::Ring => {
                if known && seen {
                    format!("ring of {actual}")
                } else if let (true, Some(d)) = (seen, &desc) {
                    format!("{d} ring{}", called.clone().unwrap_or_default())
                } else {
                    "ring".into()
                }
            }
            ObjectClass::Spbook => {
                if known && seen {
                    if def.id == "SPE_NOVEL" || def.id == "SPE_BOOK_OF_THE_DEAD" {
                        actual
                    } else {
                        format!("spellbook of {actual}")
                    }
                } else if let (true, Some(d)) = (seen, &desc) {
                    format!("{d} spellbook{}", called.clone().unwrap_or_default())
                } else {
                    "spellbook".into()
                }
            }
            ObjectClass::Amulet => {
                if known && seen {
                    actual
                } else if let (true, Some(d)) = (seen, &desc) {
                    format!("{d} amulet{}", called.clone().unwrap_or_default())
                } else {
                    "amulet".into()
                }
            }
            ObjectClass::Gem => {
                if known && seen {
                    actual
                } else if let (true, Some(d)) = (seen, &desc) {
                    let noun = if def.material == nethack_content::Material::Mineral { "stone" } else { "gem" };
                    format!("{d} {noun}")
                } else {
                    "gem".into()
                }
            }
            ObjectClass::Coin => "gold piece".into(),
            ObjectClass::Food if def.id == "CORPSE" || def.id == "EGG" || def.id == "TIN" => {
                let species = o.corpse_of.map(|m| self.cat.monster(m).name.clone());
                match (def.id.as_str(), species) {
                    ("CORPSE", Some(s)) => format!("{s} corpse"),
                    ("EGG", Some(s)) if known => format!("{s} egg"),
                    ("TIN", _) if o.known => self.tin_name(o),
                    _ => actual,
                }
            }
            ObjectClass::Rock if def.id == "STATUE" => match o.corpse_of {
                Some(m) => format!("statue of {}", an(&self.cat.monster(m).name)),
                None => actual,
            },
            ObjectClass::Tool if def.id == "FIGURINE" => match o.corpse_of {
                Some(m) => format!("figurine of {}", an(&self.cat.monster(m).name)),
                None => actual,
            },
            _ => {
                let name = if known || desc.is_none() { actual } else { desc.clone().unwrap_or(actual) };
                let paired = matches!(def.armor, Some(nethack_content::ArmorCategory::Gloves | nethack_content::ArmorCategory::Boots)) || def.id == "LENSES";
                if paired {
                    format!("pair of {name}")
                } else if def.id.ends_with("_DRAGON_SCALES") {
                    format!("set of {name}")
                } else {
                    name
                }
            }
        };
        let base = match &o.name {
            Some(n) => format!("{base} named {n}"),
            None => base,
        };
        let eroded = match o.eroded {
            0 => String::new(),
            1 => erosion_word(def.material, "").to_string() + " ",
            2 => format!("very {} ", erosion_word(def.material, "")),
            _ => format!("thoroughly {} ", erosion_word(def.material, "")),
        };
        let poisoned = if def.class == ObjectClass::Weapon && o.poisoned && id.is_some_and(|i| self.is_poisonable(i)) { "poisoned " } else { "" };
        let diluted = if def.class == ObjectClass::Potion && o.diluted { "diluted " } else { "" };
        format!("{eroded}{poisoned}{diluted}{base}")
    }

    /// `doname()`: full description for inventory and messages.
    pub(crate) fn doname(&self, id: ObjectId) -> String {
        let Some(o) = self.obj(id) else { return "something".into() };
        let def = self.cat.object(o.kind);
        let mut name = self.xname(id);
        if o.quantity > 1 {
            name = plural(&name);
        }
        let mut prefix = String::new();
        if o.buc_known && def.class != ObjectClass::Coin {
            match o.buc {
                Buc::Blessed => prefix.push_str("blessed "),
                Buc::Cursed => prefix.push_str("cursed "),
                Buc::Uncursed => {
                    let implicit = o.known && def.charged && def.class != ObjectClass::Armor && def.class != ObjectClass::Weapon;
                    if !implicit {
                        prefix.push_str("uncursed ")
                    }
                }
            }
        }
        if o.known && def.charged && matches!(def.class, ObjectClass::Weapon | ObjectClass::Armor | ObjectClass::Ring) {
            prefix.push_str(&format!("{:+} ", o.spe));
        }
        let mut s = if o.quantity > 1 {
            format!("{} {prefix}{name}", o.quantity)
        } else if def.class == ObjectClass::Coin || o.artifact.is_some() && self.w.discoveries.is_known(&self.cat, o.kind) {
            format!("{prefix}{name}")
        } else {
            an(&format!("{prefix}{name}"))
        };
        if o.known && def.charged && matches!(def.class, ObjectClass::Wand | ObjectClass::Tool) {
            s.push_str(&format!(" ({}:{})", o.recharged, o.spe));
        }
        if o.lit {
            s.push_str(" (lit)");
        }
        if let Some(eq) = self.equipped_label(id) {
            s.push_str(&format!(" ({eq})"));
        }
        if o.unpaid {
            s.push_str(&format!(" (unpaid, {} zorkmids)", self.unit_price(id) * o.quantity as i64));
        } else if let Some(price) = self.sale_price(id) {
            s.push_str(&format!(" (for sale, {price} zorkmids)"));
        }
        s
    }

    pub(crate) fn equipped_label(&self, id: ObjectId) -> Option<String> {
        let e = &self.w.hero.equipment;
        let label = if e.weapon == Some(id) {
            let two = self.otyp(id).is_some_and(|k| self.cat.object(k).big);
            if two { "weapon in hands".to_string() } else { "weapon in hand".to_string() }
        } else if e.swap_weapon == Some(id) {
            let plural = self.obj(id).is_some_and(|o| o.quantity > 1);
            format!("alternate weapon{}; not wielded", if plural { "s" } else { "" })
        } else if e.quiver == Some(id) {
            "in quiver".to_string()
        } else if e.left_ring == Some(id) {
            "on left hand".to_string()
        } else if e.right_ring == Some(id) {
            "on right hand".to_string()
        } else if e.blindfold == Some(id) {
            "being worn".to_string()
        } else if e.worn().contains(&id) {
            "being worn".to_string()
        } else {
            return None;
        };
        Some(label)
    }

    /// "the long sword" style.
    pub(crate) fn the_obj(&self, id: ObjectId) -> String {
        let n = self.xname(id);
        let q = self.obj(id).map_or(1, |o| o.quantity);
        if q > 1 {
            format!("the {}", plural(&n))
        } else {
            format!("the {n}")
        }
    }

    /// "your long sword".
    pub(crate) fn your_obj(&self, id: ObjectId) -> String {
        let n = self.xname(id);
        let q = self.obj(id).map_or(1, |o| o.quantity);
        if q > 1 {
            format!("your {}", plural(&n))
        } else {
            format!("your {n}")
        }
    }

    pub(crate) fn object_glyph(&self, id: ObjectId) -> Option<ObjectGlyph> {
        let o = self.obj(id)?;
        let def = self.cat.object(o.kind);
        let mut name = self.xname(id);
        if o.quantity > 1 {
            name = plural(&name);
        }
        Some(ObjectGlyph {
            class: def.class,
            name,
            color: def.color,
            species: o.corpse_of.map(|m| self.cat.monster(m).id.clone()),
        })
    }

    /// Species name for a monster, honoring gendered names.
    pub(crate) fn species_name(&self, id: MonsterId) -> String {
        let Some(m) = self.mon(id) else { return "it".into() };
        let def = self.cat.monster(m.kind);
        if m.female {
            def.female_name.clone().unwrap_or_else(|| def.name.clone())
        } else {
            def.male_name.clone().unwrap_or_else(|| def.name.clone())
        }
    }

    /// `mon_nam()`: "the jackal", "your kitten", "Hachi", or "it" if unseen.
    /// `x_monnam()` with `ARTICLE_THE`, or `ARTICLE_YOUR` when `your`;
    /// `noit` suppresses "it" for an unseen monster.
    fn monnam_with(&self, id: MonsterId, your: bool, noit: bool) -> String {
        let Some(m) = self.mon(id) else { return "it".into() };
        if !noit && !your && !self.can_see_monster(id) {
            return "it".into();
        }
        if let Some(n) = &m.name {
            return n.clone();
        }
        let def = self.cat.monster(m.kind);
        let species = self.species_name(id);
        if def.has(MonFlag::Pname) {
            return species;
        }
        if your && m.is_tame() {
            format!("your {species}")
        } else if m.is_shopkeeper() {
            species
        } else {
            format!("the {species}")
        }
    }

    /// `mon_nam()`: "the kitten", or "it" when unseen.
    pub(crate) fn mon_nam(&self, id: MonsterId) -> String {
        self.monnam_with(id, false, false)
    }

    /// `y_monnam()`: "your kitten" for pets, otherwise like `mon_nam()`.
    pub(crate) fn y_monnam(&self, id: MonsterId) -> String {
        if self.mon(id).is_some_and(|m| m.is_tame()) {
            self.monnam_with(id, true, false)
        } else {
            self.mon_nam(id)
        }
    }

    /// `noit_mon_nam()`: like `y_monnam()`, as if the monster were seen.
    pub(crate) fn y_monnam_seen(&self, id: MonsterId) -> String {
        self.monnam_with(id, true, true)
    }

    /// `m_monnam()`: no article ("dog" or "Fido").
    pub(crate) fn m_monnam(&self, id: MonsterId) -> String {
        match self.mon(id).and_then(|m| m.name.clone()) {
            Some(n) => n,
            None => self.species_name(id),
        }
    }

    pub(crate) fn pronoun(&self, id: MonsterId) -> &'static str {
        match self.mon(id) {
            Some(m) if self.cat.monster(m.kind).has(MonFlag::Neuter) => "it",
            Some(m) if m.female => "she",
            Some(_) => "he",
            None => "it",
        }
    }

    pub(crate) fn hero_title(&self) -> String {
        let role = &self.cat.roles[self.w.hero.role];
        let idx = match self.w.hero.xlevel {
            l if l < 3 => 0,
            l => ((l - 2) / 4 + 1).min(8) as usize,
        };
        let rank = &role.ranks[idx.min(role.ranks.len().saturating_sub(1))];
        if self.w.hero.gender == Gender::Female {
            rank.female.clone().unwrap_or(rank.male.clone())
        } else {
            rank.male.clone()
        }
    }
}

fn erosion_word(m: nethack_content::Material, _: &str) -> &'static str {
    use nethack_content::Material::*;
    match m {
        Iron => "rusty",
        Copper => "corroded",
        Wood | Leather | Cloth | Paper | Veggy | Flesh => "burnt",
        _ => "damaged",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plurals() {
        assert_eq!(plural("dagger"), "daggers");
        assert_eq!(plural("potion of healing"), "potions of healing");
        assert_eq!(plural("scroll labeled FOO"), "scrolls labeled FOO");
        assert_eq!(plural("knife"), "knives");
        assert_eq!(plural("food ration"), "food rations");
        assert_eq!(plural("pair of leather gloves"), "pairs of leather gloves");
        assert_eq!(plural("ruby"), "rubies");
        assert_eq!(an("apple"), "an apple");
        assert_eq!(an("unicorn horn"), "a unicorn horn");
    }
}
