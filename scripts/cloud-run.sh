#!/usr/bin/env bash
# What GitHub's Mac does in .github/workflows/test.yml. scripts/cloud.sh starts it.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

only=()
for name in ${ONLY:-}; do only+=("-only-testing:PPlayTests/$name"); done

# One build serves the iPhone and the iPad.
suite() {
    local name=$1 result="build/$1.xcresult" code=0
    shift
    echo "== $name"
    xcodebuild test -quiet -project PPlay.xcodeproj -scheme PPlay "$@" -derivedDataPath build/app -IDEBuildingContinueBuildingAfterErrors=YES \
        -clonedSourcePackagesDirPath build/packages -resultBundlePath "$result" ${only[@]+"${only[@]}"} \
        -parallel-testing-enabled NO -disable-concurrent-destination-testing -retry-tests-on-failure -test-iterations 2 \
        -test-timeouts-enabled YES -default-test-execution-time-allowance 120 || code=$?
    if [ -d "$result" ]; then
        xcrun xcresulttool get test-results summary --path "$result" | python3 -I -c '
import json, sys
found = json.load(sys.stdin)
for each in found.get("testFailures", []):
    print("RESULT failed:", each.get("testIdentifierString"), "|", each.get("failureText", "").replace("\n", " "))
print("RESULT", sys.argv[1], *(f"{key}={found.get(key)}" for key in ("result", "passedTests", "failedTests", "skippedTests")))
if not any(found.get(key) for key in ("passedTests", "failedTests", "skippedTests")): sys.exit("RESULT there are no such tests")
' "$name" || code=1
    fi
    # Where the app was when it stopped by itself.
    python3 -I - "$name" <<'PY' || true
import glob, json, os, sys
for path in sorted(glob.glob(os.path.expanduser("~/Library/Logs/DiagnosticReports/**/PPlay*.ips"), recursive=True), key=os.path.getmtime)[-6:]:
    try: found = json.loads(open(path, errors="replace").read().split("\n", 1)[1])
    except ValueError: continue
    images = found.get("usedImages", [])
    print("RESULT stopped:", found.get("exception", {}).get("signal"), found.get("termination", {}).get("indicator"), json.dumps(found.get("asi", {}))[:600])
    crashed = next((each for each in found.get("threads", []) if each.get("triggered")), {})
    for number, frame in enumerate(crashed.get("frames", [])[:28]):
        image = images[frame["imageIndex"]].get("name", "?") if frame.get("imageIndex", len(images)) < len(images) else "?"
        print(f"RESULT stopped {number:02}", image, frame.get("symbol", hex(frame.get("imageOffset", 0))), frame.get("sourceFile", ""), frame.get("sourceLine", ""))
    os.remove(path)
PY
    echo "RESULT $name ended with $code"
    return $code
}

# Nobody hears these Macs, so sound may really go out there.
export TEST_RUNNER_PPLAY_LOUD=1
# A test that waits too long for a film leaves a note with its process. What that waits for is only to be seen while it does.
notes="$(mktemp -d)"
rm -f /tmp/pplay-stuck
touch /tmp/pplay-watched
rm -f /tmp/pplay-said                         # what a test wants to tell although it passes
(while sleep 1; do
    [ -f /tmp/pplay-stuck ] || continue
    { uptime; ps -Ao pcpu,etime,comm | sort -nr | head -15; } > "$notes/$(date +%s)-load"
    for each in $(cat /tmp/pplay-stuck) $(pgrep "VTEncoderXPC|VTDecoderXPC|videocodecd" | head -4); do
        sudo -n sample "$each" 1 -mayDie -file "$notes/$(date +%s)-$each" >/dev/null 2>&1 || true
    done
    rm -f /tmp/pplay-stuck
done) &
watcher=$!
trap 'kill $watcher 2>/dev/null || true; rm -f /tmp/pplay-watched' EXIT

failed=0
ios=()
[ "${IPAD:-}" != true ] || ios+=(-destination "platform=iOS Simulator,name=iPad Pro 11-inch (M5),OS=27.2")
[ "${IPHONE:-}" != true ] || ios+=(-destination "platform=iOS Simulator,name=iPhone 17,OS=27.2")
# In its first minutes a simulator starts everything that a new iPad has, with hundreds of processes waiting for three cores. Films then
# don't open in time. So it starts now, does that while the app is built, and the tests begin once it has come to rest.
wake() {
    local id
    id="$(xcrun simctl list devices available | awk '/^-- /{ours=$0=="-- iOS 27.2 --"} ours' | grep -F "    $1 (" | grep -oE '[0-9A-F-]{36}' | head -1)" || return 0
    xcrun simctl boot "$id" 2>/dev/null || true
}
settle() {
    local load began=$SECONDS
    while load="$(sysctl -n vm.loadavg | awk '{print int($2)}')"; [ "$load" -gt 30 ] && [ $((SECONDS - began)) -lt 360 ]; do sleep 5; done
    echo "The simulator had $((SECONDS - began)) seconds to come to rest, and then a load of $load"
}
if [ ${#ios[@]} != 0 ]; then
    [ "${IPAD:-}" != true ] || wake "iPad Pro 11-inch (M5)"
    [ "${IPHONE:-}" != true ] || wake "iPhone 17"
    # Whatever is wrong with it is said by the tests' own build.
    xcodebuild build-for-testing -quiet -project PPlay.xcodeproj -scheme PPlay "${ios[@]}" -derivedDataPath build/app \
        -clonedSourcePackagesDirPath build/packages && settle || true
fi
[ ${#ios[@]} = 0 ] || suite touch "${ios[@]}" || failed=1
[ "${MAC:-}" != true ] || suite mac -destination platform=macOS || failed=1
cat /tmp/pplay-said 2>/dev/null || true
for note in "$notes"/*; do
    [ -f "$note" ] || continue
    echo "== waited too long: ${note##*/}"
    sed '/^Binary Images/,$d' "$note" | cut -c1-220 | head -700
done
find ~/Library/Logs/DiagnosticReports -name 'PPlay*.ips' 2>/dev/null | while read -r report; do
    echo "== crash: ${report##*/}"
    tail -n +2 "$report" | python3 -I -c '
import json, sys
found = json.load(sys.stdin)
images = [each.get("name", "?") for each in found.get("usedImages", [])]
def show(frames):
    for each in frames[:45]:
        place = each.get("imageIndex", -1)
        print("   ", images[place] if 0 <= place < len(images) else "?", each.get("symbol", hex(each.get("imageOffset", 0))), each.get("sourceFile", ""), each.get("sourceLine", ""))
print(found.get("exception"), found.get("termination"), found.get("asi"))
if found.get("lastExceptionBacktrace"):
    print("raised at")
    show(found["lastExceptionBacktrace"])
for thread in found.get("threads", []):
    if thread.get("triggered"):
        print("in", thread.get("queue") or thread.get("name"))
        show(thread["frames"])
' || true
done
exit $failed
