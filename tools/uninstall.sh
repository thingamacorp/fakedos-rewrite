#!/usr/bin/env bash
# Remove what tools/install.sh made. Settings are kept unless --purge is given.
set -euo pipefail

purge=false
case ${1-} in
    "") ;;
    --purge) purge=true ;;
    -h|--help) echo "usage: tools/uninstall.sh [--purge]"; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
esac

: "${HOME:?HOME is not set}"
prefix="$HOME/.local/lib/fakedos"
link="$HOME/.local/bin/fakedos"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
config="${XDG_CONFIG_HOME:-$HOME/.config}"

# Login start goes first, whatever else happens.
rm -f "$config/autostart/fakedos.desktop" "$apps/fakedos.desktop"
if [[ -L $link && $(readlink "$link") == "$prefix/fakedos" ]]; then
    rm -f "$link"
fi
if [[ -f $prefix/.installed-by-fakedos ]]; then
    rm -rf "$prefix"
elif [[ -e $prefix ]]; then
    echo "$prefix was not made by tools/install.sh; leaving it alone"
fi
if $purge; then
    rm -f "$config/FakeDOS/fdos.cfg" "$config/FakeDOS/app.cfg" "$config/FakeDOS/tray.lock"
    rmdir "$config/FakeDOS" 2>/dev/null || true
    echo "Removed FakeDOS and its settings."
else
    echo "Removed FakeDOS. Settings are still in $config/FakeDOS"
fi
echo "A tray icon that is running now stays until you choose Quit in its menu."
