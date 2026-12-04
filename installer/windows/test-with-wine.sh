#!/bin/sh
# Smoke test of the Windows installer under Wine, on Linux, without a
# display. Not a substitute for a real Windows machine, but it runs the
# installer's own logic:
#
#   1. a silent install, and what it leaves: files, shortcuts, registry;
#   2. a silent update over a "game" that is still running, as games up to
#      0.16 ask for it: the installer must wait for it, then replace it
#      and start the game again;
#   3. a silent update over a "game" that stays open, as games ask for it
#      now: the installer must not wait, move the game (and the library it
#      runs) aside, say how far it is, and start nothing;
#   4. the game started with settings that ask for Direct3D 12: it
#      starts again to draw with it, and starts all the same where that
#      cannot be, back on Vulkan by itself;
#   5. the game started again while it runs: the second start asks the
#      game there to come to the front, and ends;
#   6. a silent uninstall while the game runs: it asks the game to quit,
#      and takes away the start with the computer the game wrote (its
#      settings ask for it from step 4 on).
#
#   test-with-wine.sh dist/rustine-setup-0.3.0.exe
#
# The game the update starts again is the real one, drawn by Vulkan's
# software renderer (lavapipe) through Wine.
#
# Needs wine (64-bit), xvfb-run, x86_64-w64-mingw32-gcc and lavapipe.
set -eu
# One X display for the whole run: the game an update starts again
# outlives the installer that started it, and needs its display still.
if [ -z "${DISPLAY:-}" ]; then
    exec xvfb-run -a "$0" "$@"
fi
installer=$(realpath "${1:?usage: test-with-wine.sh INSTALLER}")
WINEPREFIX=$(mktemp -d)
export WINEPREFIX WINEDEBUG=-all WINEDLLOVERRIDES="mscoree=;mshtml="
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
work=$(mktemp -d)
trap 'wineserver -k 2>/dev/null || true; rm -rf "$WINEPREFIX" "$work"' EXIT

run() { "$@"; }
fail() { echo "FAILED: $*" >&2; exit 1; }
step() { echo "== $*"; }

profile="$WINEPREFIX/drive_c/users/$(id -un)"
app="$profile/AppData/Local/Programs/Rustine"
menu="$profile/AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Rustine"
logs="$profile/AppData/Local/Rustine/data/logs"
key='HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustine'
run_key='HKCU\Software\Microsoft\Windows\CurrentVersion\Run'
app_id_key='HKCU\Software\Classes\AppUserModelId\Rustine'

step "silent install"
run wine "$installer" /S || fail "the installer exited with $?"
for file in rustine.exe rustine_godot.dll LICENSE.txt THIRD-PARTY-NOTICES.txt uninstall.exe; do
    [ -s "$app/$file" ] || fail "$file is missing from $app"
done
grep -q "Godot Engine" "$app/THIRD-PARTY-NOTICES.txt" || fail "the notices say nothing of Godot"
[ -f "$menu/Rustine.lnk" ] || fail "no Start menu shortcut"
# Named in the installer's language, which is Wine's: one of the three.
light=$(find "$menu" -name 'Rustine (*).lnk' | wc -l)
[ "$light" -eq 1 ] || fail "$light lighter-graphics shortcuts, not one"
[ -f "$profile/Desktop/Rustine.lnk" ] || fail "no desktop shortcut"
run wine reg query "$key" /v DisplayVersion | grep -q '[0-9]\.[0-9]' || fail "no uninstall entry"
run wine reg query "$key" /v DisplayVersion | tr -d '\r' | grep DisplayVersion
real_size=$(wc -c < "$app/rustine.exe")
library_size=$(wc -c < "$app/rustine_godot.dll")
[ ! -e "$logs/rustine.log" ] || fail "a plain install must not start the game"
# What a game up to 0.26 built with NVIDIA DLSS left beside itself, for
# the update to take away.
nvidia="nvngx_dlss.dll nvngx_dlssd.dll NVIDIA-DLSS-LICENSE.txt NVIDIA-DLSS-NOTICES.txt"
for file in $nvidia; do echo "NVIDIA's" > "$app/$file"; done

step "update over a running game"
# A stand-in for the game that keeps its executable open for 12 seconds.
cat > "$work/sleeper.c" <<'C'
#include <windows.h>
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) { Sleep(12000); return 0; }
C
x86_64-w64-mingw32-gcc -mwindows -o "$work/sleeper.exe" "$work/sleeper.c"
cp "$work/sleeper.exe" "$app/rustine.exe"
rm -f "$profile/Desktop/Rustine.lnk"
run wine "$app/rustine.exe" &
sleep 3
start=$(date +%s)
run wine "$installer" /S /UPDATE || fail "the update exited with $?"
waited=$(( $(date +%s) - start ))
[ "$waited" -ge 6 ] || fail "the update did not wait for the running game ($waited s)"
[ "$(wc -c < "$app/rustine.exe")" -eq "$real_size" ] || fail "the game was not replaced"
[ ! -e "$profile/Desktop/Rustine.lnk" ] || fail "an update must leave the desktop alone"
for file in $nvidia; do
    [ ! -e "$app/$file" ] || fail "$file of a game with DLSS is still there"
done
echo "waited $waited s for the game to close"
# The update starts the game again: it shows by the log it opens.
tries=0
until [ -s "$logs/rustine.log" ]; do
    tries=$((tries + 1))
    [ "$tries" -le 60 ] || fail "the game was not started again after the update"
    sleep 1
done
echo "game started again: $(head -c 120 "$logs/rustine.log" | head -n 1)"
# What it draws with, as it says: Wine has its say in that.
grep -m 1 -o 'graphics: .*' "$logs/rustine.log" || true
wineserver -k 2>/dev/null || true

step "update over a game that stays open"
rm -f "$logs/rustine.log"
# A stand-in that stays open longer than any update takes, however much
# the installer has to unpack and however busy the machine: the update is
# to be done while it still runs. (Time alone says nothing: an installer
# that has much to unpack takes longer than a game takes to close.) It
# holds the game's library, as the game does.
cat > "$work/stayer.c" <<'C'
#include <windows.h>
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
    if (!LoadLibraryA("rustine_godot.dll")) return 1;
    Sleep(90000);
    return 0;
}
C
x86_64-w64-mingw32-gcc -mwindows -o "$work/stayer.exe" "$work/stayer.c"
cp "$work/stayer.exe" "$app/rustine.exe"
run wine "$app/rustine.exe" &
game=$!
sleep 3
kill -0 "$game" 2>/dev/null || fail "the stand-in did not load the game's library"
marks=$(dirname "$installer")/install.progress
rm -f "$marks"
start=$(date +%s)
run wine "$installer" /S /UPDATE /STAY || fail "the update exited with $?"
waited=$(( $(date +%s) - start ))
kill -0 "$game" 2>/dev/null || fail "the update waited for the game ($waited s) instead of moving it aside"
[ "$(wc -c < "$app/rustine.exe")" -eq "$real_size" ] || fail "the game was not replaced"
[ "$(wc -c < "$app/rustine.old.exe")" -eq "$(wc -c < "$work/stayer.exe")" ] || fail "the running game was not moved aside"
[ "$(wc -c < "$app/rustine_godot.dll")" -eq "$library_size" ] || fail "the game's library was not put in place"
[ "$(cat "$marks")" = "100" ] || fail "the installer did not say it was done: $(cat "$marks" 2>/dev/null)"
[ ! -e "$profile/Desktop/Rustine.lnk" ] || fail "an update must leave the desktop alone"
sleep 4
[ ! -s "$logs/rustine.log" ] || fail "an update over a game that stays open must not start the game"
echo "replaced in $waited s, the running game moved aside, nothing started"
wineserver -k 2>/dev/null || true
# The next update finds what the last one moved aside, and clears it.
run wine "$installer" /S /UPDATE /STAY || fail "the second update exited with $?"
[ ! -e "$app/rustine.old.exe" ] || [ "$(wc -c < "$app/rustine.old.exe")" -eq "$real_size" ] \
    || fail "what the first update moved aside is still there"
rm -f "$marks"

step "a game told to draw with Direct3D 12"
# Its settings ask for Direct3D 12: it starts itself again to draw with
# it. Wine's own may or may not be up to it: where it is not, Godot draws
# with Vulkan, or that game ends and the first one goes on with Vulkan.
# Either way a game is there, and says what it draws with.
wineserver -k 2>/dev/null || true
rm -f "$logs/rustine.log"
settings="$profile/AppData/Roaming/Rustine/config"
mkdir -p "$settings"
echo '{"video":{"driver":"d3d12","fullscreen":false},"tray":{"at_login":true}}' > "$settings/config.json"
run wine "$app/rustine.exe" --no-bluetooth --no-update &
tries=0
until grep -q 'graphics: ' "$logs/rustine.log" 2>/dev/null; do
    tries=$((tries + 1))
    [ "$tries" -le 120 ] || fail "the game told to draw with Direct3D 12 did not start"
    sleep 1
done
sleep 3
grep -o 'graphics.*' "$logs/rustine.log" | head -n 4
echo "its settings now: $(tr -d '\r\n ' < "$settings/config.json" | grep -o '"driver":"[a-z0-9]*"')"
grep -o 'one game at a time.*' "$logs/rustine.log" | head -n 1 | grep . \
    || fail "the game did not take its turn as the one game"

step "a second start while the game runs"
# Whichever game runs, the first or the one it started on Direct3D 12,
# hears it; the second start opens no log of its own.
start=$(date +%s)
timeout 90 wine "$app/rustine.exe" --no-bluetooth --no-update || fail "the second start exited with $?"
echo "the second start left after $(( $(date +%s) - start )) s"
tries=0
until grep -q 'a game started meanwhile asks this one to the front' "$logs/rustine.log"; do
    tries=$((tries + 1))
    [ "$tries" -le 10 ] || fail "the game there did not hear the second start"
    sleep 1
done

step "the game starts with the computer, as its settings say"
tries=0
until run wine reg query "$run_key" /v Rustine 2>/dev/null | tr -d '\r' | grep -q 'rustine.exe" --tray'; do
    tries=$((tries + 1))
    [ "$tries" -le 10 ] || fail "the game did not write its start with the computer"
    sleep 1
done
run wine reg query "$run_key" /v Rustine | tr -d '\r' | grep Rustine

step "the name its notifications go under"
tries=0
until run wine reg query "$app_id_key" /v DisplayName 2>/dev/null | tr -d '\r' | grep -q 'Rustine'; do
    tries=$((tries + 1))
    [ "$tries" -le 10 ] || fail "the game did not say the name of its notifications"
    sleep 1
done
run wine reg query "$app_id_key" | tr -d '\r' | grep 'REG_SZ'

step "silent uninstall while the game runs"
# The uninstaller runs from a copy of itself: it is done once the game is gone.
run wine "$app/uninstall.exe" /S || fail "the uninstaller exited with $?"
tries=0
while [ -e "$app/rustine.exe" ] || [ -e "$app/uninstall.exe" ]; do
    tries=$((tries + 1))
    [ "$tries" -le 60 ] || break
    sleep 1
done
grep -q 'asked to quit by another program' "$logs/rustine.log" || fail "the game was not asked to quit"
wineserver -k 2>/dev/null || true
[ ! -e "$app/rustine.exe" ] || fail "rustine.exe is still there"
[ ! -e "$app/rustine.old.exe" ] || fail "rustine.old.exe is still there"
[ ! -e "$app/rustine_godot.dll" ] || fail "rustine_godot.dll is still there"
[ ! -e "$menu/Rustine.lnk" ] || fail "the Start menu shortcut is still there"
if run wine reg query "$key" >/dev/null 2>&1; then fail "the uninstall entry is still there"; fi
if run wine reg query "$run_key" /v Rustine >/dev/null 2>&1; then
    fail "the start with the computer is still there"
fi
if run wine reg query "$app_id_key" >/dev/null 2>&1; then
    fail "the name of its notifications is still there"
fi
[ -d "$logs" ] || fail "uninstalling must leave the player's logs"

echo "OK"
