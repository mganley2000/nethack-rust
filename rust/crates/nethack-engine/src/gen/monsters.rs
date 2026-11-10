//! Monster creation (`src/makemon.c`).

use nethack_content::{AttackType, GenFlag, MonFlag, MonsterClass, MonsterKind, Size};

use crate::entity::Monster;
use crate::game::Game;
use crate::geom::Pos;
use crate::ids::MonsterId;

#[derive(Debug, Clone, Copy, Default)]
pub struct MakeOpts {
    pub asleep: Option<bool>,
    pub peaceful: Option<bool>,
    /// Create the species' group too (`G_SGROUP`/`G_LGROUP`).
    pub group: bool,
    pub no_items: bool,
}

impl MakeOpts {
    pub fn quiet() -> MakeOpts {
        MakeOpts { asleep: Some(false), ..Default::default() }
    }

    pub fn random() -> MakeOpts {
        MakeOpts { group: true, ..Default::default() }
    }
}

impl Game {
    /// `rndmonst()`: weighted by frequency within the level's difficulty band.
    pub(crate) fn random_monster_kind(&mut self, in_hell: bool) -> Option<MonsterKind> {
        let zlevel = self.difficulty();
        let min = zlevel / 6;
        let max = (zlevel + self.w.hero.xlevel) / 2;
        let align = self.w.hero.alignment.value();
        let mut pool: Vec<(MonsterKind, i32)> = Vec::new();
        for k in self.cat.monster_kinds() {
            let d = self.cat.monster(k);
            if d.frequency == 0
                || d.generated(GenFlag::NoGen)
                || self.w.genocided.contains(&k)
                || (d.generated(GenFlag::Unique) && self.w.uniques_made.contains(&k))
                || d.difficulty < min
                || d.difficulty > max
                || (in_hell && d.generated(GenFlag::NoHell))
                || (!in_hell && d.generated(GenFlag::Hell))
            {
                continue;
            }
            let mut weight = d.frequency as i32;
            // align_shift(): coaligned monsters a little more common.
            if d.alignment != -128 && d.alignment.signum() == align.signum() && align != 0 {
                weight += 1;
            }
            pool.push((k, weight));
        }
        let total: i32 = pool.iter().map(|p| p.1).sum();
        if total <= 0 {
            return None;
        }
        let mut r = self.rng().rn2(total);
        for (k, w) in pool {
            if r < w {
                return Some(k);
            }
            r -= w;
        }
        None
    }

    /// `adj_lev()`.
    fn adjusted_level(&self, kind: MonsterKind) -> i32 {
        let base = self.cat.monster(kind).level;
        if base > 49 {
            return 50;
        }
        let mut tmp = base;
        let diff = self.difficulty() - base;
        if diff < 0 {
            tmp -= 1;
        } else {
            tmp += diff / 5;
        }
        let hdiff = self.w.hero.xlevel - base;
        if hdiff > 0 {
            tmp += hdiff / 4;
        }
        let cap = (3 * base / 2).min(49);
        tmp.clamp(0, cap.max(0))
    }

    /// `peace_minded()`.
    pub(crate) fn peace_minded(&mut self, kind: MonsterKind) -> bool {
        let d = self.cat.monster(kind).clone();
        if d.has(MonFlag::Peaceful) {
            return true;
        }
        if d.has(MonFlag::Hostile) {
            return false;
        }
        let race = self.cat.races[self.w.hero.race].clone();
        let race_flag = |name: &str| match name {
            "human" => d.has(MonFlag::Human),
            "elf" => d.has(MonFlag::Elf),
            "dwarf" => d.has(MonFlag::Dwarf),
            "gnome" => d.has(MonFlag::Gnome),
            "orc" => d.has(MonFlag::Orc),
            _ => false,
        };
        if race.loves.iter().any(|r| race_flag(r)) {
            return true;
        }
        if race.hates.iter().any(|r| race_flag(r)) {
            return false;
        }
        let mal = d.alignment;
        let ual = self.w.hero.alignment.value();
        if mal == -128 || mal.signum() != ual.signum() {
            return false;
        }
        if d.has(MonFlag::Minion) {
            return true;
        }
        let record = self.w.hero.alignment_record;
        self.rng().rn2(16 + record.clamp(-15, 16)) != 0 && self.rng().rn2(2 + mal.abs()) != 0
    }

    /// `makemon()`: create one monster (and its group) at `pos`.
    pub(crate) fn make_monster(&mut self, kind: MonsterKind, pos: Pos, opts: MakeOpts) -> Option<MonsterId> {
        let key = self.here();
        if !self.lvl().is_empty_floor(pos) && !self.can_monster_occupy(kind, pos) {
            return None;
        }
        if self.monster_at(pos).is_some() || pos == self.w.hero.pos {
            return None;
        }
        let def = self.cat.monster(kind).clone();
        if def.generated(GenFlag::Unique) {
            if self.w.uniques_made.contains(&kind) {
                return None;
            }
            self.w.uniques_made.push(kind);
        }
        let mlevel = self.adjusted_level(kind);
        let hp = if mlevel == 0 { self.rng().rnd(4) } else { self.rng().d(mlevel, 8) };
        let female = def.has(MonFlag::Female) || (!def.has(MonFlag::Male) && !def.has(MonFlag::Neuter) && self.rng().rn2(2) == 0);
        let peaceful = match opts.peaceful {
            Some(p) => p,
            None => self.peace_minded(kind),
        };
        let asleep = match opts.asleep {
            Some(a) => a,
            None => {
                let sleepy = matches!(def.class, MonsterClass::Nymph | MonsterClass::Jabberwock | MonsterClass::Leprechaun);
                (sleepy && self.rng().rn2(5) != 0) || (!peaceful && self.rng().rn2(10) == 0)
            }
        };
        let mut m = Monster::new(kind, key, pos);
        m.mlevel = mlevel;
        m.hp = hp.max(1);
        m.hpmax = hp.max(1);
        m.female = female;
        m.peaceful = peaceful;
        m.asleep = asleep;
        m.invisible = def.id == "STALKER" || def.id == "BLACK_LIGHT";
        let id = self.w.monsters.insert(m);
        self.place_monster(id, key, pos);
        if !opts.no_items {
            self.monster_gear(id);
        }
        if opts.group && !def.generated(GenFlag::Unique) {
            let size = if def.generated(GenFlag::SmallGroup) && self.rng().rn2(2) == 0 {
                self.rng().rnd(3)
            } else if def.generated(GenFlag::LargeGroup) {
                if self.rng().rn2(3) == 0 { self.rng().rnd(10) } else { self.rng().rnd(3) }
            } else {
                0
            };
            let divisor = match self.w.hero.xlevel {
                l if l < 3 => 4,
                l if l < 5 => 2,
                _ => 1,
            };
            let mut count = if size > 0 { (size / divisor).max(1) } else { 0 };
            let mut frontier = vec![pos];
            while count > 0 {
                let Some(spot) = frontier
                    .iter()
                    .flat_map(|p| p.neighbors())
                    .find(|p| self.lvl().is_empty_floor(*p) && *p != self.w.hero.pos)
                else {
                    break;
                };
                if let Some(g) = self.make_monster(kind, spot, MakeOpts { group: false, peaceful: Some(peaceful), ..opts }) {
                    frontier.push(self.mon(g).expect("monster").pos);
                }
                count -= 1;
            }
        }
        Some(id)
    }

    /// Can a creature of this kind stand on this terrain at all?
    pub(crate) fn can_monster_occupy(&self, kind: MonsterKind, pos: Pos) -> bool {
        let d = self.cat.monster(kind);
        let t = self.lvl().terrain(pos);
        if t.is_liquid() {
            return d.has(MonFlag::Swim) || d.has(MonFlag::Fly) || d.has(MonFlag::Amphibious);
        }
        if t.is_solid() {
            return d.has(MonFlag::WallWalk);
        }
        t.is_walkable()
    }

    /// Create a random monster at a random spot out of the hero's sight
    /// (`makemon(NULL, 0, 0, NO_MM_FLAGS)`).
    pub(crate) fn spawn_random_monster(&mut self, pos: Option<Pos>) -> Option<MonsterId> {
        let in_hell = self.w.dungeon.info(self.here().dungeon).is_some_and(|d| d.hellish);
        let kind = self.random_monster_kind(in_hell)?;
        let pos = match pos {
            Some(p) => p,
            None => {
                let hero = self.w.hero.pos;
                let vision = self.vision.clone();
                let level = self.lvl().clone();
                let ok = |p: Pos| level.is_empty_floor(p) && p != hero && !vision[p];
                let mut rng = self.w.rng.clone();
                let p = level.random_pos(&mut rng, ok);
                self.w.rng = rng;
                p?
            }
        };
        self.make_monster(kind, pos, MakeOpts::random())
    }

    pub(crate) fn maybe_spawn_random_monster(&mut self) {
        if self.lvl().flags.no_monster_generation {
            return;
        }
        let odds = if self.depth() > 25 { 50 } else { 70 };
        if self.rng().rn2(odds) == 0 {
            self.spawn_random_monster(None);
        }
    }

    /// `m_initweap()` and `m_initinv()`, simplified by class.
    fn monster_gear(&mut self, id: MonsterId) {
        let Some(m) = self.mon(id) else { return };
        let def = self.cat.monster(m.kind).clone();
        let mut items: Vec<&str> = Vec::new();
        if def.attack(AttackType::Weapon).is_some() {
            let r = self.rng().rn2(8);
            match def.class {
                MonsterClass::Humanoid if def.has(MonFlag::Dwarf) => {
                    items.push(if self.rng().rn2(4) == 0 { "DWARVISH_MATTOCK" } else { "AXE" });
                    if self.rng().rn2(3) == 0 {
                        items.push("PICK_AXE");
                    }
                    if self.rng().rn2(2) == 0 {
                        items.push("DWARVISH_IRON_HELM");
                    }
                }
                MonsterClass::Gnome => items.push(match r {
                    0..=2 => "DAGGER",
                    3 => "CROSSBOW",
                    4 => "AKLYS",
                    _ => "BOW",
                }),
                MonsterClass::Orc => items.push(if r < 4 { "ORCISH_DAGGER" } else { "SCIMITAR" }),
                MonsterClass::Kobold => items.push(if r < 4 { "SPEAR" } else { "ORCISH_DAGGER" }),
                MonsterClass::Centaur => {
                    items.push("BOW");
                    items.push("ARROW");
                }
                MonsterClass::Human if def.has(MonFlag::Merc) => items.push(if r < 4 { "SHORT_SWORD" } else { "SPEAR" }),
                MonsterClass::Human if def.id == "SHOPKEEPER" => {}
                _ => items.push(match r {
                    0 => "DAGGER",
                    1 => "KNIFE",
                    2 => "SPEAR",
                    3 => "SHORT_SWORD",
                    4 => "CLUB",
                    5 => "MACE",
                    6 => "AXE",
                    _ => "DAGGER",
                }),
            }
        }
        if def.class == MonsterClass::Leprechaun {
            let amount = self.random_gold_amount();
            let k = self.kind_of("GOLD_PIECE");
            let o = self.make_object(k, false);
            self.obj_mut(o).expect("obj").quantity = amount;
            self.give_monster(o, id);
        }
        if def.id == "SOLDIER" || def.id == "WATCHMAN" {
            items.push("LEATHER_ARMOR");
        }
        for name in items {
            let Some(k) = self.cat.object_id(name) else { continue };
            let o = self.make_object(k, true);
            if self.cat.object(k).id == "ARROW" || self.cat.object(k).id == "CROSSBOW_BOLT" {
                let q = self.rng().rn1(6, 6);
                self.obj_mut(o).expect("obj").quantity = q;
            }
            self.give_monster(o, id);
            let def_o = self.cat.object(k).clone();
            if def_o.class == nethack_content::ObjectClass::Weapon && !def_o.ammo {
                let m = self.mon_mut(id).expect("monster");
                if m.wielded.is_none() {
                    m.wielded = Some(o);
                }
            } else if def_o.class == nethack_content::ObjectClass::Armor {
                self.mon_mut(id).expect("monster").worn.push(o);
            }
        }
        if def.size >= Size::Large && self.rng().rn2(50) == 0 {
            if let Some(o) = self.make_random_object(Some(nethack_content::ObjectClass::Gem)) {
                self.give_monster(o, id);
            }
        }
    }

    /// Change a monster into another species (polymorph, growing up).
    pub(crate) fn change_species(&mut self, id: MonsterId, kind: MonsterKind) {
        let lvl = self.adjusted_level(kind);
        let hp = if lvl == 0 { self.rng().rnd(4) } else { self.rng().d(lvl, 8) };
        if let Some(m) = self.mon_mut(id) {
            let frac = if m.hpmax > 0 { m.hp as f64 / m.hpmax as f64 } else { 1.0 };
            m.kind = kind;
            m.mlevel = lvl;
            m.hpmax = hp.max(1);
            m.hp = ((m.hpmax as f64 * frac).round() as i32).max(1);
        }
    }
}
