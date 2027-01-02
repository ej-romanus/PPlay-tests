#!/bin/sh
# Compiles the shaders after a change, and notes what they were made of. Wine's own compiler can't do it, so Microsoft's is needed:
# d3dcompiler_47.dll, from System32 of any Windows or from https://github.com/mozilla/fxc2 (folder dll).
#   crates/d3d/shaders/build.sh <d3dcompiler_47.dll>
set -e
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../../.."
# Under another name, or Wine takes its own.
work=$(mktemp -d); cp "$1" "$work/compiler.dll"
cargo build -q -p pplay-d3d --example shaders --target x86_64-pc-windows-gnullvm
scripts/wine.sh target/x86_64-pc-windows-gnullvm/debug/examples/shaders.exe "Z:$work/compiler.dll" "Z:$here"
rm -r "$work"
