#!/usr/bin/env bash
# Cross-build fakedos.exe (x86_64-pc-windows-gnu) on Linux. Needs llvm-mingw,
# the SDL3 MinGW development package and a nightly toolchain with rust-src
# (std is built from source with -Zbuild-std).
#
#   LLVM_MINGW      llvm-mingw directory
#   SDL3_MINGW      the x86_64-w64-mingw32 directory of SDL3-devel-*-mingw
#   FAKEDOS_NIGHTLY toolchain name (default: nightly)
#
# Output: dist/windows/fakedos.exe, fakedosw.exe (no console) and FakeDOS.scr,
# SDL3.dll and the per-user install scripts.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
nightly=${FAKEDOS_NIGHTLY:-nightly}
tools="$PWD/research/local/tools"
toolchain=${LLVM_MINGW:-$(find "$tools" -maxdepth 1 -type d -name 'llvm-mingw-*' 2>/dev/null | head -n1)}
sdl=${SDL3_MINGW:-$(find "$tools" -maxdepth 2 -type d -path '*/SDL3-*/x86_64-w64-mingw32' 2>/dev/null | head -n1)}
for p in "$toolchain/bin/x86_64-w64-mingw32-clang" "$sdl/lib/pkgconfig/sdl3.pc" "$sdl/bin/SDL3.dll"; do
    [[ -e "$p" ]] || { echo "missing $p" >&2; exit 1; }
done
# Rust's windows-gnu standard library expects GCC archive names. LLVM's
# equivalent unwinder and builtins provide these implementations. The links are
# created under target/.
compat="$PWD/target/windows-rust-compat"
mkdir -p "$compat"
ln -sf "$toolchain/x86_64-w64-mingw32/lib/libunwind.a" "$compat/libgcc_eh.a"
builtins=$(find "$toolchain/lib/clang" -name libclang_rt.builtins-x86_64.a -print -quit)
if [[ -z "$builtins" ]]; then
    echo 'LLVM Windows x86-64 builtins archive not found' >&2
    exit 1
fi
ln -sf "$builtins" "$compat/libgcc.a"
# build-std needs x86_64-w64-mingw32-dlltool for import libraries.
export PATH="$toolchain/bin:$PATH"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$toolchain/bin/x86_64-w64-mingw32-clang"
# Keep the builder's own paths out of the binary.
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-L native=$compat --remap-path-prefix=$HOME=~ --remap-path-prefix=$PWD=."
export PKG_CONFIG_ALLOW_CROSS=1
export PKG_CONFIG_LIBDIR="$sdl/lib/pkgconfig"
cargo "+$nightly" build --release --target x86_64-pc-windows-gnu \
    -Zbuild-std=std,panic_abort "$@"
mkdir -p dist/windows
cp target/x86_64-pc-windows-gnu/release/fakedos.exe dist/windows/
cp "$sdl/bin/SDL3.dll" dist/windows/
# The screen saver is the same program marked as a GUI application, so that no
# console window appears.
"$toolchain/bin/llvm-objcopy" --subsystem windows dist/windows/fakedos.exe dist/windows/FakeDOS.scr
# The same again for shortcuts and the tray icon.
cp dist/windows/FakeDOS.scr dist/windows/fakedosw.exe
cp tools/windows/install.ps1 tools/windows/uninstall.ps1 dist/windows/
echo "Built dist/windows/fakedos.exe, fakedosw.exe and FakeDOS.scr (all need SDL3.dll beside them)"
