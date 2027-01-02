#!/bin/sh
# Compiles the painter's shaders after a change, and notes what they were made of. Microsoft's compiler is needed, as in crates/d3d/shaders/build.sh:
#   crates/painter/shaders/build.sh <d3dcompiler_47.dll> [part of a name]
set -e
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../../.."
# Under another name, or Wine takes its own.
work=$(mktemp -d); cp "$1" "$work/compiler.dll"
# The crate takes them in, so those that are new have to be there, if only as empty files.
sed -n 's/^    one("\([^"]*\)".*/\1/p' "$here/list.rs" | while read -r name; do [ -e "$here/$name.cso" ] || : > "$here/$name.cso"; done
cargo build -q -p pplay-painter --example paint_shaders --target x86_64-pc-windows-gnullvm
program=${CARGO_TARGET_DIR:-target}/x86_64-pc-windows-gnullvm/debug/examples/paint_shaders.exe
cp "${PPLAY_MEDIA:-$HOME/media}"/windows/bin/*.dll "$(dirname "$program")" 2>/dev/null || true
scripts/wine.sh "$program" "Z:$work/compiler.dll" "Z:$here" "$2"
rm -r "$work"
