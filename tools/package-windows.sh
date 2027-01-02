#!/usr/bin/env bash
# Builds the Windows installer and netlane-windows-x64.zip on Linux.
# Needs: rustup target add x86_64-pc-windows-gnu, and the packages gcc-mingw-w64-x86-64, zip,
# unzip, curl, nsis and python3. tools/get-uxplay.sh needs some more.
set -euo pipefail
cd "$(dirname "$0")/.."

target=x86_64-pc-windows-gnu
output="$(realpath -m "${CARGO_TARGET_DIR:-target}")"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
cargo build --locked --release --target "$target"

folder="$output/package/netlane"
mkdir -p "$folder"
for program in netlane netlane-gui netlane-mirror netlane-livestream; do
    cp "$output/$target/release/$program.exe" "$folder"
done
cp README.md LICENSE NOTICE TERMS.txt CONTRIBUTORS.md assets/OFL.txt "$folder"
tools/get-scrcpy.sh "$folder/scrcpy" "$output/downloads"
tools/get-uxplay.sh "$folder/uxplay" "$output/downloads"
python3 tools/third-party.py "$target" "$folder/THIRD-PARTY.txt"
makensis -V2 -WX "-DVERSION=$version" "-DFILES=$folder" "-DOUTPUT=$output/package/netlane-setup-x64.exe" tools/installer.nsi
cd "$output/package"
zip -qr netlane-windows-x64.zip netlane
sha256sum netlane-setup-x64.exe netlane-windows-x64.zip
echo "in $output/package"
