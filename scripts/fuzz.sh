#!/usr/bin/env bash
# Hands the C++ that reads films millions of damaged ones, and stops at the first that it would read or count wrongly with.
# Needs clang with libFuzzer: on Linux "apt install clang libclang-rt-dev", on a Mac the one from Homebrew's llvm.
#   scripts/fuzz.sh 600                for ten minutes
#   scripts/fuzz.sh 0 <file>           once more with what it found, which it leaves in the folder that it names
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
SECONDS_LONG="${1:-60}"
OUT="${TMPDIR:-/tmp}/pplay-fuzz"
mkdir -p "$OUT/films"
"${CLANG:-clang++}" -std=c++17 -g -O1 -fsanitize=fuzzer,address,undefined,float-cast-overflow -fno-sanitize-recover=all \
    -IEngine -IEngine/Apple -isystem Packages/MPV/Headers scripts/fuzz/films.cpp -o "$OUT/run"
[ -z "${2:-}" ] || exec "$OUT/run" "$2"
"$OUT/run" -max_total_time="$SECONDS_LONG" -timeout=5 -max_len=70000 -artifact_prefix="$OUT/found-" "$OUT/films" >"$OUT/log" 2>&1 || {
    grep -A9 -E 'ERROR|runtime error' "$OUT/log" | head -30
    grep -h 'found-' "$OUT/log" >&2
    exit 1
}
echo "Nothing found: $(tail -n 1 "$OUT/log")"
