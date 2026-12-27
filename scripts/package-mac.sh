#!/usr/bin/env bash
# Builds PPlay for the Mac and packs dist/PPlay-mac.zip. The app is signed on this Mac only, without an Apple account, so
# other Macs ask before they open it the first time: System Settings, Privacy & Security, Open Anyway.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[ -n "${PPLAY_TURN:-}" ] || exec "$HERE/turn.py" "$HERE/package-mac.sh" "$@"
cd "$HERE/.."
BUILD="${BUILD_DIR:-$HOME/Library/Caches/PPlay-build}"
# Xcode signs each part and then the app, with the entitlements it needs.
xcodebuild -project PPlay.xcodeproj -scheme PPlay -configuration Release -destination 'generic/platform=macOS' \
    -derivedDataPath "$BUILD" DEPLOYMENT_POSTPROCESSING=YES STRIP_INSTALLED_PRODUCT=YES build
APP="$BUILD/Build/Products/Release/PPlay.app"
codesign --verify --deep --strict "$APP"
mkdir -p dist
rm -f dist/PPlay-mac.zip
ditto -c -k --keepParent "$APP" dist/PPlay-mac.zip
ls -lh dist/PPlay-mac.zip
