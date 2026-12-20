# Agent 6 — Castle and drawbridge (round 3)

Lane: Castle / drawbridge. Goal was to enter the premapped Castle (last Doom level, around Dlvl 25–29), open the drawbridge (wand of opening, knock, or passtune), and look at storerooms / tower / wish chest if present. Played Wizard through `nethack-headless` (`cargo build` debug binary, then the same driver). Vanilla C under `src/` is the behavior reference. No engine, CLI, or content files were edited.

Success criterion: actually **enter the Castle**. Doom Dlvl 4 or even Dlvl 11 without Castle is a failed lane.

## 1. Lane, seeds, roles, depth

| Session | Seed | Role | Commands | Deepest | Ending |
|---|---|---|---|---|---|
| `r3-s191` | 191 | Wizard human | 651 | Doom **Dlvl 8**, T:609, XL 3, HP -2 | killed by an invisible hill orc |
| `r3-s191b` | 191 | Wizard | 149 | Doom Dlvl 8, T:134, XL 1 | killed by a werejackal |
| `r3-s191c` | 191 | Wizard | 179 | Doom Dlvl 7, T:157, XL 2 | killed by a giant ant |
| `r3-s71c` | 71 | Wizard | 723 | Doom Dlvl 5, T:802, XL 2 | killed by a jackal |
| `r3-s77` | 77 | Wizard | 2200 cap | Doom Dlvl 6, T:528, XL 4, HP 30 | alive; cancel-looped after T:528 |
| `r3-s115` | 115 | Wizard | 946 | Doom Dlvl 4, T:1132 | starved |
| `r3-s71` / `r3-s71b` / `r3-s71d` | 71 | Wizard | 80–968 | Doom Dlvl 3–4 | search/loot loops; spider / kobold zombie |
| `r3-s115-smoke2` | 115 | Wizard | 100 | Doom Dlvl 4 | alive (2 levelports) |
| `r3-s71-smoke2` | 71 | Wizard | 100 | Doom Dlvl 3 | alive (1 levelport) |
| `r3-s191-smoke2` | 191 | Wizard | 120 | Doom Dlvl 7 | alive (6 digging zaps) |
| `r3-chest` | 71 replay | Wizard | ~360 | Doom Dlvl 4 | standing on a locked chest |

Skip used (not mapping Doom 1–3):

- Seed 71 / 77 / 115 kits: potion of confusion + scroll of teleportation. Confused-read levelported with **no fall damage** and printed `You materialize on a different level!` (1→3, 1→2 then 3, or 1→2→3).
- Seed 191 kit: wand of digging `(0:6)`, extra healing, knock. Six downward zaps reached **Dlvl 7** in ~100 turns; each fall took HP (e.g. 12→10, then 10→8). Extra healing was drunk between falls (`HP:12(14)`).

**Deepest point:** The Dungeons of Doom **Dlvl 8** (Wizard seed 191, XL 3). **Castle / drawbridge: not entered.** No `DrawbridgeWall`, no castle `level_name`, no premapped moat map, no Gehennom. Medusa was not seen.

No crash, panic, or hang of the engine. Headless always exited cleanly; one bot session closed stdout after a no-turn `Z` loop (`r3-s71`).

## 2. Issues

Do not re-list round-1 items from `fixes.md` unless they still happen. Stair travel lines, `The door resists!`, `Whammm!!`, fall damage, and `You materialize on a different level!` all still matched the fixes in these sessions.

### wrong — wand of opening does not unlock a locked chest (`boxlock` missing)

- Seed/role: Wizard seed 71
- Where: `playtest-results/agent-6/r3-chest/` (replay of `r3-s71d` through the first `#loot`, then zap)
- Commands: stand on the chest at 71,15 (`You see here a chest.`), `#loot` → `Hmmm, it turns out to be locked.` Then `z`, `c` (wand of opening `(0:8)`), `>` (down). Turn 341→342, **messages: (none)**. `#loot` again: still `Hmmm, it turns out to be locked.` Inventory after: wand of opening **`(0:7)`**.
- Expected (vanilla `src/zap.c` object case `WAN_OPENING` / `SPE_KNOCK` → `boxlock()` in `src/lock.c`): `Klick!`, `obj->olocked = 0`. A later `#loot` should open the box, not repeat the locked line.
- Why it matters here: Castle’s wish chest is a **locked chest** in `dat/castle.lua`. Opening it with a wand of opening or knock is the usual post-drawbridge step. Rust `zap_vertical` handles digging/polymorph/rays only; `OPENING` falls through with no object hit. `immediate_beam` also never calls a box unlock. `use_charge` runs before the beam, so the charge is spent for nothing.
- Knock was not zapped at this chest, but it uses the same `beam("OPENING", …)` path (`KNOCK` maps to `OPENING` in `zap.rs`).

The locked-chest `#loot` wording itself is vanilla (`src/pickup.c`: `Hmmm, %s turns out to be locked.`).

## 3. What looked correct

- Wizard kits after the starting-item fix: charged marker, charged wand (opening `(0:8)`, digging `(0:6)`, cold `(0:8)`, …), two distinct rings, force bolt + a second book already in the spell list. Starting HP 12 (no Con bonus). Greeting `Hello` for Wizard.
- Confused-read teleportation: `As you read the scroll, it disappears.` then `You materialize on a different level!` and a nearby Doom depth change, **full HP**. Stacked `2 uncursed scrolls of teleportation` (seed 115) both fired (Dlvl 1→2→3). Round-2 missing materialize line stays fixed.
- Wand of digging down: `You dig a hole through the floor.` / `You fall through...` and `dungeon.below()` one Doom level per charge. Fall damage now applies (`Arrival::Falling`): seed 191 HP 12→10 then 10→8 on the first two drops (1d6). Extra healing raised max HP. An empty `(0:0)` wand was left after six zaps. Round-2 “no fall damage” stays fixed.
- Stairs: `You descend the stairs.` on new games (seeds 71, 77, 115, 191). Round-1 silent stairs stay fixed.
- Doors: `The door resists!`, `The door opens.`, `As you kick the door, it crashes open!`, `Whammm!!`. Round-1 kick/open wording stays fixed.
- Combat/spells: `The spell hits the gecko!` / `You kill the gecko!`; force-bolt menu `Choose which spell to cast`. Invisible attacker printed `It hits!` and the death line named `an invisible hill orc` (vanilla for an unseen attacker).
- Hunger/starvation: Wizard kits still start with no food. Seed 115 died `starvation` on Dlvl 4, T:1132, HP still 12(12). Seed 71b fainted then died to a cave spider. Score recorded.
- Secret-door search on a dead-end upstairs room (seed 71c, Dlvl 4) eventually found a way to downstairs (`You descend the stairs.` to Dlvl 5).
- `#loot` on a locked chest sets `lknown` and prints the vanilla locked line; it does not crash.

## 4. What I could not reach

- **Castle** (premapped layout, moat, `DrawbridgeWall`, passtune, storerooms, tower wish chest). Never saw those terrains or a castle special name.
- Opening a **drawbridge** via wand of opening, knock, or tune. Seed 71 still had opening `(0:8)` at death; seed 191 still knew knock. Neither was used on a bridge. Opening *was* used on a locked floor chest and failed (issue above).
- Medusa (a few levels above Castle), Gehennom / Valley (left to agent 7), invocation, Sanctum, Planes, Astral, ascension.
- Deeper than Doom Dlvl 8. Mid-dungeon XL 1–4 Wizards died to orcs/ants/jackals/starvation or stalled exploring before Castle depth (~25–29).

The skip beat round 1’s “stuck on Dlvl 4” (levelport in 4 turns, six digs to Dlvl 7), but this lane still **did not enter the Castle**.

Scripts / logs: `playtest-results/agent-6/play_castle.py`, `probe_kits.py`, `r3-s*-bot.log`, `r3-*-summary.json`. Transcripts: `r3-s191/`, `r3-s191b/`, `r3-s191c/`, `r3-s71c/`, `r3-s77/`, `r3-s115/`, `r3-chest/`, plus smokes.
