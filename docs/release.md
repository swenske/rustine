# Releasing Rustine

A release is three things: the Windows installer, a manifest that announces
it together with its signature, and the server. This page is for whoever
runs an instance and wants the game to install and update itself from it;
the official instance is released exactly this way.

## The keys

Releases are announced by a manifest, `latest.json`, signed with
[minisign](https://jedisct1.github.io/minisign/). The game only installs
what a key it was built with has signed: the server the files come from
cannot make it install anything else.

```sh
minisign -G -W -p update.pub -s update.key          # the key releases are signed with
minisign -G -W -p update-spare.pub -s update-spare.key   # a spare, kept somewhere else
```

- The secret keys stay off the build machine and off the server: sign on
  the machine you release from.
- The game takes several public keys (`RUSTINE_UPDATE_KEYS`, separated by
  spaces). Build it with the spare from the first release on: should the
  key in use be lost or stolen, the spare signs the release that replaces
  it. With every key lost, players have to install the next version by
  hand.

## Building

A few variables, read when the game is compiled, make a build your
instance's:

| Variable | What it is |
|---|---|
| `RUSTINE_DEFAULT_SERVER` | the server proposed at the first start, e.g. `rustine.example.org` |
| `RUSTINE_UPDATE_URL` | where releases are announced, e.g. `https://rustine.example.org/download` |
| `RUSTINE_UPDATE_KEYS` | the public keys releases may be signed with (the last line of each `.pub` file) |
| `RUSTINE_DIRECTORY_URL` | the server whose directory of instances the game offers to choose from, e.g. `https://rustine.example.org` (a server started with `--directory`) |

```sh
make check
RUSTINE_DEFAULT_SERVER=rustine.example.org \
RUSTINE_UPDATE_URL=https://rustine.example.org/download \
RUSTINE_UPDATE_KEYS="RWQ… RWT…" \
    make installer          # dist/rustine-setup-<version>.exe
make test-installer         # install, update, uninstall under Wine
```

A build without `RUSTINE_UPDATE_URL` and `RUSTINE_UPDATE_KEYS` never
updates itself: that is what development builds and forks are.

### With NVIDIA DLSS

`DLSS=1` on any of these (`make installer DLSS=1`, `make test-installer
DLSS=1`, `make test-self-update DLSS=1`) makes the Windows game the one
with NVIDIA DLSS in it, which is what the official instance publishes.
It is another game to build, under other terms:

- DLSS is NVIDIA's and not free software. [LICENSE-DLSS.md](../LICENSE-DLSS.md)
  is the permission that lets such a build be passed on;
  [ray-tracing.md](ray-tracing.md) says what NVIDIA's licence asks of
  whoever builds and publishes one. Accepting it is yours to do.
- NVIDIA's library for Windows is made for Microsoft's toolchain: the
  game is built for `x86_64-pc-windows-msvc` instead of
  `x86_64-pc-windows-gnu`, still from Linux, with
  [cargo-xwin](https://github.com/rust-cross/cargo-xwin), `clang-cl` and
  `lld-link`. cargo-xwin fetches Microsoft's C runtime and Windows SDK,
  under Microsoft's terms, yours to accept too. The game carries its C
  runtime: nothing to install before it.
- `scripts/windows-game.sh` does the building and says what it needs
  (`DLSS_SDK`, `VULKAN_SDK`, `pdftotext`). The installer then also puts
  NVIDIA's two libraries beside the game, with NVIDIA's licence and
  notices, and the manifest says that the installer contains them
  (`make-manifest.sh` under `DLSS=1`), which the download page repeats.

Nothing of NVIDIA's runs in a game whose player did not turn DLSS on, and
a game without DLSS installed over one that had it takes NVIDIA's files
away. Both kinds update into each other: it is the same installer logic,
tried under Wine both ways.

After a change to the updater or to the installer, `make test-self-update`
plays the whole thing under Wine: an installed game finds the next version,
refuses it when it is signed with another key, leaves it alone until it is
asked for, then downloads it, installs it over itself and starts the new
game. It builds the game twice, so it is slow.

## Publishing

The server serves its `--download-dir` under `/download/`.

1. Copy the installer to `<download dir>/windows/`, and once more as
   `windows/rustine-setup.exe`: the download page links there when it
   cannot read the manifest.
2. Write the manifest and sign it:

   ```sh
   scripts/make-manifest.sh 0.4.0 dist/rustine-setup-0.4.0.exe \
       https://rustine.example.org/download/windows \
       "Ce qui est nouveau, en une ligne." "What is new, in a line." "Was neu ist, in einer Zeile." > latest.json
   minisign -S -s update.key -m latest.json -t "rustine 0.4.0"
   ```

   The notes are what the game shows when it offers the update: in French first,
   then in English and in German. A game reads its own language, and the
   French ones when its own is missing.

3. Copy `latest.json.minisig`, then `latest.json`, to `<download dir>/`.
   The manifest goes last: it is what announces the release.
4. Update the server (`make server-image`, then your deployment): it holds
   the website, and the download page.

The version comes from `Cargo.toml` (`[workspace.package]`); after changing
it, `cargo update --workspace` brings `Cargo.lock` along. Tag the commit
`v<version>`: the download page links to the source of the version it
offers.

## What the game does with it

At start, unless `--no-update` or `--demo`, the game fetches `latest.json`
and `latest.json.minisig` from `RUSTINE_UPDATE_URL`. It goes on only if the
signature is from one of its keys, the manifest is Rustine's stable channel
and the version is strictly newer than its own, so an old release cannot be
pushed back.

It then says so, with the notes of the release, and installs nothing
before its player clicks "Update". "Later" leaves a line in the menus, with
the way back to the offer.

Asked to, it downloads the installer, which must be served from under
`RUSTINE_UPDATE_URL`, checks its size and SHA-256 against the manifest, and
runs it with `/S /UPDATE /STAY` while it stays open: the installer moves
the running game aside (`rustine.old.exe`: Windows lets a running program
be renamed, not written over), puts the new one in its place, and says how
far it is in `install.progress`, next to itself. The game shows two bars,
the download then the installation, and a "Restart" button when both are
done: the new game starts, the old one closes, and the new one removes
what was moved aside. An installer that fails puts the old game back, and
the player can try again or carry on.

An update can be one the game does not go on without, with no "Later":

- `RUSTINE_MIN_VERSION=x.y.z scripts/make-manifest.sh …` writes
  `"min_version"` in the manifest: games older than `x.y.z` offer the
  update and nothing else. For the day an old game can no longer play;
- a server started with `--min-client` turns away games older than a
  version: a game that put the update off is offered it again when it
  meets such a server, and may still choose another server.

Games up to 0.16 knew none of this: they installed a newer version as
soon as they saw it, with `/S /UPDATE`, which the installer still takes
(it waits for the game to close, replaces it and starts it again).

`--unattended-update` makes a game install what it finds and start again
without asking: for a machine nobody sits at, and for the test above.

On the server, `--min-client` turns away games older than a version, for
the day the protocol has to change.
