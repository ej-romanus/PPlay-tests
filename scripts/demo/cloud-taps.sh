#!/usr/bin/env bash
# Taps through the app in a simulator with the demo, on a Mac that nobody uses. Give it a folder for the pictures and for
# found.txt, what Apple's accessibility check says of each page, then "ipad" or "iphone", then the tests to run, or none for all.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
mkdir -p "${1:?Give it a folder}" build/demo/films build/demo/pictures
FOLDER="$(cd "$1" && pwd)" DEVICE="${2:-iphone}"
shift 2
only=()
for name in "$@"; do only+=("-only-testing:PPlayTaps/$name"); done
if [ "$DEVICE" = ipad ]; then NAME="iPad Pro 11-inch (M5)" MORE=(); else NAME="iPhone 17" MORE=(--tall); fi

[ -e build/demo/films/film.mp4 ] || swift scripts/demo/make-film.swift build/demo/films/film.mp4 110
python3 scripts/demo/server.py --faces --full ${MORE[@]+"${MORE[@]}"} >build/demo/server.log 2>&1 &
SERVER=$!
trap 'kill "$SERVER" 2>/dev/null || true' EXIT
for _ in {1..60}; do ! curl -fsS -o /dev/null http://127.0.0.1:7777/demo.json 2>/dev/null || break; sleep 1; done

code=0
TEST_RUNNER_PPLAY_TAPS="$FOLDER" xcodebuild test -quiet -project PPlay.xcodeproj -scheme PPlayTaps \
    -destination "platform=iOS Simulator,name=$NAME" -derivedDataPath build/app -clonedSourcePackagesDirPath build/packages \
    -resultBundlePath build/taps.xcresult ${only[@]+"${only[@]}"} -parallel-testing-enabled NO || code=$?
[ ! -d build/taps.xcresult ] || xcrun xcresulttool get test-results summary --path build/taps.xcresult | python3 -I -c '
import json, sys
found = json.load(sys.stdin)
for each in found.get("testFailures", []):
    print("RESULT failed:", each.get("testIdentifierString"), "|", each.get("failureText", "").replace("\n", " "))
print("RESULT", sys.argv[1], *(f"{key}={found.get(key)}" for key in ("result", "passedTests", "failedTests", "skippedTests")))' "$DEVICE taps"
exit $code
