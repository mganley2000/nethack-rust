# Agent 7 — Saves, bones, and the vanilla importer

Lane: save/load, determinism, death/bones, and `--import` of a vanilla exportascii save. All runs used `nethack-headless` from `C:\repos\NetHack-1\rust`. No engine, CLI, or content files were edited.

## 1. What was exercised

**Save/load.** Seed 1, human Valkyrie `Agent7`, `--dir playtest-results/agent-7/data`. Played through turn 12 (`playtest-results/agent-7/s1`), picked up 23 gold, then `S`. Reloaded `data/save.json` in a new process (`s1-load-initial`) and compared `last.json`. Map ASCII, cell views, inventory, monsters/pet, hero position, turn, HP, Pw, AC, gold, and status all matched. Only the restore message differed. Then played more turns after load (`s1-load`) to turn 18.

**Determinism.** Same seed 1, Valkyrie, name `Agent7`, and script `det.txt`, two fresh dirs (`det-a` / `det-b`). `transcript.log`, `last.txt`, `last.json`, and `commands.txt` were byte-identical.

**Death and bones.** Several deaths:

| Who | Seed | Depth / place | Cause | Bones file? |
|---|---|---|---|---|
| Bones7 | 1 | Doom Dlvl 2 | starvation (turns 1972, 2002) | no |
| Bones7 | 1 | Doom Dlvl 2 | killed by a fox (turn 1844) | no |
| BonesB | 2 | Gnomish Mines Dlvl 3 | killed by a gnome lady | no |
| BonesC | 7 | Doom Dlvl 1 | killed by a newt (search runs) | no |
| BonesC | 7 | Gnomish Mines Dlvl 3 | gnome lord / gnome wand | no |

No `bones/` directory or `bones-*-*.json` file ever appeared under the `--dir` folders. Scores were recorded in `scores.json`. After those deaths the previous `save.json` was still loadable (headless does not delete the save on `--load`).

Vanilla `savebones()` refuses bones at depth ≤ 3 because `rn2(1 + (depth >> 2))` is always 0, and Mines levels are branch levels. The deaths above therefore do not prove bones are broken; they also never reached a Doom level where bones can spawn.

**Import.** `--import crates/nethack-import/tests/data/agent-monk.exportascii.gz` into `import-data` (`import1`). Then ~20 commands (`import-play`), `S`, reload (`import-load-initial` / `import-load`), and a few more turns.

Imported state looked coherent: lawful human Monk `Agent` the Candidate, HP 14, AC 4, Pw 5, turn 5, pet `Pepper` (little dog), robe and +2 leather gloves worn, healing potions, food, spellbook and confuse-monster spell, starting room with fountain, closed door, upstairs under the hero, hole trap visible to the east. After play and save, reload matched map, inventory, pet, turn, HP, and cells. Continued to turn 19.

How far: save/load stayed on Doom Dlvl 1. Bones attempts reached Doom Dlvl 2 and Mines Dlvl 3. Import stayed on Doom Dlvl 1. No crash or hang.

## 2. Issues

### wrong — eating stops without “Continue eating?”
- Seed 2, Valkyrie `BonesB`, `playtest-results/agent-7/bones2-eat2`
- Started eating the food ration while already well fed. Message: `You're having a hard time getting all of it down.` Eating stopped; the ration stayed in inventory; status became Satiated.
- Vanilla `eat.c` asks `Continue eating?` here (unless paranoid eating is set). The engine comment says it uses the default answer and skips the prompt. A player never gets the choice.

### note — headless `--load` leaves `save.json` in place
- After every `--load`, `playtest-results/agent-7/data/save.json` (and the other `--dir` saves) remained.
- The interactive client deletes the save on restore, “like vanilla.” Headless can reload the same file again, which helped this lane, but it is not vanilla save lifetime.

### note — no bones file after the deaths that were reached
- `--dir` folders `bones-data`, `bones2-data`, and `bones3-data` contain `save.json` and `scores.json` only.
- Expected for Dlvl 1–3 and for Mines. Bones creation and bones loading were not observed.

### note — death status sometimes shows negative HP
- Examples: `HP:-5(39)` (`bones2-fightout`), `HP:-16(37)` (`bones3-fightlord`), `HP:-4(37)` (`descend-14`).
- Game over still fired. Vanilla can also show a negative `u.uhp` on the status line; recording it in case the port is supposed to clamp.

### note — headless never removes a bones file after `BonesLoaded`
- The GUI client calls `remove_bones_file` when a level is built from bones. Headless does not. Could not exercise this because no bones existed.

## 3. What looked correct

- New game, movement, pet swap (`You swap places with your little dog` / `Pepper`), pickup (`$ - 23 gold pieces`), inventory, stairs (`>` / `<`), open/kick doors (`This door is locked.`, `As you kick the door, it crashes open!`), search (`You find a hidden door.`, `You find a hidden passage.`).
- `S` wrote gzipped `save.json`. `--load` printed `Restoring save file...` and restored turn, HP, map memory, inventory, gold, and pet position.
- Save/load after a long explored game (Bones7, turn 1800, Dlvl 2) still restored.
- Two identical seed/script runs produced identical transcripts.
- Combat, pet attacks, hunger (`Hungry` → `Weak` → `Fainting` → starvation), prayer (`You begin praying to Odin` / `You feel much better`), and scores on death all ran.
- Import of the gzipped vanilla Monk save succeeded; Monk kit, pet name, map features, save, and reload all lined up.
- Eating from the floor worked when standing on the item (`What do you want to eat?` / `, - a yellow mold corpse`). Yellow mold correctly reported `Ecch - that must have been poisonous!`

## 4. What I could not reach

- A bones file. Needed a death on a Doom level of depth 4 or more; attempts died on Dlvl 1–2 or in the Mines first.
- Encountering bones on a later game of the same `--dir` and level.
- Whether a used bones file is deleted (headless vs GUI).
- Import play beyond Dlvl 1, and import of any other vanilla save.
- Wizard-mode or debug forcing of bones.

Scripts, transcripts, saves, and scores are under `playtest-results/agent-7/`.
