# Windows release zip

## Layout (`nethack-rust-win-x64.zip`)

After unzip, one folder should contain:

```text
nethack-rust-win-x64/
  README.txt       Quick start (includes unofficial-port notice)
  SOURCE.txt       Link to full source on GitHub
  PLAYING.md       Full player guide
  license          NetHack General Public License (from dat/license)
  nethack.exe      Console game
  dat/             Level scripts (dungeon.lua, *.lua, nhlib.lua, …)
  nethack-data/    Created on first run (saves, bones, scores)
    bones/
```

`nethack.exe` looks for `dat/` in the same folder automatically.

## Build the zip

From `rust/` (requires Rust toolchain and a full repo with `../dat`):

```powershell
.\package\package.ps1
```

Output: `../dist/nethack-rust-win-x64.zip`

Optional flags:

```powershell
.\package\package.ps1 -SkipBuild    # reuse existing release exe
.\package\package.ps1 -Configuration debug
```

## Play

```powershell
cd path\to\nethack-rust-win-x64
.\nethack.exe --role Valkyrie --race human --name Player
```

See [../PLAYING.md](../PLAYING.md) for controls and options.

## Publish to GitHub (`nethack-rust`)

After `gh auth login`:

```powershell
.\package\publish-github.ps1
```

Creates `mganley2000/nethack-rust` if needed, pushes `main`, and attaches `dist/nethack-rust-win-x64.zip` as release `v0.1.0` (release notes include license and source URL). Use `-SkipRelease` to push only.