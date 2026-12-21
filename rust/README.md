# NetHack Rust workspace

Cargo workspace for the Rust NetHack port.

Licensing: this workspace is part of a NetHack derivative. See **[COPYING](COPYING)** and **[`../dat/license`](../dat/license)** (NGPL). This port is not affiliated with or endorsed by the NetHack Dev Team.

## Crates

| Crate | Role |
|-------|------|
| **nethack-engine** | Game rules: `Game`, `Command`, `TurnOutcome`, saves, dungeon generation |
| **nethack-content** | Compiled catalogs (monsters, objects, roles) in `content/*.ron` |
| **nethack-cli** | Binaries: **`nethack`** (playable terminal) and **`nethack-headless`** (scripts/agents) |
| **nethack-import** | Import vanilla C save exports |

## Build and test

From this directory (`rust/`):

```powershell
# Playable console game (release)
cargo build --release -p nethack-cli --bin nethack

# Scripted driver (playtests, automation)
cargo build -p nethack-cli --bin nethack-headless

# All tests
cargo test --workspace
```

The interactive binary is `target/release/nethack.exe` (or `target/debug/nethack.exe`).

## Game data (`dat/`)

Full dungeons (Oracle, Sokoban, Castle, Quest levels, etc.) need the repo-root **`../dat`** folder (`dungeon.lua`, `nhlib.lua`, level scripts).

The CLI searches for `dat/` in this order:

1. `--datadir PATH`
2. Environment variable `NETHACK_DAT`
3. `./dat` from the current working directory
4. `./dat` next to `nethack.exe`
5. The `dat/` folder next to this source tree (developer builds)

Without `dat/`, the engine uses a smaller builtin dungeon layout.

Player saves, bones, and scores default to **`nethack-data/`** (override with `--dir`).

## Player documentation

See **[PLAYING.md](PLAYING.md)** for controls, command-line options, saves, and troubleshooting.

## Windows zip package

```powershell
.\package\package.ps1
```

Produces `../dist/nethack-rust-win-x64.zip` with `nethack.exe`, `dat/`, `license`, `README.txt`, `SOURCE.txt`, and `PLAYING.md`.

## Playtest artifacts (local)

`playtest-results/` and `PLAYTEST_BRIEF.md` are for local agent playtests and are not committed to git or shipped in release zips.