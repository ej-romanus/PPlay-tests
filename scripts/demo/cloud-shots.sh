#!/usr/bin/env bash
# Pictures of Home, the other pages and the player on an iPad and an iPhone, on a Mac that nobody uses, such as GitHub's. On your own Mac use
# shots.sh. Give it a folder for the pictures, and "ipad" or "iphone" for one of them alone. WHAT=film leaves the pictures out, WHAT=bare only shows titles without artwork, WHAT=widgets the widgets, WHAT=pages the pages and the player without what moves, WHAT=panels every panel of the player, and WHAT=words the app in other languages. The mock-ups' artwork is in build/demo/pictures, or there is none.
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
    python3 scripts/demo/server.py --faces "$@" >build/demo/server.log 2>&1 &
    SERVER=$!
    # Python looks up the Mac's own name first, which can take a while.
    for _ in {1..60}; do
        ! curl -fsS -o /dev/null http://127.0.0.1:7777/demo.json 2>/dev/null || return 0
        sleep 1
    done
    echo "The demo server didn't start" >&2
    exit 1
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

# Films of what moves: a title's page that opens out of its card on Home and goes back into it, one that is pulled down, first a little and
# then until it closes, a poster that flies into the library, two thumbs that bring a row to Home, the large card there that is turned, the
# stack of titles, the reel, and the artwork of a page that is shown whole.
film() {
    record "$1" "$2/opening.mp4" tap/tt9000004
    record "$1" "$2/pull.mp4" pull/tt9000004
    record "$1" "$2/keep.mp4" keep/tt9000004
    record "$1" "$2/love.mp4" love/tt9000004
    record "$1" "$2/turn.mp4" turn
    record "$1" "$2/deck.mp4" deck
    record "$1" "$2/reel.mp4" reel
    record "$1" "$2/artwork.mp4" artwork/movie/tt9000004
}

record() {
    local recorder
    xcrun simctl io "$1" recordVideo --codec h264 --force "$2" &
    recorder=$!
    sleep 3
    xcrun simctl launch --terminate-running-process "$1" com.pplay.app -demo http://127.0.0.1:7777 -silent YES -Theme cinema -show "$3" >/dev/null
    sleep 20
    kill -INT "$recorder"
    wait "$recorder" || true
}

# The pages apart from Home, and how the titles' pages go on.
pages() {
    "$SHOTS" -t cinema -p "$SERIES $FILM library search discover calendar downloads settings appearance addons homerows widgets share link account notices copy version" -w 5 "$1" "$2"
    "$SHOTS" -t "cinema daylight" -p artwork/movie/tt9000004 -w 9 "$1" "$2"
    "$SHOTS" -t cinema -p "$SERIES $FILM" -w 5 -a "-down 500" -e further "$1" "$2"
    "$SHOTS" -t cinema -p "$SERIES $FILM" -w 6 -a "-down 3000" -e furthest "$1" "$2"
}

# What someone has watched, who has watched a lot.
past() {
    "$SHOTS" -t cinema -p "library offline" -w 9 -a "-down 400" "$1" "$2"
    "$SHOTS" -t cinema -p home -w 12 -a "-down 1100" -e coming "$1" "$2"
    "$SHOTS" -t cinema -p loading -w 7 "$1" "$2"
    serve --full --watched ${3:-}
    "$SHOTS" -t cinema -p past -w 9 "$1" "$2"
    # Of two months or more, so not in the first weeks of a year.
    "$SHOTS" -t cinema -p "year/0 year/1 year/2 year/3 year/4 year/5 year/6" -w 9 -a "-letterboxd none" "$1" "$2"
    "$SHOTS" -t "daylight ticket" -p "year/2 year/6" -w 9 "$1" "$2"
    "$SHOTS" -t cinema -p "$SERIES" -w 7 -a "-down 3000" -e faces "$1" "$2"
    "$SHOTS" -t cinema -p "person/Q900/Marit_Oduya search/night search/xylophone search/lighthouse search/highest_rated_metacritic_movie search/longest_films_ever list/9100 settings" -w 9 "$1" "$2"
    "$SHOTS" -t cinema -p "$FILM" -w 7 -a "-down 3000" -e order "$1" "$2"
    "$SHOTS" -t cinema -p "$FILM homerows" -w 7 "$1" "$2"
}

# The first launch, before any add-on has given an answer.
blank() {
    serve --guest --late 60 ${3:-}
    "$SHOTS" -t "cinema daylight" -p home -w 5 -a "-demoReset YES" -e blank "$1" "$2"
}

# Rows with wide and with square pictures.
shapes() {
    serve --full --shapes ${3:-}
    "$SHOTS" -t "cinema daylight" -p home -w 9 -a "-down 1100" -e shapes "$1" "$2"
}

# Titles that have no picture anywhere.
bare() {
    serve --full --bare ${3:-}
    "$SHOTS" -p home -w 12 "$1" "$2"
    "$SHOTS" -t cinema -p home -w 12 -a "-down 1100" -e further "$1" "$2"
    "$SHOTS" -t cinema -p "$SERIES title/movie/tt9000003 search/night library calendar past offline" -w 9 "$1" "$2"
    "$SHOTS" -t cinema -p "$SERIES" -w 7 -a "-down 500" -e further "$1" "$2"
    "$SHOTS" -t "ticket daylight" -p "library $SERIES" -w 7 "$1" "$2"
}
# The widgets' page, in every theme, and what else is about the account and friends.
if [ "${WHAT:-}" = widgets ]; then
    [ "$ONLY" != iphone ] || exit 0
    serve --full
    id="$(ready "$IPAD")"
    "$SHOTS" -t cinema -p home -w 25 "$id" "$FOLDER/ipad"
    "$SHOTS" -p widgets -w 9 "$id" "$FOLDER/ipad"
    "$SHOTS" -t cinema -p "share link downloads account settings add" -w 6 "$id" "$FOLDER/ipad"
    "$SHOTS" -t cinema -p "widgets share link account" -w 7 "$(ready "$IPHONE")" "$FOLDER/iphone"
    exit 0
fi

# The app in its other languages. German has the longest words, and Russian and Japanese have letters that the themes' fonts don't.
words() {
    local language
    serve --full ${3:-}
    # An iPad has more room, so its pictures are only of the longest words.
    for language in $([ "${2##*/}" = ipad ] && echo de || echo de ru ja); do
        "$SHOTS" -t cinema -w 6 -a "-AppleLanguages ($language)" -e "$language" \
            -p "home $SERIES $FILM library search discover calendar loading settings appearance playback homerows languages picture sound subtitles addons shop account share widgets add link notices version" "$1" "$2"
        "$SHOTS" -t cinema -w 5 -a "-AppleLanguages ($language) -down 600" -e "$language-further" -p "$FILM languages subtitles" "$1" "$2"
        "$SHOTS" -t cinema -w 5 -a "-AppleLanguages ($language) -panel tracks" -e "$language-tracks" -p "$PLAY" "$1" "$2"
        "$SHOTS" -t cinema -w 5 -a "-AppleLanguages ($language) -panel picture" -e "$language-panel" -p "$PLAY" "$1" "$2"
    done
    [ "${2##*/}" != ipad ] || return 0
    for language in es pt-BR fr it tr ko zh-Hans; do
        "$SHOTS" -t cinema -w 6 -a "-AppleLanguages ($language)" -e "$language" -p "home $SERIES library calendar settings subtitles" "$1" "$2"
    done
    "$SHOTS" -t "blackout daylight drivein ticket" -w 6 -a "-AppleLanguages (ru)" -e ru -p "home settings" "$1" "$2"
}
if [ "${WHAT:-}" = words ]; then
    if [ "$ONLY" != iphone ]; then id="$(ready "$IPAD")"; turn "$id" landscapeLeft; words "$id" "$FOLDER/ipad"; fi
    if [ "$ONLY" != ipad ]; then words "$(ready "$IPHONE")" "$FOLDER/iphone" --tall; fi
    exit 0
fi

# The queue of films, on its page, on Home, on a title's page and in the player.
queue() {
    serve --full ${3:-}
    "$SHOTS" -t cinema -p home -w 14 -a "-queue YES -down 400" "$1" "$2"
    "$SHOTS" -p queue -w 6 -a "-queue YES" "$1" "$2"
    "$SHOTS" -t cinema -p "$FILM" -w 6 -a "-queue YES" "$1" "$2"
    local panel
    for panel in more upNext addFilms; do "$SHOTS" -t cinema -p "$PLAY" -w 9 -a "-queue YES -panel $panel" -e "$panel" "$1" "$2"; done
}
# Every panel of the player, above the film.
panels() {
    local panel
    "$SHOTS" -t cinema -p "$PLAY" -w 3 -e "$3" "$1" "$2"
    # It goes with the controls.
    "$SHOTS" -t cinema -p "$PLAY" -w 3 -a "-panel speed" -e "$3-speed" "$1" "$2"
    for panel in tracks sound findSubtitles secondSubtitles timing moveSubtitles letters episodes more sleep picture morePicture colours glow shaders steps kept chapters moment upNext buttons; do
        "$SHOTS" -t cinema -p "$PLAY" -w 6 -a "-panel $panel" -e "$3-$panel" "$1" "$2"
    done
}
if [ "${WHAT:-}" = panels ]; then
    if [ "$ONLY" != iphone ]; then serve --full; id="$(ready "$IPAD")"; turn "$id" landscapeLeft; panels "$id" "$FOLDER/ipad" side; fi
    if [ "$ONLY" != ipad ]; then
        serve --full --tall
        id="$(ready "$IPHONE")"
        panels "$id" "$FOLDER/iphone" upright
        turn "$id" landscapeLeft
        panels "$id" "$FOLDER/iphone" side
    fi
    exit 0
fi
if [ "${WHAT:-}" = queue ]; then
    if [ "$ONLY" != iphone ]; then id="$(ready "$IPAD")"; turn "$id" landscapeLeft; queue "$id" "$FOLDER/ipad"; fi
    if [ "$ONLY" != ipad ]; then queue "$(ready "$IPHONE")" "$FOLDER/iphone" --tall; fi
    exit 0
fi
if [ "${WHAT:-}" = bare ]; then
    if [ "$ONLY" != iphone ]; then id="$(ready "$IPAD")"; turn "$id" landscapeLeft; bare "$id" "$FOLDER/ipad"; fi
    if [ "$ONLY" != ipad ]; then bare "$(ready "$IPHONE")" "$FOLDER/iphone" --tall; fi
    exit 0
fi

# What there is no time for after everything that moves.
if [ "${WHAT:-}" = pages ]; then
    if [ "$ONLY" = iphone ]; then serve --full --tall; id="$(ready "$IPHONE")"; else serve --full; id="$(ready "$IPAD")"; fi
    folder="$FOLDER/${ONLY:-ipad}"
    "$SHOTS" -t cinema -p home -w 12 "$id" "$folder"
    [ "$ONLY" = iphone ] || turn "$id" landscapeLeft
    pages "$id" "$folder"
    [ "$ONLY" != iphone ] || turn "$id" landscapeLeft
    player "$id" "$folder" side
    for panel in picture sound more episodes findSubtitles; do "$SHOTS" -t cinema -p "$PLAY" -a "-panel $panel" -e "side-$panel" "$id" "$folder"; done
    [ "$ONLY" != iphone ] || turn "$id" portrait
    blank "$id" "$folder" $([ "$ONLY" != iphone ] || echo --tall)
    exit 0
fi

if [ "$ONLY" != iphone ]; then
    serve --full
    id="$(ready "$IPAD")"
    turn "$id" landscapeLeft
    # The first start is the slowest.
    "$SHOTS" -t cinema -p home -w 12 "$id" "$FOLDER/ipad"
    film "$id" "$FOLDER/ipad"
    turn "$id" portrait
    # What a pointer gets that rests on a poster.
    "$SHOTS" -t cinema -p rest/tt9000002 -w 14 "$id" "$FOLDER/ipad"
    turn "$id" landscapeLeft
    past "$id" "$FOLDER/ipad"
    [ "${WHAT:-}" != film ] || exit 0
    serve --full
    player "$id" "$FOLDER/ipad" side
    "$SHOTS" -p "home $PLAY" -w 5 "$id" "$FOLDER/ipad"
    "$SHOTS" -t cinema -p "series films" -w 5 "$id" "$FOLDER/ipad"
    "$SHOTS" -t cinema -p home -w 12 -a "-down 1100" -e further "$id" "$FOLDER/ipad"
    "$SHOTS" -t cinema -p home -w 18 -a "-down 6000" -e furthest "$id" "$FOLDER/ipad"
    pages "$id" "$FOLDER/ipad"
    blank "$id" "$FOLDER/ipad"
    shapes "$id" "$FOLDER/ipad"
    turn "$id" portrait
    serve --full
    "$SHOTS" -t cinema -p home -w 5 -e upright "$id" "$FOLDER/ipad"
    "$SHOTS" -t cinema -p "$SERIES $FILM" -w 5 -a "-down 500" -e upright "$id" "$FOLDER/ipad"
    player "$id" "$FOLDER/ipad" upright
    xcrun simctl shutdown "$id"
fi

if [ "$ONLY" != ipad ]; then
    serve --full --tall
    id="$(ready "$IPHONE")"
    "$SHOTS" -t cinema -p home -w 12 "$id" "$FOLDER/iphone"
    # What is above the menu of a poster that is held.
    "$SHOTS" -t "cinema daylight" -p held/tt9000002 -w 9 "$id" "$FOLDER/iphone"
    film "$id" "$FOLDER/iphone"
    past "$id" "$FOLDER/iphone" --tall
    [ "${WHAT:-}" != film ] || exit 0
    serve --full --tall
    "$SHOTS" -p home -w 5 "$id" "$FOLDER/iphone"
    "$SHOTS" -t cinema -p "series films" -w 5 "$id" "$FOLDER/iphone"
    "$SHOTS" -t cinema -p home -w 16 -a "-down 3000" -e further "$id" "$FOLDER/iphone"
    pages "$id" "$FOLDER/iphone"
    player "$id" "$FOLDER/iphone" upright
    turn "$id" landscapeLeft
    player "$id" "$FOLDER/iphone" side
    turn "$id" portrait
    blank "$id" "$FOLDER/iphone" --tall
    shapes "$id" "$FOLDER/iphone" --tall
    xcrun simctl shutdown "$id"
fi
