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

failed=0
ios=()
[ "${IPAD:-}" != true ] || ios+=(-destination "platform=iOS Simulator,name=iPad Pro 11-inch (M5),OS=27.2")
[ "${IPHONE:-}" != true ] || ios+=(-destination "platform=iOS Simulator,name=iPhone 17,OS=27.2")
[ ${#ios[@]} = 0 ] || suite touch "${ios[@]}" || failed=1
[ "${MAC:-}" != true ] || suite mac -destination platform=macOS || failed=1
for f in /tmp/keep/*.jpg; do echo "SHOT $(basename "$f") $(base64 < "$f" | tr -d "\n" | fold -w 60000 | tr "\n" " ")"; done
exit $failed
