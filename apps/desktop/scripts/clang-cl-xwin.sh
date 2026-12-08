#!/bin/sh
# clang-cl shim for cargo-xwin cross-builds of moss (Linux or macOS → x86_64-pc-windows-msvc).
#
# Real MSVC compiles libwebp-sys's SSE4.1 files without per-file arch flags;
# clang-cl refuses ("always_inline function requires target feature 'ssse3'"),
# and cargo-xwin overwrites CFLAGS_x86_64_pc_windows_msvc, so the flags cannot
# ride the environment. Injecting them here is the one place that works.
#
# Injected for libwebp's translation units ONLY, never globally. `-mavx2`
# defines __AVX2__, which sends zstd-sys down its MSVC-BMI2 path
# (`_lzcnt_u32`, `_bzhi_u64`) that clang will not declare without `-mbmi`, so
# a global injection fails the build outright. Scoping also keeps the shim
# from silently raising the ISA baseline of every other C dependency.
for cc in clang-cl-18 clang-cl-19 /usr/lib/llvm-18/bin/clang-cl /opt/homebrew/opt/llvm/bin/clang-cl; do
    if command -v "$cc" >/dev/null 2>&1; then
        for arg in "$@"; do
            case "$arg" in
                *libwebp*) exec "$cc" -mssse3 -msse4.1 -mavx2 "$@" ;;
            esac
        done
        exec "$cc" "$@"
    fi
done
echo "clang-cl-xwin.sh: no clang-cl found (apt: clang-tools-18; brew: llvm)" >&2
exit 127
