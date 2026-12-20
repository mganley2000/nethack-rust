# Agent 3 — Dungeon features and liquids

## 1. Lane, seeds, roles, progress

Lane: fountains, sinks, graves, pools, doors, altars, sitting, kicking, engraving.

Roles: Knight (main), Barbarian, Valkyrie. Race human. Headless CLI from `rust/`.

Seeds searched: 1–100 starting maps (male Knight), plus deeper play on 3, 4, 6, 7, 15, 20, 23, 25, 26, 33, 50, 52, 54, 81.

Games with 100+ commands after features were found:

| Out folder | Seed | Role | Commands | Turns | Depth | Features reached |
|---|---|---|---|---|---|---|
| `game-a` | 3 | Knight | 180 | 100 | Dlvl 2 | fountains, stairs, floor engraving |
| `game-c` | 50 | Barbarian | 180 | 118 | Dlvl 2 | grave, stairs |
| `exp-26` | 26 | Knight | 200 | 47 | Dlvl 1 | fountain gush, pools, water entry/crawl |
| `game-b2` | 81 | Knight | 180 | 47 | Dlvl 1 | fountain |

Targeted sessions (under 100 commands, used to confirm messages): `g1-s3-fountain`, `g2-s3-fountain`, `g1-s25-sink`, `g2-s25-sink`, `g3-s25-sinkkick2`, `g1-s50-grave`, `g2-s52-grave`, `g1-s23-altar`, `g2-s23-altar`, `g2-s50-door2`, `g3-s50-doorkick`, `g4-s3-engrave`, `g4-s3-stairs`, `g5-s26-diag`.

Ending states: most sessions left idle. `game-b` (seed 25 Knight) died on turn 16 to a sink gas cloud after repeated quaffs. `hunt-6` died on turn 14 from kicking a wall.

## 2. Issues

### wrong — sitting on a grave uses the floor message
- Seed 50 Knight, `g1-s50-grave`; seed 52 Knight, `g2-s52-grave`; seed 50 Barbarian, `game-c`
- Stood on a grave (`last.json` terrain `Grave`; map glyph `|`) and used `#sit`.
- Happened: `Having fun sitting on the floor?`
- Expected (vanilla `sit.c`): `You sit on the grave.`

### wrong — sitting on a sink uses the floor message
- Seed 25 Knight, `g2-s25-sink`
- Stood on the sink and used `#sit`.
- Happened: `Having fun sitting on the floor?`
- Expected: `You sit on the sink.` then `Your rump gets wet.`

### wrong — sitting on a fountain uses a non-vanilla message
- Seed 3 Knight, `g2-s3-fountain`; also `game-a`, `exp-26`
- Happened: `You sit on the edge of the fountain.`
- Expected: `Having fun sitting on the fountain?` (`sit.c` has no fountain special case; `surface()` is `fountain`).

### wrong — altar sit and kick skip altar wrath
- Seed 23 Knight, `g1-s23-altar`, `g2-s23-altar`
- `#sit` on the altar: only `You sit on the altar.` Wisdom stayed 14. No god voice.
- Kick altar from the east: only `Ouch!  That hurts!` HP 16 → 12.
- Expected: sit still calls `altar_wrath()` (`How darest thou desecrate my altar!` or `Thou shalt pay, infidel!`). Kick prints `You kick the altar.` then wrath, then maybe ouch.

### wrong — kicking a fountain omits the kick message
- Seed 3 Knight, `g2-s3-fountain`
- Adjacent kick north into the fountain: only `Ouch!  That hurts!` HP 16 → 14.
- Expected: `You kick the fountain.` then maybe ouch / wet boots (`dokick.c`).

### wrong — cannot engrave on stairs
- Seed 3 Knight, `g4-s3-engrave`
- Hero starts on upstairs. `E`, then fingers: `You can't write here.`
- Expected: stairs are accessible; vanilla allows dust engraving there. `#sit` on the same square correctly said `You sit on the stairs.` (`g4-s3-stairs`).

### wrong — sink enlightenment is truncated and uses a non-vanilla luck line
- Seed 25 Knight, `g1-s25-sink`
- Quaff on sink: `Some milky liquid flows from the faucet.` / `You feel self-knowledgeable...` / `You are neither lucky nor unlucky.`
- Expected: full `enlightenment()` dump (role, alignment, attributes, and so on). Vanilla only mentions luck when Luck ≠ 0, and fountain self-knowledge also prints `The feeling subsides.` The luck sentence does not appear in the C sources.

### wrong — failed door kick message
- Seed 50 Knight, `g2-s50-door2`, `g3-s50-doorkick`
- Eight kicks at a locked door all printed `WHAMM!!`
- Expected: `Whammm!!` or `Thwack!!` (`dokick.c`). `This door is locked.` on open was correct.

### wrong — fully rusted item message
- Seed 26 Knight, `exp-26`
- After falling in a pool with an already max-rusted sword/helmet: `Your thoroughly rusty long sword looks completely rusty.`
- Expected: `... looks completely rusted.` (`erode_obj` uses `msg[] = "rusted"`). Intermediate messages such as `Your long sword rusts.` / `rusts further` / `rusts completely` matched.

### wrong — kicked gem grammar
- Seed 52 Knight, `g2-s52-grave`
- After the headstone broke, kicking the gem: `The gems slides across the floor.`
- Expected: `The gem slides across the floor.` (`otense` + `surface()`).

### wrong — cannot dip bare hands in a fountain or sink
- Seed 3 fountain `g1-s3-fountain` / `g2-s3-fountain`; seed 25 sink `g1-s25-sink`
- `#dip` prompt lists inventory letters only. Answering `-` yields `no item letter -`.
- Expected: vanilla `getobj("dip")` accepts `-` for hands when standing on a fountain, sink, or pool (`dip_hands_ok` / `wash_hands`). Dip of the long sword itself worked.

### odd — fountain engraving asks for a stylus before refusing
- Seed 3, `g2-s3-fountain`; seed 26, `exp-26`
- `E` on a fountain opens `What do you want to write with?`. After choosing fingers: `You can't write on the fountain!`
- Expected: vanilla `doengrave()` calls `u_can_engrave()` first and refuses immediately with that same sentence.

### odd — headless menus do not accept vanilla `-` for fingers
- Engrave prompt labels `- your fingers` as menu letter `a`. Answering `-` fails (`no menu option -`).
- Playable through the CLI, but it does not match vanilla getobj.

### odd — HP can display below zero
- Seed 25 `game-b`: `HP:-5(16)` on the fatal gas-cloud turn.
- Seed 6 `hunt-6`: `HP:-1(17)` after kicking a wall.
- Death itself can be legitimate (`kick_ouch` / poison gas). The status line showing negative HP is confusing.

### note — no crash, panic, or hang in the exercised sessions
- Headless runs completed or ended in ordinary death. No impossible map state was observed on the features that were reached.

## 3. What looked correct

Fountains
- Quaff on a fountain prompts `Drink from the fountain?`
- Outcomes seen: `The cool draught refreshes you.`, `This tepid water is tasteless.`, see-invisible (`You see an image of someone stalking you.` / `But it disappears.`), `You spot a gem in the sparkling waters!`, `Water gushes forth from the overflowing fountain!` (seed 26; pools appeared as `}`), `The fountain dries up!`
- Dip sword: `Dip the long sword into the fountain?`, rust, `A feeling of loss comes over you.`, later a water nymph (`You attract a water nymph!`).

Sinks
- `{` sink on seed 25 confirmed by `Drink from the sink?`
- Quaff: cold / warm / hot water, sewage vomit, milky enlightenment liquid, `Ew, what a stench!` plus poison gas (`Your eyes sting.` / `Something is burning your lungs!` / `You cough and spit blood!`).
- Dip sword: `You hold the long sword under the tap.` and rust.
- Kick: `Klunk!  The pipes vibrate noisily.` then `Flupp!  Muddy waste pops up from the drain.` / `You see a ring shining in its midst.` Sink stayed a sink; the ring drew as `=`.

Graves
- `|` in a room was a grave in `last.json`. Finger engraving: `You would only make a small smudge on the headstone.`
- Kick: `Ouch!  That hurts!` and, on seed 52, `The headstone topples over and breaks!`

Pools / liquids
- Walking into a pool without `m`: `You avoid stepping into the pool of water.` Hero did not move.
- `m` + direction: `You fall into the pool of water!` / `You sink like a rock.` Inventory rusted; AC dropped.
- Crawl: `You try to crawl out of the water.` / `Pheew!  That was close.` Hero left the pool.

Doors, stairs, altar, engraving
- Locked door: `This door is locked.` Close: `This door is already closed.`
- Upstairs on Dlvl 1: `Beware, there will be no return!  Still climb?`
- Altar sit text `You sit on the altar.` was right; wrath was not.
- Floor engraving off stairs: `You write in the dust with your fingertip.` then `Elbereth`.
- Kick empty space / wall: `You kick at empty space.`, `Dumb move!  You strain a muscle.`, later `Your legs cannot kick effectively.`

## 4. What I could not reach

- Thrones: no court/throne on the levels actually explored (Dlvl 1–2 in the long games).
- Moats and lava: none generated on reached levels. Castle / Gehennom were not entered.
- Drowning: every pool fall crawled out successfully; `You drown.` was not seen.
- Dip while standing in a pool: crawl-out happened on the same turn as the fall.
- Swamp pools (Dlvl 16+): descents stalled on Dlvl 1–2.
- `#offer` / full altar conversion: only sit, kick, and a cancelled `#pray`.
- Look-here `:` is not a headless command (`unknown key ':'`).

Transcripts and scripts live under `rust/playtest-results/agent-3/`.
