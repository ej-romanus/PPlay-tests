#!/bin/bash
# Checks and times how weak waves of light are held back (PPTruer.h). Takes a few seconds and opens nothing.
# What it says of the time only counts while nothing else runs: scripts/turn.py --alone scripts/timing/truer.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
xcrun clang++ -std=c++20 -O2 -DDEBUG=1 -fobjc-arc -I Engine/Apple/Shaders Engine/Apple/Shaders/PPTruer.mm scripts/timing/truer.mm -o "$work/run" -framework Foundation -framework Metal -framework CoreGraphics
"$work/run"
