#!/usr/bin/env bash
# Builds PPlay for the Mac and packs dist/PPlay-mac.zip. The app is signed on this Mac only, without an Apple account, so
# other Macs ask before they open it the first time: System Settings, Privacy & Security, Open Anyway. After that it updates
# itself with what scripts/update.py releases.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[ -n "${PPLAY_TURN:-}" ] || exec "$HERE/turn.py" "$HERE/package-mac.sh" "$@"
cd "$HERE/.."
BUILD="${BUILD_DIR:-$HOME/Library/Caches/PPlay-build}"
# The same as in package.sh. A Mac takes a version only if its number is higher than the one it has.
NUMBER="$(git rev-list --count HEAD)"
# Xcode signs each part and then the app, with the entitlements it needs.
xcodebuild -project PPlay.xcodeproj -scheme PPlay -configuration Release -destination 'generic/platform=macOS' \
    -derivedDataPath "$BUILD" DEPLOYMENT_POSTPROCESSING=YES STRIP_INSTALLED_PRODUCT=YES CURRENT_PROJECT_VERSION="$NUMBER" build
APP="$BUILD/Build/Products/Release/PPlay.app"
codesign --verify --deep --strict "$APP"
# One that doesn't even start could never be replaced by a better one. As in the tests, it shows and plays nothing. A copy with
# an id of its own does this, because the settings of the real PPlay on this Mac go by the id.
STAGE="$(mktemp -d)" ID=com.pplay.starttest.debug
trap 'defaults delete $ID >/dev/null 2>&1 || true; rm -rf "$STAGE" "$HOME/Library/Preferences/$ID.plist"' EXIT
ditto "$APP" "$STAGE/PPlay.app"
plutil -replace CFBundleIdentifier -string $ID "$STAGE/PPlay.app/Contents/Info.plist"
codesign --force --sign - --preserve-metadata=entitlements "$STAGE/PPlay.app"
XCTestConfigurationFilePath=none CFFIXED_USER_HOME="$STAGE" "$STAGE/PPlay.app/Contents/MacOS/PPlay" >"$STAGE/said" 2>&1 &
STARTED=$!
sleep 10
kill "$STARTED" 2>/dev/null || { echo "PPlay stops as soon as it starts:" >&2; tail -20 "$STAGE/said" >&2; exit 1; }
wait "$STARTED" 2>/dev/null || true
mkdir -p dist
rm -f dist/PPlay-mac.zip
ditto -c -k --keepParent "$APP" dist/PPlay-mac.zip
ls -lh dist/PPlay-mac.zip
