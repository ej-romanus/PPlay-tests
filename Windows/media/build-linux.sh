#!/bin/bash
# The same small FFmpeg for Linux, so that the engine's tests run there. Usage: build-linux.sh <empty work dir> <where to>
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd); W=$(realpath "$1"); P=$2; mkdir -p "$W/src/ff" "$P"; cd "$W"
dpkg -s libdav1d-dev libxml2-dev zlib1g-dev libass-dev nasm >/dev/null 2>&1 || apt-get install -y -qq libdav1d-dev libxml2-dev zlib1g-dev libass-dev nasm
curl -fsSL https://github.com/FFmpeg/FFmpeg/archive/8012bd6348d71fba31006a7eb94d8d9c3b877be2.tar.gz | tar xz -C src/ff --strip-components=1
( cd src/ff; patch -p1 --forward < <(awk '/^diff --git/{k=($0 ~ /libavcodec\/dca/)} k' "$H/0001-dtsx-height-1191609d.patch") )
mkdir -p b; cd b
../src/ff/configure --prefix="$P" --enable-shared --disable-static --disable-programs --disable-doc --disable-debug --disable-avdevice --disable-avfilter \
  --disable-encoders --disable-muxers --disable-devices --disable-filters --disable-autodetect --enable-pthreads --enable-libdav1d --enable-libxml2 --enable-zlib \
  --extra-ldflags="-Wl,-rpath,'\$\$ORIGIN'"
nice make -j3 install
