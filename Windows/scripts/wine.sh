#!/bin/sh
# Runs a Windows program under Wine with a screen of its own, in an environment without this machine's settings, which Wine can't take.
#   scripts/wine.sh <program.exe> [arguments]
# The first run makes /root/wine/p, which takes about 15 seconds. The screen is number 7, 1600 by 1000; SCREEN=8 takes another one.
set -e
screen=${SCREEN:-7}
# What a screen of before left behind doesn't count.
pgrep -f "Xvfb :$screen " >/dev/null || rm -f /tmp/.X11-unix/X$screen /tmp/.X$screen-lock
[ -e /tmp/.X11-unix/X$screen ] || { Xvfb :$screen -screen 0 1600x1000x24 >/dev/null 2>&1 & sleep 1; }
mkdir -p /root/wine
run() { env -i HOME=/root/wine PATH=/usr/bin:/bin DISPLAY=:$screen WINEDEBUG=${WINEDEBUG:--all} WINEPREFIX=/root/wine/p RUST_BACKTRACE=1 RUST_LOG="${RUST_LOG:-}" "$@"; }
[ -d /root/wine/p/drive_c ] || run wineboot -i >/dev/null 2>&1
program=$1; shift
run wine "$program" "$@" 2>&1 | grep -av "wine32 is missing\|multiarch needs\|dpkg --add-arch\|apt-get install wine32\|^it looks like"
