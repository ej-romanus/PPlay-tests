#!/usr/bin/env bash
# Taps through the app in a simulator with the demo, on a Mac that nobody uses. Give it a folder for the pictures and for
# found.txt, what Apple's accessibility check says of each page, then "ipad" or "iphone", then the tests to run, or none for
# the usual ones. "page:search" among them checks that page, as "-show" calls it.
# PPLAY_SIMULATOR is the name of another simulator, for a Mac that is somebody's own. There, start it with scripts/turn.py.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
mkdir -p "${1:?Give it a folder}" build/demo/films build/demo/pictures
FOLDER="$(cd "$1" && pwd)" DEVICE="${2:-iphone}"
shift 2
only=() pages=""
for name in "$@"; do
    case "$name" in page:*) pages+=" ${name#page:}" ;; *) only+=("-only-testing:PPlayTaps/$name") ;; esac
done
# The pages that were asked for in every way, and otherwise all but the slow round with large words and on the side.
if [ -n "$pages" ]; then only+=(-only-testing:PPlayTaps/PagesTaps -only-testing:PPlayTaps/MorePagesTaps)
elif [ ${#only[@]} = 0 ]; then only+=(-skip-testing:PPlayTaps/MorePagesTaps -skip-testing:PPlayTaps/ReadingTaps); fi
if [ "$DEVICE" = ipad ]; then NAME="${PPLAY_SIMULATOR:-iPad Pro 11-inch (M5)}" MORE=(); else NAME="${PPLAY_SIMULATOR:-iPhone 17}" MORE=(--tall); fi

[ -e build/demo/films/film.mp4 ] || swift scripts/demo/make-film.swift build/demo/films/film.mp4 110
python3 scripts/demo/server.py --faces --full ${MORE[@]+"${MORE[@]}"} >build/demo/server.log 2>&1 &
SERVER=$!
python3 scripts/demo/server.py --guest --full --port 7778 ${MORE[@]+"${MORE[@]}"} >build/demo/guest.log 2>&1 &
GUEST=$!
trap 'kill "$SERVER" "$GUEST" 2>/dev/null || true' EXIT
for _ in {1..60}; do ! curl -fsS -o /dev/null http://127.0.0.1:7777/demo.json 2>/dev/null || break; sleep 1; done

code=0
[ -z "$pages" ] || export TEST_RUNNER_PPLAY_PAGES="${pages# }"
BUILD=(-quiet -project PPlay.xcodeproj -scheme PPlayTaps -destination "platform=iOS Simulator,name=$NAME"
    -derivedDataPath build/app -clonedSourcePackagesDirPath build/packages)
xcodebuild build-for-testing "${BUILD[@]}"
# The first start in a simulator that has just begun can take longer than a test waits for it.
xcrun simctl bootstatus "$NAME" -b >/dev/null || true
xcrun simctl install "$NAME" build/app/Build/Products/Debug-iphonesimulator/PPlay.app && xcrun simctl launch "$NAME" com.pplay.app -demo http://127.0.0.1:7777 -silent YES || true
sleep 20
xcrun simctl terminate "$NAME" com.pplay.app || true
TEST_RUNNER_PPLAY_TAPS="$FOLDER" xcodebuild test-without-building "${BUILD[@]}" \
    -resultBundlePath build/taps.xcresult ${only[@]+"${only[@]}"} -parallel-testing-enabled NO || code=$?
[ ! -d build/taps.xcresult ] || xcrun xcresulttool get test-results summary --path build/taps.xcresult | python3 -I -c '
import json, sys
found = json.load(sys.stdin)
for each in found.get("testFailures", []):
    print("RESULT failed:", each.get("testIdentifierString"), "|", each.get("failureText", "").replace("\n", " "))
print("RESULT", sys.argv[1], *(f"{key}={found.get(key)}" for key in ("result", "passedTests", "failedTests", "skippedTests")))' "$DEVICE taps"
python3 -I scripts/stopped.py || true
tail -400 /tmp/pplay-keys || true
exit $code
