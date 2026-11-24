#!/bin/sh
# Writes crates/godot/assets/flags.png: the flag of every country a rider
# may say they are from (rustine_net::countries::CODES, in that order),
# sixteen to a row, each 64 by 48 pixels with a border of ink, from
# flag-icons (MIT, by Panayiotis Lipiridis and its contributors: its
# licence is crates/godot/assets/FLAGS-LICENSE.txt, which the notices
# carry); and after them Listenbourg's, the game's own
# (crates/godot/assets/listenbourg.svg), which its pacers fly. The argument
# is the unpacked npm package, made in a directory of its own:
#
#     npm pack flag-icons@7.6.0 && tar xzf flag-icons-7.6.0.tgz
#     scripts/make-flags.sh path/to/package
#
# The result is committed, so that building needs neither tool. Needs
# rsvg-convert (librsvg2-bin) and ImageMagick.
set -eu
package=$(cd "$1" && pwd)
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
codes=$(sed -n '/^pub const CODES/,/^];/p' crates/net/src/countries.rs | grep -o '"[A-Z][A-Z]"' | tr -d '"')
k=0
for code in $codes; do
    lower=$(echo "$code" | tr 'A-Z' 'a-z')
    name=$(printf '%03d' "$k")
    rsvg-convert -w 62 -h 46 "$package/flags/4x3/$lower.svg" -o "$tmp/flag.png"
    magick "$tmp/flag.png" -background none -gravity center -extent 62x46 \
        -bordercolor '#2b2d42' -border 1 "PNG32:$tmp/$name.png"
    k=$((k + 1))
done
rsvg-convert -w 62 -h 46 crates/godot/assets/listenbourg.svg -o "$tmp/flag.png"
magick "$tmp/flag.png" -background none -gravity center -extent 62x46 \
    -bordercolor '#2b2d42' -border 1 "PNG32:$tmp/$(printf '%03d' "$k").png"
k=$((k + 1))
montage "$tmp"/[0-9]*.png -tile 16x -geometry 64x48+0+0 -background none \
    -define png:compression-level=9 PNG32:crates/godot/assets/flags.png
cp "$package/LICENSE" crates/godot/assets/FLAGS-LICENSE.txt
echo "$k flags"
ls -l crates/godot/assets/flags.png
