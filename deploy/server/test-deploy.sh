#!/bin/sh
# Tries deploy/server/rustine-deploy the way a pipeline uses it, on this
# machine and on nothing else: a registry and a "server" of its own (a few
# bytes that answer /api/v1/server with a version), in a directory that is
# thrown away. What it checks:
#
#   1. a server is started on a version, then on the next;
#   2. a version that does not come up leaves the one before running;
#   3. a game is published, the manifest last, and old installers go; so
#      are the Linux game, the Android one and the companion, from the
#      first release that has them;
#   4. a manifest signed with another key, an installer, a Linux game,
#      an Android one or a companion that is not the manifest's, a
#      command that is not one: nothing changes.
#
# Needs Docker (with compose), minisign, curl and python3.
set -eu
cd "$(dirname "$0")/../.."
root=$PWD
name=rustine-deploy-test
registry_port=${RUSTINE_TEST_REGISTRY_PORT:-5099}
port=${RUSTINE_TEST_PORT:-7499}
image=127.0.0.1:$registry_port/test/rustine
work=$(mktemp -d)

cleanup() {
    (cd "$work/srv" 2>/dev/null && docker compose down --timeout 1) >/dev/null 2>&1 || true
    docker rm --force "$name-registry" >/dev/null 2>&1 || true
    for v in 0.0.1 0.0.2 0.0.3; do
        docker rmi "rustine-server:$v" "$image:$v" >/dev/null 2>&1 || true
    done
    rm -rf "$work"
}
trap cleanup EXIT
step() { echo "== $*"; }
fail() {
    echo "FAILED: $*" >&2
    exit 1
}

# The script, as the key's forced command: the command comes in
# SSH_ORIGINAL_COMMAND, the rest on stdin.
deploy() {
    SSH_ORIGINAL_COMMAND="$1" RUSTINE_DEPLOY_CONF="$work/conf" "$root/deploy/server/rustine-deploy"
}
# The same, expected to refuse: nothing but its exit status is kept.
refused() {
    if deploy "$1" >"$work/out" 2>&1; then
        cat "$work/out"
        fail "'$1' was not refused"
    fi
    echo "   refused: $(tail -n 1 "$work/out")"
}

step "a registry, and three versions of a server; 0.0.3 is one that does not come up"
docker run --detach --name "$name-registry" --publish "127.0.0.1:$registry_port:5000" registry:3 >/dev/null
mkdir -p "$work/image" "$work/srv/download"
cat > "$work/image/Dockerfile" <<'EOF'
FROM busybox:1.37
ARG SAYS
RUN mkdir -p /www/api/v1 && echo "{\"name\":\"test\",\"version\":\"$SAYS\",\"initialized\":true}" > /www/api/v1/server
CMD ["httpd", "-f", "-p", "7425", "-h", "/www"]
EOF
for v in 0.0.1 0.0.2 0.0.3; do
    says=$v
    [ "$v" != 0.0.3 ] || says=9.9.9
    docker build --quiet --build-arg "SAYS=$says" --tag "$image:$v" "$work/image" >/dev/null
    docker push --quiet "$image:$v" >/dev/null
    docker rmi "$image:$v" >/dev/null
done
cat > "$work/srv/compose.yaml" <<EOF
name: $name
services:
  rustine-server:
    image: rustine-server:\${RUSTINE_VERSION}
    ports:
      - "127.0.0.1:$port:7425"
EOF
minisign -G -W -f -p "$work/release.pub" -s "$work/release.key" >/dev/null
minisign -G -W -f -p "$work/other.pub" -s "$work/other.key" >/dev/null
cat > "$work/conf" <<EOF
DIR=$work/srv
IMAGE=$image
KEYS="$(tail -n 1 "$work/release.pub")"
URL=http://127.0.0.1:$port
KEEP=2
EOF

step "the server, on a version and on the next"
deploy "server 0.0.1" </dev/null
deploy "server 0.0.2" </dev/null
deploy status | grep -q "server 0.0.2" || fail "the server is not on 0.0.2"
docker image inspect rustine-server:0.0.1 >/dev/null 2>&1 || fail "the version before was not kept"

step "a version that does not come up"
if deploy "server 0.0.3" </dev/null; then fail "0.0.3 was taken for a server that runs"; fi
deploy status | grep -q "server 0.0.2" || fail "the server was not put back on 0.0.2"
grep -qx "RUSTINE_VERSION=0.0.2" "$work/srv/.env" || fail ".env was not put back"

# A release of the game: an installer, its notices, the manifest and its
# signature, as the pipeline sends them, and the Linux game unless
# LINUX=no, the Android game and the companion unless ANDROID=no.
release() {
    version=$1
    key=$2
    dir=$work/release-$version
    rm -rf "$dir"
    mkdir -p "$dir"
    echo "the installer of $version" > "$dir/rustine-setup-$version.exe"
    echo "notices of $version" > "$dir/THIRD-PARTY-NOTICES.txt"
    linux=
    if [ "${LINUX:-}" != no ]; then
        linux=$dir/rustine-linux-x86_64-$version.tar.gz
        echo "the Linux game $version" > "$linux"
    fi
    android=
    companion=
    if [ "${ANDROID:-}" != no ]; then
        android=$dir/rustine-android-$version.apk
        echo "the Android game $version" > "$android"
        companion=$dir/rustine-companion-$version.apk
        echo "the companion $version" > "$companion"
    fi
    LINUX_ARCHIVE=$linux ANDROID_APK=$android COMPANION_APK=$companion \
        scripts/make-manifest.sh "$version" "$dir/rustine-setup-$version.exe" \
        "http://127.0.0.1:$port/download/windows" "Du nouveau." > "$dir/latest.json"
    minisign -S -s "$key" -m "$dir/latest.json" -t "rustine $version" >/dev/null
}
send() {
    linux=rustine-linux-x86_64-$1.tar.gz
    [ -e "$work/release-$1/$linux" ] || linux=
    android=rustine-android-$1.apk
    [ -e "$work/release-$1/$android" ] || android=
    companion=rustine-companion-$1.apk
    [ -e "$work/release-$1/$companion" ] || companion=
    tar -C "$work/release-$1" -cf - "rustine-setup-$1.exe" THIRD-PARTY-NOTICES.txt \
        latest.json latest.json.minisig ${linux:+"$linux"} ${android:+"$android"} ${companion:+"$companion"}
}
download=$work/srv/download

step "a game is published (a release before the Linux game, the Android one and the companion)"
LINUX=no ANDROID=no release 0.0.1 "$work/release.key"
send 0.0.1 | deploy "game 0.0.1"
for file in windows/rustine-setup-0.0.1.exe windows/rustine-setup.exe THIRD-PARTY-NOTICES.txt \
    latest.json latest.json.minisig; do
    [ -s "$download/$file" ] || fail "$file was not published"
done
cmp -s "$download/windows/rustine-setup.exe" "$download/windows/rustine-setup-0.0.1.exe" ||
    fail "rustine-setup.exe is not the installer"
deploy status | grep -q "game 0.0.1" || fail "the manifest does not announce 0.0.1"
[ -z "$(find "$download" -name '.incoming*')" ] || fail "something was left behind"

step "what must be refused"
release 0.0.2 "$work/other.key"
send 0.0.2 | refused "game 0.0.2"
release 0.0.2 "$work/release.key"
echo "something else" > "$work/release-0.0.2/rustine-setup-0.0.2.exe"
send 0.0.2 | refused "game 0.0.2"
release 0.0.2 "$work/release.key"
echo "another Linux game" > "$work/release-0.0.2/rustine-linux-x86_64-0.0.2.tar.gz"
send 0.0.2 | refused "game 0.0.2"
release 0.0.2 "$work/release.key"
rm "$work/release-0.0.2/rustine-linux-x86_64-0.0.2.tar.gz"
send 0.0.2 | refused "game 0.0.2"
release 0.0.2 "$work/release.key"
echo "another Android game" > "$work/release-0.0.2/rustine-android-0.0.2.apk"
send 0.0.2 | refused "game 0.0.2"
release 0.0.2 "$work/release.key"
rm "$work/release-0.0.2/rustine-android-0.0.2.apk"
send 0.0.2 | refused "game 0.0.2"
release 0.0.2 "$work/release.key"
echo "another companion" > "$work/release-0.0.2/rustine-companion-0.0.2.apk"
send 0.0.2 | refused "game 0.0.2"
release 0.0.2 "$work/release.key"
rm "$work/release-0.0.2/rustine-companion-0.0.2.apk"
send 0.0.2 | refused "game 0.0.2"
release 0.0.2 "$work/release.key"
send 0.0.2 | refused "game 0.0.3"
refused "game" </dev/null
refused "game 0.0.2; id" </dev/null
refused "server ../0.0.2" </dev/null
refused "sh" </dev/null
deploy status | grep -q "game 0.0.1" || fail "a refused release changed what is published"
[ ! -e "$download/windows/rustine-setup-0.0.2.exe" ] || fail "a refused installer was published"
[ -z "$(ls "$download/linux" 2>/dev/null)" ] || fail "a refused Linux game was published"
[ -z "$(ls "$download/android" 2>/dev/null)" ] || fail "a refused Android game or companion was published"
[ -z "$(find "$download" -name '.incoming*')" ] || fail "a refused release was left behind"

step "the next ones, and the old installers go"
# One after the other, as fast as that goes: the newest are told by when
# they were published, whenever they were built.
send 0.0.2 | deploy "game 0.0.2"
for file in linux/rustine-linux-x86_64-0.0.2.tar.gz linux/rustine-linux-x86_64.tar.gz \
    android/rustine-android-0.0.2.apk android/rustine-android.apk \
    android/rustine-companion-0.0.2.apk android/rustine-companion.apk; do
    [ -s "$download/$file" ] || fail "$file was not published"
done
release 0.0.3 "$work/release.key"
send 0.0.3 | deploy "game 0.0.3"
deploy status | grep -q "game 0.0.3" || fail "the manifest does not announce 0.0.3"
[ ! -e "$download/windows/rustine-setup-0.0.1.exe" ] || fail "the oldest installer was kept"
[ -e "$download/windows/rustine-setup-0.0.2.exe" ] || fail "the installer before was not kept"
cmp -s "$download/windows/rustine-setup.exe" "$download/windows/rustine-setup-0.0.3.exe" ||
    fail "rustine-setup.exe is not the last installer"
cmp -s "$download/linux/rustine-linux-x86_64.tar.gz" "$download/linux/rustine-linux-x86_64-0.0.3.tar.gz" ||
    fail "rustine-linux-x86_64.tar.gz is not the last Linux game"
cmp -s "$download/android/rustine-android.apk" "$download/android/rustine-android-0.0.3.apk" ||
    fail "rustine-android.apk is not the last Android game"
cmp -s "$download/android/rustine-companion.apk" "$download/android/rustine-companion-0.0.3.apk" ||
    fail "rustine-companion.apk is not the last companion"

echo "== all good"
