# Agent 6 — Castle, Gehennom, and endgame

## 1. Lane, seeds, roles, depth

Lane: Castle, Gehennom, and endgame. Goal was to descend, fight, and exercise late-game systems if reached.

| Session | Seed / source | Role | Commands | Deepest status line | Ending |
|---|---|---|---|---|---|
| `s1` | seed 1 | Valkyrie human | 300 | The Dungeons of Doom Dlvl:2, T:298, HP 17 | still alive |
| `s1-cont` | seed 1, replay of `s1` | Valkyrie | 1200 | The Dungeons of Doom Dlvl:4, T:1199, HP 31, XL 3 | still alive |
| `s2` | seed 2 | Barbarian human | 300 | The Dungeons of Doom Dlvl:2, T:301, HP 17 | still alive |
| `s2-cont` | seed 2, replay of `s2` | Barbarian | 1200 | The Dungeons of Doom Dlvl:4, T:1255, HP 31, XL 2 | still alive |
| `s3` | seed 7 | Samurai human | 1500 cap | The Dungeons of Doom Dlvl:4, T:968, HP 36 | died of illness |
| `s4` | seed 11 | Valkyrie human | 1200 cap | The Gnomish Mines Dlvl:4, T:745, HP 0 | killed by a bugbear |
| `import1` | `agent-monk.exportascii.gz` | Monk | 80 | The Dungeons of Doom Dlvl:1, T:66, HP 14 | still alive |
| `import-cont` | same import, replay of `import1` | Monk | 500 | The Dungeons of Doom Dlvl:1, T:374, HP 14 | still alive; `>` on downstairs warped the hero |
| `import-manual` | same import | Monk | short script | Dlvl:1 | inventory, pray, sit checked |
| `stairs-up2` | seed 1 replay | Valkyrie | climb back up | returned to Dlvl:1 | still alive |

**Deepest point:** The Dungeons of Doom Dlvl:4 (Valkyrie seed 1, Barbarian seed 2, Samurai seed 7) and The Gnomish Mines Dlvl:4 (Valkyrie seed 11).

**Castle / Medusa / Gehennom / Valley / vibrating square / Sanctum / planes / Astral:** not reached.

No crash, panic, or hang was observed. The headless process always exited cleanly.

## 2. Issues

### wrong — imported save: `>` on downstairs warps to the upstairs room

- Seed/role: imported Monk (`Agent`)
- Where: `playtest-results/agent-6/import-cont/` (also attempted in that session after `import1`)
- What happened: After exploring Dlvl:1, the hero stood on the downstairs at 74,7 (`>` visible once stepped off). Command `>` left the hero at 60,16, still Dlvl:1, with `messages: (none)`. This repeated 7 times (turns 256→257, 275→276, and later). Example: transcript around the `>` at T:256, hero 74,7 → T:257, hero 60,16.
- Expected (vanilla): `>` on downstairs changes to Dlvl:2 and prints `You descend the stairs.` The hero should not jump back to the Dlvl:1 upstairs room.

This blocked any descent from the imported save.

### wrong — missing stairs travel messages

- Seed/role: Valkyrie seed 1
- Where: `s1` descend at T:296→297 (`>` on Dlvl:1 downstairs); `stairs-up2` climb at T:299→300 (`<` on Dlvl:2 upstairs)
- What happened: Level changed and the hero arrived on the matching stairs, but the message line was empty.
- Expected (vanilla, verbose default): down → `You descend the stairs.`; up → `You climb up the stairs.`

### wrong — starting HP is +1 when Constitution is 17 or more

- Where: new games only
- Observed:
  - Valkyrie seed 1, Con 17: HP 17(17) at T:1 (`s1`)
  - Barbarian seed 2, Con 18: HP 17(17) at T:1 (`s2`)
  - Samurai seed 7, Con 18: HP 16(16) at T:1 (`s3`)
  - Valkyrie seed 11, Con 15: HP 16(16) at T:1 (`s4`)
- Expected (vanilla `newhp()`): initial HP is role infix + race infix, with **no Con adjustment**. Human infix is 2, so Valkyrie/Barbarian start at 16, Samurai at 15. Seed 11 (Con 15) matched 16; the Con 17/18 starts were one point high. Imported Monk Con 11 stayed HP 14, which matches vanilla Monk 12 + human 2.

### wrong — failed door open says "The door is stuck."

- Where: `s1-cont`, `s2`, `s3`, `import1`, `import-cont`
- What happened: walking into / opening a closed door sometimes printed `The door is stuck.`
- Expected (vanilla `doopen()`): `The door resists!`

### wrong — kick-fail message is `WHAMM!!`

- Where: `s2-cont` (locked/closed door on Dlvl:4, repeated kicks), `s4`, `import-cont`
- What happened: a kick that did not break the door printed `WHAMM!!`
- Expected (vanilla 5.0 `dokick.c`): `Whammm!!` or `Thwack!!`

### wrong — doors shatter at Strength 15

- Seed/role: Valkyrie seed 1, St:15
- Where: `s1` transcript, first kick at T:6 (`As you kick the door, it shatters to pieces!`); two later shatters in the same session
- Expected (vanilla): shatter only if `ACURR(A_STR) > 18`. Strength 15 should crash the door open (`As you kick the door, it crashes open!`) or fail, not shatter.

### wrong — visible adjacent monster attack printed as `It bites!`

- Where: `s3` T:602, bat at 32,7 next to hero 33,7, map shows `B`; T:769, jackal at 49,12 next to hero 49,11, map shows `d`. Also `s2-cont`, `s4`, `import-cont`.
- Expected (vanilla `hitmu()` / `Monnam()`): `The bat bites!` / `The jackal bites!` when the monster is seen. `It bites!` is for an unseen attacker.

### wrong — monster miss message drops the exclamation mark

- Where: `s2-cont` `The newt misses.`; `s3` `The bat misses.` / `The fox misses.`; `s4` `The sewer rat misses.` / `The gnome lady misses.`
- Expected (vanilla `missmu()`): `The newt misses!` (bang, not period)

### wrong — tainted corpse illness is incomplete and always fatal

- Seed/role: Samurai seed 7
- Where: `s3`, Dlvl:3, T:952–968
- What happened: eating old goblin/bat corpses printed `Ulch - that meat was tainted!` and `You feel deathly sick.` Status gained `FoodPois`. Three more tainted corpses each printed `You feel deathly sick.` again. HP stayed 36. About 16 turns later: `You die from your illness.` No recovery, and none of the illness progress messages appeared.
- Expected (vanilla):
  - after `Ulch...`: `You feel deathly sick.` only on first illness; later helpings `You feel even worse.` / `much worse.`
  - also `(It must have died too long ago to be safe to eat.)`
  - during the timer: `Your sickness feels worse.` / `Your sickness is severe.` / `You are at Death's door.`
  - food poisoning (`SICK_VOMITABLE`) can recover with a Constitution check instead of always dying

### wrong — unseen squeaky-board message

- Where: `s1-cont`, 22 times: `You hear a distant squeak.`
- Expected (vanilla `trap.c`): `You hear <note> squeak nearby.` or `You hear <note> squeak in the distance.`

### note — squeaky-board spam

- Same 22 distant-squeak messages in ~1200 turns of `s1-cont`. I did not see the trap squares, so this is only a frequency note, not a confirmed extra bug beyond the wording above.

## 3. What looked correct

- New-game welcome lines, starting maps, pets (little dog / kitten / Hachi), and role titles.
- Vi movement, `>` / `<` actually changing levels on **new** games (`s1` Dlvl:1→2; `stairs-up2` Dlvl:2→1). Arrival hides stairs under `@` until the hero steps off.
- `>` off stairs on a new game: smoke test printed `You can't go down here.`
- Closed doors: `The door opens.` Kick success: `As you kick the door, it crashes open!` / `... shatters to pieces!` (shatter itself is wrong at St 15; the crash-open wording matched).
- Search: `You find a hidden door.` and `You find a hidden passage.`
- Combat: `You miss the lichen.`, `You kill the lichen!`, `You destroy the kobold zombie!` (undead destroy wording), `The goblin hits!`, `The bugbear hits!`, `Pardon me, your little dog.`
- Pickup: gold and single items (`$ - 22 gold pieces.`, `e - a scroll labeled FOOBIE BLETCH.`). Burden: `Your movements are slowed slightly because of your load.`
- Hunger: `You are beginning to feel hungry.`, `This food ration is delicious!`, `You finish eating the food ration.`
- Experience: `Welcome to experience level 2.` / `3.`
- Engraving sense: `Something is written here in the dust.` Import graffiti: `There's some graffiti on the floor here.`
- Mines branch: status changed to `The Gnomish Mines  Dlvl:4`. Gnome threw a thonged club; `The thonged club returns to the gnome's hand!` matched vanilla tether return. `The gnome lady shoots 2 crossbow bolts!` / `You are hit by a crossbow bolt.`
- Gas spore: `Boom!` and `You are caught in the gas spore's explosion!`
- Prayer prompt: `Are you sure you want to pray?`; cancel → `Never mind.`
- Sit on imported upstairs: `You sit on the stairs.`
- Import of `agent-monk.exportascii.gz`: Monk `Agent`, lawful, HP 14, Dlvl:1 T:5, pet Pepper, identified starting kit (gloves, robe, create-monster scroll, healing potions, food, confuse-monster book), fountain and trap visible. Inventory and spells listed correctly.

## 4. What I could not reach

- Medusa, Castle, drawbridge, Valley of the Dead, Gehennom, invocation tools, vibrating square, Sanctum, Elemental Planes, Astral Plane, ascension.
- Deeper than Dlvl:4 in the main dungeon, and deeper than Mines Dlvl:4.
- Playing the imported Monk below Dlvl:1, because `>` on the downstairs warped back to the upstairs room.
- Oracle, Sokoban, quest, shops as a dedicated check (a chest and gold were seen; shops were not entered on purpose).

Sessions and transcripts live under `playtest-results/agent-6/`.
