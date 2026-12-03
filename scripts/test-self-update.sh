#!/bin/sh
# The game updating itself, end to end, under Wine on Linux: no display, no
# Windows machine.
#
#   1. builds the Windows game twice, as this version and as the next patch
#      version, both looking for releases on a local web server and trusting
#      a throwaway key;
#   2. installs the first one, publishes the second with a signed manifest;
#   3. checks that a manifest signed with another key changes nothing;
#   4. starts the installed game: it finds the release, and installs
#      nothing before it is asked to;
#   5. plays the player: Enter on the offer, and the second one is
#      installed over the game that stays open; Enter on "restart", and
#      the second one runs. Without xdotool to press the keys, the game
#      is started again as a machine nobody sits at (--unattended-update)
#      and does both by itself.
#
# FROM=vX.Y.Z (a tag) makes the first game that version, built from its
# own tree by its own Makefile, with what that tag's build takes.
# FROM=v0.26.0 DLSS=1 is the last Bevy game, as it was published: the
# passage from it to the Godot game, which also checks that the new game
# finds what the old one kept (its routes, its settings) and that nothing
# of NVIDIA's stays.
#
# RUSTINE_TEST_SHOTS=DIR keeps a picture of the screen at each step there
# (needs xwd and ImageMagick's convert).
#
# Slow: two release builds. Cargo.toml (and the version the Godot export
# writes) is edited for the second build and put back. Needs wine (64-bit),
# xvfb-run, makensis, minisign, cargo-about, Vulkan's software renderer
# (lavapipe), and what scripts/game.sh needs.
set -eu
# One X display for the whole run, of its own: the game the installer
# starts again needs it as much as the first one, and on the display of
# whoever runs the test (an ssh session that forwards one) the games would
# show there and take that person's clicks and keys. WATCH=1 shows them on
# the display there is.
if [ -z "${WATCH:-}" ] && [ -z "${SELF_UPDATE_DISPLAY:-}" ]; then
    export SELF_UPDATE_DISPLAY=1
    exec xvfb-run -a -s "-screen 0 1280x800x24" "$0" "$@"
fi
cd "$(dirname "$0")/.."
root=$PWD
port=${RUSTINE_TEST_PORT:-8099}
game=$(scripts/game.sh dir windows)
this=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
from=${FROM:-}
if [ -n "$from" ]; then
    this=$(git show "$from:Cargo.toml" | sed -n 's/^version = "\(.*\)"/\1/p' | head -n 1)
fi
next=$(echo "$this" | awk -F. '{ printf "%d.%d.%d", $1, $2, $3 + 1 }')

work=$(mktemp -d)
WINEPREFIX=$work/wine
mkdir -p "$WINEPREFIX" "$work/www/download/windows" "$work/keys"
export WINEPREFIX WINEDEBUG=-all WINEDLLOVERRIDES="mscoree=;mshtml="
cp Cargo.toml Cargo.lock godot/export_presets.cfg "$work/"
server_pid=
cleanup() {
    cp "$work/Cargo.toml" "$work/Cargo.lock" "$root/"
    cp "$work/export_presets.cfg" "$root/godot/"
    [ -z "$server_pid" ] || kill "$server_pid" 2>/dev/null || true
    wineserver -k 2>/dev/null || true
    [ -z "$from" ] || git worktree remove --force "$work/from" 2>/dev/null || true
    rm -rf "$work"
}
trap cleanup EXIT

step() { echo "== $*"; }
profile="$WINEPREFIX/drive_c/users/$(id -un)"
app="$profile/AppData/Local/Programs/Rustine"
log="$profile/AppData/Local/Rustine/data/logs/rustine.log"
fail() {
    echo "FAILED: $*" >&2
    # The game before the last one that started: its log was set aside.
    if [ -f "${log%.log}.previous.log" ]; then
        echo "--- the log of the game before:" >&2
        grep -vE '^ +([0-9]+:|at ) ' "${log%.log}.previous.log" | tail -n 20 | cut -c1-240 >&2
    fi
    if [ -f "$log" ]; then
        echo "--- the game's log:" >&2
        grep -vE '^ +([0-9]+:|at ) ' "$log" | tail -n 20 | cut -c1-240 >&2
    else
        echo "--- the game wrote no log" >&2
    fi
    exit 1
}
# The version an executable says it is, from its resources.
version_of() { strings -el "$1" | grep -A1 '^ProductVersion$' | tail -n 1; }
# The game, drawn by Vulkan's software renderer (WGPU_BACKEND for the Bevy
# game of FROM: Wine's Direct3D 12 is not up to it), in a Wine virtual
# desktop (without one, Wine's display modes tripped an assertion of the
# Bevy game's window library). What the game starts, the installer then
# the next game, inherits both.
export WGPU_BACKEND=vulkan VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
play() { # play [ARGUMENTS OF THE GAME]
    wine explorer /desktop=rustine,1280x800 "$app/rustine.exe" --no-bluetooth --low "$@" >/dev/null 2>&1 &
}
# Waits for the game's log to say something, a minute and a half at most:
# a game under Wine on a busy machine may take long to start.
said() { # said PATTERN [SECONDS]
    tries=0
    until grep -q "$1" "$log" 2>/dev/null; do
        tries=$((tries + 1))
        [ "$tries" -le "${2:-90}" ] || return 1
        sleep 1
    done
}
# Ends every game, and waits for Wine to be done with them.
stop() {
    wineserver -k 2>/dev/null || true
    wineserver -w 2>/dev/null || true
    rm -f "$log"
}

minisign -G -W -p "$work/keys/release.pub" -s "$work/keys/release.key" >/dev/null
minisign -G -W -p "$work/keys/other.pub" -s "$work/keys/other.key" >/dev/null
# Where the focus of the menus goes, in the log: what a key presses.
export RUST_LOG=info,rustine_godot::menus=debug
RUSTINE_UPDATE_URL=http://127.0.0.1:$port/download
RUSTINE_UPDATE_KEYS=$(tail -n 1 "$work/keys/release.pub")
export RUSTINE_UPDATE_URL RUSTINE_UPDATE_KEYS
make notices
installer() { # installer VERSION OUT
    makensis -V1 -INPUTCHARSET UTF8 -DVERSION="$1" -DROOT="$root" -DGAME="$root/$game" \
        -DNOTICES="$root/dist/THIRD-PARTY-NOTICES.txt" -DOUT="$2" installer/windows/rustine.nsi
}

if [ -n "$from" ]; then
    step "build $this from $from, as it was published, then $next"
    git worktree add --detach "$work/from" "$from"
    # What its builds share with this tree's: only the time it takes.
    for dir in target target-dlss; do
        [ ! -d "$dir" ] || ln -s "$root/$dir" "$work/from/$dir"
    done
    make -C "$work/from" installer
    cp "$work/from/dist/rustine-setup-$this.exe" "$work/"
else
    step "build $this, then $next"
    scripts/game.sh windows
    installer "$this" "$work/rustine-setup-$this.exe"
fi
sed -i "0,/^version = \"[^\"]*\"/s//version = \"$next\"/" Cargo.toml
scripts/game.sh windows
installer "$next" "$work/www/download/windows/rustine-setup-$next.exe"
cp "$work/Cargo.toml" "$work/Cargo.lock" "$root/"
cp "$work/export_presets.cfg" "$root/godot/"

step "install $this"
wine "$work/rustine-setup-$this.exe" /S
[ "$(version_of "$app/rustine.exe")" = "$this" ] || fail "installed $(version_of "$app/rustine.exe"), not $this"
# What the player keeps from a game to the next: a route of theirs, and
# settings, one of them from a game that would come after.
config="$profile/AppData/Roaming/Rustine/config"
mkdir -p "$config/routes"
cp scripts/tests/village.route.json "$config/routes/"
printf '{"language":"de","trainer":{"difficulty_pct":70},"from_a_later_game":"kept"}\n' > "$config/config.json"
cp "$config/config.json" "$work/config.json"

python3 -m http.server "$port" --bind 127.0.0.1 --directory "$work/www" >/dev/null 2>&1 &
server_pid=$!
publish() { # publish KEY: the manifest of $next, signed with KEY
    scripts/make-manifest.sh "$next" "$work/www/download/windows/rustine-setup-$next.exe" \
        "http://127.0.0.1:$port/download/windows" "Version de test." > "$work/www/download/latest.json"
    rm -f "$work/www/download/latest.json.minisig"
    minisign -S -s "$1" -m "$work/www/download/latest.json" -t "rustine $next" >/dev/null
}

step "a release signed with another key is ignored"
publish "$work/keys/other.key"
play
said "update check: the manifest is not signed by a release key" || fail "the refusal is not in the log"
sleep 5
[ "$(version_of "$app/rustine.exe")" = "$this" ] || fail "the game installed a release it should not trust"
stop

step "a release signed with the build's key is offered, and waits to be asked for"
publish "$work/keys/release.key"
play
said "version $next is available" || fail "the game did not find the release"
# Long enough to see that nothing happens behind the player's back.
sleep 10
[ "$(version_of "$app/rustine.exe")" = "$this" ] || fail "the game installed a release nobody asked it to"
[ ! -e "$app/rustine.old.exe" ] || fail "the game was moved aside before anybody asked"

# A key for the game: without a window manager nothing has the keyboard,
# so Wine's desktop is given it first.
press() {
    window=$(xdotool search --name 'Wine desktop' | tail -n 1)
    [ -n "$window" ] || fail "no window to press $1 in"
    xdotool windowfocus --sync "$window" key "$1"
}
shot() {
    [ -z "${RUSTINE_TEST_SHOTS:-}" ] || xwd -silent -root | convert xwd:- "$RUSTINE_TEST_SHOTS/$1.png"
}
if command -v xdotool >/dev/null 2>&1; then
    step "the player says yes: the game installs it while it stays open"
    shot 1-offered
    # Again if the game did not hear it (under Wine, a game that has just
    # started may not have the keyboard yet): never once it has.
    for attempt in 1 2 3 4; do
        press Return
        # The Bevy game (FROM=v0.26.0) said it as it began to install.
        if said "downloading version $next\|installing version $next" 20; then break; fi
        [ "$attempt" -lt 4 ] || fail "the game did not hear Enter"
    done
    tries=0
    until grep -q "version $next is installed" "$log"; do
        tries=$((tries + 1))
        [ "$tries" -le 90 ] || fail "the game did not install $next"
        sleep 1
    done
    [ "$(version_of "$app/rustine.exe")" = "$next" ] || fail "the installer did not put $next in place"
    [ -e "$app/rustine.old.exe" ] || fail "the running game was not moved aside"
    # The new game is there, and waits for its player like the old one.
    sleep 5
    ! grep -q "Rustine $next " "$log" || fail "the new game started before anybody said so"
    shot 2-ready
    step "the player says \"restart\": the new game starts, the old one closes"
    # The new game, once it starts, sets the old one's log aside.
    for attempt in 1 2 3 4; do
        press Return
        if said "the new game is asked for\|Rustine $next " 20 \
            || grep -q "the new game is asked for" "${log%.log}.previous.log" 2>/dev/null; then
            break
        fi
        [ "$attempt" -lt 4 ] || fail "the game did not hear Enter"
    done
else
    stop
    step "asked to, the game installs it while it stays open, then starts the new one"
    play --unattended-update
fi
tries=0
until [ "$(version_of "$app/rustine.exe")" = "$next" ] && grep -q "Rustine $next " "$log" 2>/dev/null; do
    tries=$((tries + 1))
    [ "$tries" -le 90 ] || fail "the game did not become $next"
    sleep 2
done
echo "the game updated itself from $this to $next and started again:"
grep "Rustine $next " "$log" | head -n 1
shot 3-restarted
# The game that ran is the one that followed its own replacement: its log
# (the previous one, now) says so.
grep -q "version $next is installed" "$(dirname "$log")"/rustine.previous.log 2>/dev/null \
    || grep -q "version $next is installed" "$log" || fail "the old game did not see the installation through"
# What was moved aside goes once the old game has closed.
tries=0
while [ -e "$app/rustine.old.exe" ]; do
    tries=$((tries + 1))
    [ "$tries" -le 30 ] || fail "the old game is still there, moved aside"
    sleep 1
done
echo "the old game, moved aside for the installation, is gone"
[ -s "$app/rustine_godot.dll" ] || fail "the game's library is not there"
for file in nvngx_dlss.dll nvngx_dlssd.dll NVIDIA-DLSS-LICENSE.txt NVIDIA-DLSS-NOTICES.txt; do
    tries=0
    while [ -e "$app/$file" ] || [ -e "$app/$file.old" ]; do
        tries=$((tries + 1))
        [ "$tries" -le 30 ] || fail "$file of the game with DLSS is still there"
        sleep 1
    done
done
grep -q "1 route(s) in .*Rustine.config.routes" "$log" || fail "the new game did not find the player's route"
grep -q '"from_a_later_game": *"kept"' "$config/config.json" || fail "the settings were not kept"
grep -q '"language": *"de"' "$config/config.json" || fail "the language was not kept"
echo "the new game found the player's route and settings"
wine reg query 'HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustine' /v DisplayVersion | tr -d '\r' | grep DisplayVersion

echo "OK"
