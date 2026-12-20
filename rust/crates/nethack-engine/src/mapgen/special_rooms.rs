//! Special rooms on ordinary levels (`mkroom()` and `fill_zoo()` in
//! `src/mkroom.c`).

use nethack_content::{MonsterClass, MonsterKind};

use crate::game::Game;
use crate::gen::MakeOpts;
use crate::geom::Pos;
use crate::world::{RoomKind, ShopKind, Terrain};

impl Game {
    /// A random kind of one class within the level's difficulty
    /// (`mkclass()`).
    pub(crate) fn random_kind_of_class(&mut self, class: MonsterClass) -> Option<MonsterKind> {
        let max = self.difficulty() + self.w.hero.xlevel / 2 + 1;
        let kinds: Vec<MonsterKind> = self
            .cat
            .monster_kinds()
            .filter(|k| {
                let d = self.cat.monster(*k);
                d.class == class
                    && d.frequency > 0
                    && !d.generated(nethack_content::GenFlag::Unique)
                    && !self.w.genocided.contains(k)
                    && d.difficulty <= max.max(d.difficulty.min(3))
            })
            .collect();
        self.rng().choose(&kinds).copied()
    }

    fn room_has_stairs(&self, room: usize) -> bool {
        let r = &self.lvl().rooms[room];
        self.lvl().stairs.iter().any(|s| r.contains(s.pos))
    }

    /// An `OROOM`: themed rooms and subrooms never change type.
    fn convertible(&self, room: usize) -> bool {
        let r = &self.lvl().rooms[room];
        r.kind == RoomKind::Ordinary && !r.themed && r.parent.is_none()
    }

    /// `pick_room()`.
    fn pick_special_room(&mut self, strict: bool) -> Option<usize> {
        let n = self.lvl().rooms.len();
        if n == 0 {
            return None;
        }
        let start = self.rng().rn2(n as i32) as usize;
        for i in 0..n {
            let r = (start + i) % n;
            if !self.convertible(r) {
                continue;
            }
            if self.room_has_stairs(r) && (strict || self.rng().rn2(3) != 0) {
                continue;
            }
            if self.lvl().rooms[r].doors.len() == 1 || self.rng().rn2(5) == 0 {
                return Some(r);
            }
        }
        None
    }

    /// `mkroom()` choices for an ordinary room-and-corridor level.
    pub(crate) fn make_special_room(&mut self) {
        let depth = self.depth();
        let rooms = self.lvl().rooms.len();
        let medusa = self.w.dungeon.find_special("medusa").map_or(21, |k| self.w.dungeon.depth(k));
        let threshold = if self.lvl().branch.is_some() { 4 } else { 3 };
        if self.here().dungeon == 0 && depth > 1 && depth < medusa && rooms >= threshold && self.rng().rn2(depth) < 3 {
            self.make_random_shop();
            return;
        }
        let alive = |g: &Game, id: &str| g.cat.monster_id(id).is_some_and(|k| !g.w.genocided.contains(&k));
        let kind = if depth > 4 && self.rng().rn2(6) == 0 {
            RoomKind::Court
        } else if depth > 5 && self.rng().rn2(8) == 0 && alive(self, "LEPRECHAUN") {
            RoomKind::LeprechaunHall
        } else if depth > 6 && self.rng().rn2(7) == 0 {
            RoomKind::Zoo
        } else if depth > 8 && self.rng().rn2(5) == 0 {
            RoomKind::Temple
        } else if depth > 9 && self.rng().rn2(5) == 0 && alive(self, "KILLER_BEE") {
            RoomKind::Beehive
        } else if depth > 11 && self.rng().rn2(6) == 0 {
            RoomKind::Morgue
        } else if depth > 12 && self.rng().rn2(8) == 0 && self.anthole_monster().is_some() {
            RoomKind::AntHole
        } else if depth > 14 && self.rng().rn2(4) == 0 && alive(self, "SOLDIER") {
            RoomKind::Barracks
        } else if depth > 15 && self.rng().rn2(6) == 0 {
            self.make_swamp();
            return;
        } else if depth > 16 && self.rng().rn2(8) == 0 && alive(self, "COCKATRICE") {
            RoomKind::CockatriceNest
        } else {
            return;
        };
        let Some(room) = self.pick_special_room(false) else { return };
        if kind == RoomKind::Temple {
            let align = self.rng().rn2(3) - 1;
            self.make_priest(room, align);
        } else {
            self.fill_zoo(room, kind);
        }
    }

    /// `mkshop()`: a one-door room without stairs becomes a shop.
    fn make_random_shop(&mut self) {
        let candidates: Vec<usize> = (0..self.lvl().rooms.len())
            .filter(|r| {
                self.convertible(*r) && self.lvl().rooms[*r].doors.len() == 1 && !self.room_has_stairs(*r)
            })
            .collect();
        let Some(&room) = self.rng().choose(&candidates) else { return };
        let mut roll = self.rng().rnd(100);
        let mut kind = ShopKind::General;
        for (k, p) in ShopKind::RANDOM {
            if roll <= p {
                kind = k;
                break;
            }
            roll -= p;
        }
        self.make_shop(room, kind);
    }

    /// `fill_zoo()`: a room full of sleeping monsters of one sort.
    pub(crate) fn fill_zoo(&mut self, room: usize, kind: RoomKind) {
        let Some(r) = self.lvl().rooms.get(room).cloned() else { return };
        self.lvl_mut().rooms[room].kind = kind;
        let cells: Vec<Pos> = r.cells().filter(|p| self.lvl().terrain(*p) == Terrain::Room).collect();
        if kind == RoomKind::Court {
            if let Some(&t) = self.rng().choose(&cells) {
                self.lvl_mut().set_terrain(t, Terrain::Throne);
            }
        }
        if kind == RoomKind::Morgue {
            for p in &cells {
                if let Some(c) = self.lvl_mut().cells.get_mut(*p) {
                    c.lit = false;
                }
            }
            self.lvl_mut().rooms[room].lit = false;
        }
        let queen = cells.len() / 2;
        let door = r.doors.first().copied();
        let mut goldlim = 500 * self.difficulty();
        let ant = if kind == RoomKind::AntHole { self.anthole_monster() } else { None };
        for (i, p) in cells.iter().enumerate() {
            if self.lvl().terrain(*p) == Terrain::Throne || self.monster_at(*p).is_some() {
                continue;
            }
            let species = match kind {
                RoomKind::Court => self.court_monster(),
                RoomKind::Beehive => self.cat.monster_id(if i == queen { "QUEEN_BEE" } else { "KILLER_BEE" }),
                RoomKind::Morgue => self.morgue_monster(),
                RoomKind::Barracks => self.squad_monster(),
                RoomKind::LeprechaunHall => self.cat.monster_id("LEPRECHAUN"),
                RoomKind::CockatriceNest => self.cat.monster_id("COCKATRICE"),
                RoomKind::AntHole => ant,
                _ => self.random_monster_kind(false),
            };
            if let Some(k) = species {
                self.make_monster(k, *p, MakeOpts { asleep: Some(true), peaceful: Some(false), group: false, no_items: false, no_wait: false });
            }
            match kind {
                RoomKind::Zoo => {
                    let spread = self.depth().max(1) * 10;
                    let amount = self.rng().rn1(spread, 10);
                    self.make_gold_at(*p, amount);
                }
                RoomKind::Beehive if self.rng().rn2(3) == 0 => {
                    let k = self.kind_of("LUMP_OF_ROYAL_JELLY");
                    let o = self.make_object(k, false);
                    self.place_here(o, *p);
                }
                RoomKind::Morgue if self.rng().rn2(5) == 0 => {
                    if let Some(m) = self.random_monster_kind(false) {
                        self.make_corpse(m, *p);
                    }
                }
                RoomKind::LeprechaunHall => {
                    let mut i = match door {
                        Some(d) => {
                            let d2 = p.dist2(d);
                            d2 * d2
                        }
                        None => goldlim,
                    };
                    if i >= goldlim {
                        i = 5 * self.difficulty();
                    }
                    goldlim -= i;
                    let amount = self.rng().rn1(i.max(1), 10);
                    self.make_gold_at(*p, amount);
                }
                RoomKind::CockatriceNest if self.rng().rn2(3) == 0 => self.nest_statue(*p),
                RoomKind::AntHole if self.rng().rn2(3) == 0 => {
                    if let Some(o) = self.make_random_object(Some(nethack_content::ObjectClass::Food)) {
                        self.place_here(o, *p);
                    }
                }
                _ => {}
            }
        }
    }

    /// A cockatrice's victim, with a few of its belongings inside.
    fn nest_statue(&mut self, p: Pos) {
        let k = self.kind_of("STATUE");
        let statue = self.make_object(k, false);
        let victim = self.random_kind_of_class(MonsterClass::Human).or_else(|| self.random_monster_kind(false));
        if let Some(x) = self.obj_mut(statue) {
            x.corpse_of = victim;
        }
        for _ in 0..self.rng().rn2(5) {
            if let Some(o) = self.make_random_object(None) {
                self.put_in_container(o, statue);
            }
        }
        self.place_here(statue, p);
    }

    /// `antholemon()`: one ant species per level.
    fn anthole_monster(&mut self) -> Option<MonsterKind> {
        let start = self.depth() + self.w.flags.ant_index as i32;
        for t in 0..3 {
            let id = match (start + t) % 3 {
                0 => "SOLDIER_ANT",
                1 => "FIRE_ANT",
                _ => "GIANT_ANT",
            };
            if let Some(k) = self.cat.monster_id(id).filter(|k| !self.w.genocided.contains(k)) {
                return Some(k);
            }
        }
        None
    }

    /// `mkswamp()`: up to five ordinary rooms become checkerboards of
    /// pools with eels, and fungus between.
    pub(crate) fn make_swamp(&mut self) {
        for _ in 0..5 {
            let n = self.lvl().rooms.len();
            if n == 0 {
                return;
            }
            let ri = self.rng().rn2(n as i32) as usize;
            if !self.convertible(ri) || self.room_has_stairs(ri) {
                continue;
            }
            self.lvl_mut().rooms[ri].kind = RoomKind::Swamp;
            let r = self.lvl().rooms[ri].clone();
            let mut eels = 0;
            for p in r.cells().collect::<Vec<_>>() {
                if self.lvl().terrain(p) != Terrain::Room || !self.lvl().objects_at(p).is_empty() || self.monster_at(p).is_some() || self.lvl().trap_at(p).is_some() {
                    continue;
                }
                if p.neighbors().any(|q| self.lvl().terrain(q).is_door()) {
                    continue;
                }
                if (p.x + p.y) % 2 != 0 {
                    self.lvl_mut().engravings.retain(|e| e.pos != p);
                    self.lvl_mut().set_terrain(p, Terrain::Pool);
                    if eels == 0 || self.rng().rn2(4) == 0 {
                        let id = if self.rng().rn2(5) != 0 {
                            "GIANT_EEL"
                        } else if self.rng().rn2(2) != 0 {
                            "PIRANHA"
                        } else {
                            "ELECTRIC_EEL"
                        };
                        if let Some(k) = self.cat.monster_id(id) {
                            self.make_monster(k, p, MakeOpts::random());
                        }
                        eels += 1;
                    }
                } else if self.rng().rn2(4) == 0 {
                    if let Some(k) = self.random_kind_of_class(MonsterClass::Fungus) {
                        self.make_monster(k, p, MakeOpts::random());
                    }
                }
            }
        }
    }

    /// `courtmon()`.
    fn court_monster(&mut self) -> Option<MonsterKind> {
        let span = 3 * self.difficulty().max(1);
        let i = self.rng().rn2(60) + self.rng().rn2(span);
        let class = match i {
            i if i > 100 => MonsterClass::Dragon,
            i if i > 95 => MonsterClass::Giant,
            i if i > 85 => MonsterClass::Troll,
            i if i > 75 => MonsterClass::Centaur,
            i if i > 60 => MonsterClass::Orc,
            i if i > 45 => return self.cat.monster_id("BUGBEAR"),
            i if i > 30 => return self.cat.monster_id("HOBGOBLIN"),
            i if i > 15 => MonsterClass::Gnome,
            _ => MonsterClass::Kobold,
        };
        self.random_kind_of_class(class)
    }

    /// `morguemon()`.
    pub(crate) fn morgue_monster(&mut self) -> Option<MonsterKind> {
        let i = self.rng().rn2(100);
        if i < 20 {
            self.cat.monster_id("GHOST")
        } else if i < 40 {
            self.cat.monster_id("WRAITH")
        } else {
            self.random_kind_of_class(MonsterClass::Zombie)
        }
    }

    /// `squadmon()`.
    fn squad_monster(&mut self) -> Option<MonsterKind> {
        let span = 80 + self.difficulty();
        let roll = self.rng().rnd(span);
        let id = match roll {
            r if r <= 80 => "SOLDIER",
            r if r <= 95 => "SERGEANT",
            r if r <= 99 => "LIEUTENANT",
            _ => "CAPTAIN",
        };
        self.cat.monster_id(id)
    }
}
