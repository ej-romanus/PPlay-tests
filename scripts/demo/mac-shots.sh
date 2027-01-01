#!/usr/bin/env bash
# Pictures of the Mac app in windows of several sizes, on a Mac that nobody uses, such as GitHub's. Give it a folder. WHAT=mac-pages shows the pages and the
# player, WHAT=mac-panels every panel of the player. Tests/MacPicturesTests.swift does the work.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
FOLDER="$PWD/${1:?Give it a folder}/mac"
mkdir -p "$FOLDER" build/demo/films build/demo/pictures
[ -e build/demo/films/film.mp4 ] || swift scripts/demo/make-film.swift build/demo/films/film.mp4 110
python3 scripts/demo/server.py --faces --full --watched >build/demo/server.log 2>&1 &
trap 'kill %1 2>/dev/null || true' EXIT
for _ in {1..60}; do
    ! curl -fsS -o /dev/null http://127.0.0.1:7777/demo.json 2>/dev/null || break
    sleep 1
done
export TEST_RUNNER_PPLAY_DEMO=http://127.0.0.1:7777 TEST_RUNNER_PPLAY_PICTURES="$FOLDER" TEST_RUNNER_PPLAY_PART="${WHAT:-mac-pages}"
xcodebuild test -quiet -project PPlay.xcodeproj -scheme PPlay -destination platform=macOS -derivedDataPath build/app \
    -clonedSourcePackagesDirPath build/packages -only-testing:PPlayTests/MacPicturesTests -parallel-testing-enabled NO \
    -test-timeouts-enabled YES -default-test-execution-time-allowance 2400 -maximum-test-execution-time-allowance 2400
