#!/usr/bin/env bash
# Builds netlane-linux-x64.tar.gz. The programs run on every 64-bit Linux with GLIBC 2.17 or
# newer, which is from 2012.
# Needs: cargo install cargo-zigbuild, pip install ziglang==0.13.0, and python3.
set -euo pipefail
cd "$(dirname "$0")/.."

target=x86_64-unknown-linux-gnu
glibc=2.17
output="$(realpath -m "${CARGO_TARGET_DIR:-target}")"
cargo zigbuild --locked --release --target "$target.$glibc"

folder="$output/package/netlane"
mkdir -p "$folder"
for program in netlane netlane-gui netlane-mirror; do
    newest="$(objdump -T "$output/$target/release/$program" | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1)"
    if [[ "$(printf '%s\n' "GLIBC_$glibc" "$newest" | sort -V | tail -1)" != "GLIBC_$glibc" ]]; then
        echo "$program needs $newest, so it would not start on older systems" >&2
        exit 1
    fi
    cp "$output/$target/release/$program" "$folder"
done
cp README.md LICENSE NOTICE TERMS.txt CONTRIBUTORS.md assets/OFL.txt assets/netlane.png "$folder"
install -m 755 tools/install-linux.sh "$folder/install.sh"
python3 tools/third-party.py "$target" "$folder/THIRD-PARTY.txt"
cd "$output/package"
tar --owner=0 --group=0 -czf netlane-linux-x64.tar.gz netlane
sha256sum netlane-linux-x64.tar.gz
echo "in $output/package"
