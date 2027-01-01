#!/usr/bin/env bash
# Builds the calls in dtsx.h into one file, with the part of FFmpeg that they need: its DTS decoder and heights.patch.
#   build.sh <file.o> [<target> <SDK>]      for this computer when there is no target
# FFmpeg is built once for each target and kept in $PPLAY_TOOLS, or else ~/Library/Caches/PPlay-tools.
set -euo pipefail
FFMPEG=9.1
SUM=0ac7c9b9806b58eda00a528dcba316a2f33d291d949438900efa811d04b051bd
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
OUT="$1" TARGET="${2:-}" SDK="${3:-}"
KEPT="${PPLAY_TOOLS:-$HOME/Library/Caches/PPlay-tools}/dtsx"

stop() { echo "error: $1" >&2; exit 1; }
sum() { if command -v shasum >/dev/null; then shasum -a 256 "$@"; else sha256sum "$@"; fi | cut -d' ' -f1; }

# The compiler finds the SDK by this, whatever is in its path.
unset SDKROOT
for_here=(clang)
if [ -n "$TARGET" ]; then
    compile=(env "SDKROOT=$SDK" "$(xcrun --find clang)" -target "$TARGET")
    system=(--enable-cross-compile --target-os=darwin "--arch=${TARGET%%-*}")
else
    command -v clang >/dev/null || for_here=(cc)
    compile=("${for_here[@]}")
    system=("--cc=${for_here[0]}")
fi

built="$KEPT/$FFMPEG-$(cat "$HERE/build.sh" "$HERE/heights.patch" | sum | cut -c1-12)-${TARGET:-$(uname -s)-$(uname -m)}"
if [ ! -f "$built/lib/libavcodec.a" ]; then
    mkdir -p "$KEPT"
    work=$(mktemp -d "$KEPT/new.XXXXXX")
    trap 'rm -rf "$work"' EXIT
    archive="$KEPT/ffmpeg-$FFMPEG.tar.gz"
    if [ ! -f "$archive" ]; then
        curl -fsSL --retry 3 -o "$work/archive" "https://github.com/FFmpeg/FFmpeg/archive/refs/tags/n$FFMPEG.tar.gz" || stop "Couldn't get FFmpeg"
        [ "$(sum "$work/archive")" = "$SUM" ] || stop "That isn't the FFmpeg that was expected"
        mv "$work/archive" "$archive"
    fi
    tar -xzf "$archive" -C "$work"
    cd "$work/FFmpeg-n$FFMPEG"
    patch -s -p1 < "$HERE/heights.patch"
    if [ -n "$TARGET" ]; then
        # FFmpeg takes a compiler apart at every space, so where its SDK is stands in a file. The second one is for what runs on this Mac.
        clang="$(xcrun --find clang)"
        printf '#!/bin/sh\nSDKROOT="%s" exec "%s" -target %s "$@"\n' "$SDK" "$clang" "$TARGET" > "$work/cc"
        printf '#!/bin/sh\nunset IPHONEOS_DEPLOYMENT_TARGET\nSDKROOT="%s" exec "%s" "$@"\n' "$(xcrun --sdk macosx --show-sdk-path)" "$clang" > "$work/host-cc"
        chmod +x "$work/cc" "$work/host-cc"
        system+=("--cc=$work/cc" "--host-cc=$work/host-cc")
    fi
    ./configure --prefix="$work/built" "${system[@]}" --enable-pic --disable-everything --enable-decoder=dca \
        --disable-autodetect --disable-programs --disable-doc --disable-debug --disable-network --disable-x86asm \
        --disable-avdevice --disable-avformat --disable-avfilter --disable-swscale --disable-swresample >"$work/log" 2>&1 \
        && make -j4 install >>"$work/log" 2>&1 || { tail -20 "$work/log" ffbuild/config.log >&2; stop "FFmpeg doesn't build"; }
    cd "$HERE"
    rm -rf "$built"
    mv "$work/built" "$built"
fi

mkdir -p "$(dirname "$OUT")"
"${compile[@]}" -std=c11 -O2 -Wall -fPIC -I"$built/include" -c "$HERE/dtsx.c" -o "$OUT.part"
# mpv brings an FFmpeg of its own, so nothing of this one may be seen from outside.
if [ "$(uname -s)" = Darwin ]; then
    "${compile[@]}" -r -nostdlib -Wl,-exported_symbol,'_smpv_dtsx_*' "$OUT.part" "$built/lib/libavcodec.a" "$built/lib/libavutil.a" -o "$OUT"
else
    "${compile[@]}" -r -nostdlib "$OUT.part" "$built/lib/libavcodec.a" "$built/lib/libavutil.a" -o "$OUT"
fi
rm -f "$OUT.part"
