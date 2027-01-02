#!/bin/bash
# Times how HDR films in 4K are made smaller, as it is here and as it is in another commit (main unless one is given). Takes half a minute.
# What it says only counts while nothing else runs: scripts/turn.py --alone scripts/timing/smaller.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
other=${1:-origin/main}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/before" "$work/now"
for file in PPSmaller.h PPSmaller.mm PPSizing.h PPFrameTextures.h PPFrameTextures.mm; do
    git show "$other:Engine/Apple/Shaders/$file" > "$work/before/$file"
    cp "Engine/Apple/Shaders/$file" "$work/now/$file"
done
# Newer than some of the versions that this may be asked for.
for file in PPStrips.h PPFollower.h PPFollower.mm PPTruer.h PPTruer.mm; do
    git show "$other:Engine/Apple/Shaders/$file" > "$work/before/$file" 2>/dev/null || true
    cp "Engine/Apple/Shaders/$file" "$work/now/"
done
for version in before now; do
    xcrun clang++ -std=c++20 -O2 -DDEBUG=1 -fobjc-arc -I "$work/$version" "$work/$version"/*.mm scripts/timing/smaller.mm -o "$work/$version/run" \
        -framework Foundation -framework Metal -framework CoreVideo -framework QuartzCore -framework CoreGraphics -framework IOSurface
done
echo "$other"; "$work/before/run" "$work/before.dots"
echo "now"; "$work/now/run" "$work/now.dots" "$work/before.dots"
