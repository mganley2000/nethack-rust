//! Shops and shopkeepers (`src/shk.c`, `src/shknam.c`).

use nethack_content::{Attribute, ObjectClass};

use crate::asks::PendingEffect;
use crate::command::{Choice, Prompt, PromptKind};
use crate::entity::{MonsterRole, ObjLoc, ShopkeeperState};
use crate::game::{Act, Confirm, Game};
use crate::gen::MakeOpts;
use crate::geom::Pos;
use crate::hero::Gender;
use crate::ids::{MonsterId, ObjectId};
use crate::naming::capitalize;
use crate::world::{RoomKind, ShopKind};

/// Shopkeeper names by shop type (`shknam.c`).
fn shopkeeper_names(kind: ShopKind) -> &'static [&'static str] {
    match kind {
        ShopKind::General => &["Hebiwerie", "Possogroenoe", "Asidonhopo", "Manlobbi", "Adjama", "Pakka Pakka", "Kabalebo", "Wonotobo", "Akalapi", "Sipaliwini"],
        ShopKind::Armor => &["Demirci", "Kalecik", "Boyabai", "Yildizeli", "Gaziantep", "Siirt", "Akhalataki", "Tirebolu", "Aksaray", "Ermenak"],
        ShopKind::Scrolls => &["Skibbereen", "Kanturk", "Rath Luirc", "Ennistymon", "Lahinch", "Kinnegad", "Lugnaquillia", "Enniscorthy", "Gweebarra", "Kittamagh"],
        ShopKind::Potions => &["Njezjin", "Tsjernigof", "Ossipewsk", "Gorlowka", "Gomel", "Konosja", "Weliki Oestjoeg", "Syktywkar", "Sablja", "Narodnaja"],
        ShopKind::Weapons => &["Voulgezac", "Rouffiac", "Lerignac", "Touverac", "Guizengeard", "Melac", "Neuvicq", "Vanzac", "Picq", "Urignac"],
        ShopKind::Food => &["Djasinga", "Tjibarusa", "Tjiwidej", "Pengalengan", "Bandjar", "Parbalingga", "Bojolali", "Sarangan", "Ngebel", "Djombang"],
        ShopKind::Rings => &["Feyfer", "Flugi", "Gheel", "Havic", "Haynin", "Hoboken", "Imbyze", "Juyn", "Kinsky", "Massis"],
        ShopKind::Wands => &["Yr Wyddgrug", "Trallwng", "Mallwyd", "Pontarfynach", "Rhaeader", "Llandrindod", "Llanfair-ym-muallt", "Y-Fenni", "Maesteg", "Rhydaman"],
        ShopKind::Tools => &["Ymla", "Eed-morra", "Elan Lapinski", "Cubask", "Nieb", "Bnowr Falr", "Telloc Cyaj", "Sperc", "Noskcirdneh", "Yawolloh"],
        ShopKind::Books => &["Zarnesti", "Slanic", "Nehoiasu", "Ludus", "Sighisoara", "Nisipitu", "Razboieni", "Bicaz", "Dorohoi", "Vaslui"],
        ShopKind::HealthFood => &["Ga'er", "Zhangmu", "Rikaze", "Jiangji", "Changdu", "Linzhi", "Shigatse", "Gyantse", "Ganden", "Tsurphu"],
        ShopKind::Candles => &["Izchak"],
    }
}

/// What a shop stocks (`shtypes[].iprobs`): object classes or specific
/// items with percent chances.
enum Stock {
    Class(ObjectClass),
    Item(&'static str),
}

fn shop_stock(kind: ShopKind) -> &'static [(i32, Stock)] {
    use ObjectClass::*;
    use Stock::*;
    match kind {
        ShopKind::General => &[(100, Class(Illobj))],
        ShopKind::Armor => &[(90, Class(Armor)), (10, Class(Weapon))],
        ShopKind::Scrolls => &[(90, Class(Scroll)), (10, Class(Spbook))],
        ShopKind::Potions => &[(100, Class(Potion))],
        ShopKind::Weapons => &[(90, Class(Weapon)), (10, Class(Armor))],
        ShopKind::Food => &[(83, Class(Food)), (5, Item("POT_FRUIT_JUICE")), (4, Item("POT_BOOZE")), (5, Item("POT_WATER")), (3, Item("ICE_BOX"))],
        ShopKind::Rings => &[(85, Class(Ring)), (10, Class(Gem)), (5, Class(Amulet))],
        ShopKind::Wands => &[(90, Class(Wand)), (5, Item("LEATHER_GLOVES")), (5, Item("ELVEN_CLOAK"))],
        ShopKind::Tools => &[(100, Class(Tool))],
        ShopKind::Books => &[(90, Class(Spbook)), (10, Class(Scroll))],
        ShopKind::HealthFood => &[(70, Class(Food)), (20, Item("POT_FRUIT_JUICE")), (10, Item("POT_WATER"))],
        ShopKind::Candles => &[(30, Item("WAX_CANDLE")), (48, Item("TALLOW_CANDLE")), (5, Item("BRASS_LANTERN")), (9, Item("OIL_LAMP")), (3, Item("MAGIC_LAMP")), (5, Item("POT_OIL"))],
    }
}

impl Game {
    /// The shop room containing `p`, and its shopkeeper if still around.
    pub(crate) fn shop_at(&self, p: Pos) -> Option<(usize, Option<MonsterId>)> {
        let r = self.lvl().room_at(p)?;
        let room = self.lvl().rooms.get(r)?;
        if !matches!(room.kind, RoomKind::Shop(_)) {
            return None;
        }
        let keeper = room.keeper.filter(|k| self.mon(*k).is_some_and(|m| m.level == self.here() && m.is_shopkeeper()));
        Some((r, keeper))
    }

    pub(crate) fn keeper_name(&self, k: MonsterId) -> String {
        self.mon(k).and_then(|m| m.name.clone()).unwrap_or_else(|| "the shopkeeper".into())
    }

    fn keeper_state(&self, k: MonsterId) -> Option<ShopkeeperState> {
        self.mon(k).and_then(|m| m.shopkeeper().cloned())
    }

    /// Goods for sale: shop floor objects not left there by the hero.
    pub(crate) fn sale_price(&self, id: ObjectId) -> Option<i64> {
        let o = self.obj(id)?;
        let ObjLoc::Floor { level, pos } = o.loc else { return None };
        if level != self.here() || o.no_charge || o.unpaid {
            return None;
        }
        let (_, keeper) = self.shop_at(pos)?;
        let k = keeper?;
        if self.keeper_state(k)?.angry || self.cat.object(o.kind).class == ObjectClass::Coin {
            return None;
        }
        Some(self.unit_price(id) * o.quantity as i64)
    }

    /// `get_cost()` for one unit: base price adjusted for the hero.
    pub(crate) fn unit_price(&self, id: ObjectId) -> i64 {
        let Some(o) = self.obj(id) else { return 0 };
        let mut price = self.cat.object(o.kind).cost.max(0) as i64;
        if price == 0 {
            return 5;
        }
        // Unidentified goods: one object id in four carries a surcharge.
        if !self.w.discoveries.is_known(&self.cat, o.kind) && id.0 % 4 == 0 {
            price += price / 3;
        }
        let dunce = self.w.hero.equipment.helm.is_some_and(|h| self.is_kind(h, "DUNCE_CAP"));
        let tourist = self.cat.roles[self.w.hero.role].name == "Tourist" && self.w.hero.xlevel < 15;
        if dunce || tourist {
            price += price / 3;
        }
        let cha = self.w.hero.attr(Attribute::Cha);
        price = match cha {
            c if c > 18 => price / 2,
            18 => price * 2 / 3,
            16 | 17 => price * 3 / 4,
            c if c <= 5 => price * 2,
            6 | 7 => price * 3 / 2,
            8..=10 => price * 4 / 3,
            _ => price,
        };
        let surcharge = self.shop_at(self.w.hero.pos).and_then(|(_, k)| k).and_then(|k| self.keeper_state(k)).is_some_and(|s| s.angry);
        if surcharge {
            price += (price + 2) / 3;
        }
        price.max(1)
    }

    /// `cost_per_charge()`: what one use of an unpaid item costs.
    fn cost_per_charge(&self, id: ObjectId, alt: bool) -> i64 {
        let Some(o) = self.obj(id) else { return 0 };
        let def = self.cat.object(o.kind);
        let mut tmp = self.unit_price(id);
        match def.id.as_str() {
            "MAGIC_LAMP" => {
                if alt {
                    tmp += tmp / 3;
                } else {
                    tmp = self.cat.object_id("OIL_LAMP").map_or(10, |k| self.cat.object(k).cost as i64);
                }
            }
            "MAGIC_MARKER" => tmp /= 2,
            "BAG_OF_TRICKS" | "HORN_OF_PLENTY" => {
                if !alt {
                    tmp /= 5;
                }
            }
            "CRYSTAL_BALL" | "OIL_LAMP" | "BRASS_LANTERN" | "MAGIC_FLUTE" | "MAGIC_HARP" | "FROST_HORN" | "FIRE_HORN" | "DRUM_OF_EARTHQUAKE" => {
                if o.spe > 1 {
                    tmp /= 4;
                }
            }
            "CAN_OF_GREASE" | "TINNING_KIT" | "EXPENSIVE_CAMERA" => tmp /= 10,
            "POT_OIL" => tmp /= 5,
            _ if def.class == ObjectClass::Wand => {
                if o.spe > 1 {
                    tmp /= 4;
                }
            }
            _ if def.class == ObjectClass::Spbook => tmp -= tmp / 5,
            _ => {}
        }
        tmp
    }

    /// `check_unpaid_usage()`: using up part of an unpaid item costs a fee.
    pub(crate) fn usage_fee(&mut self, id: ObjectId, alt: bool) {
        let Some(o) = self.obj(id).cloned() else { return };
        let def = self.cat.object(o.kind).clone();
        if !o.unpaid || (o.spe <= 0 && def.charged) {
            return;
        }
        let Some(k) = self.shop_at(self.w.hero.pos).and_then(|(_, k)| k) else { return };
        if self.keeper_state(k).is_none() {
            return;
        }
        let tmp = self.cost_per_charge(id, alt);
        if tmp == 0 {
            return;
        }
        let debit = self.keeper_state(k).map_or(0, |s| s.debit);
        let line = if def.class == ObjectClass::Spbook {
            let lead = if self.rng().rn2(2) != 0 {
                format!("This is no free library, {}!  ", if self.w.hero.gender == Gender::Female { "minx" } else { "cad" })
            } else {
                String::new()
            };
            format!("\"{lead}You owe{} {tmp} zorkmids.\"", if debit > 0 { " an additional" } else { "" })
        } else if def.id == "POT_OIL" {
            format!("\"That will cost you {tmp} zorkmids (Yendorian Fuel Tax).\"")
        } else {
            let hey = if self.rng().rn2(3) == 0 { "Hey!  " } else { "" };
            let ahem = if self.rng().rn2(3) == 0 { "Ahem.  " } else { "" };
            format!("\"{hey}{ahem}Usage fee, {tmp} zorkmids.\"")
        };
        self.msg(line);
        if let Some(s) = self.mon_mut(k).and_then(|m| m.shopkeeper_mut()) {
            s.debit += tmp;
        }
    }

    /// `donate_gold()`: gold dropped in a shop pays debts, then becomes
    /// credit.
    fn donate_gold(&mut self, k: MonsterId, amount: i64) {
        let Some(s) = self.keeper_state(k) else { return };
        if s.debit >= amount {
            let left = s.debit - amount;
            if let Some(st) = self.mon_mut(k).and_then(|m| m.shopkeeper_mut()) {
                st.debit = left;
            }
            self.msg(format!("Your debt is {}paid off.", if left > 0 { "partially " } else { "" }));
            return;
        }
        let delta = amount - s.debit;
        let total = s.credit + delta;
        if let Some(st) = self.mon_mut(k).and_then(|m| m.shopkeeper_mut()) {
            st.debit = 0;
            st.credit = total;
        }
        if s.debit > 0 {
            self.msg("Your debt is paid off.");
        }
        if total == delta {
            self.msg(format!("You have established {delta} zorkmids credit."));
        } else {
            self.msg(format!("{delta} zorkmids added to your credit; total is now {total} zorkmids."));
        }
    }

    /// `check_credit()`: spend store credit on `tmp`; returns what is left
    /// to pay.
    pub(crate) fn use_credit(&mut self, k: MonsterId, tmp: i64) -> i64 {
        let credit = self.keeper_state(k).map_or(0, |s| s.credit);
        if credit == 0 {
            return tmp;
        }
        let (left, remaining_credit) = if credit >= tmp {
            self.msg("The price is deducted from your credit.");
            (0, credit - tmp)
        } else {
            self.msg("The price is partially covered by your credit.");
            (tmp - credit, 0)
        };
        if let Some(s) = self.mon_mut(k).and_then(|m| m.shopkeeper_mut()) {
            s.credit = remaining_credit;
        }
        left
    }

    /// What the shopkeeper pays for one unit (`set_cost()`).
    fn offer_price(&self, id: ObjectId) -> i64 {
        let Some(o) = self.obj(id) else { return 0 };
        let base = self.cat.object(o.kind).cost.max(0) as i64 * o.quantity as i64;
        let dunce = self.w.hero.equipment.helm.is_some_and(|h| self.is_kind(h, "DUNCE_CAP"));
        let tourist = self.cat.roles[self.w.hero.role].name == "Tourist" && self.w.hero.xlevel < 15;
        if dunce || tourist { base / 3 } else { base / 2 }
    }

    /// Total owed in the shop: unpaid items plus used-up goods.
    fn bill(&self, k: MonsterId) -> i64 {
        let unpaid: i64 = self
            .w
            .hero
            .inventory
            .iter()
            .filter_map(|o| self.obj(*o).map(|x| (*o, x)))
            .filter(|(_, x)| x.unpaid)
            .map(|(id, x)| self.unit_price(id) * x.quantity as i64)
            .sum();
        unpaid + self.keeper_state(k).map_or(0, |s| s.debit)
    }

    fn has_unpaid(&self) -> bool {
        self.w.hero.inventory.iter().any(|o| self.obj(*o).is_some_and(|x| x.unpaid))
    }

    /// Charge the shopkeeper of the hero's room for a used-up unpaid item
    /// (`stolen_value()`: "You owe <shk> N zorkmids for it!").
    pub(crate) fn add_shop_debit(&mut self, amount: i64) {
        self.add_shop_debit_quan(amount, 1);
    }

    /// Same as [`Game::add_shop_debit`], naming a stack (`for them!`).
    pub(crate) fn add_shop_debit_quan(&mut self, amount: i64, quan: i32) {
        let keeper = self.shop_at(self.w.hero.pos).and_then(|(_, k)| k);
        let Some(k) = keeper else { return };
        if let Some(s) = self.mon_mut(k).and_then(|m| m.shopkeeper_mut()) {
            s.debit += amount;
        }
        let name = self.keeper_name(k);
        let them = if quan > 1 { "them" } else { "it" };
        self.msg(format!("You owe {name} {amount} zorkmids for {them}!"));
    }

    /// Make a shopkeeper (or any peaceful) hostile. Vanilla `rile_shk()` /
    /// `hot_pursuit()` are silent; `%s gets angry!` is `make_angry_shk()`.
    pub(crate) fn anger(&mut self, id: MonsterId) {
        if let Some(m) = self.mon_mut(id) {
            m.peaceful = false;
            m.angered = true;
            if let Some(s) = m.shopkeeper_mut() {
                s.angry = true;
            }
        }
    }

    /// Stock a room as a shop and put a shopkeeper at its door
    /// (`stock_room()`, `shkinit()`).
    pub(crate) fn make_shop(&mut self, room: usize, kind: ShopKind) -> bool {
        let Some(r) = self.lvl().rooms.get(room).cloned() else { return false };
        let Some(&door) = r.doors.first() else { return false };
        let inside = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().map(|(dx, dy)| door.offset(*dx, *dy)).find(|p| r.contains(*p));
        let Some(post) = inside else { return false };
        let Some(sk) = self.cat.monster_id("SHOPKEEPER") else { return false };
        if let Some(m) = self.monster_at(post) {
            self.delete_monster(m, false);
        }
        let Some(k) = self.make_monster(sk, post, MakeOpts { peaceful: Some(true), asleep: Some(false), no_items: true, group: false, no_wait: false }) else {
            return false;
        };
        let names = shopkeeper_names(kind);
        let name = names[self.rng().rn2(names.len() as i32) as usize].to_string();
        let gold = 1000 + 30 * self.rng().rnd(100);
        if let Some(m) = self.mon_mut(k) {
            m.name = Some(name);
            m.role = MonsterRole::Shopkeeper(ShopkeeperState {
                room,
                door,
                post,
                angry: false,
                debit: 0,
                credit: 0,
                following: false,
                follow_msg_turn: 0,
                visits: 0,
            });
        }
        let g = self.kind_of("GOLD_PIECE");
        let coins = self.make_object(g, false);
        if let Some(o) = self.obj_mut(coins) {
            o.quantity = gold;
        }
        self.give_monster(coins, k);
        {
            let lvl = self.lvl_mut();
            lvl.rooms[room].kind = RoomKind::Shop(kind);
            lvl.rooms[room].keeper = Some(k);
            lvl.rooms[room].lit = true;
            for p in r.cells() {
                if let Some(c) = lvl.cells.get_mut(p) {
                    c.lit = true;
                }
            }
        }
        for p in r.cells().collect::<Vec<_>>() {
            if p == post || !self.lvl().terrain(p).is_floor() {
                continue;
            }
            if let Some(o) = self.shop_object(kind) {
                self.place_here(o, p);
            }
        }
        true
    }

    /// `get_shop_item()`: an object class, or one specific item, from
    /// what this kind of shop stocks.
    pub(crate) fn shop_item_pick(&mut self, kind: ShopKind) -> Option<Result<ObjectClass, nethack_content::ObjectKind>> {
        let mut roll = self.rng().rn2(100);
        for (p, stock) in shop_stock(kind) {
            if roll < *p {
                return match stock {
                    Stock::Class(c) => Some(Ok(*c)),
                    Stock::Item(id) => self.cat.object_id(id).map(Err),
                };
            }
            roll -= p;
        }
        None
    }

    fn shop_object(&mut self, kind: ShopKind) -> Option<ObjectId> {
        let mut roll = self.rng().rn2(100);
        for (p, stock) in shop_stock(kind) {
            if roll < *p {
                return match stock {
                    Stock::Class(ObjectClass::Illobj) => self.make_random_object(None),
                    Stock::Class(c) => self.make_random_object(Some(*c)),
                    Stock::Item(id) => {
                        let k = self.cat.object_id(id)?;
                        Some(self.make_object(k, true))
                    }
                };
            }
            roll -= p;
        }
        None
    }

    /// The shopkeeper's move: guard the door while the hero owes money.
    pub(crate) fn shopkeeper_turn(&mut self, k: MonsterId) {
        self.shk_fixes_damage(k);
        let Some(s) = self.keeper_state(k) else { return };
        let Some(m) = self.mon(k).cloned() else { return };
        let hero = self.w.hero.pos;
        let hero_inside = self.lvl().room_at(hero) == Some(s.room);
        let digger = self.w.hero.inventory.iter().any(|o| self.is_kind(*o, "PICK_AXE") || self.is_kind(*o, "DWARVISH_MATTOCK"));
        let guard = (hero_inside && self.bill(k) > 0) || (!hero_inside && digger && hero.dist(s.door) <= 1);
        let goal = if guard {
            s.post
        } else {
            // Stand aside, next to the post but off the path to the door.
            if m.pos != s.post {
                return;
            }
            let room = self.lvl().rooms[s.room].clone();
            let Some(aside) = s.post.neighbors().find(|p| room.contains(*p) && self.lvl().is_empty_floor(*p) && *p != hero) else { return };
            aside
        };
        if m.pos == goal || goal == hero {
            return;
        }
        let room = self.lvl().rooms[s.room].clone();
        let step = m
            .pos
            .neighbors()
            .filter(|p| room.contains(*p) && self.lvl().is_empty_floor(*p) && *p != hero)
            .min_by_key(|p| p.dist2(goal));
        if let Some(p) = step.filter(|p| p.dist2(goal) < m.pos.dist2(goal)) {
            self.move_monster(k, p);
            self.event(crate::event::GameEvent::MonsterMoved { id: k, from: m.pos, to: p });
        }
    }

    /// Shopkeepers stay in their shops.
    pub(crate) fn shop_forbids_entry(&self, id: MonsterId, to: Pos) -> bool {
        self.mon(id).and_then(|m| m.shopkeeper()).is_some_and(|s| self.lvl().room_at(to) != Some(s.room))
    }

    /// The hero moved between squares: greet on entering a shop or
    /// temple, and catch thieves leaving one.
    pub(crate) fn hero_crossed(&mut self, from: Pos, to: Pos) {
        if self.w.hero.in_water && !self.is_pool_at(to) {
            self.pool_effects(false, None);
        }
        if self.w.hero.stuck_in_lava.is_some() && self.lvl().terrain(to) != crate::world::Terrain::Lava {
            self.w.hero.stuck_in_lava = None;
        }
        let (was, now) = (self.lvl().room_at(from), self.lvl().room_at(to));
        let shop_door = |g: &Game, p: Pos| {
            g.lvl().rooms.iter().position(|r| matches!(r.kind, RoomKind::Shop(_)) && r.doors.contains(&p))
        };
        if let Some(r) = shop_door(self, from) {
            if now != Some(r) {
                self.leave_shop(r, true);
            }
        }
        if let Some(r) = shop_door(self, to) {
            let keeper = self.lvl().rooms[r].keeper.filter(|k| self.mon(*k).is_some());
            if let Some(k) = keeper.filter(|_| was == Some(r)) {
                if self.bill(k) > 0 && !self.keeper_state(k).is_some_and(|s| s.angry) {
                    let name = self.w.hero.name.clone();
                    self.msg(format!("\"{name}!  Please pay before leaving.\""));
                }
            }
        }
        if was == now {
            return;
        }
        if let Some(r) = was {
            if matches!(self.lvl().rooms.get(r).map(|x| x.kind), Some(RoomKind::Shop(_))) && !self.lvl().terrain(to).is_door() {
                self.leave_shop(r, false);
            }
        }
        let Some(r) = now else { return };
        match self.lvl().rooms.get(r).map(|x| x.kind) {
            Some(RoomKind::Shop(kind)) => self.enter_shop(r, kind),
            Some(RoomKind::Temple) => self.enter_temple(r),
            _ => {}
        }
    }

    fn enter_shop(&mut self, room: usize, kind: ShopKind) {
        let Some(k) = self.lvl().rooms[room].keeper.filter(|k| self.mon(*k).is_some()) else {
            self.msg("This shop appears to be deserted.");
            return;
        };
        let name = self.keeper_name(k);
        if self.keeper_state(k).is_some_and(|s| s.angry) {
            self.msg(format!("So, {}, you dare return to {name}'s {}?!", self.w.hero.name, kind.name()));
            return;
        }
        if self.hero_has(nethack_content::Property::Invis) {
            self.msg(format!("{name} senses your presence."));
            self.msg("\"Invisible customers are not welcome!\"");
            return;
        }
        let visits = self.keeper_state(k).map_or(0, |s| s.visits);
        if let Some(s) = self.mon_mut(k).and_then(|m| m.shopkeeper_mut()) {
            s.visits += 1;
        }
        let again = if visits > 0 { " again" } else { "" };
        self.msg(format!("\"{}, {}!  Welcome{again} to {name}'s {}!\"", self.hello(true), self.w.hero.name, kind.name()));
        let digger = self.w.hero.inventory.iter().any(|o| self.is_kind(*o, "PICK_AXE") || self.is_kind(*o, "DWARVISH_MATTOCK"));
        if digger {
            self.msg(format!("{name} says: \"Will you please leave your pick-axe outside?\""));
        }
    }

    /// `u_left_shop()` with unpaid goods: the hero has robbed the shop
    /// (`rob_shop()`), and the Kops are called. `near_shop`: the hero only
    /// stepped out, so the Kops swarm right there.
    fn leave_shop(&mut self, room: usize, near_shop: bool) {
        let Some(k) = self.lvl().rooms[room].keeper.filter(|k| self.mon(*k).is_some()) else { return };
        let owed = self.bill(k);
        if owed <= 0 || self.keeper_state(k).is_some_and(|s| s.angry) {
            return;
        }
        let credit = self.keeper_state(k).map_or(0, |s| s.credit);
        if credit >= owed {
            self.msg("Your credit is used to cover your shopping bill.");
            for o in self.w.hero.inventory.clone() {
                if let Some(x) = self.obj_mut(o) {
                    x.unpaid = false;
                }
            }
            if let Some(s) = self.mon_mut(k).and_then(|m| m.shopkeeper_mut()) {
                s.credit -= owed;
                s.debit = 0;
            }
            return;
        }
        self.msg("You escaped the shop without paying!");
        self.msg(format!("You stole {} zorkmids worth of merchandise.", owed - credit));
        for o in self.w.hero.inventory.clone() {
            if let Some(x) = self.obj_mut(o) {
                x.unpaid = false;
            }
        }
        if let Some(s) = self.mon_mut(k).and_then(|m| m.shopkeeper_mut()) {
            s.debit = 0;
            s.credit = 0;
        }
        if self.cat.roles[self.w.hero.role].name != "Rogue" {
            self.w.hero.alignment_record -= 1;
        }
        self.hot_pursuit(k);
        self.call_kops(k, near_shop);
    }

    /// `hot_pursuit()`: angry, and after the hero.
    pub(crate) fn hot_pursuit(&mut self, k: MonsterId) {
        self.anger(k);
        if let Some(s) = self.mon_mut(k).and_then(|m| m.shopkeeper_mut()) {
            s.following = true;
        }
    }

    /// `call_kops()`.
    fn call_kops(&mut self, k: MonsterId, near_shop: bool) {
        self.msg("An alarm sounds!");
        let kops = ["KEYSTONE_KOP", "KOP_SERGEANT", "KOP_LIEUTENANT", "KOP_KAPTAIN"];
        if kops.iter().all(|id| self.cat.monster_id(id).is_none_or(|m| self.w.genocided.contains(&m))) {
            self.msg("But no one seems to respond to it.");
            return;
        }
        if near_shop {
            self.msg("The Keystone Kops appear!");
            let here = self.w.hero.pos;
            self.make_kops(here);
            return;
        }
        self.msg("The Keystone Kops are after you!");
        if let Some(down) = self.lvl().stairs.iter().find(|s| !s.up).map(|s| s.pos) {
            self.make_kops(down);
        }
        if let Some(p) = self.mon(k).map(|m| m.pos) {
            self.make_kops(p);
        }
    }

    /// `makekops()`: Kops, a sergeant or more, and maybe officers.
    fn make_kops(&mut self, near: Pos) {
        let cnt = self.depth().abs() + self.rng().rnd(5);
        let counts = [cnt, cnt / 3 + 1, cnt / 6, cnt / 9];
        let kinds = ["KEYSTONE_KOP", "KOP_SERGEANT", "KOP_LIEUTENANT", "KOP_KAPTAIN"];
        for (kind, n) in kinds.iter().zip(counts) {
            if n == 0 {
                break;
            }
            let Some(k) = self.cat.monster_id(kind) else { continue };
            if self.w.genocided.contains(&k) {
                continue;
            }
            for _ in 0..n {
                let Some(p) = self.free_spot_near(near) else { break };
                self.make_monster(k, p, MakeOpts { peaceful: Some(false), asleep: Some(false), no_items: false, group: false, no_wait: false });
            }
        }
        self.update_vision();
    }

    /// `make_happy_shk()`: pacified; the Kops go home.
    pub(crate) fn make_happy_shk(&mut self, k: MonsterId) {
        let was_mad = self.keeper_state(k).is_some_and(|s| s.angry);
        if let Some(m) = self.mon_mut(k) {
            m.peaceful = true;
            m.angered = false;
            if let Some(s) = m.shopkeeper_mut() {
                s.angry = false;
                s.following = false;
            }
        }
        if self.cat.roles[self.w.hero.role].name != "Rogue" {
            self.w.hero.alignment_record += self.w.hero.alignment.value().signum();
        }
        let name = self.keeper_name(k);
        let home = self.keeper_state(k).map(|s| (s.room, s.post));
        let inside = home.is_some_and(|(room, _)| self.mon(k).is_some_and(|m| self.lvl().room_at(m.pos) == Some(room)));
        if !inside {
            if let Some((_, post)) = home {
                let spot = if self.monster_at(post).is_none() && post != self.w.hero.pos { Some(post) } else { self.free_spot_near(post) };
                if let Some(p) = spot {
                    self.move_monster(k, p);
                    if self.can_see_monster(k) {
                        self.msg(format!("{name} returns to {} shop.", self.his_her(k)));
                    }
                }
            }
        } else if was_mad {
            self.msg(format!("{name} calms down."));
        }
        let any_angry = self.monsters_here().into_iter().any(|o| self.mon(o).and_then(|m| m.shopkeeper()).is_some_and(|s| s.angry));
        if !any_angry {
            self.kops_gone();
        }
    }

    fn his_her(&self, k: MonsterId) -> &'static str {
        match self.pronoun(k) {
            "she" => "her",
            "he" => "his",
            _ => "its",
        }
    }

    /// `kops_gone()`.
    fn kops_gone(&mut self) {
        let kops: Vec<MonsterId> = self
            .monsters_here()
            .into_iter()
            .filter(|m| self.mon(*m).is_some_and(|x| self.cat.monster(x.kind).class == nethack_content::MonsterClass::Kop))
            .collect();
        let seen = kops.iter().filter(|m| self.can_see_monster(**m)).count();
        for m in kops {
            self.delete_monster(m, false);
        }
        if seen > 0 {
            self.msg(format!("The Kop{} (disappointed) vanish{} into thin air.", if seen == 1 { "" } else { "s" }, if seen == 1 { "es" } else { "" }));
        }
    }

    /// Leaving the level with unpaid goods counts as robbery too.
    pub(crate) fn leaving_level_with_goods(&mut self) {
        if !self.has_unpaid() {
            return;
        }
        if let Some((r, _)) = self.shop_at(self.w.hero.pos) {
            self.leave_shop(r, false);
        }
    }

    /// `costly_gold()`: picking up the shop's gold spends credit or runs up
    /// a debt.
    pub(crate) fn picked_up_shop_gold(&mut self, amount: i64) {
        let Some(k) = self.shop_at(self.w.hero.pos).and_then(|(_, k)| k) else { return };
        let Some(s) = self.keeper_state(k) else { return };
        if s.angry || self.w.hero.pos == s.door {
            return;
        }
        let name = self.keeper_name(k);
        let (credit, debit) = if s.credit >= amount {
            if s.credit > amount {
                self.msg(format!("Your credit is reduced by {amount} zorkmids."));
            } else {
                self.msg("Your credit is erased.");
            }
            (s.credit - amount, s.debit)
        } else {
            let delta = amount - s.credit;
            if s.credit > 0 {
                self.msg("Your credit is erased.");
            }
            if s.debit > 0 {
                self.msg(format!("Your debt increases by {delta} zorkmids."));
            } else {
                self.msg(format!("You owe {name} {delta} zorkmids."));
            }
            (0, s.debit + delta)
        };
        if let Some(st) = self.mon_mut(k).and_then(|m| m.shopkeeper_mut()) {
            st.credit = credit;
            st.debit = debit;
        }
    }

    /// Picking up goods puts them on the bill.
    pub(crate) fn picked_up_in_shop(&mut self, id: ObjectId, price: Option<i64>) {
        let Some(price) = price else {
            if let Some(o) = self.obj_mut(id) {
                o.no_charge = false;
            }
            return;
        };
        if let Some(o) = self.obj_mut(id) {
            o.unpaid = true;
        }
        let honor = if self.w.hero.gender == Gender::Female { "madam" } else { "sir" };
        let what = self.xname(id);
        self.msg(format!("For you, esteemed {honor}; only {price} zorkmids for this {what}."));
    }

    /// Dropping in a shop returns unpaid goods or offers to buy.
    /// Returns `Some(act)` when the shop handled the drop.
    pub(crate) fn drop_in_shop(&mut self, id: ObjectId) -> Option<Act> {
        let pos = self.w.hero.pos;
        let (_, keeper) = self.shop_at(pos)?;
        let k = keeper?;
        let state = self.keeper_state(k)?;
        if state.angry || pos == state.post {
            return None;
        }
        let o = self.obj(id)?.clone();
        if o.unpaid {
            if let Some(x) = self.obj_mut(id) {
                x.unpaid = false;
            }
            return None;
        }
        let name = self.keeper_name(k);
        if self.cat.object(o.kind).class == ObjectClass::Coin {
            let amount = o.quantity as i64;
            self.place_here(id, pos);
            self.donate_gold(k, amount);
            return Some(Act::Took);
        }
        let mut offer = self.offer_price(id);
        let shk_gold = self.monster_gold(k);
        let unsellable = offer <= 0 || o.eaten > 0 || matches!(self.cat.object(o.kind).class, ObjectClass::Ball | ObjectClass::Chain);
        if unsellable || self.confirmed(Confirm::KeepUnsold) {
            if unsellable {
                self.msg(format!("{name} seems uninterested."));
            }
            if let Some(x) = self.obj_mut(id) {
                x.no_charge = true;
            }
            return None;
        }
        if shk_gold == 0 {
            let credit = offer * 9 / 10 + (offer <= 1) as i64;
            if !self.confirmed(Confirm::SellForCredit) {
                self.msg(format!("{name} cannot pay you at present."));
                let that = if o.quantity == 1 { "that" } else { "those" };
                return Some(Act::Confirm(Confirm::SellForCredit, format!("Will you accept {credit} zorkmids in credit for {that}?")));
            }
            let more = if self.keeper_state(k).is_some_and(|s| s.credit > 0) { "additional " } else { "" };
            let doname = self.doname(id);
            self.place_here(id, pos);
            if let Some(s) = self.mon_mut(k).and_then(|m| m.shopkeeper_mut()) {
                s.credit += credit;
            }
            self.msg(format!("You relinquish {doname} and acquire {credit} zorkmids in {more}credit."));
            return Some(Act::Took);
        }
        let short = offer > shk_gold;
        if short {
            offer = shk_gold;
        }
        if !self.confirmed(Confirm::SellItem) {
            let only = if short { " only" } else { "" };
            return Some(Act::Confirm(Confirm::SellItem, format!("{name} offers{only} {offer} gold pieces for your {}.  Sell it?", self.xname(id))));
        }
        let doname = self.doname(id);
        self.place_here(id, pos);
        self.take_monster_gold(k, offer);
        self.give_hero_gold(offer);
        self.msg(format!("You sold {doname} for {offer} gold pieces."));
        Some(Act::Took)
    }

    fn monster_gold(&self, k: MonsterId) -> i64 {
        self.mon(k).map_or(0, |m| {
            m.inventory.iter().filter_map(|o| self.obj(*o)).filter(|o| self.cat.object(o.kind).class == ObjectClass::Coin).map(|o| o.quantity as i64).sum()
        })
    }

    fn take_monster_gold(&mut self, k: MonsterId, amount: i64) {
        let coins = self.mon(k).and_then(|m| m.inventory.iter().copied().find(|o| self.object_is_class(*o, ObjectClass::Coin)));
        if let Some(c) = coins {
            if let Some(o) = self.obj_mut(c) {
                o.quantity = (o.quantity as i64 - amount).max(0) as i32;
            }
        }
    }

    pub(crate) fn give_monster_gold(&mut self, k: MonsterId, amount: i64) {
        let g = self.kind_of("GOLD_PIECE");
        let coins = self.make_object(g, false);
        if let Some(o) = self.obj_mut(coins) {
            o.quantity = amount as i32;
        }
        self.give_monster(coins, k);
    }

    /// Which shopkeeper `dopay()` will talk to, or `None` after a refusal.
    fn shopkeeper_to_pay(&mut self) -> Option<MonsterId> {
        let hero = self.w.hero.pos;
        let keepers: Vec<MonsterId> = self.monsters_here().into_iter().filter(|id| self.mon(*id).is_some_and(|m| m.is_shopkeeper())).collect();
        let next_to = |g: &Game, k: MonsterId| g.mon(k).is_some_and(|m| m.pos.dist(hero) <= 1);
        let adjacent: Vec<MonsterId> = keepers.iter().copied().filter(|k| next_to(self, *k)).collect();
        if adjacent.len() == 1 {
            return Some(adjacent[0]);
        }
        let seen: Vec<MonsterId> = keepers.iter().copied().filter(|k| self.can_see_monster(*k)).collect();
        if keepers.is_empty() || (!self.blind() && seen.is_empty()) {
            self.msg("There appears to be no shopkeeper here to receive your payment.");
            return None;
        }
        if seen.is_empty() {
            self.msg("You can't see...");
            return None;
        }
        let resident = self.shop_at(hero).and_then(|(_, k)| k);
        if keepers.len() == 1 {
            if let Some(k) = resident {
                return Some(k);
            }
        }
        if seen.len() == 1 {
            let k = seen[0];
            if resident != Some(k) && !next_to(self, k) {
                let name = self.keeper_name(k);
                self.msg(format!("{name} is not near enough to receive your payment."));
                return None;
            }
            return Some(k);
        }
        resident.or_else(|| adjacent.first().copied()).or_else(|| {
            self.msg("There appears to be no shopkeeper here to receive your payment.");
            None
        })
    }

    /// `p`: pay the shopkeeper (`dopay()`).
    pub(crate) fn pay(&mut self) -> Act {
        let Some(k) = self.shopkeeper_to_pay() else {
            return Act::Free;
        };
        let name = self.keeper_name(k);
        if self.keeper_state(k).is_some_and(|s| s.angry) {
            if self.hero_gold() >= 1000 {
                self.take_hero_gold(1000);
                self.give_monster_gold(k, 1000);
                self.msg(format!("You try to appease {name} by giving 1000 gold pieces."));
                self.make_happy_shk(k);
                return Act::Took;
            }
            self.msg(format!("{name} is after blood, not money!"));
            return Act::Free;
        }
        if self.bill(k) <= 0 {
            self.msg(format!("You do not owe {name} anything."));
            return Act::Free;
        }
        let debit = self.keeper_state(k).map_or(0, |s| s.debit);
        let mut paid = false;
        if debit > 0 {
            let credit = self.keeper_state(k).map_or(0, |s| s.credit);
            self.msg(format!("You owe {name} {debit} zorkmids for the use of merchandise."));
            if self.hero_gold() + credit < debit {
                self.msg(format!("But you don't have enough gold{}.", if credit > 0 { " or credit" } else { "" }));
                return Act::Took;
            }
            let cash = if credit >= debit {
                self.msg("Your debt is covered by your credit.");
                0
            } else if credit == 0 {
                self.msg("You pay that debt.");
                debit
            } else {
                self.msg("That debt is partially offset by your credit.");
                self.msg("You pay the remainder.");
                debit - credit
            };
            self.take_hero_gold(cash);
            if cash > 0 {
                self.give_monster_gold(k, cash);
            }
            if let Some(s) = self.mon_mut(k).and_then(|m| m.shopkeeper_mut()) {
                s.credit = (credit - debit).max(0);
                s.debit = 0;
            }
            paid = true;
        }
        let items = self.unpaid_items();
        if items.is_empty() {
            if paid {
                self.thank_shop(k);
            }
            return Act::Took;
        }
        let credit = self.keeper_state(k).map_or(0, |s| s.credit);
        let funds = self.hero_gold() + credit;
        if funds == 0 {
            self.msg(if paid { "You have no gold or credit left." } else { "You have no gold or credit." });
            return Act::Took;
        }
        let cheapest = items.iter().map(|o| self.obj(*o).map_or(0, |x| self.unit_price(*o) * x.quantity as i64)).min().unwrap_or(0);
        if funds < cheapest {
            if items.len() == 1 {
                self.msg("You don't have enough gold to buy the item on your bill.");
            } else {
                self.msg("You don't have enough gold to buy any of the items you've picked.");
            }
            return Act::Took;
        }
        if items.len() == 1 {
            paid |= self.pay_one_item(k, items[0]);
            if paid {
                self.thank_shop(k);
            }
            return Act::Took;
        }
        self.ask(
            Prompt { text: "Itemized billing?".into(), kind: PromptKind::YesNo },
            PendingEffect::ItemizedBilling { keeper: k, items, paid },
        );
        if paid { Act::Took } else { Act::Free }
    }

    fn unpaid_items(&self) -> Vec<ObjectId> {
        self.w.hero.inventory.iter().copied().filter(|o| self.obj(*o).is_some_and(|x| x.unpaid)).collect()
    }

    /// `doname()` without the unpaid/for-sale suffix (`paydoname()` with
    /// `suppress_price`).
    fn pay_name(&self, id: ObjectId) -> String {
        let mut s = self.doname(id);
        if let Some(i) = s.find(" (unpaid,") {
            s.truncate(i);
        } else if let Some(i) = s.find(" (for sale,") {
            s.truncate(i);
        }
        s
    }

    fn pay_one_item(&mut self, k: MonsterId, o: ObjectId) -> bool {
        let Some(x) = self.obj(o).cloned() else { return false };
        if !x.unpaid || !self.carried(o) {
            return false;
        }
        let price = self.unit_price(o) * x.quantity as i64;
        let credit = self.keeper_state(k).map_or(0, |s| s.credit);
        if self.hero_gold() + credit < price {
            let credit_word = if credit > 0 { " or credit" } else { "" };
            self.msg(format!("You don't have gold{credit_word} enough to pay for {}.", self.pay_name(o)));
            return false;
        }
        let cash = self.use_credit(k, price);
        self.take_hero_gold(cash);
        if cash > 0 {
            self.give_monster_gold(k, cash);
        }
        if let Some(x) = self.obj_mut(o) {
            x.unpaid = false;
        }
        self.msg(format!("You bought {} for {price} gold pieces.", self.doname(o)));
        true
    }

    fn thank_shop(&mut self, k: MonsterId) {
        let name = self.keeper_name(k);
        self.msg(format!("\"Thank you for shopping in {name}'s {}!\"", self.shop_kind_name(k)));
    }

    pub(crate) fn answer_itemized_billing(&mut self, k: MonsterId, items: Vec<ObjectId>, paid: bool, answer: Option<Choice>) {
        match answer {
            Some(Choice::Yes) => self.ask_pay_bill_item(k, items, 0, paid),
            Some(Choice::No) => {
                let mut paid = paid;
                let mut stopped = false;
                for o in items {
                    if self.pay_one_item(k, o) {
                        paid = true;
                        self.effect_took = true;
                    } else {
                        // `dopayobj()` `PAY_CANT` stops a non-itemized bill.
                        stopped = true;
                        break;
                    }
                }
                if paid && !stopped {
                    self.thank_shop(k);
                }
            }
            _ => {
                if paid {
                    self.thank_shop(k);
                }
            }
        }
    }

    fn ask_pay_bill_item(&mut self, k: MonsterId, items: Vec<ObjectId>, index: usize, paid: bool) {
        let Some(&o) = items.get(index) else {
            if paid {
                self.thank_shop(k);
            }
            return;
        };
        let price = self.obj(o).map_or(0, |x| self.unit_price(o) * x.quantity as i64);
        let text = format!("{} for {price} zorkmids.  Pay?", capitalize(&self.pay_name(o)));
        self.ask(Prompt { text, kind: PromptKind::YesNo }, PendingEffect::PayBillItem { keeper: k, items, index, paid });
    }

    pub(crate) fn answer_pay_bill_item(&mut self, k: MonsterId, items: Vec<ObjectId>, index: usize, mut paid: bool, answer: Option<Choice>) {
        match answer {
            Some(Choice::Yes) => {
                if items.get(index).is_some_and(|&o| self.pay_one_item(k, o)) {
                    paid = true;
                    self.effect_took = true;
                }
            }
            Some(Choice::No) => {}
            _ => {
                if paid {
                    self.thank_shop(k);
                }
                return;
            }
        }
        self.ask_pay_bill_item(k, items, index + 1, paid);
    }

    fn shop_kind_name(&self, k: MonsterId) -> &'static str {
        let room = self.keeper_state(k).map(|s| s.room);
        match room.and_then(|r| self.lvl().rooms.get(r)).map(|r| r.kind) {
            Some(RoomKind::Shop(kind)) => kind.name(),
            _ => "shop",
        }
    }

    /// Per-turn shopkeeper bookkeeping (debts persist; nothing else yet).
    pub(crate) fn shop_upkeep(&mut self) {}

    /// `#chat` on shop goods: `shop_object()` and `price_quote()`.
    pub(crate) fn quote_floor_prices(&mut self) -> bool {
        if self.hero_has(nethack_content::Property::Deaf) || self.blind() || self.w.hero.in_water {
            return false;
        }
        let here = self.w.hero.pos;
        let Some((_, Some(k))) = self.shop_at(here) else { return false };
        if self.mon(k).is_none_or(|m| m.asleep || m.frozen > 0) || self.keeper_state(k).is_some_and(|s| s.angry) {
            return false;
        }
        let goods: Vec<ObjectId> = self.lvl().objects_at(here).iter().copied().filter(|o| !self.object_is_class(*o, ObjectClass::Coin)).collect();
        if goods.is_empty() {
            return false;
        }
        let quote = |g: &Game, o: ObjectId| {
            let each = g.obj(o).map_or(1, |x| x.quantity) > 1;
            let cost = if g.obj(o).is_some_and(|x| x.no_charge) { 0 } else { g.unit_price(o) };
            (cost, each)
        };
        if goods.len() > 1 {
            self.msg("Fine goods for sale:");
            for o in goods {
                let (cost, each) = quote(self, o);
                let price = if cost == 0 { "no charge".to_string() } else { format!("{cost} zorkmids{}", if each { " each" } else { "" }) };
                self.msg(format!("{}, {price}", self.pay_name(o)));
            }
            return true;
        }
        let o = goods[0];
        let (cost, each) = quote(self, o);
        let name = crate::naming::capitalize(&self.pay_name(o));
        if cost == 0 {
            self.msg(format!("\"{name}, no charge!\""));
        } else {
            let tail = self.shk_embellish(o, cost);
            self.msg(format!("\"{name}, price {cost} zorkmids{}{tail}\"", if each { " each" } else { "" }));
        }
        true
    }

    /// `shk_embellish()`.
    fn shk_embellish(&mut self, o: ObjectId, cost: i64) -> &'static str {
        if self.rng().rn2(3) == 0 {
            let mut choice = self.rng().rn2(5);
            if choice == 0 {
                choice = if cost < 100 { 1 } else if cost < 500 { 2 } else { 3 };
            }
            match choice {
                4 if cost >= 10 => {
                    let Some(def) = self.otyp(o).map(|k| self.cat.object(k)) else { return "." };
                    if def.class == ObjectClass::Food {
                        return ", gourmets' delight!";
                    }
                    let known = self.otyp(o).is_some_and(|k| self.w.discoveries.is_known(&self.cat, k));
                    let magic = if known {
                        def.magic
                    } else {
                        matches!(def.class, ObjectClass::Amulet | ObjectClass::Ring | ObjectClass::Wand | ObjectClass::Potion | ObjectClass::Scroll | ObjectClass::Spbook)
                    };
                    return if magic { ", painstakingly developed!" } else { ", superb craftsmanship!" };
                }
                3 => return ", finest quality.",
                2 => return ", an excellent choice.",
                1 => return ", a real bargain.",
                _ => {}
            }
        } else if self.obj(o).is_some_and(|x| x.artifact.is_some()) {
            return ", one of a kind!";
        }
        "."
    }

    /// The shopkeeper's side of `#chat`.
    pub(crate) fn shopkeeper_chat(&mut self, k: MonsterId) {
        let name = self.keeper_name(k);
        let owed = self.bill(k);
        if self.keeper_state(k).is_some_and(|s| s.angry) {
            self.msg(format!("{name} mentions how much {} dislikes non-paying customers.", self.pronoun(k)));
        } else if self.keeper_state(k).is_some_and(|s| s.following) {
            self.msg(format!("\"{} {}!  Didn't you forget to pay?\"", self.hello(true), self.w.hero.name));
        } else if owed > self.keeper_state(k).map_or(0, |s| s.debit) {
            self.msg(format!("{name} says that your bill comes to {owed} zorkmids."));
        } else if let Some(debit) = self.keeper_state(k).map(|s| s.debit).filter(|d| *d > 0) {
            let him = if self.mon(k).is_some_and(|m| m.female) { "her" } else { "him" };
            self.msg(format!("{name} reminds you that you owe {him} {debit} zorkmids."));
        } else if let Some(credit) = self.keeper_state(k).map(|s| s.credit).filter(|c| *c > 0) {
            self.msg(format!("{name} encourages you to use your {credit} zorkmids of credit."));
        } else {
            let gold = self.monster_gold(k);
            if gold < 50 {
                self.msg(format!("{name} complains that business is bad."));
            } else if gold > 4000 {
                self.msg(format!("{name} says that business is good."));
            } else {
                self.msg(format!("{name} talks about the problem of shoplifters."));
            }
        }
    }
}
