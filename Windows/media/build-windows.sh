#!/bin/bash
# Builds libass-9.dll and a small LGPL FFmpeg 9.1 (decoders only, D3D11VA, dav1d, libxml2, Schannel, DTS:X heights).
# Needs: gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64 nasm ninja pkg-config, pip meson. Usage: build.sh <empty work dir>
set -euo pipefail
H=$(cd "$(dirname "$0")" && pwd); W=$(realpath "$1"); P=$W/prefix; mkdir -p "$W/src" "$P/lib/pkgconfig" "$P/include"; cd "$W"
export PKG_CONFIG_LIBDIR=$P/lib/pkgconfig
CC=x86_64-w64-mingw32-gcc AR=x86_64-w64-mingw32-ar
get(){ mkdir -p src/$1; curl -fsSL https://github.com/$2/archive/$3.tar.gz | tar xz -C src/$1 --strip-components=1; }
get freetype freetype/freetype refs/tags/VER-2-15-0;  get fribidi fribidi/fribidi refs/tags/v1.0.18
get harfbuzz harfbuzz/harfbuzz refs/tags/15.2.0;      get unibreak adah1972/libunibreak refs/tags/libunibreak_8_0_1
get ass libass/libass refs/tags/0.17.5;               get dav1d videolan/dav1d refs/tags/1.6.0
get xml GNOME/libxml2 refs/tags/v2.15.4;              get z madler/zlib refs/tags/v1.4
get ff FFmpeg/FFmpeg 8012bd6348d71fba31006a7eb94d8d9c3b877be2
M="--cross-file $H/cross.ini --prefix $P --libdir lib --buildtype release --wrap-mode nofallback"
b(){ n=$1; shift; meson setup b/$n src/$n $M "$@"; ninja -C b/$n install; }
S="--default-library static"
b freetype $S -Dharfbuzz=disabled -Dbrotli=disabled -Dbzip2=disabled -Dpng=disabled -Dzlib=internal
b fribidi $S -Ddocs=false -Dtests=false -Dbin=false
sed -i 's/Cflags:/Cflags: -DFRIBIDI_LIB_STATIC/' $P/lib/pkgconfig/fribidi.pc
b harfbuzz $S -Dtests=disabled -Dcairo=disabled -Dgobject=disabled -Dglib=disabled -Dfreetype=disabled -Dicu=disabled -Ddocs=disabled -Dutilities=disabled -Dintrospection=disabled
mkdir -p b/unibreak; ( cd b/unibreak; for f in unibreakbase unibreakdef linebreak linebreakdata linebreakdef eastasianwidthdef emojidef graphemebreak wordbreak; do $CC -O2 -DNDEBUG -c ../../src/unibreak/src/$f.c; done; $AR rcs $P/lib/libunibreak.a *.o )
cp src/unibreak/src/*.h $P/include/
printf 'prefix=%s\nlibdir=${prefix}/lib\nincludedir=${prefix}/include\nName: libunibreak\nDescription: x\nVersion: 8.0.1\nLibs: -L${libdir} -lunibreak\nCflags: -I${includedir}\n' $P > $P/lib/pkgconfig/libunibreak.pc
b ass --default-library shared -Dfontconfig=disabled -Ddirectwrite=enabled -Dasm=enabled -Dlibunibreak=enabled -Dtest=disabled -Dcompare=disabled -Dprofile=disabled -Dfuzz=disabled -Dcheckasm=disabled "-Dc_link_args=-static-libgcc -Wl,--gc-sections"
x86_64-w64-mingw32-strip $P/bin/libass-9.dll
b dav1d $S -Denable_tools=false -Denable_tests=false
b xml $S -Dminimum=true -Dsax1=enabled
mkdir -p b/z; ( cd b/z; for f in adler32 crc32 deflate inffast inflate inftrees trees zutil compress uncompr; do $CC -O2 -c ../../src/z/$f.c; done; $AR rcs $P/lib/libz.a *.o ); cp src/z/{zlib,zconf}.h $P/include
( cd src/ff; patch -p1 --forward < <(awk '/^diff --git/{k=($0 ~ /libavcodec\/dca/)} k' "$H/0001-dtsx-height-1191609d.patch") )
mkdir -p b/ff; cd b/ff
../../src/ff/configure --prefix=$P --cross-prefix=x86_64-w64-mingw32- --arch=x86_64 --target-os=mingw32 --enable-cross-compile \
  --pkg-config=pkg-config --pkg-config-flags=--static --enable-shared --disable-static --disable-programs --disable-doc --disable-debug \
  --disable-avdevice --disable-avfilter --disable-encoders --disable-muxers --disable-devices --disable-filters --enable-w32threads \
  --disable-autodetect --enable-d3d11va --enable-dxva2 --enable-schannel --enable-libdav1d --enable-libxml2 --enable-zlib \
  --extra-cflags="-DLIBXML_STATIC -I$P/include" --extra-ldflags="-static-libgcc -L$P/lib"
make -j"$(nproc)" install
