//! Melee and the other attack paths (`src/uhitm.c`, `src/mhitu.c`,
//! `src/mhitm.c`).

use crate::event::{Actor, GameEvent};
use crate::game::Game;
use crate::ids::MonsterId;

impl Game {
    /// The hero attacks a monster in melee. Hits do no damage until the
    /// monsters-and-combat step.
    pub(crate) fn hero_melee(&mut self, id: MonsterId) {
        let name = self.mon_nam(id);
        self.msg(format!("You miss {name}."));
        self.event(GameEvent::Attack { attacker: Actor::Hero, defender: Actor::Monster(id), hit: false, damage: 0 });
    }
}
