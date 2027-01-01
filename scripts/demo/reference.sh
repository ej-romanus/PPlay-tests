#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
PART="$1" FOLDER="$PWD/$2"
mkdir -p "$FOLDER" build/demo/films
[ -e build/demo/films/film.mp4 ] || swift scripts/demo/make-film.swift build/demo/films/film.mp4 110
python3 scripts/demo/server.py --faces --full --watched >build/demo/server.log 2>&1 &
trap 'kill %1 2>/dev/null || true' EXIT
for _ in {1..60}; do ! curl -fsS -o /dev/null http://127.0.0.1:7777/demo.json 2>/dev/null || break; sleep 1; done
export TEST_RUNNER_PPLAY_DEMO=http://127.0.0.1:7777 TEST_RUNNER_PPLAY_PICTURES="$FOLDER" TEST_RUNNER_PPLAY_PART="$PART"
xcodebuild test -quiet -project PPlay.xcodeproj -scheme PPlay -destination platform=macOS -derivedDataPath build/app \
    -clonedSourcePackagesDirPath build/packages -only-testing:PPlayTests/ReferenceTests -parallel-testing-enabled NO \
    -test-timeouts-enabled YES -default-test-execution-time-allowance 2400 -maximum-test-execution-time-allowance 2400 || true
ls "$FOLDER" | wc -l
