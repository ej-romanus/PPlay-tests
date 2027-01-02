#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
shots=$1; shift; mkdir -p "$shots/shaders"
shots=$(cd "$shots" && pwd -W 2>/dev/null || pwd)
cd Windows
cargo run -p pplay-painter --example paint_shaders -- "C:\\Windows\\System32\\d3dcompiler_47.dll" "crates/painter/shaders"
cp crates/painter/shaders/*.cso crates/painter/shaders/source.sum "$shots/shaders/"
touch crates/painter/src/painter.rs crates/painter/src/finer.rs crates/painter/src/files/run.rs
cargo test --no-fail-fast -p pplay-painter --lib card_tests -- --test-threads=1 2>&1 | tee test.log | grep -vE '\.\.\. ok$|^$|running 0'
cargo test --no-fail-fast -p pplay-painter --lib -- --skip card_tests --skip a_line_begins_and_gives_way 2>&1 | tee -a test.log | grep -vE '\.\.\. ok$|^$|running 0'
grep -E '^test .*FAILED|panicked at' test.log | sort -u | sed 's/^/RESULT /' || true
echo "RESULT $(grep -E '^test result' test.log | awk '{ good += $4; bad += $6 } END { print good + 0 " tests passed, " bad + 0 " failed" }')"
! grep -qE '^test .*FAILED|^error' test.log
