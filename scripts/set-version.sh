#!/bin/sh
# Writes a version everywhere a release carries it: the workspace's
# Cargo.toml, its own crates in Cargo.lock, what the Godot game's
# executable says (godot/export_presets.cfg) and the image of the example
# deployment. What a release does before it is tagged (.releaserc.yml);
# by hand, `cargo update --workspace` does the same to Cargo.lock.
#
#   set-version.sh 0.21.0
#
# Plain sh, sed and awk: it runs where the release is decided, which has
# no Rust.
set -eu
version=${1:?usage: set-version.sh X.Y.Z}
# The installer wants three plain numbers (its VIProductVersion).
if ! printf '%s\n' "$version" | grep -Eqx '[0-9]+\.[0-9]+\.[0-9]+'; then
    echo "not a version of three numbers: $version" >&2
    exit 2
fi
cd "$(dirname "$0")/.."
compose=deploy/server/compose.prod.example.yaml
presets=godot/export_presets.cfg

# Each file is rewritten beside itself, then put in place.
rewrite() {
    file=$1
    shift
    "$@" "$file" > "$file.new"
    cat "$file.new" > "$file"
    rm "$file.new"
}

# The first `version =` of Cargo.toml is the workspace's.
rewrite Cargo.toml awk -v v="$version" '
    !done && /^version = "/ { print "version = \"" v "\""; done = 1; next }
    { print }'
# In Cargo.lock, the line that follows the name of one of our crates.
rewrite Cargo.lock awk -v v="$version" '
    own && /^version = "/ { print "version = \"" v "\""; own = 0; next }
    { own = /^name = "rustine-/; print }'
rewrite "$compose" sed -E "s|(image: rustine-server:)[0-9]+\.[0-9]+\.[0-9]+|\1$version|"
# Android's version code is a number that only grows: X.Y.Z as X YYY ZZZ.
code=$(echo "$version" | awk -F. '{ print $1 * 1000000 + $2 * 1000 + $3 }')
rewrite "$presets" sed -E -e "s|^(application/(file\|product)_version=)\".*\"\$|\1\"$version\"|" \
    -e "s|^(version/name=)\".*\"\$|\1\"$version\"|" -e "s|^(version/code=).*\$|\1$code|"

# Nothing may have been missed: a build with --locked would say so, but late.
said=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
[ "$said" = "$version" ] || { echo "Cargo.toml still says $said" >&2; exit 1; }
crates=$(grep -c '^name = "rustine-' Cargo.lock)
bumped=$(grep -A1 '^name = "rustine-' Cargo.lock | grep -c "^version = \"$version\"\$")
[ "$crates" -gt 0 ] && [ "$crates" -eq "$bumped" ] ||
    { echo "Cargo.lock: $bumped of $crates crates at $version" >&2; exit 1; }
grep -q "image: rustine-server:$version\$" "$compose" ||
    { echo "$compose does not name $version" >&2; exit 1; }
[ "$(grep -c "^application/\(file\|product\)_version=\"$version\"\$" "$presets")" -eq 2 ] ||
    { echo "$presets does not say $version" >&2; exit 1; }
if ! grep -qx "version/name=\"$version\"" "$presets" || ! grep -qx "version/code=$code" "$presets"; then
    echo "$presets does not say $version for Android" >&2
    exit 1
fi
echo "version $version: Cargo.toml, $crates crates in Cargo.lock, $presets, $compose"
