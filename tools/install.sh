#!/usr/bin/env bash
# Install FakeDOS for the current user (Linux). No root, nothing outside $HOME.
#
#   tools/install.sh [--autostart | --no-autostart] [--bin FILE] [--data DIR] [--assets DIR]
#
# --autostart     start the tray icon at login (off unless you ask for it)
# --no-autostart  undo that
# Without either, an earlier choice stays as it is.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
bin="$root/target/release/fakedos"
data="$root/research/local/recovered"
assets="$root/research/local/fakedos-original/FakeDOS/FakeDOS.app/Contents/Resources/FakeDOS_FakeDOS.bundle/Contents/Resources"
autostart=keep
while [[ $# -gt 0 ]]; do
    case $1 in
        --autostart) autostart=on ;;
        --no-autostart) autostart=off ;;
        --bin) bin=${2:?missing file}; shift ;;
        --data) data=${2:?missing directory}; shift ;;
        --assets) assets=${2:?missing directory}; shift ;;
        -h|--help) sed -n '2,8p' "$0"; exit 0 ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
    shift
done

: "${HOME:?HOME is not set}"
prefix="$HOME/.local/lib/fakedos"
link="$HOME/.local/bin/fakedos"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
startup="${XDG_CONFIG_HOME:-$HOME/.config}/autostart"
marker="$prefix/.installed-by-fakedos"

# Characters that would need escaping in a desktop entry's Exec line.
if [[ $prefix == *[\"\`\$\\%]* || $prefix == *$'\n'* ]]; then
    echo "cannot write a launcher for this home directory: $prefix" >&2
    exit 1
fi
[[ -x $bin ]] || { echo "no program at $bin (run: cargo build --release)" >&2; exit 1; }
[[ -d $data ]] || { echo "no recovered data at $data (see README, --data)" >&2; exit 1; }
if [[ -d $prefix && ! -f $marker && -n $(ls -A "$prefix") ]]; then
    echo "$prefix exists and was not made by this script; leaving it alone" >&2
    exit 1
fi

mkdir -p "$prefix" "$apps" "$(dirname "$link")"
touch "$marker"
# Replace by renaming, so that a running copy does not block the update.
install -m 755 "$bin" "$prefix/fakedos.new"
mv -f "$prefix/fakedos.new" "$prefix/fakedos"
rm -rf "$prefix/recovered" "$prefix/assets"
cp -rL "$data" "$prefix/recovered"
if [[ -d $assets ]]; then
    cp -rL "$assets" "$prefix/assets"
else
    echo "note: no original assets at $assets; sounds and pictures will be missing"
fi
if [[ -L $link || ! -e $link ]]; then
    ln -sfn "$prefix/fakedos" "$link"
else
    echo "note: $link exists and is not a link; not replaced"
fi

exe="\"$prefix/fakedos\""
cat > "$apps/fakedos.desktop" <<ENTRY
[Desktop Entry]
Type=Application
Name=FakeDOS
Comment=Retro computer simulator
Exec=$exe --fullscreen
Terminal=false
Categories=Game;Amusement;
Actions=Tray;Settings;

[Desktop Action Tray]
Name=Show the tray icon
Exec=$exe --tray

[Desktop Action Settings]
Name=Settings
Exec=$exe --preferences
ENTRY

case $autostart in
    on)
        mkdir -p "$startup"
        cat > "$startup/fakedos.desktop" <<ENTRY
[Desktop Entry]
Type=Application
Name=FakeDOS tray icon
Comment=Starts FakeDOS after idle time
Exec=$exe --tray
Terminal=false
ENTRY
        echo "The tray icon starts at login. Undo: tools/install.sh --no-autostart" ;;
    off) rm -f "$startup/fakedos.desktop"; echo "Start at login is off." ;;
    keep)
        if [[ -e $startup/fakedos.desktop ]]; then
            echo "Start at login stays on."
        else
            echo "Start at login is off (--autostart turns it on)."
        fi ;;
esac
echo "Installed in $prefix"
