# Releasing Rustine

A release is three things: the game (a Windows installer, a Linux
archive and, where the instance makes them, an Android package and the
companion, a phone's app), a manifest that announces it together with
its signature, and the server. This page is for whoever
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

### The Android game's key

The Android game is signed with a key of its own, which Android checks:
it installs an update only over a game signed with the same key. That
key is never to be lost: without it, no Android game updates, and its
players have to uninstall it (and what it kept on the tablet) to
install the next. Keep a copy of it offline, with the spare above. The
companion, a phone's app, is signed with the same key (one key to keep;
the owner's choice of 2026-12-24).

```sh
umask 077
openssl rand -hex 24 > android.pass
keytool -genkeypair -storetype PKCS12 -keystore android.p12 -storepass:file android.pass \
    -alias rustine -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=Rustine"
keytool -list -v -keystore android.p12 -storepass:file android.pass | grep SHA256
base64 -w 0 android.p12 > android.p12.b64   # what the pipeline's variable holds
```

It is kept as the release key is: off the server and off machines that
build; in a pipeline, protected variables given to a job that compiles
nothing (`scripts/sign-apk.sh`).

## Building

A few variables, read when the game is compiled, make a build your
instance's:

| Variable | What it is |
|---|---|
| `RUSTINE_DEFAULT_SERVER` | the server proposed at the first start, e.g. `rustine.example.org` |
| `RUSTINE_UPDATE_URL` | where releases are announced, e.g. `https://rustine.example.org/download` |
| `RUSTINE_UPDATE_KEYS` | the public keys releases may be signed with (the last line of each `.pub` file) |
| `RUSTINE_DIRECTORY_URL` | the server whose directory of instances the game offers to choose from, e.g. `https://rustine.example.org` (a server started with `--directory`) |
| `RUSTINE_DIRECTORY_KEYS` | the public keys the directory signs its list with (`rustine-server directory-key FILE` prints one), separated by spaces: the one its `--directory-key` holds, and a spare kept offline. Without them, the game takes the directory's list unsigned and says no server is unofficial. In the pipeline, the variable `DIRECTORY_PUBLIC_KEYS` |

```sh
make check
RUSTINE_DEFAULT_SERVER=rustine.example.org \
RUSTINE_UPDATE_URL=https://rustine.example.org/download \
RUSTINE_UPDATE_KEYS="RWQ… RWT…" \
    make installer linux-archive  # dist/rustine-setup-<version>.exe and
                                  # dist/rustine-linux-x86_64-<version>.tar.gz
make test-installer               # install, update, uninstall under Wine
```

A build without `RUSTINE_UPDATE_URL` and `RUSTINE_UPDATE_KEYS` never
updates itself: that is what development builds and forks are.

### What the game is built with

The game is [Godot](https://godotengine.org)'s (`godot/`) around a
library of Rust (`crates/godot`), and `scripts/game.sh` builds both:

- Godot at the version `godot/project.godot` names (`GODOT`, `godot` by
  default), with its export templates for Windows and Linux. The
  executable says the workspace's version, written into
  `godot/export_presets.cfg`. `godot/GODOT-COPYRIGHT.txt` is Godot's own
  account of what it is made of, at that version: `make notices` adds it
  to the licences of the Rust, and the game carries the whole. A newer
  Godot comes with its own.
- For Windows, the library is built for Microsoft's toolchain
  (`x86_64-pc-windows-msvc`), still from Linux, with
  [cargo-xwin](https://github.com/rust-cross/cargo-xwin), `clang-cl` and
  `lld-link`. cargo-xwin fetches Microsoft's C runtime and Windows SDK,
  under Microsoft's terms, yours to accept. The game carries its C
  runtime: nothing to install before it.

- For Android, Google's SDK and NDK (`ANDROID_HOME`,
  `ANDROID_NDK_HOME`), under Google's terms, yours to accept, with
  [cargo-ndk](https://github.com/bbqsrc/cargo-ndk), Godot's export
  template for Android, and a Java (`JAVA_HOME`). `make android-apk`
  builds the package for tablets (arm64, Android 7 and later), with the
  notices in it, unsigned: `dist/rustine-android-<version>-unsigned.apk`.
  `scripts/sign-apk.sh UNSIGNED SIGNED` signs it where the key is
  (`ANDROID_KEYSTORE`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`,
  and `ANDROID_CERT_SHA256`, the certificate it must be signed with).
  The package also holds the Java libraries Godot's template takes,
  listed for the notices in `crates/godot/android/JAVA-LIBRARIES.txt`:
  the build fails where they are no longer those (a newer Godot).

- For the companion, a phone's app (`companion/`, `crates/companion`),
  the same SDK and NDK (the platform `android-37.2` and the build tools
  36.1.0, which its libraries ask for), cargo-ndk, a Java and
  [Gradle](https://gradle.org/) (`GRADLE`, `gradle` by default), which
  fetches the app's libraries from Google's and Maven's repositories
  (`companion/gradle/libs.versions.toml`). `make companion-apk` builds
  the package for phones (arm64, Android 8 and later), with the notices
  in it, unsigned: `dist/rustine-companion-<version>-unsigned.apk`,
  which `scripts/sign-apk.sh` signs as it signs the game's, with the
  same key. Its Java libraries are listed for the notices in
  `companion/JAVA-LIBRARIES.txt`: the build fails where they are no
  longer those (a newer library: list them again from what the build
  says it found). It is the instance's as the game is
  (`RUSTINE_DEFAULT_SERVER`, `RUSTINE_DIRECTORY_URL` and its keys,
  `RUSTINE_UPDATE_URL` and its keys): without the last two it never
  updates itself.

The installer puts `rustine.exe` and its library, `rustine_godot.dll`, in
place. Games up to 0.26 were built with Bevy, and some with NVIDIA DLSS:
the installer takes away what those left beside themselves. A game runs
once on a computer (`rustine_game::instance`): run by hand, or to
uninstall, while a game runs (perhaps put away in the notification area,
out of sight), the installer first asks it to quit (`instance.ask`,
beside its logs), then waits for it as it waits for older games, which
do not hear that. The uninstaller also takes away the game's start with
the computer (the `Rustine` value of the user's `Run` key), which the
game writes where its settings ask for it (`rustine_game::autostart`),
and the name and picture its notifications go under (the user's
`Software\Classes\AppUserModelId\Rustine`, which the game writes
itself, `rustine_game::registry`: Windows shows no notification of a
program that has not said them). `make test-installer` starts the game
a second time while it runs, sees it write its start with the computer
and its notifications' name, and uninstalls it while it runs.

After a change to the updater or to the installer, `make test-self-update`
plays the whole thing under Wine: an installed game finds the next version,
refuses it when it is signed with another key, leaves it alone until it is
asked for, then downloads it, installs it over itself and starts the new
game. It builds the game twice, so it is slow.

`make test-self-update FROM=v0.26.0 DLSS=1` does the same from the game
players had before Godot, built from its tag by its own Makefile, as it
was published (which takes what that version's DLSS build took: NVIDIA's
SDK, `docs/ray-tracing.md` of that tag): the new game must start in its
place, find the player's routes and settings, and leave nothing of
NVIDIA's behind. It is the check of the passage from the last Bevy game
(0.27 was the first Godot one), worth running after a change to the
installer for as long as players may still have 0.26.

## Publishing

The server serves its `--download-dir` under `/download/`.

1. Copy the installer to `<download dir>/windows/`, and once more as
   `windows/rustine-setup.exe`: the download page links there when it
   cannot read the manifest. Copy the Linux archive to
   `<download dir>/linux/`, and once more as
   `linux/rustine-linux-x86_64.tar.gz`; the Android package, signed, to
   `<download dir>/android/`, and once more as
   `android/rustine-android.apk`; the companion, signed, beside it, and
   once more as `android/rustine-companion.apk`.
2. Write the manifest and sign it:

   ```sh
   LINUX_ARCHIVE=dist/rustine-linux-x86_64-0.4.0.tar.gz \
   ANDROID_APK=dist/rustine-android-0.4.0.apk \
   COMPANION_APK=dist/rustine-companion-0.4.0.apk \
   scripts/make-manifest.sh 0.4.0 dist/rustine-setup-0.4.0.exe \
       https://rustine.example.org/download/windows \
       "Ce qui est nouveau, en une ligne." "What is new, in a line." "Was neu ist, in einer Zeile." > latest.json
   minisign -S -s update.key -m latest.json -t "rustine 0.4.0"
   ```

   The Linux archive is said to be served from beside the installer's
   directory (`…/download/linux`), and the Android package too
   (`…/download/android`). Without `LINUX_ARCHIVE` the release has no
   Linux game, and the download page says the game is built from its
   sources; without `ANDROID_APK`, no Android game, and the page says
   there is none on this server yet; without `COMPANION_APK`, no
   companion (`companion-android-arm64` among the manifest's files), and
   the page says so too.

   The notes are what the game shows when it offers the update: in French first,
   then in English and in German. A game reads its own language, and the
   French ones when its own is missing. With `NEWS_DIR=release-notes/mail`
   in the environment, the manifest also carries what is new at more
   length (`news`: a line a thing, its emoji first, the weekly mail's
   text, less the mark that asks for an emoji's colour picture, U+FE0F,
   which the game's fonts do not know, and less the lines that start
   with 🛠️, which are for the administrators of a server alone and go to
   them in a mail of their own): a game from 0.81 on shows that list, an
   older one the notes.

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
(`make check`, `make notices`), and the two tests under Wine where the
installer or the updater changed.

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
the manifest, with `release-notes/mail/` (the same at more length, which
the game lists when it offers the update). The job refuses a release whose notes have not
changed since the one before (`scripts/check-release-notes.sh`).

**The tag's pipeline** builds the game for the instance (its installer,
its Linux archive, and its Android package and the companion where the
instance makes them), tries the installer under Wine, signs the Android
packages, writes and signs the manifest, builds the server's image and pushes it to the project's
registry. Then, in this order: the server is started on the new version,
the installer and the manifest are published (the manifest last), and
both are asked from outside which version they are. On `main`, `game`,
`game-android`, `companion-android`, `sign-android`, `manifest` and
`server-image` can be started by hand as a rehearsal: they publish
nothing, and the manifest and the Android packages are signed by keys
made for the occasion. Nothing of the checks compiles the companion's
Kotlin: the job `companion` builds the app on a branch that changed it
or what builds it (on a runner without Google's SDK it says so and
builds nothing).

What it takes:

- two runners with the Docker executor, tagged `rustine` and
  `rustine-release`, the second for protected refs only and with caches
  of its own: nothing a branch builds ends up in a release. Both keep
  `/cache/target`, `/usr/local/cargo/registry` and
  `/root/.cache/cargo-xwin` (Microsoft's C runtime and SDK) from one job
  to the next. The image of the tools (`deploy/ci/Dockerfile`) and the
  server's are built without privileges, by BuildKit; on Docker that
  takes `security_opt = ["seccomp:unconfined", "apparmor:unconfined"]`.
  For the Android game and the companion, the runners also bring
  Google's SDK and NDK, read-only, at `/opt/android-sdk` (a volume of
  theirs: never in an image; with the platform and the build tools the
  companion asks for, see "Building"), and keep Gradle's downloads in
  `/cache/gradle`;
- the variables `INSTANCE_URL` (e.g. `https://rustine.example.org`) and
  `UPDATE_PUBLIC_KEYS` (what `RUSTINE_UPDATE_KEYS` is built with). They
  are not called `RUSTINE_…` on purpose: what the game and the server
  read from their environment must not reach the checks;
- protected: `SEMANTIC_RELEASE_TOKEN` (a token of the account that pushes
  the release commit and the tag: `api` and `write_repository`, and the
  right to push to `main` and to create `v*` tags, both protected),
  `UPDATE_SECRET_KEY` (a file: the secret key), and for the deployment
  `DEPLOY_HOST`, `DEPLOY_SSH_KEY` and `DEPLOY_KNOWN_HOSTS` (files);
- for an Android game and the companion: `ANDROID_CERT_SHA256`, the
  SHA-256 of the key's certificate (without it, neither is made), and,
  protected,
  `ANDROID_KEYSTORE` (a file: the key in base64, `android.p12.b64`
  above, as a variable holds text) and `ANDROID_KEYSTORE_PASSWORD`
  (masked); `ANDROID_KEY_ALIAS` where the key is not named `rustine`.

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
if its manifest is signed by one of `KEYS` and names that very installer,
and that very Linux archive, Android package and companion when it names
them (a
script older than one of them publishes the others without it, while
the manifest names it, and the job `verify` fails: install the new
script before):
whoever steals the deployment key can publish nothing of their own, and
whoever steals the signing key still has to get in. To go back to an
older server: `ssh deploy@host "server 0.3.0"` from a job, or the
re-deploy button of the environment (not below 0.58 once it has run:
`docs/security.md`, "Going back to an older server"). On `main`, the job `production`,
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
be renamed, not written over), and its library if it cannot be written
over (`rustine_godot.dll.old`), puts the new ones in their place, and says how
far it is in `install.progress`, next to itself. The game shows two bars,
the download then the installation, and a "Restart" button when both are
done: the new game starts, the old one closes, and the new one, which
waits for it to (one game at a time: it takes its place,
`RUSTINE_TAKES_OVER`), removes what was moved aside. An installer that fails puts the old game back, and
the player can try again or carry on.

On Linux, the game says that a newer version is out and installs nothing:
its player downloads it from the website and replaces the folder.

On Android, the game downloads the package and checks it as it would an
installer, then hands it to Android (its `PackageInstaller`), which asks
the player and installs it over the game, only if the same key signed
both; the game closes as it is replaced, and its player opens it again.
The first time, Android shows the page where the player allows Rustine
to install apps, and the game asks them to come back to it.

The companion does the same for itself (`crates/companion`'s
`update.rs`, `Update.kt`): at its start it asks the manifest for its own
file (`companion-android-arm64`), through the game's own check, and
offers the newer app on its first page and on the way to sign in; it
downloads it, checks it and hands it to Android.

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
