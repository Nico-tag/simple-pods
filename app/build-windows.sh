#!/usr/bin/env bash
# Builds the installer from Linux: one file, which is also the program itself. Needs: rustup
# targets for aarch64/x86_64-pc-windows-msvc, cargo-xwin, LLVM (clang, lld, llvm-rc), Node.
#   ./build-windows.sh aarch64 | x86_64
# On Windows, `./ui/node_modules/.bin/tauri build --no-bundle` here does the same with Visual Studio's tools; give the
# result a name with "Setup" in it.
set -euo pipefail
cd "$(dirname "$0")"
arch=${1:-aarch64}
[ "$arch" = aarch64 ] && short=arm64 || short=x64
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
export XWIN_ACCEPT_LICENSE=1 CARGO_TARGET_DIR="$PWD/target/rel-$arch"
./ui/node_modules/.bin/tauri build --no-bundle --target "$arch-pc-windows-msvc" --runner cargo-xwin
out="$CARGO_TARGET_DIR/Simple-pods-Setup-$version-$short.exe"
cp "$CARGO_TARGET_DIR/$arch-pc-windows-msvc/release/simple-pods.exe" "$out"
echo "$out"
