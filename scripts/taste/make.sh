#!/usr/bin/env bash
# Makes the table that PPlay's suggestions go by, App/Taste/. README.md beside this says from what. About 2 minutes, 12 GB of memory.
#   scripts/taste/make.sh          makes it anew
#   scripts/taste/make.sh measure  only measures how good suggestions are, once it was made
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
export TASTE_DATA="${TASTE_DATA:-/data}" PYTHONDONTWRITEBYTECODE=1
if [ "${1:-}" = measure ]; then
    for step in prof mix abl fo; do echo "== $step"; python3 $step.py; done
    exit
fi
mkdir -p "$TASTE_DATA/w/out"
for step in prep model gen run1 match build table; do echo "== $step"; python3 $step.py >"$TASTE_DATA/w/$step.log" || { tail -20 "$TASTE_DATA/w/$step.log"; exit 1; }; done
cp "$TASTE_DATA"/w/out/* ../../App/Taste/
