#!/usr/bin/env bash
# Tests the library on this computer, a Mac or one with Linux. With a DTS track by itself as argument, what
# `ffmpeg -i film.mkv -map 0:a:0 -c copy track.dts` writes, it says how loud each speaker is instead.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
"$HERE/build.sh" "$WORK/dtsx.o"
"${CC:-cc}" -std=c11 -O2 -Wall "$HERE/tests/test.c" "$WORK/dtsx.o" -lm -lpthread -o "$WORK/test"
"$WORK/test" "$@"
