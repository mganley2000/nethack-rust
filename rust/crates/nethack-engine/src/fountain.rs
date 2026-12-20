//! Fountains and sinks (`src/fountain.c`, `polymorph_sink()` in
//! `src/do.c`, sink kicking in `src/dokick.c`): what they give up once
//! (`looted`), magic fountains, Minetown's watch, and dipping into sinks.

use nethack_content::{Attribute, MonFlag, ObjectClass, Property};

use crate::entity::{Buc, MonsterRole};
use crate::event::GameEvent;
use crate::game::Game;
use crate::gen::MakeOpts;
use crate::geom::Pos;
use crate::ids::ObjectId;
use crate::naming::{an, capitalize};
use crate::world::level::looted;
use crate::world::{Altar, Terrain};

impl Game {
    fn looted_at(&self, p: Pos) -> u8 {
        self.lvl().cells.get(p).map_or(0, |c| c.looted)
    }

    fn set_looted(&mut self, p: Pos, bits: u8, on: bool) {
        if let Some(c) = self.lvl_mut().cells.get_mut(p) {
            if on {
                c.looted |= bits;
            } else {
                c.looted &= !bits;
            }
        }
    }

    /// Change the terrain and forget what the old feature remembered.
    fn set_feature(&mut self, p: Pos, t: Terrain) {
        self.lvl_mut().set_terrain(p, t);
        if let Some(c) = self.lvl_mut().cells.get_mut(p) {
            c.looted = 0;
            c.magic_fountain = false;
            c.disturbed = false;
            c.empty_grave = false;
        }
        self.event(GameEvent::TerrainChanged { pos: p, terrain: t });
    }

    /// `in_town()`: inside the rooms of a level's town.
    fn in_town(&self, p: Pos) -> bool {
        self.lvl().flags.town && self.lvl().room_at(p).is_some()
    }

    /// `angry_guards()`: the town watch turns on the hero.
    pub(crate) fn angry_guards(&mut self) -> bool {
        let watch: Vec<_> = self.monsters_here().into_iter().filter(|m| self.mon(*m).is_some_and(|x| x.peaceful && matches!(x.role, MonsterRole::Watchman))).collect();
        if watch.is_empty() {
            return false;
        }
        let seen = watch.iter().filter(|m| self.can_see_monster(**m)).count();
        for m in &watch {
            self.anger(*m);
        }
        if seen == 1 {
            self.msg("The guard gets angry!");
        } else if seen > 1 {
            self.msg("The guards get angry!");
        } else if !self.hero_has(Property::Deaf) {
            self.msg("You hear the shrill sound of a guard's whistle.");
        }
        true
    }

    /// `dryup()`: a fountain may dry up after use; in town the watch warns
    /// once first.
    pub(crate) fn dryup(&mut self, p: Pos, by_hero: bool) {
        if self.lvl().terrain(p) != Terrain::Fountain {
            return;
        }
        let warned = self.looted_at(p) & looted::F_WARNED != 0;
        if !(self.rng().rn2(3) == 0 || warned) {
            return;
        }
        if by_hero && self.in_town(p) && !warned {
            self.set_looted(p, looted::F_WARNED, true);
            let watchman = self.monsters_here().into_iter().find(|m| {
                self.mon(*m).is_some_and(|x| x.peaceful && matches!(x.role, MonsterRole::Watchman) && self.clear_line(x.pos, self.w.hero.pos))
            });
            match watchman {
                Some(m) if !self.hero_has(Property::Deaf) => {
                    self.msg(format!("{} yells:", capitalize(&self.a_monnam(m))));
                    self.msg("\"Hey, stop using that fountain!\"");
                }
                Some(m) => self.msg(format!("{} earnestly waves its arms!", capitalize(&self.a_monnam(m)))),
                None => self.msg("The flow reduces to a trickle."),
            }
            return;
        }
        if self.can_see(p) {
            self.msg("The fountain dries up!");
        }
        self.set_feature(p, Terrain::Room);
        if by_hero && self.in_town(p) {
            self.angry_guards();
        }
    }

    fn water_monster(&mut self, id: &str) -> Option<crate::ids::MonsterId> {
        let k = self.cat.monster_id(id).filter(|k| !self.w.genocided.contains(k))?;
        let spot = self.free_spot_near(self.w.hero.pos)?;
        self.make_monster(k, spot, MakeOpts { asleep: Some(false), ..Default::default() })
    }

    /// `dowatersnakes()`.
    fn water_snakes(&mut self) {
        if self.cat.monster_id("WATER_MOCCASIN").is_none_or(|k| self.w.genocided.contains(&k)) {
            self.msg("The fountain bubbles furiously for a moment, then calms.");
            return;
        }
        if self.blind() {
            self.msg("You hear something hissing!");
        } else {
            self.msg("An endless stream of snakes pours forth!");
        }
        for _ in 0..self.rng().rn1(5, 2) {
            self.water_monster("WATER_MOCCASIN");
        }
    }

    /// `dowaterdemon()`.
    fn water_demon(&mut self) {
        let Some(d) = self.water_monster("WATER_DEMON") else {
            self.msg("The fountain bubbles furiously for a moment, then calms.");
            return;
        };
        if self.blind() {
            self.msg("You feel the presence of evil.");
        } else {
            self.msg(format!("You unleash {}!", self.a_monnam(d)));
        }
        if self.rng().rnd(100) > 80 + self.difficulty() {
            self.msg("Grateful for his release, he grants you a wish!");
            self.delete_monster(d, false);
            self.request_wish();
        }
    }

    /// `dowaternymph()`.
    fn water_nymph(&mut self) {
        match self.water_monster("WATER_NYMPH") {
            Some(_) if self.blind() => self.msg("You hear a seductive voice."),
            Some(n) => self.msg(format!("You attract {}!", self.a_monnam(n))),
            None if !self.blind() => self.msg("A large bubble rises to the surface and pops."),
            None => self.msg("You hear a loud pop."),
        }
    }

    /// `dofindgem()`: a gem, once per fountain.
    fn find_gem(&mut self) {
        let here = self.w.hero.pos;
        self.msg(if self.blind() { "You feel a gem here!" } else { "You spot a gem in the sparkling waters!" });
        let gems: Vec<_> = self.cat.object_kinds().filter(|k| self.cat.object(*k).class == ObjectClass::Gem && self.cat.object(*k).material != nethack_content::Material::Mineral).collect();
        if let Some(&k) = self.rng().choose(&gems) {
            let g = self.make_object(k, false);
            self.place_here(g, here);
        }
        self.set_looted(here, looted::F_LOOTED, true);
        self.exercise(Attribute::Wis, true);
    }

    /// `dogushforth()`: water spills into pools around the fountain.
    fn gush_forth(&mut self, drinking: bool) {
        let hero = self.w.hero.pos;
        let mut made = 0;
        for p in Pos::all() {
            if p.dist(hero) > 7 || !self.clear_line(hero, p) {
                continue;
            }
            let near_door = p.neighbors().any(|q| matches!(self.lvl().terrain(q), Terrain::Door(_)));
            if (p.x + p.y) % 2 != 0 || p == hero || self.rng().rn2(1 + p.dist(hero)) != 0 || self.lvl().terrain(p) != Terrain::Room || self.boulder_at(p).is_some() || near_door || self.lvl().trap_at(p).is_some() {
                continue;
            }
            made += 1;
            if made == 1 {
                self.msg("Water gushes forth from the overflowing fountain!");
            }
            self.set_feature(p, Terrain::Pool);
            for o in self.lvl().objects_at(p).to_vec() {
                self.water_damage(o, false);
            }
            if let Some(m) = self.monster_at(p) {
                self.monster_in_liquid(m);
            }
        }
        if made == 0 {
            self.msg(if drinking { "Your thirst is quenched." } else { "Water sprays all over you." });
        }
        self.update_vision();
    }

    /// `drinkfountain()`.
    pub(crate) fn drink_fountain(&mut self) {
        let here = self.w.hero.pos;
        let magic = self.lvl().cells.get(here).is_some_and(|c| c.magic_fountain);
        let fate = self.rng().rnd(30);
        if magic && self.luck() >= 0 && fate >= 10 {
            self.msg("Wow!  This makes you feel great!");
            for i in 0..6 {
                let max = self.w.hero.attr_max[i];
                if self.w.hero.attrs[i] < max {
                    self.w.hero.attrs[i] = max;
                }
            }
            const ATTRS: [Attribute; 6] = [Attribute::Str, Attribute::Int, Attribute::Wis, Attribute::Dex, Attribute::Con, Attribute::Cha];
            let little = self.luck() < 4;
            let mut i = self.rng().rn2(6) as usize;
            for _ in 0..6 {
                let raised = self.adjust_attribute(ATTRS[i], true);
                if raised && little {
                    break;
                }
                i = (i + 1) % 6;
            }
            self.msg("A wisp of vapor escapes the fountain...");
            self.exercise(Attribute::Wis, true);
            if let Some(c) = self.lvl_mut().cells.get_mut(here) {
                c.magic_fountain = false;
            }
            return;
        }
        if fate < 10 {
            self.msg("The cool draught refreshes you.");
            let n = self.rng().rnd(10);
            self.w.hero.nutrition += n;
            if magic {
                return;
            }
        } else {
            match fate {
                19 => {
                    self.msg("You feel self-knowledgeable...");
                    let e = self.enlightenment();
                    self.msg(e);
                    self.exercise(Attribute::Wis, true);
                    self.msg("The feeling subsides.");
                }
                20 => {
                    self.msg("The water is foul!  You gag and vomit.");
                    let n = self.rng().rn1(20, 11);
                    self.w.hero.nutrition -= n;
                }
                21 => {
                    self.msg("The water is contaminated!");
                    if self.hero_has(Property::PoisonRes) {
                        self.msg("Perhaps it is runoff from the nearby slime mold farm.");
                        let d = self.rng().rnd(4);
                        self.hurt_hero(d, "an unrefrigerated sip of juice");
                    } else {
                        let loss = self.rng().rn1(4, 3);
                        let a = self.w.hero.attr_mut(Attribute::Str);
                        *a = (*a - loss).max(3);
                        let d = self.rng().rnd(10);
                        self.hurt_hero(d, "contaminated water");
                        self.exercise(Attribute::Con, false);
                    }
                }
                22 => self.water_snakes(),
                23 => self.water_demon(),
                24 => {
                    self.msg("This water's no good!");
                    let n = self.rng().rn1(20, 11);
                    self.w.hero.nutrition -= n;
                    self.exercise(Attribute::Con, false);
                    for o in self.w.hero.inventory.clone() {
                        let ok = self.obj(o).is_some_and(|x| x.buc != Buc::Cursed && self.cat.object(x.kind).class != ObjectClass::Coin);
                        if ok && self.rng().rn2(5) == 0 {
                            if let Some(x) = self.obj_mut(o) {
                                x.buc = Buc::Cursed;
                            }
                        }
                    }
                }
                25 => {
                    if self.blind() {
                        if self.hero_has(Property::Invis) {
                            self.msg("You feel transparent.");
                        } else {
                            self.msg("You feel very self-conscious.");
                            self.msg("Then it passes.");
                        }
                    } else {
                        self.msg("You see an image of someone stalking you.");
                        self.msg("But it disappears.");
                    }
                    self.w.hero.props.intrinsic.insert(Property::SeeInvis);
                    self.exercise(Attribute::Wis, true);
                }
                26 => {
                    self.msg("You feel a strange sense of presence.");
                    self.w.hero.props.add_timeout(Property::DetectMonsters, 2);
                    self.exercise(Attribute::Wis, true);
                }
                27 if self.looted_at(here) & looted::F_LOOTED == 0 => self.find_gem(),
                27 | 28 => self.water_nymph(),
                29 => {
                    self.msg("This water gives you bad breath!");
                    for m in self.monsters_here() {
                        if let Some(x) = self.mon_mut(m) {
                            x.flee = x.flee.max(1);
                        }
                    }
                }
                30 => self.gush_forth(true),
                _ => self.msg("This tepid water is tasteless."),
            }
        }
        self.dryup(here, true);
    }

    /// The rest of `dipfountain()` once the object has been soaked.
    pub(crate) fn fountain_dip_luck(&mut self, obj: ObjectId, soaked_nothing: bool) {
        let hero = self.w.hero.pos;
        match self.rng().rnd(30) {
            16 => {
                let ok = self.obj(obj).is_some_and(|x| x.buc != Buc::Cursed && self.cat.object(x.kind).class != ObjectClass::Coin);
                if ok {
                    if let Some(x) = self.obj_mut(obj) {
                        x.buc = Buc::Cursed;
                    }
                }
            }
            17..=20 => {
                if self.obj(obj).is_some_and(|x| x.buc == Buc::Cursed) {
                    if !self.blind() {
                        self.msg("The water glows for a moment.");
                    }
                    if let Some(x) = self.obj_mut(obj) {
                        x.buc = Buc::Uncursed;
                    }
                } else {
                    self.msg("A feeling of loss comes over you.");
                }
            }
            21 => self.water_demon(),
            22 => self.water_nymph(),
            23 => self.water_snakes(),
            24 if self.looted_at(hero) & looted::F_LOOTED == 0 => self.find_gem(),
            24 | 25 => self.gush_forth(false),
            26 => self.msg("A strange tingling runs up your arm."),
            27 => self.msg("You feel a sudden chill."),
            28 => {
                self.msg("An urge to take a bath overwhelms you.");
                let money = self.hero_gold();
                if money > 10 {
                    let lose = (crate::steal::some_gold(self, money) / 10).max(1);
                    self.take_hero_gold(lose);
                    self.msg("You lost some of your gold in the fountain!");
                    self.set_looted(hero, looted::F_LOOTED, false);
                    self.exercise(Attribute::Wis, false);
                }
            }
            29 => {
                if self.looted_at(hero) & looted::F_LOOTED == 0 {
                    self.set_looted(hero, looted::F_LOOTED, true);
                    let key = self.here();
                    let levels = self.w.dungeon.info(key.dungeon).map_or(1, |d| d.levels as i32);
                    let n = self.rng().rnd((levels - key.level as i32 + 1).max(1) * 2) + 5;
                    self.make_gold_at(hero, n);
                    if !self.blind() {
                        self.msg("Far below you, you see coins glistening in the water.");
                    }
                    self.exercise(Attribute::Wis, true);
                }
            }
            _ => {
                if soaked_nothing {
                    self.msg("Nothing seems to happen.");
                }
            }
        }
        self.dryup(hero, true);
    }

    /// The Lady of the Lake took the fountain (`dipfountain()`).
    pub(crate) fn fountain_vanishes(&mut self) {
        let hero = self.w.hero.pos;
        self.set_feature(hero, Terrain::Room);
        if self.in_town(hero) {
            self.angry_guards();
        }
    }

    // ----- sinks -----

    /// `breaksink()`: the sink becomes a fountain.
    fn break_sink(&mut self, p: Pos) {
        if self.can_see(p) || self.w.hero.pos == p {
            self.msg("The pipes break!  Water spurts out!");
        }
        self.set_feature(p, Terrain::Fountain);
        self.set_looted(p, looted::F_LOOTED, true);
    }

    /// `sink_backs_up()`: a ring, once per sink.
    fn sink_backs_up(&mut self, p: Pos) {
        let what = if !self.blind() {
            "Muddy waste pops up from the drain"
        } else if !self.hero_has(Property::Deaf) {
            "You hear a sloshing sound"
        } else {
            "Something splashes you in the face"
        };
        let flupp = if self.hero_has(Property::Deaf) { "" } else { "Flupp!  " };
        self.msg(format!("{flupp}{what}."));
        if self.looted_at(p) & looted::S_LRING == 0 {
            if !self.blind() {
                self.msg("You see a ring shining in its midst.");
            }
            if let Some(r) = self.make_random_object(Some(ObjectClass::Ring)) {
                self.place_here(r, p);
            }
            self.exercise(Attribute::Dex, true);
            self.exercise(Attribute::Wis, true);
            self.set_looted(p, looted::S_LRING, true);
        }
    }

    /// `drinksink()`.
    pub(crate) fn drink_sink(&mut self) {
        let hero = self.w.hero.pos;
        match self.rng().rn2(20) {
            0 => self.msg("You take a sip of very cold water."),
            1 => self.msg("You take a sip of very warm water."),
            2 => {
                self.msg("You take a sip of scalding hot water.");
                if self.hero_has(Property::FireRes) {
                    self.msg("It seems quite tasty.");
                } else {
                    let d = self.rng().rnd(6);
                    self.hurt_hero(d, "sipping boiling water");
                }
            }
            3 => match self.water_monster("SEWER_RAT") {
                Some(r) => {
                    let who = if self.blind() || !self.can_see_monster(r) { "something squirmy".to_string() } else { self.a_monnam(r) };
                    self.msg(format!("Eek!  There's {who} in the sink!"));
                }
                None => self.msg("The sink seems quite dirty."),
            },
            4 => {
                let potions: Vec<_> = self.cat.object_kinds().filter(|k| self.cat.object(*k).class == ObjectClass::Potion && self.cat.object(*k).id != "POT_WATER" && self.cat.object(*k).probability > 0).collect();
                if let Some(&k) = self.rng().choose(&potions) {
                    let p = self.make_object(k, false);
                    if let Some(x) = self.obj_mut(p) {
                        x.buc = Buc::Uncursed;
                    }
                    let color = if self.blind() { "odd".to_string() } else { self.w.discoveries.description(k).unwrap_or("murky").to_string() };
                    self.msg(format!("Some {color} liquid flows from the faucet."));
                    self.potion_effect(p);
                    self.destroy_object(p);
                }
            }
            5 => {
                if self.looted_at(hero) & looted::S_LRING == 0 {
                    self.msg("You find a ring in the sink!");
                    if let Some(r) = self.make_random_object(Some(ObjectClass::Ring)) {
                        self.place_here(r, hero);
                    }
                    self.set_looted(hero, looted::S_LRING, true);
                    self.exercise(Attribute::Wis, true);
                } else {
                    self.msg("Some dirty water backs up in the drain.");
                }
            }
            6 => self.break_sink(hero),
            7 => {
                self.msg("The water moves as though of its own will!");
                if self.water_monster("WATER_ELEMENTAL").is_none() {
                    self.msg("But it quiets down.");
                }
            }
            8 => {
                self.msg("Yuk, this water tastes awful.");
                self.gain_experience(1);
            }
            9 => {
                self.msg("Gaggg... this tastes like sewage!  You vomit.");
                let con = self.w.hero.attr(Attribute::Con);
                let n = self.rng().rn1(30 - con, 11);
                self.w.hero.nutrition -= n;
            }
            10 => {
                self.msg("This water contains toxic wastes!");
                if !self.hero_has(Property::Unchanging) {
                    self.msg("You undergo a freakish metamorphosis!");
                    self.polyself();
                }
            }
            11 => self.msg("You hear clanking from the pipes..."),
            12 => self.msg("You hear snatches of song from among the sewers..."),
            13 => {
                self.msg("Ew, what a stench!");
                self.create_gas_cloud(hero, 1, 4, false);
            }
            19 if self.hero_has(Property::Halluc) => self.msg("From the murky drain, a hand reaches up... --oops--"),
            _ => {
                let temp = if self.rng().rn2(3) != 0 {
                    if self.rng().rn2(2) != 0 { "cold" } else { "warm" }
                } else {
                    "hot"
                };
                self.msg(format!("You take a sip of {temp} water."));
            }
        }
    }

    /// `dipsink()`: dipping into a sink.
    pub(crate) fn dip_sink(&mut self, obj: ObjectId) {
        let hero = self.w.hero.pos;
        let fresh = self.looted_at(hero) & looted::S_LRING == 0;
        let hands = self.w.hero.equipment.gloves == Some(obj);
        if self.rng().rn2(if fresh { 25 } else { 15 }) == 0 {
            self.break_sink(hero);
            return;
        }
        if hands {
            self.wash_hands();
            return;
        }
        if !self.object_is_class(obj, ObjectClass::Potion) {
            self.msg(format!("You hold {} under the tap.", self.the_obj(obj)));
            if self.water_damage(obj, true) == crate::destroy::Soaked::Nothing {
                self.msg("Nothing seems to happen.");
            }
            return;
        }
        let several = self.obj(obj).is_some_and(|o| o.quantity > 1);
        self.msg(format!("You pour {}{} down the drain.", if several { "one of " } else { "" }, self.the_obj(obj)));
        let kind = self.kind_id(obj);
        match kind.as_str() {
            "POT_POLYMORPH" => self.polymorph_sink(),
            "POT_OIL" => self.msg(if self.blind() { "Nothing seems to happen." } else { "It leaves an oily film on the basin." }),
            "POT_ACID" => {
                if !self.blind() {
                    self.msg("The drain seems less clogged.");
                } else if !self.hero_has(Property::Deaf) {
                    self.msg("You hear a sucking sound.");
                } else {
                    self.msg("Nothing seems to happen.");
                }
            }
            "POT_LEVITATION" => self.sink_backs_up(hero),
            "POT_OBJECT_DETECTION" if fresh => self.msg("You sense a ring lost down the drain."),
            "POT_OBJECT_DETECTION" | "POT_GAIN_LEVEL" | "POT_GAIN_ENERGY" | "POT_MONSTER_DETECTION" | "POT_FRUIT_JUICE" | "POT_WATER" => {
                self.msg("Nothing seems to happen.");
            }
            _ => {
                self.msg("A wisp of vapor rises up...");
                let form_ok = self.w.hero.polymorph.as_ref().is_none_or(|f| {
                    let d = self.cat.monster(f.kind);
                    !d.has(MonFlag::Breathless) || !d.has(MonFlag::NoEyes)
                });
                if form_ok {
                    self.potion_vapors(&kind);
                }
            }
        }
        self.use_up(obj);
    }

    /// `polymorph_sink()`: a potion of polymorph poured into a sink.
    fn polymorph_sink(&mut self) {
        let hero = self.w.hero.pos;
        if self.lvl().terrain(hero) != Terrain::Sink {
            return;
        }
        let was_looted = self.looted_at(hero) != 0;
        let (t, name) = match self.rng().rn2(4) {
            0 => (Terrain::Fountain, "fountain"),
            1 => (Terrain::Throne, "opulent throne"),
            2 => (Terrain::Altar, "altar"),
            _ => (Terrain::Grave, "grave"),
        };
        self.set_feature(hero, t);
        match t {
            Terrain::Fountain if was_looted => self.set_looted(hero, looted::F_LOOTED, true),
            Terrain::Throne if was_looted => self.set_looted(hero, 1, true),
            Terrain::Altar => {
                let hellish = self.w.dungeon.info(self.here().dungeon).is_some_and(|d| d.hellish);
                let align = self.rng().rn2(3) - 1;
                let alignment = if hellish && self.rng().rn2(3) != 0 { -128 } else { align };
                self.lvl_mut().altars.retain(|a| a.pos != hero);
                self.lvl_mut().altars.push(Altar { pos: hero, alignment, high: false });
            }
            _ => {}
        }
        self.msg(format!("The sink transforms into {}!", an(name)));
    }

    /// `dokick()` on a sink.
    pub(crate) fn kick_sink(&mut self, p: Pos) {
        if self.rng().rn2(5) != 0 {
            self.msg(if self.hero_has(Property::Deaf) { "Klunk!" } else { "Klunk!  The pipes vibrate noisily." });
            self.exercise(Attribute::Dex, true);
            return;
        }
        let pudding = self.cat.monster_id("BLACK_PUDDING").filter(|k| !self.w.genocided.contains(k));
        if self.looted_at(p) & looted::S_LPUDDING == 0 && self.rng().rn2(3) == 0 && pudding.is_some() {
            if self.blind() {
                if !self.hero_has(Property::Deaf) {
                    self.msg("You hear a gushing sound.");
                }
            } else {
                self.msg("A black ooze gushes up from the drain!");
            }
            if let Some(k) = pudding {
                self.make_monster(k, p, MakeOpts::default());
            }
            self.exercise(Attribute::Dex, true);
            self.set_looted(p, looted::S_LPUDDING, true);
            return;
        }
        let washer = self.cat.monster_id("AMOROUS_DEMON").filter(|k| !self.w.genocided.contains(k));
        if self.looted_at(p) & looted::S_LDWASHER == 0 && self.rng().rn2(3) == 0 && washer.is_some() {
            self.msg(format!("{} returns!", if self.blind() { "Something" } else { "The dish washer" }));
            let female_hero = self.w.hero.gender == crate::hero::Gender::Female;
            let male = if female_hero { true } else { self.rng().rn2(2) == 0 };
            if let Some(m) = washer.and_then(|k| self.make_monster(k, p, MakeOpts::default())) {
                if let Some(x) = self.mon_mut(m) {
                    x.female = !male;
                }
            }
            self.set_looted(p, looted::S_LDWASHER, true);
            self.exercise(Attribute::Dex, true);
            return;
        }
        if self.rng().rn2(3) == 0 {
            self.sink_backs_up(p);
            return;
        }
        self.msg("Ouch!  That hurts!");
        let con = self.w.hero.attr(Attribute::Con);
        let d = self.rng().rnd(if con > 15 { 3 } else { 5 });
        self.hurt_hero(d, "kicking a sink");
    }
}
