# `crates/godot`: the game in Godot

What `crates/godot` holds, part by part, and the rules each part
keeps. `CLAUDE.md` keeps the crate's boundaries and points here: read
the part you are about to change first (search this file), and keep it
true in the commit that changes the code, as `CLAUDE.md` itself.

`crates/godot`: the game, in Godot 4.7 (up to 0.26 it was a Bevy game,
`crates/client`, whose look it took): a library Godot loads
(godot-rust, `godot/rustine.gdextension`), whose `RustineGame` node
(`game.rs`) is the root of `godot/main.tscn`. It draws what
`rustine-game` says: the world and the course of a ride (`world.rs`,
`course.rs`), the light of the hour and the weather (`light.rs`, its
sky a shader, `shaders/sky.gdshader`, on the velodrome and behind the
menus as on a route; `sky.rs`, the rainbow and the shooting star added
to it), the night's lights (`night.rs`), the speed camera's blur
(`rush.rs`: a canvas layer, -1, over the world and under the menus and
the HUD, a rectangle whose shader, `shaders/rush.gdshader`, reads the
picture and streams it out from where the ride heads, untouched round
the rider, more towards the corners and the faster the ride, as
`rustine_game::camera::rush` says, eased over half a second; hidden in
every other camera, in the photo mode and while the world stands
still; the ride's camera kept out of what is built after it glides,
`camera::Keeper`, by `game.rs`), life and traffic, the
riders (`rider.rs`, leaning into the bends of a road as fast as they
ride them, `ride::lean_into`; `together.rs` for the others, their
names above them, smaller further and fading out, none beyond 60 m
(`rustine_game::presence::name_look`, which `company.rs` lifts the
rows of a bunch by), their country's flag before: `flags.rs`, one picture
of them all, `assets/flags.png`, written by `scripts/make-flags.sh`
from flag-icons, MIT, whose licence the notices carry, and after them
Listenbourg's, the game's own, `assets/listenbourg.svg`: never by
hand), the HUD (`hud.rs`, read from three metres away on a bike: the
elements the player chose, each where they put it, in its look and
size (`hud_layout.rs`), drawn at their own size and scaled with the
window, `Elements`; it is told again at every frame what it shows, and
tells Godot only what has changed, `hud_kit.rs`' `tint`, `paint`,
`dressed`, `redraw`, `move_dot`: Godot takes no notice of a text, a
place or a size said again, but a line's points or colour, a label's
colour and a panel's look it draws again each time, which on a long
route took a fifth of a frame on an integrated card: the power and the figures, `hud_figures.rs` (A, a
band at the top, the power large between the legs and the heart and
the speed and the slope, the rest in a row under; B, a column; C, a
dial in the zones' colours with an FTP mark; the legs', the heart's
and the speed's means under their values in A, beside their names in
B and C, `hud_kit::Mean`), and the time in each
zone (a bar of the zones' colours, or with a line a zone); who rides
here, `hud_riders.rs` (those ahead above the rider's own row, those
behind under, their gaps: a list, a ruler to scale whose names keep
apart, or a line of initials; ghosts paler, a sign they sent by their
name); the map, `hud_map.rs` (north up with the road ridden in coral,
water, cafés, a scale; or round and turning with the road, its
hairpins numbered) and the profile (the whole route in bars of its
grade's colour, which a click moves a route looked over along; the
next kilometres' grades; the next three kilometres); the power and the
heart of the last minutes, `hud_histogram.rs`; the reminder of the
icons' menu, the menu open in its look (a bar, two rows, a ring round
the rider), the camera taken said and a sign sent rising,
`hud_menu.rs`; the sign of the devices, waves and a badge,
`hud_devices.rs`; the power and the heart in the colour of their zone,
`ui::zone_colour`; in the middle, under what stands at the top and
over what stands at the bottom, the brakes, a warm-up's laps, who is
joined and for how long still, the place just entered and, without a
trainer, where the power comes from; looking a route over, only its
bar, `hud_inspect.rs`, at the top in the middle, or at the bottom where
something stands there, its buttons taking the mouse (paused somewhere
on Earth, a line more: where, a button that copies it, « Copié » until
the place changes, and the maps of the world), the map and the
profile; while the mouse's pointer shows, « Terminer » in the first
corner free, which asks whether the ride is to end, `hud_end.rs`), and
the menus (`menus/`, built in code from
`rustine_game::menus`, again whenever what they show changes, the
focus coming back to the control of the same key, `ui::FOCUS`, its
ring drawn whole: a column that scrolls, `ui::scrolled`, keeps room
for it all round, the scroll reaching as far out of its place; what is
typed is not counted, the field showing it, but what the forms make
of it is, `Menus::forms_say`: a button built greyed while its fields
were empty would stay so; a password's field and its eye,
`ui::password_field`, the eye drawn in lines; an achievement's badge,
`screens/achievements.rs`' `badge`, an embroidered patch drawn by
`shaders/badge.gdshader` in two rectangles either side of its glyph,
its colours made the window's where it mixes light as light, the
climber's mountain drawn, the fonts having none): an
account's pages under a bar of tabs (home, routes, rides, community,
locker:
`menus/tabs.rs` in `crates/game`, `screens/bar.rs`; a page wider than
the window takes its room from the margins, and never pushes the bar's
last buttons off the screen, `ui::Shell`), what comes before
an account on the Accueil (`menus/splash.rs`, `Context::on_splash`:
the choice of a server, who rides (`screens/account.rs`' `riders`: a
card a rider, the picture kept for it in its circle,
`avatar::remembered`, the name, where they ride, their code asked
under it, the field given the keyboard as the page is built
(`ui::AT_ONCE`), and "Oublier" asked again in its place; the code is
given on the rider's own page, `rider_profile.rs`; "Changer d'utilisateur" in the
account's bar comes back there, the world let go as nobody is in; the
bar has no room for "Se déconnecter" beside it, which is on the rider's
own page, `rider_profile.rs`, or in the bar where the server keeps no
profiles),
signing in, making an account, what a server asks then, and the
settings without an account; their last line has no way to the video
and trainer settings, even over the world;
in a window, and before the world: what a server asks of someone in
once it is made is the game's page over it; a column of cream with
the logo, the game's line and the screen's panel as it is, made on
paper, `ui::OnPaper`, which gives the ink pages' colours their
counterparts on cream, and a theme of its own; hills at its foot that
sway a little; and three bands cut aslant, `Polygon2D`s that clip what
they hold, where the pictures run past like a film, the middle one the
other way, their place from the clock, so that a page built again goes
on where it was, to the fraction of a pixel (a `Node2D`: a `Control`
goes by whole pixels); the edges of these shapes smoothed by the
window's multisampling in 2D, on the Accueil only (`smooth_accueil`:
Godot 4 smooths no polygon's edge by itself): the home page's pictures of the server the game goes
to, `rustine_game::home_shots`, and the game's own while it has fewer
than six, `assets/splash/`, captured by `scripts/make-splash.sh`;
decoded once, those that arrive two a frame and shown once all are,
let go with the world, `splash::forget`; the page it replaces stays
over it until its panel is laid out, and over the world, where the
Accueil would show around it, the Accueil waits hidden: `MenusView`'s
`settle`; a page never shown is let go for the next, the one before
staying), what stops it all in a
panel in the middle, over the world
blurred (`ui::backdrop`; not in the locker, where the rider turns),
the devices in a corner changed in place (`menus/devices.rs`), and so
is what changes as it goes, a bar and its words (`screens::Live`: an
update, a route getting ready, the server's routes on their way),
never a reason to build a page again; a panel is shown once it wants
the same height twice (its words laid out at their width), the page
it replaces staying until then. A
`FlatMesh` becomes Godot's mesh with each triangle's corners turned the
other way (Godot's front faces) and its colours in sRGB, which Godot
keeps in 8 bits and its materials read back as linear (`mesh.rs`,
`convert::corner`, a table: kept linear, the dark colours had a few
steps only, bands at night and in the woods):
one material for what is lit (`mesh::Materials`' `lit`), the same as a
shader for the squares of a route's world (`land`,
`shaders/land.gdshader`: that material to the pixel while the ground is
dry and `Video::materials` unticked, its answer to the rain, and what
things are made of, `made_of`: stones, bricks, boards, tiles, slates,
drawn by the shader from where a point is, no picture; a wall or a roof
says which in its colour's fourth number, `geometry::Matter`, in steps
too small to shine, told only where all three corners say the same; a
road of stones or earth by its shine, its stones thinning out into the
grass, `thinning`; a pattern fades before it would shimmer, `shows`, and has no relief: a
normal bent from a pixel to the next tore the shadows that fall on it; it leaves the corners where they are,
so Godot draws the squares' shadows and depth as every plain
surface's), another for what sways in the wind (`swaying`,
`shaders/swaying.gdshader`, which moves the corners: only the trees
and the small undergrowth are drawn with it), others for what is
painted (an aircraft, the rain)
and what glows; the riders (the rider's, those riding together, the
pacers) are drawn with the plain one: nothing shows them through what
hides them (their silhouette in a light coral through trees and houses,
Godot's stencil in X-ray, from 0.78 to 0.96, looked like a fault). The
velodrome's big screens (`big_screen.rs`,
`rustine_game::big_screen`'s, three showing one picture) are quads
whose shader,
`shaders/led.gdshader`, draws each pixel of its picture as a round
light lit from within, as bright as stained glass (`BRIGHT` by the
painted colours' dimming), melting the lights into their mean where
they are smaller than a pixel or two, so that they do not shimmer far
off; the picture is made again only when the page changes (an
`ImageTexture` with its mipmaps, the flags brought down to eight by six
pixels, `flags::flag_image`). Its live page is a viewport of the same
world as small as the lights, its camera put where the page says,
drawn every other frame while that page shows and never otherwise; the
lights are on a layer of their own (20) that camera leaves out, or it
would film itself. Nothing of it is worked out while a route is
ridden. Their banners and the lap counters' (`lap_board::Lightbox`)
are a box in Rustine's orange that glows from within as it gets dark
(its emission by the night, `BANNER_GLOW`, and the painted colours'
dimming) and the name over it in real letters (a `TextMesh`: a
`Label3D`'s colour stops at white and its outline greys it), shaded by
day and glowing brighter than the box by night, the neon itself
(`WORDS_GLOW`). The names on the velodrome's banners are `Label3D`s in the
world's light, bold (an outline of their own colour), `world.rs`'
`banner_name`. Where the weather hides the land sooner than a fine day's
haze (fog, rain, snow: `weather::Conditions::hiding_beyond`), the
squares of the world further than the haze's end are not drawn
(`world.rs`' `seen_within`, Godot's visibility ranges). What has no
words of its own on the menus (a rider's button, a line or a row
made of others, a colour of the locker, the HUD page's − and +, a
rider's picture, a red dot, the tab open) is named for a screen
reader (Godot's AccessKit, `set_accessibility_name`). Nothing of Godot leaves the main thread. A route loads
behind a loading screen (`Screen::Loading`): `rustine_game::prepare`
makes it ready on its thread, then `course::Placing` puts it into Godot
a little every frame (more where frames are slow), and the clock of
`--screenshot` stands still meanwhile. A key a test
presses is read from its event, not from how the key is held: under
software rendering a press can be shorter than a frame. The keys and
the Ride's moves go through Godot's own actions (`ui_up`, `ui_accept`,
`ui_cancel`…, which a move is fed as): the first move on a page gives
the focus to its first choice (`ui::FIRST`, else `ui::PRIMARY`), and
Space is taken out of `ui_accept` (it is the brake); the hidden
`--moves down,a,…` plays moves as if from a Ride. A phone's remote
(`rustine_game::remote`, `game.rs`' `remote_frame`) asks what the pad
asks, and is done the same way: its camera and its sign as the icons'
menu's, its gear added to the keys', its end of the ride as the
confirmed one; its picture of the ride is rendered apart as the photo
mode's (`rendered_apart`, `take_ride_photo`) and goes on outside that
mode. The crate
denies `unsafe` rather than forbids it: only `lib.rs`'s `entry`, which
says the library is an extension, and `gpus.rs`, which asks Vulkan
(ash) for the graphics cards, and Windows (DXGI, the `windows` crate)
where Godot draws with Direct3D 12, may use it (the owner's choice of
2026-11-21). The extension starts at Godot's Core level, before its
window: there `start.rs` starts the game again on the card the
settings name (Godot takes one only from `--gpu-index`, its place in
the list of what it draws with, `rustine_game::gpu::Driver`: Vulkan's
list, or under Direct3D 12 Windows' own, the most powerful card
first; what the game draws with on Windows is said once, in
`godot/project.godot`, which `start.rs` reads too, and Godot's
`--rendering-driver` says otherwise for a run) and waits for it; the
game that goes on opens Godot's window. Before that, the game takes its
turn as the one game of the computer (`rustine_game::instance`): one
started while another runs asks that one to the front and ends there,
before its log and before it tries a card; the game started on a card
runs under its starter's lock. A demo, a capture and a preview run
beside the player's game. The game looks twice a second at what is
asked of it (`heard`): to the front (`bring_to_front`, back from the
notification area too), or to quit (the installer; a card on trial is
not blamed for it: the trial ends, and the card is tried again at the
next start). The Accueil is a window (the
one the settings choose for the game, else the size of a first start),
and the game takes the whole screen where the settings say so once
its world is made, back to the window when the world goes
(`window_follows_world`; F11 is the game's, not the Accueil's); a demo,
which has no Accueil, opens on the whole screen at once (Godot reads
its window's mode after the Core level: no window that fills the
screen a second later), but for `--size` and a capture. The Accueil
draws no world: no frames counted there (`fps.rs`), and no devices'
corner. From the Accueil on, but in a capture, the game has its icon
in the notification area (`tray.rs`): Godot's status indicator on
Windows; on Linux, where Godot 4.7 has none, the desktop's
(`tray/sni.rs`: a StatusNotifierItem on D-Bus, ksni's, on a thread of
its own, what it is asked passed as plain data), which Cinnamon, KDE,
Xfce, MATE and GNOME with its AppIndicator extension show; where no
desktop shows one, there is none (`Here::tray` false: the settings say
the cross ends the game). A left click brings the game to the front
(`bring_to_front`: back from the taskbar as it went, then, a few
frames later once the window manager has it out, `window_settles`, in
the mode the page up wants: Godot changes a window's mode from the one
it knows, and asked of a window still minimized, it kept the whole
screen), a right click
opens a menu (open, switch user, quit; on Windows the system's, placed
for its foot to be at the pointer, as Godot opens it downwards; the
indicator has no menu of its own, which Godot would open at any click,
under the flyout of the hidden icons). « Changer d'utilisateur » steps
aside (`StepAside`), but in a ride or on its way to one, and brings
the game to the front, on the Accueil's window. What the icon asks is noted, and done in the game's
frame (`Tray::take`). With the icon, the window's cross is heard
rather than obeyed (`close_requested`, Godot's quitting by itself
turned off): the game goes to the notification area where the settings
say so (`config::Tray::on_close`, ticked at first, Settings › General),
else it ends (as a demo always does). The game's own « Quitter »
does as the cross (`leave`, the owner's wish of 2026-12-04): with an
icon, only its menu ends the game. In a ride the cross asks first
whether it is to end, as Escape does, and the game goes once it is
over (`away_after_ride`; going on with the ride forgets it); on its
way to a ride, it gives it up. The way there is
`rustine_game::tray::Going`, a step a frame (`cross`, `go_away_on`): a
word that it goes over everything (« Rustine se range… », `say_going`),
drawn; then its devices let go (`Devices::stop`, which forgets who was
connected: the trainer handed back as when the game ends, a few
seconds the frame waits for, under that word) and its world with them
(`free_world`, the window left as it is meanwhile); two frames later,
the window minimized and taking no focus, which takes it out of the
taskbar, as Godot will not hide its main window, nothing drawn, four
frames a second (`hide`). Away, no world is made (`arrive`). At the
icon it comes back (`bring_to_front`: the devices looked for again,
the window as it is to be, the page it was on arrived on again, its
world made if it wants one). `--tray`, the start with the computer
(`rustine_game::autostart`, which the settings keep true at each start
of the player's game, an exported one: Godot's own executable running
the project is not what the computer is to start), opens its window
minimized at the Core level and goes straight there (on Linux the icon
waits for a desktop's panel that comes after the game,
`assume_sni_available`); such a start, while a game runs, ends without
asking that one to the front. Where no icon is there, the settings'
General page offers no start with the computer (but to untick it).
Away, the game tells what happens (`tell_while_away`, what
`rustine_game::away` words, on the computer's clock: Godot's runs at
half speed at four frames a second, a frame given no more time than its
physics' steps) through the system's notifications
(`notify.rs`, made with the icon, but in a demo or a preview): on
Windows a toast each (WinRT through the `windows` crate, safe calls,
under the name the game says in the registry first), on Linux the
desktop's (`notify/desktop.rs`: freedesktop's Desktop Notifications
over D-Bus, zbus as ksni's, on a thread with a runtime of its own, each
with its `default` action), the game's picture written beside its data
for both (`icon.png`). A click on one is heard while the game runs
(`Activated`, `ActionInvoked`): the game to the front, on the page it
is about (`open_on`: Community, or the home page for who rides). Debug builds take `--away N`: away N
seconds after the start, back N seconds later, where no icon is there
to click.

What the game draws of its world is one thing, `scenery::Scenery`: the
velodrome and who lives around it, its scoreboard and big screen, the
materials and the models, the light, the night's lights, the rain and
the snow, the bolts, the rider, the others, the camera, the sound, the
HUD and the speed camera's blur, all under one node (`Scenery`) of
`RustineGame`'s. `build_scenery` makes it and starts the world's
clock again, once a page wants it (`arrive`: the Accueil has none, and
says hello a few frames before, `greeted`, as the frame that makes it
stands still); `free_world` lets it go (a loading stops, a ride on its
way ends first and is kept, the photo mode closes; then the node with
all under it, and the textures threads keep: the same `forget()`s as
`exit_tree`, `kept_by_threads_is_let_go_at_exit` holds both), back on
the Accueil without anyone in (what a server asks of someone in, their
vault or a second factor, leaves it, and is then drawn as the game's
pages are, over it: `Context::on_splash`), while the menus, the devices
and what is asked of the server go on. Its
`free` names every part, so that a part added is thought of there:
whatever does not hang from its node would stay. A ride's own things
(its route's world, `course.rs`; its pacers; the names painted on its
road; a season made again for a photo, `Reseason::free`) are the
ride's, and go with it before. Everything that draws goes through
`self.scenery` and does nothing without it. The menus' canvas layer is
2, over the HUD's (1), which is made again with the world, after them.
Debug builds take `--rebuild-world N`: the world let go and made again
N times, three seconds apart, the log saying the nodes, objects and
video memory held each time; nothing is to add up (on the track:
487 nodes and 229 MB with it, 157 and 177 MB without, every time).

`godot/` is the Godot
project in text files (`project.godot`, scenes, `export_presets.cfg`,
the icons): the game runs with `godot --path godot -- <the game's
options>` once `cargo build -p rustine-godot` has built the library
(in a fresh checkout, `godot --headless --path godot --import` first),
and the options Godot does not know reach the game as well (the
installer's light-mode shortcut says `rustine.exe --low`).

Android (tablets, since 2026-12-14; on the download page from the
release whose pipeline has the key, `docs/release.md`): the same
library, built by cargo-ndk for `aarch64-linux-android` (tablets) and
`x86_64-linux-android` (the emulator; `ANDROID_ABIS` says which, a
release's tablets alone), from Android 7 (API 24, as Godot);
`godot/rustine.gdextension` names both, and the preset
"Android" of `export_presets.cfg` makes the APK, `net.sw_servers.rustine`
(an identifier that never changes: another would be another
application), its version code `X YYY ZZZ` of the version
(`scripts/set-version.sh` writes both). `scripts/game.sh android`
builds it, with Google's SDK and NDK and a Java, signed with the key
`GODOT_ANDROID_KEYSTORE_RELEASE_*` names, else, for a trial, Android's
debug key, or unsigned for `scripts/sign-apk.sh` to sign (a release:
`make android-apk`, the notices in it), through Godot's Gradle build (its template installed again
in `godot/android/` each time), which takes the game's Java from
`godot/addons/rustine-android.aar`: `crates/godot/android/`'s
`RustineAndroid`, a Godot plugin, and btleplug's Java, of the version
Cargo builds, compiled by the script against Android's and Godot's
classes, with a manifest the game's merges (the Bluetooth permissions:
nearby devices from Android 12, scanning never for the location, the
location up to Android 11; installing its updates; the plugin's name).
The Java libraries Godot's template takes are those
`crates/godot/android/JAVA-LIBRARIES.txt` lists for the notices, or the
build fails. The plugin loads the
library before Godot does, so that Java hands it its machine
(`lib.rs`'s `JNI_OnLoad`, beside `entry`), with which `android.rs`
starts btleplug and says it is ready (`rustine_hub::ble::ready`), and
asks for the permissions at the first start: until they are given, a
scan fails and the feed tries again a second later. Once the game is
there (`android::ready`), it asks the plugin through Godot
(`Engine.get_singleton("RustineAndroid")`, its `@UsedByGodot`
methods): the tablet's name (`deviceName`: its owner's name for it,
else its maker's and its model's), which names it among the account's
trusted devices (`rustine_game::menus::mfa::tablet_named`), and, once a
second while the devices are looked for, what the Bluetooth lacks
(`bluetooth`: none, not allowed, turned off), which the equipment box
says in place of the status, with the button that asks for it
(`fixBluetooth`: the permissions again, the game's page of the
system's settings once Android asks no more, the system's question to
turn it on); the system's gesture back, which would end the game, is
Escape (`set_quit_on_go_back(false)`, the window's
`go_back_requested`). The game is played by touch there
(`rustine_game::TOUCH`: Godot makes a tap a click): no "Général" page
of the settings, nor window, size or screen; no folder to open (the
routes', the log's); a text that says a key, a click or "this
computer" has its own there, its key with `_touch` after, which
`t`, `tr!` and `trn!` take by themselves (`rustine_game::i18n`, with
the same values: tested); without a trainer, "−" and "+" either side
of the line at the bottom set the power, 25 W a tap (`hud_power.rs`,
`Hud::by_hand`). A file the system's window chooses is a document's
address there (`content://…`), which only the system opens: the plugin
copies one to open among the game's own files (`copyChosen`), and
writes one to save (`writeChosen`: the recovery key); a ride's .fit
goes to the tablet's downloads (`toDownloads`, through Android's
`MediaStore`), which the ride's page says. An update, downloaded and
checked by `rustine_game::update` as an installer is, goes to Android
(`installUpdate`, its `PackageInstaller`; `Updater::to_hand_over`),
which asks the player and installs it only over a game signed with the
same key; what it says of it, the plugin hears and the game asks once a
second (`installStatus`: the player said no, another key, another
failure); the first time, Android's page where the player allows
Rustine to install apps (`update.sources`). Godot's export for Android asks for the ETC2/ASTC textures
(`project.godot`). There `start.rs` gives `rustine_game::folders` the
folders Android gives the game (Godot's user and cache folders: there
is no `HOME` there) and leaves the card, the driver and the one game
at a time to Android; the window is the whole screen, always
(`video::window`: a window brings the system's bars back); the log
goes to logcat (`log.rs`, tag `rustine`: tracing-logcat, which writes
to the system's log service itself); the Bluetooth says there is no
adapter where btleplug did not start (`rustine_hub::ble::ready`). Godot draws there with its Mobile renderer
(Vulkan), or Compatibility (OpenGL ES) when asked: the emulator shows
none of Vulkan's pictures ("Couldn't present to Vulkan queue"), the
game is looked at there with `--rendering-method gl_compatibility
--rendering-driver opengl3`, on the host's graphics card. A release
APK ignores the options of the intent that starts it (Godot's
`command_line_params`), but reads `assets/_cl_`, Godot's own command
line, at every start: options for a trial are written there.
