#!/usr/bin/env bash
# Cross-build fakedos.exe (x86_64-pc-windows-gnu) on Linux, offline, using only
# what is already installed:
#   * llvm-mingw + SDL3 mingw dev files under research/local/tools (read-only)
#   * the pinned nightly's rust-src, because no prebuilt
#     x86_64-pc-windows-gnu standard library is installed (only
#     x86_64-pc-windows-msvc, which would need MSVC import libraries that are
#     not available), so std is built from source with -Zbuild-std.
# Output: dist/windows/fakedos.exe plus SDL3.dll next to it.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
nightly=${FAKEDOS_NIGHTLY:-nightly-2026-09-05}
tools="$PWD/research/local/tools"
toolchain="$tools/llvm-mingw-20261104-msvcrt-ubuntu-22.04-x86_64"
sdl="$tools/SDL3-3.4.18/x86_64-w64-mingw32"
for p in "$toolchain/bin/x86_64-w64-mingw32-clang" "$sdl/lib/pkgconfig/sdl3.pc" "$sdl/bin/SDL3.dll"; do
    [[ -e "$p" ]] || { echo "missing $p" >&2; exit 1; }
done
# Rust's windows-gnu standard library expects GCC archive names. LLVM's
# equivalent unwinder and builtins provide these implementations. The links are
# created under target/ because research/local is read-only.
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
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-L native=$compat"
export PKG_CONFIG_ALLOW_CROSS=1
export PKG_CONFIG_LIBDIR="$sdl/lib/pkgconfig"
cargo "+$nightly" build --release --target x86_64-pc-windows-gnu \
    -Zbuild-std=std,panic_abort "$@"
mkdir -p dist/windows
cp target/x86_64-pc-windows-gnu/release/fakedos.exe dist/windows/
cp "$sdl/bin/SDL3.dll" dist/windows/
echo "Built dist/windows/fakedos.exe (needs SDL3.dll beside it)"
