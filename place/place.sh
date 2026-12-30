# place.sh: three tiny made-up films and what Apple's decoder says about them. FF: an ffmpeg with libx265
set -e; cd "$(dirname "$0")"; FF=${FF:-ffmpeg}
one() { "$FF" -v error -y -f lavfi -i testsrc2=s=1280x720:r=24:d=1 -c:v libx265 -tag:v hvc1 -pix_fmt yuv420p10le -x265-params "log-level=none:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc$2" $1.mp4; }
one silent ""; one topleft ":chromaloc=2"; one left ":chromaloc=0"
swiftc -O place.swift -o place && ./place silent.mp4 topleft.mp4 left.mp4
