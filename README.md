# Steam Shader Guard

English · [Dansk](README.da.md)

Does Steam keep processing shaders for the same game? On Linux with NVIDIA
graphics, Shader Guard keeps each game's compiled shaders in a separate folder
(its *cache*) outside the files Steam merges. A new Steam shortcut asks Steam
to skip NVIDIA shader pre-processing for that session.

**This is an experimental workaround.** It cannot guarantee that the driver
will reuse saved shaders, eliminate compilation or improve FPS.

## Quick start: set up one game

Use **native Steam on x86-64 Linux with NVIDIA graphics**. Flatpak and Snap
Steam are not supported. Sign in to Steam and install the game first. Then quit
all games and choose **Steam → Exit**. Closing the window may leave Steam running.

### 1. Install Shader Guard

Run this block in a terminal as your normal user, **without `sudo`**. Use a
`sh`-compatible shell (if you use fish, enter `sh` first). You need `curl`, not
Rust. You can [read the installer](https://github.com/Xerrion/steam-shader-guard/blob/main/scripts/install.sh)
first or [install manually](#manual-download).

```sh
(
  installer=$(mktemp) || exit $?
  trap 'rm -f -- "$installer"' 0
  trap 'exit 1' HUP INT TERM
  curl -q -fsSL --proto '=https' --proto-redir '=https' -o "$installer" \
    https://raw.githubusercontent.com/Xerrion/steam-shader-guard/main/scripts/install.sh &&
  sh "$installer"
)
```

The script runs only after the download succeeds. It downloads the latest stable
program and checks its SHA-256 checksum against the release before running it.
Look for **Installation complete.** This adds **Steam (Shader Guard)** to your
application menu. It does not start Steam, change game settings or copy shaders.
Run the same block to update. The installer will not overwrite files you changed.

### 2. Find your game's ID

```sh
~/.local/bin/steam-shader-guard doctor
```

Find your game in the list. **Replace `2357570` (Overwatch 2) in the examples
with the number in your game's `Game ID` column.** The `Steam shader folder`
column tells you whether Steam has a cache folder, not whether setup is complete.

### 3. Decide whether to copy shaders before the first launch

- **Start fresh:** Skip to step 4. This is the simplest choice, especially if
  `Steam shader folder` says `not found`. The game builds a cache as you play.
- **Try to reuse existing shaders:** If the folder was `found` and you have
  spare disk space, run the command below **before you first play with Shader
  Guard**. It checks the files, makes a separate copy and verifies the copy.
  The originals stay in place. NVIDIA may still compile the same shaders again.

```sh
~/.local/bin/steam-shader-guard recover 2357570 --apply
```

Leave off `--apply` to preview the copy first. The preview checks the destination,
free space and whether each shader entry fits in an output file. Neither
copying nor previewing sets up the game.
Once the game's Shader Guard folder exists, `recover` will not overwrite it.

### 4. Enable the game

```sh
~/.local/bin/steam-shader-guard enable 2357570 --apply
```

Look for `Games set up: 1.` or `Already set up: 1.` Shader Guard is now in
that game's Steam launch options. If it says `Skipped`, your existing options
were kept. See [existing launch options](#existing-launch-options) before playing.

### 5. Start Steam and play

Open **Steam (Shader Guard)** from your application menu, then launch the game
as usual. You can start the same Steam session from a terminal instead:

```sh
~/.local/bin/steam-shader-guard steam
```

**Enable each game once. Use the new shortcut every time you start Steam.**
The game setting selects the separate cache. The shortcut controls Steam's
pre-processing for this session only. Your usual Steam shortcut is unchanged.

**How to check:** After the game starts, look for the `nvidia` folder at the
location printed by `enable`. To check Steam's part, look for
`Replay currently disabled on NVIDIA.` in Steam's `logs/shader_log.txt` for
this session. Neither check proves that the driver reused a particular shader.

## Undo setup

Quit Steam and all games first. **Both commands keep your original shaders,
any copies and the shaders saved while playing.**

To restore one game's launch options and keep the tool and shortcut:

```sh
~/.local/bin/steam-shader-guard disable 2357570 --apply
```

To undo all automatic game setup and remove the tool and shortcut instead:

```sh
~/.local/bin/steam-shader-guard uninstall --apply
```

Shader Guard keeps changes you made after setup. Remove any launch commands
you added manually before uninstalling. If removal stops, fix the reported
problem and rerun the command. Do not delete the program or its undo records.

## Troubleshooting

| What happened? | What to do |
| --- | --- |
| Steam or a game is still running | Use **Steam → Exit** and close any Wine games. Wait for background processes to finish, then retry. |
| `doctor` can't find Steam or a game | Check that the library drive is mounted. For a custom Steam folder, try `doctor --steam-root /path/to/Steam`. Use the folder containing `steamapps` and `userdata`. |
| Steam won't start from the shortcut | Try the `steam` command in step 5 to see the error. It looks for `/usr/bin/steam`, then `/usr/games/steam`, then native `steam` in absolute directories on `PATH`. Make sure your desktop session can find it too. `--steam-root` selects data, not the executable. |
| Several people use Steam | Add `--account 12345678` to `enable`. Replace the number with your account's folder name under Steam's `userdata`. |
| No saved shaders, incomplete files or too little space | Skip the copy and use `enable`. To retry the copy, use a complete NVIDIA cache and free the space shown by the preview. |
| The Shader Guard folder already exists | Keep using it. To start over, quit Steam and all games and move the entire `games/<game-id>` folder to a backup before retrying `recover`. |
| `disable` or `uninstall` can't read `localconfig.vdf` | Reconnect and mount the drive at the same path. Check access to the reported Steam account file, then retry. Shader Guard keeps the undo information. |
| A changed shortcut or launch option still runs Shader Guard | Remove the manual reference, quit Steam and retry. If the shortcut cannot be removed, check write access to its folder. |
| Shaders are still compiling | Check that you enabled this game and started a fresh session with the new shortcut. New effects and driver or game updates can still require compilation. |

### Existing launch options

In Steam, right-click the game and open **Properties → General → Launch Options**.
`enable` leaves nonempty options alone and prints the command you can add.
If you're unsure how to combine them, keep the existing options unchanged.

For example, if you use `gamemoderun %command%`, replace just `%command%` with
the line printed by `enable`. The result should look like this:

```text
gamemoderun '/absolute/path/to/.local/bin/steam-shader-guard' run -- %command%
```

Use the actual path printed by `enable` and keep exactly one `%command%`.
If you already set a custom NVIDIA cache path, Shader Guard leaves it in use.
Undo manual edits yourself by restoring the original launch options.

## More games and commands

Repeat steps 2–4 for other games. To set up **all eligible installed games**
for the selected account, quit Steam and any games, then run:

```sh
~/.local/bin/steam-shader-guard enable --all --apply
```

This skips existing launch options and known Steam support tools such as Proton.
It does not copy shaders. Decide about copying separately for each game before
its first launch with Shader Guard. Games installed later need their own setup.

**Preview changes:** Omit `--apply` from `install`, `recover`, `enable`,
`disable` or `uninstall` to see the plan without writing files. A preview is
optional. `doctor` and `scan` are read-only. `steam` and `run` start programs
immediately.

<details>
<summary>Command reference, custom folders and JSON output</summary>

Run `~/.local/bin/steam-shader-guard --help` for the command list or
`~/.local/bin/steam-shader-guard enable --help` for game setup options.
Replace `GAME_ID` with a number from `doctor`.

| Command | Purpose |
| --- | --- |
| `install --apply` | Install or update the tool and menu shortcut. |
| `doctor` | Check Steam and list installed games and IDs. |
| `scan GAME_ID` | Check Steam's NVIDIA cache for broken file positions without copying. |
| `recover GAME_ID --apply` | Make a checked, separate copy of saved shaders. |
| `enable GAME_ID --apply` | Set the game's launch options for the selected account. |
| `steam` | Start Steam with NVIDIA shader pre-processing disabled. |
| `run -- GAME` | Set the game's cache and start its normal command. Steam calls this for you. |
| `disable GAME_ID --apply` | Undo automatic setup for this game across managed accounts. |
| `uninstall --apply` | Undo automatic setup and remove the installed files. |

`doctor`, `scan`, `recover` and `enable` accept `--steam-root /path/to/Steam`.
For `scan` and `recover`, `--source` selects a cache directly instead. Choose
the NVIDIA folder (usually containing `GLCache`), not the whole Steam library.
Use your own backup from the same driver and device configuration.

```sh
~/.local/bin/steam-shader-guard scan 2357570 --source /path/to/backup/nvidiav1
~/.local/bin/steam-shader-guard recover 2357570 --source /path/to/backup/nvidiav1 --apply
```

### Saved files

| Item | Default location |
| --- | --- |
| Program | `~/.local/bin/steam-shader-guard` |
| Shortcut | `~/.local/share/applications/steam-shader-guard.desktop` |
| Game cache | `~/.local/share/steam-shader-guard/games/<game-id>/nvidia/` |
| Copy report and list of copied files | `recovery.json` and `readonly-names.txt` next to `nvidia/` |
| Undo records | `~/.local/state/steam-shader-guard/state.json` |

`XDG_DATA_HOME` and `XDG_STATE_HOME` override the data and state directories.
Unset or empty values use the defaults. `SHADER_GUARD_HOME` replaces `HOME`
for Shader Guard's path selection in tests. Use absolute paths.

The game launcher requests a 12 GB NVIDIA cache unless you set
`__GL_SHADER_DISK_CACHE_SIZE`. This is not a limit on total folder size.
A nonempty `__GL_SHADER_DISK_CACHE_PATH` outside the game's usual Steam cache
location takes precedence over Shader Guard's cache settings.

The copy is verified before it appears at its destination. A forced stop can
leave a hidden `.shader-guard-*` folder beside it. Remove temporary folders
only after confirming that no copy is running.

### Scripts

`doctor`, `scan` and `recover` print readable messages by default. Add `--json`
for a JSON report on stdout. Progress goes to stderr. Setup and undo commands
print plans and results on stdout.

```sh
~/.local/bin/steam-shader-guard scan 2357570 --json > scan.json
```

Invalid arguments (including repeated or unsupported options) exit with status
2 before file changes. Other Shader Guard errors exit with status 1. `run` and
`steam` replace the launcher with the requested program. They forward `--help`
and `--version`. An initial standalone `--` is a separator; later `--` values
and non-UTF-8 arguments pass through unchanged. Steam settings keys are matched
without regard to letter case.

</details>

## Manual download

Download the Linux x86-64 `.tar.gz` archive and `SHA256SUMS` from the
[latest release](https://github.com/Xerrion/steam-shader-guard/releases/latest).
Put both in an empty folder, open a terminal there and run:

```sh
sha256sum --check --ignore-missing SHA256SUMS
```

**Continue only if the archive itself reports `OK`.** Extract it and open a
terminal in the extracted folder. Check the contents and install:

```sh
sha256sum --check SHA256SUMS &&
./steam-shader-guard install --apply
```

Stop if either check fails. After installation, continue with
[step 2](#2-find-your-games-id). The archive includes the program, guides and
license notices. GitHub offers source code separately.

## What has been tested?

This is a workaround for [Steam issue #13622](https://github.com/ValveSoftware/steam-for-linux/issues/13622),
not a fix from Valve or NVIDIA. Future Steam versions may change the replay setting.
The original workaround ran on CachyOS with an RTX 5070 Ti and driver 615.71.09.
The portable program has not had a controlled gameplay or FPS benchmark.
AMD and Intel caches and transfers between driver versions are not supported.

In a [manual Overwatch 2 experiment](https://github.com/Xerrion/steam-shader-guard/issues/7),
the game wrote less cache data on relaunch, but shader threads remained active.
The [diagnostic follow-up](https://github.com/Xerrion/steam-shader-guard/issues/7#issuecomment-6384643050)
found different records with matching keys. **The reporter did not test the
Shader Guard executable.** Verifying a copy cannot prove the driver will use
it. Missing or ambiguous data cannot be reconstructed reliably. See the
[validation notes](https://github.com/Xerrion/steam-shader-guard/blob/main/VALIDATION.md)
for test coverage and limitations.

The program sends no reports and makes no network requests. The optional
installer downloads from GitHub. Steam still makes its own network connections.

<details>
<summary>For contributors: building, testing and publishing releases</summary>

Use a Linux source checkout with Cargo and Rust 1.85 or newer. Tests use
temporary folders, not your Steam settings, and need no GPU. Run CLI tests as
a non-root user without Steam or Wine processes in the same process namespace.

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked
```

Where unprivileged user and PID namespaces are available, you can isolate tests:

```sh
unshare --user --map-current-user --pid --fork --mount-proc cargo test --locked
```

For the static Linux x86-64 executable:

```sh
rustup target add x86_64-unknown-linux-musl
cargo build --release --locked --target x86_64-unknown-linux-musl
```

CI checks the Rust 1.85 minimum on Linux. It runs Rust 1.99.0 tests on GNU and
musl x86-64 Linux and checks formatting, Clippy, installer syntax and Python
tooling. CI runs on pull requests, pushes to `main` and manual requests.

### Releases

Update the manifest, lockfile, changelog and relevant notices first. Push a tag
matching the package version (for example `v0.2.1`) to trigger CI and release
publication. A prerelease such as `v0.2.1-rc.1` also needs a matching manifest
version and is not marked as the latest stable release. Reruns do not overwrite
existing releases.

To package locally, use Python 3.11+ and `readelf` from binutils. Replace
`v0.2.1` with the matching tag:

```sh
rustup toolchain install 1.99.0 --profile minimal --target x86_64-unknown-linux-musl
python3 -m unittest discover -s tests -p 'test_*.py' -v
RUSTUP_TOOLCHAIN=1.99.0 python3 scripts/release.py package v0.2.1
```

Packaging checks static linking and the executable's version. It creates a
versioned archive, a standalone `steam-shader-guard` for the installer and
`SHA256SUMS` under `dist/`, with separate checksums inside the archive. It does
not tag or publish. Only the final publication job has repository write access.
External workflow actions are pinned to commit hashes.

</details>

## License

MIT. See [LICENSE](LICENSE) and [dependency notices](THIRD_PARTY_NOTICES.md).
The original code uses these [cache-format notes](https://github.com/therontarigo/nvcachetools/blob/main/format.txt)
as documentation. This project is not affiliated with Valve or NVIDIA. Downloads
contain no personal Steam settings, shader data or recordings.
