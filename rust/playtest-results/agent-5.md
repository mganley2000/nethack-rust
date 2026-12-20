# Agent 5 — Magic, items, and polymorph

Lane: starting magic gear and found items. Quaff, read, zap, cast (`Z`), throw, apply, dip, wear rings, spellbook study, and polymorph.

Vanilla C reference: `src/potion.c`, `src/read.c`, `src/zap.c`, `src/spell.c`, `src/apply.c`, plus `src/u_init.c` for starting inventory.

No crashes, panics, or hangs.

## 1. Lane, seeds, roles, verbs, progress

| Session | Seed | Role / race | Commands | Turns / depth | Ending |
|---|---|---|---|---|---|
| `playtest-results/agent-5/s1` | 2 | Wizard / elf | 160 | T:111, Dlvl 1 | alive, HP 18 |
| `playtest-results/agent-5/s2` | 3 | Priest / elf | 160 | T:15, Dlvl 1 | alive, HP 1 |
| `playtest-results/agent-5/s3` | 4 | Healer / human | 160 | T:104, Dlvl 1 | alive, HP 13 |
| `playtest-results/agent-5/s4` | 3 | Wizard / elf | 160 | T:55, Dlvl 1 | alive; started with wand of polymorph |
| `playtest-results/agent-5/s5` | 5 | Priest / human | 40 | T:18, Dlvl 1 | holy-water check |
| `playtest-results/agent-5/s8` | 4 | Healer / human | 163 | T:105, Dlvl 1 | quaffed found pink potion |

Verbs actually used: `i`, `q`, `r`, `z`, `Z`, `t`, `a`, `P`, `R`, `W`, `T`, `#dip`, `d`, `,`, `o`, `s`, movement, `>` / `<`.

Starting inventories observed (true names shown for every magic item):

- Wizard seed 2: blessed +1 quarterstaff, cloak of magic resistance, wand of opening (0:0), +0 ring of adornment, 3 potions of gain level, 3 scrolls of remove curse, spellbook of force bolt, spellbook of haste self, magic marker (0:19). One ring only.
- Wizard seed 3: wand of polymorph (0:0), ring of protection from shape changers, potions of booze, scrolls of light, spellbook of identify.
- Priest seed 3 (chaotic elf): holy water, garlic, wolfsbane, one spellbook of stone to flesh.
- Priest seed 5 (lawful human): holy water, one spellbook of cure blindness.
- Healer seed 4: scalpel, +1 leather gloves, stethoscope, healing, extra healing, wand of sleep (0:0), three blessed spellbooks, apples, 1459 gold, Pw 3 then 4.

Polymorph: found starting wands of polymorph on wizard seeds 3, 16, and 29, and rings of polymorph control on seeds 9 and 36. Every wand, including polymorph, showed `(0:0)`. Zapping polymorph at the floor and at self printed `Nothing happens.` No potion or scroll of polymorph turned up. Hero form never changed.

## 2. Issues

### wrong — starting wands have 0 charges
- Seed 2 Wizard, seed 3 Wizard, seed 4 Healer; also every wand in the seed 1–40 starting-inventory scan.
- `s1`, `s3`, `s4`. Inventory: `a wand of opening (0:0)`, `a wand of sleep (0:0)`, `a wand of polymorph (0:0)`.
- Zap: `Nothing happens.`
- Expected: `mkobj.c` gives non-NODIR wands `rn1(5, 4)` charges (4–8). Identified inventory should show `(0:N)` with N ≥ 4. A charged wand of polymorph should be able to polymorph a floor item or the hero.

### wrong — Wizard starts with one ring
- Seeds 2 and 3, Wizard. `s1`, `s4`.
- Inventory listed a single ring.
- Expected: `Wizard[]` in `u_init.c` grants `RING_CLASS` quantity 2.

### wrong — Priest starts with one spellbook
- Seed 3 elf Priest (`s2`), seed 5 human Priest (`s5`), seed 2 human Priest start dump.
- Only one random spellbook appeared.
- Expected: `Priest[]` grants `SPBOOK_CLASS` quantity 2.

### wrong — elf Wizard and elf Priest missing instrument
- Seed 2 Wizard elf, seed 3 Priest elf.
- No flute, horn, harp, bell, bugle, or drum.
- Expected: `u_init_race` gives clerics and wizards who are elves a non-magic instrument.

### wrong — charged starting ring can be +0
- Seed 2 Wizard: `a +0 ring of adornment`.
- Expected: charged starting rings with spe ≤ 0 are reset to `rne(3)` (`u_init.c`). Adornment is charged (`objects.h` RING spec=1).

### wrong — spellbook reread skips the refresh prompt
- Seeds 2 and 3 Wizard, seed 4 Healer, seed 3 Priest. `s1`, `s3`, `s4`.
- Reading a known book printed `You know that spell quite well already.` and returned to idle with no y/n prompt. A second read did the same. No `You begin to memorize the runes.`
- Expected: `You know "force bolt" quite well already.` then `Refresh your memory anyway?` (`spell.c`). Yes should start study; a book can be studied more than once until it fades.

### wrong — magic marker cannot be applied
- Seed 2 Wizard, `s1`. Apply `i` (magic marker): `Sorry, I don't know how to use that.`
- Expected: `dowrite()` (`apply.c` / `write.c`), prompt for a scroll or spellbook to write on.

### wrong — stethoscope cannot be applied
- Seed 4 Healer, `s3` and `s6`. Apply stethoscope: `Sorry, I don't know how to use that.`
- Expected: `use_stethoscope()`, direction prompt, then a status report (`apply.c`).

### wrong — apply menu omits wands
- Seed 3 Wizard, `s4`. Apply prompt listed only spellbooks and the magic marker. The wand of polymorph was absent.
- Expected: `apply_ok` suggests all wands so they can be broken (`apply.c`).

### wrong — holy water quaff ignores BUC and alignment
- Seed 3 chaotic elf Priest, `s2`: `This tastes like water.` HP unchanged.
- Seed 5 lawful human Priest, `s5`: same message, HP 14/14.
- Expected: chaotic + blessed holy water `This burns like acid!` and 2d6 damage; lawful + blessed `You feel full of awe.` (`potion.c` `peffect_water`). Uncursed water is the only case that `tastes like water`.

### wrong — Healer starts with too little Pw to cast
- Seed 4 Healer, `s3`/`s8`. Start Pw 3(3); later 4(4). Cast healing: `You don't have enough energy to cast that spell.`
- Expected: `u_init_skills_discoveries` raises starting Pw to at least `SPELL_LEV_PW(1)` (5) when the hero knows a spell.

### wrong — pet-kill messages
- Seed 2 Wizard, `s1`. Force bolt at the starting kitten: `The spell hits your kitten!` / `You kill your kitten!` / `You hear the shrieks of anguish!`
- Expected: hit/kill wording closer to `the kitten`; killing a pet prints `You hear the rumble of distant thunder...` (`mon.c`).

### wrong — gold does not merge
- Seed 4 Healer, `s3`/`s8`. After picking up 5 gold, inventory showed both `1459 gold pieces` and `5 gold pieces` (two `$` slots). Status gold was 1464.
- Expected: coin stacks merge into one inventory slot.

### wrong — floor look hides potion appearance
- Seed 4 Healer, `s3`. Standing on loot: `You see here a potion.` After pickup: `k - a pink potion.`
- Expected: `look_here` uses `doname`, so the floor message should already say `a pink potion` (`invent.c`).

### odd — spell already-known message wording
- Same reread sessions as above. Message was `You know that spell quite well already.`
- Expected: `You know "force bolt" quite well already.` with the spell name in quotes.

### odd — gloves naming
- Seed 4 Healer. Inventory `an uncursed +1 leather gloves`; takeoff `You were wearing a leather gloves.`; wear `You are now wearing a leather gloves.`
- Expected: `pair of leather gloves` (`objnam.c` prefixes gloves/boots with `pair of`).

### note — starting magic items all show true names
- Every start dump. Potions, scrolls, wands, rings, and extra spellbooks appeared identified (`potions of gain level`, `scrolls of remove curse`, `wand of opening`, `spellbook of haste self`).
- Floor loot could still be unidentified (`a pink potion`).
- Guidebook: starting scrolls and spellbooks are known from teachers. `ini_inv_use_obj` discovers a type when the object has a description and `obj->known`. I could not run a vanilla binary here to confirm starting potion names on this tree.

### note — games stayed on Dlvl 1
- All sessions ended on dungeon level 1. Down stairs were not used. Exploration scripts under `playtest-results/agent-5/` are the command sources.

## 3. What looked correct

- Quaff gain level: `You feel more experienced.` / `Welcome to experience level 2.` (`s1`)
- Quaff healing: `You feel better.` (`s3`)
- Quaff booze: `Ooph!  This tastes like liquid fire!` and Conf on status (`s4`)
- Quaff unidentified pink potion: `This tastes like fruit juice.` (`s8`)
- Read remove curse: `As you read the scroll, it disappears.` / `You feel like someone is helping you.` (`s1`)
- Read scroll of light: `As you read the scroll, it disappears.` / `A lit field surrounds you!` (`s4`)
- Empty-wand zap message `Nothing happens.` matches vanilla `zappable` failure text, even though the wands should not have been empty
- Force bolt cast spent 5 Pw and could hit (`s1`)
- Cast with insufficient Pw: `You don't have enough energy to cast that spell.`
- Put on ring used inventory feedback with `(on left hand)` (`s1`, `s4`)
- Take off / wear cloak and robe printed wearing messages (`s1`, `s2`)
- Dip staff into a potion: `Interesting...` (`s1`)
- Throw potion: `Crash!` (`s1`, `s3`); holy water thrown at a jackal shattered (`s2`)
- Drop and pickup worked, including the thrown wand of opening (`s1`, `s4`)
- Apply spellbook: `You flip through the pages of the spellbook of force bolt.` / `The magical ink in this spellbook is fresh.` (`s4`)
- Quarterstaff listed as `(weapon in hands)` (bimanual)
- Dlvl 1 upstairs prompt: `Beware, there will be no return!  Still climb?` (`s1` early run)
- Healer starting gold 1459 is inside vanilla `rn1(1000, 1001)`
- Priests know holy water by name at start
- Wizards start knowing force bolt and the extra starting spell (identify / haste self / etc.)

## 4. What I could not reach

- A successful polymorph of an item or the hero. Wands of polymorph were present but had 0 charges; zap down, zap self, and pickup afterward left items and form unchanged.
- Potion of polymorph, spell of polymorph, or polymorph trap.
- Wand breaking (`a` on a wand): apply menu never offered the wand.
- Magic-marker writing.
- Stethoscope examination.
- First-time study of a newly found spellbook (`You begin to memorize the runes.`). Starting extra books were already known, and reread never offered refresh.
- Amulets.
- Going down stairs / later dungeon levels, shops, or fountains as polymorph sources.
- Cursed holy water / unholy water.
- Spellbook fade after four studies.

Report path: `C:\repos\NetHack-1\rust\playtest-results\agent-5.md`
