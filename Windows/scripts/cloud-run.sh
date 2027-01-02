#!/usr/bin/env bash
# Tests PPlay on a Windows computer of GitHub's and takes pictures of it. Lines that begin with RESULT are what scripts/cloud.sh shows.
#   Windows/scripts/cloud-run.sh <folder for the pictures> [crates]      all but the player's without any
set -uo pipefail
cd "$(dirname "$0")/../.."
shots=$1; shift; mkdir -p "$shots"; shots=$(cd "$shots" && pwd -W 2>/dev/null || pwd)
# The player's own parts need FFmpeg, which isn't here yet.
crates=${*:-pplay-base pplay-draw pplay-text pplay-soft pplay-d3d pplay-window pplay-ui pplay-logic pplay-pictures pplay-look pplay-app}
failed=0
fail() { echo "RESULT failed: $1"; failed=1; }
rustc --version
cd Windows
asked=(); for crate in $crates; do asked+=(-p "$crate"); done

if ! cargo test --no-run --message-format short "${asked[@]}" 2>&1 | tee build.log | grep -E '^(error|crates.*(error|warning))|Finished'; then fail "it doesn't build"; fi
grep -E '^error|: error' build.log | head -40 | sed 's/^/RESULT /'
cargo test --no-fail-fast "${asked[@]}" 2>&1 | tee test.log | grep -vE '\.\.\. ok$|^$|running 0'
grep -E '^test .*FAILED|panicked at' test.log | sort -u | sed 's/^/RESULT /'
echo "RESULT $(grep -E '^test result' test.log | awk '{ good += $4; bad += $6 } END { print good + 0 " tests passed, " bad + 0 " failed" }')"
grep -qE '^test .*FAILED|^error' test.log && failed=1

cargo build -p pplay-app 2>&1 | grep -E '^error|Finished'
app=target/debug/pplay.exe
if [ -e $app ]; then
    (cd .. && exec python scripts/demo/server.py --port 7777) >demo.log 2>&1 &
    server=$!
    for _ in $(seq 40); do curl -s -m 1 -o /dev/null http://127.0.0.1:7777/demo.json && break; sleep 0.5; done
    demo=(-demo http://127.0.0.1:7777 -demoReset YES -silent YES)
    # Drawn without a window.
    for page in account addons shop add settings calendar downloads appearance playback picture subtitles; do
        timeout 60 $app -shot "$shots/drawn" "${demo[@]}" -size 1280x800 -show $page -do "wait 4; shot $page" >"app-$page.log" 2>&1 || { fail "no picture of $page"; tail -20 "app-$page.log"; }
    done
    # In a window on the screen, drawn by Direct3D, here without a graphics card.
    powershell -NoProfile -Command "Set-DisplayResolution -Width 1920 -Height 1080 -Force" >/dev/null 2>&1
    for page in home addons add shop; do
        timeout 90 $app "${demo[@]}" -shots "$shots" -show $page -do "wait 6; shot window-$page; measure $page; roll -2000 2; measured; close" >"window-$page.log" 2>&1
        how=$?
        sed 's/^/  /' "window-$page.log" | tail -20
        if [ $how = 0 ]; then echo "RESULT the window with $page opened and closed; $(grep -E '^(first picture|home:|addons:|add:|shop:)' "window-$page.log" | cut -c1-200 | tr '\n' ' ')"; else fail "the window with $page ended with $how"; fi
    done
    kill $server 2>/dev/null
else fail "there is no pplay.exe"; fi
exit $failed
