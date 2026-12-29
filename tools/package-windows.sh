#!/usr/bin/env bash
# Builds netlane-windows-x64.zip on Linux.
# Needs: rustup target add x86_64-pc-windows-gnu, and the packages gcc-mingw-w64-x86-64 and zip.
set -euo pipefail
cd "$(dirname "$0")/.."

target=x86_64-pc-windows-gnu
output="${CARGO_TARGET_DIR:-target}"
cargo build --locked --release --target "$target"

folder="$output/package/netlane"
mkdir -p "$folder"
cp "$output/$target/release/netlane.exe" "$output/$target/release/netlane-gui.exe" README.md assets/OFL.txt "$folder"
(cd "$output/package" && zip -qr netlane-windows-x64.zip netlane && sha256sum netlane-windows-x64.zip)
echo "$output/package/netlane-windows-x64.zip"
