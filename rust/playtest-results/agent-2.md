# Agent 2 — Oracle (round 3)

## 1. Lane, seeds, roles, depth

Lane: Oracle. Played Wizard through `nethack-headless` only. No engine, CLI, or content files were edited. Vanilla C under `src/` is the behavior reference.

| Session | Seed / source | Role | Commands | Deepest | Ending |
|---|---|---|---|---|---|
| `r3-s21-smoke` | seed 21 | Wizard human | 80 | Doom Dlvl 3, T:77 | alive (skip smoke) |
| `r3-s21` | seed 21 | Wizard human | 964 | Doom Dlvl 5, T:1132 | starved in an isolated pocket |
| `r3-s21b` | seed 21 | Wizard human | 965 | Doom Dlvl 7, T:1138 | **Oracle hall**; starved after #chat |
| `r3-s21-save` | seed 21 replay | Wizard human | 876 | Doom Dlvl 7, T:856 | saved on the east Delphic fountain |
| `r3-s21-consult` / `consult2` / `consult3` | `--load` that save | Wizard human | 9–1800 | Doom Dlvl 7 | newt death / look / spell-prompt stall |
| `r3-s21-gold` | `--load` + script | Wizard human | 80 | Doom Dlvl 7, T:875 | mapped the full hall; still $:0 |

Skip used: seed 21 kit is wand of digging `(0:8)` and 3 potions of healing. Four downward zaps (heal/rest between falls) went Doom 1→5; two more from a searched pocket landed **in the Oracle hall on Dlvl 7** (hero 41,11, Oracle 40,11).

**Oracle reached.** Unique peaceful Oracle, 11×9 hall, inner Delphi (4 fountains), all 8 historic centaur statues, `#chat`, `#sit` on a fountain, quaff from a Delphic fountain.

Transcripts: `playtest-results/agent-2/r3-s21b/`, `r3-s21-save/`, `r3-s21-gold/`, `r3-s21-consult2/`. Driver: `playtest-results/agent-2/play_oracle.py`.

No crash, panic, or hang. Headless always exited cleanly.

## 2. Issues

Do not re-list round-1 items from `fixes.md` unless they still happen. Stair travel was not used on the skip (holes). Fall damage **does** apply now (round-2 fix holds). Pair-of names, door messages, and starting-kit charges were not re-tested as bugs.

### wrong — Oracle #chat with empty purse says "You have no money."

- Seed/role: Wizard seed 21 (`r3-s21b`, `r3-s21-consult2`, `r3-s21-gold`)
- Where: stand adjacent to the Oracle at 40,11 and `#chat` toward her (`h` from 41,11; `b` from 41,10). Message: `You have no money.`
- Expected (vanilla `src/rumors.c` `doconsult()`): `You have no gold.` Same early-out when `money_cnt(invent)==0`; only the noun is wrong. The prompt `Talk to whom? (in what direction)` matches vanilla `dochat()` in `src/sounds.c`.

### wrong — #chat at an empty square prints "I see nobody there."

- Seed/role: Wizard seed 21, `r3-s21-gold`
- Where: after leaving the hall, `#chat` `h`/`l`/`k`/`j` with no monster in that direction. Each prints `I see nobody there.`
- Expected (vanilla `src/sounds.c` `dochat()`): empty floor is silent (`return ECMD_OK` with no pline). A wall prints `It's like talking to a wall.` A statue prints `The statue seems not to notice you.` `I see nobody there.` is vanilla steed text (`src/steed.c`), not #chat.

### note — paid consultation (rumor / enlightenment) needs gold the starting Wizard does not have

- Seed 21 Wizard kit starts `$`:0. Minor consult is 50 zorkmids, major is `500+50*XL` (`src/rumors.c`). Floor gold was not in the hall or the first west corridor, so `"Wilt thou settle for a minor consultation?"` never appeared. Not a rules bug by itself; it blocked the rumor/enlightenment half of the lane.

## 3. What looked correct

Exercised on seed 21 Wizard, Doom Dlvl 7 (Oracle special):

- **Skip / falling:** `You dig a hole through the floor.` / `You fall through...` then the next Doom level. First two falls: HP 12→9 then 12→9 (3 HP, in 1d6). Round-2 “no fall damage” did not recur. Digging from 12 HP without rest would still be lethal over many levels; resting/healing between zaps survived.
- **Oracle monster:** `ORACLE` / `Oracle` / `@` bright blue, `peaceful: true`, standing on the Delphi center 40,11 with fountains at N/E/S/W.
- **Hall layout** matches `dat/oracle.lua`: inner 3×3 Delphi, four fountains, outer ~11×9 lit room, eight statues (plains and forest centaurs) at the four corners and the four mid-sides. `r3-s21-gold/last.json` saw all eight. Doors on the Delphi walls are `NoDoor`.
- **#chat Oracle:** direction prompt, then the empty-purse line above. She stayed peaceful and did not leave her square.
- **#sit on a Delphic fountain:** `Having fun sitting on the fountain?` — vanilla `src/sit.c` falls through to `Having fun sitting on the %s?` with `surface()` = fountain (no special fountain sit).
- **Quaff fountain:** `Drink from the fountain?` then `The cool draught refreshes you.` — vanilla `src/fountain.c` (hunger refresh). Weak→Hungry on that quaff in `r3-s21b`.
- **Statues:** walking onto them prints `You see here a statue of a forest centaur.` / `plains centaur.` They are objects, not monsters; the hero can stand on the square.
- **Force bolt:** `Choose which spell to cast` lists `a / 0 - force bolt`; `The spell hits the giant rat!` / `You kill the giant rat!`
- **Healing potions:** stacked `3 uncursed potions of healing`; `q` `f` → `You feel better.` 4→12 HP. (`q` while standing on a fountain asks to drink the fountain first, as vanilla `dodrink()` does.)
- **Greeting:** `Hello Agent2, welcome to NetHack!  You are a … human Wizard.` (Wizard `Hello()`; sex named because Wizard allows both.) Starting wand of digging is charged `(0:8)`.

## 4. What I could not reach

- **Paid Oracle consultation** (minor rumor / major enlightenment). Purse stayed 0. Vanilla would have asked `"Wilt thou settle for a minor consultation?" (50 zorkmids)` then `True to her word, the Oracle says:` / major `The Oracle meditates for a moment and then intones:`.
- **Sokoban up-stairs** and the **Quest magic portal** (chained near Oracle; other agents own those). The extra rooms west/south of the hall were only partly mapped; no `<` stairs or portal trap seen.
- **Throne** (none on `oracle.lua`).
- **Fountain-watch extras** (nymph / water demon / gem): the one Delphic quaff was the hunger-refresh line only.
- Confused-read **levelport** this seed (no teleport scroll). Seed 71/77 kits have confusion+teleport; digging was enough to hit the Oracle range.

## Issue count

- crash: 0
- wrong: 2
- odd: 0
- note: 1
