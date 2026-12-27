#!/usr/bin/env bash
# Only for a look at the bar at the top. Never merge it.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
FOLDER="$1"; mkdir -p "$FOLDER" build/demo/films build/demo/pictures
[ "${2:-}" != iphone ] || { echo none >"$FOLDER/none.txt"; exit 0; }
swift scripts/demo/make-film.swift build/demo/films/film.mp4 110
xcodebuild build -quiet -project PPlay.xcodeproj -scheme PPlay -destination "generic/platform=iOS Simulator" ARCHS=arm64 \
    -derivedDataPath build/app -clonedSourcePackagesDirPath build/packages
APP="$(find build/app/Build/Products/Debug-iphonesimulator -maxdepth 1 -name '*.app' | head -1)"
python3 scripts/demo/server.py --faces --full >build/demo/server.log 2>&1 &
SERVER=$!; trap 'kill $SERVER 2>/dev/null || true' EXIT
for _ in {1..60}; do ! curl -fsS -o /dev/null http://127.0.0.1:7777/demo.json 2>/dev/null || break; sleep 1; done
id="$(xcrun simctl list devices available | grep -F "    iPad Pro 11-inch (M5) (" | sed -nE 's/.*\(([0-9A-F-]{36})\).*/\1/p' | tail -1)"
xcrun simctl bootstatus "$id" -b; xcrun simctl install "$id" "$APP"
xcrun devicectl device orientation set --device "$id" landscapeLeft; sleep 3
start() { xcrun simctl launch --terminate-running-process "$id" com.pplay.app -demo http://127.0.0.1:7777 -silent YES -Theme cinema "$@" >/dev/null; }
start -demoReset YES -show home; sleep 25
record() { xcrun simctl io "$id" recordVideo --codec h264 --force "$FOLDER/$1.mp4" & recorder=$!; sleep 3; }
finish() { kill -INT $recorder; wait $recorder || true; }
shot() { xcrun simctl io "$id" screenshot "$FOLDER/$1.png" 2>/dev/null || true; }
record leave
start -show play/series/tt9000001
sleep 9; shot 1-controls; sleep 11; shot 2-playing
xcrun simctl launch "$id" com.apple.Preferences >/dev/null; sleep 6; shot 3-away
xcrun simctl launch "$id" com.pplay.app >/dev/null; sleep 3; shot 4-back; sleep 9; shot 5-back-later
finish
record next
start -show play/series/tt9000001 -left 25
sleep 55; shot 6-next
finish
