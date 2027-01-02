#!/usr/bin/env bash
# Puts scrcpy for Windows, which Screen Mirroring starts, into a folder.
# Usage: get-scrcpy.sh FOLDER CACHE_FOLDER
# For a newer version, take the number and the checksum from doc/windows.md of scrcpy, and the
# versions of its parts for tools/scrcpy-parts.txt from app/deps.
set -euo pipefail

version=5.2
checksum=f5f70ed1f7fa09577f1b6d79743623bfd52f325c5e4d3c37eec6771d8234e0fa
name="scrcpy-win64-v$version"
here="$(cd "$(dirname "$0")" && pwd)"
folder="$1" cache="$2"

mkdir -p "$cache"
if ! echo "$checksum  $cache/$name.zip" | sha256sum --check --status 2>/dev/null; then
    curl -sSfL -o "$cache/$name.zip" "https://github.com/Genymobile/scrcpy/releases/download/v$version/$name.zip"
    echo "$checksum  $cache/$name.zip" | sha256sum --check --quiet
fi
mkdir -p "$folder"
# Without the helpers for people who start it by hand.
unzip -qoj "$cache/$name.zip" -x '*.vbs' '*.bat' -d "$folder"
cp "$here/scrcpy-parts.txt" "$folder/THIRD-PARTY.txt"
