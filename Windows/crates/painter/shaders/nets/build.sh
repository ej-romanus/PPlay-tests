#!/bin/sh
# Compiles the networks' shaders after a change of them or of src/nets/plan.rs, into code.bin. Wine's own compiler can't do it, so Microsoft's is needed:
# d3dcompiler_47.dll, from System32 of any Windows or from https://github.com/mozilla/fxc2 (folder dll).
#   crates/painter/shaders/nets/build.sh <d3dcompiler_47.dll> [folder for what is kept between two times]
set -e
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../../../.."
work=${2:-$(mktemp -d)}; mkdir -p "$work"
# Under another name, or Wine takes its own.
cp "$1" "$work/compiler.dll"
program=$(cargo test -p pplay-painter --lib --no-run --target x86_64-pc-windows-gnullvm --message-format json 2>/dev/null |
    sed -n 's/.*"executable":"\([^"]*pplay_painter[^"]*\.exe\)".*/\1/p' | tail -1)
cd "$work"
printf '%s\n%s\n%s\n' "Z:$work/compiler.dll" "Z:$here" "Z:$work" > build.txt
"$here/../../../../scripts/wine.sh" "$program" --ignored --exact nets::tests::compiles --nocapture
