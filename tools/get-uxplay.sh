#!/usr/bin/env bash
# Builds UxPlay for Windows, which Screen Mirroring starts for iPhones, and puts it into a folder
# with everything it needs, its licences and its source code.
# Usage: get-uxplay.sh FOLDER CACHE_FOLDER
# Needs: gcc-mingw-w64-x86-64, nasm, cmake, ninja-build, pkg-config, zstd, curl, git, and
# pip install ziglang==0.13.0.
#
# UxPlay and FFmpeg are built here from their own source. The other libraries come from MSYS2,
# with the checksums in uxplay-packages.txt. FFmpeg has only the formats that an iPhone sends,
# because the one of MSYS2 needs more than a gigabyte.
set -euo pipefail

commit=026f9ba0a59d41002958e32f594c50d4be12c687
ffmpeg=9.1
ffmpeg_checksum=1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433

here="$(cd "$(dirname "$0")" && pwd)"
folder="$(realpath -m "$1")"
cache="$(realpath -m "$2")/uxplay"
stamp="$(cat "$0" "$here"/uxplay-*.txt | sha256sum | cut -d' ' -f1)"
ready="$cache/ready-$stamp"

fetch() { # CHECKSUM FILE ADDRESS
    if ! echo "$1  $cache/$2" | sha256sum --check --status 2>/dev/null; then
        curl -sSfL --retry 3 -o "$cache/$2" "$3"
        echo "$1  $cache/$2" | sha256sum --check --quiet
    fi
}

build_ffmpeg() {
    fetch "$ffmpeg_checksum" "ffmpeg-$ffmpeg.tar.xz" "https://ffmpeg.org/releases/ffmpeg-$ffmpeg.tar.xz"
    tar -xf "$cache/ffmpeg-$ffmpeg.tar.xz" -C "$work"
    mkdir "$work/ffmpeg"
    cd "$work/ffmpeg"
    "$work/ffmpeg-$ffmpeg/configure" --prefix="$work/ffmpeg-out" --arch=x86_64 --target-os=mingw32 \
        --cross-prefix=x86_64-w64-mingw32- --enable-shared --disable-static --disable-programs \
        --disable-doc --disable-everything --disable-autodetect --disable-network --disable-swscale \
        --disable-avdevice --enable-w32threads --enable-decoder=aac,alac,h264,hevc \
        --enable-parser=aac,h264,hevc --extra-ldflags=-static-libgcc > configure.log
    make -j"$(nproc)" > make.log 2>&1
    make install > /dev/null 2>&1
    cd "$work"
}

build_uxplay() {
    git init -q "$work/UxPlay"
    git -C "$work/UxPlay" fetch -q --depth 1 https://github.com/FDH2/UxPlay "$commit"
    git -C "$work/UxPlay" checkout -q FETCH_HEAD
    [[ "$(git -C "$work/UxPlay" rev-parse HEAD)" == "$commit" ]]

    # Zig, because it uses the same C library as the packages of MSYS2.
    mkdir "$work/bin" "$work/include" "$work/lib" "$work/build"
    for tool in cc c++ ar ranlib; do
        target=""
        if [[ $tool == c* ]]; then target="-target x86_64-windows-gnu"; fi
        printf '#!/bin/sh\nexec python3 -m ziglang %s %s "$@"\n' "$tool" "$target" > "$work/bin/$tool"
        chmod +x "$work/bin/$tool"
    done
    cp "$root"/include/{pthread*,sched,semaphore}.h "$work/include"
    # Names of files have no upper and lower case on Windows.
    echo '#include <windows.h>' > "$work/include/Windows.h"
    echo '#include <wincrypt.h>' > "$work/include/Wincrypt.h"
    cp "$root/lib/libwinpthread.dll.a" "$work/lib/libpthread.a"

    export PKG_CONFIG_LIBDIR="$root/lib/pkgconfig:$root/share/pkgconfig"
    export PKG_CONFIG_SYSROOT_DIR="$work/root"
    export CFLAGS="-I$work/include"
    cmake -G Ninja -S "$work/UxPlay" -B "$work/build" -DCMAKE_BUILD_TYPE=Release \
        -DNO_MARCH_NATIVE=ON -DCMAKE_SYSTEM_NAME=Windows -DCMAKE_SYSTEM_PROCESSOR=AMD64 \
        -DCMAKE_C_COMPILER="$work/bin/cc" -DCMAKE_CXX_COMPILER="$work/bin/c++" \
        -DCMAKE_AR="$work/bin/ar" -DCMAKE_RANLIB="$work/bin/ranlib" \
        -DCMAKE_FIND_ROOT_PATH="$root" -DCMAKE_FIND_ROOT_PATH_MODE_PROGRAM=NEVER \
        -DCMAKE_FIND_ROOT_PATH_MODE_LIBRARY=ONLY -DCMAKE_FIND_ROOT_PATH_MODE_INCLUDE=ONLY \
        -DOPENSSL_ROOT_DIR="$root" -DCMAKE_C_FLAGS="-I$work/include" \
        -DCMAKE_CXX_FLAGS="-I$work/include" -DCMAKE_EXE_LINKER_FLAGS="-s -L$work/lib" \
        -DCMAKE_C_STANDARD_LIBRARIES="$root/lib/libwinpthread.dll.a" \
        -DCMAKE_CXX_STANDARD_LIBRARIES="$root/lib/libwinpthread.dll.a -lws2_32 -liphlpapi" \
        > "$work/cmake.log" 2>&1
    ninja -C "$work/build" > "$work/ninja.log" 2>&1
}

# Every library that a file asks for has to be there, or belong to Windows.
check_complete() {
    local system='^(api-ms-|ext-ms-|advapi32|avrt|bcrypt|combase|crypt32|d2d1|d3d1[12]|d3dcompiler_47|dcomp|dnsapi|dsound|dwmapi|dwrite|dxgi|gdi32|iphlpapi|kernel32|mmdevapi|msvcrt|ntdll|ole32|oleaut32|propsys|runtimeobject|secur32|setupapi|shell32|shlwapi|ucrtbase|user32|uuid|version|winmm|ws2_32|wsock32)'
    local missing=0 file name
    while read -r file name; do
        if [[ ! -e "$new/$name" && ! "${name,,}" =~ $system ]]; then
            echo "$file needs $name, which is missing" >&2
            missing=1
        fi
    done < <(find "$new" -name '*.dll' -o -name '*.exe' | while read -r path; do
        x86_64-w64-mingw32-objdump -p "$path" | sed -n "s|.*DLL Name: |${path##*/} |p"
    done)
    return "$missing"
}

if [[ ! -d "$ready" ]]; then
    mkdir -p "$cache"
    work="$(mktemp -d "$cache/work.XXXXXX")"
    root="$work/root/ucrt64" new="$work/new"
    mkdir -p "$work/root" "$new/lib/gstreamer-1.0" "$new/source"
    while read -r checksum name; do
        fetch "$checksum" "$name" "https://repo.msys2.org/mingw/ucrt64/$name"
        zstd -dcq "$cache/$name" | tar -x -C "$work/root"
    done < "$here/uxplay-packages.txt"
    build_ffmpeg
    build_uxplay
    cp "$work/build/uxplay.exe" "$work"/ffmpeg-out/bin/*.dll "$new"
    while read -r name; do
        if [[ -e "$root/lib/gstreamer-1.0/$name" ]]; then
            cp "$root/lib/gstreamer-1.0/$name" "$new/lib/gstreamer-1.0"
        else
            cp "$root/bin/$name" "$new"
        fi
    done < "$here/uxplay-files.txt"
    check_complete
    cp "$work/UxPlay/LICENSE" "$new/LICENSE.txt"
    {
        cat "$here/uxplay-parts.txt"
        for file in "$root"/share/licenses/{gettext-runtime,glib2,libffi,libiconv,libwinpthread,openssl,orc,pcre2,zlib}/*; do
            [[ -f "$file" ]] || continue
            printf '\n%s\n\n%s\n\n' "$(printf '=%.0s' {1..80})" "$(basename "$(dirname "$file")")"
            cat "$file"
        done
    } > "$new/THIRD-PARTY.txt"
    # The GPL asks for the source of exactly this program.
    git -C "$work/UxPlay" archive --format=tar.gz --prefix=UxPlay/ -o "$new/source/UxPlay.tar.gz" "$commit"
    cp "$here/get-uxplay.sh" "$here"/uxplay-*.txt "$new/source"
    mv "$new" "$ready"
    rm -rf "$work"
fi
mkdir -p "$folder"
cp -r "$ready/." "$folder"
