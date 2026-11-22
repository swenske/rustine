#!/bin/sh
# Builds the vault for the website's pages: crates/server/web/vault.wasm,
# committed beside the pages that load it (vault.js) and served by the
# server, which tests it against the game's own (a wasm interpreter, in
# crates/server's tests). Run it again after a change to crates/vault or
# crates/vault-wasm.
#   rustup target add wasm32-unknown-unknown   # once
#   scripts/make-vault-wasm.sh
set -eu
cd "$(dirname "$0")/.."
# The paths of the machine that builds it say nothing in a committed file
# (the panics' locations): the same file from any machine. Its own target
# directory, so these flags rebuild nothing else.
cargo_home=${CARGO_HOME:-$HOME/.cargo}
RUSTFLAGS="--remap-path-prefix=$cargo_home/registry/src=/cargo --remap-path-prefix=$PWD=/rustine" \
  CARGO_TARGET_DIR=target/vault-wasm \
  cargo build --release --locked -p rustine-vault-wasm --target wasm32-unknown-unknown
strings_left=$(grep -c "$HOME" target/vault-wasm/wasm32-unknown-unknown/release/rustine_vault_wasm.wasm || true)
if [ "$strings_left" != 0 ]; then
  echo "vault.wasm still says where it was built" >&2
  exit 1
fi
cp target/vault-wasm/wasm32-unknown-unknown/release/rustine_vault_wasm.wasm crates/server/web/vault.wasm
ls -l crates/server/web/vault.wasm
