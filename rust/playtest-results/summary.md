# Playtest summary

Seven agents played the Rust engine through `nethack-headless`. They reported issues only; no game code was changed.

**Open this file first**, then the per-lane reports:

| Report | Lane | Deepest / notes |
|---|---|---|
| [agent-1.md](agent-1.md) | Early game and roles | Dlvl 1; several roles |
| [agent-2.md](agent-2.md) | Shops and economy | Shops on Dlvl 2, seeds 3/5/8/13 |
| [agent-3.md](agent-3.md) | Features and liquids | Fountains, sinks, graves, pools, altar |
| [agent-4.md](agent-4.md) | Mines, Sokoban, Quest | Mines and Minetown; no Sokoban/Quest |
| [agent-5.md](agent-5.md) | Magic, items, polymorph | Dlvl 1; polymorph wands had 0 charges |
| [agent-6.md](agent-6.md) | Castle, Gehennom, endgame | Doom Dlvl 4 / Mines Dlvl 4 |
| [agent-7.md](agent-7.md) | Saves, bones, importer | Save/load and import worked; no bones |

Transcripts for each lane are in `agent-1/` … `agent-7/`.

No agent saw a crash, panic, or hang. The imported Monk save **cannot descend**: standing on the Dlvl 1 downstairs and pressing `>` moves the hero back to the upstairs square on the same level.

## Highest-impact issues

These showed up in play and match the vanilla C sources.

1. **Imported downstairs warps to the upstairs room.** Imported Monk, `>` on the downstairs at 74,7: hero ends at 60,16, still Dlvl 1, no message. Confirmed in `agent-6/import-cont`. New games can take stairs.
2. **Starting wands and the Tourist camera have 0 charges.** Wizard wand of opening `(0:0)`, Healer wand of sleep `(0:0)`, Tourist camera `(0:0)`. Vanilla `mkobj.c` gives ordinary wands 4–8 charges and cameras 30–99. Starting inventory creates objects without that init.
3. **Starting kits drop extra copies of non-stacking items.** Wizard catalog asks for 2 rings; play shows 1. Priest asks for 2 random spellbooks; play shows 1. Tourist asks for 10 random foods; play shows 10 of one food.
4. **Several apply verbs are unimplemented.** Magic marker, stethoscope, and camera print `Sorry, I don't know how to use that.` The apply menu also omits wands.
5. **Spellbook reread never offers “Refresh your memory anyway?”** Known books print `You know that spell quite well already.` and stop.
6. **Stairs travel is silent.** New games change level, but vanilla’s `You descend the stairs.` / `You climb up the stairs.` never appear.
7. **Gold picked up while already carrying gold can stay as two `$` stacks.** Dropping the whole purse and picking it up again merges; agents saw two stacks after adding floor gold.

## Other wrong behavior (by topic)

**Start and roles**
- Role greetings are always `Hello`. Vanilla uses `Velkommen`, `Salutations`, `Konnichi wa`, `Aloha`.
- Female-only Valkyrie welcome still names gender.
- Starting HP is +1 when Constitution is 17 or more. Vanilla `newhp()` skips Con for the first level.
- Healer starting Pw can be too low to cast a known spell.
- Elf Wizard/Priest missing the racial instrument.
- Charged starting rings can be +0.

**Combat and messages**
- Failed door kicks print `WHAMM!!` instead of `Whammm!!` / `Thwack!!`.
- Failed door opens print `The door is stuck.` instead of `The door resists!`
- Doors shatter at Strength 15; vanilla shatters only above 18.
- Seen adjacent monsters sometimes attack as `It bites!`
- Monster misses end with a period, not `!`
- Melee kills can skip the hit line.
- Killing a pet used the wrong thunder/shriek line.
- Wounded-leg and healing-leg messages do not match 5.0.
- Tainted-corpse illness skipped the later sickness messages and always killed.

**Items and names**
- Gloves and boots omit `pair of`.
- Take-off text uses a short name instead of the full inventory name.
- Floor look can say `a potion` while inventory later shows `a pink potion`.
- Identical floor arrows did not merge.
- Holy water quaff ignored BUC and alignment (`This tastes like water.`).
- Eating while Satiated skips `Continue eating?`
- `#dip` does not accept `-` for bare hands at a fountain or sink.
- Fully rusted gear says `completely rusty` instead of `completely rusted`.

**Shops**
- Re-entering a shop never says `Welcome again`.
- `#chat` on shop merchandise asks for a direction instead of quoting the price.
- Usage-fee payment talks about damage.
- `p` pays every affordable item with no menu.
- Dropping gold on the shopkeeper’s doorway square did not create credit.

**Terrain**
- Sitting on a grave or sink uses the floor message; sitting on a fountain uses a non-vanilla line.
- Altar sit/kick skip altar wrath.
- Kicking a fountain omits `You kick the fountain.`
- Cannot engrave on stairs.
- Sink enlightenment is truncated.
- `#chat` with gnomes/dwarves uses the wrong lines.

**Importer / vision / other**
- Closed doors were remembered with no adjacent mapped terrain (agent 4).
- Unseen cells still report `lit` in `last.json`.
- Squeaky boards: `You hear a distant squeak.`

## Looked correct

- New games start, move, fight, eat, search, and open doors.
- Pets follow, swap places, and can die with a message.
- Shops quote prices, sell, take payment, give credit, charge usage fees, and block the door with unpaid goods.
- Fountains, sinks, graves, and pool entry/`m` prefix/crawl-out ran.
- Mines branch stairs and Minetown were reachable.
- Save/load restored map, inventory, pet, and turn. Two identical seed/script runs matched. The gzipped vanilla Monk save imported and could be saved and reloaded.
- Prayer, hunger, experience gain, and ordinary death/scoring ran.

## Not reached

- Sokoban, Quest, Oracle, Medusa, Castle, Gehennom, invocation, Sanctum, Planes, Astral, ascension.
- Bones: deaths were on Dlvl 1–3 or in the Mines, where vanilla also skips bones.
- Successful polymorph (starting polymorph wands had 0 charges).
- Robbery/Kops, thrones, lava, drowning, Minetown shops.

## Caveats

- Agent 1’s “starting ring omits uncursed” is likely vanilla `implicit_uncursed` for a known charged ring, not a bug.
- Agent 5’s note that starting magic items show true names matches starting-inventory identification.
- Negative HP on the death status line also happens in vanilla.
- Headless `--load` leaves `save.json` in place; the interactive client deletes it. That is a client difference, not an engine rule.

Fixes are a separate step. Start with the imported-stairs warp and starting-item charges/counts if you want the next playtest to reach deeper.
