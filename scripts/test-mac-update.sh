#!/usr/bin/env bash
# Whether the Mac app really replaces itself: a copy that calls itself number 1 finds number 2 on this Mac, loads it, and has
# to be number 2 once it has quit. With a key, an id and a folder of its own, so the real PPlay isn't touched. A window shows.
# With QUIET=1 nobody quits it, and nobody may touch this Mac: it has to change by itself within four minutes, and stay behind what is on
# the screen. The real app waits for ten quiet minutes, this one for 20 seconds. See QuietMoment.swift.
#   scripts/test-mac-update.sh <PPlay.app, built for release> <Sparkle's sign_update>
set -euo pipefail
APP="$(cd "$1" && pwd)" SIGN="$2"
[ -d "$APP/Contents" ] && [ -x "$SIGN" ] || { echo "Say which app, and where sign_update is" >&2; exit 1; }
WORK="$(cd "$(mktemp -d)" && pwd -P)"
ID=com.pplay.updatetest.debug PORT=18437
# In the usual place for apps, because macOS guards that one more than others.
PLACE="/Applications/PPlay update test"
clean() {
    kill "${SERVER:-}" 2>/dev/null || true
    pkill -f "$PLACE/PPlay.app/Contents/MacOS/PPlay" 2>/dev/null || true
    # Until it is gone it still writes down when it looked last, and the next test's copy would then wait for hours.
    for _ in $(seq 40); do pgrep -f "$PLACE/PPlay.app/Contents/MacOS/PPlay" >/dev/null || break; sleep 0.25; done
    defaults delete $ID >/dev/null 2>&1 || true
    rm -rf "$WORK" "$PLACE" "$HOME/Library/Caches/$ID" "$HOME/Library/HTTPStorages/$ID" "$HOME/Library/Preferences/$ID.plist"
}
trap clean EXIT
[ ! -e "$PLACE" ] || { echo "$PLACE is there already" >&2; exit 1; }

cat > "$WORK/key.swift" <<'END'
import CryptoKit
import Foundation
let key = Curve25519.Signing.PrivateKey()
try key.rawRepresentation.base64EncodedString().write(toFile: CommandLine.arguments[1], atomically: true, encoding: .utf8)
print(key.publicKey.rawRepresentation.base64EncodedString())
END
PUBLIC="$(swift "$WORK/key.swift" "$WORK/key")"

copy() {
    local app="$2/PPlay.app" plist="$2/PPlay.app/Contents/Info.plist"
    mkdir -p "$2"
    ditto "$APP" "$app"
    plutil -replace CFBundleVersion -string "$1" "$plist"
    plutil -replace CFBundleIdentifier -string $ID "$plist"
    plutil -replace SUPublicEDKey -string "$PUBLIC" "$plist"
    plutil -replace SUFeedURL -string "http://127.0.0.1:$PORT/appcast.xml" "$plist"
    codesign --force --sign - --preserve-metadata=entitlements "$app"
    codesign --verify --deep --strict "$app"
}
said() { log show --last 4m --style compact --predicate 'process == "PPlay" OR process == "Autoupdate" OR process == "Updater"' 2>/dev/null | grep -i "sparkle\|update\|denied" | tail -40 || true; }
number() { plutil -extract CFBundleVersion raw "$PLACE/PPlay.app/Contents/Info.plist" 2>/dev/null || true; }

copy 1 "$PLACE"
copy 2 "$WORK/new"
mkdir "$WORK/site"
ditto -c -k --keepParent "$WORK/new/PPlay.app" "$WORK/site/PPlay-mac.zip"
"$(dirname "${BASH_SOURCE[0]}")/appcast.py" 2 "$WORK/site/PPlay-mac.zip" "$SIGN" "$WORK/key" "http://127.0.0.1:$PORT/PPlay-mac.zip" > "$WORK/site/appcast.xml"
# Someone else's version comes first. It has a higher number, and must not be taken.
if [ "${WRONG_KEY:-}" = 1 ]; then swift "$WORK/key.swift" "$WORK/other" >/dev/null
    "$(dirname "${BASH_SOURCE[0]}")/appcast.py" 2 "$WORK/site/PPlay-mac.zip" "$SIGN" "$WORK/other" "http://127.0.0.1:$PORT/PPlay-mac.zip" > "$WORK/site/appcast.xml"
fi
(cd "$WORK/site" && exec python3 -m http.server $PORT --bind 127.0.0.1) > "$WORK/asked" 2>&1 &
SERVER=$!
for _ in $(seq 60); do ! curl -fs -m 5 -o /dev/null "http://127.0.0.1:$PORT/" || break; sleep 1; done

more=() && [ "${QUIET:-}" != 1 ] || more=(-QuietAfter 20)
open -g "$PLACE/PPlay.app" --args -silent YES ${more[@]+"${more[@]}"}
echo "Opened number $(number)"
# Sparkle keeps what it has loaded and checked in the caches until the app quits.
for _ in $(seq 60); do
    sleep 2
    ! grep -q "GET /PPlay-mac.zip" "$WORK/asked" || break
done
cat "$WORK/asked"
grep -q "GET /PPlay-mac.zip" "$WORK/asked" || { echo "It didn't load the new version" >&2; said; defaults read $ID >&2; pgrep -fl "$PLACE" >&2; exit 1; }
if [ "${QUIET:-}" = 1 ]; then
    # GitHub's Macs put PPlay in front although it was opened behind, and there it would come back in front too.
    open -a Finder
    for _ in $(seq 48); do
        [ "$(number)" != 2 ] || break
        sleep 5
    done
    echo "It is number $(number) after $SECONDS seconds"
    log show --last 5m --style compact --predicate 'subsystem == "com.pplay.app" AND category == "Updates"' | tail -12
    [ "$(number)" = 2 ] || { echo "It didn't change by itself" >&2; said; exit 1; }
    sleep 15
    cat > "$WORK/seen.swift" <<'END'
import AppKit
let apps = NSRunningApplication.runningApplications(withBundleIdentifier: CommandLine.arguments[1])
print("running: \(apps.count), in front: \(apps.contains(where: \.isActive)), hidden: \(apps.allSatisfy(\.isHidden)), in front is \(NSWorkspace.shared.frontmostApplication?.localizedName ?? "nothing")")
exit(apps.count == 1 && !apps[0].isActive && apps[0].isHidden ? 0 : 1)
END
    swift "$WORK/seen.swift" $ID
    exit
fi
sleep 20
[ "$(number)" = 1 ] || { echo "It was replaced while it ran" >&2; exit 1; }
cat > "$WORK/quit.swift" <<'END'
import AppKit
print(NSRunningApplication.runningApplications(withBundleIdentifier: CommandLine.arguments[1]).map { $0.terminate() })
END
swift "$WORK/quit.swift" $ID
for _ in $(seq 60); do
    sleep 1
    [ "$(number)" != 2 ] || break
done
echo "It is number $(number) now"
if [ "${WRONG_KEY:-}" = 1 ]; then [ "$(number)" = 1 ]; exit; fi
[ "$(number)" = 2 ] || { said; exit 1; }
codesign --verify --deep --strict "$PLACE/PPlay.app"
# The new one has to open without anybody's OK.
open -g "$PLACE/PPlay.app" --args -silent YES
sleep 8
pgrep -f "$PLACE/PPlay.app/Contents/MacOS/PPlay" >/dev/null || { echo "The new version doesn't open" >&2; exit 1; }
echo "The new version opens"
