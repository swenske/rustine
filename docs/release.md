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

- The secret keys stay off the server, and off any machine that builds
  what somebody else wrote. By hand, sign on the machine you release from.
  From a pipeline (below), the key in use is a protected variable: only
  the jobs of protected branches and tags are given it, and the job that
  signs compiles nothing. The spare stays offline either way, somewhere
  else.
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

The version comes from `Cargo.toml` (`[workspace.package]`):
`scripts/set-version.sh 0.4.0` writes it there, in `Cargo.lock` and in the
example deployment. Tag the commit `v<version>`: the download page links
to the source of the version it offers.

## From a pipeline

`.gitlab-ci.yml` does all of the above on a GitLab instance, and is how
the official instance is released. On every branch it runs the checks
(`make check`, `make check-dlss`, `make notices`), and the two tests under
Wine where the installer or the updater changed.

**Asking for a release** is starting the job `semantic-release` by hand, on
`main`, once the checks have passed. [semantic-release](https://semantic-release.gitbook.io/)
(`.releaserc.yml`) reads the commits since the last tag: a `fix:` (or a
`perf:`, a `refactor:`) makes a patch version, a `feat:` a minor one, and
so does a breaking change as long as the version starts with 0. Nothing
but `docs:`, `test:`, `ci:` or `chore:` commits: no release. It then
writes the version (`scripts/set-version.sh`) and `CHANGELOG.md`, commits
both as `chore(release): <version>`, tags `v<version>` and makes the GitLab
release.

What the game tells players about the release is not the changelog: it is
`release-notes/fr.txt`, `en.txt` and `de.txt`, three short lines at most
in everyday words (what a player sees or can do, not how), which go into
the manifest. The job refuses a release whose notes have not
changed since the one before (`scripts/check-release-notes.sh`).

**The tag's pipeline** builds the game and its installer for the instance
(with DLSS; `RUSTINE_PLAIN=1` on the pipeline for a game without anything
of NVIDIA's), tries the installer under Wine, writes and signs the
manifest, builds the server's image and pushes it to the project's
registry. Then, in this order: the server is started on the new version,
the installer and the manifest are published (the manifest last), and
both are asked from outside which version they are. On `main`, `game`,
`manifest` and `server-image` can be started by hand as a rehearsal: they
publish nothing, and the manifest is signed by a key made for the
occasion.

What it takes:

- two runners with the Docker executor, tagged `rustine` and
  `rustine-release`, the second for protected refs only and with caches
  of its own: nothing a branch builds ends up in a release. Both mount
  NVIDIA's DLSS SDK and Vulkan's headers, read-only, under `/opt/dlss`
  (`DLSS/` and `vulkan-headers/`), and keep `/cache/target`,
  `/usr/local/cargo/registry` and `/root/.cache/cargo-xwin` from one job
  to the next. The image of the tools (`deploy/ci/Dockerfile`) and the
  server's are built without privileges, by BuildKit; on Docker that
  takes `security_opt = ["seccomp:unconfined", "apparmor:unconfined"]`;
- the variables `INSTANCE_URL` (e.g. `https://rustine.example.org`) and
  `UPDATE_PUBLIC_KEYS` (what `RUSTINE_UPDATE_KEYS` is built with). They
  are not called `RUSTINE_…` on purpose: what the game and the server
  read from their environment must not reach the checks;
- protected: `SEMANTIC_RELEASE_TOKEN` (a token of the account that pushes
  the release commit and the tag: `api` and `write_repository`, and the
  right to push to `main` and to create `v*` tags, both protected),
  `UPDATE_SECRET_KEY` (a file: the secret key), and for the deployment
  `DEPLOY_HOST`, `DEPLOY_SSH_KEY` and `DEPLOY_KNOWN_HOSTS` (files).

**On the machine that runs the server**, the pipeline is let in by a key
that can run one script and nothing else, `deploy/server/rustine-deploy`:

```sh
install -m 755 deploy/server/rustine-deploy /usr/local/bin/
useradd --system --create-home --groups docker deploy
# ~deploy/.ssh/authorized_keys, one line:
#   restrict,command="/usr/local/bin/rustine-deploy" ssh-ed25519 AAAA… rustine pipeline
cat > /etc/rustine-deploy.conf <<'CONF'
DIR=/opt/rustine                           # compose.yaml, .env, download/
IMAGE=registry.example.org/you/rustine     # the project's registry, no tag
KEYS="RWQ… RWT…"                           # the public keys of your releases
CONF
```

`deploy` must be able to write `.env` and `download/` in `DIR`, and the
machine needs `minisign` and `curl`. The script pulls the image with the
job's token, which it keeps nowhere, and puts the server back on the
version before if the new one does not come up. It publishes a game only
if its manifest is signed by one of `KEYS` and names that very installer:
whoever steals the deployment key can publish nothing of their own, and
whoever steals the signing key still has to get in. To go back to an
older server: `ssh deploy@host "server 0.3.0"` from a job, or the
re-deploy button of the environment. On `main`, the job `production`,
started by hand, asks the machine which server runs there and which game
is published: it changes nothing, and says that the key is in place.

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
