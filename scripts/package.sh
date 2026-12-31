#!/usr/bin/env bash
# Builds PPlay for iPhone and iPad and packs dist/PPlay.ipa for sideloading, which signs it again.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[ -n "${PPLAY_TURN:-}" ] || exec "$HERE/turn.py" "$HERE/package.sh" "$@"
cd "$HERE/.."
BUILD="${BUILD_DIR:-$HOME/Library/Caches/PPlay-build}"
# Every build of main has a higher number than the one before.
NUMBER="$(git rev-list --count HEAD)"
xcodebuild -project PPlay.xcodeproj -scheme PPlay -configuration Release -destination 'generic/platform=iOS' \
    -derivedDataPath "$BUILD" CODE_SIGNING_ALLOWED=NO CURRENT_PROJECT_VERSION="$NUMBER" build
APP="$BUILD/Build/Products/Release-iphoneos/PPlay.app"
# The SDK takes these from the system on iOS 27.2, whose beta doesn't have them, so there the app would crash.
if nm -u "$APP/PPlay" | grep -E 'Foundation4DateV2[gl]eoi' >&2; then
    echo "PPlay compares two dates with >= or <=. Write it with < instead." >&2
    exit 1
fi
# On the same beta it stops the app when its view has just gone. App/Look/Feel.swift does it without.
if nm -u "$APP/PPlay" | grep sensoryFeedback >&2; then
    echo "PPlay uses SwiftUI's sensoryFeedback. Write .feels(...) instead." >&2
    exit 1
fi
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
mkdir -p "$STAGE/Payload" dist
cp -R "$APP" "$STAGE/Payload/"
# Xcode only takes the symbols out of an archive. They stay in dist for reading crash reports.
strip -rSTx "$STAGE/Payload/PPlay.app/PPlay" "$STAGE/Payload/PPlay.app/PlugIns/PPlayWidgets.appex/PPlayWidgets"
rm -rf dist/PPlay.app.dSYM
cp -R "$APP.dSYM" dist/
codesign --force --deep --sign - --timestamp=none "$STAGE/Payload/PPlay.app"
(cd "$STAGE" && zip -qry PPlay.ipa Payload)
mv "$STAGE/PPlay.ipa" dist/PPlay.ipa
ls -lh dist/PPlay.ipa
