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
# RUSTINE_TEST_SHOTS=DIR keeps a picture of the screen at each step there
# (needs xwd and ImageMagick's convert).
#
# Slow: two release builds. Cargo.toml is edited for the second build and
# put back. Needs wine (64-bit), xvfb-run, makensis, minisign, cargo-about
# and Vulkan's software renderer (lavapipe).
set -eu
# One X display for the whole run: the game the installer starts again
# needs it as much as the first one.
if [ -z "${DISPLAY:-}" ]; then
    exec xvfb-run -a -s "-screen 0 1280x800x24" "$0" "$@"
fi
cd "$(dirname "$0")/.."
root=$PWD
port=${RUSTINE_TEST_PORT:-8099}
# Plainly, or with NVIDIA DLSS (DLSS=1): scripts/windows-game.sh.
exe=$(scripts/windows-game.sh exe)
beside=$(scripts/windows-game.sh beside)
this=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
next=$(echo "$this" | awk -F. '{ printf "%d.%d.%d", $1, $2, $3 + 1 }')

work=$(mktemp -d)
WINEPREFIX=$work/wine
mkdir -p "$WINEPREFIX" "$work/www/download/windows" "$work/keys"
export WINEPREFIX WINEDEBUG=-all WINEDLLOVERRIDES="mscoree=;mshtml="
cp Cargo.toml Cargo.lock "$work/"
server_pid=
cleanup() {
    cp "$work/Cargo.toml" "$work/Cargo.lock" "$root/"
    [ -z "$server_pid" ] || kill "$server_pid" 2>/dev/null || true
    wineserver -k 2>/dev/null || true
    rm -rf "$work"
}
trap cleanup EXIT

step() { echo "== $*"; }
profile="$WINEPREFIX/drive_c/users/$(id -un)"
app="$profile/AppData/Local/Programs/Rustine"
log="$profile/AppData/Local/Rustine/data/logs/rustine.log"
fail() {
    echo "FAILED: $*" >&2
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
# The game, drawn by Vulkan's software renderer (Wine's Direct3D 12 is not
# up to it), in a Wine virtual desktop (without one, Wine's display modes
# trip an assertion of the window library). What the game starts, the
# installer then the next game, inherits both.
export WGPU_BACKEND=vulkan VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
play() { # play [ARGUMENTS OF THE GAME]
    wine explorer /desktop=rustine,1280x800 "$app/rustine.exe" --no-bluetooth --low "$@" >/dev/null 2>&1 &
}

minisign -G -W -p "$work/keys/release.pub" -s "$work/keys/release.key" >/dev/null
minisign -G -W -p "$work/keys/other.pub" -s "$work/keys/other.key" >/dev/null
RUSTINE_UPDATE_URL=http://127.0.0.1:$port/download
RUSTINE_UPDATE_KEYS=$(tail -n 1 "$work/keys/release.pub")
export RUSTINE_UPDATE_URL RUSTINE_UPDATE_KEYS
mkdir -p dist
cargo about generate --locked --fail ${DLSS:+--features dlss} -o dist/THIRD-PARTY-NOTICES.txt about.hbs
installer() { # installer VERSION OUT
    makensis -V1 -INPUTCHARSET UTF8 -DVERSION="$1" -DROOT="$root" -DEXE="$root/$exe" \
        -DNOTICES="$root/dist/THIRD-PARTY-NOTICES.txt" ${beside:+-DBESIDE="$root/$beside"} \
        -DOUT="$2" installer/windows/rustine.nsi
}

step "build $this, then $next"
scripts/windows-game.sh build
installer "$this" "$work/rustine-setup-$this.exe"
sed -i "0,/^version = \"$this\"/s//version = \"$next\"/" Cargo.toml
scripts/windows-game.sh build
installer "$next" "$work/www/download/windows/rustine-setup-$next.exe"
cp "$work/Cargo.toml" "$work/Cargo.lock" "$root/"

step "install $this"
wine "$work/rustine-setup-$this.exe" /S
[ "$(version_of "$app/rustine.exe")" = "$this" ] || fail "installed $(version_of "$app/rustine.exe"), not $this"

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
sleep 25
[ "$(version_of "$app/rustine.exe")" = "$this" ] || fail "the game installed a release it should not trust"
grep -q "update check: the manifest is not signed by a release key" "$log" || fail "the refusal is not in the log"
wineserver -k 2>/dev/null || true
sleep 2

step "a release signed with the build's key is offered, and waits to be asked for"
publish "$work/keys/release.key"
play
sleep 25
grep -q "version $next is available" "$log" || fail "the game did not find the release"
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
    press Return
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
    press Return
else
    wineserver -k 2>/dev/null || true
    sleep 2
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
wine reg query 'HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustine' /v DisplayVersion | tr -d '\r' | grep DisplayVersion

echo "OK"
