# Playtest brief

Play the Rust engine through `nethack-headless`. Report issues. Do not change engine, CLI, or content code.

## Run a game

From `C:\repos\NetHack-1\rust`:

```
cargo run -q -p nethack-cli --bin nethack-headless -- --seed 1 --role Valkyrie --race human --name Tester --dir playtest-results/agent-N/data --out playtest-results/agent-N/session1
```

Then type one command per line. Useful flags: `--script FILE`, `--max-commands N`, `--quiet`, `--json`, `--import FILE`, `--load FILE`.

`--help` lists keys. After each command the tool prints the ASCII map (`@` is the hero), status, messages, and any prompt with how to answer it. `i` lists inventory, `:` looks at your square. In a menu that lists inventory letters, answer with the letter shown (`-` for fingers). `cancel` aborts a prompt. `quit` leaves.

Each `--out` folder gets a fresh `transcript.log`, `commands.txt`, `last.txt`, and `last.json` per run. Re-read those instead of guessing what happened. `--load` leaves the save file in place so a lane can reload it; the interactive client deletes it like vanilla.

The vanilla C tree in this repo is the behavior reference. If a message, refusal, or outcome looks wrong, say what vanilla would do when you can check it.

## What to report

Write `C:\repos\NetHack-1\rust\playtest-results\agent-N.md` with:

1. Lane, seeds, roles, and how far you got (turns, depth, ending).
2. Issues, each with: severity (`crash` / `wrong` / `odd` / `note`), seed and role, the command sequence or `--out` folder, what happened, and what you expected.
3. What you tried that looked correct, so a later fix pass knows the lane was actually exercised.
4. Anything you could not reach.

A crash, panic, hang, or impossible state is a crash. A rule that disagrees with vanilla is wrong. A confusing message or awkward prompt is odd.

Do not edit files under `rust/crates`. Write only your report and your `--out` / `--dir` folders under `playtest-results/agent-N/`.
