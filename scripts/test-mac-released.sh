#!/usr/bin/env bash
# Whether the Mac app that friends get starts on this Mac: loads the newest from the public page, puts it where they put it, opens it,
# and takes pictures. For GitHub's Macs, which have older versions of macOS and nobody's PPlay. See scripts/cloud.sh.
#   scripts/test-mac-released.sh <folder for the pictures>
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo "Only on GitHub's Macs, because it puts another PPlay in Applications" >&2; exit 1; }
mkdir -p "$1"
OUT="$(cd "$1" && pwd)" APP=/Applications/PPlay.app REPORTS="$HOME/Library/Logs/DiagnosticReports"
curl -fsSL --retry 3 -o /tmp/PPlay-mac.zip https://github.com/ej-romanus/PPlay-mac/releases/latest/download/PPlay-mac.zip
ditto -x -k /tmp/PPlay-mac.zip /Applications
codesign --verify --deep --strict "$APP"
NUMBER="$(plutil -extract CFBundleVersion raw "$APP/Contents/Info.plist")" SYSTEM="$(sw_vers -productVersion)"
runs() { pgrep -f "$APP/Contents/MacOS/PPlay" >/dev/null; }
open "$APP"
for second in 5 20 40; do
    sleep $((second == 5 ? 5 : second == 20 ? 15 : 20))
    runs || { echo "RESULT failed: number $NUMBER stopped within $second seconds on macOS $SYSTEM"; tail -n +2 "$REPORTS"/PPlay*.ips 2>/dev/null | head -c 6000 || true; exit 1; }
    screencapture -x "$OUT/after-$second.png" || true
done
# It saves and ends when it is asked to.
osascript -e 'tell application "PPlay" to quit' || pkill -f "$APP/Contents/MacOS/PPlay" || true
for _ in $(seq 20); do runs || break; sleep 1; done
! runs || { echo "RESULT failed: number $NUMBER didn't quit on macOS $SYSTEM"; exit 1; }
! ls "$REPORTS"/PPlay*.ips 2>/dev/null || { echo "RESULT failed: number $NUMBER left a crash report on macOS $SYSTEM"; exit 1; }
echo "RESULT number $NUMBER starts and quits on macOS $SYSTEM"
