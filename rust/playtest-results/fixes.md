# Fixes from the playtest rounds

Every issue in [summary.md](summary.md) and the seven `agent-N.md` reports was checked against the vanilla C source before changing anything. This page says what was fixed, what turned out to be vanilla behavior, and what is left.

The workspace is green at 392 tests (376 in the engine); `tests/playtest_fixes.rs` holds the regression tests.

## Fixed

| Area | What changed | Commit |
|---|---|---|
| Importer | Downstairs on an imported save led back to Dlvl 1: vanilla saves same-dungeon stairway targets relative to the level. One-sided branches import as no-down, so Dlvl 1's upstairs leaves the dungeon. | `391bd1eee` |
| Starting kits | Wands, cameras, and markers are charged; random kit items are made one at a time with vanilla's exclusion rules (two different rings, two Priest books, ten varied Tourist foods); charged rings are never +0; Barbarian alternate kit, Monk book, role extras (lamp, blindfold, marker, ...), elven caster instrument, orc food; a known spell guarantees 5 Pw; no Constitution bonus to starting HP. | `c04cf37ab` |
| Greetings | `Hello()` by role on the welcome line and in shops ("Velkommen", "Aloha", ...); sex only named when the role allows both; "Welcome again" on later shop visits. | `c04cf37ab` |
| Apply | Stethoscope, expensive camera, magic marker writing, and breaking wands. | `7fc2c8925` |
| Spellbooks | "You know "force bolt" quite well already." then "Refresh your memory anyway?"; Wizard difficulty warning; vanilla failure roll and study time. | `7fc2c8925` |
| Names | Pets are "the kitten" in most messages and "your kitten" where vanilla says so; "Pardon me, kitten."; gloves and boots are a "pair of". | `7fc2c8925`, `2abbc1ec8` |
| Messages | Stair travel lines; "The door resists!"; "Whammm!!"/"Thwack!!"; doors shatter only at St 19+; kicked objects follow 5.0; wounded legs name the leg; "misses!"/"just misses!"; seen attackers are named (vision is recomputed when the hero moves); bash/lash/smite; "the poor kitten" and distant thunder; full names when taking armor off; floor items show their appearance; "Things that are here:"; "completely rusted"; squeaky boards play a note. | `2abbc1ec8` |
| Stacking | Coins always merge; dropped, thrown, and trap-fired objects stack on the floor. | `2abbc1ec8` |
| Shops | `#chat` on goods quotes the price; usage fees "for the use of merchandise"; vanilla shopkeeper chatter. | `ad99a2dfc` |
| Terrain | `#sit` on graves, sinks, fountains, altars (with altar wrath), ice, lava; kicking altars, fountains, thrones; engraving on stairs and refusing on fountains before asking for a stylus; enlightenment's Status and Attributes sections. | `dbba0e125` |
| Misc | Holy and unholy water by alignment; "Continue eating?"; food poisoning vs illness with vanilla's countdown and Constitution recovery; peaceful humanoid chat (dwarves talk about mining, gnomes quote the sunlit lands); the view hides lighting of unseen squares. | `b7da71334` |
| Headless player | `:` look, `-` for fingers, fresh transcripts per run, used bones removed. | `54a511f49` |
| Shops | `p` with several unpaid items asks "Itemized billing?"; yes asks per item, no pays the rest. | |
| Dip | Slippery hands at a fountain, sink, or pool can be chosen with `-` and washed. | |
| Traps | A squeaky board's pitch is rolled when the trap is made, preferring an unused note. | |
| Enlightenment | The Miscellaneous section reports total elapsed playing time. | |
| Weapons | Alternate-weapon slot (`uswapwep`): starting kits ready a secondary, `x` / `#swap` exchanges it with the primary, wielding the alternate swaps, inventory shows “alternate weapon; not wielded”. | |
| Falling | Trap doors, holes, and digging through the floor use `Arrival::Falling`: `d(max(dist, 1), 6)` HP (`Maybe_Half_Phys`), killer “falling down a mine shaft”, matching `do_fall_dmg` / `goto_level(..., falling=TRUE)`. | |
| Levelport | Uncontrolled `level_tele()` prints `You materialize on a different level!` after the hop (vanilla `schedule_goto` post_msg when verbose). | |
| Polymorph | Blessed potion uses `POLY_CONTROLLED\|POLY_LOW_CTRL` (prompt, no system shock); `breakarm`/`sliparm` drop the cloak instead of destroying it; `golemhp()` and `mtimedone *= ulevel/mlvl`; worn ring of polymorph fires `!rn2(100)` per turn; `Which ring-finger, Right or Left?`; pet zap uses `y_monnam` ("Your kitten"). | |
| Chat | Oracle empty purse is "You have no gold."; `#chat` at an empty square is silent; walls print "It's like talking to a wall." | |
| Shops | Robbery prints "You escaped the shop without paying!" before the stole line. | |
| Traps | Hole is "There's a gaping hole under you!"; trap doors keep "A trap door opens up under you!" (no extra "You fall through a hole!"). | |
| Wands | Wand/spell of opening or locking on a chest/box uses `boxlock()` ("Klick!" / "Klunk!"). | |
| Bones | `no_bones_level()` matches vanilla 5.0: untagged specials (Castle) skip; tagged specials (Oracle `O`, Mine Town `T`, Valley `V`) are eligible unless the level is a multiway branch with `dlevel > 1`, the dungeon bottom, or the invocation. | |
| Levelport | Teleport control (and not stunned) asks `To what level do you want to teleport?`. Names (`oracle`, `castle`, `valley`, `delphi`) and numbers work; a number past the bottom of Doom from Doom uses `find_hell()` (Valley). Confused control can still `Oops...` into a random hop. | |
| Teleport | Same-level `scrolltele()` / `tele()`: teleport control or a blessed scroll, and not stunned, asks `Where do you want to be teleported?` then a square. After the hop, `You materialize in a different location!` (or `the same`). Uncursed unconfused still stays on this level; cursed/confused still `level_tele()`. | |
| Polymorph | `breakarm()` uses `bigmonst` (`msize >= MZ_LARGE`), so stone golem and ogre clasp-drop the cloak like python and hill giant. `sliparm` is unchanged. | |
| Shops | Walk-out robbery is silent after the stole line (`rob_shop` → `hot_pursuit`); `%s gets angry!` is `make_angry_shk`. `p` when the keeper is visible but not adjacent: `%s is not near enough to receive your payment.` | |
| Wands | Hostile wand of polymorph is silent when `newcham` picks the same species (`The grid bug turns into a grid bug!` no longer prints). | |
| Priests | `pri_move` mills around the altar and stays in the temple. `findpriest` requires the priest in the room; an untended shrine uses the eerie/watched/shiver lines. Unseen priests intone as `A nearby voice`. `#chat` outside the temple (or while hostile) angers them. Donations use `bribe()`: `How much will you offer (suggested: N or M)?`, and refusing prints `You refuse.` / `Thou shalt regret thine action!`. | |
| Prayer | Only a successful prayer (`p_type == 3`, not in Gehennom) grants invulnerability. Hits then print `%s starts to attack you, but pulls back.` A too-soon or failed prayer takes damage. | |
| Shops | `p` with no gold or credit prints `You have no gold or credit.` Insufficient funds uses vanilla gold wording and stops. The thank-you line is quoted and only after a payment. Using up unpaid goods: `You owe <shk> N zorkmids for it!`. `#chat` price quotes use `doname()`, without `(for sale, ...)`. | |
| Messages | Food-poisoning death is `poisoned by a rotted <monster> corpse`. Fruit juice / see invisible taste as `slime mold juice` (or the hallucination beverage line). Object detection: `You detect the presence of objects.` Blank paper: `unlabeled scroll`. | |
| Headless player | `--json` look (`:`) emits a JSON snapshot whose messages are the look lines, so a JSON driver does not stall. | |
| Prayer | Too-soon anger uses `ualign.record < 0` for “hast strayed from the path”; otherwise “art arrogant”. God-anger curse cases print `Thou hast angered me.`, a black glow, and `rndcurse()` (`You feel a malignant aura surround you.`). Case 6 punishes with a ball and chain when the hero is not already punished. | |
| Shops | A non-itemized bill that cannot pay a later item stops (`PAY_CANT`) and does not thank the customer. | |
| Levelport | The deferred `You materialize on a different level!` line is printed before shop-leave robbery messages. | |
| Traps | `>` on a seen hole or trap door plunges (`dotrap(..., TOOKPLUNGE)`). | |
| Doors | Opening a door updates remembered terrain even while blind (`feel_newsym()`). | |
| Food | Rotten-food effects follow vanilla `rottenfood()`: confusion `!rn2(4)`, else blindness `!rn2(4) && !Blind` for `d(2,10)`, else fainting `!rn2(3)`. | |
| Traps | A deliberate `>` plunge drops without the step-in `There's a gaping hole under you!` / `A trap door opens up under you!` line (`TOOKPLUNGE`). Hole and trap-door landings are rolled when the trap is made (`hole_destination()`) and reused. | |
| Food | Starvation death prints `You die from starvation.` | |
| Wear | `W` offers a carried blindfold, towel, or lenses, as well as armor. | |
| Doors | Closing a door updates remembered terrain even while blind (`feel_newsym()`). | |

## Not bugs (vanilla does the same)

- A killing blow prints only "You kill the lichen!" — vanilla skips "You hit" when the monster dies.
- Dropping gold on the shopkeeper's doorway post makes no credit — that square is not a costly spot in vanilla.
- A known +0 starting ring omits "uncursed" — vanilla's `implicit_uncursed`.
- Starting magic items show their real names — the starting kit is identified.
- Negative HP on the death status line — vanilla shows it too.
- A lit doorway seen down a corridor with nothing mapped around it — vanilla's line-of-sight allows this.
- `#dip` offers bare hands only when they are slippery (to wash them), not always.
- Starvation kills at full HP — vanilla `eat.c` calls `done(STARVING)` once nutrition is below `-(100+10*Con)` with no `losehp`.
- Starting kits never spawn a cursed teleport scroll — `ini_inv` uncurses; vanilla does the same.

## Still open

- Lanes still not reached in play: Sokoban, Quest portal/home, Medusa, Castle/drawbridge, Gehennom/endgame.
- Round 6 opened the confused named levelport (`castle` / `valley`) after buying or identifying confusion; vanilla `Oops...` hopped away, and the starting teleport scroll was spent.
- Round 7 still did not enter Sokoban, the Quest portal, Castle, Valley, or Medusa. Walking reached Doom 8 after Oracle; the named-hop lanes never assembled confusion plus a spare teleport scroll.
- Round 4 odd, not in this pass: a potion diluted twice to water can inventory as `an uncursed potion` (appearance lost).
- Starting kits never include a cursed teleport scroll. A controlled *levelport* skip needs confusion (or a curse from play) plus teleport control. Same-level control with the seed-76 uncursed scroll asks for a square.
- Round 6 “You kill it!” after a magic-missile kill of a seen kobold did not reproduce on a lone kobold; a continuing ray can still kill an unseen monster, which vanilla also announces as `You kill it!`.

## Replays

Agent 1's four scripts and agent 6's imported-Monk script were replayed on the fixed build (`_replay/`, not committed). None panicked. The paths differ from the first round because starting kits now consume vanilla's random rolls. One replay zapped the now-charged wand of cold at a wall, and the bounced bolt killed the 11 HP Wizard, as vanilla would.

Agent 7 (round 2, Castle lane) seed 21: two downward digging zaps now drop HP 12→9 then 9→3. Seed 71: confused teleport scroll prints `You materialize on a different level!` and lands on Dlvl 3 at full HP.
