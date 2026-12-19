//! Monster turns (`src/monmove.c`, `src/dogmove.c`).

use crate::game::Game;
use crate::ids::MonsterId;

impl Game {
    /// One action for a monster that has movement left. Monsters do not
    /// act until the monsters-and-combat step.
    pub(crate) fn monster_turn(&mut self, _id: MonsterId) {}

    /// Pets get hungry over time (`dog_hunger()`).
    pub(crate) fn pet_hunger_tick(&mut self) {}
}
