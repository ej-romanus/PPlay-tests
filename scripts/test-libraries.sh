#!/usr/bin/env bash
# Tests everything that doesn't need Xcode: the Rust, Go and C in Libraries/, and the C++ that prepares films. Works on Linux
# too, so run it in the cloud and leave the Mac alone. There the five run at once, and on a Mac one after the other.
# With names, such as "core", only those.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
TOOLS="${PPLAY_TOOLS:-$HOME/Library/Caches/PPlay-tools}/env.sh"
[ ! -f "$TOOLS" ] || . "$TOOLS"
ROOT="$PWD"
. scripts/cargo-folder.sh
OUT="$(mktemp -d)"
trap 'rm -rf "$OUT"' EXIT

converter() { scripts/test-converter.sh; }
core() { cd Libraries/Core && cargo test --locked --quiet; }
atmos() { cd Libraries/Atmos && cargo test --locked --quiet; }
height() { Libraries/DTSX/test.sh; }
torrents() { cd Libraries/Torrents && go test ./...; }

PARTS=("$@")
[ $# -gt 0 ] || PARTS=(converter core atmos height torrents)
for part in "${PARTS[@]}"; do
    # A name that doesn't exist fails.
    ($part) >"$OUT/$part.txt" 2>&1 && touch "$OUT/$part.passed" &
    [ "$(uname)" != Darwin ] || wait
done
wait
failed=0
for part in "${PARTS[@]}"; do
    if [ -f "$OUT/$part.passed" ]; then
        echo "passed: $part"
    else
        failed=1
        echo "FAILED: $part"
        cat "$OUT/$part.txt"
    fi
done
exit $failed
