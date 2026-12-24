# Rustine

An open-source indoor cycling game for **Linux, Windows and Android tablets**, written in Rust:
ride your smart trainer on procedurally generated roads, real topography or
roads you filmed yourself, shift with Zwift Ride controllers, ride with
friends, and send your rides to Strava.

> *Rustine* is French for the patch you glue on a punctured inner tube.

**Status: early.** What exists today:

- **the game** (`rustine`, Windows, Linux and Android, made with
  [Godot](https://godotengine.org)): log in to a Rustine server, or try it
  without an account, then ride an open-air velodrome or a real road with
  your trainer's power, in a low-poly, flat-shaded world; on Windows it
  comes as an installer that needs no administrator rights, on Linux as an
  archive to unpack anywhere, on an Android tablet as a package from the
  server's download page, played by touch;
- **the server** (`rustine-server`): accounts, the first one becoming the
  administrator with a one-time setup code, the others asked for by their
  owners, with an e-mail address to verify and the administrator's
  approval; and the website the game is downloaded from;
- **the companion** (« Rustine Compagnon », an Android app for the
  rider's phone, from the same download page): their rides, the riders
  they follow, notifications only their phone can read, rides with
  friends agreed on beforehand, and the remote of the ride on in their
  game;
- **`rustine-hub`**, a command-line tool that finds the controllers, trainers
  and sensors around the bike and records what they send.

Once asked to, in the settings, the game sets the trainer's resistance
from the road: the grade on any FTMS or FE-C trainer (a resistance level
on an exercise bike that takes no grade), and 24 virtual gears on a
trainer that speaks Zwift's protocol (the Wahoo KICKR CORE with the Zwift
Cog, for one), shifted with the Zwift Ride.

## Hardware

| Device | Firmware | Status |
|---|---|---|
| Zwift Ride controllers (V1) | 1.2.0 | buttons and paddles decoded |
| Wahoo KICKR CORE (Zwift One, Zwift Cog) | 1.5.36 | power, cadence and speed read; grade and 24 virtual gears through Zwift's protocol |
| Any FTMS trainer | – | power, cadence and speed read; grade through FTMS simulation |
| FTMS exercise bike without grade nor power (Domyos EB140 B) | – | on trial (Settings › Trainer): cadence read, power estimated from it; grade made a resistance level |
| FE-C over Bluetooth, without FTMS (Van Rysel D500 of 2023, older Tacx) | D500: 0.104 | power, cadence and speed read; grade through FE-C (tried on a D500, 2026-11-28); ERG where the trainer says it has it (the D500 does not) |
| BLE power meter, BLE heart rate strap | – | standard profiles, decoded |

> **Do not update your Zwift Ride controllers past firmware 1.2.0** (nor use a
> Click V2): later firmware only works with an app after a handshake that
> Zwift's servers renew about every 24 hours. Rustine will not try to get
> around that.

## Platforms

Linux and Windows are both first-class targets. Development happens on Linux
(BlueZ); Windows builds are cross-compiled and use the native Windows
Bluetooth LE API. Android tablets (Android 7 and later, 64-bit) come
next: the same game, cross-compiled with Google's NDK, its Bluetooth
through Android's own API. Nothing in the shared crates may depend on
one platform.

## Build

On Linux, Rust (stable) plus the D-Bus headers BlueZ is reached through,
and [Godot](https://godotengine.org) 4.7 for the game:

```sh
sudo apt install pkg-config libdbus-1-dev bluez
cargo build                                    # the server, rustine-hub, the game's library
godot --headless --path godot --import         # once, in a fresh checkout
godot --path godot -- --demo                   # the game, options after --
```

`godot/` is the game's Godot project and `crates/godot` the Rust it
loads; everything else the game is (its world, its menus, its services)
is plain Rust in `crates/game`. The game needs glibc 2.34 or newer,
`libdbus-1`, a graphics card with Vulkan, and a running `bluetoothd`.

`make check` runs what every commit must pass, the Windows build
included (`x86_64-pc-windows-gnu`: `gcc-mingw-w64-x86-64` and that Rust
target).

`scripts/game.sh` exports the game for Windows, Linux or Android, which
is what a release is made of: `make installer` builds the Windows
installer into `dist/` (it needs Godot's export templates, cargo-xwin,
NSIS's `makensis`, and [cargo-about](https://github.com/EmbarkStudios/cargo-about)
for the notices of third-party licences it ships), `make linux-archive`
the Linux game, `make android-apk` the Android game (with Google's SDK
and NDK), `make companion-apk` the companion (`scripts/companion.sh`:
the same SDK, and Gradle). [docs/release.md](docs/release.md) tells how a release is
built, signed and published so that the game updates itself from your
server.

## Usage

### Server

```sh
cd deploy/server && docker compose up -d --build
docker compose logs rustine-server   # shows the one-time setup code
```

The server listens on port 7425 and keeps its SQLite database in a volume.
Until an administrator exists, every start prints a new setup code; the game
asks for it to create the administrator account (Argon2 password hashes,
30-day session tokens stored hashed). API: `rustine_net::api`.

The same port serves the website (built into the binary: home, download,
sign-up, account, administration, privacy), the files of `--download-dir`
under `/download/`, and `/healthz` for load balancers. `--web-dir` names a
directory whose files replace or add to the built-in pages: that is where
an instance puts its own legal notice, `mentions-legales.html`, which the
public repository cannot hold.

A public server sits behind a reverse proxy that terminates TLS:
`deploy/server/compose.prod.example.yaml` is a starting point. Name the
proxies with `--trusted-proxies` so that the log shows the players'
addresses rather than the proxy's; `X-Forwarded-For` is believed from
nobody else. `--min-client` turns away games older than a version.

Started with `--registration approval` (and `--public-url`, where players
reach it), the server takes requests for accounts, from the game or its
website: the person gives an e-mail address and proves it by opening the
link sent there, then an administrator approves the account on the
website's `/admin` page; the game tells administrators how many requests
wait. Mails go through `--smtp-url` (`smtp://host:25`,
`smtp://user:password@host:587?tls=required`, `smtps://host`), from
`--mail-from`. Without an SMTP server they are written to the log, links
included: enough to try things out. `rustine-server mail-test ADDRESS`
sends a test mail, and `rustine-server reset-link USER` prints a link to
choose a new password, for someone whose mail does not arrive.

Players can turn on two-step verification: after the password, a code
of an authenticator app, a security key or a passkey (where the public
URL is HTTPS; the game has a page of the website approve it), or one of
the ten recovery codes given once; a computer or a browser trusted to
skip it for 90 or 30 days. `--mfa`
says what is asked of the accounts without it: `optional`,
`recommended` (asked at sign-in, which can be put off a month: the
default) or `required` from `--mfa-deadline` (a day; after it, an
account without a second factor can only add one, and older games are
asked to update). Its secrets are sealed with the key the server makes
at its first start, `data/keys/secrets.key`: back it up with the data;
the server refuses to start without it once something was sealed with
it. `rustine-server mfa-reset USER`, for someone who lost their phone
and their recovery codes, takes their second factors away in three
days: they are told by mail at once (no SMTP server, no reset) and can
keep them until then.

Each account has a security journal, which its owner reads on the
website's account page: a password changed or reset, a reset link made
from the command line, an address replaced, many wrong passwords tried,
what an administrator did to it, Strava linked or not; who did it and
from where, kept a year. What its owner should hear of at once is mailed
to them too: nothing is done to an account in silence. How accounts and
players' data are protected, and what is not: [docs/security.md](docs/security.md).

`--handle` gives the instance its short name: its riders are
`name@handle`. With `--directory`, the server also keeps a directory of
instances (`rustine_net::directory`, the website's `/annuaire`): itself,
and those its players propose and its administrators accept. A game built
with `RUSTINE_DIRECTORY_URL` offers that list instead of asking for an
address.

Every server has an identity, an Ed25519 key it makes at its first start
(`data/keys/instance.key`: back it up), and proves it to the games that
reach it by signing a challenge they draw (`rustine_net::identity`).
`rustine-server identity` prints it, with the listing to give a
directory so that it lists the server with its key; `identity rotate`
replaces it, the old key signing the new. A directory signs each entry
and its list with a key of its own (`--directory-key FILE`, made by
`rustine-server directory-key FILE`, which prints the public key games
are built with, `RUSTINE_DIRECTORY_KEYS`); its administrators can revoke
an instance's key. A game says whether a server is the directory's, not
in it (usable, said so), or not who it should be (a warning, before
anything of the player's is sent): [docs/security.md](docs/security.md).

With an application of its own at Strava (`--strava-client-id`,
`--strava-client-secret`), the server lets its players link their Strava
account and sends their rides there: [docs/strava.md](docs/strava.md).

The database is copied to `data/backups/` once a day (14 copies kept) and
before every schema migration; `rustine-server backup FILE` writes a copy
on demand, with the server running or not. Every option is also an
environment variable (`rustine-server --help`).

The website and the mails speak French, English and German. A page comes
in the language its address names (`/en/telecharger`, `/de/telecharger`),
else in the one the reader's browser prefers, else in English; a mail in
the language its reader last used the game or the website in. An
instance's own pages (`--web-dir`) may come one per language
(`mentions-legales.de.html` next to `mentions-legales.html`) and use the
site's own parts and words (`{{>nav}}`, `{{>footer}}`, `{{base}}`,
`{{footer.privacy}}`…).

### Game

```sh
rustine --server rustine.example.org        # setup, login, then the menu
rustine --server 192.0.2.10:7425            # a server on the local network
rustine --demo                              # straight to a ride, no server
rustine --demo --screenshot shot.png        # save a frame after 8 s and quit
```

`rustine` is the installed game (`rustine.exe` on Windows, `rustine` in
the Linux archive); from the sources, `godot --path godot --` takes its
place.

The game speaks French, English and German: the computer's language at
first, then whichever is picked at the foot of a menu (FR · EN · DE).

Without an account, "Try without an account" on the first screens starts a
ride at once, with the trainer if one is found and the keyboard otherwise.
With one, the menu's locker room is where the rider gets its colours (kept
with the account: others will see them) and the cyclist their weight (kept
on the computer and, encrypted with a key the server never has, on the
server; what the physics moves, with the bike). A ride started
from that menu is shared: the riders of the same server see each other on
the track, with their names, and the list of who is there says how far
ahead or behind each one is. The server only relays positions; each game
moves its own rider.

A ride started from that menu is also kept: a line a second (power,
cadence, heart rate, speed, distance, altitude, position) goes to a journal
on the computer, then to the server when the ride ends, or the next time
the game starts if the window was closed in the middle. The menu lists the
latest rides; a ride opens on what it adds up to and how it went, can be
saved as a FIT file (a virtual ride, as Strava, Garmin Connect and most
training sites import them; in the downloads directory, with the way to
both sites' import pages) and deleted. A ride
on a route says where the road really is; one on the velodrome draws its
laps at Lurenberg, out in the Atlantic. Rides under a minute or 200 m are
not kept, nor is anything ridden without an account. A rider's rides are
shown to nobody else.

Settings, in the menu, is where rides are sent on: on a server that has an
application at Strava, "Connect with Strava" opens the browser there, then
on a page of the server that asks to confirm. Rides on a trainer then go
to Strava by themselves when they end, as virtual rides; the others when
asked, from their screen, which says where each one stands. The same
settings say whether what leaves, to Strava and in the FIT file, tells
where the ride went.

Riding: power comes from the trainer; without one, the Up and Down keys
set it (`--demo` simulates it, `--simulate-power` does even with a trainer
connected, to try the controllers without pedalling). Pull a Zwift Ride
paddle out to change line (left: down towards the inside, right: up the
banking), push one in to brake; on a keyboard, Left/Right and Space.

"Home-trainer", at the bottom of every menu, is where the trainer's
resistance is asked to follow the road; until then nothing is ever written
to it. The trainer then feels the road's grade, times a difficulty (half
of it at first, as in Zwift; the game's speed always follows the real
grade). On a trainer that speaks Zwift's protocol it also has 24 virtual
gears, from gear 12: the shifters on the inside of the Ride's hoods shift
them, left for easier and right for harder (+ and - on a keyboard), and
the trainer works the resistance out itself. Unticking the box, or
quitting, hands the trainer back. Not in a demo, nor with simulated power.

The Training tab holds structured sessions written from published studies
(Seiler's 4 × 8, Rønnestad's 30/15, Tabata, threshold 2 × 20, sweet spot,
endurance, leg speed, strength), each with its source: pick one, the FTP
it is ridden at (the rider's, when the account knows it) and where (the
velodrome or a route). During it, a strip above the route's profile shows
its steps in the colours of their power zones, what is asked now and next
and how long is left, with three beeps before each change; N, or right on
the Ride's pad, goes on to the next step. The trainer follows the road's
grade as on any ride: the power is held with the gears. Or, on a trainer
that says it can, ticked at first, it holds the power each step asks
whatever the cadence (ERG): once the legs turn at 50 rpm, let go under
45 rpm for two seconds until they turn at 65 again (the road meanwhile),
the shifters setting it a percent harder or easier a press; free steps
and those all out are ridden on the road, and a lap ridden with the
power held counts on no route's board. At the end the session is scored
out of 100 (the power held, the cadence where one is asked, how much of
it was ridden), with a line for each part and how much of it the trainer
held the power; a ride from an account is kept with the session it
followed. The Col du Firn, a climb of Listenbourg's beside the Col du
Lurenberg, goes from the village of Lärchenwald past a turquoise lake to
the refuge under the Firnenhorn's glacier, the snow on its heights
lower the rest of the year than in summer; the Grand Erg, its desert,
from the oasis of Palmenau among its date palms across the dunes and up
into the last of the Tables de Rotfels, tables of red sandstone; and
the Glutberg, a volcano of the Monts Brûlés, from Aschenbach among its
vines in the black ash up its flank, past cones of cinders and a flow of
lava, onto a spur over its crater and its lava lake, glowing day and
night, its fumaroles smoking; and the Voie céleste, a road in the sky
across Lumenstadt, on slim piers between parapets of glass and neon,
over avenues and streets with their traffic and towers of glass whose
offices light up in the evening, onto the roof of the Tour Lumen. A session may also be ridden
on a road made for it in a land of Listenbourg (its mountains, the Grand Erg, the Monts Brûlés or above Lumenstadt), at its FTP and the rider's weight: holding the
target, each climb tops out as its effort ends, and the recoveries roll
down. A ramp test, a minute at a time harder each until the legs
give up, offers 75 % of the best minute as the FTP; the rider's own
sessions are `.zwo` files (as Zwift, TrainingPeaks or intervals.icu write
them) imported with the system's own window. Plans of several weeks (Comeback, Foundations, Threshold, a
VO2max block) put the sessions in an order, with an FTP test at the start
and the end: the rider chooses their days, the game suggests the next
session and the server ticks what is done (a session ridden four fifths
through, a test once its FTP is taken), with a reminder by mail at the
hour they choose if they want one.

"Vidéo", at the bottom of every menu, sets the window (full screen, also
with F11; size; vertical sync) and what the picture is made with
(anti-aliasing, lens blur, ambient occlusion, shafts of sunlight, shadows,
sharpness, bloom), all remembered. Its "Mode léger" is the picture with
nothing added, for weaker GPUs; `--low` asks for it from the command line.
`--no-bluetooth` skips device discovery, `--no-update` the look for a newer
version at start (only builds made for an instance update themselves, see
[docs/release.md](docs/release.md)). The window is 1600x900 unless the
screen is smaller, or the settings or `--size` say otherwise. The server address and
session are remembered in the user's configuration directory. A server named without a
port is reached over HTTPS; with a port, it is one on the local network,
without encryption.

The game keeps a log of its current and previous runs, crashes included
(`%LOCALAPPDATA%\Rustine\data\logs` on Windows,
`~/.local/share/rustine/logs` on Linux); "Journaux" at the bottom of the
menus opens that directory. On Windows it is installed for the current user
only, in `%LOCALAPPDATA%\Programs\Rustine`.

### Routes

A route is a real road to ride, made from a GPX track: the road itself,
the relief around it, and what stands on it: fields in the colour of their
crop, woods, hedges and lone trees, houses at their place and height,
churches, the other roads, streams, pylons. The slope under the wheels is
the real one, and so is what the road is made of: a gravel track is
followed as a stony road, a farm track or a path, each as wide as it is,
without the lines of asphalt, and each rolling less well than the last.

```sh
scripts/import-route.py my-loop.gpx my-loop.route.json --name "My loop"
rustine --demo --route my-loop.route.json   # ride it straight away
```

The importer needs Python 3 only, and works for tracks in France and in
Spain (the peninsula and the Balearic Islands; near the border, say which
with `--country fr` or `--country es`). It asks public servers for a
rectangle around the track, and keeps what it gets in a cache next to the
route:

- in France, the mapping agency's data (IGN: RGE ALTI, LiDAR HD, BD TOPO,
  BD ORTHO, the Registre parcellaire graphique; Licence Ouverte 2.0), and
  Enedis's overhead medium and low voltage lines (Licence Ouverte 2.0) and
  their poles (ODbL);
- in Spain, the relief and the orthophotos of the Instituto Geográfico
  Nacional (MDT05, PNOA: the colour of the roofs; CC BY 4.0 scne.es), the
  use of every parcel of land (SIGPAC), the buildings and
  their parts, floors and years, and the pools (Catastro; not in the Basque
  Country nor in Navarre), and
  OpenStreetMap for roads, streams and names (ODbL: a route made with it is
  under the ODbL too when it is passed on). The country is drawn as it is
  in summer: straw-coloured grass, scrub, olive groves, white houses;
- in both, OpenStreetMap for the points of interest by the road (benches,
  picnic tables, fountains, cafés, restaurants, bars and shops, with their
  names), which no mapping agency publishes one by one, war memorials, wash
  houses and mountain passes, the car parks, and the pools of French
  gardens and the walls of Spain: a route that has some is under the ODbL
  too, and says so.

Whose data a route is made of is written in it, and shown while it is
ridden. The road of a route is wider than many a village
street: houses that would stand on it are moved back to its edge, streams
run beside it or under it, and the ground never rises above it. Route files placed in the `routes` directory next to
the game's configuration (`%APPDATA%\Rustine\config\routes` on Windows,
`~/.config/rustine/routes` on Linux) are listed in the game's Routes menu,
country by country, sorted by name, distance or climbing; the velodrome is
there too, in Listenbourg, a country that is on no map. A route says which
country it is in (`--region` says otherwise), and where on Earth each point
of its road is. Who rides without an account finds the same list: `--demo`
alone opens it when there are routes, and `--route` also takes the name of
one (`rustine --demo --route my-loop`). A route is ridden alone for now.

A server can share routes with its members: an administrator adds a route
file on the website's administration page (a file of the same name
replaces the route), and every member's game downloads the routes it
lacks when it logs in, keeps them, and lists them with its own; they stay
there to be ridden offline. A route of the computer and one of the server
of the same name and length are listed once.

A ride starts at the edge of the road, a foot on the ground: the bike
leaves when you pedal, and waits when you stop, even on a descent.

The country is lived in: cows in the meadows, tractors at work in the
fields, cars parked in front of houses and cars on the roads (the other
ones, where they take one road or another at a junction, and the rider's
own, where they give way, keep to the half of the road the rider is not
on and wait behind rather than overtake into traffic), people out
for a walk on the paths and through the villages, some with their dog,
birds overhead, a squirrel across the road in the woods, an airliner far
above, lamps on behind a few windows; in the woods the sun draws shafts
through the haze. None of it is in a route's file: it is placed from what
the file says of the land, the same at every ride. Only the cars come
where a rider can ride.

A route made from a loop around your home says where you live: keep it to
yourself, or start the track somewhere else, and share someone's route on
a server only with their consent.

### Devices

```sh
# What is around? Press a button on each controller, pedal to wake the trainer.
rustine-hub scan

# Connect to everything recognised and record what it sends until Ctrl-C.
rustine-hub dump
rustine-hub dump --only ride --seconds 60 --out captures/ride-buttons.jsonl
```

`dump` writes one JSON object per line (`captures/dump-<unix time>.jsonl` by
default): the devices and their advertisements, their GATT layout,
identity characteristics (model, firmware, battery), then every notification
with a timestamp and its raw bytes. The console shows the same stream with
what Rustine can already read (power, cadence, speed, heart rate, Zwift
message types and their protobuf fields).

The only thing `dump` ever writes to a device is `RideOn` to Zwift
controllers, which opens their session (`--no-handshake` skips it). Trainers
are only read and listened to.

```sh
# Drive the trainer by hand, as the game does, to try it on the bike.
rustine-hub trainer                 # Zwift's protocol where there is one
rustine-hub trainer --ftms --grade 3
rustine-hub trainer --power 150     # hold 150 W (ERG), once the legs turn
```

`trainer` writes to the trainer: that is what it is for. It goes through
the game's own feed: Zwift's protocol where the trainer has it (a road and
a virtual gear), FTMS otherwise or with `--ftms` (a road; a resistance
level on a machine that takes no road), FE-C where there is no FTMS. On the Ride,
the shifters shift and the pad's up and down make the grade a percent
steeper or gentler (Y: flat); on the keyboard, `+` or `-` shift, `g 4.5`
asks for a 4.5 % grade, `f` for flat, and `q` quits, which hands the
trainer back. `--power 150`, or `p 150` typed, asks the trainer to hold
150 W whatever the cadence (ERG: FTMS's Set Target Power, Zwift's power
target), once the legs turn at 50 rpm; the pad's up and down then add or
take 10 W, Y or `g`/`f` go back to a grade. Legs that slow under 45 rpm
for two seconds have the power let go, the road flat, until they turn at
65 rpm again, and a rise of more than 50 W comes in over three seconds. What is written and what
the trainer answers is shown, and recorded as `dump` records
(`captures/trainer-<unix time>.jsonl`).

## Roadmap

1. **Devices** *(done)*: Ride controllers decoded (buttons, paddles,
   battery) and trainer read (power, cadence, speed), tested against real
   captures, on Linux and Windows.
2. **Riding** *(done)*: speed from power on any grade; the trainer's
   resistance from the road, through FTMS simulation, and virtual
   shifting through Zwift's own trainer protocol, which handles gear
   changes in the trainer itself.
3. **Rides out** *(started)*: rides kept with the account, saved as FIT
   files marked as virtual rides, and sent to Strava *(done)*. Strava's
   OAuth needs a client secret that an open-source app cannot ship, so the
   token exchange goes through the Rustine server, with an application
   each server registers for itself. Garmin Connect offers no upload API
   to independent apps today: rides are imported there from the FIT file.
4. **Video routes**, the first rideable milestone: film a road with a camera
   that records GPS in the video (GoPro HERO8 Black for instance), turn the
   track into a route (elevation from a terrain model, not from the GPS;
   stops removed) and play the video back at the rider's pace. Faces and
   number plates must be blurred before a video route is shared publicly.
5. **3D worlds** *(started)*: the game (in Bevy up to 0.26, in Godot
   since 0.27) and its first world, an open-air velodrome; real roads from a GPX track, with the relief and
   the landscape of public data *(first version: France, see "Routes"
   below)*; next, seeded procedural roads and terrain, and the same for
   other countries (OpenStreetMap, open elevation models).
6. **Rides with friends** *(started)*: a public server with its website,
   a Windows installer, the game updating itself, and accounts asked for
   with a verified e-mail address and the administrator's approval
   *(done)*, from the game or the website, and a directory of servers
   to choose from, a rider you dress yourself, the riders of a server
   seeing each other on the track, rides agreed on beforehand, off
   together at their hour and kept together where their host says, and
   a companion app on the phone *(done)*; next, drafting.
7. **Training** *(started)*: structured sessions, scored at the end, the
   trainer holding the power asked (ERG), plans over several weeks,
   sessions imported from files, a ramp test, a road made for each
   session in the mountains of Listenbourg *(done)*; next, the regions of
   Listenbourg (mountain and glacier, the Grand Erg, a volcano, a city of
   the future), each with its route and its poster.

Later:

- **Route editor**, like a game's map editor: draw a route on a map (snapped
  to OpenStreetMap roads, elevation from terrain models), tune a procedural
  one (seed, parameters, hand edits), trim and align a video route.
- **Federation**: Rustine servers listed in a public directory and connected
  to each other. Riders of other instances show up on the same routes,
  every instance can ride the others' routes, and riders follow each other
  across instances. ActivityPub is a candidate for the social side (follows,
  ride summaries); live positions stay on Rustine's own protocol.

## Design

- **A route is a profile**: distance → elevation, grade, coordinates. How it
  is shown (video, procedural 3D, real topography) is a separate layer; the
  trainer, physics, multiplayer and FIT export never look at it.
- **The engine stays at the edge**: protocols, physics and world generation
  are plain crates shared by the client and the server.
- **Art direction**: low-poly and flat-shaded, a warm low sun with soft
  shadows and ambient occlusion, a haze in the distance, a high
  three-quarter camera with a shallow depth of field. All geometry is built
  in code with one colour per face and a single vertex-coloured material.
- **Ready for federation from the start**: routes have a versioned file
  format and a global ID derived from their content, so the same route is
  recognised on every instance; riders are `name@instance`; servers talk to
  each other over a protocol separate from the client one, with signed
  messages.

```
crates/
├─ proto/   wire formats: Zwift controllers, FTMS, FE-C, cycling power, heart rate (no I/O)
├─ hub/     Bluetooth LE through btleplug: the device feed + the rustine-hub CLI
├─ sim/     rider physics, shared by client and server (no I/O)
├─ net/     client/server messages, the directory's, and the rules both enforce (no I/O)
├─ i18n/    the languages and their catalogues of texts (no I/O)
├─ world/   routes: the file format and what reads it (no I/O)
├─ game/    what the game is made of, whatever engine draws it: world, life, ride, menus, services
├─ godot/   the game in Godot: the library Godot loads
└─ server/  rustine-server: axum, SQLite, Argon2
godot/      the game's Godot project
installer/  the Windows installer (NSIS)
deploy/     the server's Docker files
deploy/server/  Dockerfile and compose file for the server
```

## Protocol notes and credits

Talking to Zwift hardware relies on what the community has documented
publicly, notably [ajchellew/zwiftplay](https://github.com/ajchellew/zwiftplay),
[OpenBikeControl/bikecontrol](https://github.com/OpenBikeControl/bikecontrol)
and [pymmog/virtual-cog](https://github.com/pymmog/virtual-cog); for the
trainers, [Makinolo's write-up of Zwift's trainer protocol](https://www.makinolo.com/blog/2024/10/20/zwift-trainer-protocol/)
(made on a KICKR Core) and [WouterWisse/swift-gears](https://github.com/WouterWisse/swift-gears)
for Zwift's 24 gear ratios; all checked against our own captures. No code
was copied from them. FTMS, Cycling Power, Cycling Speed and Cadence
and Heart Rate follow the Bluetooth SIG specifications; FE-C over
Bluetooth follows the public descriptions of
[openant](https://github.com/Tigge/openant) and
[GoldenCheetah](https://github.com/GoldenCheetah/GoldenCheetah).

Rustine is an independent interoperability project, not affiliated with or
endorsed by Zwift, Inc., Wahoo Fitness, Strava, Garmin or GoPro. Product
names belong to their owners and are used only to say what Rustine works
with.

## License

Copyright © 2026 Sébastien Wenske.

Rustine is free software: you can redistribute it and/or modify it under the
terms of the GNU General Public License as published by the Free Software
Foundation, either version 3 of the License, or (at your option) any later
version. It is distributed in the hope that it will be useful, but WITHOUT
ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or
FITNESS FOR A PARTICULAR PURPOSE. See [LICENSE](LICENSE) for the full text.

The game is made with Godot, under the MIT licence;
[godot/GODOT-COPYRIGHT.txt](godot/GODOT-COPYRIGHT.txt) says what Godot is
made of, and the game carries it with the notices of its other parts.
