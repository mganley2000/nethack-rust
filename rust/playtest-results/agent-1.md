# Agent 1 — Sokoban (round 3)

Lane: enter Sokoban from the Oracle upstairs, then exercise premapped mazes, boulders, pits/holes, and if possible the bag/amulet prize. Played Wizard through `nethack-headless`. Vanilla C under `src/` is the behavior reference. No engine, CLI, or content files were edited.

Success criterion: actually enter Sokoban. Doom Dlvl 4–6 without Oracle/Sokoban is a failed lane. Round 1 agent 4 never found Sokoban.

**Sokoban was not entered.** Deepest play was Doom Dlvl 6. The Oracle’s 4-fountain Delphi room, the Oracle monster, extra upstairs to Sokoban, premapped soko mazes, boulders, and the prize were never seen.

Driver: `playtest-results/agent-1/play_sokoban.py`. Kit scan: `kit-scan.txt` plus `kit-sN/`.

## 1. Sessions

| Session | Seed / role | Out folder | Commands | Turns | Depth | Ending |
|---|---|---|---|---|---|---|
| kit scan | Wizard human, seeds 1–80 + extras | `kit-sN` | `Q` only | T:1 | Dlvl 1 | inventory probe |
| `r3-s71-smoke2` | 71 Wizard | `r3-s71-smoke2` | 25 | 23 | Doom 3 | alive after confused-tele skip |
| `r3-s21` / `r3-s21-dig` | 21 Wizard | `r3-s21`, `r3-s21-dig` | 22 | 11 | Doom 5 | killed by a wererat |
| `r3-s71` | 71 Wizard | `r3-s71` | 1039 | 1088 | Doom 6 | starvation |
| `r3-s3` | 3 Wizard | `r3-s3` | 357 | 358 | Doom 5 | killed by a newt (after sleep gas) |
| `r3-s77` | 77 Wizard | `r3-s77` | 894 | 1088 | Doom 2 | starvation |
| `r3-s71b` | 71 Wizard | `r3-s71b` | ~558 then aborted | — | Doom 3–4 | driver loop; process killed |

Skip used (did not map Doom 1–3 as the whole budget):

- Seed 71 / 3 / 77 kits: potion of confusion + scroll of teleportation. Confused-read levelported **Dlvl 1 → 3** (71, 3) or **1 → 2** (77) on turn 4 with `You materialize on a different level!`
- Seed 21 kit: wand of digging `(0:8)` and 3 potions of healing. Downward zaps fell **Dlvl 1 → 5** in 4 falls, with **1d6 HP** per fall (12→9, 9→3, heal to 12, 12→10, 10→7).

**Deepest point:** The Dungeons of Doom Dlvl 6 (Wizard seed 71, XL 2, HP 19). **Sokoban / Oracle: not entered.**

No engine crash, panic, or hang. Headless always exited (or was killed from the Python driver, not the game).

## 2. Issues

Do not re-list round-1 items from `fixes.md` unless they still happen. Falling-into-hole HP, the levelport arrival line, stair travel lines, `The door resists!`, and wand-of-opening unlocks all matched the listed fixes in these sessions.

### note — Sokoban / Oracle never reached in play (lane failed)

- Seed/role: Wizard 71 (`r3-s71`), 21 (`r3-s21`), 3 (`r3-s3`), 77 (`r3-s77`)
- What happened: status `dungeon` stayed `The Dungeons of Doom`. No session had `Sokoban` in the status line, a premapped boulder maze, or an `Oracle` monster. Arrival snapshots on Doom 3–6 listed `fountains=0`. Extra upstairs besides the Doom previous-floor `<` were not used.
- Expected: Oracle is a Doom special at base 5 range 5 (`dat/dungeon.lua`, about Doom 5–9). Sokoban is chained up from that level (`direction = "up"`, entry at soko4). Engine unit test `sokoban_is_premapped_with_boulders_and_pits` (seed 9) builds the branch when the level is forced; this lane never walked there.
- Why play stopped short: foodless Wizard kits starved around T:1088 (71 on Dlvl 6, 77 on Dlvl 2); seed 21 died to a wererat on Dlvl 5 at T:11; seed 3 died on Dlvl 5 after a sleeping-gas pile-on. Oracle can sit on 7–9, which were not visited.

No `wrong` or `crash` from Sokoban rules — the branch was not exercised.

### note — falling through a dug hole now deals HP (fix holds; do not treat as open)

- Seed 21, `r3-s21` / `r3-s21-dig`
- Sequence: `z` wand of digging `>` four times, healing between when HP ≤ 8
- What happened: `You dig a hole through the floor.` / `You fall through...` and HP **12→9**, **9→3**, then after potions **12→10**, **10→7**. That is 1d6 per fall (`do_fall_dmg` in `src/dig.c` / `src/do.c`). Round 2 reported 0 damage; `fixes.md` says this was fixed.
- Expected: this is what vanilla does. An XL 1 Wizard cannot raw-dig eight times from 12 HP.

### note — confused teleport prints the arrival line (fix holds)

- Seed 71 `r3-s71-smoke2` and `r3-s71`; seed 3 `r3-s3`; seed 77 `r3-s77`
- Commands: `q` confusion potion, `r` teleportation scroll while Conf
- What happened: `As you read the scroll, it disappears.` then `You materialize on a different level!` Status jumped 1→3 (71, 3) or 1→2 (77) at full HP.
- Expected: vanilla `level_tele()` / `schedule_goto` verbose post_msg. Round 2 reported the line missing; it is present on this build.

## 3. What looked correct

- Wizard start kits after the starting-item fix: charged wands (`opening (0:8)`, `digging (0:8)`, `fire (0:5)`, `cold (0:8)`), magic marker with ink, two distinct rings, force bolt plus a second book (detect food / knock / chain lightning / healing).
- Role greeting `Hello` for Wizard; sex named because Wizard allows both.
- Confused scroll of teleportation is an uncontrolled nearby levelport with no fall damage.
- Wand of digging downward: messages match `src/dig.c`; HP loss matches `do_fall_dmg` (1d6/level).
- Stairs in new games: `You descend the stairs.` on seeds 71 and 3 (`r3-s71`, `r3-s3`). Round-1 silent stairs stay fixed.
- Doors: `The door resists!` on stuck doors; `This door is locked.`; wand of opening then `The door unlocks!` (`r3-s71` transcript around T:310–311), matching `doorlock()` in `src/lock.c` (`msg = "The door unlocks!"`). A later `o` can still `The door resists!` on a stuck unlocked door — vanilla. Empty wand: `Nothing happens.`
- Force bolt: menu lists force bolt; `The spell hits the sewer rat!` / `You kill the sewer rat!` (`r3-s3`).
- Gold detection with no gold on the level: `You feel materially poor.` (`r3-s3`, `src/detect.c`).
- Sleeping gas: `A cloud of gas puts you to sleep!` then adjacent jackal/newt bites until `You wake up.` (`r3-s3` T:348–357). Vanilla trap. The 12→1 HP drop was that pile-on, not a one-hit newt.
- Hunger/starvation: foodless Wizard kits reached `Fainting` and `You faint from lack of food.` / `starvation` at T:1088 (`r3-s71`, `r3-s77`). Score recorded.
- Detect food was already in the spell list on seed 71 (62% fail at XL 1).
- No crash or hang in `nethack-headless` across these sessions.

## 4. What I could not reach

- **Sokoban** (soko1–soko4): premapped maze, boulder glyph, pits/holes that must be filled, Sokoban luck penalties, noteleport, upstairs through the branch, zoo, bag of holding / amulet of reflection, Elbereth engraving on the prize square.
- **Oracle / Delphi**: 4 fountains around the Oracle, historic centaur statues, consultation.
- Extra upstairs on the Oracle level that chain to Sokoban (as opposed to Doom previous floor).
- Mines were not entered on purpose (this is not that lane); none of the skips landed in the Mines either.
- Quest portal (also chained to Oracle, not this lane).

The skip got past mapping Doom 1–3 (levelport to 3, or four digging falls to 5 with healing). An XL 1–2 Wizard then died or starved in the Oracle *band* without seeing the special level, so the Sokoban upstairs were never tried.
