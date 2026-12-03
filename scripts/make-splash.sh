#!/bin/bash
# Writes crates/godot/assets/splash/*.webp: the pictures the game's
# Accueil shows before it has its server's (`menus/splash.rs`), the
# game's own places only, captured by the game itself: four roads of
# Listenbourg (the Col du Firn under its snow, the others in summer), the
# Voie céleste by night. The velodrome's
# (velodrome.webp) is the website's own picture, copied from
# crates/server/web/img/. Runs where the game runs in software (Xvfb and
# Mesa's lavapipe, as the box does), once `cargo build -p rustine-godot`
# has built the library; takes a few minutes. The result is committed.
#
#     scripts/make-splash.sh [GODOT]
#
# OUT names another folder to write them to.
set -euo pipefail
godot=${1:-${GODOT:-godot}}
cd "$(dirname "$0")/.."
out=${OUT:-crates/godot/assets/splash}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/config/rustine" "$tmp/data"
echo '{"language": "fr", "weight_kg": 72}' >"$tmp/config/rustine/config.json"
export XDG_CONFIG_HOME=$tmp/config XDG_DATA_HOME=$tmp/data
export VK_DRIVER_FILES=${VK_DRIVER_FILES:-/usr/share/vulkan/icd.d/lvp_icd.json}

# NAME AFTER OPTIONS...: one picture, 1600 by 900, without the HUD.
shot() {
    local name=$1 after=$2
    shift 2
    timeout 900 xvfb-run -a -s "-screen 0 1600x900x24" "$godot" --path godot -- \
        --no-bluetooth --no-update --size 1600x900 --demo --clean "$@" \
        --screenshot "$tmp/$name.png" --screenshot-after "$after" </dev/null >"$tmp/$name.log" 2>&1 ||
        { tail -n 20 "$tmp/$name.log"; exit 1; }
}

# The first run writes Listenbourg's roads (generated/), which the others ride.
shot first 5
generated=$tmp/data/rustine/generated
summer=(--season summer --weather fine)
shot erg 40 --route "$generated/grand-erg-1.route.json" --at 10 --hour 17 "${summer[@]}"
shot firn 40 --route "$generated/col-du-firn-1.route.json" --at 9 --hour 11 --season winter --weather fine
shot glutberg 40 --route "$generated/le-glutberg-1.route.json" --at 15 --hour 18 "${summer[@]}"
shot lumen 40 --route "$generated/la-voie-celeste-2.route.json" --at 8 --weather fine
shot lurenberg 40 --route "$generated/col-du-lurenberg-1.route.json" --at 14 --hour 16 "${summer[@]}"

mkdir -p "$out"
for name in erg firn glutberg lumen lurenberg; do
    magick "$tmp/$name.png" -resize 960x540 -strip -quality 78 "$out/$name.webp"
done
cp crates/server/web/img/velodrome.webp "$out/velodrome.webp"
ls -l "$out"
