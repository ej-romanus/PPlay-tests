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
# Its sound begins 0.6 seconds before its first picture.
make late.mkv -vf "select='gte(t,0.6)'" -fps_mode passthrough -c:v libx264 -crf 32 -g 60 -c:a aac -b:a 48k -ac 2
# Its Dolby begins 1.5 seconds in, and all of it is one piece.
make dolby.mkv -af "atrim=1.5" -c:v libx264 -preset veryslow -crf 32 -x264-params "keyint=9999:scenecut=0" -c:a ac3 -b:a 64k -ac 2 -cluster_time_limit 1000 -cues_to_front 1
# A recording that was cut two seconds in, a second before its next keyframe. A few pictures after that are shown before it, and lean on what is gone.
ffmpeg -v error -y -f lavfi -i "${picture/d=12/d=14}" -f lavfi -i "${sound/d=12/d=14}" -vf "geq=lum='if(lt(hypot(X-20-mod(floor(T*4)*23\,280)\,Y-90)\,10)\,235\,40+14*floor(max(T-2\,0)))':cb=128:cr=128" \
    -map 0:v -map 1:a -map_metadata -1 -fflags +bitexact -c:v libx264 -crf 32 -x264-params "open-gop=1:keyint=75:min-keyint=75:scenecut=0:bframes=3:b-adapt=0" -c:a aac -b:a 48k -ac 2 cut.ts
python3 - <<'END'
import subprocess
at=[l.split(",") for l in subprocess.check_output("ffprobe -v error -select_streams a -show_entries packet=pts_time,pos -of csv=p=0 cut.ts".split(),text=True).split()]
first=next(int(p[1]) for p in at if p[1]!="N/A" and float(p[0])>=float(at[0][0])+2)
data=open("cut.ts","rb").read(); open("cut.ts","wb").write(data[first//188*188:])
END
# Each keyframe is followed by pictures that are shown before it and lean on earlier ones, as on most Blu-rays.
make open.mkv -c:v libx264 -crf 32 -x264-params "open-gop=1:keyint=75:min-keyint=75:scenecut=0:bframes=3:b-adapt=0" -c:a aac -b:a 48k -ac 2
make h264.flv -c:v libx264 -crf 30 -g 60 -c:a aac -b:a 48k -ac 2
make dts.mp4 -c:v libx264 -crf 30 -g 60 -c:a dca -b:a 768k -ac 2 -strict -2
make truehd.mp4 -c:v libx264 -crf 30 -g 60 -c:a truehd -ac 2 -strict -2
make xvid.avi -c:v libxvid -q:v 6 -g 60 -bf 2 -c:a libmp3lame -b:a 48k
make wmv2.wmv -c:v wmv2 -q:v 5 -g 60 -c:a wmav2 -b:a 48k
make mpeg2.mpg -c:v mpeg2video -q:v 6 -g 15 -bf 2 -c:a mp2 -b:a 64k -ac 2
# In two halves, each a fiftieth of a second after the other, in a file that doesn't say so. The bars move, or nothing would show.
ffmpeg -v error -y -f lavfi -i "nullsrc=s=320x180:r=50:d=12,format=yuv420p,geq=lum='if(lt(mod(X+T*200\,80)\,30)*gt(Y\,20)\,200\,40+14*floor(T))':cb=128:cr=128" -f lavfi -i "$sound" \
    -vf "tinterlace=interleave_top,setfield=tff" -c:v mpeg2video -flags +ildct+ilme -top 1 -q:v 6 -g 15 -bf 2 -c:a mp2 -b:a 64k -ac 2 -map_metadata -1 -fflags +bitexact combs.mkv
# The same in H.264, which Apple's player would show as it is.
ffmpeg -v error -y -f lavfi -i "nullsrc=s=320x180:r=50:d=12,format=yuv420p,geq=lum='if(lt(mod(X+T*200\,80)\,30)*gt(Y\,20)\,200\,40+14*floor(T))':cb=128:cr=128" -f lavfi -i "$sound" \
    -vf "tinterlace=interleave_top,setfield=tff" -c:v libx264 -preset slow -crf 26 -g 50 -x264-params tff=1 -c:a aac -b:a 48k -ac 2 -map_metadata -1 -fflags +bitexact halves.mkv
# Stored like that too, but each picture is whole, as on many discs. Two bright rows and two dark ones move down by one row a picture. Whoever makes a
# picture of every second row only gets half of them right.
ffmpeg -v error -y -f lavfi -i "nullsrc=s=320x180:r=25:d=12,format=yuv420p,geq=lum='if(lt(Y\,20)\,40+14*floor(T)\,if(lt(mod(Y+N\,4)\,2)\,180\,60))':cb=128:cr=128" -f lavfi -i "$sound" \
    -vf "setfield=tff" -c:v libx264 -preset slow -crf 22 -g 50 -x264-params tff=1 -c:a aac -b:a 48k -ac 2 -map_metadata -1 -fflags +bitexact whole.mkv
for film in combs.mkv halves.mkv whole.mkv; do
    python3 -c "f='$film'; d=bytearray(open(f,'rb').read()); i=d.index(b'\x9a\x81\x01\x9d'); d[i+2]=0; d[i+5]=2; open(f,'wb').write(d)"
done
ffmpeg -v error -y -i halves.mkv -c copy -map_metadata -1 -fflags +bitexact -movflags +faststart halves.mp4
# HDR in an MP4 that has no label for its colours. Only its pictures say what they are.
ffmpeg -v error -y -f lavfi -i "${picture/d=12/d=2}" -map_metadata -1 -fflags +bitexact -c:v libx265 -pix_fmt yuv420p10le -crf 34 -tag:v hvc1 -movflags +faststart \
    -x265-params "log-level=error:keyint=50:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc" -color_primaries bt2020 -color_trc smpte2084 -colorspace bt2020nc unlabelled.mp4
# Four greys in HDR, from left to right about 5, 92, 203 and 983 nits, in an MP4 that says so.
ffmpeg -v error -y -f lavfi -i "nullsrc=s=640x360:r=24:d=2,format=yuv420p10le,geq=lum='64+876*if(lt(X\,160)\,0.25\,if(lt(X\,320)\,0.5\,if(lt(X\,480)\,0.58\,0.75)))':cb=512:cr=512" -map_metadata -1 -fflags +bitexact \
    -c:v libx265 -pix_fmt yuv420p10le -crf 12 -tag:v hvc1 -movflags +faststart -x265-params "log-level=error:keyint=24:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc" \
    -color_primaries bt2020 -color_trc smpte2084 -colorspace bt2020nc greys.mp4
python3 -c "d=open('unlabelled.mp4','rb').read(); assert d.count(b'colrnclx')==1; open('unlabelled.mp4','wb').write(d.replace(b'colrnclx',b'freenclx'))"
make vp9.webm -c:v libvpx-vp9 -crf 40 -b:v 0 -g 60 -c:a libopus -b:a 32k
make av1.mkv -c:v libsvtav1 -crf 45 -g 60 -svtav1-params log-level=0 -c:a libopus -b:a 32k 2>/dev/null
make deep.mkv -c:v libx264 -profile:v high10 -pix_fmt yuv420p10le -crf 30 -g 60 -c:a flac -ac 1
picture="${picture/320x180/1920x1080}" make large.mkv -c:v libx264 -profile:v high10 -pix_fmt yuv420p10le -preset slow -crf 30 -g 60 -c:a flac -ac 1
make full.mkv -c:v libx265 -pix_fmt yuv422p12le -crf 32 -x265-params "log-level=error:keyint=60" -c:a flac -ac 1
make prores.mov -vf scale=160:90 -c:v prores_ks -profile:v proxy -c:a pcm_s16le -ar 8000 -t 8
# Each cut has a keyframe 0.6 seconds after another, which is long before the next piece begins.
make cuts.mp4 -c:v libx264 -preset slow -crf 30 -x264-params "keyint=250:min-keyint=1:scenecut=0" -force_key_frames 0,0.6,4,4.6,8,8.6 -c:a aac -b:a 48k -ac 2
# An MKV that was never finished: no length, and no list of places.
make unfinished.mkv -c:v libx264 -crf 30 -g 60 -c:a aac -b:a 48k -f matroska -live 1
# Its sound goes on for more than a minute after the last picture. Its brightness starts over every 12 seconds.
ffmpeg -v error -y -f lavfi -i "${picture/d=12/d=70}" -f lavfi -i "${sound/d=12/d=140}" -vf "geq=lum='if(lt(hypot(X-20-mod(floor(T*4)*23\,280)\,Y-90)\,10)\,235\,40+14*mod(floor(T)\,12))':cb=128:cr=128" \
    -map 0:v -map 1:a -map 1:a -map_metadata -1 -fflags +bitexact -max_interleave_delta 0 -c:v libx264 -preset veryslow -crf 34 -g 50 \
    -c:a:0 libopus -b:a:0 16k -c:a:1 aac -b:a:1 24k -ac 1 longsound.mkv
# The same as a broadcast, which lists nothing, with up to 21 seconds between two keyframes.
ffmpeg -v error -y -i longsound.mkv -map 0:v -map 0:a:1 -map_metadata -1 -fflags +bitexact -c:v libx264 -preset veryslow -crf 36 \
    -x264-params "keyint=9999:min-keyint=1:scenecut=0" -force_key_frames 0,2,4,6,8,25,27,29,50,52,54,56,58,60,62,64,66,68 -c:a copy rarekeys.ts
# Noise of its own in each of six channels. It is small here, and about two megabytes for each piece once it is stored without loss.
noise="aevalsrc=exprs='R(0)|R(1)|R(2)|R(3)|R(4)|R(5)':c=5.1:s=48000:d=12"
sound="${noise//R(/0.4*random(}" make noise.mkv -c:v libx264 -crf 34 -g 50 -c:a libopus -b:a 96k
# DASH, as one list with a film and a sound of their own.
make film.mpd -c:v libx264 -crf 30 -g 50 -c:a aac -b:a 48k -f dash -seg_duration 4 -use_timeline 1 \
    -init_seg_name 'dash_$RepresentationID$.mp4' -media_seg_name 'dash_$RepresentationID$_$Number$.m4s'
# Someone talks from 3 to 5, from 8 to 10 and from 30 to 32 seconds, four syllables a second in the middle channel. A rumble goes on all
# the time. The MKV is longer, because mpv hands over several seconds of sound at once after a jump.
talk="aevalsrc=exprs='R|R|0.3*sin(2*PI*1000*t)*(0.5-0.5*cos(8*PI*t))*(between(t\,3\,5)+between(t\,8\,10)+between(t\,30\,32))|R|R|R':c=5.1:s=48000:d=LAST"
talk=${talk//R/0.2*sin(2*PI*90*t)}
for film in 12:talk.mp4 36:talk.mkv; do
    last=${film%:*}
    ffmpeg -v error -y -f lavfi -i "${picture/d=12/d=$last}" -f lavfi -i "${talk/LAST/$last}" -map_metadata -1 -fflags +bitexact -c:v libx264 -crf 34 -g 50 -c:a ac3 -b:a 192k \
        -movflags +faststart ${film#*:}
done
# A voice (flite) says "Where have you been all this time?" at 3 and at 8 seconds, over the same rumble.
ffmpeg -v error -y -f lavfi -i "$picture" -f s16le -ar 16000 -ac 1 -i ../../scripts/converter-tests/voice.raw -f lavfi -i "aevalsrc=0.05*sin(2*PI*90*t):s=48000:d=12" \
    -filter_complex "[1]aresample=48000,asplit[a][b];[a]adelay=3000[c];[b]adelay=8000[d];[2][c][d]amix=inputs=3:normalize=0:duration=first,pan=5.1|FC=c0[s]" -map 0:v -map "[s]" \
    -map_metadata -1 -fflags +bitexact -c:v libx264 -crf 34 -g 50 -c:a ac3 -b:a 192k voice.mkv
# The talk with two subtitles of its own.
lines=$(mktemp -d)
printf '1\n00:00:03,000 --> 00:00:05,000\nOne\n' > "$lines/one.srt"
printf '1\n00:00:03,000 --> 00:00:05,000\nEins\n' > "$lines/two.srt"
ffmpeg -v error -y -i talk.mp4 -i "$lines/one.srt" -i "$lines/two.srt" -map 0 -map 1 -map 2 -c copy -c:s mov_text -metadata:s:s:0 language=eng -metadata:s:s:1 language=ger \
    -map_metadata -1 -fflags +bitexact -movflags +faststart lines.mp4
rm -r "$lines"
# What anime is often released as: ten bits in H.264, two FLACs of different depths, two subtitles, a font, and the picture behind them.
# Only smaller, because the simulator stores it again without a chip for that.
subtitles=$(mktemp -d)
printf '%s\n' '[Script Info]' 'ScriptType: v4.00+' 'PlayResX: 1920' 'PlayResY: 1080' '' '[V4+ Styles]' \
    'Format: Name, Fontname, Fontsize, PrimaryColour, OutlineColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding' \
    'Style: Default,Arial,70,&H00FFFFFF,&H00000000,0,0,1,3,1,2,20,20,40,1' '' '[Events]' \
    'Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text' 'Dialogue: 0,0:00:05.00,0:00:09.00,Default,,0,0,0,,A line' > "$subtitles/a.ass"
head -c 20000 /dev/zero > "$subtitles/a.ttf"
ffmpeg -v error -y -f lavfi -i "nullsrc=s=320x180:r=24000/1001:d=36,format=yuv420p,geq=lum='if(lt(hypot(X-20-mod(floor(T*4)*23\,280)\,Y-90)\,10)\,235\,40+5*floor(T))':cb=128:cr=128" \
    -f lavfi -i "sine=f=440:r=48000:d=36" -i "$subtitles/a.ass" -map 1:a -map 2 -map 2 -map 0:v -map 1:a -attach "$subtitles/a.ttf" -metadata:s:t mimetype=font/ttf \
    -map_metadata -1 -fflags +bitexact -vf scale=960:540:flags=neighbor,format=yuv420p10le -c:v libx264 -preset slow -profile:v high10 -refs 4 -bf 3 -crf 30 \
    -x264-params "keyint=240:open-gop=1" -color_primaries bt709 -color_trc bt709 -colorspace bt709 -c:s copy -c:a flac -ac 2 -sample_fmt:a:0 s32 -bits_per_raw_sample:a:0 24 \
    -sample_fmt:a:1 s16 -metadata:s:a:0 language=eng -metadata:s:a:1 language=jpn -metadata:s:s language=eng -disposition:a:1 default anime.mkv
rm -r "$subtitles"
# A wide film as a Blu-ray stores it, with 45 black lines above and below of 360. From 7 to 9 seconds it fills the whole picture, as some do.
ffmpeg -v error -y -f lavfi -i "nullsrc=s=640x360:r=25:d=14,format=yuv420p,geq=lum='if(between(Y\,45\,314)+between(T\,7\,8.99)\,60+mod(X+40*T\,160)\,16)':cb=128:cr=128" \
    -f lavfi -i "sine=f=440:r=48000:d=14" -map_metadata -1 -fflags +bitexact -c:v libx264 -crf 26 -g 50 -color_primaries bt709 -color_trc bt709 -colorspace bt709 \
    -c:a aac -b:a 48k -ac 2 -movflags +faststart bars.mp4
# Every picture says which one it is: ten blocks in its lower half, white for one, the lowest digit first. Above them something
# moves, for one second of four everywhere and otherwise only in a corner.
ffmpeg -v error -y -f lavfi -i "nullsrc=s=640x360:r=24:d=20,format=yuv420p,geq=lum='if(gt(Y\,199)\,if(gt(Y\,219)*bitand(N\,pow(2\,floor(X/64)))\,235\,16)\,60+mod(X+Y+7*N*max(lt(mod(N\,96)\,24)\,lt(max(X\,Y)\,96))\,120))':cb=128:cr=128" \
    -map_metadata -1 -fflags +bitexact -c:v libx264 -preset slow -crf 30 -g 48 -color_primaries bt709 -color_trc bt709 -colorspace bt709 -movflags +faststart counts.mp4
# The same as a film from a shop: 24000/1001 pictures a second, with times that are rounded to thousandths.
ffmpeg -v error -y -itsscale 1.001 -i counts.mp4 -f lavfi -i "sine=f=440:r=48000:d=20" -map 0:v -map 1:a -c:v copy -c:a aac -b:a 48k -ac 2 -fflags +bitexact counts.mkv
# And one that never had any sound.
ffmpeg -v error -y -itsscale 1.001 -i counts.mp4 -map 0:v -c copy -fflags +bitexact mute.mkv
# Held upright and stored on its side, as phones do: a quarter of a turn to the right is left to whoever shows it. Upright it is 360 by 640 with
# its upper half light, its lower half dark and a white block in the corner at the top left.
turned=$(mktemp -d)
ffmpeg -v error -y -f lavfi -i "nullsrc=s=360x640:r=24:d=4,format=yuv420p,geq=lum='if(lt(X\,90)*lt(Y\,90)\,235\,if(lt(Y\,320)\,150\,40))':cb=128:cr=128" -vf "transpose=cclock" \
    -map_metadata -1 -fflags +bitexact -c:v libx264 -crf 24 -g 48 -color_primaries bt709 -color_trc bt709 -colorspace bt709 "$turned/a.mp4"
ffmpeg -v error -y -display_rotation 270 -i "$turned/a.mp4" -c copy -map_metadata -1 -fflags +bitexact -movflags +faststart turned.mp4
rm -r "$turned"
