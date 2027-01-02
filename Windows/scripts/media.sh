#!/bin/sh
# Builds FFmpeg and libass for Linux (tests) and Windows from their own sources, where they aren't there yet. Prints the folder.
#   export PPLAY_MEDIA=$(scripts/media.sh)
# Takes about 15 minutes the first time. What it makes is LGPL and lies in files of its own beside the app, so that anybody can put in others.
set -e
here=$(cd "$(dirname "$0")/.." && pwd)
to=${PPLAY_MEDIA:-$HOME/media}
if [ ! -e "$to/linux/lib/libavcodec.so" ]; then work=$(mktemp -d); "$here/media/build-linux.sh" "$work" "$to/linux" >&2; rm -rf "$work"; fi
if [ ! -e "$to/windows/bin/libass-9.dll" ]; then work=$(mktemp -d); "$here/media/build-windows.sh" "$work" >&2; mkdir -p "$to/windows"; cp -r "$work/prefix/." "$to/windows/"; rm -rf "$work"; fi
echo "$to"
