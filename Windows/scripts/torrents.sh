#!/bin/sh
# Builds the torrent engine of Libraries/Torrents for Linux (tests) and Windows, next to FFmpeg, where the crates look for it. Prints the folder.
#   scripts/torrents.sh                 both
#   scripts/torrents.sh wine <file>     one for trying it under Wine, which lacks a setting of sockets that Go wants. Never ship that one.
# Needs Go 1.27, and llvm-mingw in /opt/llvm-mingw (scripts/setup.sh) or another compiler for Windows in MINGW. Takes a minute the first time.
set -e
here=$(cd "$(dirname "$0")/.." && pwd)
to=${PPLAY_MEDIA:-$HOME/media}
command -v go >/dev/null || PATH=$PATH:/usr/local/go/bin
cd "$here/../Libraries/Torrents"

# The same as for Apple's systems in scripts/libraries.sh.
build() {
    go build -mod=readonly -trimpath -tags nowebtorrent,nosqlite,noboltdb,purego_utp -ldflags "-s -w" -buildmode=c-shared "$@" ./cmd/libpptorrent >&2
}
windows() { GOOS=windows GOARCH=amd64 CGO_ENABLED=1 CC=${MINGW:-/opt/llvm-mingw/bin/x86_64-w64-mingw32-clang} build "$@"; }

if [ "$1" = wine ]; then
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    # Its folder as it is called in the end, or Go doesn't notice.
    net=$(readlink -f "$(go env GOROOT)")/src/net/fd_windows.go
    awk '/SIO_UDP_NETRESET/ { found = 1 } found && /if err != nil/ { sub("err != nil", "false"); found = 0; n++ } { print } END { exit n != 1 }' "$net" >"$work/fd_windows.go"
    printf '{"Replace":{"%s":"%s"}}' "$net" "$work/fd_windows.go" >"$work/overlay.json"
    windows -overlay "$work/overlay.json" -o "$2"
    rm -f "${2%.dll}.h"
    exit
fi

mkdir -p "$to/linux/lib" "$to/windows/bin"
CGO_ENABLED=1 build -o "$to/linux/lib/libpptorrent.so"
windows -o "$to/windows/bin/pptorrent.dll"
# The interface is PPTorrent.h. What Go writes about it is of no use.
rm -f "$to/linux/lib/libpptorrent.h" "$to/windows/bin/pptorrent.h"
echo "$to"
