# Agent 4: Mines, Sokoban, and Quest

Playtest of the Rust engine through `nethack-headless`. No engine, CLI, or content files were changed.

## 1. Lane, seeds, roles, branches, turns/depth

Lane: descend the Dungeons of Doom, take branch stairs, and check Mines / Sokoban / Quest.

| Seed | Role / race | Out folders | Commands | End state |
|---|---|---|---|---|
| 6 | Valkyrie / dwarf | `agent-4/s1`, `agent-4/s1b`, `agent-4/g6`, `agent-4/g6b` | 250–800 | Entered **The Gnomish Mines**. `s1` reached Mines Dlvl 4, T:249. `s1b` died to a bugbear on Mines Dlvl 4, T:223. `g6b` stayed on Mines Dlvl 3, T:794, HP 28. |
| 1 | Barbarian / human | `agent-4/s2`, `agent-4/g1`, `agent-4/g1b` | 350–800 | Entered **The Gnomish Mines** from Doom Dlvl 2. `g1b` reached **Minetown** on Mines Dlvl 5, T:794, HP 28. |
| 9 | Samurai / human | `agent-4/s3`, `agent-4/g9`, `agent-4/g9b`, `agent-4/g9c` | 500–1200 | Doom Dlvl 5, T:652, HP 28. Did not enter a branch. |
| 12 | Valkyrie / dwarf | `agent-4/s4`, `agent-4/g12`, `agent-4/g12b` | 500–900 | Doom Dlvl 2. `g12b` died to a water moccasin after a fountain of snakes, T:789. |
| 15 | Barbarian / human | `agent-4/s5`, `agent-4/g15`, `agent-4/g15b`, `agent-4/g15c` | 500–1200 | Doom Dlvl 2, T:928, HP 23. Did not enter a branch. |

Branches entered:

- **Gnomish Mines:** seed 6 (Dlvl 2 → Mines Dlvl 3) and seed 1 (Dlvl 2 → Mines Dlvl 3). Status changed to `The Gnomish Mines`.
- **Minetown:** seed 1, Mines Dlvl 5. Watch captain, watchman, town rooms, fountain.
- **Sokoban:** not entered.
- **Quest:** portal not found; leader not talked to.

## 2. Issues

### wrong — gnome chat text

- Seed 6, Valkyrie/dwarf, `agent-4/g6b` (also `agent-4/g6`).
- `#chat` toward a peaceful gnome / gnome lady produced `The gnome lady talks about spelunking.` and `The gnome talks about spelunking.`
- Vanilla: gnomes use `MS_ORC`. For a non-gnome hero who is not hallucinating, `sounds.c` falls through to `grunts.` Same-race gnome heroes get the humanoid line `Many enter the dungeon, and few return to the sunlit lands.`
- Seed 1 Minetown, `agent-4/g1b` T:695 and T:772, same wrong gnome line for a human Barbarian.

### wrong — dwarf chat text

- Seed 6, Valkyrie/dwarf, `agent-4/g6b` T:664, `#chat` toward a peaceful dwarf.
- Observed: `The dwarf talks about spelunking.`
- Vanilla `sounds.c`: peaceful dwarves `talks about mining.`

### wrong — boot names omit “pair of”

- Seed 1, Barbarian, `agent-4/g1` and `agent-4/g1b`, Mines Dlvl 3, T:440–441.
- Observed: `The gnome picks up a hard shoes.` then `The gnome puts on a hard shoes.`
- Vanilla `objnam.c` names boots as `a pair of hard shoes` (unidentified iron shoes).

### wrong — closed doors remembered with no adjacent mapped terrain

- Seed 9, Samurai, `agent-4/g9c`, Doom Dlvl 5. Replay in `agent-4/watch-data` / watcher log.
- First sighting of closed door `(13,9)`: T:383, hero `(25,10)`, door `visible=true`, all eight neighbors still unseen (`terrain: null`).
- First sighting of closed door `(43,4)`: T:420, hero `(37,5)`, door `visible=true`, all eight neighbors still unseen.
- Later the same doors remain in memory as lone `+` glyphs with no mapped floor, wall, or corridor beside them (`agent-4/g9c/last.json`).
- Vanilla vision that can see a door also maps the adjacent squares in line of sight, including the near-side floor used to open it. Isolated door memory made those rooms look unreachable and hid the rest of Dlvl 5, including any down stairs.

### note — unseen cells still report `lit`

- Seen in JSON views such as `agent-4/g9c/last.json` and `agent-4/g15c/last.json`.
- `PlayerView` leaves `terrain` as `None` for unseen cells, but still copies `level.is_lit(p)` into `lit`. Hundreds of never-seen cells have `lit: true`.
- Vanilla does not reveal light state for unexplored squares. The ASCII map hid this because unknown terrain is drawn as space.

## 3. What looked correct

- Welcome lines matched role/race/alignment: dwarven Valkyrie, human Barbarian, human Samurai.
- Doom stairs worked: standing on `>` and taking them arrived on the next level’s up stairs. Status stayed `The Dungeons of Doom` with increasing `Dlvl`.
- Mines branch stairs on Doom Dlvl 2 for seeds 1 and 6. After `>`, status became `The Gnomish Mines  Dlvl:3`. Arrival was on Mines up stairs. Returning was not fully tested after the deeper Mines descent.
- Mines filler looked like caves, with gnomes, gnome lords/ladies, dwarves, gnomish wizards, and mines traps (hole, pit, bear trap, dart). Seed 1 Mines Dlvl 4: `It jumps into a hole!` when a monster entered a hole.
- Race peace rules matched vanilla: dwarf hero saw peaceful gnomes and dwarves; human heroes saw hostile gnomes and dwarves. Minetown watch and some town gnomes/dwarves were peaceful.
- Minetown on seed 1 Mines Dlvl 5 had town rooms, a fountain, watch captain, and watchman. Status stayed `The Gnomish Mines`, as in vanilla.
- Search found hidden passages and hidden doors: `You find a hidden passage.` / door-open messages.
- Fountains prompted `Drink from the fountain?` and produced vanilla-style results: `The water is foul!  You gag and vomit.`, `A wisp of vapor escapes the fountain...`, `The cool draught refreshes you.`, `The water is contaminated!` with strength loss, and `An endless stream of snakes pours forth!`
- Prayer asked `Are you sure you want to pray?`, then `You begin praying to Tyr.`, shimmering/golden glow, `You finish your prayer.`, and healing. Prayer occupied multiple turns.
- Combat messages in the Mines looked ordinary: throws, shots, misfires, monster item pickup, `Pardon me, the gnome.`
- Cave spiders hidden under objects used the vanilla-style line `A cave spider was hidden under a gem!`
- No crash, panic, or hang in these sessions.

## 4. What I could not reach

- **Sokoban.** Seeds 9, 12, and 15 never got far enough. Seed 9 stalled on Doom Dlvl 5; seeds 12 and 15 stalled or died on Dlvl 2. No Sokoban up-stairs, boulders, pits/holes, or conduct messages were observed.
- **Oracle.** Not seen.
- **Quest portal and quest leader.** Not reached. No telepathic quest message, portal, or leader conversation.
- **Mines’ End / luckstone.** Seed 1 reached Minetown on Mines Dlvl 5 but did not take the town down stairs before the command budget ended. Seed 6 stayed on Mines Dlvl 3.
- **Minetown shops / shopkeepers.** Watch and fountain were seen; no shopkeeper or shop transaction was observed.
- **Minetown fountain-watch warning.** Town fountain was mapped; it was not kicked or dried up.
