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

    /// `pick_room()`.
    fn pick_special_room(&mut self, strict: bool) -> Option<usize> {
        let n = self.lvl().rooms.len();
        if n == 0 {
            return None;
        }
        let start = self.rng().rn2(n as i32) as usize;
        for i in 0..n {
            let r = (start + i) % n;
            if self.lvl().rooms[r].kind != RoomKind::Ordinary {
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
        let kind = if depth > 4 && self.rng().rn2(6) == 0 {
            RoomKind::Court
        } else if depth > 6 && self.rng().rn2(7) == 0 {
            RoomKind::Zoo
        } else if depth > 8 && self.rng().rn2(5) == 0 {
            RoomKind::Temple
        } else if depth > 9 && self.rng().rn2(5) == 0 {
            RoomKind::Beehive
        } else if depth > 11 && self.rng().rn2(6) == 0 {
            RoomKind::Morgue
        } else if depth > 14 && self.rng().rn2(4) == 0 {
            RoomKind::Barracks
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
                let room = &self.lvl().rooms[*r];
                room.kind == RoomKind::Ordinary && room.doors.len() == 1 && !self.room_has_stairs(*r)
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
        for (i, p) in cells.iter().enumerate() {
            if self.lvl().terrain(*p) == Terrain::Throne || self.monster_at(*p).is_some() {
                continue;
            }
            let species = match kind {
                RoomKind::Court => self.court_monster(),
                RoomKind::Beehive => self.cat.monster_id(if i == queen { "QUEEN_BEE" } else { "KILLER_BEE" }),
                RoomKind::Morgue => self.morgue_monster(),
                RoomKind::Barracks => self.squad_monster(),
                _ => self.random_monster_kind(false),
            };
            if let Some(k) = species {
                self.make_monster(k, *p, MakeOpts { asleep: Some(true), peaceful: Some(false), group: false, no_items: false });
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
                _ => {}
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
    fn morgue_monster(&mut self) -> Option<MonsterKind> {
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
