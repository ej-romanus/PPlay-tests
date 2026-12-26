#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
FOLDER="$1"
SHOTS=scripts/demo/shots.sh
mkdir -p "$FOLDER" build/demo/films build/demo/pictures
xcodebuild build -quiet -project PPlay.xcodeproj -scheme PPlay -destination "generic/platform=iOS Simulator" ARCHS=arm64 \
    -derivedDataPath build/app -clonedSourcePackagesDirPath build/packages
APP="$(find build/app/Build/Products/Debug-iphonesimulator -maxdepth 1 -name '*.app' | head -1)"
serve() {
    [ -z "${SERVER:-}" ] || { kill "$SERVER"; wait "$SERVER" 2>/dev/null || true; }
    python3 scripts/demo/server.py "$@" >build/demo/server.log 2>&1 &
    SERVER=$!
    sleep 2
}
trap 'kill "${SERVER:-}" 2>/dev/null || true' EXIT
ready() {
    local id
    id="$(xcrun simctl list devices available | grep -F "    $1 (" | sed -nE 's/.*\(([0-9A-F-]{36})\).*/\1/p' | tail -1)"
    xcrun simctl bootstatus "$id" -b >&2
    xcrun simctl install "$id" "$APP"
    echo "$id"
}
PAGES="title/movie/tt9000002 title/movie/tt9000004 letterboxd films"
serve
id="$(ready "iPad Pro 11-inch (M5)")"
"$SHOTS" -t cinema -p home -w 12 -a "-letterboxd none -turn landscape" "$id" "$FOLDER/ipad"
"$SHOTS" -t "cinema daylight" -p "$PAGES" -w 5 -a "-letterboxd none -turn landscape" "$id" "$FOLDER/ipad"
"$SHOTS" -t cinema -p "title/movie/tt9000002" -w 5 -e upright -a "-letterboxd none" "$id" "$FOLDER/ipad"
xcrun simctl shutdown "$id"
serve --tall
id="$(ready "iPhone 17")"
"$SHOTS" -t cinema -p home -w 12 -a "-letterboxd none" "$id" "$FOLDER/iphone"
"$SHOTS" -t cinema -p "$PAGES" -w 5 -a "-letterboxd none" "$id" "$FOLDER/iphone"
"$SHOTS" -l -t cinema -p "$PAGES" -w 5 -a "-letterboxd none" "$id" "$FOLDER/iphone"
xcrun simctl shutdown "$id"
