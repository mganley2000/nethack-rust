# Agent 2 — Shops and economy

## 1. Lane, seeds, roles, depth

Lane: shops and economy. Played through `nethack-headless` only. No engine, CLI, or content files were edited.

Seeds searched: **1, 2, 3, 5, 8, 13, 21**. Roles: Healer (main search and shopping; starts with gold), Tourist (shop greeting and purchase), Rogue (shop hunt; starved or died before a shop). `--no-pet` on search and shop runs. `--max-commands` 200–1200 depending on the run.

Shops were found and entered in **four** games:

| Seed | Role | Shop | Depth | Turns / ending |
|---|---|---|---|---|
| 3 | Healer | Nieb's hardware store | Dlvl 2 | Entered T:527; many follow-up shop sessions |
| 5 | Healer | Sipaliwini's general store | Dlvl 2 | Entered after the 1000-command search; bought a spellbook |
| 13 | Healer | Zarnesti's rare books | Dlvl 2 | Entered T:415; bought a spellbook |
| 8 | Tourist | Massis's jewelers | Dlvl 2 | Entered T:527; bought a ring |

Other searches:

- Seed 1 Healer: Dlvl 1–3, no shop seen. Died to a vault guard on one Dlvl 3 probe (T:1088). Later 1000-command search stopped on Dlvl 2 T:989.
- Seed 2 Healer: Dlvl 2 T:979, no shop seen on the explored map.
- Seed 8 Healer: Dlvl 2, 1200 commands, no shopkeeper; later fainted from hunger.
- Seed 21 Healer: Dlvl 2 T:794, no shopkeeper on the explored map.
- Tourist seed 3: Dlvl 2 mapped, no shop (Tourist RNG differs from Healer).
- Tourist seed 5: shop flag, died to a coyote before entering.
- Rogue seeds 3, 5, 13: no shop entered (death or starvation).

Transcripts live under `playtest-results/agent-2/`.

## 2. Issues

### wrong — Tourist shop greeting uses Hello, not Aloha

- Seed 8, Tourist, `playtest-results/agent-2/search-s8-tourist/` and `shop-s8-tourist/`
- Entering Massis's jewelers printed: `Hello, Agent2!  Welcome to Massis's jewelers!`
- Vanilla `Hello()` in `src/role.c` returns `Aloha` for Tourist, so the greeting should be `Aloha, Agent2!  Welcome to Massis's jewelers!`

### wrong — Re-entering a shop never says "Welcome again"

- Seed 3, Healer, `playtest-results/agent-2/shop-s3-reenter2/`
- Left Nieb's hardware store and walked back in. Message: `Hello, Agent2!  Welcome to Nieb's hardware store!`
- Vanilla `u_entered_shop()` uses `eshkp->visitct++` and prints `Welcome again` on later visits.

### wrong — Gold does not merge into one inventory stack

- Seed 3 Healer, seed 8 Tourist, seed 13 Healer
- After picking up floor gold, inventory showed two `$` stacks, e.g. `1039 gold pieces` and `128 gold pieces` (status `$` was the sum). Same on Tourist: `138` + `69`.
- Vanilla `mergable()` in `src/invent.c`: coins of the same kind always merge.

### wrong — `#chat` on shop merchandise does not quote prices

- Seed 3, Healer, `playtest-results/agent-2/shop-s3-quotes/`
- Stood on a whistle `(for sale, 7 zorkmids)` and used `#chat`. The client asked `In what direction?`
- Vanilla `src/sounds.c` `#chat`: if the hero stands on a shop object, `price_quote()` runs and does not ask for a direction.

### odd — Usage-fee payment message mentions damage

- Seed 3, Healer, `playtest-results/agent-2/shop-s3-lamp/`
- Lit an unpaid lamp: `"Usage fee, 10 zorkmids."` Then `p`: `You pay Nieb 10 zorkmids for the damage and the goods you used up.`
- Vanilla `dopay()` says the hero owes N zorkmids `for the use of merchandise`, then `You pay that debt.` No damage was done in this test.

### odd — `p` pays every affordable unpaid item with no menu

- Seeds 3, 5, 8, 13 shop sessions
- `p` immediately bought the unpaid item(s) and printed `Thank you for shopping in …`
- Vanilla `dopay()` can show `Pay for which items?` so the hero can pay a subset.

### odd — Credit chat wording differs

- Seed 3, Healer, `playtest-results/agent-2/shop-s3-credit2/`
- After dropping gold: `You have established 1039 zorkmids credit.` Chat: `Nieb reminds you that you have 1039 zorkmids of credit available.`
- Vanilla chat: `%s encourages you to use your %ld %s of credit.`

### odd — Dropping gold on the shopkeeper's post does not create credit

- Seed 3, Healer, `playtest-results/agent-2/shop-s3-credit/`
- Standing on the entrance square (keeper's post) and dropping gold: `You drop 1039 gold pieces.` No credit message. The same drop one square inside the shop did establish credit.
- Vanilla treats shop-interior gold drops as payment/credit, including next to the keeper.

### note — Door-damage refusal matches vanilla, but the first kick tests died because payment was declined

- Seed 3, `shop-s3-door2/` and `shop-s3-doorpay/`
- Breaking the shop door asked `"Minx!  You did 400 zorkmids worth of damage!"  Pay?` Declining produced `"Oh, yes!  You'll pay!"` and the keeper killed the Healer. Paying produced `Mollified, Nieb accepts your restitution.` Gold 1167 → 767. Door became broken. Matches vanilla `pay_for_damage()`.

## 3. What looked correct

Exercised in shops on seeds 3, 5, 8, and 13:

- **Entering:** lit shop rooms packed with stock; keeper `@`; first-visit welcome for Healer (`Hello, Agent2!  Welcome to Nieb's hardware store!`, Sipaliwini's general store, Zarnesti's rare books, Massis's jewelers).
- **Price quotes on the floor:** e.g. `You see here a whistle (for sale, 7 zorkmids).` Healer Cha 16 making a 10-zorkmid whistle cost 7 matches vanilla Charisma adjustment. Other quotes: looking glass 9, drum 18, expensive camera 150, lamp 37, key 9, spellbooks 199 and 450, Tourist ring 133.
- **Pickup:** `For you, esteemed madam; only 7 zorkmids for this whistle.` / `esteemed sir` for the male Healer. Inventory marked `(unpaid, N zorkmids)`.
- **Pay:** `You bought a whistle for 7 gold pieces.` / `Thank you for shopping in Nieb's hardware store!` Same pattern for the spellbooks and the Tourist ring. After paying, walking out of the shop was allowed (`shop-s3-payleave/`).
- **Selling:** drop apples, `Nieb offers 17 gold pieces for your apple.  Sell it?` Accepting: `You sold 5 uncursed apples for 17 gold pieces.`
- **Credit:** drop gold inside the shop, `You have established 1039 zorkmids credit.` Buy a looking glass: `The price is deducted from your credit.`
- **Usage fee:** apply unpaid lamp, `"Usage fee, 10 zorkmids."` then pay the debit and the lamp.
- **Chat to the keeper:** `Nieb talks about the problem of shoplifters.` / `Massis talks about the problem of shoplifters.` / `Zarnesti talks about the problem of shoplifters.`
- **Unpaid goods and blocking:** after pickup, Nieb moved onto the doorway square; stepping that way asked `Really attack Nieb?` Keeper stayed on the choke point across several waits.
- **Drop unpaid goods:** `You drop a pink spellbook.` in Zarnesti's shop; no robbery message.
- **Close and kick shop door:** `The door closes.` Failed kicks `WHAMM!!` Successful kick `As you kick the door, it crashes open!` Damage bill 400 zorkmids. Shop doors did not shatter.
- **Kick shop wall:** `Ouch!  That hurts!` HP loss; vanilla walls also hurt and do not break from kicking.
- **Pay with nothing owed:** `You do not owe Nieb anything.`
- **Pay outside the shop, not adjacent:** `There appears to be no shopkeeper here to receive your payment.`

## 4. What I could not reach

- **Robbery and Keystone Kops.** Unpaid pickup made the keeper block the only door. The Healer's wand of sleep was empty (`Nothing happens.`). Throwing the unpaid whistle hit the keeper, angered Nieb, and the Healer died (`shop-s3-throw/`). I did not get out of a shop still carrying unpaid goods, so I never saw `You stole …`, `An alarm sounds!`, or Kops.
- **`Please pay before leaving.`** After pickup the keeper was already on the doorway, so the step onto the shop boundary did not happen.
- **Pick-axe / mattock refusal** at the door (no digging tool in these kits).
- **Credit when the keeper cannot pay** for a sale (keepers started with plenty of gold).
- **Minetown shops** and shops below Dlvl 2.
- **Rogue theft** (no Rogue reached a shop).
- **Knight / Samurai / Valkyrie** `Hello()` variants (`Salutations`, `Irasshaimase`, `Velkommen`).
- **Deserted shop**, angry return greeting, and pacifying an angry keeper with 1000 gold after a non-damage offense.
- Seeds **1, 2, and 21** did not show a shop on the explored Dlvl 2 maps; a shop behind remaining secret doors is still possible.

## Issue count

- crash: 0
- wrong: 4
- odd: 4
- note: 1
