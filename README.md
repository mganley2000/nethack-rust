# NetHack Rust (`nethack-rust`)

This repository is a **work-in-progress Rust port** of [NetHack](https://www.nethack.org/) 5.x game rules. You can **play in a terminal today** using the console client under [`rust/`](rust/). The original C sources and the shared [`dat/`](dat/) Lua level data remain in the tree as the behavior reference.

**This is not an official NetHack release.** It is an independent port and is **not affiliated with or endorsed by the NetHack Dev Team**.

| What | Where |
|------|--------|
| Play from source | [rust/PLAYING.md](rust/PLAYING.md) |
| Develop / test | [rust/README.md](rust/README.md) |
| Game data (levels, scripts) | [`dat/`](dat/) |
| NetHack license (NGPL) | [`dat/license`](dat/license) |
| Rust port licensing note | [`rust/COPYING`](rust/COPYING) |

## Status

- **`nethack-engine`**: turn-based rules library (commands in, view and events out).
- **`nethack`**: reference terminal client (Windows/Linux/macOS console).
- **Parity**: many systems match vanilla 5.0; the port is not complete.

## Roadmap (not started here)

A **Godot** front end is planned on top of the same engine API as the CLI:

- **Standalone desktop** export (graphical UI instead of crossterm).
- **Browser play** via Godot Web export or a custom web client, with the engine built for WebAssembly—the terminal client does not run in a browser.

That UI work is **not in this repository yet**. Development is expected to resume after **January 10, 2027** (budget / scheduling).

## Quick start (Windows)

```powershell
cd rust
cargo build --release -p nethack-cli --bin nethack
.\target\release\nethack.exe --role Valkyrie --race human --name Player
```

Unpack a release zip (see `rust/package/`) so `nethack.exe` and `dat/` sit in the same folder, then run `nethack.exe`.

## License and source

NetHack and this derivative port are distributed under the **NetHack General Public License**. See [`dat/license`](dat/license). Rust-specific notes: [`rust/COPYING`](rust/COPYING).

**Source code** for binaries (including release zips) is this repository:

https://github.com/mganley2000/nethack-rust

## Upstream

Gameplay data and licensing follow the [NetHack project](https://github.com/NetHack/NetHack). This tree is derived from NetHack 5.0 sources with a Rust engine in [`rust/`](rust/).