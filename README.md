# FakeDOS rewrite

An unofficial cross-platform rewrite of [FakeDOS](https://fakedos.com/), the
macOS retro-computer simulator, in Rust and SDL3. It runs on Linux, and a
Windows build can be cross-compiled from Linux.

This project is not affiliated with or endorsed by the authors of FakeDOS.

**Status: work in progress.** It is reconstructed from static analysis of the
original binary and has never been compared side by side with the original
running on a Mac.

## What it simulates

Everything happens inside the process: no command touches your real system.

- DOS, Linux and Commodore 64 prompts, with in-memory filesystems
- A Sinclair QL with SuperBASIC, Abacus and Easel
- Windows 95 and Atari GEM desktops
- Screens such as Landmark, Defrag, Turbo Pascal and the blue screen
- Small games, and the screen saver
- Idle "ghost typing", with typos

## Install

Download a build from the
[releases page](https://github.com/thingamacorp/fakedos-rewrite/releases) and
follow the [setup guide](docs/setup.md). The sections below are for working from
source.

## Getting the data

The repository does not include the original application, its fonts or its
sound files. The app needs data derived from your own copy of FakeDOS:

1. Download FakeDOS from <https://fakedos.com/> and extract `FakeDOS.app` from
   the disk image (7-Zip can do this on Linux).
2. Install `llvm-objdump` (part of LLVM) and the Python packages:

   ```sh
   python3 -m venv .venv
   .venv/bin/pip install -r tools/requirements.txt
   ```

3. Run the setup script:

   ```sh
   PYTHON=.venv/bin/python tools/setup_data.sh /path/to/FakeDOS.app
   ```

It writes to `research/local/`, which git ignores. Please do not redistribute
those files. The recovery tools only accept the build described in
[docs/reverse-engineering.md](docs/reverse-engineering.md).

## Build and run

You need Rust and the SDL3 development files (found through `pkg-config`).

```sh
cargo run --release
cargo run --release -- --fullscreen --no-ghost --mute --warp 5
```

| Option | Meaning |
| --- | --- |
| `--data DIR` | Recovered data (default `research/local/recovered`, or `FAKEDOS_DATA`) |
| `--assets DIR` | The original app's resource directory, for sounds |
| `--fullscreen` | Start in fullscreen |
| `/s`, `/c`, `/p` | Windows screen saver: run, settings, preview (blank) |
| `--config FILE` | Settings file (see below) |
| `--no-ghost` | Disable idle typing |
| `--mute` | Disable sound |
| `--warp 1..9` | Speed up delays (default 1, the original speed) |
| `--script FILE`, `--capture-dir DIR`, `--smoke-test` | Automated testing |

| Key | Action |
| --- | --- |
| F11 | Toggle fullscreen |
| F12 | Save a screenshot |
| Esc | Leave an activity or desktop, or exit (only clears the line if a password is set) |
| Ctrl+C | Interrupt |
| Up / Down | Command history |

Run from the repository root, or pass `--data` and `--assets`.

## Tray icon, windows and install

| Option | Meaning |
| --- | --- |
| `--tray` | Tray icon with the original's menu; starts FakeDOS after idle time |
| `--preferences`, `--about`, `--welcome` | The settings, About and welcome windows |
| `--render FILE.png` | Draw one of those three windows to a file instead |

The tray menu has *Start FakeDOS*, the idle time (1, 2, 5, 10 or 30 minutes, or
off; default 5), *Settings* and *Quit*. Idle time is only asked from the system,
never measured with keyboard or mouse hooks: `GetLastInputInfo` on Windows, the
X screen saver extension (`libXss`) on X11, and the GNOME or freedesktop D-Bus
idle counter (through `gdbus`) on Wayland. Where none of these answers, the
show never starts by itself and the menu says so. On Linux the icon needs an
(Ayatana) AppIndicator library and a panel with a tray. Nothing locks the
computer.

On Linux, `tools/install.sh` installs a release build, the recovered data and
the assets for the current user; `tools/uninstall.sh` removes them (`--purge`
also removes the settings). On Windows, copy `recovered/` and `assets/` into
`dist/windows` and run `install.ps1` there; `uninstall.ps1` is its counterpart.
Starting the tray icon at login is off unless you pass `--autostart`
(`-Autostart`), and `--no-autostart` (`-NoAutostart`) undoes it.

## Settings

The original's `fdos.cfg` format is read from `~/.config/FakeDOS/fdos.cfg`
(`$XDG_CONFIG_HOME`) or `%APPDATA%\FakeDOS\fdos.cfg`. The file is optional; the
settings window (`--preferences`, or `/c` on Windows) writes it on the first
change and keeps lines it does not know. The idle time before the tray icon
starts FakeDOS is in `app.cfg` beside it. Command-line options override.

```ini
AutoRun=ON         # ghost writer
AutoTypeStart=15   # idle seconds before it starts
AutoDelay=5        # seconds between its commands
Sound=ON
Volume=100
Break=ON           # Ctrl+C
Saver=OFF          # snake saver, only with AutoRun=OFF
SaverStart=30
WarpFactor=1
Password=          # asked for by EXIT; stored as plain text
```

(The `#` notes are for this page; put comments on their own lines in the file.)
Also read: `SoundDOS`, `SoundAta`, `SoundQL`, `SoundWin`, `AutoMix` (0..4) and
`AutoLinux`, `AutoWin95`, `AutoC64`, `AutoAtari`, `AutoQL` (`Off`, `Rare`,
`Normal`, `Often`), and one switch per DOS sound (`SfxDosModem=OFF` and so on;
`/c` writes them all). `Log=ON` appends each command typed at the DOS prompt to
`fdos.log` beside the settings file. `LockOnExit` is accepted but does nothing;
the rewrite never locks the machine. The password is not a security measure.

## Windows

`tools/build_windows.sh` cross-compiles `dist/windows/fakedos.exe` on Linux. It
needs:

- [llvm-mingw](https://github.com/mstorsjo/llvm-mingw) (`LLVM_MINGW=/path`)
- the SDL3 MinGW development package (`SDL3_MINGW=/path/x86_64-w64-mingw32`)
- a nightly toolchain with `rust-src` (`rustup component add rust-src --toolchain nightly`)

It also writes `FakeDOS.scr` and `fakedosw.exe` (no console window, used by the
shortcuts). Keep `SDL3.dll` beside them. The screen saver looks
for `recovered/` (and `assets/` for sounds) next to itself, so copy
`research/local/recovered` there, then right-click the `.scr` and choose
*Install*. It leaves on any key, click or mouse movement, covers one display, and
shows nothing in the preview box. The screen saver is untested on Windows.

## Tests

```sh
cargo test                        # no original data needed
cargo test -- --include-ignored   # also checks against the recovered data
```

Passing tests show consistency with the recovered data, not parity with the
original. `tests/native-tour.txt` is a script that walks through the screens.

## Known gaps

- Some layouts, timings, game behaviour and desktop details are approximations.
  Guesses are marked in the source. Random sequences differ from the original's.
- The GEM Control Panel's bell is silent, and the floppy recording that
  accompanies GEM's disk rattle is not played.
- The Atari and QL sound switches are kept in the settings file, but not all of
  those sounds are played.
- No command log viewer or updater. The settings window has no search field,
  history buttons or autorun forecast, and uses the VGA font.
- The welcome panel cannot sit under the tray icon. Transparency and placement
  depend on the desktop.
- The CRT monitor's shadows, glows and power animation are approximations. No
  CRT filter on the simulated screen was found.
- On Windows, the screensaver, tray, idle detection and install scripts have not
  been tried.
- On some virtual X servers (seen with Xvnc) SDL reports every mouse click twice.
  Setting `SDL_VIDEO_X11_XINPUT2=0` avoids it.

## Licence

The code of this rewrite is under the [MIT licence](LICENSE). The licence does
not cover the material described below.

## Original content

FakeDOS is closed-source software belonging to its authors. To behave like it,
this source code reproduces text strings and some small pixel-art bitmaps from
the original. No licence is granted for that material.
