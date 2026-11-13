# Rustine

Open-source indoor cycling game for Linux and Windows, in Rust. The README
holds the pitch, the roadmap and the design; this file holds the rules for
working on the code. Machine-specific setup (where builds run, which machine
is next to the bike) lives in `CLAUDE.local.md`, which is not committed.

## This repository is public

- Never commit internal hostnames, IP addresses, credentials, tokens or
  personal data.
- Raw captures (`captures/`, gitignored) contain device addresses and serial
  numbers. Tests may use excerpts, with addresses and serials replaced.
- Strava and other API secrets never go in the repository or in the client:
  OAuth token exchanges go through the server.

## Layout and boundaries

- `crates/proto`: wire formats only. No I/O, no async, no platform code.
  Every decoder has unit tests, ideally built from real captures. `fit.rs`
  writes a ride as a FIT activity file, from the public description of the
  format: Garmin's SDK is under a licence that does not go with the GPL,
  none of its code comes here (reading a file with it, out of the
  repository, to check ours is fine).
- `crates/hub`: Bluetooth LE through btleplug (BlueZ on Linux, WinRT on
  Windows), tokio, and the `rustine-hub` CLI. `feed.rs` is what the game
  sees of the devices; `control.rs` drives a trainer from what the game
  wishes (`Plan` decides what to write and when, tested without
  Bluetooth); `rustine-hub trainer` goes through the same feed.
- `crates/sim`: physics shared by client and server. No I/O.
- `crates/i18n`: the languages (French, English, German) and the
  catalogues of texts: TOML, dotted keys, `{name}` values, `one`/`other`
  forms for a number. No I/O; the game and the server embed their own
  catalogues (`crates/game/locales/`, `crates/server/locales/`).
- `crates/world`: routes (a real road, its relief and its landscape): the
  file format and what reads it, no I/O and no engine. Route files are
  made by `scripts/import-route.py` from a GPX track and public data (one
  class per country, `France` and `Spain`, hands the same things to a
  common pipeline: a change to the pipeline must leave a French route
  byte for byte as it was, unless it is meant to change it.
  `scripts/tests/` holds that: the importer is run on a village that does
  not exist, built as France's data would describe it, and has to write
  the route kept there again; `scripts/route-diff.py` says what a change
  moved in a real route);
  `crates/client/src/route.rs` draws them and `ride.rs` rides them (the
  slope goes to the physics). A route made from someone's track is
  personal data: never in the repository, nor in a test.
  Reading a route also puts right what a file says that is not to be
  drawn as said (trees on a way or in water, `tidy.rs`; side roads that
  stop short of the road, `junction.rs`), and works out what everything
  placed along the road goes by: what kind of road it is and how wide
  (`Profile`, said by the file or two lanes), where another way opens
  onto it (`Mouth`), and the strips beside it (`Route::beside`: one for a
  car to pull over on a single lane, one for people, one for parked cars,
  which share no ground). A new thing a file may say is optional, and a
  file that does not say it is read, drawn and ridden exactly as before.
- `crates/net`: API types and the rules both sides enforce (user names,
  passwords, versions). No I/O. The server answers in English with an
  `ErrorCode`; the client words the code in its language. The API only grows:
  new fields are optional (`#[serde(default)]`), because a game meets a
  newer server before it updates. `activity.rs` is a ride: its samples, a
  column each, one value a second, what they add up to (worked out by the
  server, never taken from a game) and what makes them a ride.
- `crates/server`: axum + SQLite (rusqlite, bundled) + Argon2. Session
  tokens are stored as SHA-256 hashes; the first account needs the one-time
  setup code printed in the log. It also serves the website from
  `crates/server/web/` (built into the binary; no inline script or style,
  the content security policy forbids them), `/download/` and `/healthz`.
  Its pages are templates rendered in the reader's language (`i18n.rs`:
  `{{key}}`, `{{base}}`, `{{>nav}}`): the one the address names
  (`/de/compte`), else the browser's; `?lang=de` redirects there. A link
  inside a page starts with `{{base}}`. `users.lang`, set from
  `Accept-Language` when a user registers or logs in, is the language
  their mails are written in.
  Schema changes are new entries of `MIGRATIONS` that only add (columns,
  tables). Docker files in `deploy/server/`.
  Accounts are asked for, verified by e-mail, then approved
  (`api/register.rs`, `api/admin.rs`; whole journeys tested in
  `api/flows.rs`). Three rules hold everywhere: a stranger never learns
  whether an address has an account (same answer, and a mail to its
  owner); tokens sent by mail sit in the URL fragment and are used by a
  POST, never by opening the link; the website's session is a cookie that
  only this site's own pages can use (`extract.rs`). The mails are French
  plain text, in `mail.rs`. Web pages put what people typed in the page
  as text (`textContent`), never as HTML.
  `directory.rs` is the directory of instances (`--directory`): read by
  anyone, proposed to by this server's players, decided by its
  administrators. It never fetches an address it is given.
  `presence.rs` is riding together (`rustine_net::ride`, a WebSocket):
  the server relays where each game says its rider is, bounded, and
  simulates nothing; one seat per account.
  `api/activities.rs` keeps rides (`rustine_net::activity`): a game names
  each ride itself, so one sent twice is kept once; the samples are
  stored compressed beside what they add up to; a rider's rides are shown
  to nobody else, administrators included (somebody else's is a 404).
  `api/routes.rs` shares routes with the members
  (`rustine_net::routes`): an administrator sends a route file from the
  website's admin page, the server reads it as the game does
  (`rustine_world`) and keeps it gzipped in the data directory
  (`routes/`, out of the database and its daily copies); a file of the
  same name replaces the route. Members list them and download them,
  nobody else.
  What a server stores about people is said on its privacy page
  (`web.privacy` in the catalogues): a change to one is a change to the
  other.
  `strava.rs` and `api/connections.rs` send rides on to Strava
  (`rustine_net::connections`, `docs/strava.md`), with the application a
  server's administrator registered. A linking starts in the game and
  ends on the website's `/strava` page, which names the account and
  links nothing before a click: what Strava sends back does not say who
  started. Strava's tokens stay in the database: never in an answer,
  never in the log, and given back to Strava when a link or an account
  goes. Calls to Strava block: on the blocking pool, and never while
  holding the database (`state.db()` is not re-entrant: a function that
  takes it says so). Rides on their way are a queue in the database,
  worked by one task; the tests talk to a Strava of their own
  (`api/strava_flows.rs`), which is also how a new call to Strava gets
  tested.
- `crates/game`: what the game is made of, whatever engine draws it
  (glam, no engine): the world a route or the track is built into
  (`geometry::FlatMesh` and the builders), what lives in it and the
  traffic, the hour and the weather, the ride (`RideSession::step`), the
  devices, what is asked of the trainer (`trainer::wish`, where the
  hardware rule below is kept), riding together, the game's services
  (server, updates, rides kept, shared routes, settings, log), its
  texts (`locales/`) and its command line. Its threads pass plain data;
  a game shell calls its steps every frame and draws what they say. The
  game is moving from Bevy to Godot: `crates/client` is frozen (no
  release until the Godot game ships) and goes once Godot has caught
  up. What is said of the client's files below holds where that code
  now lives, here.
- `crates/godot`: the game in Godot 4.7, being built to take the Bevy
  client's place: a library Godot loads (godot-rust,
  `godot/rustine.gdextension`), whose `RustineGame` node is the root of
  `godot/main.tscn`. A `FlatMesh` becomes Godot's mesh with each
  triangle's corners turned the other way (Godot's front faces) and its
  colours linear. Nothing of Godot leaves the main thread. The crate
  denies `unsafe` rather than forbids it: only `lib.rs`'s `entry`, which
  says the library is an extension, may use it. `godot/` is the Godot
  project in text files (`project.godot`, scenes, `export_presets.cfg`):
  the game runs with `godot --path godot -- <the game's options>`, and
  the options Godot does not know reach the game as well (a shortcut of
  the Bevy game says `rustine.exe --low`).
- `crates/client`: the Bevy game (binary `rustine`), egui menus. Geometry is
  built in code with `geometry::FlatMesh` (one colour per face, one shared
  vertex-coloured material); no art assets yet. A rider (`rider.rs`) has
  its own meshes, recoloured in place, and moves from its own `Rig`: there
  can be several. `presence.rs` draws the others: a thread holds the
  connection during a ride, and each rider is carried from its last word
  to now (`Drawn::follow`). Looking at it takes two games logged in as two
  riders: debug builds go straight to a ride with `--preview ride`.
  `recorder.rs` keeps a ride started from the menu of an account: a line
  for each second of the ride's own clock in a journal
  (`rides/<id>.rec` in the data directory), locked while it is written,
  sent when the ride ends or at the next login, and deleted once the
  server has it; a journal is only ever sent to the server and the
  account it was ridden for.
  `shared_routes.rs` brings the server's routes when a session starts:
  kept per server in the data directory (`routes/<server>/`), a file
  renamed into place only once it is byte for byte the one listed, and
  listed with this computer's routes (one of the same name and length
  is this computer's), offline too. `ui/settings.rs` is where a player links
  Strava: the game opens the address the server gives only when it is
  Strava's own, and never sees a token. Its other page is the video
  settings (`config::Video`, kept on the computer, reached from the foot
  of every menu): `video.rs` makes the window follow them and
  `scene::apply_quality` the picture, at once. A new setting is a field
  whose default is what a first start has; a file written by an older or
  a newer game never loses the rest of what it says (tests in
  `config.rs`). The page is looked at with `--preview video`, a way of
  making the picture with a `"video": {…}` in the configuration of a
  `--demo --screenshot` run.
  `raytracing.rs` is the experimental ray tracing (the engine's Solari,
  `docs/ray-tracing.md`), decided when the game starts: the renderer is
  deferred, `FlatMesh` builds meshes whose faces point at their colour
  in a palette instead of carrying it (rays do not read vertex colours),
  and `scene::Picture` says what of the settings still holds. Rays go
  wrong on triangles tens of metres wide (far ground then flickers
  black): what is traced is made of small ones, the whole terrain
  included (`route::terrain`). Four
  things stay true: a game that did not ask, or a card that cannot, is
  built and drawn exactly as before; a game that ended badly with rays
  starts without them the next time; what is painted rather than lit
  (sky, clouds) uses `build_painted` and stays out of the rays' world;
  and so does what glows (windows, lamps): the engine shares the rays it
  sends towards lights evenly among them, and the sun is to have them
  all. A painted mesh never takes the world's material (under rays its
  colour comes from a palette it has no place in), and the clouds are
  painted from the hour under rays (`daylight::PaintedClouds`): lit by
  the rays, their undersides took the hills' green and showed as olive
  slabs over the mountains.
  `dlss.rs` is NVIDIA DLSS, behind the `dlss` feature (see "Licence"):
  without the feature it says "no" and the game is the same as ever; the
  engine's DLSS code only compiles with NVIDIA's SDK present, so
  `make check` cannot see it and a change there is checked by building
  with the feature (`make check-dlss`). Even in a build that has it,
  NVIDIA's code runs only in a game whose player turned DLSS on: it is
  started with the renderer or not at all (`dlss::engine`), under the
  same mark as rays. That stays true: a published game must start the
  same on a card that is not NVIDIA's as it did before DLSS. The menus make two kinds of calls
  (`ui/mod.rs`): the one a screen waits for (`Ui::run`, one at a time,
  with a spinner) and those nothing waits for (`Ui::run_quietly`), which
  go with the session. Bevy's
  features are listed
  one by one in the root `Cargo.toml`: a new need (audio, text, glTF…) is a
  feature to add there, and megabytes in every download.
  `trainer.rs` is what the game asks of the trainer, every frame (the
  feed writes only what changed): the road's grade around the rider times
  the difficulty, flat outside a ride, and the virtual gear, which
  `devices.rs` counts from the Ride's shifters; the gear is shown where the
  trainer has them (Zwift's protocol). The game's speed comes from the
  power as ever, never from the trainer's.
  `daylight.rs` is the hour: twelve times as fast as a ride (a day in
  two hours), from a start the settings choose; one light that is the
  sun by day and the moon by night; the sky's dome repainted twice a
  second in its corners. Where rays are traced, nothing that changes
  over time may be a material (the rays' world would be made again each
  time) nor a new picture for the sky (it reaches the rays too late and
  they take a white one): colours go in a mesh's corners, and the sky's
  light only changes strength.
  `weather.rs` is the weather: drawn at a ride's start, turning now and
  then over a minute, held by the settings or `--weather`; it dims the
  sun, greys the sky, shows more layers of clouds, shortens the haze and
  shows the rain around the camera, all blended, through `daylight.rs`.
  `life.rs` puts life around the road and the track (people, some
  running, dogs, cows, sheep, horses, roe deer, cars, tractors, birds and
  birds of prey, squirrels, rabbits, other cyclists on the tracks, an
  airliner that crosses the sky the camera shows): placed from what a
  route says of its land, with numbers drawn from positions (`dice`), so
  the same at every ride and on every machine. What does not move goes
  into the world's own meshes (`life::still`), what moves is drawn from a
  handful of shared meshes. Nothing of it ever stands or moves where a
  rider can ride (a rider may take the whole width of the road): what is
  parked or walks keeps to the verge, and out of the walls. It takes its
  place there from `Route::beside` and from nowhere else, so that people
  and parked cars are never on each other's ground, and keeps out of the
  mouths of the side roads.
  `night.rs` lights the night where the picture is made without rays
  (rays take only the sun and what glows): a handful of lights, none
  casting a shadow, moved to the nearest street lamps, lit windows and
  cars as the rider goes, and the bike's own lamps (the rear one
  brighter under the brakes). A light is never a new material: lamps
  are shown or hidden.
  `traffic.rs` drives the cars: the other roads are a network (ends that
  meet are a junction, an end by the rider's road a turning onto it), and
  a car on the rider's road follows the rules at the top of that file
  (`manners`, tested): it gives way at a turning, keeps to the half of
  the road the rider is not on, never overtakes into a car that comes,
  and is never run into from behind; on a single lane it pulls over
  onto the verge and waits for the rider to go by, and does not overtake
  at all. A change there keeps those true.
- `scripts/game.sh` builds the game a release is made of: the library of
  `crates/godot` (for Windows `x86_64-pc-windows-msvc`, through
  cargo-xwin; `make check` keeps building `x86_64-pc-windows-gnu`), then
  Godot's export of `godot/` around it (`export_presets.cfg`, which says
  the version the executable carries). Releases are no longer built with
  DLSS: what the Bevy game had of it waits for the Bevy game to go.
  `make linux-archive` makes the Linux game, which the manifest offers
  too; games on Linux say it is out and do not install it.
  `godot/GODOT-COPYRIGHT.txt` is Godot's own list of what it is made of
  and under which licences, for the version the game is exported with:
  `make notices` adds it to ours.
- `installer/windows/rustine.nsi`: the Windows installer, per user, without
  administrator rights; `/S /UPDATE /STAY` is what the game runs to update itself
  while it stays open (the installer moves the running game and its
  library aside and says how far it is; `/S /UPDATE` alone, which waits
  for the game to close and starts it again, is what games up to 0.16
  run and must keep working; it takes away what a game built with DLSS
  left) (`crates/game/src/update.rs`: a minisign-signed manifest, a
  strictly newer version, a download checked against it). A change to either goes
  through `make test-self-update` (Wine, two release builds), and
  `docs/release.md` stays true. `crates/client/assets/icon/` holds the logo and what
  `scripts/make-icons.sh` makes of it.
- `.gitlab-ci.yml`: the pipeline (`docs/release.md`, "From a pipeline").
  The checks below on every branch, and a release from a tag, in an image
  of the tools that it builds itself (`deploy/ci/Dockerfile`: free
  software only, Godot and its export templates included; Microsoft's
  SDK comes from the runner, never from an image). The version is nobody's to edit: `semantic-release`
  (`.releaserc.yml`) works it out from the commits when a release is asked
  for, and `scripts/set-version.sh` writes it everywhere it is.
  `deploy/server/rustine-deploy` is all a pipeline may do on the machine
  of a server: it publishes a game only if its manifest is signed and
  names that installer (and that Linux archive). `renovate.json` says what Renovate proposes (no
  lock file maintenance: `Cargo.lock` holds `prettyplease` back, and
  keeps `bindgen` on `syn` 2, for the bindings DLSS is built with; a new
  dependency can make cargo move `bindgen` to `syn` 3, which
  `make check-dlss` then refuses).
- Shared logic goes in engine-independent crates; Bevy only appears in
  `client`.
- A route is a profile (distance → elevation, grade, coordinates). Video,
  procedural 3D and real topography are interchangeable ways of showing it.
- Linux and Windows are both first-class: no platform-only dependency in a
  shared crate, platform code behind `cfg`, and the Windows target must keep
  building.

## Hardware safety

- Nothing writes to a trainer unless the user asked for that command: in
  the game, ticking "the trainer follows the grade" (`config::Trainer`, off
  at first, never in `--demo` nor with `--simulate-power`); on the command
  line, `rustine-hub trainer`. `dump` only listens to trainers; its only
  write is `RideOn` to Zwift controllers.
- Never suggest or perform a controller firmware update: Zwift Ride firmware
  newer than 1.2.0 is locked to Zwift.
- Zwift-protocol virtual shifting ends when the game stops, when the box is
  unticked and when the trainer disconnects: the trainer is disconnected,
  FTMS reset first (`hub/src/control.rs`; KICKR CORE firmware 1.5.36 fixed a
  bug where the mode outlived the app). That stays true.

## Licence

Rustine is GPL-3.0-or-later (`LICENSE`, `license.workspace = true` in every
crate). Dependencies and any third-party code must be GPL-3.0 compatible:
MIT, Apache-2.0, BSD, ISC, Zlib, MPL-2.0, LGPL and the like are fine;
GPL-2.0-only, proprietary or non-commercial licences are not.

One exception, decided by the copyright holder and written down in
`LICENSE-DLSS.md`: NVIDIA's DLSS SDK, in builds made with the client's
`dlss` feature and only there. It is not a precedent: another proprietary
library takes another decision of his, not a line added to that file.
Nothing of NVIDIA's is ever committed (the SDK is fetched by whoever
builds, `DLSS_SDK`), and a build without the feature has nothing of it.

## Protocol sources

Protocol facts may come from public community work (see the README) and
from our captures. Do not copy code from projects under non-permissive
licences (BikeControl has been non-commercial since its `gpl3` tag):
reimplement from the facts. pymmog/virtual-cog's `zwift.proto` is in the
public domain (Unlicense) and is the reference for the Zwift trainer
protocol (`HubCommand`, `SimulationParam`, `PhysicalParam.GearRatioX10000`,
`HubRidingData`).

## Checks

All of these must pass before a commit (`make check` runs them):

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --target x86_64-pc-windows-gnu   # Windows must keep building
python3 -m unittest discover -s scripts/tests   # the route importer
```

A new dependency also goes through `make notices`, which fails on a licence
`about.toml` does not accept.

The pipeline runs all of this again on every branch and, where the
installer or the updater changed, both tests under Wine: a red pipeline
is to be looked at, not waited out.

Some changes take more, because `make check` cannot see what they touch:

- `dlss.rs`, or anything behind `feature = "dlss"`: `make check-dlss`
  (needs NVIDIA's SDK, `docs/ray-tracing.md`).
- the installer, the updater, `scripts/game.sh`, or what the game is
  exported with (`godot/export_presets.cfg`): `make test-installer` and
  `make test-self-update`. Until the first release of the Godot game,
  `make test-self-update FROM=v0.26.0 DLSS=1` too: the passage from the
  Bevy game players have (`docs/release.md`).
- `deploy/server/rustine-deploy`: `deploy/server/test-deploy.sh`, which
  needs Docker (a registry and a server of its own, thrown away).
- `crates/server/web/`: a look at the pages in a browser.
- what the picture is made with (`scene.rs`, `raytracing.rs`,
  `geometry.rs`): a ride captured in each way of making it, the light
  mode and ray tracing included, since each is another renderer path.

To see what the game looks like without a person in front of it, run it
with `--demo --screenshot shot.png` (add `--server <addr>` instead of
`--demo` to capture the menus, `--route FILE` to ride a route; with routes
in the routes directory and no `--route`, a demo opens on the choice of a
road) and look at the image. `--ray-tracing` and `--dlss MODE` (hidden
options) make that one run trace rays or use DLSS without touching the
saved settings (`--no-ray-tracing` and `--dlss off`: without them), and
the log of a `--screenshot` run says how many frames a second were
drawn. A picture does not show what flickers: `--screenshots 8` saves
eight frames in a row, and with the rider still (`--demo-power=-100`)
what differs between them does (`--screenshots-every 0.5` spaces them
out, for what wavers more slowly). Ray tracing runs on Mesa's software
renderer (lavapipe), slowly; DLSS only on an NVIDIA card.

## Conventions

- English for code, comments, docs and commit messages. What a player
  reads exists in French, English and German, and never in the code: a
  new text is a key in the three catalogues of its crate (`locales/`),
  a whole sentence with named values, never pieces glued together. The
  game reads it with `t("…")`, `tr!("…", name = value)` or
  `trn!("…", n)`; a page of the website with `{{key}}` (`web.key`), its
  script with `t("key")` (`js.key`); a mail is `mail.<kind>.subject` and
  `.body`. Tests fail on a key one language lacks, a key asked for that
  does not exist, and a text nobody uses. Tests read French (the default
  language there). The server never words anything for the game: it
  sends codes (`crates/net`).
- Conventional Commits (`feat:`, `fix:`, `docs:`, `refactor:`, `test:`,
  `ci:`, `chore:`). The type is what the next version is made from: a
  `fix:`, a `perf:` or a `refactor:` makes a patch version, a `feat:` a
  minor one, and so does what breaks something (`feat!:`) before 1.0; the
  others release nothing. So a `feat:` is something a player or whoever
  runs a server gets, not a new test or a new job.
- `release-notes/` says what is new since the last release, in the game's
  three languages, three short lines at most
  (`scripts/check-release-notes.sh`): it is what a game shows when it
  offers the update, to people who are not developers. What a player
  sees or can do, in everyday words: no technical term, nothing of how;
  several changes share a line, and fixes come last in a few words
  ("Corrigé : …"). A change players will notice is said there, in the
  commit that makes it, rewriting the whole so that it stays that short;
  the first one after a release starts the text again.
- Dependencies are declared once in the root `Cargo.toml`
  (`[workspace.dependencies]`) and lints in `[workspace.lints]`.
- Default rustfmt settings.
