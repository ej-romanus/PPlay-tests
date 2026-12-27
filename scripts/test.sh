#!/usr/bin/env bash
# Tests everything in PPlay but the Mac app: the app in a simulated iPad that never shows on the screen, the Go, Rust and C in
# Libraries/, and the C++ that prepares films. The Mac's owner sees and hears nothing. Needs an iOS simulator from Xcode.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[ -n "${PPLAY_TURN:-}" ] || exec "$HERE/turn.py" "$HERE/test.sh" "$@"
cd "$HERE/.."
BUILD="${BUILD_DIR:-$HOME/Library/Caches/PPlay-build}"
NAME="PPlay tests"

scripts/test-libraries.sh

# Its own, so that nothing of anyone's is in it, and the same one every time.
find_it() { xcrun simctl list devices available | sed -nE "s/^ +$NAME \(([0-9A-F-]{36})\).*/\1/p" | head -1; }
IPAD="$(find_it)"
if [ -z "$IPAD" ]; then
    KIND="$(xcrun simctl list devicetypes | sed -nE 's/^iPad Pro 11-inch.*\((com\.apple\.[^)]*)\)$/\1/p' | tail -1)"
    [ -n "$KIND" ] || { echo "Xcode has no simulated iPad" >&2; exit 1; }
    IPAD="$(xcrun simctl create "$NAME" "$KIND")"
fi
trap 'xcrun simctl shutdown "$IPAD" 2>/dev/null || true' EXIT
# Xcode gives it a minute to start, which is too little on a busy Mac. So it starts before, with a quarter of an hour at most.
perl -e 'alarm 900; exec @ARGV' xcrun simctl bootstatus "$IPAD" -b >/dev/null || echo "The simulated iPad is slow to start" >&2
# On a busy Mac a test can miss its time, so one that fails gets a second chance. One that hangs is ended.
xcodebuild test -project PPlay.xcodeproj -scheme PPlay -destination "platform=iOS Simulator,id=$IPAD" -derivedDataPath "$BUILD" \
    -parallel-testing-enabled NO -retry-tests-on-failure -test-iterations 2 \
    -test-timeouts-enabled YES -default-test-execution-time-allowance 120
