#!/usr/bin/env bash
# Tests everything in PPlay but the Mac app: the app in a simulated iPad that never shows on the screen, the Go, Rust and C in
# Libraries/, and the C++ that prepares films. The Mac's owner sees and hears nothing. Needs an iOS simulator from Xcode.
# As much as possible runs at the same time. What measures speed isn't among it: that is AnimeSpeedTests, which run only by hand.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[ -n "${PPLAY_TURN:-}" ] || exec "$HERE/turn.py" "$HERE/test.sh" "$@"
cd "$HERE/.."
BUILD="${BUILD_DIR:-$HOME/Library/Caches/PPlay-build}"
# What each part says goes here while it runs.
OUT="$BUILD-said" PADS=()
rm -rf "$OUT"
mkdir -p "$OUT"
# With what its jobs started, when it ends early.
end() { local each; for each in $(pgrep -P "$1"); do end "$each"; done; kill "$1" 2>/dev/null || true; }
trap 'for job in $(jobs -p); do end "$job"; done; for pad in ${PADS[@]+"${PADS[@]}"}; do xcrun simctl shutdown "$pad" 2>/dev/null || true; done' EXIT

# Its own, so that nothing of anyone's is in them, and the same ones every time. Automatic updates don't wait
# for a turn, so they have others, which nobody else shuts down.
MINE="${PPLAY_PADS:-PPlay}"
find_it() { xcrun simctl list devices available | sed -nE "s/^ +$1 \(([0-9A-F-]{36})\).*/\1/p" | head -1; }
for name in "$MINE tests" "$MINE films"; do
    pad="$(find_it "$name")"
    if [ -z "$pad" ]; then
        KIND="$(xcrun simctl list devicetypes | sed -nE 's/^iPad Pro 11-inch.*\((com\.apple\.[^)]*)\)$/\1/p' | tail -1)"
        [ -n "$KIND" ] || { echo "Xcode has no simulated iPad" >&2; exit 1; }
        pad="$(xcrun simctl create "$name" "$KIND")"
    fi
    PADS+=("$pad")
    # Xcode gives it a minute to start, which is too little on a busy Mac. So it starts before, with a quarter of an hour at most.
    perl -e 'alarm 900; exec @ARGV' xcrun simctl bootstatus "$pad" -b >/dev/null 2>&1 &
done
scripts/test-libraries.sh >"$OUT/libraries.txt" 2>&1 && touch "$OUT/libraries.passed" &

rm -f "$BUILD"/Build/Products/*.xctestrun
xcodebuild build-for-testing -project PPlay.xcodeproj -scheme PPlay -destination "platform=iOS Simulator,id=${PADS[0]}" -derivedDataPath "$BUILD"
wait
PLAN="$(ls "$BUILD"/Build/Products/*.xctestrun)"
# scripts/update.py waits for this before it builds the app beside the tests: two that compile at once only slow each other down.
touch "$OUT/compiled"

run() {
    local name=$1 pad=$2
    shift 2
    xcodebuild test-without-building -xctestrun "$PLAN" -destination "platform=iOS Simulator,id=$pad" -derivedDataPath "$BUILD-$name" \
        -resultBundlePath "$OUT/$name.xcresult" -parallel-testing-enabled NO -retry-tests-on-failure -test-iterations 2 \
        -test-timeouts-enabled YES -default-test-execution-time-allowance 120 "$@" >"$OUT/$name.txt" 2>&1 && touch "$OUT/$name.passed"
}
# Films of every format take as long as all other tests together, so those run beside them in a simulated iPad of their own. The
# others are all that aren't named here, so that none is ever left out.
# On a busy Mac a test can miss its time, so one that fails gets a second chance. One that hangs is ended.
FILMS=PPlayTests/EveryFormatTests
run films "${PADS[1]}" "-only-testing:$FILMS" &
run others "${PADS[0]}" "-skip-testing:$FILMS" &
wait
# On a very busy Mac the simulated iPad may not get PPlay started, and then not one test ran. So it starts anew, and all of the
# part runs once more.
started() { grep -qE "Test (Case|Suite) .* started|Test run started" "$OUT/$1.txt"; }
whole() {
    local name=$1 pad=$2
    started "$name" && return
    echo "PPlay didn't start for $name, so once more"
    mv "$OUT/$name.txt" "$OUT/$name-unstarted.txt"
    rm -rf "$OUT/$name.xcresult"
    xcrun simctl shutdown "$pad" 2>/dev/null || true
    perl -e 'alarm 900; exec @ARGV' xcrun simctl bootstatus "$pad" -b >/dev/null 2>&1 || true
    run "$@" || true
}
whole films "${PADS[1]}" "-only-testing:$FILMS"
whole others "${PADS[0]}" "-skip-testing:$FILMS"
# Whether a part got to its end.
ended() {
    local end="Test run with [1-9][0-9]* tests"
    [ "$1" != films ] || end="Test Suite '(Selected|All) tests' (passed|failed)"
    grep -qE "$end" "$OUT/$1.txt"
}
# Nothing may count as passed that didn't run. What failed twice beside other work has to pass without
# it, unless the app stopped on the way: then nobody knows what is missing.
for part in films others; do
    ended "$part" || { rm -f "$OUT/$part.passed"; echo "Not all of $part ran"; continue; }
    if [ ! -f "$OUT/$part.passed" ] && ! grep -q "Restarting after unexpected exit" "$OUT/$part.txt" && scripts/failed-tests.py "$OUT/$part.xcresult" >"$OUT/$part.again"; then
        again=()
        while read -r each; do again+=("$each"); done <"$OUT/$part.again"
        echo "Once more, alone: ${again[*]}"
        run "$part-alone" "${PADS[0]}" "${again[@]}" || true
        grep -qE "Executed [1-9]|Test run with [1-9]" "$OUT/$part-alone.txt" && [ -f "$OUT/$part-alone.passed" ] && touch "$OUT/$part.passed" || true
    fi
done
# The libraries are tested beside compiling, where a step can miss its time too.
if [ ! -f "$OUT/libraries.passed" ]; then
    again=()
    while read -r each; do again+=("$each"); done < <(sed -n 's/^FAILED: //p' "$OUT/libraries.txt")
    if [ ${#again[@]} -gt 0 ]; then
        echo "Once more, alone: ${again[*]}"
        scripts/test-libraries.sh "${again[@]}" >"$OUT/libraries-alone.txt" 2>&1 && touch "$OUT/libraries.passed" || true
    fi
fi
failed=0
for part in libraries films others libraries-alone films-alone others-alone; do
    [ ! -f "$OUT/$part.txt" ] || cat "$OUT/$part.txt"
done
for part in libraries films others; do
    if [ -f "$OUT/$part.passed" ]; then echo "passed: $part"; else echo "FAILED: $part"; failed=1; fi
done
exit $failed
