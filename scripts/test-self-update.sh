#!/bin/sh
# The game updating itself, end to end, under Wine on Linux: no display, no
# Windows machine.
#
#   1. builds the Windows game twice, as this version and as the next patch
#      version, both looking for releases on a local web server and trusting
#      a throwaway key;
#   2. installs the first one, publishes the second with a signed manifest;
#   3. starts the installed game and waits for the second one to be
#      installed and running, all by itself;
#   4. checks that a manifest signed with another key changes nothing.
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
target=x86_64-pc-windows-gnu
exe=target/$target/release/rustine.exe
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
play() {
    wine explorer /desktop=rustine,1280x800 "$app/rustine.exe" --no-bluetooth --low >/dev/null 2>&1 &
}

minisign -G -W -p "$work/keys/release.pub" -s "$work/keys/release.key" >/dev/null
minisign -G -W -p "$work/keys/other.pub" -s "$work/keys/other.key" >/dev/null
RUSTINE_UPDATE_URL=http://127.0.0.1:$port/download
RUSTINE_UPDATE_KEYS=$(tail -n 1 "$work/keys/release.pub")
export RUSTINE_UPDATE_URL RUSTINE_UPDATE_KEYS
mkdir -p dist
cargo about generate --locked --fail -o dist/THIRD-PARTY-NOTICES.txt about.hbs
installer() { # installer VERSION OUT
    makensis -V1 -INPUTCHARSET UTF8 -DVERSION="$1" -DROOT="$root" -DEXE="$root/$exe" \
        -DNOTICES="$root/dist/THIRD-PARTY-NOTICES.txt" -DOUT="$2" installer/windows/rustine.nsi
}

step "build $this, then $next"
cargo build --release -p rustine-client --target $target
installer "$this" "$work/rustine-setup-$this.exe"
sed -i "0,/^version = \"$this\"/s//version = \"$next\"/" Cargo.toml
cargo build --release -p rustine-client --target $target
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

step "a release signed with the build's key installs itself"
publish "$work/keys/release.key"
play
tries=0
until [ "$(version_of "$app/rustine.exe")" = "$next" ] && grep -q "Rustine $next " "$log" 2>/dev/null; do
    tries=$((tries + 1))
    [ "$tries" -le 90 ] || fail "the game did not become $next"
    sleep 2
done
echo "the game updated itself from $this to $next and started again:"
grep "Rustine $next " "$log" | head -n 1
wine reg query 'HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustine' /v DisplayVersion | tr -d '\r' | grep DisplayVersion

echo "OK"
