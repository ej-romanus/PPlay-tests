#!/bin/bash
# Makes the soft shade behind the play symbol on a still, icon-play-shade: the shape of icon-play at 38 points, black, blurred by 5
# points and half see-through, one point lower than the middle of its 76. Needs ImageMagick.
set -e
cd "$(dirname "$0")/../App/Look/Look.xcassets/Icons"
shape=$(sed 's/.* d="\([^"]*\)".*/\1/' icon-play.imageset/play.svg)
for scale in 2 3; do
    # Drawn four times as large, and one of the symbol's 24 steps is 38 / 24 points.
    big=$((scale * 4))
    convert -size $((76 * big))x$((76 * big)) xc:black -fill white \
        -draw "translate $((19 * big)),$((20 * big)) scale $(awk "BEGIN { print 38 / 24 * $big, 38 / 24 * $big }" | tr ' ' ',') path '$shape'" \
        -blur 0x$((5 * big)) -resize 25% -evaluate multiply 0.5 mask.png
    convert -size $((76 * scale))x$((76 * scale)) xc:black mask.png -alpha off -compose CopyOpacity -composite -depth 8 -strip \
        PNG32:"icon-play-shade.imageset/play-shade@${scale}x.png"
    rm mask.png
done
