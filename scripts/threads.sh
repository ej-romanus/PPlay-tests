#!/usr/bin/env bash
# Has Swift look for whatever two threads could change at the same time. It does that for all of PPlay and only complains about the folders
# below, which are clean and have to stay so. The app itself is built without this, because Swift then also stumbles over screens that are
# right. scripts/cloud.sh start threads does it on GitHub's Mac.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
checked='App/(Core|Downloads|Library|Open|Platform)/'
build="${BUILD_DIR:-$PWD/build/threads}"
mkdir -p "$build" build/packages

failed=0
for system in 'iOS Simulator' macOS; do
    log="$build/${system%% *}.log"
    # It goes on after a mistake, so that one elsewhere hides nothing here.
    xcodebuild build -quiet -project PPlay.xcodeproj -scheme PPlay -destination "generic/platform=$system" -derivedDataPath "$build" \
        -clonedSourcePackagesDirPath build/packages -IDEBuildingContinueBuildingAfterErrors=YES \
        ARCHS=arm64 SWIFT_STRICT_CONCURRENCY=complete CODE_SIGNING_ALLOWED=NO >"$log" 2>&1 || echo "The build for $system had mistakes"
    # A build that never got to the app would find nothing.
    [ -n "$(find "$build/Build/Intermediates.noindex/PPlay.build" -name 'Seal.o' 2>/dev/null | head -1)" ] || { tail -30 "$log"; echo "RESULT threads: the app wasn't built for $system"; failed=1; }
    all="$(sed "s#$PWD/##g" "$log" | grep -E '^App/[^ ]+ (warning|error): ' | sort -u || true)"
    echo "RESULT threads, $system: $(echo "$all" | grep -c . || true) in all of the app"
    found="$(echo "$all" | grep -E "^$checked" || true)"
    if [ -n "$found" ]; then
        echo "$found" | sed 's/^/RESULT threads: /'
        failed=1
    fi
done
exit $failed
