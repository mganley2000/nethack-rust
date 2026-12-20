# Agent 3 — Round 3, Quest

## 1. Lane, seeds, roles, progress

Lane: **Quest** (find the quest portal, talk to the quest leader, enter the quest dungeon if possible).

Role: Wizard, race human, name Agent3. Headless CLI from `rust/` via a freshly built `target/debug/nethack-headless.exe` (`cargo build -q -p nethack-cli --bin nethack-headless`). Driver: `playtest-results/agent-3/quest_r3.py`. Transcripts only under `playtest-results/agent-3/`.

Scouted Wizard starting kits on seeds **1–60**. Best kits for this lane: teleportation scroll plus confusion/booze (seeds 3, 45), or teleportation plus gain level (seed 19).

| Out folder | Seed | Commands | Turns | Depth | XL | Ending |
|---|---|---|---|---|---|---|
| `r3-s3` | 3 | 1471 | 772 | Doom 5 | 2 | died of illness (tainted werejackal corpse) |
| `r3-s3b` | 3 | 1796 | 429 | Doom 5 | 2 | still alive (max-commands); downstairs in view |
| `r3-s45` | 45 | 557 | 486 | Mines 4 | 1 | killed by a dwarf (HP −17) |
| `r3-s19` | 19 | 1325 | 1172 | Doom 1 | 1 | starvation |
| `r3-s3-probe` / `probe2` / `probe4` | 3 | 52–292 | — | Doom 2–4 | 1 | hop tests |

Confused-read of a scroll of teleportation **did hop** (no fall damage): seed 3 and seed 45 both printed `You materialize on a different level!` and landed on Doom Dlvl 3 from Dlvl 1.

**Portal: not found. Leader: not spoken to. Quest dungeon: not entered.** Deepest Doom was Dlvl 5 at XL 2. No `MagicPortal` trap appeared in any `last.json`. No Oracle / Delphi / Neferet text.

## 2. Issues

### note — no crash, panic, or hang
- Seeds 3, 19, 45 Wizard; all `r3-s*` sessions
- Headless ran to ordinary death or `--max-commands`. `stderr.txt` empty. No impossible-map state on the levels that were generated.

### note — quest portal / leader call never reached in play
- Seeds 3, 19, 45; `r3-s3`, `r3-s3b`, `r3-s45`, `r3-s19`
- Happened: XL capped at 2, Doom at 5. No telepathic quest text, no `^` magic portal, no Neferet.
- Vanilla (`src/do.c` around the `at_dgn_entrance("The Quest")` block): arriving on the quest-entrance Doom level prints `quest_portal` (or `quest_portal_again` later), even below XL 14. The leader then rejects you if XL < 14.
- Engine: `change_level` (`action/movement.rs`) has no `at_dgn_entrance` equivalent. `quest_calls()` in `quest.rs` only fires when `xlevel == 14`. Play never hit that depth or XL, so this is **unconfirmed in play** — flagged so the next pass knows the arrival pager is missing from the level-change path.

### note — magic portals are created already `seen`
- Not observed (portal level never generated under the hero).
- Engine `Trap::new` sets `seen` for `Hole | MagicPortal | VibratingSquare`. Vanilla `unhideable_trap()` in `include/trap.h` is **only `HOLE`**. If the portal level is reached before XL 14, this port would show the portal as `^` as soon as the square is in view; vanilla keeps it hidden until detected / the quest call.

No other disagreement with vanilla 5.0 was confirmed on this build for the quest path. Round-1 items listed as Fixed in `fixes.md` held where we hit them (stair lines, `Whammm!!`, charged marker/wands, `You materialize on a different level!`). Negative HP on the death line matches the “Not bugs” list.

## 3. What looked correct

Confused level teleport
- Seed 3 `r3-s3` / `r3-s3b` / probes; seed 45 `r3-s45`
- Quaff blessed confusion or booze, then read `scroll of teleportation`: `Huh, What?  Where am I?` then `You materialize on a different level!` Doom 1 → 3, full HP, no falling damage.

Stairs, XP, combat, doors
- `You descend the stairs.` / `You climb up the stairs.`
- `Welcome to experience level 2.` after kills (seed 3, T:329–353)
- Locked-door kicks: `Whammm!!` (the 5.0 line, not the old `WHAMM!!`)
- Blind fight after a werejackal potion: `It hits!` / `You kill it!` / `You feel here a werejackal corpse.` (hero was Blind)

Starting Wizard kit (post-fix)
- Identified starting scrolls/potions/wands; wand charges e.g. fire `(0:5)`, marker `(0:20)`–`(0:22)`
- `Hello Agent3, welcome to NetHack!  You are a … human Wizard.` — vanilla `Hello()` default for Wizard
- Marker on a non-blank scroll: `That scroll is not blank!` — vanilla `src/write.c`

Deaths that match 5.0
- Tainted corpse: `Ulch - that meat was tainted!` / `You feel deathly sick.` / `(It must have died too long ago to be safe to eat.)` / `You are at Death's door.` / `You die from your illness.` (`r3-s3`)
- Starvation: `You faint from lack of food.` / `You die...` (`r3-s19`)
- `killed by a dwarf` (`r3-s45`); status `HP:-17(12)` — same negative-HP death line vanilla shows

## 4. What I could not reach

- **Quest portal, quest leader (Neferet the Green), quest home / locate / goal, Bell, Eye of the Aethiopica.** The lane failed: Doom Dlvl 5 / XL 2 is not the quest.
- **XL 14** and the telepathic `quest_portal` text (vanilla: eligible at XL 14+, not expelled; also on first arrival at the entrance level).
- **Oracle** special level (needed to know the chain depth; portal is Oracle+6 ±2).
- **Wish** (fountain djinni / wand / throne) so we could ask for blessed potions of gain level.
- **Blank paper**, so the marker could not write extra teleportation scrolls (5.0 refuses non-blank paper).
- Sokoban, Castle, Gehennom — out of lane; not entered.

Hopping with one teleport scroll only skipped Doom 1–2. After that the run had to walk. Seed 45 yo-yoed the Mines branch stairs until a dwarf killed the hero. Seed 19 never left Dlvl 1 and starved (Wizard kit has no food; a gain-level potion was left unused). Seed 3b saw a downstairs on Doom 5 at 9,18 but did not take it before the command cap (brown mold in that room).

Transcripts: `playtest-results/agent-3/r3-s3`, `r3-s3b`, `r3-s45`, `r3-s19`, plus hop probes `r3-s3-probe*`. Scout dumps: `scout-r3-sN/` and `scout-r3.json`.
