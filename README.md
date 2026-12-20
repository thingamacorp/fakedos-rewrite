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

- DOS, Linux, Commodore 64 and Sinclair QL prompts, with in-memory filesystems
- Windows 95 and Atari GEM desktops
- Screens such as Landmark, Defrag, Turbo Pascal and the blue screen
- Small games, and the screen saver
- Idle "ghost typing", with typos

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
| `--fullscreen`, `/s` | Start in fullscreen |
| `--no-ghost` | Disable idle typing |
| `--mute` | Disable sound |
| `--warp 1..9` | Speed up delays |
| `--script FILE`, `--capture-dir DIR`, `--smoke-test` | Automated testing |

| Key | Action |
| --- | --- |
| F11 | Toggle fullscreen |
| F12 | Save a screenshot |
| Esc | Leave an activity or desktop, or exit |
| Ctrl+C | Interrupt |
| Up / Down | Command history |

Run from the repository root, or pass `--data` and `--assets`.

## Windows

`tools/build_windows.sh` cross-compiles `dist/windows/fakedos.exe` on Linux. It
needs:

- [llvm-mingw](https://github.com/mstorsjo/llvm-mingw) (`LLVM_MINGW=/path`)
- the SDL3 MinGW development package (`SDL3_MINGW=/path/x86_64-w64-mingw32`)
- a nightly toolchain with `rust-src` (`rustup component add rust-src --toolchain nightly`)

Keep `SDL3.dll` beside the executable. Fullscreen and audio on Windows are
untested.

## Tests

```sh
cargo test                        # no original data needed
cargo test -- --include-ignored   # also checks against the recovered data
```

Passing tests show consistency with the recovered data, not parity with the
original. `tests/native-tour.txt` is a script that walks through the screens.

## Known gaps

- Some boot sequences, command responses (such as `apt install`) and guest-mode
  idle scripts are incomplete.
- Some window positions, game behaviour and layouts are approximations. Guesses
  are marked in the source.
- Invaders has no enemy bombs, shields or lives yet.
- No CRT effect, settings window, tray icon, global idle detection, `.scr`
  integration or installer.

## Original content

FakeDOS is closed-source software belonging to its authors. To behave like it,
this source code reproduces text strings and some small pixel-art bitmaps from
the original. No licence is granted for that material.
