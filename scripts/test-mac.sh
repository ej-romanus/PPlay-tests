#!/usr/bin/env bash
# Tests the Mac app on this Mac. Its window stays off the screen, and it makes no sound.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[ -n "${PPLAY_TURN:-}" ] || exec "$HERE/turn.py" "$HERE/test-mac.sh" "$@"
cd "$HERE/.."
xcodebuild test -project PPlay.xcodeproj -scheme PPlay -destination platform=macOS \
    -derivedDataPath "${BUILD_DIR:-$HOME/Library/Caches/PPlay-build}" \
    -parallel-testing-enabled NO -retry-tests-on-failure -test-iterations 2 \
    -test-timeouts-enabled YES -default-test-execution-time-allowance 120
