# Setup guide

| Platform | Release download | State |
| --- | --- | --- |
| Linux (x86-64) | yes | Tested on Arch Linux (XFCE) and WSL |
| Windows 10/11 (x86-64) | yes | Briefly tested; screen saver, tray, idle start and install script untried |
| macOS | no | Untested; use the [original](https://fakedos.com/) |

Every platform needs **your own copy of FakeDOS**. Neither this repository nor
the releases contain its data, fonts or sounds.

## Step 1: get the original

Download the disk image from <https://fakedos.com/> and extract `FakeDOS.app`
with [7-Zip](https://www.7-zip.org/) (`7z x FakeDOS.dmg`). On macOS, open the
image and copy the app out.

Only one build is accepted (version 2.06, downloaded 2026-11-10). Its
`Contents/MacOS/FakeDOS` has this SHA-256:

    987ecefa4245af103b675a1567fed9868eb019b00d0b906acedac29ad38c00a0

The setup script stops if yours differs.

## Step 2: derive the data (Linux, WSL or macOS)

The script needs Bash, Python 3 and `llvm-objdump`. On Windows, run this step
in [WSL](https://learn.microsoft.com/windows/wsl/install).

| System | Packages |
| --- | --- |
| Arch | `sudo pacman -S python llvm 7zip` |
| Debian, Ubuntu, WSL | `sudo apt install python3-venv llvm 7zip` |
| Fedora | `sudo dnf install python3 llvm 7zip` |
| macOS | `brew install python llvm` and add `$(brew --prefix llvm)/bin` to `PATH` |

In the extracted release folder (or a clone of this repository):

```sh
python3 -m venv .venv
.venv/bin/pip install -r tools/requirements.txt
PYTHON=.venv/bin/python tools/setup_data.sh /path/to/FakeDOS.app
```

This writes to `research/local/`. Do not redistribute what is in there.

## Linux

The release binary needs glibc 2.39 or newer and SDL3 3.2 or newer:

| System | Package |
| --- | --- |
| Arch | `sudo pacman -S sdl3` |
| Debian 13, Ubuntu 25.04 or newer | `sudo apt install libsdl3-0` |
| Fedora | `sudo dnf install SDL3` |

Older releases, such as Debian 12 or Ubuntu 24.04, have no SDL3 package.

Do step 2 in the extracted release folder, then run it from there:

```sh
./fakedos --fullscreen
```

To install it for your user, with menu entries:

```sh
tools/install.sh --bin ./fakedos
```

`tools/uninstall.sh` removes it. The tray icon (`--tray`) also needs the
Ayatana AppIndicator library (`libayatana-appindicator3-1` on Debian,
`libayatana-appindicator` on Arch) and idle start on X11 needs `libXss`.

## Windows

1. Extract the Windows zip to a folder of its own.
2. Do step 2 in WSL, inside that folder (`cd /mnt/c/Users/NAME/.../FakeDOS`).
3. Still in WSL, put the data where the program looks for it:

   ```sh
   cp -r research/local/recovered recovered
   cp -r research/local/fakedos-original/FakeDOS/FakeDOS.app/Contents/Resources/FakeDOS_FakeDOS.bundle/Contents/Resources assets
   ```

4. Double-click `fakedosw.exe` (`fakedos.exe` is the same with a console).

To install it for your user, with Start menu shortcuts, run this in PowerShell
from that folder:

```powershell
powershell -ExecutionPolicy Bypass -File install.ps1
```

`uninstall.ps1` removes it. The builds are not signed, so Windows may warn
before running them. To use the screen saver, right-click `FakeDOS.scr` and
choose *Install*.

## Building from source

You need Rust, `pkg-config` and the SDL3 development files (`sdl3` on Arch,
`libsdl3-dev` on Debian and Ubuntu, `SDL3-devel` on Fedora,
`brew install sdl3 pkgconf` on macOS).

```sh
cargo build --release
```

The binary is `target/release/fakedos`. The Windows build is cross-compiled on
Linux; see [Windows](../README.md#windows) in the README.

## Controls

| Key | Action |
| --- | --- |
| F11 | Full screen |
| F12 | Screenshot |
| Esc | Leave an activity or desktop, or exit |
| Ctrl+C | Interrupt |

Command-line options and the settings file are described in the
[README](../README.md).
