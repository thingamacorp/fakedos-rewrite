#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
toolchain="$PWD/research/local/tools/llvm-mingw-20261104-msvcrt-ubuntu-22.04-x86_64"
sdl="$PWD/research/local/tools/SDL3-3.4.18/x86_64-w64-mingw32"
# Rust's windows-gnu standard library expects GCC archive names. LLVM's
# equivalent unwinder and builtins provide these implementations.
compat="$PWD/research/local/tools/windows-rust-compat"
mkdir -p "$compat"
ln -sf "$toolchain/x86_64-w64-mingw32/lib/libunwind.a" "$compat/libgcc_eh.a"
builtins=$(find "$toolchain/lib/clang" -name libclang_rt.builtins-x86_64.a -print -quit)
if [[ -z "$builtins" ]]; then
    echo 'LLVM Windows x86-64 builtins archive not found' >&2
    exit 1
fi
ln -sf "$builtins" "$compat/libgcc.a"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$toolchain/bin/x86_64-w64-mingw32-clang"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-L native=$compat"
export PKG_CONFIG_ALLOW_CROSS=1
export PKG_CONFIG_LIBDIR="$sdl/lib/pkgconfig"
cargo build --release --target x86_64-pc-windows-gnu
