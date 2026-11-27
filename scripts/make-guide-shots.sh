#!/bin/bash
# Makes the pictures of the website's guide (crates/server/web/img/guide/):
# the game's own screens, in its three languages, captured from a debug
# build (its `--preview` screens, and a demo ride) at 1920 x 1080, where
# its pages show whole, and kept at 1280 x 720, as WebP.
#
#   cargo build -p rustine-godot && scripts/make-guide-shots.sh
#
# Needs Godot (GODOT, else `godot`), xvfb-run and ImageMagick (`convert`);
# a software renderer will do (VK_DRIVER_FILES names Mesa's lavapipe).
# Each run is a first start in its language (the system's, as the
# environment says it): nothing marked new, nothing remembered.
# Again after a change to a screen the guide shows.
set -euo pipefail
cd "$(dirname "$0")/.."
godot=${GODOT:-godot}
out=crates/server/web/img/guide
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
[ -d godot/.godot ] || timeout 180 "$godot" --headless --path godot --import >/dev/null 2>&1 </dev/null || true

locale_of() {
    case $1 in
        fr) echo fr_FR.UTF-8 ;;
        de) echo de_DE.UTF-8 ;;
        *) echo en_GB.UTF-8 ;;
    esac
}

shot() { # LANG NAME GAME-OPTIONS…
    local lang=$1 name=$2
    shift 2
    local home=$work/$lang-$name
    mkdir -p "$home" "$out/$lang"
    LC_ALL=$(locale_of "$lang") LANG=$(locale_of "$lang") LANGUAGE=$lang \
        XDG_CONFIG_HOME=$home/config XDG_DATA_HOME=$home/data timeout 600 \
        xvfb-run -a -s "-screen 0 1920x1080x24" "$godot" --path godot -- \
        --no-update --size 1920x1080 "$@" --screenshot "$home/shot.png" </dev/null >"$home/log" 2>&1 || true
    if [ -f "$home/shot.png" ]; then
        convert "$home/shot.png" -resize 1280x720 -quality 84 -define webp:method=6 "$out/$lang/$name.webp"
    else
        echo "no picture of $name in $lang:" >&2
        tail -n 5 "$home/log" >&2
        return 1
    fi
}

for lang in fr en de; do
    # A road of the game's own, written by a first run: the Col du Firn.
    seed=$work/$lang-seed
    mkdir -p "$seed"
    XDG_CONFIG_HOME=$seed/config XDG_DATA_HOME=$seed/data timeout 600 \
        xvfb-run -a -s "-screen 0 1600x900x24" "$godot" --path godot -- \
        --no-update --no-bluetooth --size 640x360 --preview routes --screenshot "$seed/shot.png" \
        --screenshot-after 2 </dev/null >"$seed/log" 2>&1 || true
    firn=$(ls "$seed"/data/rustine/generated/col-du-firn-*.route.json | head -n 1)

    # Three at a time: a software renderer takes every thread it finds.
    shot "$lang" welcome --no-bluetooth --preview welcome --screenshot-after 5 &
    shot "$lang" home --no-bluetooth --preview home --screenshot-after 6 &
    shot "$lang" routes --no-bluetooth --preview routes --screenshot-after 6 &
    wait
    # The ride looks for the devices, to show their sign.
    shot "$lang" ride --demo --route "$firn" --at 6.6 --hour 16 --weather fine --screenshot-after 14 &
    shot "$lang" hud --no-bluetooth --preview hud --screenshot-after 6 &
    shot "$lang" trainer --no-bluetooth --preview trainer --screenshot-after 5 &
    wait
    shot "$lang" training --no-bluetooth --preview training --screenshot-after 6 &
    shot "$lang" fitness --no-bluetooth --preview fitness --screenshot-after 6 &
    shot "$lang" video --no-bluetooth --preview video --screenshot-after 5 &
    wait
    shot "$lang" people --no-bluetooth --preview people --screenshot-after 6 &
    shot "$lang" achievements --no-bluetooth --preview achievements --screenshot-after 6 &
    wait
done
ls -l "$out"/*/ | grep -c webp
