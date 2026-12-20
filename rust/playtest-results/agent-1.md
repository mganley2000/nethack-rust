# Agent 1 — Early game and roles

Lane: new-game start messages, several roles and races, inventory, wield/wear/take off, eating, pet following and swapping, early combat, searching, doors, resting, stairs on Dlvl 1–3, hunger, and dying.

Engine: `nethack-headless`. Vanilla C under `src/` is the behavior reference. No engine, CLI, or content files were edited.

## 1. Sessions

| Seed | Role / race | Out folder | Commands | Turns | Depth | Ending |
|---|---|---|---|---|---|---|
| 1 | Valkyrie human | `playtest-results/agent-1/s1-final2` | 547 | 356 | Dlvl 1 | alive, Satiated, pet gone |
| 2 | Wizard elf | `playtest-results/agent-1/s2-final3` | 216 | 151 | Dlvl 1 | alive, still in start room |
| 7 | Barbarian orc | `playtest-results/agent-1/s7-final3` | 247 | 178 | Dlvl 1 | alive, Satiated, found start-room corridor |
| 11 | Healer gnome | `playtest-results/agent-1/s11-final3` | 208 | 129 | Dlvl 1 | alive, pet killed by trap, exploring corridors |

Start-only probes (inventory + welcome) also covered Knight human seed 3, Samurai human seed 4, and Tourist human seed 11 (`s3k-start`, `s4s-start`, `s11t-start`, plus `zap-healer` and `cam-tourist`).

Scripts: `s1.txt`, `s2.txt`, `s7.txt`, `s11.txt`.

## 2. Issues

### wrong — role welcome greeting is always "Hello"
- Seed/role: 1 Valkyrie; also Knight seed 3, Samurai seed 4, Tourist seed 11
- Out: `s1-final2`, `s3k-start`, `s4s-start`, `s11t-start`
- What happened: `Hello Agent1, welcome to NetHack! ...`
- Expected: `Hello()` in `src/role.c` — Valkyrie `Velkommen`, Knight `Salutations`, Samurai `Konnichi wa`, Tourist `Aloha`. Wizard/Barbarian/Healer `Hello` is correct.

### wrong — Valkyrie welcome names gender
- Seed 1 Valkyrie human, `s1-final2`
- What happened: `You are a neutral female human Valkyrie.`
- Expected: `welcome()` in `src/allmain.c` prints gender on a new game only when the role allows both sexes. Valkyrie is female-only, so vanilla is `You are a neutral human Valkyrie.` Knight/Samurai/Tourist/Wizard/Barbarian/Healer may show gender.

### wrong — starting wands have 0 charges
- Seed 2 Wizard elf (`s2-start`, `s2-play`); seed 11 Healer gnome (`s11h-start`, `zap-healer`)
- What happened: `a wand of opening (0:0)` and `a wand of sleep (0:0)`. Zapping sleep (`z`,`f`,`l`) printed `Nothing happens.` and left `(0:0)`.
- Expected: `src/mkobj.c` gives ordinary wands `rn1(5, 4)` charges (4–8). Empty-wand `Nothing happens.` is only correct after charges are spent (`zappable()` / `dozap()` in `src/zap.c`).

### wrong — Tourist camera has 0 charges and cannot be applied
- Seed 11 Tourist human, `s11t-start` and `cam-tourist`
- What happened: `an expensive camera (0:0)`. Apply (`a`,`f`,`l`) printed `Sorry, I don't know how to use that.`
- Expected: `src/mkobj.c` sets camera `spe` to `rn1(70, 30)` (30–99). `use_camera()` in `src/apply.c` asks for a direction and takes a picture (or `Nothing happens.` only if charges are already 0).

### wrong — Tourist starts with 10 food rations
- Seed 11 Tourist human, `s11t-start`
- What happened: `10 uncursed food rations`
- Expected: `src/u_init.c` Tourist food is 10 random `FOOD_CLASS` items. Food ration probability is 380/1000 in `include/objects.h`, so ten rations is not a realistic vanilla start.

### wrong — failed door kick message
- Seed 1 Valkyrie, `s1-play` / `s1-final2`, after `kick` `l` on the locked east door
- What happened: `WHAMM!!`
- Expected: `kick_door()` in `src/dokick.c` prints `Whammm!!` or `Thwack!!`.

### wrong — kicking while legs are wounded
- Seed 1 Valkyrie, same door sequence, after `Dumb move!  You strain a muscle.`
- What happened: next kick printed `Your legs cannot kick effectively.`
- Expected: wounded legs use `legs_in_no_shape("kicking")` in `src/do.c`: `Your left/right leg is in no shape for kicking.` The lizard line is only for lizard poly (`src/dokick.c`).

### wrong — wounded legs healing message
- Seed 1 Valkyrie, `s1-play`
- What happened: `Your legs feel somewhat better.`
- Expected: NetHack 5.0 `heal_legs()` in `src/do.c` prints `Your leg feels better.` / `Your legs feel better.` The comment there says "somewhat better" was removed.

### wrong — starting pet vanished
- Seed 1 Valkyrie, `s1-play` and `s1-final2`
- What happened: at T:81 the dog was visible at 39,4. After `n` to 42,5 (T:82) the fully visible start room had no `d`, the status line omitted the pet, and no death/trap message appeared. The dog never returned.
- Expected: a tame little dog stays on the level, follows or waits, and a death prints a message (`monkilled()` in `src/mon.c`).

### wrong — take-off message omits doname
- Seed 1 Valkyrie, `s1-play`, `T` `c`
- What happened: `You were wearing a small shield.`
- Expected: `off_msg()` in `src/do_wear.c` uses `doname()`: `You were wearing an uncursed +3 small shield.` Wear text `You are now wearing a small shield.` matches vanilla `on_msg()`/`xname()`.

### wrong — melee kill skipped the hit message
- Seed 1 Valkyrie, `s1-final2`, attack on the lichen
- What happened: only `You kill the lichen!` XP 1/0 → 1/4
- Expected: `hmon_hitmon_msg_hit()` in `src/uhitm.c` prints `You hit the lichen!` (or similar) before `xkilled()` in `src/mon.c`.

### wrong — glove inventory name
- Seed 11 Healer gnome, `s11h-start` / `zap-healer`
- What happened: `an uncursed +1 leather gloves (being worn)`
- Expected: `xname()` in `src/objnam.c` prefixes gloves with `pair of `, so vanilla is like `an uncursed +1 pair of leather gloves`.

### wrong — starting ring omits known BUC
- Seed 2 Wizard elf, `s2-start`
- What happened: `a +0 ring of adornment`
- Expected: starting gear sets `bknown` (`ini_inv_adjust_obj()` in `src/u_init.c`). Ring `doname()` still prints `uncursed` (`src/objnam.c`).

### odd — two floor arrows listed separately
- Seed 11 Healer, `s11-play`
- What happened: `You see here an arrow and an arrow.` Pickup menu listed two single arrows.
- Expected: identical arrows merge; vanilla `look_here()` would show `2 arrows`, or a menu of distinct stacks.

### odd — silent spell casts
- Seed 2 Wizard force bolt east; seed 11 Healer healing east
- What happened: Pw dropped (Wizard 8→3, Healer 6→1) with no message
- Expected: a hitting force bolt uses `hit()` (`The spell hits ...`). Healing at full HP may be quiet; force bolt into empty space may also be quiet in vanilla. Logged because the Wizard bolt produced no travel/hit/miss text at all.

### note — Dlvl 1 upstairs prompt
- Seed 1, `s1`
- `<` on the start stairs asked `Beware, there will be no return!  Still climb?` matching `src/do.c`.

### note — CLI transcript files append
- Reusing an `--out` folder concatenates `transcript.log` and `commands.txt`. Later sessions used fresh out dirs.

## 3. What looked correct

- New games start on Dlvl 1 with `@`, status line, rank titles (`Stripling`, `Evoker`, `Plunderess`, `Rhizotomist`, `Gallant`, `Hatamoto`, `Rambler`), and race adjectives (`elven`, `orcish`, `gnomish`).
- Role/race pets: Valkyrie/Barbarian/Tourist little dog, Wizard kitten, Knight pony, Samurai dog named Hachi. Healer got a random kitten.
- Starting kits matched vanilla tables aside from the charge/food/naming issues above: Valkyrie +1 spear, quivered dagger, +3 small shield, food ration; Wizard blessed +1 quarterstaff, cloak of magic resistance, marker `(0:19)`; Barbarian two-handed sword, axe, orcish ring mail; Healer gold 1845, scalpel, gloves, potions, books, apples; Tourist gold 695, +2 darts, mapping scrolls, Hawaiian shirt, credit card.
- `i` lists inventory and wield/wear state. `w`/`W`/`T` prompt for a letter. Shield AC 10↔6. Eating a food ration took several turns, printed `This food ration is delicious!` / `You finish eating the food ration.`, and set Satiated. Healer apple and potion of healing (`You feel better.`) worked.
- Pet swap: `You swap places with your little dog.` / `... kitten.` Pets followed in seeds 2 and 7. Healer kitten fought the newt (`Your kitten bites the newt.`, `The newt is killed!`) and later died on an arrow trap (`Your kitten is hit by an arrow!`, `Your kitten is killed!`).
- Barbarian dog ate a floor egg: `Your little dog eats a newt egg.`
- Locked doors: `This door is locked.` Kicking could shatter a door (`As you kick the door, it shatters to pieces!`). Wall kick: `Ouch!  That hurts!` with Con-based damage. Closed door: `The door opens.` Search ran with no false discoveries. Rest advanced turns. Gold pickup updated `$`. Unidentified scroll named `FOOBIE BLETCH`. Arrow trap: `An arrow shoots out at you!` / miss or `You are hit by an arrow!`
- Empty wand zap `Nothing happens.` is the right message for a 0-charge wand; the bug is the starting charge count.
- Going down off stairs: `You can't go down here.` Going up off stairs: `You can't go up here.`

## 4. Could not reach

- Down stairs to Dlvl 2 or 3 on any of the four main games. Search, door opening, and corridor walking were tried; downstairs were not found in the explored parts of Dlvl 1.
- Hunger status (`Hungry` / `Weak`). Sessions ate starting food and stayed Satiated or not hungry within the turns played.
- Hero death. Healer HP fell to 5 from the arrow trap, then potions restored HP. No game-over.
- Secret-door discovery (`You find a hidden door.`). Seed 7 searches did not reveal one before the ordinary corridor was found.
- Closing an opened door after a successful open (broken/shattered doors were the ones that opened).
- Knight/Samurai full 80-command games (start messages and inventory only).
