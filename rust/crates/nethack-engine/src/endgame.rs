//! The endgame: arriving in Gehennom and on the Planes (`do.c`), the
//! drifting bubbles of the Plane of Water and clouds of the Plane of Air
//! and the fumaroles of the Plane of Fire (`mkmaze.c`), the Astral Plane's
//! welcome (`final_level()`, `minion.c`, `mplayer.c`), and offering the
//! Amulet of Yendor (`dosacrifice()`), which ends the game.

use nethack_content::{ArtifactFlag, ArtifactKind, MonFlag, ObjectKind, Property};

use crate::command::EndKind;
use crate::entity::{Buc, MonsterRole, ObjLoc};
use crate::game::{Act, Game};
use crate::gen::MakeOpts;
use crate::geom::{Dir, Pos, COLNO, ROWNO};
use crate::hero::Alignment;
use crate::ids::{MonsterId, ObjectId};
use crate::world::{Bubble, LevelKey, Terrain, Trap};

/// Bubble movement bounds (`bxmin` .. `bymax`).
const BX_MIN: i32 = 4;
const BY_MIN: i32 = 2;
const BX_MAX: i32 = 77;
const BY_MAX: i32 = 19;

/// `bmask[]`: width, then one bit row per line.
const BUBBLE_MASKS: &[(i32, &[u8])] = &[
    (2, &[0x3]),
    (3, &[0x7, 0x7]),
    (4, &[0x6, 0xf, 0x6]),
    (5, &[0xe, 0x1f, 0xe]),
    (6, &[0x1e, 0x3f, 0x3f, 0x1e]),
    (7, &[0x3e, 0x7f, 0x7f, 0x3e]),
    (8, &[0x7e, 0xff, 0xff, 0x7e]),
];

const DEVELOPERS: &[&str] = &[
    "Alex", "Dave", "Dean", "Derek", "Eric", "Izchak", "Janet", "Jessie", "Ken", "Kevin", "Michael", "Mike", "Pasi", "Pat", "Patric", "Paul", "Sean",
    "Steve", "Timo", "Warwick", "Bill", "Eric", "Keizo", "Ken", "Kevin", "Michael", "Mike", "Paul", "Stephen", "Steve", "Timo", "Yitzhak", "Andy",
    "Gregg", "Janne", "Keni", "Mike", "Olaf", "Richard", "Andy", "Chris", "Dean", "Jon", "Jonathan", "Kevin", "Wang", "Eric", "Marvin", "Warwick",
    "Alex", "Dion", "Michael", "Helge", "Ron", "Timo", "Joshua", "Pat",
];

/// What a bubble carries along (`struct container`).
enum Cargo {
    Objects(Pos, Vec<ObjectId>),
    Monster(Pos, MonsterId),
    Hero(Pos),
    Trap(Trap),
}

fn bubble_cells(b: &Bubble) -> Vec<Pos> {
    let mut out = Vec::new();
    for (j, row) in b.rows.iter().enumerate() {
        for i in 0..b.width {
            if row & (1 << i) != 0 {
                out.push(Pos::new(b.x + i, b.y + j as i32));
            }
        }
    }
    out
}

impl Game {
    fn special_is(&self, name: &str) -> bool {
        self.lvl().special.as_deref() == Some(name)
    }

    /// Messages and events on reaching a level (the tail of
    /// `goto_level()`).
    pub(crate) fn endgame_arrival(&mut self, from: LevelKey, first_visit: bool) {
        let here = self.here();
        let hell = |g: &Game, k: LevelKey| g.w.dungeon.info(k.dungeon).is_some_and(|d| d.hellish);
        if !hell(self, from) && hell(self, here) && self.special_is("valley") {
            self.msg("You arrive at the Valley of the Dead...");
            self.msg("The odor of burnt flesh and decay pervades the air.");
            self.msg("You hear groans and moans everywhere.");
        }
        if self.in_endgame() {
            if first_visit && self.special_is("astral") {
                self.final_level();
            } else if from.dungeon != here.dungeon && self.hero_has_amulet() {
                self.resurrect();
            }
        }
        if !self.lvl().bubbles.is_empty() {
            self.move_bubbles();
        } else if self.lvl().flags.fumaroles {
            self.fumaroles();
        }
    }

    /// Once a turn on the Planes.
    pub(crate) fn planes_tick(&mut self) {
        if !self.lvl().bubbles.is_empty() {
            self.move_bubbles();
        } else if self.lvl().flags.fumaroles {
            self.fumaroles();
        }
    }

    // ----- water and air -----

    /// `setup_waterlevel()`: everything not drawn is water (or air), and
    /// bubbles (or clouds) are scattered over it.
    pub(crate) fn setup_plane(&mut self) {
        let water = self.special_is("water");
        if !water && !self.special_is("air") {
            return;
        }
        let base = if water { Terrain::Water } else { Terrain::Air };
        let lvl = self.lvl_mut();
        for p in Pos::all() {
            if lvl.terrain(p) == Terrain::Stone {
                lvl.set_terrain(p, base);
            }
            lvl.memory[p].terrain = Some(base);
        }
        let (xskip, yskip) = if water { (10 + self.rng().rn2(10), 4 + self.rng().rn2(4)) } else { (6 + self.rng().rn2(4), 3 + self.rng().rn2(3)) };
        let mut x = BX_MIN;
        while x <= BX_MAX {
            let mut y = BY_MIN;
            while y <= BY_MAX {
                let n = self.rng().rn2(7) as usize;
                self.make_bubble(x, y, n);
                y += yskip;
            }
            x += xskip;
        }
    }

    /// `mk_bubble()`.
    fn make_bubble(&mut self, mut x: i32, mut y: i32, n: usize) {
        if x >= BX_MAX || y >= BY_MAX {
            return;
        }
        let (w, rows) = BUBBLE_MASKS[n.min(BUBBLE_MASKS.len() - 1)];
        let h = rows.len() as i32;
        if x + w - 1 > BX_MAX {
            x = BX_MAX - w + 1;
        }
        if y + h - 1 > BY_MAX {
            y = BY_MAX - h + 1;
        }
        let dx = 1 - self.rng().rn2(3);
        let dy = 1 - self.rng().rn2(3);
        self.lvl_mut().bubbles.push(Bubble { x, y, dx, dy, width: w, rows: rows.to_vec() });
        let i = self.lvl().bubbles.len() - 1;
        self.move_bubble(i, 0, 0, Vec::new());
    }

    /// `movebubbles()`.
    fn move_bubbles(&mut self) {
        let water = self.special_is("water");
        let n = self.lvl().bubbles.len();
        let order = |up: bool| -> Vec<usize> { if up { (0..n).collect() } else { (0..n).rev().collect() } };
        let mut cargo: Vec<Vec<Cargo>> = (0..n).map(|_| Vec::new()).collect();
        if water {
            for i in order(self.lvl().bubbles_up) {
                for p in bubble_cells(&self.lvl().bubbles[i]) {
                    if !p.is_ok() {
                        continue;
                    }
                    let pile = self.lvl().objects_at(p).to_vec();
                    if !pile.is_empty() {
                        for o in &pile {
                            self.detach_object(*o);
                        }
                        cargo[i].push(Cargo::Objects(p, pile));
                    }
                    if let Some(m) = self.monster_at(p) {
                        self.unplace_monster(m);
                        cargo[i].push(Cargo::Monster(p, m));
                    }
                    if self.w.hero.pos == p {
                        cargo[i].push(Cargo::Hero(p));
                    }
                    if let Some(t) = self.lvl_mut().remove_trap(p) {
                        cargo[i].push(Cargo::Trap(t));
                    }
                    self.lvl_mut().set_terrain(p, Terrain::Water);
                    if let Some(c) = self.lvl_mut().cells.get_mut(p) {
                        c.lit = false;
                    }
                }
            }
        } else {
            for p in Pos::all() {
                let edge = p.x < BX_MIN || p.x > BX_MAX || p.y < BY_MIN || p.y > BY_MAX;
                let xedge = p.x < BX_MIN || p.x > BX_MAX;
                let cloud = edge && self.rng().rn2(if xedge { 3 } else { 5 }) == 0;
                let lvl = self.lvl_mut();
                lvl.set_terrain(p, if cloud { Terrain::Cloud } else { Terrain::Air });
                if let Some(c) = lvl.cells.get_mut(p) {
                    c.lit = true;
                }
            }
        }
        let up = !self.lvl().bubbles_up;
        self.lvl_mut().bubbles_up = up;
        for i in order(up) {
            let (bdx, bdy) = (self.lvl().bubbles[i].dx, self.lvl().bubbles[i].dy);
            let rx = self.rng().rn2(3);
            let ry = self.rng().rn2(3);
            let dx = bdx + 1 - if bdx == 0 { rx } else { i32::from(rx != 0) };
            let dy = bdy + 1 - if bdy == 0 { ry } else { i32::from(ry != 0) };
            let load = std::mem::take(&mut cargo[i]);
            self.move_bubble(i, dx, dy, load);
        }
        self.update_vision();
    }

    /// `mv_bubble()`: drift (clouds only now and then), bounce off the
    /// edges, redraw, and set down what the bubble carries.
    fn move_bubble(&mut self, i: usize, mut dx: i32, mut dy: i32, load: Vec<Cargo>) {
        let water = self.special_is("water");
        let moves = water || self.rng().rn2(6) == 0;
        let mut b = self.lvl().bubbles[i].clone();
        let h = b.rows.len() as i32;
        if moves {
            dx = dx.signum();
            dy = dy.signum();
            b.x = b.x.clamp(BX_MIN, BX_MAX - b.width + 1);
            b.y = b.y.clamp(BY_MIN, BY_MAX - h + 1);
            if (b.x == BX_MIN && dx < 0) || (b.x + b.width - 1 == BX_MAX && dx > 0) {
                dx = -dx;
            }
            if (b.y == BY_MIN && dy < 0) || (b.y + h - 1 == BY_MAX && dy > 0) {
                dy = -dy;
            }
            b.x += dx;
            b.y += dy;
        }
        for p in bubble_cells(&b) {
            let lvl = self.lvl_mut();
            lvl.set_terrain(p, if water { Terrain::Air } else { Terrain::Cloud });
            if let Some(c) = lvl.cells.get_mut(p) {
                c.lit = true;
            }
        }
        for c in load {
            match c {
                Cargo::Objects(p, pile) => {
                    let to = p.offset(dx, dy);
                    for o in pile {
                        self.place_here(o, to);
                    }
                }
                Cargo::Monster(p, m) => {
                    let to = p.offset(dx, dy);
                    let key = self.here();
                    let free = self.monster_at(to).is_none() && to != self.w.hero.pos;
                    match if free { Some(to) } else { self.free_spot_near(to) } {
                        Some(q) => self.place_monster(m, key, q),
                        None => self.place_monster(m, key, p),
                    }
                }
                Cargo::Hero(p) => {
                    let to = p.offset(dx, dy);
                    if let Some(m) = self.monster_at(to) {
                        if let Some(q) = self.free_spot_near(to) {
                            self.move_monster(m, q);
                        }
                    }
                    let from = self.w.hero.pos;
                    self.w.hero.pos = to;
                    self.ball_follows();
                    self.event(crate::event::GameEvent::HeroMoved { from, to });
                }
                Cargo::Trap(mut t) => {
                    t.pos = t.pos.offset(dx, dy);
                    self.lvl_mut().traps.push(t);
                }
            }
        }
        if moves {
            b.dx = dx;
            b.dy = dy;
        }
        self.lvl_mut().bubbles[i] = b;
    }

    /// `maybe_adjust_hero_bubble()`: the hero's bubble may follow his lead.
    pub(crate) fn adjust_hero_bubble(&mut self, dir: Dir) {
        if !self.special_is("water") {
            return;
        }
        let hero = self.w.hero.pos;
        let Some(i) = self.lvl().bubbles.iter().position(|b| bubble_cells(b).contains(&hero)) else { return };
        if self.rng().rn2(2) == 0 {
            let (dx, dy) = dir.delta();
            let b = &mut self.lvl_mut().bubbles[i];
            b.dx = dx;
            b.dy = dy;
        }
    }

    /// `fumaroles()`: poison gas from the lava.
    fn fumaroles(&mut self) {
        let mut nmax = self.rng().rn2(3);
        let mut sizemin = 5;
        if self.special_is("fire") {
            nmax += 1;
            sizemin += 5;
        }
        let (mut heard, mut loud) = (false, false);
        for _ in 0..nmax {
            let p = Pos::new(self.rng().rn1(COLNO - 4, 3), self.rng().rn1(ROWNO - 4, 3));
            if self.lvl().terrain(p) == Terrain::Lava {
                let size = self.rng().rn1(10, sizemin) as usize;
                let damage = self.rng().rn1(10, 5);
                self.create_gas_cloud(p, size, damage, false);
                heard = true;
                loud |= p.dist2(self.w.hero.pos) < 15;
            }
        }
        if heard && !self.hero_has(Property::Deaf) {
            self.msg(format!("You hear a {}whoosh!", if loud { "loud " } else { "" }));
        }
    }

    /// Magic mapping on a `nommap` level.
    pub(crate) fn mind_filled_with_crazy_lines(&mut self) {
        self.msg("Your mind is filled with crazy lines!");
        if self.hero_has(Property::Halluc) {
            self.msg("Wow!  Modern art.");
        } else {
            self.msg("Your head spins in bewilderment.");
        }
        let t = self.rng().rnd(30);
        self.w.hero.props.add_timeout(Property::Confusion, t);
    }

    // ----- the Astral Plane -----

    /// `final_level()`: minions and priests of other gods turn on the
    /// hero, some rival adventurers are here too, and a worthy hero gets a
    /// guardian angel.
    fn final_level(&mut self) {
        let mine = self.w.hero.alignment.value();
        for m in self.monsters_here() {
            let Some(x) = self.mon(m).cloned() else { continue };
            let align = match x.role {
                MonsterRole::Priest { alignment, .. } => Some(alignment),
                _ => x.minion_align,
            };
            if align.is_some_and(|a| a != mine) {
                if let Some(mm) = self.mon_mut(m) {
                    mm.peaceful = false;
                    mm.tame = None;
                }
            }
        }
        let n = self.rng().rn1(4, 3);
        self.create_mplayers(n, true);
        self.guardian_angel();
    }

    /// `gain_guardian_angel()`.
    fn guardian_angel(&mut self) {
        let Some(angel) = self.cat.monster_id("ANGEL") else { return };
        let mine = self.w.hero.alignment.value();
        if self.hero_has(Property::Conflict) {
            self.msg("A voice booms:");
            self.msg("\"Thy desire for conflict shall be fulfilled!\"");
            for _ in 0..self.rng().rn1(3, 2) {
                let Some(p) = self.free_spot_near(self.w.hero.pos) else { break };
                if let Some(a) = self.make_monster(angel, p, MakeOpts { peaceful: Some(false), asleep: Some(false), group: false, no_items: false, no_wait: false }) {
                    if let Some(m) = self.mon_mut(a) {
                        m.minion_align = Some(mine);
                    }
                }
            }
            return;
        }
        if self.w.hero.alignment_record <= 8 {
            return;
        }
        self.msg("A voice whispers:");
        self.msg("\"Thou hast been worthy of me!\"");
        let Some(p) = self.free_spot_near(self.w.hero.pos) else { return };
        let Some(a) = self.make_monster(angel, p, MakeOpts { peaceful: Some(true), asleep: Some(false), group: false, no_items: false, no_wait: false }) else { return };
        let lvl = self.rng().rn1(8, 15);
        let hp = self.rng().d(lvl, 10) + 30 + self.rng().rnd(30);
        if let Some(m) = self.mon_mut(a) {
            m.minion_align = Some(mine);
            m.tame = Some(10);
            m.mlevel = lvl;
            m.hp = hp;
            m.hpmax = hp;
        }
        self.msg(if self.blind() { "You feel the presence of a friendly angel near you." } else { "An angel appears near you." });
        let weapon = match self.select_hwep(a) {
            Some(w) => w,
            None => match self.mongets(a, "SILVER_SABER") {
                Some(w) => w,
                None => return,
            },
        };
        let bonus = self.rng().rnd(4);
        if let Some(w) = self.obj_mut(weapon) {
            w.buc = Buc::Blessed;
            if w.spe < 4 {
                w.spe += bonus;
            }
        }
        let reflects = self.mon(a).is_some_and(|m| m.worn.iter().any(|o| self.is_kind(*o, "SHIELD_OF_REFLECTION")));
        if !reflects {
            self.mongets(a, "AMULET_OF_REFLECTION");
            self.m_dowear(a, true);
        }
    }

    /// `mk_artifact(otmp, A_NONE, ...)`: a not-yet-made artifact of this
    /// base type, if there is one.
    fn artifact_for_base(&mut self, base: &str) -> Option<ArtifactKind> {
        let picks: Vec<ArtifactKind> = (0..self.cat.artifacts.len())
            .map(|i| ArtifactKind(i as u16))
            .filter(|k| {
                let a = self.cat.artifact(*k);
                a.base == base && !a.has(ArtifactFlag::NoGen) && !self.w.objects.iter().any(|(_, o)| o.artifact == Some(*k))
            })
            .collect();
        self.rng().choose(&picks).copied()
    }

    /// `rnd_class()`: one object type from a range of the object table,
    /// weighted by generation probability.
    pub(crate) fn rnd_class(&mut self, first: &str, last: &str) -> Option<ObjectKind> {
        let (a, b) = (self.cat.object_id(first)?.0, self.cat.object_id(last)?.0);
        let kinds: Vec<ObjectKind> = (a..=b).map(ObjectKind).collect();
        let sum: i32 = kinds.iter().map(|k| self.cat.object(*k).probability).sum();
        if sum == 0 {
            let i = self.rng().rn2(kinds.len() as i32) as usize;
            return Some(kinds[i]);
        }
        let mut x = self.rng().rnd(sum);
        for k in kinds {
            x -= self.cat.object(k).probability;
            if x <= 0 {
                return Some(k);
            }
        }
        None
    }

    /// `create_mplayers()`.
    fn create_mplayers(&mut self, num: i32, special: bool) {
        let species: Vec<String> = self.cat.roles.iter().map(|r| r.monster.clone()).collect();
        for _ in 0..num {
            let i = self.rng().rn2(species.len() as i32) as usize;
            let Some(kind) = self.cat.monster_id(&species[i]) else { continue };
            let mut spot = None;
            for _ in 0..=50 {
                let p = Pos::new(self.rng().rn1(COLNO - 4, 2), self.rng().rnd(ROWNO - 2));
                if self.lvl().is_empty_floor(p) && p != self.w.hero.pos {
                    spot = Some(p);
                    break;
                }
            }
            let Some(p) = spot else { return };
            self.mk_mplayer(kind, p, special);
        }
    }

    fn mplayer_armor(&mut self, id: MonsterId, kind: Option<ObjectKind>) {
        let Some(k) = kind else { return };
        let o = self.make_object(k, false);
        let erodeproof = self.rng().rn2(3) == 0;
        let curse = self.rng().rn2(3) == 0;
        let bless = self.rng().rn2(3) == 0;
        let spe = if self.rng().rn2(10) != 0 {
            if self.rng().rn2(3) != 0 { self.rng().rn2(5) } else { self.rng().rn1(4, 4) }
        } else {
            -self.rng().rnd(3)
        };
        if let Some(x) = self.obj_mut(o) {
            x.eroded = 0;
            x.erode_proof = erodeproof;
            if curse {
                x.buc = Buc::Cursed;
            }
            if bless {
                x.buc = Buc::Blessed;
            }
            x.spe = spe;
        }
        self.give_monster(o, id);
    }

    /// `get_mplname()`: one of the developers, "the" a rank title.
    fn mplayer_name(&mut self, id: MonsterId) -> String {
        let taken: Vec<String> = self.monsters_here().into_iter().filter_map(|m| self.mon(m).and_then(|x| x.name.clone())).collect();
        let female = self.mon(id).is_some_and(|m| self.cat.monster(m.kind).has(MonFlag::Female));
        let mut dev = None;
        for _ in 0..100 {
            let d = DEVELOPERS[self.rng().rn2(DEVELOPERS.len() as i32) as usize];
            if !taken.iter().any(|t| t.starts_with(d)) {
                dev = Some(d);
                break;
            }
        }
        let first = match dev {
            None => if female { "Eve" } else { "Adam" }.to_string(),
            Some(d) if female && d != "Janet" => if self.rng().rn2(2) != 0 { "Maud" } else { "Eve" }.to_string(),
            Some(d) => d.to_string(),
        };
        let is_female = female || first == "Janet";
        if let Some(m) = self.mon_mut(id) {
            m.female = is_female;
        }
        let Some(m) = self.mon(id).cloned() else { return first };
        let species = self.cat.monster(m.kind).id.clone();
        let rank = self.cat.roles.iter().find(|r| r.monster == species).map(|role| {
            let idx = if m.mlevel < 3 { 0 } else { ((m.mlevel - 2) / 4 + 1).min(8) as usize };
            let r = &role.ranks[idx.min(role.ranks.len().saturating_sub(1))];
            if is_female { r.female.clone().unwrap_or(r.male.clone()) } else { r.male.clone() }
        });
        match rank {
            Some(r) => format!("{first} the {r}"),
            None => first,
        }
    }

    /// `mk_mplayer()`: a rival adventurer, endgame-strong when `special`.
    pub(crate) fn mk_mplayer(&mut self, kind: nethack_content::MonsterKind, p: Pos, special: bool) -> Option<MonsterId> {
        let id = self.make_monster(kind, p, MakeOpts { peaceful: Some(false), asleep: Some(false), group: false, no_items: true, no_wait: false })?;
        let lvl = if special { self.rng().rn1(16, 15) } else { self.rng().rnd(16) };
        let hp = self.rng().d(lvl, 10) + if special { 30 + self.rng().rnd(30) } else { 30 };
        if let Some(m) = self.mon_mut(id) {
            m.mlevel = lvl;
            m.hp = hp;
            m.hpmax = hp;
        }
        if special {
            let name = self.mplayer_name(id);
            if let Some(m) = self.mon_mut(id) {
                m.name = Some(name);
            }
            self.mongets(id, "FAKE_AMULET_OF_YENDOR");
        }
        let kid = |g: &Game, s: &str| g.cat.object_id(s);
        let mut weapon = if self.rng().rn2(2) == 0 { kid(self, "LONG_SWORD") } else { self.rnd_class("SPEAR", "BULLWHIP") };
        let mut armor = self.rnd_class("GRAY_DRAGON_SCALE_MAIL", "YELLOW_DRAGON_SCALE_MAIL");
        let mut cloak = if self.rng().rn2(8) == 0 { None } else { self.rnd_class("OILSKIN_CLOAK", "CLOAK_OF_DISPLACEMENT") };
        let mut helm = if self.rng().rn2(8) == 0 { None } else { self.rnd_class("ELVEN_LEATHER_HELM", "HELM_OF_TELEPATHY") };
        let mut shield = if self.rng().rn2(8) == 0 { None } else { self.rnd_class("ELVEN_SHIELD", "SHIELD_OF_REFLECTION") };
        let brilliance = kid(self, "HELM_OF_BRILLIANCE");
        let telepathy = kid(self, "HELM_OF_TELEPATHY");
        let heavy = |g: &mut Game| g.rnd_class("PLATE_MAIL", "CHAIN_MAIL");
        match self.cat.monster(kind).id.as_str() {
            "ARCHEOLOGIST" => {
                if self.rng().rn2(2) != 0 {
                    weapon = kid(self, "BULLWHIP");
                }
            }
            "BARBARIAN" => {
                if self.rng().rn2(2) != 0 {
                    weapon = { let first = self.rng().rn2(2) != 0; kid(self, if first { "TWO_HANDED_SWORD" } else { "BATTLE_AXE" }) };
                    shield = None;
                }
                if self.rng().rn2(2) != 0 {
                    armor = heavy(self);
                }
                if helm == brilliance {
                    helm = None;
                }
            }
            "CAVE_DWELLER" | "CAVEMAN" | "CAVEWOMAN" => {
                if self.rng().rn2(4) != 0 {
                    weapon = kid(self, "MACE");
                } else if self.rng().rn2(2) != 0 {
                    weapon = kid(self, "CLUB");
                }
                if helm == brilliance {
                    helm = None;
                }
            }
            "HEALER" => {
                if self.rng().rn2(4) != 0 {
                    weapon = kid(self, "QUARTERSTAFF");
                } else if self.rng().rn2(2) != 0 {
                    weapon = { let first = self.rng().rn2(2) != 0; kid(self, if first { "UNICORN_HORN" } else { "SCALPEL" }) };
                }
                if self.rng().rn2(4) != 0 {
                    helm = if self.rng().rn2(2) != 0 { brilliance } else { telepathy };
                }
                if self.rng().rn2(2) != 0 {
                    shield = None;
                }
            }
            "KNIGHT" => {
                if self.rng().rn2(4) != 0 {
                    weapon = kid(self, "LONG_SWORD");
                }
                if self.rng().rn2(2) != 0 {
                    armor = heavy(self);
                }
            }
            "MONK" => {
                weapon = if self.rng().rn2(3) == 0 { kid(self, "SHURIKEN") } else { None };
                armor = None;
                cloak = kid(self, "ROBE");
                if self.rng().rn2(2) != 0 {
                    shield = None;
                }
            }
            "CLERIC" | "PRIEST" | "PRIESTESS" => {
                if self.rng().rn2(2) != 0 {
                    weapon = kid(self, "MACE");
                }
                if self.rng().rn2(2) != 0 {
                    armor = heavy(self);
                }
                if self.rng().rn2(4) != 0 {
                    cloak = kid(self, "ROBE");
                }
                if self.rng().rn2(4) != 0 {
                    helm = if self.rng().rn2(2) != 0 { brilliance } else { telepathy };
                }
                if self.rng().rn2(2) != 0 {
                    shield = None;
                }
            }
            "RANGER" => {
                if self.rng().rn2(2) != 0 {
                    weapon = kid(self, "ELVEN_DAGGER");
                }
            }
            "ROGUE" => {
                if self.rng().rn2(2) != 0 {
                    weapon = { let first = self.rng().rn2(2) != 0; kid(self, if first { "SHORT_SWORD" } else { "ORCISH_DAGGER" }) };
                }
            }
            "SAMURAI" => {
                if self.rng().rn2(2) != 0 {
                    weapon = kid(self, "KATANA");
                }
            }
            "VALKYRIE" => {
                if self.rng().rn2(2) != 0 {
                    weapon = kid(self, "WAR_HAMMER");
                }
                if self.rng().rn2(2) != 0 {
                    armor = heavy(self);
                }
            }
            "WIZARD" => {
                if self.rng().rn2(4) != 0 {
                    weapon = { let first = self.rng().rn2(2) != 0; kid(self, if first { "QUARTERSTAFF" } else { "ATHAME" }) };
                }
                if self.rng().rn2(2) != 0 {
                    armor = { let first = self.rng().rn2(2) != 0; kid(self, if first { "BLACK_DRAGON_SCALE_MAIL" } else { "SILVER_DRAGON_SCALE_MAIL" }) };
                    cloak = kid(self, "CLOAK_OF_MAGIC_RESISTANCE");
                }
                if self.rng().rn2(4) != 0 {
                    helm = brilliance;
                }
                shield = None;
            }
            _ => {}
        }
        let war_hammer = weapon == kid(self, "WAR_HAMMER");
        if let Some(wk) = weapon {
            let w = self.make_object(wk, true);
            let mut spe = if special { self.rng().rn1(5, 4) } else { self.rng().rn2(4) };
            let proof = self.rng().rn2(3) == 0;
            let def = self.cat.object(wk).clone();
            let artifact = if special && self.rng().rn2(2) != 0 { self.artifact_for_base(&def.id) } else { None };
            let extra = if artifact.is_none() && def.mergeable && (def.ammo || def.skill.as_deref().is_some_and(|s| s.contains("DAGGER") || s.contains("SPEAR") || s.contains("SHURIKEN"))) {
                self.rng().rn2(if def.skill.as_deref().is_some_and(|s| s.contains("SPEAR")) { 4 } else { 8 })
            } else {
                0
            };
            if artifact.is_some_and(|a| self.cat.artifact(a).id == "MAGICBANE") {
                spe = self.rng().rnd(4);
            }
            if let Some(x) = self.obj_mut(w) {
                x.eroded = 0;
                x.spe = spe;
                x.erode_proof = proof;
                x.quantity += extra;
                x.artifact = artifact;
            }
            self.give_monster(w, id);
        }
        if special {
            if self.rng().rn2(10) == 0 {
                let stone = if self.rng().rn2(3) != 0 { "LUCKSTONE" } else { "LOADSTONE" };
                self.mongets(id, stone);
            }
            for k in [armor, cloak, helm, shield] {
                self.mplayer_armor(id, k);
            }
            if war_hammer {
                let g = kid(self, "GAUNTLETS_OF_POWER");
                self.mplayer_armor(id, g);
            } else if self.rng().rn2(8) != 0 {
                let g = self.rnd_class("LEATHER_GLOVES", "GAUNTLETS_OF_DEXTERITY");
                self.mplayer_armor(id, g);
            }
            if self.rng().rn2(8) != 0 {
                let b = self.rnd_class("LOW_BOOTS", "LEVITATION_BOOTS");
                self.mplayer_armor(id, b);
            }
            self.m_dowear(id, true);
            let gems = if self.rng().rn2(3) != 0 { self.rng().rn2(3) } else { self.rng().rn2(16) };
            for _ in 0..gems {
                if let Some(k) = self.rnd_class("DILITHIUM_CRYSTAL", "JADE") {
                    let o = self.make_object(k, true);
                    self.give_monster(o, id);
                }
            }
            let gold = self.rng().rn2(1000);
            if gold > 0 {
                let g = self.kind_of("GOLD_PIECE");
                let o = self.make_object(g, false);
                if let Some(x) = self.obj_mut(o) {
                    x.quantity = gold;
                }
                self.give_monster(o, id);
            }
            for _ in 0..self.rng().rn2(10) {
                if let Some(o) = self.make_random_object(None) {
                    self.give_monster(o, id);
                }
            }
        }
        for _ in 0..self.rng().rnd(3) {
            if let Some(item) = self.rnd_offensive_item(id) {
                self.mongets(id, item);
            }
        }
        for _ in 0..self.rng().rnd(3) {
            if let Some(item) = self.rnd_defensive_item(id) {
                self.mongets(id, item);
            }
        }
        for _ in 0..self.rng().rnd(3) {
            if let Some(item) = self.rnd_misc_item(id) {
                self.mongets(id, item);
            }
        }
        Some(id)
    }

    // ----- offering the Amulet -----

    pub(crate) fn altar_god(&self, align: i32) -> String {
        if align == -128 {
            "Moloch".into()
        } else {
            self.god_name(Alignment::from_value(align))
        }
    }

    /// `dosacrifice()` for the Amulet of Yendor and its imitations.
    pub(crate) fn offer_amulet(&mut self, amulet: ObjectId) -> Act {
        let Some(altar) = self.lvl().altar_at(self.w.hero.pos).cloned() else { return Act::Free };
        let mine = self.w.hero.alignment.value();
        let real = self.is_kind(amulet, "AMULET_OF_YENDOR");
        let known = self.obj(amulet).is_some_and(|o| o.known);
        if !real {
            if !altar.high && !known {
                self.offer_too_soon(altar.alignment);
                return Act::Took;
            }
            self.msg("You hear a nearby thunderclap.");
            if !known {
                self.msg("You realize you have made a mistake.");
                if let Some(o) = self.obj_mut(amulet) {
                    o.known = true;
                }
                self.w.hero.luck -= 1;
            } else {
                self.w.hero.luck -= 3;
                self.w.hero.alignment_record -= 1;
                self.w.hero.god_anger += 3;
            }
            return Act::Took;
        }
        if !altar.high {
            self.offer_too_soon(altar.alignment);
            return Act::Took;
        }
        let god = self.altar_god(altar.alignment);
        let my_god = self.god_name(self.w.hero.alignment);
        if matches!(self.obj(amulet).map(|o| o.loc), Some(ObjLoc::Hero)) {
            self.detach_object(amulet);
        }
        self.destroy_object(amulet);
        self.msg(format!("You offer the Amulet of Yendor to {god}..."));
        if altar.alignment == -128 {
            self.w.hero.alignment_record = self.w.hero.alignment_record.min(-99);
            self.msg("An invisible choir chants, and you are bathed in darkness...");
            self.msg(format!("Moloch shrugs and retains dominion over {my_god},"));
            self.msg("then mercilessly snuffs out your life.");
            self.hero_dies("killed by Moloch's indifference", EndKind::Died);
            if !self.is_over() {
                self.msg("Moloch snarls and tries again...");
                self.msg("A cloud of black smoke surrounds you...");
                self.hero_dies("escaped", EndKind::Escaped);
            }
        } else if altar.alignment != mine {
            self.w.hero.alignment_record -= 99;
            self.msg(format!("{god} accepts your gift, and gains dominion over {my_god}..."));
            self.msg(format!("{my_god} is enraged..."));
            self.msg(format!("Fortunately, {god} permits you to live..."));
            self.msg("A cloud of orange smoke surrounds you...");
            self.hero_dies("escaped (in celestial disgrace)", EndKind::Escaped);
        } else {
            self.w.hero.alignment_record += 10;
            self.msg("An invisible choir sings, and you are bathed in radiance...");
            let voice = ["booms out", "thunders", "rings out", "booms"][self.rng().rn2(4) as usize];
            self.msg(format!("The voice of {god} {voice}:"));
            self.msg("\"Mortal, thou hast done well!\"");
            self.msg("\"In return for thy service, I grant thee the gift of Immortality!\"");
            let title = if self.w.hero.gender == crate::hero::Gender::Female { "Demigoddess" } else { "Demigod" };
            self.msg(format!("You ascend to the status of {title}..."));
            self.hero_dies("ascended", EndKind::Ascended);
        }
        Act::Took
    }

    /// `offer_too_soon()`.
    fn offer_too_soon(&mut self, altar: i32) {
        let hell = self.w.dungeon.info(self.here().dungeon).is_some_and(|d| d.hellish);
        if altar == -128 && hell {
            self.msg("You feel that Moloch is displeased.");
            self.w.hero.luck -= 1;
            return;
        }
        let feel = if self.hero_has(Property::Halluc) {
            "homesick"
        } else if altar == self.w.hero.alignment.value() {
            "ashamed"
        } else {
            "foolish"
        };
        self.msg(format!("You feel {feel}."));
    }
}
