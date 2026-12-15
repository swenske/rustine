#!/bin/sh
# Signs the Android game (`make android-apk`, unsigned) with the release
# key, where that key is: nothing is built here.
#
#   sign-apk.sh UNSIGNED SIGNED
#
# ANDROID_KEYSTORE is the key's file (PKCS #12), ANDROID_KEYSTORE_PASSWORD
# its password, ANDROID_KEY_ALIAS its name in it (rustine by default).
# ANDROID_CERT_SHA256, the SHA-256 of the release's certificate, is checked
# once it is signed: a package signed with another key fails, as Android
# would refuse it over the games players have. Needs the build tools of
# Google's SDK (ANDROID_HOME: zipalign, apksigner) and a Java.
set -eu
unsigned=${1:?usage: sign-apk.sh UNSIGNED SIGNED}
signed=${2:?usage: sign-apk.sh UNSIGNED SIGNED}
: "${ANDROID_KEYSTORE:?the release key}" "${ANDROID_KEYSTORE_PASSWORD:?its password}"
tools=$(find "${ANDROID_HOME:?the Android SDK}/build-tools" -mindepth 1 -maxdepth 1 | sort -V | tail -n 1)
aligned=$signed.aligned
# The libraries uncompressed, aligned on 16 KB pages: what Android 15
# asks of a package on such a device.
"$tools/zipalign" -P 16 -f 4 "$unsigned" "$aligned"
export ANDROID_KEYSTORE_PASSWORD
"$tools/apksigner" sign --ks "$ANDROID_KEYSTORE" --ks-pass env:ANDROID_KEYSTORE_PASSWORD \
    --ks-key-alias "${ANDROID_KEY_ALIAS:-rustine}" --out "$signed" "$aligned"
rm -f "$aligned" "$signed.idsig"
certs=$("$tools/apksigner" verify --print-certs "$signed")
echo "$certs" | grep -i 'SHA-256 digest'
if [ -n "${ANDROID_CERT_SHA256:-}" ]; then
    want=$(echo "$ANDROID_CERT_SHA256" | tr -d ': ' | tr '[:upper:]' '[:lower:]')
    echo "$certs" | grep -qi "SHA-256 digest: $want\$" ||
        { echo "signed by another key than ANDROID_CERT_SHA256's" >&2; rm -f "$signed"; exit 1; }
fi
ls -l "$signed"
