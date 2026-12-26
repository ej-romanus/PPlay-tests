#!/usr/bin/env bash
# Makes the small films that Tests/EveryFormatTests.mm plays. Each lasts 12 seconds, and its brightness says which second it is:
# 40, 54, 68 and so on. Every fourth of a second has a dot in another place, so that there is some movement to store. The tone in it is 440 Hz.
# Needs FFmpeg with x264, x265, Xvid, VP9 and AV1. The films are kept in the repository, so nobody has to run this.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
picture="nullsrc=s=320x180:r=25:d=12,format=yuv420p,geq=lum='if(lt(hypot(X-20-mod(floor(T*4)*23\,280)\,Y-90)\,10)\,235\,40+14*floor(T))':cb=128:cr=128"
sound="sine=f=440:r=48000:d=12"
make() {
    local film=$1
    shift
    ffmpeg -v error -y -f lavfi -i "$picture" -f lavfi -i "$sound" -map 0:v -map 1:a -map_metadata -1 -fflags +bitexact "$@" "$film"
}
# Keyframes that don't come evenly, as in broadcasts.
uneven=(-c:v libx264 -preset veryslow -crf 30 -x264-params "keyint=250:min-keyint=1:scenecut=0" -force_key_frames 0,1.2,3,3.4,5.6,7.1,9.9,11)
make h264.ts "${uneven[@]}" -c:a aac -b:a 48k -ac 2
make hevc.m2ts -c:v libx265 -preset slow -crf 32 -x265-params "log-level=error:keyint=50:bframes=3" -c:a ac3 -b:a 96k -ac 2 -f mpegts -mpegts_m2ts_mode 1
make h264.flv -c:v libx264 -crf 30 -g 60 -c:a aac -b:a 48k -ac 2
make dts.mp4 -c:v libx264 -crf 30 -g 60 -c:a dca -b:a 768k -ac 2 -strict -2
make truehd.mp4 -c:v libx264 -crf 30 -g 60 -c:a truehd -ac 2 -strict -2
make xvid.avi -c:v libxvid -q:v 6 -g 60 -bf 2 -c:a libmp3lame -b:a 48k
make wmv2.wmv -c:v wmv2 -q:v 5 -g 60 -c:a wmav2 -b:a 48k
make mpeg2.mpg -c:v mpeg2video -q:v 6 -g 15 -bf 2 -c:a mp2 -b:a 64k -ac 2
make vp9.webm -c:v libvpx-vp9 -crf 40 -b:v 0 -g 60 -c:a libopus -b:a 32k
make av1.mkv -c:v libsvtav1 -crf 45 -g 60 -svtav1-params log-level=0 -c:a libopus -b:a 32k 2>/dev/null
make deep.mkv -c:v libx264 -profile:v high10 -pix_fmt yuv420p10le -crf 30 -g 60 -c:a flac -ac 1
make full.mkv -c:v libx265 -pix_fmt yuv422p12le -crf 32 -x265-params "log-level=error:keyint=60" -c:a flac -ac 1
make prores.mov -vf scale=160:90 -c:v prores_ks -profile:v proxy -c:a pcm_s16le -ar 8000 -t 8
# An MKV that was never finished: no length, and no list of places.
make unfinished.mkv -c:v libx264 -crf 30 -g 60 -c:a aac -b:a 48k -f matroska -live 1
# DASH, as one list with a film and a sound of their own.
make film.mpd -c:v libx264 -crf 30 -g 50 -c:a aac -b:a 48k -f dash -seg_duration 4 -use_timeline 1 \
    -init_seg_name 'dash_$RepresentationID$.mp4' -media_seg_name 'dash_$RepresentationID$_$Number$.m4s'
