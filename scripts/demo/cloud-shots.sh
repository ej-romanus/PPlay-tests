#!/usr/bin/env bash
# Pictures of Home, the other pages and the player on an iPad and an iPhone, on a Mac that nobody uses, such as GitHub's. On your own Mac use
# shots.sh. Give it a folder for the pictures, and "ipad" or "iphone" for one of them alone. The mock-ups' artwork is in build/demo/pictures, or there is none.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
FOLDER="${1:?Give it a folder}" ONLY="${2:-}"
IPAD="${IPAD_NAME:-iPad Pro 11-inch (M5)}" IPHONE="${IPHONE_NAME:-iPhone 17}"
PLAY=play/series/tt9000001 SERIES=title/series/tt9000001 FILM=title/movie/tt9000004
SHOTS=scripts/demo/shots.sh

mkdir -p "$FOLDER" build/demo/films build/demo/pictures
[ -e build/demo/films/film.mp4 ] || swift scripts/demo/make-film.swift build/demo/films/film.mp4 110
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

# Gives the simulator's id, once it runs with the app on it.
ready() {
    local id
    id="$(xcrun simctl list devices available | grep -F "    $1 (" | sed -nE 's/.*\(([0-9A-F-]{36})\).*/\1/p' | tail -1)"
    [ -n "$id" ] || { echo "Xcode has no simulated $1" >&2; exit 1; }
    xcrun simctl bootstatus "$id" -b >&2
    xcrun simctl install "$id" "$APP"
    echo "$id"
}

# Holds the device in another way: portrait or landscapeLeft. An app can't turn a simulated iPad by itself.
turn() { xcrun devicectl device orientation set --device "$1" "$2" && sleep 3; }

# What there is to see of the player, for one way of holding the device.
player() {
    local id=$1 folder=$2 end=$3
    "$SHOTS" -t cinema -p "$PLAY" -w 3 -e "$end" "$id" "$folder"
    "$SHOTS" -t cinema -p "$PLAY" -a "-panel tracks" -e "$end-tracks" "$id" "$folder"
    "$SHOTS" -t cinema -p "$PLAY" -w 14 -a "-pause YES" -e "$end-paused" "$id" "$folder"
}

# The pages apart from Home, and how the titles' pages go on.
pages() {
    "$SHOTS" -t cinema -p "$SERIES $FILM library search discover calendar downloads settings addons homerows notices copy version" -w 5 "$1" "$2"
    "$SHOTS" -t cinema -p "$SERIES $FILM" -w 5 -a "-down 500" -e further "$1" "$2"
    "$SHOTS" -t cinema -p "$SERIES $FILM" -w 6 -a "-down 3000" -e furthest "$1" "$2"
}

if [ "$ONLY" != iphone ]; then
    serve --full
    id="$(ready "$IPAD")"
    turn "$id" landscapeLeft
    # The first start is the slowest.
    "$SHOTS" -t cinema -p home -w 12 "$id" "$FOLDER/ipad"
    player "$id" "$FOLDER/ipad" side
    "$SHOTS" -p "home $PLAY" -w 5 "$id" "$FOLDER/ipad"
    "$SHOTS" -t cinema -p "series films" -w 5 "$id" "$FOLDER/ipad"
    "$SHOTS" -t cinema -p home -w 12 -a "-down 1100" -e further "$id" "$FOLDER/ipad"
    "$SHOTS" -t cinema -p home -w 18 -a "-down 6000" -e furthest "$id" "$FOLDER/ipad"
    pages "$id" "$FOLDER/ipad"
    turn "$id" portrait
    "$SHOTS" -t cinema -p home -w 5 -e upright "$id" "$FOLDER/ipad"
    "$SHOTS" -t cinema -p "$SERIES $FILM" -w 5 -a "-down 500" -e upright "$id" "$FOLDER/ipad"
    player "$id" "$FOLDER/ipad" upright
    xcrun simctl shutdown "$id"
fi

if [ "$ONLY" != ipad ]; then
    serve --full --tall
    id="$(ready "$IPHONE")"
    "$SHOTS" -t cinema -p home -w 12 "$id" "$FOLDER/iphone"
    "$SHOTS" -p home -w 5 "$id" "$FOLDER/iphone"
    "$SHOTS" -t cinema -p "series films" -w 5 "$id" "$FOLDER/iphone"
    "$SHOTS" -t cinema -p home -w 16 -a "-down 3000" -e further "$id" "$FOLDER/iphone"
    pages "$id" "$FOLDER/iphone"
    player "$id" "$FOLDER/iphone" upright
    turn "$id" landscapeLeft
    player "$id" "$FOLDER/iphone" side
    xcrun simctl shutdown "$id"
fi
