#!/usr/bin/env bash
# Tests the C++ that prepares films for Apple's player. Needs only a C++ compiler, on a Mac or on Linux.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
OUT="$(mktemp -d)"
trap 'rm -rf "$OUT"' EXIT
running=()
for test in scripts/converter-tests/*.cpp; do
    name="$(basename "$test" .cpp)"
    { "${CXX:-c++}" -std=c++17 -O2 -Wall -IEngine -IEngine/Apple -isystem Packages/MPV/Headers "$test" -o "$OUT/$name" && "$OUT/$name"; } &
    running+=($!)
done
failed=0
for one in "${running[@]}"; do wait "$one" || failed=1; done
exit $failed
