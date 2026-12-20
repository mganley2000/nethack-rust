//! Hiding monsters (`hideunder()`, `restrap()`, `hide_monst()`,
//! `maybe_unhide_at()` in `src/mon.c`, `set_mimic_sym()` in
//! `src/makemon.c`, and the reveals in `src/uhitm.c`, `src/hack.c`, and
//! `src/detect.c`): snakes and spiders under objects, eels under water,
//! piercers on the ceiling, and mimics passing for objects or furniture.

use nethack_content::{DamageType, MonFlag, MonsterClass, MonsterDef, MonsterKind, ObjectClass, Property, Resist};

use crate::entity::{Buc, Disguise, Object};
use crate::game::{Act, Game};
use crate::geom::Pos;
use crate::ids::MonsterId;
use crate::naming::{an, capitalize, plural};
use crate::view::ObjectGlyph;
use crate::world::{DoorState, RoomKind, Terrain};

/// What a mimic copies (`syms[]`): `None` for furniture, `Some(Illobj)`
/// for the strange object (`S_MIMIC_DEF`), otherwise an object class.
const MIMIC_SYMS: [Option<ObjectClass>; 17] = [
    None,
    None,
    Some(ObjectClass::Ring),
    Some(ObjectClass::Wand),
    Some(ObjectClass::Weapon),
    Some(ObjectClass::Food),
    Some(ObjectClass::Coin),
    Some(ObjectClass::Scroll),
    Some(ObjectClass::Potion),
    Some(ObjectClass::Armor),
    Some(ObjectClass::Amulet),
    Some(ObjectClass::Tool),
    Some(ObjectClass::Rock),
    Some(ObjectClass::Gem),
    Some(ObjectClass::Spbook),
    Some(ObjectClass::Illobj),
    Some(ObjectClass::Illobj),
];

/// Furniture a mimic may pass for (`furnsyms[]`).
const MIMIC_FURNITURE: [Terrain; 8] = [
    Terrain::Stairs { up: true },
    Terrain::Stairs { up: true },
    Terrain::Stairs { up: false },
    Terrain::Stairs { up: false },
    Terrain::Altar,
    Terrain::Grave,
    Terrain::Throne,
    Terrain::Sink,
];

/// `locomotion()`: how a creature does `verb` ("hide", "dive").
fn locomotion<'a>(def: &MonsterDef, verb: &'a str) -> &'a str {
    if def.has(MonFlag::Fly) {
        "fly"
    } else if def.has(MonFlag::Slithy) {
        "slither"
    } else if def.has(MonFlag::Amorphous) {
        "ooze"
    } else if def.speed == 0 {
        "wiggle"
    } else if def.has(MonFlag::NoLimbs) {
        "crawl"
    } else {
        verb
    }
}

impl Game {
    /// `hides_under()`: conceals itself beneath objects.
    pub(crate) fn hides_under(&self, kind: MonsterKind) -> bool {
        self.cat.monster(kind).has(MonFlag::Conceal)
    }

    /// `is_hider()`: mimics, piercers, trappers, and lurkers.
    pub(crate) fn is_hider(&self, kind: MonsterKind) -> bool {
        self.cat.monster(kind).has(MonFlag::Hide)
    }

    /// `ceiling_hider()`: piercers and lurkers above.
    fn ceiling_hider(&self, kind: MonsterKind) -> bool {
        let d = self.cat.monster(kind);
        d.has(MonFlag::Hide) && ((d.has(MonFlag::Cling) && d.class != MonsterClass::Mimic) || d.has(MonFlag::Fly))
    }

    /// `has_ceiling()`: everywhere but the Planes other than Earth.
    pub(crate) fn has_ceiling(&self) -> bool {
        !self.in_endgame() || self.lvl().special.as_deref() == Some("earth")
    }

    fn is_pool(&self, p: Pos) -> bool {
        matches!(self.lvl().terrain(p), Terrain::Pool | Terrain::Moat | Terrain::Water)
    }

    /// A hidden monster or one passing for an object or furniture.
    pub(crate) fn is_concealed(&self, id: MonsterId) -> bool {
        self.mon(id).is_some_and(|m| m.hidden || matches!(m.disguise, Some(Disguise::Object { .. } | Disguise::Furniture(_))))
    }

    /// `can_hide_under_obj()` for the pile at `p`: anything but a few
    /// coins, and no trap other than a pit.
    pub(crate) fn can_hide_under_pile(&self, p: Pos) -> bool {
        let lvl = self.lvl();
        if lvl.trap_at(p).is_some_and(|t| !t.kind.is_pit()) {
            return false;
        }
        let mut coins = 0;
        for o in lvl.objects_at(p) {
            let Some(x) = self.obj(*o) else { continue };
            if self.cat.object(x.kind).class != ObjectClass::Coin {
                return true;
            }
            coins += x.quantity;
            if coins >= 10 {
                return true;
            }
        }
        false
    }

    fn petrifying_corpse(&self, o: crate::ids::ObjectId) -> bool {
        self.is_kind(o, "CORPSE") && self.obj(o).and_then(|x| x.corpse_of).is_some_and(|k| matches!(self.cat.monster(k).id.as_str(), "COCKATRICE" | "CHICKATRICE"))
    }

    /// "a dagger", "3 arrows" without the count: `ansimpleoname()`.
    fn an_simple_name(&self, o: crate::ids::ObjectId) -> String {
        let name = self.xname(o);
        if self.obj(o).is_some_and(|x| x.quantity > 1) {
            plural(&name)
        } else {
            an(&name)
        }
    }

    /// `hideunder()`: try to hide where the monster stands. Returns
    /// whether it is hidden now.
    pub(crate) fn hide_under(&mut self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id).cloned() else { return false };
        let def = self.cat.monster(m.kind).clone();
        let p = m.pos;
        let seeit = !self.in_mklev && self.sense_monster(id) == Some(false);
        let mut seen: Option<(String, &str)> = None;
        let held = self.w.hero.held_by == Some(id);
        let trapped = m.trapped.is_some() || self.lvl().trap_at(p).is_some_and(|t| !t.kind.is_pit());
        let undetected = if held || trapped {
            false
        } else if def.class == MonsterClass::Eel {
            if seeit {
                seen = Some(("the water".into(), "dive"));
            }
            self.is_pool(p) && self.lvl().special.as_deref() != Some("water")
        } else if def.has(MonFlag::Conceal)
            && !self.lvl().objects_at(p).is_empty()
            && self.can_hide_under_pile(p)
            && !(m.is_tame() && self.lvl().objects_at(p).iter().any(|o| self.obj(*o).is_some_and(|x| x.buc == Buc::Cursed)))
            && !self.lvl().terrain(p).is_liquid()
        {
            let pile = self.lvl().objects_at(p).to_vec();
            if seeit {
                seen = Some((self.an_simple_name(pile[0]), locomotion(&def, "hide")));
            }
            def.resists(Resist::Stone) || pile.iter().any(|o| !self.petrifying_corpse(*o))
        } else {
            false
        };
        let name = self.mon_nam(id);
        if let Some(mm) = self.mon_mut(id) {
            mm.hidden = undetected;
        }
        if undetected {
            if let Some((what, verb)) = seen {
                self.msg(format!("You see {name} {verb} under {what}."));
            }
        }
        undetected
    }

    /// `restrap()`: an unwatched hider may hide again. Returns whether it
    /// did; `unseen` treats its spot as out of the hero's sight.
    fn restrap(&mut self, id: MonsterId, unseen: bool) -> bool {
        let Some(m) = self.mon(id).cloned() else { return false };
        if m.cancelled || m.disguise.is_some() || (!unseen && self.can_see(m.pos)) || self.rng().rn2(3) != 0 || self.w.hero.held_by == Some(id) {
            return false;
        }
        if m.trapped.is_some_and(|t| !t.is_pit()) {
            return false;
        }
        if self.ceiling_hider(m.kind) && !self.has_ceiling() {
            return false;
        }
        if self.sense_monster(id).is_some() && m.pos.is_adjacent(self.w.hero.pos) {
            return false;
        }
        if self.cat.monster(m.kind).class == MonsterClass::Mimic {
            if !m.can_act() {
                return false;
            }
            self.set_mimic_sym(id);
            return true;
        }
        if self.lvl().terrain(m.pos) == Terrain::Room {
            if let Some(mm) = self.mon_mut(id) {
                mm.hidden = true;
            }
            return true;
        }
        false
    }

    /// The hiding part of `movemon()`: hiders that stay hidden, or go back
    /// into hiding, spend their move doing so. True if the turn is over.
    pub(crate) fn hider_turn(&mut self, id: MonsterId) -> bool {
        let Some(m) = self.mon(id).cloned() else { return true };
        if self.is_hider(m.kind) {
            if self.restrap(id, false) {
                return true;
            }
            let m = self.mon(id).cloned().expect("hider");
            return m.hidden || matches!(m.disguise, Some(Disguise::Object { .. } | Disguise::Furniture(_)));
        }
        let eel = self.cat.monster(m.kind).class == MonsterClass::Eel;
        if eel && !m.hidden && (m.flee > 0 || !m.pos.is_adjacent(self.w.hero.pos)) && self.sense_monster(id) != Some(false) && self.rng().rn2(4) == 0 {
            return self.hide_under(id);
        }
        false
    }

    /// The end of `m_move()`: things that hide under objects (and eels)
    /// usually hide again where they end up.
    pub(crate) fn hide_after_move(&mut self, id: MonsterId) {
        let Some(m) = self.mon(id).cloned() else { return };
        if !self.hides_under(m.kind) && self.cat.monster(m.kind).class != MonsterClass::Eel {
            return;
        }
        if m.hidden || (m.can_act() && self.rng().rn2(5) != 0) {
            self.hide_under(id);
        }
    }

    /// `maybe_unhide_at()`: a monster hiding at `p` comes out if what hid it
    /// is gone.
    pub(crate) fn maybe_unhide_at(&mut self, p: Pos) {
        let Some(id) = self.monster_at(p) else { return };
        let Some(m) = self.mon(id).cloned() else { return };
        if !m.hidden {
            return;
        }
        let under = self.hides_under(m.kind) && (self.lvl().objects_at(p).is_empty() || m.trapped.is_some() || !self.can_hide_under_pile(p));
        let eel = self.cat.monster(m.kind).class == MonsterClass::Eel && !self.is_pool(p);
        if under || eel {
            self.hide_under(id);
        }
    }

    /// `hide_monst()`: back on a level, its hiders have hidden again.
    pub(crate) fn hide_monsters_on_return(&mut self) {
        // Vision still shows the old level, so nothing here is announced.
        let outer = std::mem::replace(&mut self.in_mklev, true);
        self.hide_monsters_quietly();
        self.in_mklev = outer;
    }

    fn hide_monsters_quietly(&mut self) {
        for id in self.monsters_here() {
            let Some(m) = self.mon(id).cloned() else { continue };
            let hider = self.is_hider(m.kind);
            let under = self.hides_under(m.kind) || self.cat.monster(m.kind).class == MonsterClass::Eel;
            if !(hider || under) || m.hidden || m.disguise.is_some() {
                continue;
            }
            if hider {
                self.restrap(id, true);
            }
            let mimic = self.cat.monster(m.kind).class == MonsterClass::Mimic;
            if mimic && self.mon(id).is_some_and(|x| x.disguise.is_none()) {
                self.restrap(id, true);
            }
            if under {
                self.hide_under(id);
            }
        }
    }

    /// `rndmonnum()`: any species that can be randomly generated.
    fn random_species(&mut self) -> Option<MonsterKind> {
        let kinds: Vec<MonsterKind> = self
            .cat
            .monster_kinds()
            .filter(|k| {
                let d = self.cat.monster(*k);
                !d.generated(nethack_content::GenFlag::NoGen) && !d.generated(nethack_content::GenFlag::Unique) && !self.w.genocided.contains(k)
            })
            .collect();
        self.rng().choose(&kinds).copied()
    }

    fn mimic_object(&mut self, id: &str) -> Disguise {
        let kind = self.cat.object_id(id).expect("mimic disguise object");
        Disguise::Object { kind, species: None }
    }

    /// An object of `class` for a mimic to pass for; `Illobj` is the
    /// strange object.
    fn mimic_object_of_class(&mut self, class: ObjectClass) -> Disguise {
        match class {
            ObjectClass::Illobj => self.mimic_object("STRANGE_OBJECT"),
            ObjectClass::Coin => self.mimic_object("GOLD_PIECE"),
            c => match self.random_object_of_class(c) {
                Some(kind) => Disguise::Object { kind, species: None },
                None => self.mimic_object("STRANGE_OBJECT"),
            },
        }
    }

    /// `set_mimic_sym()`: pick something fitting for a mimic to look like
    /// where it stands.
    pub(crate) fn set_mimic_sym(&mut self, id: MonsterId) {
        if self.hero_has(Property::ProtFromShapeChangers) {
            return;
        }
        let Some(p) = self.mon(id).map(|m| m.pos) else { return };
        let lvl = self.lvl();
        let t = lvl.terrain(p);
        let room = lvl.room_at(p).and_then(|r| lvl.rooms.get(r)).map(|r| r.kind);
        let top = lvl.objects_at(p).first().and_then(|o| self.obj(*o)).map(|o| o.kind);
        let trap_here = lvl.trap_at(p).is_some();
        let maze = lvl.flags.maze_like;
        let mine_town = lvl.flags.town && self.w.dungeon.info(self.here().dungeon).is_some_and(|d| d.name == "The Gnomish Mines");
        let sokoban = lvl.flags.sokoban;
        let disguise = if let Some(kind) = top {
            Disguise::Object { kind, species: None }
        } else if matches!(t, Terrain::Door(_) | Terrain::Wall(_) | Terrain::SecretDoor | Terrain::SecretCorridor) {
            Disguise::Furniture(Terrain::Door(DoorState::Closed))
        } else if maze && !mine_town && !sokoban && self.rng().rn2(2) != 0 {
            self.mimic_object("STATUE")
        } else if room.is_none() && !trap_here {
            self.mimic_object("BOULDER")
        } else if matches!(room, Some(RoomKind::Zoo | RoomKind::Vault)) {
            self.mimic_object("GOLD_PIECE")
        } else if room == Some(RoomKind::Delphi) {
            if self.rng().rn2(2) != 0 {
                self.mimic_object("STATUE")
            } else {
                Disguise::Furniture(Terrain::Fountain)
            }
        } else if room == Some(RoomKind::Temple) {
            Disguise::Furniture(Terrain::Altar)
        } else if let Some(RoomKind::Shop(kind)) = room {
            if self.rng().rn2(10) >= self.depth() {
                self.mimic_object("STRANGE_OBJECT")
            } else {
                match self.shop_item_pick(kind) {
                    Some(Err(item)) => Disguise::Object { kind: item, species: None },
                    Some(Ok(ObjectClass::Food)) if kind == crate::world::ShopKind::HealthFood => {
                        let food = if self.rng().rn2(2) != 0 { "LUMP_OF_ROYAL_JELLY" } else { "SLIME_MOLD" };
                        self.mimic_object(food)
                    }
                    Some(Ok(ObjectClass::Illobj)) | None => {
                        let i = self.rng().rn2(MIMIC_SYMS.len() as i32 - 2) as usize + 2;
                        self.mimic_object_of_class(MIMIC_SYMS[i].expect("object class"))
                    }
                    Some(Ok(class)) => self.mimic_object_of_class(class),
                }
            }
        } else {
            let i = self.rng().rn2(MIMIC_SYMS.len() as i32) as usize;
            match MIMIC_SYMS[i] {
                None => Disguise::Furniture(MIMIC_FURNITURE[self.rng().rn2(MIMIC_FURNITURE.len() as i32) as usize]),
                Some(class) => self.mimic_object_of_class(class),
            }
        };
        let disguise = match disguise {
            Disguise::Object { kind, .. } if matches!(self.cat.object(kind).id.as_str(), "STATUE" | "FIGURINE" | "CORPSE" | "EGG" | "TIN") => {
                let what = self.cat.object(kind).id.clone();
                let mut species = self.random_species();
                let no_corpse = species.is_some_and(|k| self.cat.monster(k).generated(nethack_content::GenFlag::NoCorpse));
                if what == "CORPSE" && no_corpse {
                    let roles: Vec<String> = self.cat.roles.iter().map(|r| r.monster.clone()).collect();
                    let i = self.rng().rn2(roles.len() as i32) as usize;
                    species = self.cat.monster_id(&roles[i]);
                } else if (what == "EGG" && !species.is_some_and(|k| self.cat.monster(k).has(MonFlag::Oviparous))) || (what == "TIN" && no_corpse) {
                    species = None;
                }
                Disguise::Object { kind, species }
            }
            d => d,
        };
        if let Some(m) = self.mon_mut(id) {
            m.disguise = Some(disguise);
        }
    }

    /// `seemimic()`: the disguise drops.
    pub(crate) fn seemimic(&mut self, id: MonsterId) {
        if let Some(m) = self.mon_mut(id) {
            m.disguise = None;
        }
    }

    /// What a disguised monster at `p` shows the hero instead of itself.
    pub(crate) fn disguise_at(&self, p: Pos) -> Option<Disguise> {
        let id = self.monster_at(p)?;
        let d = self.mon(id)?.disguise?;
        if matches!(d, Disguise::Monster(_)) || self.sense_monster(id).is_some() {
            return None;
        }
        Some(d)
    }

    pub(crate) fn disguise_glyph(&self, kind: nethack_content::ObjectKind, species: Option<MonsterKind>) -> ObjectGlyph {
        let def = self.cat.object(kind);
        let mut fake = Object::new(kind);
        fake.corpse_of = species;
        ObjectGlyph { class: def.class, name: self.xname_of(&fake, None), color: def.color, species: species.map(|k| self.cat.monster(k).id.clone()) }
    }

    /// `that_is_a_mimic()`: "Wait!  That's a giant mimic!", and the
    /// disguise drops.
    fn that_is_a_mimic(&mut self, id: MonsterId) {
        let Some(m) = self.mon(id).cloned() else { return };
        let Some(d) = m.disguise else { return };
        let def = self.cat.monster(m.kind).clone();
        let what = if self.blind() {
            if self.hero_has(Property::Telepat) && matches!(d, Disguise::Monster(_)) { an(&def.name) } else { "a monster".to_string() }
        } else if m.invisible && !self.hero_has(Property::SeeInvis) {
            "a monster".to_string()
        } else if def.class == MonsterClass::Mimic && !matches!(d, Disguise::Monster(_)) && !m.can_act() {
            an(&format!("sleeping {}", def.name))
        } else {
            match &m.name {
                Some(n) => n.clone(),
                None if def.has(MonFlag::Pname) => def.name.clone(),
                None => an(&def.name),
            }
        };
        let line = if self.blind() {
            format!("Wait!  That's {what}!")
        } else {
            match d {
                Disguise::Furniture(t) => format!("That {} actually is {what}!", t.description()),
                Disguise::Object { kind, species } => {
                    let name = self.disguise_glyph(kind, species).name;
                    let name = if self.cat.object(kind).id == "STRANGE_OBJECT" { "strange object".to_string() } else { name };
                    format!("That {name} is {what}!")
                }
                Disguise::Monster(k) => format!("Wait!  That {} is really {what}!", self.cat.monster(k).name),
            }
        };
        self.msg(line);
        self.seemimic(id);
    }

    /// `stumble_onto_mimic()`: bumping into a disguised monster reveals it,
    /// and a sticky mimic holds on.
    pub(crate) fn stumble_onto_mimic(&mut self, id: MonsterId) {
        self.that_is_a_mimic(id);
        let Some(m) = self.mon(id).cloned() else { return };
        let sticky = self.cat.monster(m.kind).attacks.iter().any(|a| a.ad == DamageType::Stick);
        if self.w.hero.held_by.is_none() && m.flee == 0 && sticky && m.pos.is_adjacent(self.w.hero.pos) {
            self.set_ustuck(id);
        }
        self.wake_monster(id);
    }

    /// `set_ustuck()`: a monster holds the hero.
    pub(crate) fn set_ustuck(&mut self, id: MonsterId) {
        if let Some(old) = self.w.hero.held_by.take() {
            if let Some(m) = self.mon_mut(old) {
                m.holding_hero = false;
            }
        }
        self.w.hero.held_by = Some(id);
        if let Some(m) = self.mon_mut(id) {
            m.holding_hero = true;
        }
    }

    fn release_hero(&mut self) {
        if let Some(old) = self.w.hero.held_by.take() {
            if let Some(m) = self.mon_mut(old) {
                m.holding_hero = false;
            }
        }
    }

    /// `domove()` while held: stepping anywhere but onto the holder may
    /// fail. `Some` is the move's outcome when the hero stays put.
    pub(crate) fn held_hero_moves(&mut self, to: Pos) -> Option<Act> {
        let holder = self.w.hero.held_by?;
        let Some(m) = self.mon(holder).cloned() else {
            self.release_hero();
            return None;
        };
        if m.pos == to {
            return None;
        }
        if !m.pos.is_adjacent(self.w.hero.pos) || m.level != self.here() {
            self.release_hero();
            return None;
        }
        let roll = self.rng().rn2(if m.can_act() { 40 } else { 8 });
        let name = self.y_monnam(holder);
        if roll < 3 {
            self.msg(format!("You pull free from {name}."));
            self.release_hero();
            return None;
        }
        if roll == 3 && !m.can_act() {
            if let Some(mm) = self.mon_mut(holder) {
                mm.frozen = 1;
                mm.asleep = false;
            }
        }
        if m.is_tame() && !self.hero_has(Property::Conflict) && !m.confused {
            self.msg(format!("You pull free from {name}."));
            self.release_hero();
            return None;
        }
        self.msg(format!("You cannot escape from {name}!"));
        Some(Act::Took)
    }

    /// `attack_checks()` for a monster the hero cannot see clearly: a
    /// mimic or something hiding under an object is found instead of hit.
    /// `Some` ends the move.
    pub(crate) fn bump_hidden_monster(&mut self, id: MonsterId) -> Option<Act> {
        let m = self.mon(id)?.clone();
        let sensed = self.sense_monster(id) == Some(true);
        if m.disguise.is_some() && !sensed && !self.hero_has(Property::ProtFromShapeChangers) {
            self.stumble_onto_mimic(id);
            return Some(Act::Took);
        }
        let under = self.hides_under(m.kind) || self.cat.monster(m.kind).class == MonsterClass::Eel;
        if m.hidden && !sensed && under {
            let name = self.mon_nam_unhidden(id);
            let top = self.lvl().objects_at(m.pos).first().copied();
            if let Some(mm) = self.mon_mut(id) {
                mm.hidden = false;
                mm.asleep = false;
            }
            if self.blind() || self.is_pool(m.pos) {
                self.msg("Wait!  There's a hidden monster there!");
            } else if let Some(o) = top {
                let who = if name == "it" { "something".to_string() } else { an(&name) };
                self.msg(format!("Wait!  There's {who} hiding under {}!", self.doname(o)));
            }
            return Some(Act::Took);
        }
        if (m.hidden || m.disguise.is_some()) && sensed {
            if let Some(mm) = self.mon_mut(id) {
                mm.hidden = false;
            }
            self.wake_monster(id);
        }
        None
    }

    /// The species name of a monster about to come out of hiding, or "it"
    /// if the hero could not see it anyway (`l_monnam()`).
    fn mon_nam_unhidden(&self, id: MonsterId) -> String {
        let Some(m) = self.mon(id) else { return "it".into() };
        if m.invisible && !self.hero_has(Property::SeeInvis) {
            return "it".into();
        }
        m.name.clone().unwrap_or_else(|| self.species_name(id))
    }

    /// A hidden ceiling-dweller lets the hero walk underneath.
    pub(crate) fn walks_under_hider(&self, id: MonsterId) -> bool {
        self.mon(id).is_some_and(|m| m.hidden && self.is_hider(m.kind) && !self.hides_under(m.kind) && self.sense_monster(id) != Some(true))
    }

    /// `spoteffects()`: what was hiding over the hero's new spot drops
    /// down and moves aside.
    pub(crate) fn hider_drops_on_hero(&mut self, id: MonsterId) {
        let Some(m) = self.mon(id).cloned() else { return };
        if let Some(mm) = self.mon_mut(id) {
            mm.hidden = false;
            mm.asleep = false;
        }
        let name = capitalize(&an(&self.mon_nam_unhidden(id)));
        let def = self.cat.monster(m.kind).clone();
        if def.class == MonsterClass::Piercer {
            self.msg(format!("{name} suddenly drops from the ceiling!"));
            let hard_hat = self.w.hero.equipment.helm.is_some_and(|h| self.obj(h).is_some_and(|o| self.cat.object(o.kind).material.is_metallic()));
            if m.is_tame() {
            } else if hard_hat {
                self.msg("Its blow glances off your helmet.");
            } else if self.hero_ac() + 3 <= self.rng().rnd(20) {
                self.msg(format!("You are almost hit by {}!", an(&format!("falling {}", def.name))));
            } else {
                self.msg(format!("You are hit by {}!", an(&format!("falling {}", def.name))));
                let mut dmg = self.rng().d(4, 6);
                if self.hero_has(Property::HalfPhdam) {
                    dmg = (dmg + 1) / 2;
                }
                let killer = an(&def.name);
                self.hurt_hero(dmg, &killer);
            }
        } else if m.is_tame() {
            self.msg(format!("{name} jumps near you from the ceiling."));
        } else if m.peaceful {
            let who = if self.blind() { "something".to_string() } else { an(&self.mon_nam_unhidden(id)) };
            self.msg(format!("You surprise {who}!"));
            if let Some(mm) = self.mon_mut(id) {
                mm.peaceful = false;
            }
        } else {
            self.msg(format!("{name} attacks you by surprise!"));
        }
        if let Some(p) = self.free_spot_near(self.w.hero.pos) {
            self.move_monster(id, p);
        }
    }

    /// `hitmu()`: an attacker that was hidden under something is found.
    pub(crate) fn hidden_attacker_found(&mut self, id: MonsterId) {
        let Some(m) = self.mon(id).cloned() else { return };
        let under = self.hides_under(m.kind) || self.cat.monster(m.kind).class == MonsterClass::Eel;
        if !m.hidden || !under {
            return;
        }
        if let Some(mm) = self.mon_mut(id) {
            mm.hidden = false;
        }
        if self.hero_has(Property::DetectMonsters) || (self.hero_has(Property::Telepat) && self.blind()) {
            return;
        }
        let Some(o) = self.lvl().objects_at(m.pos).first().copied() else { return };
        let what = if self.blind() && !self.obj(o).is_some_and(|x| x.desc_known) {
            "something".to_string()
        } else if self.is_pool(m.pos) {
            "the water".to_string()
        } else {
            self.doname(o)
        };
        let who = match self.mon_nam_unhidden(id) {
            n if n == "it" => "Something".to_string(),
            n => capitalize(&an(&n)),
        };
        self.msg(format!("{who} was hidden under {what}!"));
    }

    /// `mfind0()` from searching: a hidden or disguised monster next to the
    /// hero is found. True if one was.
    pub(crate) fn search_finds_monster(&mut self, p: Pos) -> bool {
        let Some(id) = self.monster_at(p) else { return false };
        let Some(m) = self.mon(id).cloned() else { return false };
        let found = if m.disguise.is_some() {
            self.seemimic(id);
            true
        } else {
            let hider = self.is_hider(m.kind) || self.hides_under(m.kind) || self.cat.monster(m.kind).class == MonsterClass::Eel;
            if m.hidden && hider {
                if let Some(mm) = self.mon_mut(id) {
                    mm.hidden = false;
                }
            }
            m.hidden && hider
        };
        if !found {
            return false;
        }
        self.exercise(nethack_content::Attribute::Wis, true);
        match self.sense_monster(id) {
            None => self.msg("You feel an unseen monster!"),
            Some(false) => {
                let who = if m.is_tame() { self.mon_nam(id) } else { self.a_monnam(id) };
                self.msg(format!("You find {who}."));
            }
            Some(true) => {}
        }
        self.interrupt();
        true
    }

    /// `a_monnam()`: "a jackal", "Medusa", "your kitten".
    pub(crate) fn a_monnam(&self, id: MonsterId) -> String {
        let Some(m) = self.mon(id) else { return "something".into() };
        if !self.can_see_monster(id) {
            return "it".into();
        }
        if let Some(n) = &m.name {
            return n.clone();
        }
        let def = self.cat.monster(m.kind);
        if def.has(MonFlag::Pname) || m.is_shopkeeper() {
            return self.species_name(id);
        }
        an(&self.species_name(id))
    }
}
