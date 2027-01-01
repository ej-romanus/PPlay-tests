#!/usr/bin/env bash
# Takes a picture of every page in every theme from a simulator, with the demo server's titles. README.md beside this file
# says more. In short, in the repository's folder:
#
#   swift scripts/demo/make-film.swift build/demo/films/film.mp4 110         once: a silent film, for the player's page
#   python3 scripts/demo/server.py --pictures <folder> --tall                in another window
#   scripts/demo/shots.sh <simulator id> <folder>
#
# The film is that long because the demo carries on 88 minutes into one of its titles.
set -euo pipefail

APP=com.pplay.app
SERIES=tt9000001            # Kestrel Station
FILM=tt9000004              # Nine Floors Down
THEMES="cinema blackout daylight drivein ticket"
PAGES="home title/series/$SERIES title/movie/$FILM sources/series/$SERIES library search search/night discover calendar downloads settings appearance picture sound subtitles addons shop account play/series/$SERIES"
SERVER=http://127.0.0.1:7777
WAIT=4
LARGE=no
MORE=()
END=

usage() {
    cat <<END
How to use this: scripts/demo/shots.sh [options] <simulator id> <folder>
  -t <theme>     only this theme: $THEMES
  -p <page>      only this page, such as home or title/movie/$FILM
  -l             with very large text, as <theme>-<page>-large.png
  -w <seconds>   how long a page gets before its picture is taken, instead of $WAIT
  -a <words>     arguments for the app, such as "-turn landscape -panel tracks"
  -e <end>       at the end of the pictures' names
  -d <address>   the demo server, instead of $SERVER
The simulator has to be booted with the app on it. Turn it first for pictures on its side.
"xcrun simctl list devices booted" shows the id.
END
}

stop() { echo "$1" >&2; exit 1; }

while getopts "t:p:lw:a:e:d:h" option; do
    case $option in
    t) THEMES=$OPTARG ;;
    p) PAGES=$OPTARG ;;
    l) LARGE=yes ;;
    w) WAIT=$OPTARG ;;
    a) read -ra MORE <<<"$OPTARG" ;;
    e) END=-$OPTARG ;;
    d) SERVER=${OPTARG%/} ;;
    h) usage; exit ;;
    *) usage >&2; exit 1 ;;
    esac
done
shift $((OPTIND - 1))
[ $# = 2 ] || { usage >&2; exit 1; }
PHONE=$1 FOLDER=$2
for theme in $THEMES; do
    case $theme in cinema | blackout | daylight | drivein | ticket) ;; *) stop "There is no theme $theme" ;; esac
done

curl -fsS -o /dev/null "$SERVER/demo.json" || stop "The demo server doesn't answer at $SERVER. Start scripts/demo/server.py first."
xcrun simctl get_app_container "$PHONE" "$APP" >/dev/null || stop "$APP is not on that simulator, or it is not booted."
mkdir -p "$FOLDER"

start() { xcrun simctl launch --terminate-running-process "$PHONE" "$APP" -demo "$SERVER" -silent YES ${MORE[@]+"${MORE[@]}"} "$@" >/dev/null; }

SIZE=
finish() {
    [ -z "$SIZE" ] || xcrun simctl ui "$PHONE" content_size "$SIZE" || true
    xcrun simctl status_bar "$PHONE" clear || true
    xcrun simctl terminate "$PHONE" "$APP" 2>/dev/null || true
}
trap finish EXIT

xcrun simctl status_bar "$PHONE" override --time 9:41 --dataNetwork wifi --wifiMode active --wifiBars 3 \
    --cellularMode notSupported --batteryState discharging --batteryLevel 80
if [ $LARGE = yes ]; then
    SIZE=$(xcrun simctl ui "$PHONE" content_size)
    xcrun simctl ui "$PHONE" content_size accessibility-extra-large
    END=$END-large
fi

for theme in $THEMES; do
    # Signs in afresh, so that every theme shows the same places in the same films. The pages after it open signed in.
    start -demoReset YES -Theme "$theme" -show home
    sleep "$WAIT"
    for page in $PAGES; do
        start -Theme "$theme" -show "$page"
        case $page in
        play/*) sleep $((WAIT + 4)) ;;          # finding a source comes first
        *) sleep "$WAIT" ;;
        esac
        picture="$FOLDER/$theme-$(echo "$page" | tr / -)$END.png"
        xcrun simctl io "$PHONE" screenshot "$picture" 2>/dev/null || stop "No picture of $page came out."
        echo "$(date +%T) $picture"
    done
done
