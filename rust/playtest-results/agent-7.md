# Agent 7 — Gehennom and bones (round 3)

Lane: Gehennom / Valley of the Dead, and bones leave+load. Played Wizard through `nethack-headless`. Vanilla C under `src/` is the behavior reference. No engine, CLI, or content files were edited.

Success criteria: (1) enter Gehennom / Valley of the Dead; (2) leave a bones file on a bones-eligible level and load it in a later game so the ghost / bones pile appears. **(1) failed. (2) half-done: a bones file was written with a named ghost; a later game never loaded it.** Doom Dlvl 4 alone would be a failed lane; this round reached Doom 8 and Oracle.

## 1. Sessions

| Session | Seed / source | Role | Commands | Deepest | Ending |
|---|---|---|---|---|---|
| `r3-bones-die-s115` | 115 | Wizard human | 900 | Doom 4 | alive (did not levelport; plural “scrolls” missed) |
| `r3-bones-die-s115b`–`e` | 115 | Wizard human | 700–1200 | Doom 4 | levelport 1→2→3, then stairs to 4; stuck in a sealed arrival room |
| `r3-bones-die-s115f` | 115 | Wizard human | 936 | Doom 4 | starved T:1132, **HP still 12(12)**; no bones |
| `r3-bones-die-s95` | 95 | Wizard human | 239 | Doom 7 | killed by a dwarf; process killed before bones flush |
| `r3-bones-die-s95b` | 95 | Wizard human | 239 | Doom 7 | same death; **bones-0-7.json written** |
| `r3-bones-load-s21` | 21, dir `r3-bones-data2` | Wizard human | 47 | Doom 7 **Oracle** | killed by a rothe; bones file **not** consumed |
| `r3-bones-load-s36` | 36, same dir | Wizard human | 371 | Doom 7 | killed by a cave spider; bones file **not** consumed |
| `r3-bones-load-s95b` | 95, same dir | Wizard human | 800 | Doom 6 | alive, searching; never reached 7 |
| `loop_load.py` | 48,12,1,7,8,24,31,50,70,90,100,3,71,145,40 | Wizard | 500 each | mostly Doom 1–3 | never reached the bones level |
| `r3-geh-s21` | 21 | Wizard human | 240 | Doom 8 | killed by a rabid rat; no Gehennom |

Scripts: `playtest-results/agent-7/play_r3.py`, `probe_r3.py`, `loop_load.py`. Transcripts under `playtest-results/agent-7/r3-*`. Bones dir: `playtest-results/agent-7/r3-bones-data2/bones/bones-0-7.json`.

Skip used: confused-read of teleportation (seed 115: Dlvl 1→2→3, both with `You materialize on a different level!`); wand of digging down with rest between falls (seeds 21/95/36). Fall damage is live (12→6, 12→9→3, etc.). Do not re-file the round-2 no-HP-on-fall or missing materialize lines.

**Deepest point:** Dungeons of Doom Dlvl 8 (Wizard seed 21). **Oracle entered** (seed 21 load, monster `Oracle` on Dlvl 7). **Castle / drawbridge / Gehennom / Valley: not entered.**

No crash, panic, or hang. Headless always exited cleanly.

## 2. Issues

Do not re-list items from `fixes.md` unless they still happen. Stair travel lines, fall damage, and the levelport materialize line all matched the fixes.

### wrong — special levels never leave or load bones (Oracle, Castle, Valley, …)

- Seed/role: Wizard seed 21 (`r3-bones-load-s21`); also implied by every Oracle/Gehennom bones attempt
- Where: Died on Doom 7 in `r3-bones-die-s95b` (regular rooms, not Oracle) and wrote `bones-0-7.json` (gzip, `hero_name` Agent7, ghost at 28,6, 21 objects). A later seed-21 game dug onto **the Oracle** at the same dungeon index (monsters included `Oracle`). The bones file was still on disk afterward — not loaded, not deleted.
- Expected (vanilla `src/bones.c` `no_bones_level()`): a special level **with** a `bonetag` / `boneid` *is* eligible. Oracle is `bonetag = "O"` in `dat/dungeon.lua`. `getbones()` still only succeeds one time in three (`rn2(3)`), but it does not refuse the level just because it is special. Valley (`V`), Sokoban, Quest, and other tagged specials are the same.
- Play: rust skips create and load whenever the level is special. Play never got a ghost on Oracle. A later game whose *own* dungeon places Oracle (or another special) on the bones key will never load those bones.

### wrong — starvation kills at full HP with no hunger damage

- Seed/role: Wizard seed 115, `r3-bones-die-s115f`
- Where: Fainted repeatedly from T:~949, `You die...` at T:1132, cause `starvation`, status **HP:12(12)** (and `scores.tmp` recorded `"hp": 12`). No HP-loss lines between fainting and death.
- Expected (vanilla `src/eat.c` / hunger): while nutrition is at or below zero the hero takes damage and can die of that damage; the tombstone HP is not left at maximum.

### odd — bumping a wall or “opening” empty space spends a command and no turn

- Seed/role: Wizard seed 115 (`r3-bones-die-s115e`, 1000 `n` commands at T:30); seed 95 load (`r3-bones-load-s95`, 700 `l` / “You see no door there” at T:47); several loop-load seeds stuck in `In what direction?` / `cancel` / `Never mind.`
- What happened: illegal diagonal into stone, or `o` then a direction with no door, did not advance `T:`. The command counter still moved. Vanilla spends a turn on a wall bump (“Wait!  That’s a wall!” / similar).
- This burned large chunks of the command budget and is why several load games never left Dlvl 1.

### note — teleport control does not offer a levelport destination

- Seed/role: Wizard seed 115 (confused-read, no control ring) hopped ±1 level with only `You materialize on a different level!`. Seed 21/76 start with a ring of teleport control; seed 76 also has a teleportation scroll but no confusion potion, so the controlled prompt was not fully exercised.
- Expected (vanilla `src/teleport.c` `level_tele()`): with teleport control, `To what level do you want to teleport?` (number or name: `oracle`, `castle`, `valley`). A destination past the bottom of Doom uses `find_hell()` and can enter Gehennom. Confused control still has an `Oops...` chance.
- Play: every confused-read hop was a nearby random level. There was never a “To what level” prompt. That blocks the only realistic skip to Castle/Valley.

### note — Wizard kit still has no food

- Seeds 21/95/115 started with no rations. Seed 115 starved on Dlvl 4. Vanilla Wizard also starts without food; listing only because it forced the starvation path and the full-HP death above.

## 3. What looked correct

- Confused scroll of teleportation: two hops on seed 115 (`As you read the scroll, it disappears.` then `You materialize on a different level!`), Dlvl 1→2→3, full HP. Matches the round-3 levelport fix.
- Wand of digging downward: `You dig a hole through the floor.` / `You fall through...` and **1d6-scale HP loss** (seed 95: 12→6; seed 21: 12→9 then 9→3). Pet can follow. Empty wand `(0:0)` may print `Nothing happens.` until `You wrest one last charge from the worn-out wand.` (vanilla wrest). Round-2 “no fall damage” did not recur.
- Stairs in new games: `You descend the stairs.`
- Oracle exists and is reachable (seed 21 Dlvl 7: monster `Oracle`).
- Death by monster records negative/zero HP, a cause, and a score (`killed by a dwarf` −6 HP, `killed by a rabid rat` 0 HP).
- **Bones file create:** after waiting for headless to finish, death on Doom 7 (seed 95, dwarf, T:167) wrote gzip `nethack-rs-bones` `bones-0-7.json`. Payload has `hero_name` Agent7, `key` dungeon 0 level 7, a monster named Agent7 (ghost) at 28,6, the dwarf, and 21 objects. First bones for a key are kept (seed 21’s later Oracle death did not replace the file).
- Headless `--dir` is shared across games: load runs saw `bones-0-7.json` still in the pool. Used-bones deletion was not checked because no `BonesLoaded` happened.
- No crash or hang.

## 4. What I could not reach

- **Gehennom / Valley of the Dead.** Castle trap doors (`dat/castle.lua` 40,8 … 55,8) and the Gehennom `no_down` branch off Castle were never in play. Deepest was Doom 8. An XL 1 Wizard dies to mid-level monsters after the digging wand runs out; teleport control never offered `valley` / `castle`.
- **Castle / drawbridge / Medusa / invocation / Sanctum / Planes / Astral / ascension.**
- **Bones load in a later game.** The file exists; no hero saw the ghost or the bones pile. Seed 21’s visit to index 7 was Oracle (special skip). Seed 36 reached a non-Oracle 7 and died without loading (vanilla 1-in-3, or the special check). Other seeds never got to 7 (stuck on Dlvl 1–3). So the lane did **not** confirm `getbones()` / ghost appearance.
- **Oracle bones.** Brief asked to die on Oracle. Seed 21 died on Oracle; rust did not write Oracle bones (special skip). Seed 115 never found Delphi.

Lane result: **failed** if both criteria are required — no Gehennom, and bones were not loaded. Progress: Oracle visited, bones file with a named ghost written on Doom 7, fall damage and materialize line confirmed fixed.
