#!/bin/sh
# Regenerates the icons from assets/icon/rustine.svg: the game's
# (godot/icon.png for its window, godot/icon.ico for its window on Windows,
# its executable and its installer), the website's favicon, and a large
# PNG for where a picture of the application is asked for (a project page,
# the application a server registers with Strava), and the logo of the
# server's mails, and the icons of the companion's web app; and the
# website's hills, as its still picture has them, above and under a
# mail's message. The results are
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
# A mail's message lies on paper between the website's hills
# (crates/server/web/hero.svg, their shapes and colours): above it, the
# sky, the sun setting between two hills and the first hills; under it,
# the hills rising from the paper's colour down to the last band, the
# night's, which the mail ends on. Pictures above and under the message,
# never behind it: many mail readers show none behind (Outlook on the web
# among them). Each as high as makes whole pixels at 1200 wide, else the
# last row would blend with what comes next.
cat >"$tmp/mail-sky.svg" <<'SVG'
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1600 260">
  <rect width="1600" height="260" fill="#f2dcb3"/>
  <polygon points="1000,90 1045,12 1135,12 1180,90 1135,168 1045,168" fill="#f8ecd2"/>
  <polygon points="0,230 250,60 520,210 800,90 1090,220 1370,70 1600,170 1600,260 0,260" fill="#c9cfa4"/>
</svg>
SVG
cat >"$tmp/mail-hills.svg" <<'SVG'
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1600 400">
  <rect width="1600" height="400" fill="#fbf5ea"/>
  <polygon points="0,170 250,60 520,150 800,80 1090,160 1370,70 1600,130 1600,400 0,400" fill="#c9cfa4"/>
  <polygon points="0,200 310,70 620,190 930,85 1250,200 1600,115 1600,400 0,400" fill="#93b48b"/>
  <polygon points="0,285 400,190 800,275 1200,195 1600,265 1600,400 0,400" fill="#2a9d8f"/>
  <polygon points="0,360 1600,305 1600,400 0,400" fill="#264653"/>
</svg>
SVG
# The companion's web app (crates/server/web/app/), which a phone puts on
# its home screen: the patch to the edges of its square, as the phone
# rounds the corners itself (and an iPhone paints black what an icon
# leaves empty).
cat >"$tmp/app.svg" <<'SVG'
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">
  <rect width="256" height="256" fill="#e76f51"/>
  <rect x="50" y="50" width="156" height="156" rx="36" fill="#2b2d42"/>
  <circle cx="128" cy="128" r="45" fill="none" stroke="#fbf5ea" stroke-width="15"/>
  <circle cx="128" cy="128" r="10" fill="#fbf5ea"/>
</svg>
SVG
for size in 180 192 512; do
    rsvg-convert -w "$size" -h "$size" "$tmp/app.svg" -o "crates/server/web/app/icon-$size.png"
done
rsvg-convert -w 1200 "$tmp/mail-sky.svg" -o crates/server/assets/mail-sky.png
rsvg-convert -w 1200 "$tmp/mail-hills.svg" -o crates/server/assets/mail-hills.png
ls -l assets/icon/rustine-512.png godot/icon.png godot/icon.ico crates/server/assets/mail-logo.png crates/server/assets/mail-sky.png crates/server/assets/mail-hills.png crates/server/web/app/icon-*.png
