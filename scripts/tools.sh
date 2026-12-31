#!/usr/bin/env bash
# Gets the Go and Rust that build the libraries in Libraries/. Run it once, and again when a version below changes.
# Everything goes in one folder that can be deleted: $PPLAY_TOOLS, or else ~/Library/Caches/PPlay-tools.
# Nothing else on the Mac changes.
set -euo pipefail
GO=1.27.5
RUST=1.100.1
RUST_DAY=2026-11-27
TARGETS="aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios"
SUMS="
fc3e42ad253316ca380b8c79650e5949a2070035240bcba14020400eef19d2b0 go1.27.5.darwin-arm64.tar.gz
830cfc7aa9cac957f03908131bee2a0e0e5d5b22f1596e2b5dcdd8740e1ee597 go1.27.5.darwin-amd64.tar.gz
48a4996564c1abca4cc127fb6c4a074fa3f30a5a4e28541352410507dd994201 rustc-1.100.1-aarch64-apple-darwin.tar.xz
443b5a764d1d9ab3ccd3b21d21a9fb24068efa5165eb6e202c6b53277b50db7b rustc-1.100.1-x86_64-apple-darwin.tar.xz
cac3f5071773bce283547d7077c6503762d416f30eaf6cfdb0fca7664bd1887f cargo-1.100.1-aarch64-apple-darwin.tar.xz
fdca44fb047b4a105cdf507c5698fa880990d7130edeb7ba21dcf017c4c560ba cargo-1.100.1-x86_64-apple-darwin.tar.xz
8095a1b29a4ea8cc9233515a47aacc7708c2ff79a5b9b914242ce4dff1627b84 rust-std-1.100.1-aarch64-apple-darwin.tar.xz
c3e882195d02fc6af0444a67e2929431f041d867ca1018a853acb61052108c4c rust-std-1.100.1-x86_64-apple-darwin.tar.xz
48dc655243512242e75aa4d7c4006ae7d137acc25e0d03c340a029ff33f6dddc rust-std-1.100.1-aarch64-apple-ios.tar.xz
4e9d34e7b0beac7b0eec7299b9eac24b9ca8f75a72a164096f19c31f675823a7 rust-std-1.100.1-aarch64-apple-ios-sim.tar.xz
e3f7df103adfd06bee1d6216cc696fca183dfbcb3192c39dd55ceaae38010d49 rust-std-1.100.1-x86_64-apple-ios.tar.xz
"

stop() { echo "$1" >&2; exit 1; }

case $(uname -m) in
arm64) go_mac=darwin-arm64 rust_mac=aarch64-apple-darwin ;;
x86_64) go_mac=darwin-amd64 rust_mac=x86_64-apple-darwin TARGETS="$TARGETS aarch64-apple-darwin" ;;     # for the Mac app
*) stop "This needs a Mac" ;;
esac

TOOLS="${PPLAY_TOOLS:-$HOME/Library/Caches/PPlay-tools}"
mkdir -p "$TOOLS"
WORK=$(mktemp -d "$TOOLS/new.XXXXXX")
trap 'rm -rf "$WORK"' EXIT

unpack() {
    local name=${1##*/}
    echo "Getting $name"
    curl -fsSL --retry 3 -o "$WORK/$name" "$1" || stop "Couldn't get $1"
    grep -qxF "$(shasum -a 256 "$WORK/$name" | cut -d' ' -f1) $name" <<<"$SUMS" || stop "$name isn't the file that was expected"
    tar -xf "$WORK/$name" -C "$WORK"
}

if [ "$(head -1 "$TOOLS/go/VERSION" 2>/dev/null)" != "go$GO" ]; then
    unpack "https://dl.google.com/go/go$GO.$go_mac.tar.gz"
    rm -rf "$TOOLS/go"
    mv "$WORK/go" "$TOOLS/go"
fi

if [ "$(cat "$TOOLS/rust/pplay-version" 2>/dev/null)" != "$RUST" ] || [ ! -d "$TOOLS/rust/lib/rustlib/aarch64-apple-darwin" ]; then
    for part in "rustc-$RUST-$rust_mac" "cargo-$RUST-$rust_mac" $(for target in $rust_mac $TARGETS; do echo "rust-std-$RUST-$target"; done); do
        unpack "https://static.rust-lang.org/dist/$RUST_DAY/$part.tar.xz"
        "$WORK/$part/install.sh" --prefix="$WORK/rust" --disable-ldconfig >/dev/null
    done
    echo "$RUST" > "$WORK/rust/pplay-version"
    rm -rf "$TOOLS/rust"
    mv "$WORK/rust" "$TOOLS/rust"
fi

# For scripts/libraries.sh, and for anyone who wants to use them by hand.
cat > "$TOOLS/env.sh" <<END
export PATH="$TOOLS/go/bin:$TOOLS/rust/bin:\$PATH"
export GOTOOLCHAIN=local GOENV=off GOWORK=off GOFLAGS=-modcacherw GOPATH="$TOOLS/gopath" GOMODCACHE="$TOOLS/gomod" GOCACHE="$TOOLS/gocache"
export CARGO_HOME="$TOOLS/cargo" CARGO_TARGET_DIR="$TOOLS/cargo-target"
END
echo "Go $GO and Rust $RUST are in $TOOLS"
