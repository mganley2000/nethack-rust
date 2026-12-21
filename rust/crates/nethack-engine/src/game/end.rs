//! Death, escape, and the final score (`src/end.c`).

use super::Game;
use crate::command::{EndKind, Ending, TurnState};
use crate::event::GameEvent;

impl Game {
    /// End the game, unless an amulet of life saving intervenes.
    /// `cause` reads as a tombstone line: "killed by a jackal".
    pub(crate) fn hero_dies(&mut self, cause: &str, kind: EndKind) {
        self.finish_death(cause, kind, true);
    }

    /// Death after the caller already printed the vanilla line
    /// (`You die from starvation.`, and similar).
    pub(crate) fn hero_dies_after_message(&mut self, cause: &str, kind: EndKind) {
        self.finish_death(cause, kind, false);
    }

    fn finish_death(&mut self, cause: &str, kind: EndKind, announce: bool) {
        if self.is_over() {
            return;
        }
        if kind == EndKind::Died && self.life_saved() {
            return;
        }
        let with_amulet;
        let cause = if self.hero_has_amulet() && kind != EndKind::Ascended {
            with_amulet = format!("{cause} (with the Amulet)");
            with_amulet.as_str()
        } else {
            cause
        };
        if kind == EndKind::Died {
            // Vanilla `done()` zeros HP so the status line does not stay negative.
            self.w.hero.hp = 0;
            if let Some(form) = self.w.hero.polymorph.as_mut() {
                form.hp = 0;
            }
            if announce {
                self.msg("You die...");
            }
            self.event(GameEvent::HeroDied { cause: cause.to_string() });
            self.maybe_make_bones();
        }
        let ending = Ending { kind: kind.clone(), cause: cause.to_string(), turn: self.w.turn, score: self.score(&kind), depth: self.depth() };
        self.w.state = TurnState::GameOver(ending);
        self.w.pending = None;
        self.w.occupation = None;
    }

    /// `savelife()`.
    fn life_saved(&mut self) -> bool {
        let Some(amulet) = self.w.hero.equipment.amulet.filter(|a| self.is_kind(*a, "AMULET_OF_LIFE_SAVING")) else {
            return false;
        };
        self.msg("But wait...");
        self.msg("Your medallion begins to glow!");
        self.msg("You feel much better!");
        self.msg("The medallion crumbles to dust!");
        self.destroy_object(amulet);
        self.w.discoveries.learn(self.kind_of("AMULET_OF_LIFE_SAVING"));
        let h = &mut self.w.hero;
        h.hpmax = h.hpmax.max(10);
        h.hp = h.hpmax;
        h.nutrition = h.nutrition.max(900);
        h.polymorph = None;
        self.w.helpless = 0;
        true
    }

    /// Experience, depth reached, and gold; dying forfeits a tenth.
    fn score(&self, kind: &EndKind) -> i64 {
        let deepest = self.w.deepest as i64;
        let mut s = self.w.hero.exp + 50 * (deepest - 1);
        if deepest > 20 {
            s += 1000 * if deepest > 30 { 10 } else { deepest - 20 };
        }
        s += self.hero_gold();
        if *kind == EndKind::Died {
            s -= s / 10;
        }
        if *kind == EndKind::Ascended {
            s *= 2;
        }
        s
    }
}
