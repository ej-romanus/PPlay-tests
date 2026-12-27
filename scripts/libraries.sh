#!/usr/bin/env bash
# Builds the libraries in Libraries/ for what Xcode is building. Xcode runs this before it compiles the app, and skips it
# while the libraries and the tools stay the same.
#   libPPTorrent.a     plays torrents, written in Go
#   libPPlayAtmos.a    decodes the height in Dolby TrueHD, written in Rust
#   libPPlayDTSX.a     decodes the height in DTS:X, with a part of FFmpeg, written in C
#   libPPlayCore.a     runs the open-source core for accounts, add-ons and the library, written in Rust
# By hand: PLATFORM_NAME=iphonesimulator ARCHS="arm64 x86_64" scripts/libraries.sh <folder>
#
# Xcode's sandbox for scripts is off for this target, because the first build downloads the code these libraries use, and
# keeps it with the tools and caches outside the project: in $PPLAY_TOOLS, or else ~/Library/Caches/PPlay-tools.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="${1:-${BUILT_PRODUCTS_DIR:?which folder to build into}}"
PLATFORM="${PLATFORM_NAME:-iphoneos}"
TOOLS="${PPLAY_TOOLS:-$HOME/Library/Caches/PPlay-tools}"

stop() { echo "error: $1" >&2; exit 1; }

[ -f "$TOOLS/env.sh" ] || stop "Go and Rust are missing. Run scripts/tools.sh once, then build again."
. "$TOOLS/env.sh"
. "$ROOT/scripts/cargo-folder.sh"
mkdir -p "$TOOLS/home" "$OUT"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

# Each of the libraries needs to know the oldest system it runs on, and only for the system it is built for.
case $PLATFORM in
macosx) export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-14.0}"; unset IPHONEOS_DEPLOYMENT_TARGET ;;
*) export IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-17.0}"; unset MACOSX_DEPLOYMENT_TARGET ;;
esac
# Xcode's SDKROOT can be for iOS, and Rust also builds small programs that run on the Mac.
unset SDKROOT
SDK=$(xcrun --sdk "$PLATFORM" --show-sdk-path)
CLANG=$(xcrun --sdk "$PLATFORM" --find clang)

torrents() {
    local arch=$1 target=$2 system=$3 go_arch=$1
    [ "$arch" != x86_64 ] || go_arch=amd64
    # Go counts its use in the home folder, so it gets another one.
    HOME="$TOOLS/home" GOOS=$system GOARCH=$go_arch CGO_ENABLED=1 CC="'$CLANG'" \
        CGO_CFLAGS="-O2 -isysroot '$SDK' -target $target" CGO_LDFLAGS="-isysroot '$SDK' -target $target" \
        go -C "$ROOT/Libraries/Torrents" build -mod=readonly -trimpath -tags nowebtorrent,nosqlite,noboltdb,purego_utp \
        -ldflags "-s -w" -buildmode=c-archive -o "$WORK/$arch/libPPTorrent.a" ./cmd/libpptorrent
}

# Rust writes down where its code was, for when it panics. That would put the name of whoever builds PPlay in the app.
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$TOOLS=/tools"$'\x1f'"--remap-path-prefix=$ROOT=/pplay"

# From a folder in Libraries/ and the archive it makes, the library with only the calls that the app makes.
rust() {
    local arch=$1 target=$2 rust=$3 folder=$4 archive=$5 library=$6 prefix=$7
    shift 7
    cargo build --locked --release --manifest-path "$ROOT/Libraries/$folder/Cargo.toml" --target "$rust"
    # Every library here and mpv's has its own Rust in it, so nothing else may be seen from outside this one.
    "$CLANG" -target "$target" -isysroot "$SDK" -r -nostdlib $(printf -- "-Wl,-u,_${prefix}_%s " "$@") \
        -Wl,-exported_symbol,"_${prefix}_*" "$CARGO_TARGET_DIR/$rust/release/$archive" -o "$WORK/$arch/$prefix.o"
    # Apple's linker allows an app three kinds of exception handling, and each Rust library brings one of its own. Core
    # doesn't need any, because a panic in it ends the app. Atmos catches its panics.
    if [ "$folder" = Core ]; then
        local home
        home=$(rustc --print sysroot)
        DYLD_LIBRARY_PATH="$home/lib" "$home"/lib/rustlib/*-apple-darwin/bin/rust-objcopy \
            --remove-section __LD,__compact_unwind --remove-section __TEXT,__eh_frame "$WORK/$arch/$prefix.o"
    fi
    xcrun libtool -static -o "$WORK/$arch/$library" "$WORK/$arch/$prefix.o"
}

for arch in ${ARCHS:-arm64}; do
    case $PLATFORM-$arch in
    iphoneos-arm64) rust=aarch64-apple-ios system=ios target=ios$IPHONEOS_DEPLOYMENT_TARGET ;;
    iphonesimulator-arm64) rust=aarch64-apple-ios-sim system=ios target=ios$IPHONEOS_DEPLOYMENT_TARGET-simulator ;;
    iphonesimulator-x86_64) rust=x86_64-apple-ios system=ios target=ios$IPHONEOS_DEPLOYMENT_TARGET-simulator ;;
    macosx-arm64) rust=aarch64-apple-darwin system=darwin target=macos$MACOSX_DEPLOYMENT_TARGET ;;
    *) stop "PPlay isn't made for $arch on $PLATFORM" ;;
    esac
    mkdir -p "$WORK/$arch"
    target=$arch-apple-$target
    torrents "$arch" "$target" $system
    rust "$arch" "$target" "$rust" Atmos libsmpvatmos.a libPPlayAtmos.a smpv_atmos open feed late rate close
    "$ROOT/Libraries/DTSX/build.sh" "$WORK/$arch/smpv_dtsx.o" "$target" "$SDK"
    xcrun libtool -static -o "$WORK/$arch/libPPlayDTSX.a" "$WORK/$arch/smpv_dtsx.o"
    rust "$arch" "$target" "$rust" Core libpplay_core.a libPPlayCore.a pplay_core start send view fetched settle stop free
done
for library in libPPTorrent.a libPPlayAtmos.a libPPlayDTSX.a libPPlayCore.a; do
    xcrun lipo -create "$WORK"/*/$library -output "$OUT/$library"
done
