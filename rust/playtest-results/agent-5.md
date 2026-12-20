# Agent 5 — Round 3: shop theft, Keystone Kops, Minetown

Lane: leave a shop still carrying unpaid goods so theft / alarm / Kops can fire, and enter a Minetown shop if the Mines town is reached. Played through `nethack-headless` only. No engine, CLI, or content files were edited.

Vanilla C reference: `src/shk.c` (`u_left_shop`, `rob_shop`, `call_kops`), `src/trap.c` (`fall_through`), `src/fountain.c` (watch fountain).

No crashes, panics, or hangs.

**Theft / Kops: yes.** Wizard seed 45 walked out of Asidonhopo's general store with unpaid food rations. Alarm, Kops, and Kop Sergeant all appeared; the hero died to a Keystone Kop.

**Minetown shop: no.** Mines were entered (Valkyrie seed 6). Minetown rooms, watch, town fountain, and town shopkeepers were not seen.

## 1. Lane, seeds, roles, depth

| Session | Seed | Role / race | Out folder | Commands | Turns / depth | Ending |
|---|---|---|---|---|---|---|
| skip + steal | 45 | Wizard / human | `playtest-results/agent-5/r3-mines-s45-wizard` | 32 | T:31, Doom Dlvl 2 | **theft + Kops**; died to a Keystone Kop |
| skip | 3 | Wizard / human | `r3-mines-s3-wizard` | 356 | T:344, Doom Dlvl 2 | confused teleport worked; died to a kobold zombie |
| mines | 6 | Valkyrie / dwarf | `r3-mines-s6-valk` | 1400 | T:840, **Gnomish Mines 4** | cave filler; no town shop |
| mines | 1 | Valkyrie / dwarf | `r3-mines-s1-valk` | 1400 | T:1402, Doom Dlvl 2 | fountain seen; mines stairs not taken after a wrong-branch backtrack |
| shop hunts | 3, 5, 8, 12, 13 | Healer / Tourist / Wizard | `r3-steal-s*` | 329–1400 | Doom 1–2 | no shop entered (seed 3 Healer died to a jackal; others max-commands) |
| kit scan | 1–30, 31–45 | Wizard | `scan-wizard-s*` / `scan-Wizard.json` | 8 each | Dlvl 1 | starting kits; skip tools found on seeds 3 and 45 |

Verbs actually used: movement, `>`, `<`, `,`, `q`, `r`, `z`, `Z`, `o`, `kick`, `s`, `e`, `i`, rest.

Driver and transcripts live under `playtest-results/agent-5/`.

## 2. Issues

### wrong — robbery omits “You escaped the shop without paying!”

- Seed 45 Wizard, `r3-mines-s45-wizard`. Command sequence after the skip: enter Asidonhopo's, `,` on 2 food rations, `n` onto the shop edge, `j` out.
- On the theft turn the messages were exactly:

  `You stole 120 zorkmids worth of merchandise.`  
  `Asidonhopo gets angry!`  
  `An alarm sounds!`  
  `The Keystone Kops appear!`

- Vanilla `rob_shop()` in `src/shk.c` prints `You escaped the shop without paying!` before the stole line when credit does not cover the bill, then `You stole %ld %s worth of merchandise.` Rust `leave_shop()` in `shop.rs` never emits the escaped line.

### wrong — hole trap wording (and a second “You fall through…”)

- Seed 6 Valkyrie/dwarf, `r3-mines-s6-valk`. Arrived Gnomish Mines Dlvl 3 at (63,5), T:777 (`You descend the stairs.`). Next step `k` at T:778:

  `You fall through a hole!`  
  `You fall through...`

  Hero landed on Mines Dlvl 4, HP 17→16.
- Vanilla `fall_through()` in `src/trap.c` for a hole is `There's a gaping hole under you!` The line `You fall through...` is vanilla's *digging* drop (`src/dig.c`), not the hole-trap trigger. A one-level drop also should not print the multi-level mine-shaft sentence.

### note — Minetown shop not reached on this build

- Seed 6 did enter the Mines (Doom 2 `>` at (61,17) → Mines 3). Mines 3 was left on the next turn via the hole above, and Mines 4 was an irregular cave (upstairs only on the mapped part, no fountain, no shopkeeper, no watch). The explorer then stuck at (39,13) until the command cap.
- Seed 1 Valkyrie mapped a Doom 2 fountain but, after a Doom 3 backtrack, never took the remaining Mines `>` before 1400 commands.
- Round 1 agent 4 also reached Minetown without a shopkeeper; this round never got the town level at all.

Shop price quotes, “Welcome again”, itemized billing, and usage-fee wording were not re-tested as failures; first-visit `"Hello, Agent5!  Welcome to Asidonhopo's general store!"` looked like vanilla `verbalize` + Wizard `Hello()`.

## 3. What looked correct

**Robbery and Kops (seed 45, `r3-mines-s45-wizard`)**

- Confused-teleport skip: booze `Ooph!  This tastes like liquid fire!` (Conf), read teleportation, `As you read the scroll, it disappears.` / `You materialize on a different level!` Landed Doom Dlvl 2 at full HP. Matches the round-2 levelport fix (`fixes.md`) and vanilla `level_tele()` verbose post-message.
- Shop: Asidonhopo `@`, floor quote `You see here 2 food rations (for sale, 120 zorkmids).`
- Pickup: `For you, esteemed madam; only 120 zorkmids for this food ration.` / `g - 2 food rations (unpaid, 120 zorkmids).` Singular “this food ration” for a stack is vanilla (`obj->quan = 1L` to fool `xname()` in `shk.c`).
- Edge step: `"Agent5!  Please pay before leaving."` — vanilla `u_left_shop()` when still on the shop boundary.
- After the extra step out: stole line, `Asidonhopo gets angry!` (`src/shk.c` `hot_pursuit` / `%s gets angry!`), `An alarm sounds!`, `The Keystone Kops appear!` (near-shop swarm, not “are after you”).
- Kops: `KEYSTONE_KOP` and `KOP_SERGEANT`, clubs, rubber hose, cream pie. `The Keystone Kop throws a cream pie!` / `The cream pie hits the Keystone Kop!` Friendly-fire pie is possible in vanilla when a pie is aimed at the hero.
- Death: `The Keystone Kop hits!` / `You die...` / killed by a Keystone Kop, T:31, score 45.

**Skip and greetings**

- Wizard seed 3: potion of confusion `Huh, What?  Where am I?` then the same `You materialize on a different level!` hop to Doom 2.
- Starting wands are charged (e.g. sleep `(0:6)`, teleportation `(0:8)`, digging `(0:8)`), unlike round 1.
- Valkyrie: `Velkommen Agent5, welcome to NetHack!  You are a lawful dwarven Valkyrie.`
- Stair travel: `You descend the stairs.` / `You climb up the stairs.`
- Door open failure: `The door resists!` (the round-2 wording).
- Mines branch from Doom 2 on seed 6: status `The Gnomish Mines  Dlvl:3`, then a cave Mines 4 after the hole.

**Shops that were only hunted, not stolen from**

- Healer 5/13 and Tourist 8 mapped Doom 2 rooms, fountains, vault-like `<$>` gold, and downstairs, but no shopkeeper on the explored maps (kit RNG moved shops relative to round 1 seeds 3/5/8/13).

## 4. What I could not reach

- **Minetown shop, watch, or town fountain.** Mines 3 on seed 6 was one turn; the hole dropped the hero into a Mines 4 cave. Seed 1 never entered the Mines. No watch warning (`Hey, stop using that fountain!`), no Minetown keeper, no town `#chat`.
- **Sleep-the-keeper theft.** Healer wand of sleep is charged again, but no Healer/Tourist game entered a shop this round. Kops were triggered by walking out, not by stunning the keeper.
- **Dig-down / teleport-out theft.** No unpaid pick-axe apply and no in-shop teleport after pickup (the seed 45 teleport scroll was spent on the skip).
- **Appeasing Kops** with gold after robbery (`You try to appease…`). The XL1 Wizard died on the swarm.
- **Far-from-shop Kops line** `The Keystone Kops are after you!` (that is the non-nearshop `call_kops` branch).
- Sokoban, Quest, Oracle, Castle, bones.

## Issue count

- crash: 0
- wrong: 2
- odd: 0
- note: 1

Report path: `C:\repos\NetHack-1\rust\playtest-results\agent-5.md`
