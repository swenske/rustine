#!/bin/sh
# The game a release is made of: the Rust of crates/godot built as the
# library Godot loads, then the Godot project (godot/) exported around it.
#
#   game.sh windows [CARGO OPTIONS]   dist/godot/windows: rustine.exe and
#                                     rustine_godot.dll
#   game.sh linux [CARGO OPTIONS]     dist/godot/linux: rustine and
#                                     librustine_godot.so
#   game.sh android [CARGO OPTIONS]   dist/godot/android: rustine.apk
#   game.sh dir windows|linux|android says where it is
#
# Needs Godot (GODOT, `godot` by default), the version godot/project.godot
# is made for, with its export templates for both. The Windows library is
# built for Microsoft's toolchain (x86_64-pc-windows-msvc), still from
# Linux, with cargo-xwin, clang-cl and lld-link on the PATH. cargo-xwin
# fetches Microsoft's C runtime and Windows SDK, under Microsoft's terms,
# which are the builder's to accept. The game carries its C runtime:
# nothing to install before it.
#
# The Android game is built with cargo-ndk and Godot's export for Android,
# which take Google's SDK and NDK (ANDROID_HOME, ANDROID_NDK_HOME), under
# Google's terms, which are the builder's to accept, and a Java (JAVA_HOME).
# It is for the ABIs ANDROID_ABIS says ("arm64-v8a x86_64" by default:
# tablets and the emulator; a release's, tablets alone). It is signed with
# the key GODOT_ANDROID_KEYSTORE_RELEASE_PATH, _USER and _PASSWORD name;
# without them, with Android's own debug key (~/.android/debug.keystore,
# made where there is none), for a trial only: a game signed with another
# key cannot update it. ANDROID_UNSIGNED=1 leaves it unsigned, for
# scripts/sign-apk.sh to sign where the release key is, which builds
# nothing (`make android-apk`). NOTICES=FILE puts the notices in it, as
# THIRD-PARTY-NOTICES.txt. Godot's Gradle build makes it (its template,
# godot/android/, installed again each time), with the game's Java and
# btleplug's (`android_java`), and the Java libraries Godot's template
# takes, which crates/godot/android/JAVA-LIBRARIES.txt lists for the
# notices: the build fails where they are no longer those.
#
# The executable says the workspace's version (Cargo.toml), which is
# written into godot/export_presets.cfg, where scripts/set-version.sh
# keeps it.
set -eu
cd "$(dirname "$0")/.."
godot=${GODOT:-godot}
template=
where() { echo "dist/godot/$1"; }

# The game's Java on Android (crates/godot/android/) and btleplug's, of the
# version Cargo builds (in Cargo's sources), in one .aar, which Godot's
# Gradle build takes from godot/addons/ (its manifest, the permissions and
# the plugin, merged into the game's): compiled against Android's classes
# and Godot's, those of the export template of the Godot that exports.
android_java() {
    root=$(pwd)
    java=${JAVA_HOME:?the Java that builds}/bin
    sdk=${ANDROID_HOME:?the Android SDK}
    platform=$(find "$sdk/platforms" -mindepth 1 -maxdepth 1 -name "android-*" | sort -V | tail -n 1)
    godot_version=$("$godot" --version | sed -E 's/\.[^.]+\.[^.]+$//')
    # Beside a Godot that keeps its own (self-contained: _sc_), as the
    # pipeline's, else among the user's data.
    home=$(dirname "$(readlink -f "$(command -v "$godot")")")
    if [ -e "$home/_sc_" ]; then
        templates=$home/editor_data/export_templates/$godot_version
    else
        templates=${XDG_DATA_HOME:-$HOME/.local/share}/godot/export_templates/$godot_version
    fi
    btleplug=$(cargo metadata --format-version 1 --locked | python3 -c '
import json, os, sys
print(next(os.path.dirname(p["manifest_path"]) for p in json.load(sys.stdin)["packages"]
           if p["name"] == "btleplug"))')
    work=$(mktemp -d)
    unzip -q -p "$templates/android_source.zip" libs/release/godot-lib.template_release.aar > "$work/godot.aar"
    unzip -q -p "$work/godot.aar" classes.jar > "$work/godot.jar"
    find crates/godot/android/java "$btleplug/src/droidplug/java/src/main/java" -name '*.java' > "$work/sources"
    mkdir "$work/classes"
    "$java/javac" --release 17 -nowarn -d "$work/classes" \
        -cp "$platform/android.jar:$work/godot.jar" @"$work/sources"
    "$java/jar" cf "$work/classes.jar" -C "$work/classes" .
    mkdir -p godot/addons
    rm -f godot/addons/rustine-android.aar
    (cd crates/godot/android && "$java/jar" cfM "$root/godot/addons/rustine-android.aar" \
        AndroidManifest.xml -C "$work" classes.jar)
    rm -rf "$work"
}

# The ABIs of Godot's Android preset, ticked as ANDROID_ABIS says; again
# as the file says once the export is done (`android_abis
# "arm64-v8a x86_64"`).
android_abis() {
    for abi in armeabi-v7a arm64-v8a x86 x86_64; do
        case " $1 " in
        *" $abi "*) ticked=true ;;
        *) ticked=false ;;
        esac
        sed -i -E "s/^(architectures\/$abi=).*\$/\1$ticked/" godot/export_presets.cfg
    done
}

# What the export leaves to put back: the preset as committed, the
# notices out of the project.
android_done() {
    android_abis "arm64-v8a x86_64"
    sed -i -E 's/^(package\/signed=).*$/\1true/' godot/export_presets.cfg
    rm -f godot/THIRD-PARTY-NOTICES.txt
}

# The Java libraries the game's package holds, as Gradle resolved them:
# those that JAVA-LIBRARIES.txt lists for the notices, or the build fails.
java_libraries() {
    listed=crates/godot/android/JAVA-LIBRARIES.txt
    found=$(mktemp)
    (cd godot/android/build && ./gradlew -q --offline dependencies \
        --configuration standardReleaseRuntimeClasspath < /dev/null) |
        grep -oE '[a-z][a-z0-9.-]+:[a-zA-Z0-9.-]+:[0-9][^ ]*( -> [0-9][^ ]*)?' |
        sed -E 's/:([^:]+) -> (.*)$/:\2/' | LC_ALL=C sort -u > "$found"
    if ! grep -v '^#' "$listed" | LC_ALL=C sort | diff - "$found"; then
        echo "the package's Java libraries are not those of $listed (above: < listed, > found): list them there" >&2
        rm -f "$found"
        exit 1
    fi
    rm -f "$found"
}

case "${1:-}" in
dir)
    where "${2:?windows, linux or android}"
    exit
    ;;
windows)
    shift
    # Microsoft's static C runtime comes without the debugging files its
    # objects name: the linker would say so for each (LNK4099).
    CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static -C link-arg=/IGNORE:4099" \
        cargo xwin build --release -p rustine-godot --target x86_64-pc-windows-msvc "$@"
    preset=Windows
    file=rustine.exe
    library=rustine_godot.dll
    out=$(where windows)
    ;;
linux)
    shift
    cargo build --release -p rustine-godot "$@"
    preset=Linux
    file=rustine
    library=librustine_godot.so
    out=$(where linux)
    ;;
android)
    shift
    # Arm for tablets, x86_64 for the emulator; Android 7 at least, as
    # Godot's own.
    abis=${ANDROID_ABIS:-arm64-v8a x86_64}
    targets=
    for abi in $abis; do targets="$targets -t $abi"; done
    # shellcheck disable=SC2086 # one word an ABI
    cargo ndk $targets -P 24 build --release -p rustine-godot "$@"
    android_java
    trap android_done EXIT
    android_abis "$abis"
    if [ -n "${NOTICES:-}" ]; then
        cp "$NOTICES" godot/THIRD-PARTY-NOTICES.txt
    fi
    # Godot's Gradle template, of this Godot.
    rm -rf godot/android
    template=--install-android-build-template
    preset=Android
    file=rustine.apk
    library=
    out=$(where android)
    if [ -n "${ANDROID_UNSIGNED:-}" ]; then
        sed -i -E 's/^(package\/signed=).*$/\1false/' godot/export_presets.cfg
    elif [ -z "${GODOT_ANDROID_KEYSTORE_RELEASE_PATH:-}" ]; then
        key=$HOME/.android/debug.keystore
        if [ ! -s "$key" ]; then
            mkdir -p "$(dirname "$key")"
            keytool -genkeypair -keystore "$key" -storepass android -alias androiddebugkey \
                -keypass android -keyalg RSA -keysize 2048 -validity 10000 \
                -dname "CN=Android Debug,O=Android,C=US" < /dev/null
        fi
        echo "no release key: signed with Android's debug key, for a trial only" >&2
        export GODOT_ANDROID_KEYSTORE_RELEASE_PATH="$key"
        export GODOT_ANDROID_KEYSTORE_RELEASE_USER=androiddebugkey
        export GODOT_ANDROID_KEYSTORE_RELEASE_PASSWORD=android
    fi
    ;;
*)
    echo "usage: game.sh windows|linux|android [CARGO OPTIONS] | dir windows|linux|android" >&2
    exit 2
    ;;
esac

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
# Android's version code is a number that only grows: X.Y.Z as X YYY ZZZ.
code=$(echo "$version" | awk -F. '{ print $1 * 1000000 + $2 * 1000 + $3 }')
sed -i -E -e "s/^(application\/(file|product)_version=)\".*\"\$/\1\"$version\"/" \
    -e "s/^(version\/name=)\".*\"\$/\1\"$version\"/" -e "s/^(version\/code=).*\$/\1$code/" \
    godot/export_presets.cfg
rm -rf "$out"
mkdir -p "$out"
# A checkout Godot never opened is imported first: it only knows of the
# library from then on.
"$godot" --headless --path godot --import < /dev/null
# shellcheck disable=SC2086 # $template is one word, or none
"$godot" --headless --path godot $template --export-release "$preset" "../$out/$file" < /dev/null
for made in "$file" $library; do
    [ -s "$out/$made" ] || { echo "the export did not make $out/$made" >&2; exit 1; }
done
if [ "$preset" = Android ]; then
    java_libraries
fi
ls -l "$out"
