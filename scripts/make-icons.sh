#!/bin/sh
# Regenerates the icons from assets/icon/rustine.svg: the game's
# (godot/icon.png for its window, godot/icon.ico for its window on Windows,
# its executable and its installer), the website's favicon, and a large
# PNG for where a picture of the application is asked for (a project page,
# the application a server registers with Strava), and the logo of the
# server's mails. The results are
# committed, so that building needs neither tool. Needs rsvg-convert
# (librsvg2-bin) and icotool (icoutils).
set -eu
cd "$(dirname "$0")/.."
svg=assets/icon/rustine.svg
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
for size in 16 24 32 48 64 128 256 512; do
    rsvg-convert -w "$size" -h "$size" "$svg" -o "$tmp/$size.png"
done
cp "$tmp/512.png" assets/icon/rustine-512.png
cp "$tmp/256.png" godot/icon.png
# The 256 px image is stored as a PNG, as Windows expects of large icons.
icotool -c -o godot/icon.ico "$tmp/16.png" "$tmp/24.png" "$tmp/32.png" "$tmp/48.png" "$tmp/64.png" "$tmp/128.png" --raw="$tmp/256.png"
cp "$svg" crates/server/web/favicon.svg
# The mails' logo: a PNG, which every mail reader shows (an SVG not).
cp "$tmp/128.png" crates/server/assets/mail-logo.png
ls -l assets/icon/rustine-512.png godot/icon.png godot/icon.ico crates/server/assets/mail-logo.png
