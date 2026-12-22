#!/usr/bin/env bash
# Derive the data the app needs from your own copy of the original macOS app.
# Usage: tools/setup_data.sh [PATH_TO_FakeDOS.app]
# Needs llvm-objdump and Python with the packages in tools/requirements.txt.
set -euo pipefail
cd "$(dirname "$0")/.."
local_dir=research/local
app=$local_dir/fakedos-original/FakeDOS/FakeDOS.app
python=${PYTHON:-python3}
objdump=${LLVM_OBJDUMP:-llvm-objdump}

if [[ $# -gt 0 && ! "$1" -ef "$app" ]]; then
    mkdir -p "$app"
    cp -R "$1/." "$app/"
fi
binary=$app/Contents/MacOS/FakeDOS
[[ -f $binary ]] || { echo "missing $binary (pass the path to FakeDOS.app)" >&2; exit 1; }
"$python" tools/check_original.py

mkdir -p "$local_dir/recovered"
"$objdump" --macho --arch=x86_64 --disassemble "$binary" > "$local_dir/fakedos-disassembly.txt"
for step in analyze_original recover_filesystem recover_debian_fs recover_text \
            recover_ghost recover_dispatch recover_unix_dispatch recover_art recover_gem export_reference; do
    echo "== $step"
    "$python" "tools/$step.py" > /dev/null
done
echo "Data written to $local_dir/recovered"
