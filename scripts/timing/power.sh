#!/bin/bash
# How much power a film takes with what PPlay draws, chip by chip, here and in another commit where one is given. A window in front of all others shows the film for that long, so it waits until nobody uses this Mac and ends when somebody does.
#     scripts/turn.py --alone scripts/timing/power.sh [-c <commit>] <seconds> <film> <way> [<way> ...]
# The ways are in power.mm. ROUNDS: how often all of them take turns. PARTS=1: at an iPad's pace, one refresh of the screen for each picture. Only what is apart between them counts, and only while nothing else runs.
set -euo pipefail
cd "$(dirname "$0")/../.."
other=
[ "${1:-}" = -c ] && { other=$2; shift 2; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
build() {
    local from=$1 name=$2 app="$work/$2.app/Contents"
    mkdir -p "$app/MacOS" "$app/Resources"
    cp -R "$from/Resources/mpv" "$app/Resources/mpv"
    xcrun clang++ -std=gnu++20 -O2 -fobjc-arc -I Packages/MPV/Headers -I "$from/Engine" -I "$from/Engine/Apple/Shaders" scripts/timing/power.mm \
        $(ls "$from"/Engine/Apple/Shaders/*.mm "$from"/Engine/Apple/Shaders/*.cpp | grep -vE 'PPSecondDecoder|ShaderReader') -o "$app/MacOS/$name" \
        -framework AppKit -framework AVFoundation -framework Metal -framework MetalFX -framework CoreML -framework CoreVideo -framework CoreMedia \
        -framework VideoToolbox -framework Accelerate -framework QuartzCore -framework CoreGraphics -framework IOSurface -framework IOKit
}
build . now
if [ -n "$other" ]; then
    mkdir "$work/source"
    git archive "$other" Engine Resources/mpv | tar -x -C "$work/source"
    build "$work/source" before
fi
for version in ${other:+before} now; do
    echo "$version"
    "$work/$version.app/Contents/MacOS/$version" "$work/$version.app/Contents/Resources" "$@"
done
