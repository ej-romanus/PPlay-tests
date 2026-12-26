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
    xcodebuild test -quiet -project PPlay.xcodeproj -scheme PPlay "$@" -derivedDataPath build/app \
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
' "$name" || true
    fi
    echo "RESULT $name ended with $code"
    return $code
}

rm -f /tmp/pplay-stuck /tmp/pplay-opened.txt /tmp/pplay-sample-*
( while true; do
    if [ -f /tmp/pplay-stuck ]; then
        pid="$(cat /tmp/pplay-stuck)" n="$(date +%s)"
        uptime > "/tmp/pplay-sample-$n-load"
        ps -Ao pid,pcpu,etime,comm | sort -k2 -nr | head -25 >> "/tmp/pplay-sample-$n-load"
        sudo sample "$pid" 2 -file "/tmp/pplay-sample-$n-app" >/dev/null 2>&1 || true
        for other in $(pgrep -f "VTEncoderXPC|VTDecoderXPC|videocodecd|mediaserverd" | head -6); do
            sudo sample "$other" 1 -file "/tmp/pplay-sample-$n-$other" >/dev/null 2>&1 || true
        done
        rm -f /tmp/pplay-stuck
    fi
    sleep 1
done ) &
WATCH=$!
trap 'kill $WATCH 2>/dev/null || true' EXIT

failed=0
ios=()
[ "${IPAD:-}" != true ] || ios+=(-destination "platform=iOS Simulator,name=iPad Pro 11-inch (M5),OS=27.2")
[ "${IPHONE:-}" != true ] || ios+=(-destination "platform=iOS Simulator,name=iPhone 17,OS=27.2")
[ ${#ios[@]} = 0 ] || suite touch "${ios[@]}" || failed=1
[ "${MAC:-}" != true ] || suite mac -destination platform=macOS || failed=1
echo "== opened"; cat /tmp/pplay-opened.txt 2>/dev/null || true
for f in /tmp/pplay-sample-*; do [ -f "$f" ] || continue; echo "== $f"; head -c 60000 "$f" | sed -n '/^Binary Images/q;p'; done
find ~/Library/Logs/DiagnosticReports -name 'PPlay*.ips' 2>/dev/null | while read -r f; do
    echo "== crash $f"
    tail -n +2 "$f" | python3 -I -c '
import json, sys
r = json.load(sys.stdin)
print(r.get("exception"), r.get("termination"), r.get("asi"), r.get("lastExceptionBacktrace") and "NSException")
images = [i.get("name", "?") for i in r["usedImages"]]
def show(frames):
    for f in frames[:45]:
        i = f.get("imageIndex", -1)
        print("   ", images[i] if 0 <= i < len(images) else "?", f.get("symbol", hex(f.get("imageOffset", 0))), f.get("sourceFile", ""), f.get("sourceLine", ""))
if r.get("lastExceptionBacktrace"): print("raised at"); show(r["lastExceptionBacktrace"])
for t in r["threads"]:
    if t.get("triggered") or any("PPlay" in images[f["imageIndex"]] for f in t["frames"] if 0 <= f.get("imageIndex", -1) < len(images)):
        print("thread", t.get("queue") or t.get("name"), "CRASHED" if t.get("triggered") else ""); show(t["frames"])
' || true
done
exit $failed
