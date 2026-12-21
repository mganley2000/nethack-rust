# Playing NetHack (Rust console)

This guide is for the **`nethack`** terminal program in the Rust port. It is not the classic Windows `NetHackW.exe` GUI.

## What you need

- **Windows**: Command Prompt, PowerShell, or [Windows Terminal](https://aka.ms/terminal) with a normal text font (Consolas, Cascadia Mono, etc.). Resize the window so you can see the map and status lines.
- **From source**: [Rust](https://rustup.rs/) installed, and a full clone of this repo so `dat/dungeon.lua` exists.
- **From a zip**: Unzip so **`nethack.exe`** and the **`dat`** folder are in the **same directory** (see [package/README.md](package/README.md)).

## Build (from source)

```powershell
cd rust
cargo build --release -p nethack-cli --bin nethack
```

Run:

```powershell
.\target\release\nethack.exe --role Valkyrie --race human --name Player
```

Or run the packaged zip from that folder after `.\package\package.ps1`.

## Command-line options

```
nethack [--seed N] [--name NAME] [--role ROLE] [--race RACE] [--no-pet]
        [--dir DIR] [--datadir DIR] [--import FILE]
```

| Option | Purpose |
|--------|---------|
| `--role` | `Valkyrie`, `Wizard`, `Barbarian`, … |
| `--race` | `human`, `elf`, `dwarf`, `gnome`, `orc`, … |
| `--name` | Hero name (default `Agent`) |
| `--seed` | Fixed random seed |
| `--no-pet` | Start without a pet |
| `--dir` | Folder for saves, bones, scores (default `nethack-data`) |
| `--datadir` | Path to NetHack `dat/` (must contain `dungeon.lua`) |
| `--import` | Start from a vanilla export save (`sfctool -c`) |

Environment variable **`NETHACK_DAT`** can point at `dat/` instead of `--datadir`.

## Starting and saving

- **New game**: run `nethack` with no existing save in `--dir`.
- **Resume**: if `nethack-data/save.json` exists, the next run restores it and removes that file (same idea as vanilla).
- **Save and quit**: press **`S`**, confirm with **`y`**. Writes `save.json` under `--dir`.
- **Quit without saving**: **`Q`**, then **`y`**.
- **Death**: the client shows `You die...`, then a review of the cause, score, attributes, inventory, and high scores. Bones may be written under `nethack-data/bones/`; scores append to `nethack-data/scores.json`. Press Enter after the score list if the window would otherwise close.

## Controls

Press **`?`** in-game for a short list. Summary:

| Keys | Action |
|------|--------|
| `h` `j` `k` `l` `y` `u` `b` `n` or arrows / numpad | Move (fight if a monster is there) |
| `.` | Rest |
| `s` | Search |
| `o` / `c` | Open / close door |
| `<` / `>` | Go up / down stairs |
| `,` / `d` | Pick up / drop |
| `w` / `x` | Wield / swap weapons |
| `W` `T` `P` `R` | Wear / take off / put on / remove |
| `e` `q` `r` `z` | Eat / quaff / read / zap |
| `t` / `f` | Throw / fire from quiver |
| `Z` | Cast spell |
| `a` | Apply tool |
| `p` | Pay shopkeeper |
| `i` | Inventory overlay |
| `#` then name | Extended command (`#pray`, `#sit`, `#chat`, `#loot`, `#offer`, `#dip`, …) |
| `F` then direction | Fight even if nothing is seen |
| `m` then direction | Move without fighting |
| `S` / `Q` | Save and quit / quit |
| Ctrl+R | Redraw screen |
| Ctrl+C | Quit prompt |

Answer yes/no and menu prompts with **`y`** / **`n`**, inventory letters, or directions as shown.

## Troubleshooting

| Problem | What to try |
|---------|-------------|
| Game feels like a tiny dungeon only | `dat/` not found—run from the zip layout or set `NETHACK_DAT` to your `dat` folder |
| `dungeon.lua missing` with `--datadir` | Point `--datadir` at the folder that **contains** `dungeon.lua`, not a parent |
| Garbled map or crashes in terminal | Use Windows Terminal; widen the window; try a monospace font |
| SmartScreen / antivirus | Unsigned dev build—you may need “Run anyway” or build locally from source |
| Import fails | `--import` expects a vanilla **exportascii** file from NetHack’s `sfctool -c`, not a raw `.sav` |

## License

NetHack is licensed under the terms in [`dat/license`](../dat/license). Keep that file with any copy you share.