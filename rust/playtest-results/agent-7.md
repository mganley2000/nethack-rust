# Agent 7 — Castle, drawbridge, Gehennom (round 2)

Lane: late game only with a skip. Goal was to enter the Castle, open the drawbridge, and reach Gehennom. Played Wizard through `nethack-headless`. Vanilla C under `src/` is the behavior reference. No engine, CLI, or content files were edited.

Success criterion: actually enter Castle / drawbridge / Gehennom. Doom Dlvl 4 alone is a failed lane.

## 1. Sessions

| Session | Seed / source | Role | Commands | Deepest | Ending |
|---|---|---|---|---|---|
| `r2-s71-smoke` | seed 71 | Wizard human | 80 | Doom Dlvl 3, T:76 | alive (smoke of the skip) |
| `r2-s71` | seed 71 | Wizard human | 2200 cap | Doom Dlvl 6, T:765 | stuck looping `o` on a locked door |
| `r2-s71b` | seed 71 | Wizard human | 1677 | Doom Dlvl 5, T:1850 | starved |
| `r2-s21` | seed 21 | Wizard human | 137 | Doom Dlvl 10, T:48 | killed by a wererat |
| `r2-s21b` | seed 21 | Wizard human | 2200 cap | Doom Dlvl 11, T:937, XL 4, HP 27 | alive, searching for downstairs |
| `r2-import-stairs` | `agent-monk.exportascii.gz` | Monk | 500 | Doom Dlvl 2, T:361 | alive; left Dlvl 1 through a trap door |

Scripts / driver logs: `playtest-results/agent-7/play_castle.py`, `r2-s71-bot.log`, `r2-s21-bot.log`, `r2-s21b-bot.log`. Transcripts: `r2-s71/`, `r2-s71b/`, `r2-s21/`, `r2-s21b/`, `r2-import-stairs/`.

Skip used (not mapping Dlvl 1–3):

- Seed 71 kit: wand of opening `(0:8)`, potion of confusion, scroll of teleportation. Confused-read of the scroll levelported **Dlvl 1 → 3** on turn 4 (`r2-s71-smoke`).
- Seed 21 kit: wand of digging `(0:8)`, spell of knock. Zapping the wand **down** (`z`, `c`, `>`) fell one Doom level per charge, **Dlvl 1 → 9** in 8 zaps (`r2-s21`).

**Deepest point:** The Dungeons of Doom Dlvl 11 (Wizard seed 21, XL 4). **Castle / drawbridge / Gehennom: not entered.**

No crash, panic, or hang. Headless always exited cleanly.

## 2. Issues

Do not re-list round-1 items from `fixes.md` unless they still happen. Stair travel lines, `The door resists!`, kick-open, and `pair of` glove names all still matched the fixes in these sessions.

### wrong — falling through a hole or trap door deals no HP damage

- Seed/role: Wizard seed 21 (`r2-s21`, `r2-s21b`); also imported Monk (`r2-import-stairs`)
- Where: `r2-s21/transcript.log` — eight downward zaps of a wand of digging. Each prints `You dig a hole through the floor.` / `You fall through...` and the hero arrives on the next Doom level at **HP 12(12)** every time (T:1 Dlvl 1 → T:9 Dlvl 9, still 12 HP). Same run later died to a wererat at HP -5, so HP is not stuck. Imported Monk: `A trap door opens up under you!` / `You fall through...` at T:159–160, still **HP 14(14)** on Dlvl 2.
- Expected (vanilla `src/dig.c` `digactualhole()` then `goto_level(..., falling=TRUE)` in `src/do.c`): messages match, but `do_fall_dmg` then `losehp(d(max(dist, 1), 6), "falling down a mine shaft", KILLED_BY)` — 1d6 per level fallen. An XL 1 Wizard with 12 HP cannot survive eight unhealed falls. Trap doors use the same falling path.
- Engine: `change_level(..., Arrival::Random)` in `rust/crates/nethack-engine/src/action/movement.rs` never applies that damage. `traps.rs` and `zap.rs` both fall through with `Arrival::Random`.

### wrong — uncontrolled level teleport omits the arrival line

- Seed/role: Wizard seed 71, `r2-s71-smoke`
- Commands: `q` confusion potion `h`; `r` teleportation scroll `k` while Conf
- What happened: status jumped Dlvl 1 → 3, T:3 → T:4, hero 70,16 → 40,15. Message was only `As you read the scroll, it disappears.` No arrival line.
- Expected (vanilla `level_tele()` in `src/teleport.c`): `schedule_goto(..., flags.verbose ? "You materialize on a different level!" : NULL)`. Default verbose should print that line. (The scroll-disappears line itself is correct.)

## 3. What looked correct

- Wizard start kits after the round-1 starting-item fix: charged wand of opening `(0:8)` / digging `(0:8)`, magic marker with ink, two distinct rings, knock or detect-food book already in the spell list.
- Role greeting `Hello` for Wizard (vanilla `Hello()`); sex named because Wizard allows both.
- Confused scroll of teleportation performed an uncontrolled level teleport (± nearby dungeon levels). From Dlvl 1 the dest was deeper (Dlvl 3).
- Wand of digging downward: `You dig a hole through the floor.` / `You fall through...` and `dungeon.below()` one Doom level per charge. Pet followed (`keepdogs`). Messages match `src/dig.c`; only the HP is wrong.
- Stairs in new games: `You descend the stairs.` on seed 71 (`r2-s71` notes). Round-1 silent stairs stay fixed.
- Doors: `The door resists!`, `This door is locked.`, `As you kick the door, it crashes open!`, `The door opens.` Round-1 kick/open messages stay fixed.
- Force bolt: `Choose which spell to cast` lists `a / 0 - force bolt`, then a vertical direction prompt; `The spell hits the kobold!` / `You destroy the orc zombie!`.
- Imported Monk (`agent-monk.exportascii.gz`): kit still has `pair of leather gloves`, robe, food, confuse-monster book. Hero started on the Dlvl 1 upstairs (60,16). Walking onto a trap door **changed the dungeon level to Dlvl 2** (hero 28,13), not the round-1 warp back to the upstairs room. The downstairs-warp bug did not recur on this fall. Did not specifically stand on the remembered downstairs at 74,7 and press `>` this round.
- Stealth ring: `P` / `e` → `e - an uncursed ring of stealth (on left hand).`
- Hunger and starvation: seed 71b died `starvation` on Dlvl 5, T:1850, score recorded. Wizard kits still start with no food.
- Spiked pit: `You fall into a spiked pit!` (`r2-s21b`).
- No crash or hang across these sessions.

## 4. What I could not reach

- **Castle** (layout, moat, drawbridge, passtune, storerooms, tower wand of wishing). Never saw `DrawbridgeWall`, a castle `level_name`, or the premapped castle map.
- **Gehennom / Valley of the Dead** / invocation / Sanctum / Planes / Astral / ascension.
- **Medusa** (would sit a few levels above Castle).
- **Quest** (not this lane; XL never reached 14).
- Drawbridge open via wand of opening or knock: seed 71 still had opening `(0:8)` at the locked-door stall; seed 21 had knock in the spell list the whole time. Neither was used on a drawbridge.
- Wishing (no starting wand of wishing in seeds 1–120; Castle chest not reached).

The skip got the lane past the round-1 “stuck on Dlvl 4” failure (Dlvl 9 in 8 digging zaps, Dlvl 11 with combat), but an XL 1–4 Wizard still died or stalled in the mid-dungeon before the Castle depth (~Doom 25–29).
