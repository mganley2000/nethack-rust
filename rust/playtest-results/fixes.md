# Fixes from the playtest rounds

Every issue in [summary.md](summary.md) and the seven `agent-N.md` reports was checked against the vanilla C source before changing anything. This page says what was fixed, what turned out to be vanilla behavior, and what is left.

The workspace is green at 351 tests (335 in the engine); `tests/playtest_fixes.rs` holds the regression tests.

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

## Not bugs (vanilla does the same)

- A killing blow prints only "You kill the lichen!" — vanilla skips "You hit" when the monster dies.
- Dropping gold on the shopkeeper's doorway post makes no credit — that square is not a costly spot in vanilla.
- A known +0 starting ring omits "uncursed" — vanilla's `implicit_uncursed`.
- Starting magic items show their real names — the starting kit is identified.
- Negative HP on the death status line — vanilla shows it too.
- A lit doorway seen down a corridor with nothing mapped around it — vanilla's line-of-sight allows this.
- `#dip` offers bare hands only when they are slippery (to wash them), not always.
- Starvation kills at full HP — vanilla `eat.c` calls `done(STARVING)` once nutrition is below `-(100+10*Con)` with no `losehp`.

## Still open

- Lanes still not reached in play: Sokoban, Quest, Medusa, Castle/drawbridge, Gehennom/endgame, bones *load* in a later game (create on ordinary levels worked; tagged specials were skipped until this pass).
- Reached in round 3 and now fixed above: Oracle chat, shop theft wording, polymorph, hole/chest messages, bones eligibility on tagged specials.
- Not implemented, and the realistic skip to Castle/Valley: teleport control does not yet ask `To what level do you want to teleport?` (`level_tele()`).

## Replays

Agent 1's four scripts and agent 6's imported-Monk script were replayed on the fixed build (`_replay/`, not committed). None panicked. The paths differ from the first round because starting kits now consume vanilla's random rolls. One replay zapped the now-charged wand of cold at a wall, and the bounced bolt killed the 11 HP Wizard, as vanilla would.

Agent 7 (round 2, Castle lane) seed 21: two downward digging zaps now drop HP 12→9 then 9→3. Seed 71: confused teleport scroll prints `You materialize on a different level!` and lands on Dlvl 3 at full HP.
