//! Shops and shopkeepers (`src/shk.c`, `src/shknam.c`).

use nethack_content::{Attribute, ObjectClass};

use crate::entity::{MonsterRole, ObjLoc, ShopkeeperState};
use crate::game::{Act, Confirm, Game};
use crate::gen::MakeOpts;
use crate::geom::Pos;
use crate::hero::Gender;
use crate::ids::{MonsterId, ObjectId};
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

    fn keeper_name(&self, k: MonsterId) -> String {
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
        price.max(1)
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

    /// Charge the shopkeeper of the hero's room for a used-up unpaid item.
    pub(crate) fn add_shop_debit(&mut self, amount: i64) {
        let keeper = self.shop_at(self.w.hero.pos).and_then(|(_, k)| k);
        let Some(k) = keeper else { return };
        if let Some(s) = self.mon_mut(k).and_then(|m| m.shopkeeper_mut()) {
            s.debit += amount;
        }
        let name = self.keeper_name(k);
        self.msg(format!("You owe {name} {amount} zorkmids."));
    }

    /// Make a shopkeeper (or any peaceful) hostile.
    pub(crate) fn anger(&mut self, id: MonsterId) {
        let was_shk = self.mon(id).is_some_and(|m| m.is_shopkeeper() && !m.shopkeeper().is_some_and(|s| s.angry));
        if let Some(m) = self.mon_mut(id) {
            m.peaceful = false;
            m.angered = true;
            if let Some(s) = m.shopkeeper_mut() {
                s.angry = true;
            }
        }
        if was_shk {
            let name = self.keeper_name(id);
            self.msg(format!("{name} gets angry!"));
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
        let Some(k) = self.make_monster(sk, post, MakeOpts { peaceful: Some(true), asleep: Some(false), no_items: true, group: false }) else {
            return false;
        };
        let names = shopkeeper_names(kind);
        let name = names[self.rng().rn2(names.len() as i32) as usize].to_string();
        let gold = 1000 + 30 * self.rng().rnd(100);
        if let Some(m) = self.mon_mut(k) {
            m.name = Some(name);
            m.role = MonsterRole::Shopkeeper(ShopkeeperState { room, door, post, angry: false, debit: 0, credit: 0 });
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
        let (was, now) = (self.lvl().room_at(from), self.lvl().room_at(to));
        if was == now {
            return;
        }
        if let Some(r) = was {
            if matches!(self.lvl().rooms.get(r).map(|x| x.kind), Some(RoomKind::Shop(_))) && !self.lvl().terrain(to).is_door() {
                self.leave_shop(r);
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
        self.msg(format!("Hello, {}!  Welcome to {name}'s {}!", self.w.hero.name, kind.name()));
        let digger = self.w.hero.inventory.iter().any(|o| self.is_kind(*o, "PICK_AXE") || self.is_kind(*o, "DWARVISH_MATTOCK"));
        if digger {
            self.msg(format!("{name} says: \"Will you please leave your pick-axe outside?\""));
        }
    }

    /// `u_left_shop()` with unpaid goods: the hero has robbed the shop.
    fn leave_shop(&mut self, room: usize) {
        let Some(k) = self.lvl().rooms[room].keeper.filter(|k| self.mon(*k).is_some()) else { return };
        let owed = self.bill(k);
        if owed <= 0 || self.keeper_state(k).is_some_and(|s| s.angry) {
            return;
        }
        self.msg(format!("You stole {owed} zorkmids worth of merchandise."));
        for o in self.w.hero.inventory.clone() {
            if let Some(x) = self.obj_mut(o) {
                x.unpaid = false;
            }
        }
        if let Some(s) = self.mon_mut(k).and_then(|m| m.shopkeeper_mut()) {
            s.debit = 0;
        }
        self.w.hero.alignment_record -= 1;
        self.anger(k);
    }

    /// Leaving the level with unpaid goods counts as robbery too.
    pub(crate) fn leaving_level_with_goods(&mut self) {
        if !self.has_unpaid() {
            return;
        }
        if let Some((r, _)) = self.shop_at(self.w.hero.pos) {
            self.leave_shop(r);
        }
    }

    /// A shop door was broken: the shopkeeper wants it paid for.
    pub(crate) fn shop_door_broken(&mut self, door: Pos) {
        let keeper = self.lvl().rooms.iter().find(|r| matches!(r.kind, RoomKind::Shop(_)) && r.doors.contains(&door)).and_then(|r| r.keeper);
        let Some(k) = keeper.filter(|k| self.mon(*k).is_some()) else { return };
        let name = self.keeper_name(k);
        self.msg(format!("{name} shouts: \"Who dared break my door?\""));
        if let Some(s) = self.mon_mut(k).and_then(|m| m.shopkeeper_mut()) {
            s.debit += 400;
        }
        self.msg("\"Cad!  You did 400 zorkmids worth of damage!\"");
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
        if self.cat.object(o.kind).class == ObjectClass::Coin {
            return None;
        }
        let offer = self.offer_price(id);
        let shk_gold = self.monster_gold(k);
        let name = self.keeper_name(k);
        if offer <= 0 || shk_gold < offer {
            if shk_gold < offer {
                self.msg(format!("{name} cannot pay you at present."));
            } else {
                self.msg(format!("{name} seems uninterested."));
            }
            if let Some(x) = self.obj_mut(id) {
                x.no_charge = true;
            }
            return None;
        }
        if self.confirmed(Confirm::KeepUnsold) {
            if let Some(x) = self.obj_mut(id) {
                x.no_charge = true;
            }
            return None;
        }
        if !self.confirmed(Confirm::SellItem) {
            return Some(Act::Confirm(Confirm::SellItem, format!("{name} offers {offer} gold pieces for your {}.  Sell it?", self.xname(id))));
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

    fn give_monster_gold(&mut self, k: MonsterId, amount: i64) {
        let g = self.kind_of("GOLD_PIECE");
        let coins = self.make_object(g, false);
        if let Some(o) = self.obj_mut(coins) {
            o.quantity = amount as i32;
        }
        self.give_monster(coins, k);
    }

    /// `p`: pay the shopkeeper.
    pub(crate) fn pay(&mut self) -> Act {
        let keeper = self.shop_at(self.w.hero.pos).and_then(|(_, k)| k).or_else(|| {
            self.w.hero.pos.neighbors().filter_map(|p| self.monster_at(p)).find(|m| self.mon(*m).is_some_and(|x| x.is_shopkeeper()))
        });
        let Some(k) = keeper else {
            self.msg("There appears to be no shopkeeper here to receive your payment.");
            return Act::Free;
        };
        let name = self.keeper_name(k);
        if self.keeper_state(k).is_some_and(|s| s.angry) {
            if self.hero_gold() >= 1000 {
                self.take_hero_gold(1000);
                self.give_monster_gold(k, 1000);
                if let Some(m) = self.mon_mut(k) {
                    m.peaceful = true;
                    if let Some(s) = m.shopkeeper_mut() {
                        s.angry = false;
                    }
                }
                self.msg(format!("You try to appease {name} by giving 1000 gold pieces."));
                self.msg(format!("{name} calms down."));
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
        if debit > 0 {
            if self.hero_gold() < debit {
                self.msg(format!("You don't have enough money to pay {name} the {debit} zorkmids you owe."));
                return Act::Free;
            }
            self.take_hero_gold(debit);
            self.give_monster_gold(k, debit);
            if let Some(s) = self.mon_mut(k).and_then(|m| m.shopkeeper_mut()) {
                s.debit = 0;
            }
            self.msg(format!("You pay {name} {debit} zorkmids for the damage and the goods you used up."));
        }
        for o in self.w.hero.inventory.clone() {
            let Some(x) = self.obj(o).cloned() else { continue };
            if !x.unpaid {
                continue;
            }
            let price = self.unit_price(o) * x.quantity as i64;
            if self.hero_gold() < price {
                self.msg(format!("You don't have enough money to buy {}.", self.the_obj(o)));
                continue;
            }
            self.take_hero_gold(price);
            self.give_monster_gold(k, price);
            if let Some(x) = self.obj_mut(o) {
                x.unpaid = false;
            }
            self.msg(format!("You bought {} for {price} gold pieces.", self.doname(o)));
        }
        self.msg(format!("Thank you for shopping in {name}'s {}!", self.shop_kind_name(k)));
        Act::Took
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

    /// The shopkeeper's side of `#chat`.
    pub(crate) fn shopkeeper_chat(&mut self, k: MonsterId) {
        let name = self.keeper_name(k);
        let owed = self.bill(k);
        if self.keeper_state(k).is_some_and(|s| s.angry) {
            self.msg(format!("{name} mentions how much {} dislikes non-paying customers.", self.pronoun(k)));
        } else if owed > 0 {
            self.msg(format!("{name} says that your bill comes to {owed} zorkmids."));
        } else {
            self.msg(format!("{name} talks about the problem of shoplifters."));
        }
    }
}
