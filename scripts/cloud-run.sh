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
failed=0
ios=()
[ "${IPAD:-}" != true ] || ios+=(-destination "platform=iOS Simulator,name=iPad Pro 11-inch (M5),OS=27.2")
[ "${IPHONE:-}" != true ] || ios+=(-destination "platform=iOS Simulator,name=iPhone 17,OS=27.2")
[ ${#ios[@]} = 0 ] || suite touch "${ios[@]}" || failed=1
[ "${MAC:-}" != true ] || suite mac -destination platform=macOS || failed=1
exit $failed
