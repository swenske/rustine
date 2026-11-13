#!/bin/sh
# Regenerates the icons from crates/client/assets/icon/rustine.svg: the PNG
# the game gives its window, the .ico of the Windows executable and of the
# installer, the same two for the Godot game (godot/icon.png and
# godot/icon.ico), the website's favicon, and a large PNG for where a picture of
# the application is asked for (a project page, the application a server
# registers with Strava). The results are committed, so that building needs
# neither tool. Needs rsvg-convert (librsvg2-bin) and icotool (icoutils).
set -eu
cd "$(dirname "$0")/../crates/client/assets/icon"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
for size in 16 24 32 48 64 128 256 512; do
    rsvg-convert -w "$size" -h "$size" rustine.svg -o "$tmp/$size.png"
done
cp "$tmp/64.png" rustine-64.png
cp "$tmp/512.png" rustine-512.png
# The 256 px image is stored as a PNG, as Windows expects of large icons.
icotool -c -o rustine.ico "$tmp/16.png" "$tmp/24.png" "$tmp/32.png" "$tmp/48.png" "$tmp/64.png" "$tmp/128.png" --raw="$tmp/256.png"
cp "$tmp/256.png" ../../../../godot/icon.png
cp rustine.ico ../../../../godot/icon.ico
cp rustine.svg ../../../server/web/favicon.svg
ls -l rustine-64.png rustine-512.png rustine.ico
