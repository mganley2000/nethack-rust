# Agent 4 — Round 3, Polymorph

Playtest of the Rust engine through `nethack-headless`. No engine, CLI, or content files were changed.

Lane success: the hero **changed form** (python, coyote, troll, stone golem) and **polymorphed items** (floor zap and `#dip`). Starting wands of polymorph were charged; round 1 `(0:0)` did not recur.

Vanilla C reference: `src/polyself.c`, `src/zap.c`, `src/potion.c`, `src/allmain.c`, `src/do_wear.c`, `src/mon.c`, `src/makemon.c` (`golemhp()`).

No crashes, panics, or hangs.

## 1. Lane, seeds, roles, and how far you got

Wizard / human unless noted. All sessions stayed on **Dlvl 1**.

| Session | Seed | Commands (approx.) | Turns / form | Ending |
|---|---|---|---|---|
| `r3-s3-scan`, kit scans | 1–80 Wizard | `i` only | T:1 | charged starting wands; poly kits listed below |
| `r3-s26`, `r3-s26b` | 26 | ~20–30 | T:4–7, human | wand poly: monster + floor item |
| `r3-s8` | 8 | ~6 | T:1 | **died** of system shock quaffing blessed potion of polymorph |
| `r3-s8-dip` | 8 | ~8 | T:2 | `#dip` polymorphed a scroll |
| `r3-s64`, `r3-s64b` | 64 | ~15–25 | python / troll | self-zap form change |
| `r3-s56`, `r3-s56b` | 56 | ~15–20 | coyote HP 1 | floor item poly + self-zap |
| `r3-s56-break`, `r3-s56-golem` | 56 | ~140 | stone golem through **T:243** | broke the wand |
| `r3-s7` | 7 | ~405 | T:402, still human | wore ring of polymorph and rested |
| `r3-s2` | 2 | ~8 | T:3 | wore ring of polymorph control |
| `r3-s40` | 40 | ~10 | T:4 | wore poly ring + protection from shape changers |

Wizard starting poly kits (human):

- **Wand of polymorph (charged):** seed 26 `(0:5)`, 56 `(0:8)`, 64 `(0:5)`. Also 56 in the 41–80 scan.
- **Potion of polymorph:** seed 8 (blessed).
- **Ring of polymorph:** 7, 17, 19, 23, 40 (blessed), 43, 63, 64 (with the wand).
- **Ring of polymorph control:** 2, 34, 36, 46, 76.
- Round 1 seeds **3, 16, 29** no longer start with a wand of polymorph (kit RNG moved after the charge fix). Seed 3 had `wand of fire (0:5)`.

Priest / Healer / Tourist / Valkyrie seeds 1–15 had no starting poly items.

## 2. Issues

### wrong — blessed potion of polymorph uses uncontrolled poly (can system-shock)

- Seed 8 Wizard, `agent-4/r3-s8`. Quaff `f` (blessed potion of polymorph) at T:1, original form, Co 15, HP 12.
- Observed: `You feel a little strange.` / `You shudder for a moment.` / `You die...` / `killed by system shock`. HP -3. No `Become what kind of monster?` prompt. Script answer `jackal` was never consumed.
- Vanilla `peffect_polymorph` (`potion.c`): `You feel a little strange.` then, if the potion is blessed **and** `u.umonnum == u.umonster`, `polyself(POLY_CONTROLLED|POLY_LOW_CTRL)`. That skips the Con/system-shock test in `polyself.c` and prompts `Become what kind of monster? [type the name]`. Uncontrolled `polyself(POLY_NOFLAGS)` is only for uncursed/cursed potions, or while already polymorphed.

### wrong — large-form armor: cloak is destroyed with the suit message

- Seed 64 Wizard, `agent-4/r3-s64` and `r3-s64b`: `You turn into a python!` / `You break out of your cloak of magic resistance!` Cloak gone from inventory; floor had the dropped quarterstaff only.
- Seed 56, `agent-4/r3-s56-break`: `You turn into a stone golem!` / same cloak line; cloak gone.
- Vanilla python is `MZ_LARGE` + slithy/nolimbs, so `breakarm()` is true (`mondata.c`). Suit uses `You break out of your armor!` and `useup`. A worn **cloak** uses `The clasp on your %s breaks open!`, `Cloak_off()`, and `dropp()` — it is dropped, not destroyed. Wizard starts with no suit, so vanilla should never print a “break out of” line for this kit.

### wrong — small-form armor: coyote keeps wearing the cloak

- Seed 56 Wizard, `agent-4/r3-s56` and `r3-s56b`. `You turn into a coyote!` / `You find you must drop your quarterstaff!` Inventory still `b - an uncursed +0 cloak of magic resistance (being worn)`.
- Vanilla coyote is `MZ_SMALL` (`monsters.h`). `sliparm()` is `msize <= MZ_SMALL`. Cloak path: `You shrink out of your %s!` and the cloak is dropped. A coyote should not keep a cloak on.

### wrong — golem poly HP is rolled, not `golemhp()`

- Seed 56, `agent-4/r3-s56-break`. Stone golem HP **70(70)**.
- Vanilla `polymon()` uses `golemhp(mntmp)` for golems (`polyself.c`). `golemhp(PM_STONE_GOLEM)` is **100** (`makemon.c`). `d(mlvl, 8)` is only for non-golem, non-dragon forms. 70 is a plausible `d(14, 8)` roll, not golem HP.

### wrong — XL1 stone golem form does not time out

- Seed 56, `agent-4/r3-s56-golem`. Became a stone golem at T:3; still a stone golem at **T:243** after ~120 rests (lichen hits, HP 70→64, some regen). Never `You return to human form!`
- Vanilla `u.mtimedone` starts `rn1(500, 500)` then, if `u.ulevel < mlvl`, `u.mtimedone *= u.ulevel / mlvl` (`polyself.c`). XL1 vs stone golem mlevel 14 → about 36–71 **game** turns. This run lasted several times that.

### wrong — ring of polymorph never fires

- Seed 7 Wizard, `agent-4/r3-s7`. Put on `d` (uncursed ring of polymorph) at T:2, left hand; rested to **T:402**. Still human, HP 12(12), no `You turn into` / `You shudder for a moment.` / newman lines in `transcript.log`.
- Vanilla `allmain.c`: every turn, `if (Polymorph && !rn2(100))` then `polyself(POLY_NOFLAGS)` (about 1%/turn; P(no event in 400 turns) ≈ 1.8% if implemented). Wearing the ring should be enough; no other poly source is required.

### wrong — putting on a ring never asks which finger

- Seeds 2, 7, 40, 64. Both hands free. `P` then the letter immediately printed `(on left hand)` and took a turn. Second ring (seed 40) went to the right hand with no prompt.
- Vanilla `do_wear.c`: with both `uleft` and `uright` empty, `Which ring-finger, Right or Left?` (`yn_function`, `l`/`r`). Auto-left is not vanilla.

### wrong — pet polymorph uses “The kitten”, not “Your kitten”

- Seed 26, `agent-4/r3-s26b`. Zap wand of polymorph north at the pet: `The kitten turns into a kobold zombie!` JSON still `tame: true`, `peaceful: true`.
- Vanilla `newcham()` (`mon.c`) builds `oldname` with `ARTICLE_YOUR` when `mtmp->mtame`, so `Your kitten turns into a kobold zombie!`

### odd — `:` look always says “(top of the pile)” and drops the article

- Seed 56, `agent-4/r3-s56`. After dropping the potion: `You see here potion of gain energy (top of the pile).` After zap down: `You see here purple-red potion (top of the pile).` Single item on the upstairs.
- Vanilla `look_here` uses `doname` (`You see here a potion of gain energy.`). “(top of the pile)” is for multi-item piles. Pickup after the zap correctly showed `f - a purple-red potion.` (engine `doname` looks fine; this is the headless `:` helper).

## 3. What looked correct

- Starting wands are charged. Wizard scan 1–80: every wand showed `(0:N)` with N in 4–15 (light/secret-door wands higher). No `(0:0)`. Zap consumed charges: seed 26 `(0:5)` → `(0:4)` → `(0:3)`.
- **Item polymorph, wand down (`>`):** seed 56 dropped `an uncursed potion of gain energy`; after `z` `c` `>` the square was a `purple-red potion` and pickup identified it only by appearance. Seed 26 dropped `a blessed potion of levitation`; after `>` it was a `bubbly potion`. Silent type change matches vanilla `poly_obj` (no line unless `do_osshock` / golem).
- **Item polymorph, `#dip`:** seed 8 dipped scroll of confuse monster into the blessed potion of polymorph → `i - a scroll labeled GHOTI.` Potion used up. Matches `potion.c` dip-poly (`prinv` the new object, `useup` the potion).
- **Monster polymorph:** `The grid bug turns into a lichen!` (seed 26). Pet stayed tame as a kobold zombie (flag correct; wording above is not).
- **Self-zap form change:** `You turn into a python!` (seed 64), `You turn into a coyote!` (seed 56), python → `You turn into a troll!` (seed 64b). Status `form` and HP/AC updated. Slow python form advanced several game turns per rest (speed 3).
- **System shock on uncontrolled self-zap:** seed 26 `z` `.` → `You shudder for a moment.`, HP 12→9, still human. Seed 64b first self-zap HP 12→2. Vanilla `You1(shudder_for_moment)` + `losehp(rnd(30), "system shock")` when `rn2(20) > Con` and poly is not controlled.
- **No-hands weapon drop:** python/coyote `You find you must drop your quarterstaff!` Staff on the floor. Rings stayed on the python (vanilla: rings stay worn without hands).
- **Breaking the wand of polymorph:** apply listed the wand; `Are you really sure you want to break your wand of polymorph?`; `Raising your wand of polymorph high above your head, you break it in two!` / `Boom!` / blast caught the kitten and the hero; hero became a stone golem. Pet-kill lines `You kill the poor kitten!` / `You hear the rumble of distant thunder...` match the round-1 fix.
- Putting on polymorph control (seed 2) and protection from shape changers with a poly ring (seed 40) equipped and printed inventory lines. Starting kit still excludes poly + poly control together (vanilla `u_init.c` `nocreate`).
- Greetings, identified starting kit names, and charged rings (no +0 on charged rings in these kits) looked like the round-1 fixes.

## 4. What I could not reach

- **`You return to human form!` / rehumanize.** Tried: coyote (1 HP) walking at a lichen (pet killed it first); stone golem through T:243 (form should already have expired in vanilla). Never saw timeout or HP-death rehumanize.
- **`You feel like a new man/woman!` (`newman()`).** Four successful form changes were all `You turn into …` (`polymon`). Unlucky but possible (`!rn2(5)` newman).
- **Polymorph trap** and **scroll of polymorph.** None in these Dlvl 1 kits or short walks.
- **Poly-control prompt** (`Become what kind of monster?`). Wore the ring (seed 2) but the starting kit never pairs it with a wand/potion of polymorph. The blessed-potion path that vanilla uses for low-control poly instead system-shocked (issue above).
- **Object-shock golem / `You feel shuddering vibrations.`** Floor zaps were single items; they changed type instead of shattering.
- **Sokoban / Quest / deeper dungeon** — out of lane; stayed on Dlvl 1 after real poly.

Report path: `C:\repos\NetHack-1\rust\playtest-results\agent-4.md`
