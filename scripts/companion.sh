#!/bin/sh
# The companion, a phone's app (Android): the Rust of crates/companion
# built as the library the app loads, then the app itself (companion/,
# Kotlin) built around it by Gradle.
#
#   companion.sh [CARGO OPTIONS]   dist/companion: rustine-companion.apk
#   companion.sh dir               says where it is
#
# Needs cargo-ndk, Google's SDK and NDK (ANDROID_HOME, ANDROID_NDK_HOME),
# under Google's terms, which are the builder's to accept, a Java
# (JAVA_HOME) and Gradle (GRADLE, `gradle` by default), which fetches the
# app's libraries (companion/gradle/libs.versions.toml). It is for the
# ABIs ANDROID_ABIS says ("arm64-v8a x86_64" by default: phones and the
# emulator; a release's, phones alone). It is signed with Android's own
# debug key (~/.android/debug.keystore, made where there is none), for a
# trial only: an app signed with another key cannot update it.
# ANDROID_UNSIGNED=1 leaves it unsigned, for scripts/sign-apk.sh to sign
# where the release key is, which builds nothing (`make companion-apk`).
# NOTICES=FILE puts the notices in it, as THIRD-PARTY-NOTICES.txt, which
# its page of the profile shows. The Java libraries Gradle resolves for
# it are those companion/JAVA-LIBRARIES.txt lists for the notices: the
# build fails where they are no longer those.
#
# The app says the workspace's version (Cargo.toml).
set -eu
cd "$(dirname "$0")/.."
out=dist/companion
if [ "${1:-}" = dir ]; then
    echo "$out"
    exit
fi
gradle=${GRADLE:-gradle}
abis=${ANDROID_ABIS:-arm64-v8a x86_64}
targets=
for abi in $abis; do targets="$targets -t $abi"; done
libraries=companion/app/src/main/jniLibs
rm -rf "$libraries"
# Android 8 at least, as the app (companion/app/build.gradle.kts).
# shellcheck disable=SC2086 # one word an ABI
cargo ndk $targets -P 26 -o "$libraries" build --release -p rustine-companion "$@"

# The notices, in the package: what the app is made of and under which
# licences, as its profile's page shows it.
assets=companion/app/src/main/assets
rm -rf "$assets"
if [ -n "${NOTICES:-}" ]; then
    mkdir -p "$assets"
    cp "$NOTICES" "$assets/THIRD-PARTY-NOTICES.txt"
fi

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
# Android's version code is a number that only grows: X.Y.Z as X YYY ZZZ.
code=$(echo "$version" | awk -F. '{ print $1 * 1000000 + $2 * 1000 + $3 }')
(cd companion && "$gradle" --no-daemon --console=plain -q \
    "-PrustineVersion=$version" "-PrustineCode=$code" \
    "-PrustineAbis=$(echo "$abis" | tr ' ' ',')" \
    :app:assembleRelease < /dev/null)

# The Java libraries the package holds, as Gradle resolved them: those
# that JAVA-LIBRARIES.txt lists for the notices, or the build fails.
listed=companion/JAVA-LIBRARIES.txt
found=$(mktemp)
(cd companion && "$gradle" --no-daemon --console=plain -q --offline \
    :app:javaLibraries < /dev/null) | grep -E '^[a-z][a-zA-Z0-9._-]+:[^: ]+:[^: ]+$' |
    LC_ALL=C sort -u > "$found"
if ! grep -v '^#' "$listed" | LC_ALL=C sort | diff - "$found"; then
    echo "the app's Java libraries are not those of $listed (above: < listed, > found): list them there" >&2
    rm -f "$found"
    exit 1
fi
rm -f "$found"
built=companion/app/build/outputs/apk/release/app-release-unsigned.apk
[ -s "$built" ] || { echo "Gradle did not make $built" >&2; exit 1; }
rm -rf "$out"
mkdir -p "$out"
if [ -n "${ANDROID_UNSIGNED:-}" ]; then
    cp "$built" "$out/rustine-companion.apk"
else
    key=$HOME/.android/debug.keystore
    if [ ! -s "$key" ]; then
        mkdir -p "$(dirname "$key")"
        keytool -genkeypair -keystore "$key" -storepass android -alias androiddebugkey \
            -keypass android -keyalg RSA -keysize 2048 -validity 10000 \
            -dname "CN=Android Debug,O=Android,C=US" < /dev/null
    fi
    echo "signed with Android's debug key, for a trial only" >&2
    ANDROID_KEYSTORE="$key" ANDROID_KEYSTORE_PASSWORD=android ANDROID_KEY_ALIAS=androiddebugkey \
        ANDROID_CERT_SHA256='' scripts/sign-apk.sh "$built" "$out/rustine-companion.apk"
fi
ls -l "$out"
