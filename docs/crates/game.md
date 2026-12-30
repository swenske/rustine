# `crates/game`: what the game is made of

What `crates/game` holds, part by part, and the rules each part
keeps. `CLAUDE.md` keeps the crate's boundaries and points here: read
the part you are about to change first (search this file), and keep it
true in the commit that changes the code, as `CLAUDE.md` itself.

`crates/game`: what the game is made of, whatever engine draws it
(glam, no engine): the world a route or the track is built into
(`geometry::FlatMesh`, one colour per face, and the builders: no art
assets), what lives in it and the traffic, the hour and the weather,
the ride (`RideSession::step`; on the track, the slope under the wheels
is what they climbed on its boards since the last step, up its banking
or as a bend raises the line ridden, `ride::track_grade`, which the
trainer follows as a road's), the rider (`rider.rs`: its meshes and
how its parts move, from its own `Rig`; there can be several; now and
then, every 100 kJ or so of work and when the riding is easy, it
bends down to the bottle in its cage on the down tube and drinks, the
head turned to the right and the elbow raised, the bottle's bottom high
over the helmet so that it is seen from behind (`--drink`: as soon as
the ride lets it); out of the saddle, its bike rocking under it 7°
either way while the rider does not (the hips over the leg that pushes
and sinking as each pedal goes down, the shoulders and the head still
over the bars, the arms bending in turn; it swung like a metronome
before, the owner's word of 2026-12-04), once
it has pushed hard for a second, 1.2 times its FTP (3 W/kg where none
is known) at a low cadence and under 30 km/h, up a climb or setting
off, or 1.9 times it in a sprint, and back on it two seconds after
easing off, the one pose going into the other (`RideSession::dance_on`,
`rider::posed_riding`); its bike's lamps lit at night, and so are the
others', riding together, pacers and ghosts, the country's cyclists,
`RideSession::drink_on` and
`posed`'s `drink`, the bottle in the colour the locker gives it; its
bike's drive on the right, a chainring with its teeth and the chain to
the single cog of a Zwift Cog, black tyres, hoods, brakes at the rims
or discs at the hubs; gloves that leave the fingers bare, shoes and
socks, a helmet with its vents and straps, glasses, three pockets on
the jersey's back and its pattern in a second colour: what the
locker chooses, `rustine_net::appearance`'s `Pattern` and `Brakes`, on
three pages, `menus/locker.rs`' `Group`; the polka dots only once
earned, as the fastest up a climb, `achievements::Key::Climber`; the
others in the world wear
a kit drawn from their number, `life::rider_colors`), the
devices, what is asked of the trainer (`trainer::wish`, where the
hardware rule below is kept), riding together, the menus' model
(`menus/`: which screen is up, what it holds, what it asks the
server), the game's services (server, updates, rides kept, shared
routes, settings, log), its texts (`locales/`) and its command line.
Its threads pass plain data; the game shell (`crates/godot`) calls its
steps every frame and draws what they say. `prepare.rs` makes a route
ready for a ride on a thread of its own (read, world, life, traffic),
saying each thing as it starts making it (`Step`: the houses, the
roads, the trees, the squirrels and the birds…, each its share of the
bar as long as it takes on a large town; `World::build_saying`,
`life::movers_saying`), so that a long wait is seen to go on; nothing
of it goes through all the ways for each one (`route::Ends`), which
on a large town took minutes; a panic on the way is a failure it
says, never a loading screen that waits for ever.

`instance.rs` keeps the game to one at a time on a computer: the first
holds a lock beside the logs (`File::try_lock`, which the system lets go
however the game ends); a second start asks it to the front
(`instance.ask`, written whole then renamed, taken by renaming it) and
ends; the installer asks it to quit the same way. An ask written while
no game held the lock is let go by the next game. The game started on a
graphics card runs under its starter's lock (`RUSTINE_INSTANCE`, a word
only the two know), and one that takes another's place (the updated
game, the game again on another card) waits for it to end
(`RUSTINE_TAKES_OVER`, 20 s at most), and goes on as the account kept
without asking who rides where that one's player had gone on as it
(`instance::same_rider`). Every program the game starts
goes through `instance::program`, which passes neither on (a test reads
the sources for another way to start one).

`tray.rs` is the game's way to the notification area, a step a frame
(`Going`: a word that it goes, drawn; its devices let go, the trainer
handed back, and its world; two frames later its window out of sight):
the devices always go before the window, and a game called back on its
way says whether they are to be looked for again (tested). The window's
cross takes it there where the settings say so (`config::Tray::on_close`,
ticked at first, on the settings' General page, which says instead that
the cross ends the game where no icon is there, `Here::tray`).
`autostart.rs` is the start with the computer, in the notification area
(`--tray`), unticked at first (`Tray::at_login`): on Windows the
`Rustine` value of the user's `Run` key (`reg.exe`, without a window;
the uninstaller takes it away), on Linux a desktop entry in the user's
`autostart` folder (the path quoted as its `Exec` key reads it,
tested); the tick writes or removes it on a thread, and each start of
the player's game makes it true again: ticked, written again whatever
was there (moved, or another copy of the game started, it names this
one: what `reg.exe` says of the value is in the console's code page,
which a path need not survive, so it is not read back; the Linux entry
is left alone where it says so already), unticked, taken away. A start with `--tray` while a game runs ends
without asking that one to the front (`instance::start`), and goes on
as who rode last, to be told what happens there, but for one who asks
for their code (`menus::Who::SameUnlessCoded`). `registry.rs` is
Windows' `reg.exe` for both: the start with the computer, and the name
and picture the game's notifications go under (`APP_ID`), which
Windows asks of a program before it shows any.

`away.rs` is what the game tells while it waits in the notification
area (`config::Tray::notify`, ticked at first; once, the first time
its window closes, that it stays there, `Tray::told`): what the player
is told of on the Community tab and has not seen, one of those followed
who starts riding (who rode at the first look rode already; told again
an hour later at least), a newer version (`Updater::check_again`, every
six hours away), and to an administrator a new account to approve or a
new report (`/admin/waiting`). `Watch` holds each answer against what
was told, or shown when the game went (`going`), and words what is new,
counted past three of a kind, with where a click takes the game
(`Opens`), never off a page that waits for an answer, as the vault's
recovery key shown once (`may_leave`; tested). The asks are `menus/away.rs`'s (who rides every
minute, what the player is told of every two, what waits every five),
as answers counted (`Came`); away, the Community tab that was up marks
nothing seen, so the mails go as they would.

`reports.rs` keeps the problems the game met (a panic, from the log's
hook, but what BlueZ's client panics about as the game closes and its
runtime stops, `logfile::let_go`: logged and no more; a route file
that would not be read) as files of the data
directory, the same one counted once, until the player says whether
the administrators are to hear of them: `menus/feedback.rs` offers
each on an account's pages (on a server that says `feedback`), what
would go shown on demand, the log without the player's folder; it is
also the comment written from the bar ("Envoyer un commentaire", left
of "Changer d'utilisateur"). Nothing is sent without the player's word.

`compat.rs` is what the game finds a device can do, the first time a
model of it, in a firmware, is connected (`Config::devices_told`): a
trainer's power (measured, estimated, none), cadence and road
(followed, refused, not asked), its gears and ERG, settled once the
legs turned (all seen, or 90 s of them); the Zwift Ride's firmware
(1.2.0 at most, never to be updated; a firmware kept to Zwift,
`Event::Locked`; another controller's buttons not read); a heart rate
monitor's heart rate; a device of sport the game does not know
(`rustine_proto::sporty`: a service or a name only sport gives, never a
phone's; never connected to). Told once on an account's pages, never
in a ride (`menus/feedback.rs`' `Form::Device`): 100 % compatible, or
what does not work and a report to send where the server takes them
(`reports::device`: what the feed read of it without any risk,
`Event::Layout`, its first values, `Event::Sample`, what it refused,
`Event::Refused`, never its serial number, and the end of the log; seen
before it goes). `--preview device` and `device-whole` show it. The
panels before an account (the server, logging in) end on "Quitter", as
the bar of an account's pages does.

`telemetry.rs` makes what the game may tell (`menus/privacy.rs`: the
settings' Privacy page, the boxes of the form to ask for an account):
the devices connected this run with what their Device Information says
(the feed reads it once connected, never the serial number), the time
played and the settings, the computer (the shell says what it is); told
when a session starts and at the end of each ride, only what the
player ticked.

`menus/profile.rs` is the rider's profile (`Screen::Profile`, from
their name on the bar, a red dot until their names are said): their
picture (chosen in the system's own window, a square from its middle
made a PNG by `crates/godot`, so that nothing else of the photo leaves
the computer), names, the name others see, where they ride, their
Strava page, the language, the country and the weight (kept here and,
sealed, in the vault, which wins: `vault.rs`, `menus/sealed.rs`; the
Vestiaire keeps the colours); and another rider's card, over the page,
from their name in the Community and the best times. The pictures of
the riders a page shows are asked for once a session each, drawn round
(else their initial on a colour of their own, `screens/avatar.rs`).

`menus/achievements.rs` is what the rider achieves
(`Screen::Achievements`, from the profile, on a server that says
`achievements`; `crates/godot`'s `screens/achievements.rs`): a badge
each, an embroidered patch (`shaders/badge.gdshader`, the website's
`.badge` its copy) whose cloth is the colour of its family and rim the
metal of its tier once reached, a shine sweeping over it, sparkles in
platinum, the legendary's rainbow turning, and the three stars of one
done again under it (its tier, or its stars, said under its name,
`standing`), grey with how far along before; who sees them; three to
put on the card, which shows them to the other members. Asked for once
a session and again when a ride reached the server; what was reached
since the player last looked carries a red dot
(`Config::achievements_seen`), on the way to the page and, while it is
up, on each badge reached or gone up a tier since, whose names it says
at its top (`Page::new_ones`). `--preview achievements` shows it.

`menus/fitness.rs` is the rider's fitness (`Screen::Fitness`, from the
profile, on a server that says `fitness`): their FTP and highest heart
rate, typed or taken from what their rides of 90 days say (or, for the
heart, their age: `208 − 0.7 × age`, Tanaka), each kept with where it
came from; the zones they make (`zones.rs`: Coggan's seven of power,
five of the heart from half its highest up); how the FTP went; the
year they were born and their sex (with the profile, for them alone);
the VO2max their best five minutes of 90 days say for the weight kept
here (`10.8 × W/kg + 7`, the ACSM's equation), beside the middle of
riders of their age and sex (FRIEND's medians at 20–29 and 70–79, in a
straight line between: about; its full tables are not open), and where
it ranks among people of their age and sex tested on a bike (the
LowLands Fitness Registry's means and spreads by age group, CC BY 4.0,
taken as a bell curve: about). When a ride reached the server, what
it says has changed (`rustine_net::fitness::Offer`) is offered over the
page, once a session: taken, declined (the server remembers) or left
for later. What the account says of the FTP and the heart is kept on
the computer too (`Config::zones`): the HUD colours the power (its
last seconds', `RideSession::power_smooth_w`) and the heart by their
zone, offline as well.

`ftp_test.rs` is the FTP test (Allen and Coggan's: twenty minutes of
warm-up with three spun fast, five all out, ten easy, twenty as hard as
can be held, ten to cool down; or the twenty after ten easy): its
phases go by the ride's clock, the HUD says what each asks (`Hud::test`)
and the twenty minutes' power, and their 95 % is offered as the FTP once
the ride is kept (`menus/fitness.rs`, before anything the ride offers);
once cooled down (`FtpTest::is_over`), its ride ends five seconds later,
as a session's does.
It is ridden from the fitness page on the Col du Lurenberg, which
`listenbourg.rs` writes once into the data directory (`generated/`) and
lists with the routes of Listenbourg; nothing more is written to the
trainer than on any road. `--demo --route col-du-lurenberg-1
--fitness-test --fitness-test-at S` shows it.

`session.rs` is a session of the catalogue ridden, from the Training
tab (`menus/training.rs`, `Screen::Training`: the sessions by family,
the one picked with its steps in the colours of their zones, what it
is and the study it comes from, `workouts.rs`, in the three
languages; the FTP it is ridden at, the rider's at first, 200 W when
none is known, a link to "Ta forme" then, back from which returns to
the tab, `fitness::Page::from`; where, the velodrome or a route): its seconds counted
as the journal counts its own (`ride::Seconds`, the same rounding),
so that a server finds what the game found; the HUD's strip over what
stands at the bottom of the screen (`Hud::session`, crates/godot's
`hud_session.rs`: the steps, where the rider is, what is asked
now, green while the power of the last seconds holds it, the cadence
when one is asked, what is left and what comes next, the last three
seconds before a change large in the middle), three beeps before a
step changes and a higher one as the next starts (`sound.rs`'s
`Heard::cue`, how loud on the Sound page), N or right on the Ride's pad
(the icons' menu closed), twice within three seconds, on to the next
step (`Session::ask_skip`: the first press is said on the strip, one
by mistake left steps out); once over, its ride ends five seconds later
(`SESSION_ENDS_AFTER_S` in crates/godot's `game.rs`, the strip saying so;
not in a demo that went straight to it) on its summary (`Screen::SessionDone`:
its score and stars, what was held, the power against what was asked,
a line for each part, the time in each zone, how much of it the
trainer held the power; under it, where the ride was kept, what it
came to as any ride's, `menus/recap.rs`). No warm-up laps before it (it has its own),
no company; the trainer follows the road's grade as on any road, or,
ticked under where to ride it (at first where the trainer says it
holds a power, `Devices::holds_power`), holds the power each step asks
(ERG, `Session::hold` through `rustine_hub::erg::Guard`, the next
step at once, taken up from the road over three seconds; a free step,
one all out and the end on the road, and so while the legs slow down),
the Ride's shifters setting it a percent harder or easier a press
(`Session::bias`, 20 at most) while it holds it, as the strip says; the journal says
where it took the power and let it go (`erg,1`, `erg,0`,
`WorkoutRun::erg`), and none of the road's grade is followed then
(`trainer::followed_pct`: no lap on a board). The ramp test ends its
steps once the legs give up (`Session`'s `Ramp`: the power of ten
seconds under 85 % of the step's; its steps left as the rider leaves
one, `take_skips`, between the same seconds) and offers the FTP of its
best minute as the FTP test does (`ftp_test::Outcome::ramp`). The
player's own sessions (`workouts.rs`' `Own`: `.zwo` files taken with
the system's own window, copied into the data directory's
`workouts/`, read again each time the tab opens) are listed under the
catalogue's, ridden as theirs (`Session::own`, no key: the server
judges them as the rider's own). A session is ridden on the velodrome,
a route, or its own road (`session_road.rs`: made for the session, the
FTP and the rider's weight, kept in the data directory's
`generated/sessions/`, the last four; in the land the player picks,
the mountains, the Grand Erg, the Monts Brûlés or over Lumenstadt,
`corridor::Landscape`; its ride says no route length nor climbs, so
no board; `--session-road` with `--demo --session`, `--session-land`).
The plans are on the
same tab (`Training::plan`: the one looked at, its weeks with what was
done ticked, the days and the reminder; the one followed as the
account says, kept in `Config::training` for offline, and what comes
next, `next_words`, a way to its session or to the FTP test; on the
home page too, `home_line`, the session of the day), asked
for at sign-in, when the tab opens and when a ride reached the server.

`--demo --session
seiler_4x8 --session-at S` shows it (on the track, or `--route F`),
`--preview training`, `--preview training-plan` and `--preview
session-done` its pages.

`hud_layout.rs` is the HUD as the player makes it on the settings'
HUD page (`config::hud`; `menus/settings.rs`' `HudChange`, crates/
godot's `screens/hud_settings.rs`): eight elements (the power and the
figures chosen, the time in each zone of power, who rides here, the
map, the profile, the last minutes' power and heart, the reminder of
the icons' menu, the sign of the devices), each shown or not, in one of the three first
drafts' looks (A, a band at the top, the game's own; B, the cockpit;
C, the dial) and a size, anywhere on the screen, in its own units
(1080 high and 1920 wide at least, `hud_layout::screen_of`: wider at
21:9, higher at 16:10, 1920 × 1200, where the ready-made layouts keep
apart as at 16:9, tested): the
layout keeps the screen it was laid out on (`Layout::screen`, 1920 ×
1080 where a file does not say); moved, an element sticks to the screen's edges and middle
and to the others' (`Layout::snap`: dragged on a picture of the screen
in the window's shape, the layout laid on it as a ride shows it, which
a ride made up fills, `hud_sample.rs`, or pushed by the Ride's pad
from one to the next, `Layout::pushed`), and what changes its size
keeps it to its side; none is ever put on another: dragged or pushed
onto one, it goes beside it, the nearest place that is free
(`Layout::clear_of`); grown, it pushes those it would cover to theirs;
shown again where another came to stand, it finds its place; where the
screen has no room, nothing changes and the page says so
(`Layout::change`'s answer, `HudPage::no_room`; a layout of an older
game that overlaps is left to the player, and gets the devices' sign
where it has room, `Layout::settled`); on another shape of screen, what stood by a
side or the middle keeps to it, and the histogram across the whole
width takes the new one's (`Layout::laid_on`: a ride shows it so, and
the page changes it so; laid on a screen and back, it is the same).
Four layouts ready made
(`Preset`), A the first a game has; a file of an older game has A's,
one of a newer game what this one knows of it. What the HUD shows
besides `Hud` is `hud::More`: the figures chosen, the time in each
zone, the riders around (`hud::ladder`, `hud::ruler`; the rider's own
row bears their name and flag as the others see them, `hud::Me`, "Toi"
without an account), the last
minutes and the road ahead (`hud_road.rs`: the grades, the next
kilometres, the hairpins, the climb's top, water and cafés, worked out
once for a route), from what a ride adds up as it goes (`tally.rs`:
the metres climbed, the seconds in each zone, the mean power, heart
(over the seconds a strap said one), cadence (over those the legs
turned) and speed (over the whole time, as the power's), the power and
the heart second by second over five minutes); the cadence, the heart
and the speed say their means beside them (`hud::Figure::mean`), as
the power does. The icons'
menu (`icon_menu.rs`): ▲ on the Ride's pad, or Tab, opens it in a
ride, its look the reminder's; the cameras (`camera.rs`: behind as
ever, close, speed (low and three metres behind, its picture wider
and its edges streaming past the faster the ride goes, from 15 to
60 km/h, `rush` and `fov_deg`: 58° high standing still to 74°, the
others 45°; crates/godot's `rush.rs` blurs the edges), beside (on the
track, on the infield's side), in front, a drone, turning round;
`aim` says where the one taken stands and looks; over the road itself
on a route, above the ground everywhere (on the track, above its
boards, and out of it above their slope carried on over the wall's
height, `velodrome::camera_floor`: it looks over the wall) but in a
tunnel, where the ground is the hill over the bore: there close, speed
and in front keep the road's height, and the others give way to the
camera behind from 40 m before the tunnel to 40 m after it, tested;
the one taken kept, `Layout::camera`). A ride's camera never goes into
what is built nor under the ground (`Keeper`): what stands within
20 m of the road is kept as it is drawn, its triangles in squares of
4 m (`solids.rs`; houses, walls, fences, bridges, tunnels, railways,
landmarks, towers, cemeteries, campsites, waterworks, roundabouts,
boulders and trunks, the lap board; at the velodrome its boards and
wall, stand, big screens, banners and lap counter, each where it
stands, `placed_mesh`); not the trees,
which it goes through as through leaves, nor a triangle thinner than
25 cm (a post, a wire, a frame), which it would jump for. Where the
line from the rider's head to it meets one, or the ground (not near a
tunnel), it rises over it, up to 3 m by half metres, else comes
nearer the rider, at once, and goes back over a second or so once it
is past; what the same camera will meet 0.6 s on (`RideSession::
pose_ahead`) it moves for smoothly beforehand. Tested on the track
for every camera on four lines (over the boards, never on the rider)
and in the importer's village. Not the photo mode's, which goes where
the player puts it (over the boards too), nor those the options hold.
Then the signs to send (`rustine_net::ride::Emote`,
shown rising from the rider and, to those riding together, over their
name, `presence::EMOTE_SHOWN_S`); B closes it before it asks whether
the ride is to end; the mouse works it too, a click on its reminder
opens it and a click on an item takes it (`IconMenu::point`,
crates/godot's `hud_menu::Click`). The sign of the devices
(`devices::Standing`, `Hud::devices`): how many are connected, on a
green badge, or a yellow triangle while something the rider rides with
is missing (the trainer, and as `config::Trainer` says, Zwift's
controllers and a heart rate monitor; a monitor that says nothing):
no words in the middle of a ride for it, what is missing said to the
mouse that stops on it. `--preview hud` shows the page.

`join.rs` is going to ride beside someone followed who rides now: the
home page lists them (`People::riding`, asked for every ten seconds
while it is up, on a server that says `riding_now`: where, how far
along, how fast; `join::place_of` finds their road among this
computer's by its room), and "Rejoindre" starts a ride on the track or
on that route from where they were (`Join::start_km`), without a
warm-up; once riding together has them there (`Presence::where_is`),
the rider is carried beside them at their speed for `ASSIST_S`,
whatever the legs do (`RideSession::carried`), a count in the middle of
the screen (`Hud::join`), then rides on their own; who never comes is
not waited for. The ride's clock starts when that help ends
(`RideSession::begin_again`), and nothing before it is kept; it says
where along the route it began (`RideSession::began_m`,
`NewActivity::route_from_m`), and its laps and climbs are timed from
the line as any ride's, what it rode before first coming to the line
left out (`Samples::best_lap_s_from`, the game's `laps_ridden`): the
route ridden whole after that goes on its board (the owner's choice of
2026-11-27). `--preview
join` does it without a hand: it takes two games logged in as two
riders, one following the other, as looking at riding together does.

`meetup.rs` is a ride with friends as the game rides it
(`rustine_net::meetups`, agreed on beforehand, from the companion; on
a server that says `meetups`, `Menus::meets`). The home page lists the
next ones the player goes to or has yet to answer (`People::meetups`,
asked for every 30 s while it is up; `meetup::listed`, three at most,
one declined left to the phone): its name, its day and hour on this
computer's clock (`when`), where and who asks (`about`), whether its
riders stay together, and what it is ready for (`offer`): a yes or a
no for a guest who said nothing (`Menus::answer_meetup`), nothing to
press for who goes, then "Rejoindre" from ten minutes before its hour
and for as long as it is listed (`Meetup::open`), or that this
computer does not have its road (`place_of`, by its room). Going there
is a ride on that road, the track or a route, without a warm-up
(`Riding::of`: when it sets off, the others' user names, whether they
stay together). Before its hour its riders are held at the line
(`Riding::held_for`, `ride::Input::held`): the legs turn and are read,
the bike stays, the ride's clock has not started and nothing is kept;
the middle of the screen counts down to its start (`waiting`,
`Hud::join`), and all set off together. Who comes after its hour sets
off beside one of its riders who is on its road, where the server says
one of those followed is (`beside`, carried as `join.rs` carries a
rider to a friend), else from the line. Where its host ticked it, they
stay together: each game draws its own rider towards the middle of the
others of the meetup within 250 m (`Presence::gaps_to`, `pull_mps`:
half of what is between them a second, 3 m/s at most, nothing
within 1.5 m, never on for legs that do not turn, never past the
middle), back when ahead and on when behind; as every game does the
same, they ride as one group at about the pace of its middle (tested:
two riders of 11 and 8 m/s end within 7 m of each other, at 9.5; seen
with two games on the track on 2026-12-24, 265 and 156 W side by side
at 33 km/h).
`RideSession::step` lays it over what the legs make
(`Input::drawn_mps`, taken off again before the physics goes on: no
momentum comes of it, and nobody is drawn backwards), so that the
speed shown, kept and said to the others is the road's. This is the
one place where the game's speed does not come from the power alone
(the owner's choice of 2026-12-24): such a ride says so
(`Recorder::together`, in its journal's head, `NewActivity::together`),
and the server times neither its laps nor its climbs. `--preview
meetup` goes to the first one it is time for without a hand (two
games logged in as its host and a guest).

`menus/riders.rs` is who rides, at a start (`Screen::Riders`, on the
Accueil, not in a demo, a preview, nor a game that takes the place of
one whose player was in, `instance::same_rider`) and at "Changer
d'utilisateur" (`Menus::step_aside`, in the account's bar): a card for
each rider this computer remembers, the one who rode last first
(`--preview riders`, two of them, in debug builds). Nothing of anyone opens before they are chosen (their rides, their
vault, the world), for a computer several people ride on. A rider
chosen (`Menus::choose_rider`) goes on as soon as their server says
the session kept for them is still good, else signs in; "Ajouter un
cycliste" signs someone new in, with a newcomer's settings; "Oublier",
once confirmed, takes away what this computer kept of a rider, and
from the secrets their session, their server's trust in this computer
and their vault's key. Stepping aside never logs out: the session and
the vault's key stay (`Menus::shut_vault`, where logging out's
`close_vault` forgets the key), and back to that rider nothing is
asked again. `riders.rs` is what is remembered (`riders.json`, beside
`config.json`, which no older game reads): each rider's server, name,
the name they show, their code if they want one, and their own settings (`RiderSettings`: the
first start's way round, their look, weight, zones, sessions, plans,
achievements and pacers seen, HUD, news seen); the trainer, the
picture, the sound and the devices are the computer's. The language is
the account's, on every device (`Menus::rider_in` speaks the one it
says and keeps it as the computer's, which the Accueil speaks before
anyone comes in; one chosen in the game while signed in goes to the
account, `Menus::language_chosen`, for the mails and the other devices,
which speak it from their next start).
`config.json` keeps at its top the settings of who rode last, which is
what an older game reads; a game that meets no `riders.json` makes it
from them. Who signs in after a log out gets their own settings, or a
newcomer's, never those of who logged out. A rider may ask for a code
of four figures before anyone rides as them here (`riders::Pin`, given
on their profile, typed twice, `Menus::save_pin`; news where several
ride, `news::PIN`): kept as an HMAC-SHA256 under a salt of its own
(`rustine_vault::Key::tag`), never as typed. Chosen, they are asked for
it under their card (`Menus::unlock`, tried at the fourth figure),
nothing asked of their server before; every third wrong one waits
30 s, and "Code oublié ?" signs them in with their password, the
session kept for them left aside (`Menus::reach(false)`). A server the
command line gives goes on as who rode last, but for one who asks for
their code. It keeps a rider from going on as somebody else by
mistake, and no more: ten thousand codes are soon tried by whoever
reads `riders.json`. Each rider's own picture, as their server last
gave it to them while they were in (`Menus::avatar_came`), is kept for
their card in the game's cache (`riders/`, a file a rider, under a
name that says nothing of whose it is), and goes when they are
forgotten.

`menus/welcome.rs` is a first start's way round what matters
(`Screen::Welcome`, crates/godot's `screens/welcome.rs`), once an
account is logged in and the vault has asked what it had to: what the
rider rides with, what the trainer does, the rider (their weight, and
where the server keeps them the year they were born, their sex, their
FTP and highest heart rate, the heart from the age a click away, each
with what it does and none needed: the account's asked for as the step
comes up, what was chosen sent as it is left, `keep_welcome_fitness`,
only where it changed, the year and the sex with the profile),
Strava where the server links it, the light
mode and the whole screen, then the Vestiaire; each step the same
ticks as the settings' own pages, followed at once; left for good with
a word. Only a first start asks for it (`Config::welcome`, set by
`Config::first_start`, never by a file of an older game), and a page
looked at with `--preview` never (`--preview welcome`,
`welcome-trainer`, `-rider`, `-strava`, `-picture`, `-locker` show its
steps).

`warm_up.rs` is a few laps of the velodrome before a route
(`config::WarmUp`, off at first, four laps): the route gets ready
behind (out of the scene, a quarter of each frame), then the ride goes
onto it in the dark as it was ridden (`RideSession::onto`), from the
finish line once the laps are done; a route that will not come leaves
the track to the rider. Nothing of the laps is ridden with others, and
they are kept only where the player asks (`WarmUp::keep`, off at
first, ticked under the laps where rides are kept): then as a ride of
their own on the track, "Échauffement au Vélodrome de Lurenberg (4
tours)", over and sent once the ride goes onto the route; the ride
recorded from there, and ridden with those who ride it, is the
route's. `--demo --route F --warm-up
N` shows it.

`company.rs` is who rides a route with the rider, for them alone:
pacers the game makes up, at 1.5 to 4 W/kg (`PACERS`), named to make
a cyclist smile in each language (`company.names`) and riding for
Listenbourg under its flag (`listenbourg::FLAG`), who wait on
the line a few metres ahead, set off with the rider, go round for as
long as the ride lasts, ease off down the hills and go by a slower one,
or the rider on their line, on the left (on the right where the road
has no room left); and ghosts, the laps of the route's board as they went
(asked for on a thread as the ride starts), each starting a lap with
the rider and gone once theirs is done. Chosen on the route's page
(`config::Company`: the pacers under the warm-up, a ghost a time ticked
under the best times, on a server that says `ghosts`); none in a
warm-up's laps, a route looked over or the FTP test; nothing of them
goes to the server or to those riding together. They show as the
others do (the HUD's list, the nearest kept where rows lack room, the
map, the profile; minded by the cars), the ghosts seen through
(`crates/godot`'s `company.rs`, `mesh::ghost`), names that would cover
each other one row above the other. `--demo --route F --pacers 25,30
--ghost-s 3600` shows them.

`passing.rs` is going by another cyclist, on the track and on a road:
whoever comes up behind someone goes round them, never through them.
The rider's game moves the rider (`RideSession::make_way`, called by
the game shell before each step with the others near, `Near`: those
riding together, `Presence::near`, and the pacers, `Company::near`;
the ghosts are seen through and ridden through, and the world's
cyclists pull over for the rider as before). The player steers round
(the Zwift Ride's paddles, Left and Right) and is left to it unless a
wheel is already in someone's; where they do not, whatever they ride
with, the game steers for them (`steer_to`, a bike's way: turned in
proportion to how far the line is, so that it comes onto it without
swinging past) once someone on their line is within a bike's length
and what the rider closes in on them over 2 s, round them and whoever
rides beside them, 0.9 m aside, and back to the line it took the rider
from once 2.5 m past them all. On the track by the outside, up the
banking, as the track's rules have it (never by the inside of a rider
along the bottom), down it only where there is no room above; on a
road on the left, on the right only where there is no room on the
left. Not while standing, nor while a ride begun beside a friend is
carried level with them (`join.rs`). Those who come up behind the
rider are theirs to steer: the others' own games, the pacers.

`inspect.rs` looks a route (or the velodrome's track, a loop of its
lap) over rather than riding it ("Inspecter le parcours" under
"Rouler"): the rider set along the road (`RideSession::place`), played
at 30 km/h whatever the slope (1×, `inspect::ONE_X_KMH`), twice, three
or five times as fast, or paused, the HUD only its bar
(`hud::InspectBar`: play or pause and the paces, each a click away, the
slope or the laps, the distance, the height), the map, the profile and
the icons' menu's reminder (its cameras, Tab), moved ten
or a hundred metres by the arrows or to any place by a click on the
HUD's profile, the distance in metres, round a loop its laps (one
more over its line going on, one less going back); nothing kept,
nobody met, the
trainer left alone as in a demo. Paused on a road somewhere on Earth,
the bar says where (its latitude and longitude, which a click copies)
and opens the place in the browser, on OpenStreetMap, Google Maps,
Street View looking along the road, and in France and Spain the map
of the IGN whose data the importer took (`inspect::Agency`:
cartes.gouv.fr, which took over from the Géoportail, a point marked;
IBERPIX, its centre in Web Mercator's metres; both tried in a browser
on 2026-12-14) (`inspect::Place`, an address the game makes from the
route's file at the player's click, nothing through the server; none
in Listenbourg, whose places are made up; the owner's wish, his page
« Idées »). `--demo --route F --inspect` shows
it. P opens its photo mode, paused (`photo.rs`, `crates/godot`'s
`photo.rs`): no HUD but its panel (H hides it, G draws the thirds),
the camera free round a point (the right button held turns it, the
wheel brings it nearer, with Ctrl a longer lens; the arrows and Page
up and down move the point, Shift faster; none of the panel takes a
key), a lens of a chosen focal length and aperture focused on that
point or as far as said, blurring as a thin lens would, the exposure,
the hour, the weather and the season (the route's world made again
behind, in that season), the rider or not, held as it was when the
mode began (still riding if it rode: nothing of the ride moves on) or
in a posture chosen (`photo::Posture`: a foot down, seated, out of the
saddle, standing beside the bike, holding it overhead; `rider.rs`'s
`Stance` and `posed`, where every part of a rider and its bike goes),
turned on the spot as asked (`Photo::facing_deg`, added to the ride's
`heading`: the bike stays on the slope of the road), the world
standing still or not; Enter takes the picture: rendered apart at one to three times the
window, or at the website's size (`photo::WEBSITE`, 2480 × 1395: the
window's 16:9 middle, rendered at least as large and brought down),
supersampled (never multisampled: the lens's blur reads the
depth, and its blur, so many pixels, is scaled to the picture), nothing
over it, saved as a PNG in the pictures' folder (`Rustine/`). On a
server that says `route_reports`, a player logged in reports from it
something wrong on the route: what they write (it needs words), and
the picture as the camera sees it, the window's size up to 1920 pixels
across, a JPEG, with where it was (`photo::route_report`: the distance
along the road, the rider's, the camera's and the point's latitude and
longitude, `photo::geo_of`, the camera, the lens, the hour, the
weather and the season), sent by the menus (`send_route_report`).

`--photo "…"` asks it things (`photo::script`) and `--press "…"`
presses keys and moves the mouse, without anyone at them (four seconds
into a ride on a route or the track, then whatever the screen:
`wait*N` waits N frames, which is how a ride's end is tried).

`lap_board.rs` says the laps a rider has done (none until the first
is over): on a loop, a gantry over
the road a few metres after the start, its posts beyond what lies
beside it where nothing else stands (houses, ways, water, trees,
railways, bridges) and where no wire hangs across it
(`power::wires_near`), on the edge of the pavements in a street lined
with houses (just beyond them where they start at the kerb, short of
where cars park); under a banner in Rustine's colours, a panel of
orange lights writes them in capitals (`lit`, a font of five by seven
of its own), glowing by night as by day, the banner's box
(`banner_box`) lit from inside as it gets dark, as a sign with neon in
it (the owner's wish of 2026-12-02; the big screens' banners too); at
the velodrome, the same panel and banner on two legs at the edge of
the infield at the end of the home straight, 3 m before the bend (a
lap's time in sight the seconds it is held; the owner's wish of
2026-12-13), and under the laps a second panel,
the lap going on to the hundredth, which holds a lap's time three
seconds once its line is passed (`chrono_dots`,
`big_screen::chrono_text`, `CHRONO_HOLD_S`; the owner's wish of
2026-12-02). A road with ends has none. Its letters (`glyph`) have a
few marks besides, and `plain` writes accented letters as theirs
without the accent.

`big_screen.rs` holds the velodrome's big screens, as a stadium's
(`screens`, all showing the same): opposite the stand, behind the back
straight's wall, and behind the middle of each bend's, facing the
infield (the owner's wish of 2026-12-02), short of the walkers'
promenade, their lights over the wall as the stand sees them (higher
in the bends, over their banked wall), a
picture of 144 by 72 lights in colour written in the lap counter's
letters (`Frame`, the riders' flags laid in by the game shell). In a
ride on the track it shows in turn (`page`, on the game's clock) the lap
going on and the last three, the ride's best lap, the track's best
times over 90 days and since the beginning (the second only where it
is not the first again), the riders' names and flags (a name too long
for the room the widest time leaves slides there and back, `slid`, on
how long its page has shown, `paged`), the player's own
in green and under the first three where it is not among them, and
what a camera of its own sees of the rider (drone, side, front,
`camera::place`'s, four seconds each; not in the light mode); for five
seconds after a lap, the laps whatever else. In the menus and looking
the track over, the track's name and the hour, and the times; looking
it over, the rider filmed too (`Has::live`, the owner's wish of
2026-12-02). The
ride's laps are its session's (`RideSession::laps`, `Laps`: each line
found between the two frames round it on the ride's clock, counted
again when the clock starts again, `begin_again`), to the hundredth in
the language's way (`lap_text`, the lap going on too); the times are the server's board of the
track (`rustine_net::ride::track_room`, asked for by
`Menus::want_track_board` once, again once a ride reached the server,
and every two minutes while the screens show it; none without an
account on a server that keeps boards), with the ride's best lap the
board would take put in at once where it beats the rider's own
(`with_ride`, `Laps::best_on_board`: a lap whose every frame the trainer
followed the grade as a board's lap must, `MIN_GRADE_PCT`, on a ride on
a trainer kept, `Laps::mark`; the owner's wish of 2026-12-02), the
server's word replacing it once the ride is there. The hidden
`--stand` looks at the back one from the stand during a ride.

`velodrome.rs` builds the track as the rules have one built (the UCI's,
and the French federation's guide to building a velodrome, FFC 2019,
looked up on 2026-11-30 at a player's word that a track is level
between the measurement line and the sprinters' and climbs more
higher up): its inner edge level all round, across it a straight line
from that edge to the wall (the width measured along the slope, so
that the wall comes in where the banking rises), banked 12° along the
straights and 42.84° round the middle of the bends (the guide's figure
for a 250 m track whose bends are 22 m round). The banking is brought
up and down gradually (`banked`, a half wave), within the guide's rule
of a degree a metre of the inner edge on the whole (2.5° at most):
from 6 m before a bend to 26 m into it, and from 20 m before its end to
16 m into the straight after it, steeper going out than coming in so
that riders leaving a bend at speed are not carried up the track
(tested). A line low on the track hardly climbs into a bend (9 cm on
the measurement line, 0.5 % at most; 28 cm on the riders' usual line,
1.4 %; 40 cm on the sprinters' line, 2 %), more the higher it is (1.2 m
on the stayers' line, 3.3 m along the wall, 17 % at most), which is
what the rider feels and the
trainer follows (`ride::track_grade`; before, the banking came in
21 m within the bend, a slope nearly half as steep again). The lap, the
straights, the bends and the finish line are where they were: the
laps counted and the times on the board are as before.

`velodrome.rs` also hangs banners on the inside of the track's wall,
as at a real velodrome, along its two straights only, none over the
finish line: Rustine's, and other free projects of its author's, Janus,
plextube and gotochanger (the owner's wish of 2026-11-29), in turn,
each in its colours with its logo at both ends drawn as its SVG draws
it (`logo`: the tube patch of `assets/icon/rustine.svg`, Janus's symbol
for a dark ground, plextube's rounded square from red to orange and its
play sign, read from the track as drawn, tested, gotochanger's tape
cartridge in blue lines), and its name between, which the game shell
writes (`name_at`). Not in the bends: there the wall is drawn in chords
up to 2.6 cm inside its curve, which cut through a banner, and a flat
name would go into it (seen on 2026-11-29); on the straights it is as
straight as drawn, grounds, logos and names 2.5, 3.5 and 6 cm off it.
At the ends of the straights, where the banking changes, the wall comes
in and goes up a little (drawn every 2 m there, within a centimetre of
its curve, tested): the banners follow it, their logos and names
facing it and tilted as its edge rises (`wall_facing`; `name_at` says
the way the name is written along).

`presence.rs` is riding together: a thread holds the connection during
a ride, a game says where its rider is ten times a second and when on
its own clock (`RiderState::at_s`), and each rider is carried from its
last word to now, the word put at the time it was said (`Clock`: the
shortest a word took), so that it moves on without jerks; on the
track, or on a route with those who ride the same file (`Course`,
where a server says `riding_routes`), drawn on its road
(`ride::on_road`) and minded by its cars. Never in a warm-up's laps
nor a route looked over. Looking at it takes two games logged in as
two riders: debug builds go straight to a ride with `--preview ride`
(`--route F` for a route). A game asks for the server's virtual riders
(`?virtual=1`, `ride_url`) unless the player unticked them
(« Joueurs virtuels » on the road's details, under the pacers and on
the velodrome's, `config::Company::no_virtual_riders`, new there in
`news.rs`): they come and say where they are as anybody does
(`Rider::virtual_rider`), but with no line, which the game chooses
(`virtual_line`: a lane of their own, right of a road or at the
bottom of the track, round whoever slower they come up behind as the
pacers go, up the banking on the track); the HUD's list says each is
one (`hud.virtual_speed`), and the player goes round them as round
anybody. The list of roads says how many ride each now, and how many
virtual riders with them (`menus::routes::Rooms`, asked every 15 s
while it shows, on a server that says `virtual_riders`). Every
member's rides the server keeps as they came, and laps of the boards,
may be ridden again by them, under made-up names and countries: nothing
of whose they were goes with them (no choice to keep one's own out, the
owner's word of 2026-11-30); each rides its outing once and leaves, and
another comes in its place (`Left`, `Joined`, which the game takes as
any rider's).

`socket.rs` is a line to a server that stays open: a WebSocket on a
thread of its own (`Line`), which says what it is given, hands on what
it hears (what does not read is skipped: the other end may be newer),
and tries again when the connection drops, until its holder lets it go
or the server says there is no point (a session it does not take, a
channel it does not have). A word said while the connection is down is
let go: a moment later it is no longer what would be said. Riding
together opens its connection there too (`socket::open`), and keeps its
own thread. Both hear the server through `socket::look`, never by a time
limit set on another handle on the connection, which Windows does not
apply to the first (up to 0.102 a game there said its ride ten seconds at
a time, and was hung up on). The token that opens a line never reaches the log
(`logfile::QUIET`).

`remote.rs` is the game's end of a phone's remote
(`rustine_net::remote`; the companion, `docs/crates/companion.md`):
during a ride, for who is signed in to a server that says `remote`
(never in a demo nor for a route looked over), a line to that server.
While a phone of the account listens, and only then, the game says
where the ride stands four times a second, and at once to a phone that
comes and when the gear or the camera changes (`status`: what the HUD shows, the road, the clock, the watts,
the heart, the camera in use and those it has, the gear where the
trainer has gears, the session's step in the strip's own words); what
the phone asks is handed to the game shell (`Asked`), which does it as
it does the Ride's pad's and the keys': a camera it has (one it does
not know is let go, not made the camera behind), a sign, a gear at a
time whatever the phone says, through the same path as the keys' and
the shifters' (`Devices::shift`, or the bias of a session's ERG: the
hardware rule is kept there, `trainer::wish`), the session's next step
(the phone asked twice: both presses at once), the end of the ride as
its rider's (`Action::EndRide`; the only ask taken while the ride asks
whether it is to end), and a picture of the ride as the game draws it:
the world as the ride's camera sees it, without the HUD, twice the
window (`photo::ride_size`), kept with the photo mode's pictures
(written on a thread, `photo::write_png`: the ride does not wait), the
phone told whether it is (`Done`). The ride over, the phones are told
and the line let go.

`recorder.rs` keeps a ride started from the menu of an account: a line
for each second of the ride's own clock in a journal (its distance the
one at the second itself, `Seconds::at_m`, the frame after it less
what it rode since, as the server times a lap of the velodrome from
them to the hundredth; up to 0.89, the frame's)
(`rides/<id>.rec` in the data directory), and a line for what the ride
saw as soon as it is seen (`souvenir,rainbow`: `souvenirs.rs`, from
what the picture shows, ten minutes of dark for the night), and once
it is over what it is called, its laps said when more than one
(`title,Tour du lac (3 tours)`: `recorder::titled`, the laps as the
boards count them, `RideSession::laps_ridden`; a session's ride is
called after the session and the road, `ride_title.session`, its
family's emoji first, as Strava shows it, `workouts::emoji`, and says
in its first line which session it follows, and a line `skip` where a
step was left early, which it sends with the ride,
`NewActivity::workout`, which a server judges again, one before 0.76
lets go; a ride's page says what the server made of it,
`rides::session_lines`; a
line a newer game wrote that this one does not know is let go), locked
while it is written,
sent when the ride ends or at the next login, and deleted once the
server has it; a journal is only ever sent to the server and the
account it was ridden for. What a ride kept came to is said once it is
over (`menus/recap.rs`, `Screen::RideDone`; a session's under its
summary; the log says how each ride ended, kept or not and the screen
then up, and every change of screen, for when a player says a summary
did not show), from the ride as the journal sends it (`Recorder::finish`
reads it back, `read_back`, once it has let it go: a lock is no mere
word on Windows, where a journal still held reads as nothing): what it
adds up to, the power, the heart, the cadence
and the speed, each its mean (as the ride's page says it), highest and
lowest (of the seconds that say something), the ride's chart, and what
it achieved, the server's tiers reached since it started, once the
server has it (asked for again when the ride reached it). `--preview
ride-done` shows it. A route ridden whole and kept (a lap of a
loop, a road to its end) asks for its stars when the ride ends
(`menus/boards.rs`, on a server that says `boards`), and a route's
details show its best times (under the list) and its stars; the
velodrome's, its track's board, to the hundredth as its big screen
says them (`big_screen::time_text`; to the tenth a lap kept before
0.90), without ghosts.

`home_shots.rs` brings the pictures the Accueil shows (`crates/godot`'s
`menus/splash.rs`): the home page's of the server the game goes to
(`GET /home/shots`), kept per server in the data directory
(`home/<server>/`, its list and a file a picture, renamed into place),
so that the next start shows them at once, and asked for again at
every start and on reaching another server, on a thread: only what is
new is fetched, what the server names no more is let go. A path of
that server's own pictures only (`home_shots::accepted`: under
`/img/`, plain letters, no step up), never an address, and only a WebP
or a JPEG; a server that keeps none, or older than the list, leaves
the game's own.

`shared_routes.rs` brings the server's routes when a session starts:
kept per server in the data directory (`routes/<server>/`), a file
renamed into place only once it is byte for byte the one listed, and
listed with this computer's routes (one of the same name and length
is this computer's, and says whose track it was if the server's
does), offline too; their posters with them, kept as listed. A route's
poster is a WebP beside its file (`poster.rs`: `<stem>.poster.<lang>.webp`,
the reader's language, else French first; the Col du Lurenberg's, the
website's, written by `listenbourg.rs`; a route of this computer that
the server shares too, listed in its place, has the server's copy's,
`shared_routes::twin`), which the loading screen shows (`crates/godot`'s
`screens/loading.rs`: the poster in the middle, blurred behind itself,
how far the route has got a thin orange line along the top of its
band; beside it, three lines of what the route holds, `facts.rs`:
its buildings and trees, its col, bridges and tunnels, what is off the
asphalt, its cycle routes, its wash houses and calvaries, where to
stop; under them, its weather in the month of the ride, its lows and
highs and its days of rain, `facts::climate`); a route without one has the poster the game draws, in the
series' colours (its name, its line, its profile).
A community route (made of a member's track) is
filed in a tab of its own, "Parcours communautaires", whatever its
country, its author's name with it; on a server that takes proposals
that tab is there without any, with the way to propose a track
(`menus/proposals.rs`: the system's own window to choose a GPX file,
read, named, sent with a word) and where the player's proposals stand.
The session's token is kept with the other secrets (`secrets.rs`, by
server and user), never in `config.json` (one an older game wrote there
is moved), read when the server is reached.
What the game keeps goes where `folders.rs` says: its settings
(`config()`, with its routes, `riders.json`, `trust.json` and, where the
system keeps no secrets, `secrets.json`), its data (`data()`: rides,
log, reports, what it made or downloaded) and its cache (`cache()`),
the system's usual folders on Linux and Windows, those Android gives
the game where the shell said them (`folders::given`, before anything
is read).
The menus make two kinds of calls (`menus/mod.rs`): the one a screen
waits for (`Menus::run`, one at a time, with a spinner) and those
nothing waits for (`Menus::run_quietly`), which go with the session.
The menus go from the bike too: `nav.rs` makes the Ride's buttons
moves (the left pad moves, A takes, B goes back, the shifters change
tabs in the menus only), a press taken from every state the
controllers send, as the shifters' are; where back goes from each
screen is the model's (`Menus::back`), and in a ride it asks first
whether the ride is to end (Escape the same, and with the mouse
« Terminer », shown in a free corner while its pointer is: crates/godot's
`hud_end.rs`). A password's field has an eye beside it that shows what
is typed, on its screen only (`Menus::password_shown`): what the
keyboard gave, where the website takes a password the game does not. The game starts on the
server gone to last, else the one it was built for
(`RUSTINE_DEFAULT_SERVER`, @rustine): while it is reached, or where it
could not be, the page says so and tries again (the directory's signed
list read with it where the game has none yet, which it is judged
against: `identity::Reached::listed`, else @rustine was said
unofficial), and that server is the
one used until the player asks for another (`Menus::starting`, « Changer
de serveur »). The choice of a server lists the directory's instances (`RUSTINE_DIRECTORY_URL`), one of them
chosen at first (`identity::chosen`: the server gone to last, or the
one the game was built for, else the directory's own, else the first),
drawn as the page's main button and given the first move's focus.

`menus/people.rs` is the community tab (a server that says `social`):
the rides of those followed with their bravos, what the player is told
of (its unseen counted in a red dot on the tab, seen as soon as the tab
shows it, marked new there until it is left), the
requests to say yes or no to (a yes following back at once, as the box
« Suivre en retour » says, ticked at first, on a server that says
`follow_back`, for who is neither followed nor asked yet), a search,
who follows whom, and of what
they are told by mail; asked for when the tab comes up and now and
then.

`news.rs` is what is new to a player: an option a release brings that
a player should hear of is listed there (its key, its screen, the
page of the settings it is on), and its tab (the settings' button,
the page's tab and its link at the foot) and the option itself carry
a red dot (`ui::badge`) until the player has left its screen, or that
page (`config.seen_news`; a first start has seen everything, a file
of an older game nothing). One leaves the list a release or two after
it came.

`menus/settings.rs` is where a player links Strava: the game opens the
address the server gives only when it is Strava's own, and never sees
a token. Its other pages are the video settings (`config::Video`, kept
on the computer, reached from the bar of an account's pages and the
foot of the other screens), which the
window and the picture follow at once (`picture::Picture` says what of
them holds, the light mode first; the edges smoothed over the frames
(TAA), by their shapes (SMAA), fast (FXAA), four samples (MSAA) or
not; the world drawn with all the window's pixels or fewer, made
larger by AMD's FSR, `Video::render_scale`, in the light mode too;
"Extra sharpness" by FSR alone, its second taking the temporal
smoothing's place, so with that or fewer pixels, `picture::sharpens`;
"Reflections on the water and wet roads", `Video::reflections`: what shines mirrors
what the screen shows around it (Godot's screen-space reflections),
not in the light mode; "Detailed rain and snow", `Video::falling`:
drops and flakes of their own (`crates/godot`'s `falling.rs`), not in
the light mode nor where a processor draws the picture
(`gpu::software`; the hidden `--particles` has them all the same);
"Wind in the trees", `Video::wind`: what grows sways, not in the light
mode (the hidden `--calm`: no wind, for a series of frames to show
what flickers and not what the wind moves);
the sun's fine shadows take as many samples as Godot can where no
temporal smoothing evens them out (`Picture::even_shadows`: with fewer,
the rider was speckled with dots in the shade);
"Materials of walls, roofs and tracks", `Video::materials`: what the
registry says a house is made of shows on it, and the stones of a track
(`crates/godot`'s `land.gdshader`), flat colours in the light mode;
no bands where a dark colour fades, Godot's debanding; "Show FPS", `Video::fps`, puts the
frames a second and the graphics card in a corner over everything,
top left in a ride and bottom left in the menus, `crates/godot`'s
`fps.rs`; under them, smaller, "Show technical details",
`Video::details`, `details.rs`: a frame's time, how much of it the
game's own work takes, and what it draws, the
graphics card's time and the processor's to tell it what to draw (the
viewport timed only while they are shown) and the pipelines compiled
since the start, the
memory and processor the game takes (sysinfo, asked on a thread of its
own: Windows takes milliseconds to answer, which made one frame a
second several times as long as the others), and riding together
the round trip to the server, a WebSocket ping it answers by itself,
and the positions sent and heard a second; and what the Bluetooth
does (`details::bluetooth`): its adapter and what it last said, the
trainer and how it is driven, the controllers and the heart rate
monitor, each with what it says of itself and how many messages a
second it sends (`Devices::heard`); where the computer has two graphics cards, the one to draw
with, `Video::gpu`, none being Godot's choice, a dedicated card first:
from the next start or at once with "Restart the game now",
`rustine_game::gpu`; a game started on a card is a trial, marked
beside the settings until it has drawn its world (the Accueil draws
none: closed from it, the game drew, and the card stays), and one that
never drew undoes the choice, the page saying so; on Windows, what to draw with,
`Video::driver`, Vulkan or Direct3D 12 (`gpu::DriverChoice`: who never
chose follows the game, whose own way is the one line of
`godot/project.godot`; a pick is kept as said): the game starts again
once for it and the card, naming both, `gpu::start`; a Direct3D 12
that drew nothing, or that Godot let down for Vulkan without a word,
is let go for Vulkan, before the card, `gpu::Trial::let_go`, the page
saying so; an option a system never offers carries no red dot there,
nor one this computer has not for now, which stays new for the day it
has it (`news::Here`, `Config::here`: said by the game shell as it
looks, never kept); where the computer has several screens, the one the game is
on and opens on, `Video::monitor`, none being the system's main one:
kept by its place and its size, `window::Monitor`, which finds it
again once screens are counted another way and lets the choice be
while it is unplugged, `window::Display`, the screens looked at twice
a second; a capture stays where it opens; "HDR", `Video::hdr`, where
the screen the window is on can be handed the picture in its high
dynamic range now (the system's HDR on for it, the game drawing with
what can, on Windows Direct3D 12: `window::Display::hdr`, read with
the screens): asked for only there (`Display::hdr_wanted`, `game.rs`'
`follow_hdr`), the window's picture then kept as the light is up to
the screen, the HUD and the menus too, and exactly what it always was
without; what is laid over the picture is then mixed as light mixes,
and would be more see-through (a dark panel) or less (a pale line):
the menus' and the HUD's see-through colours are made as much so as
shows what they always showed (`rustine_game::opacity::in_light`,
through `ui::rgba` and `ui::seen`, which no see-through colour of the
menus or the HUD goes around; the backdrop's shader mixes as it always
did; the pages and the HUD are made again when it changes,
`ui::as_light`); unticked at first, followed at once and as the window goes
from a screen to another; the window's affair, as the vertical sync
is: not in `Picture`, and the light mode keeps it; its row and its
red dot only where it can be), and the trainer's (its resistance,
how much of the grade, whether the Ride's paddles brake: on at
first, `config::Trainer::brakes`, and only with the virtual gears,
`Trainer::brakes_on`, the box greyed without them; and what the rider rides with besides
it, `controllers` and `heart`, ticked at first: unticked, one that is
not there is not missed, and one that is there is used all the same;
whether a trainer that speaks Zwift's protocol is driven with it and
its virtual gears, `Trainer::virtual_gears`, as the rider says they ride
with Zwift's controllers until they say otherwise (Zwift too shifts
virtually only with one): unticked, FTMS and the bike's gears,
`Wish::ftms_only`, the trainer taken again at once the other way).
A new setting is
a field whose default is what a first start has; a file written by an
older or a newer game never loses the rest of what it says (what this
game does not know of the file's top is kept, `Config::rest`; tests in
`config.rs`; what 0.26 said of rays and DLSS is read and let go). The
game opens in full screen (F11 or Alt+Enter for a window), and gave it
once to the files of games up to 0.31, which opened a window
(`whole_screen_given`, one of the two fields whose absence is not a
first start's, with `seen_news`; `welcome`, which only a first start
sets, is a third thing a first start has of its own); `--screenshot` keeps a window of 1600×900 unless `--size`
says otherwise. The mouse's pointer hides after three seconds
still. The menus and the HUD are drawn for a window 1080
pixels high, larger on a taller one (`window::ui_scale`). The
pages are looked at with `--preview video` and `--preview trainer`,
a way of making the picture with a `"video": {…}` in the
configuration of a `--demo --screenshot` run.

`trainer.rs` is what the game asks of the trainer, every frame (the
feed writes only what changed): the road's grade around the rider times
the difficulty, flat outside a ride, and the virtual gear, which
`devices.rs` counts from the Ride's shifters; the gear is shown where the
trainer has them (Zwift's protocol). The road's grade is read as far
ahead as the trainer is late in changing (`trainer::ahead_m`, at the
rider's speed: `config::Trainer::anticipation_ms`, none at first), so
that a slope is felt where it is; the HUD's grade stays the one under
the rider. That delay is set by hand on the trainer's page, or measured
there at the player's word (`latency.rs`, « Mesurer le retard », only
while the trainer follows the grade, is driven and the page is up): the
rider pedals on a flat road, the trainer is asked 8 % at once at a
moment drawn between four and nine seconds of pedalling, the rider
presses (the button, which has the keyboard: Space, Enter, the
controllers, or a click) as soon as they feel it; pressed too early the
wait is drawn again, nothing pressed within six seconds is no try; four
tries, their median less a rider's reaction (0.25 s) offered, never
taken by itself, to the tenth of a second, at most 3 s; nothing the page
shows changes as the grade comes (the owner's wish of 2026-12-13). The
game's speed comes from the
power as ever, never from the trainer's. On trial
(`config::Trainer::trials`), a trainer that measures no power (an
exercise bike: its cadence has come for five seconds and no
power since it connected) has one estimated from its cadence and the
share of its levels written (`devices::estimated_power_w`, the middle
where none was), the HUD saying so; its rides are `Source::Estimated`
(`rustine_net::activity`), which no board nor best counts, as the
keyboard's.

`daylight.rs` is the hour: twelve times as fast as a ride (a day in
two hours), from a start the settings choose, in a season (`season.rs`:
the date's, unless the settings or `--season` hold one; winter on
standard time); one light that is the sun by day and the moon by
night; the sky painted for every pixel from a handful of colours and
directions (`SkyPaint`: the horizon's haze up to the zenith, the glow
towards a low sun, the stars, the moon; a dome around the foot of
where one stands, so deeper at the level of the eyes from a col;
`Daylight::sky_from` is what crates/godot's `shaders/sky.gdshader`
does, a change to one is a change to both, tested), told again only
when they show another picture (`SkyPaint::changed`), as what reflects
the sky, the water, is made again from it each time; the sun has its
disc, as much of it as the weather lets through (`Daylight::sun_shown`);
on a clear night a shooting star now and then, low in
the sky the camera looks at (`meteors.rs`). A ride's `Look` (its season, and in winter whether snow
lies) is decided before its world is built: the leaves, the fields and
the snow are colours of the world's meshes. In autumn a quarter of the
broadleaves have lost their leaves and in winter most (`leafless`:
branches near the road, their twigs nearer still, a grey mass further;
those that keep theirs in winter keep dead ones), and in autumn leaves
lie on the tracks and the paths under the broadleaves
(`fallen_leaves`). Summer without snow is the world as it always was
(tested).

`weather.rs` is the weather: drawn at a ride's start (as the place
has it in that month where the route says: `normals`, the station
nearest in distance and in height (100 m as a km), fetched once by the
importer: in France Météo-France's normals of 1991-2020, in Catalonia
the same worked out from the daily readings of the Servei Meteorològic
de Catalunya's stations (the XEMA, the Generalitat's open data) over
those years, ten at least; its mean temperature brought to the route's
height, the means of its days' lows and highs (`low`, `high`, there too,
where the station says them) and its days of rain; the month's days of rain make rides start wet and the
grey turn to rain more or less often, and snow falls and lies in winter
only where it is cold, `weather::Local`; and the HUD says how warm the
air is there and then, `weather::temperature`: from the month's low at
6 h to its high at 15 h, 6.5 °C a kilometre above the route's mean
height less, a narrower swing under grey skies and up to 3 °C less
where it falls), turning now and
then over a minute (the rest holds a quarter to half an hour; a shower
falls five minutes at most from its first drops to its last, thinning
out over its last minute and a half: fewer of its layers of streaks
shown, `weather::falling`; while it rains or snows, held or not, it
falls harder and less by turns, a lull every couple of minutes, never
under half of it, `weather::squall`, `Weather::falls`: what is seen
and heard to fall, the ground soaking and the air cooling as the
weather has it), held by the settings or `--weather`; it dims the
sun, greys the sky, shows more layers of clouds, shortens the haze and
shows the rain around the camera (in winter, snow: `crates/godot`'s
`falling.rs`; in the full picture drops and flakes of their own,
Godot's GPU particles, each falling where it is in the world: they
stop on what is over them, a bridge, a roof, a tree's leaves, the hill
over a tunnel, known from above in a square around the camera that
moves by steps, `weather::shelter_at`, and never looked at again
between two steps; a drop splashes where it lands; it rains harder or
less without starting again, and from nothing the air is filled at
once, as in a photo's held weather; the same drops at every run;
moved by `shaders/falling.gdshader`, which keeps them in a box that
goes with the camera, one left behind coming back in ahead, so that
the air is as full of them at 60 km/h as standing still (drops that
started above the camera a second and a half before it got there were
left behind); the wind takes them along, `weather::carried`, a flake
nearly as much along as down, and a drop is a streak along the way it
comes at the camera, aslant for a rider who goes fast,
`weather::passing`;
else, the lighter way, layers of streaks in a box around the camera),
all blended,
through `daylight.rs`. The ground soaks under the rain and dries after
(`Weather::soaked`: a minute of hard rain; five minutes of sun to dry,
nine under a grey sky; a rain that is held has been falling), and what
a road is made of shines for it: each surface's colour says how much
(`geometry::shining`, in the colour's fourth number, which nothing
else reads: asphalt most, with puddles, a road's paint and a
pavement less, stones and earth hardly, they darken; `route.rs`'
`asphalt`, `stones`, `earth`, `paving`), never in a tunnel
(`tunnel::dried`), and crates/godot's `shaders/land.gdshader` draws it
(darker, smooth, mirroring the sky and, with the reflections of the
video settings, the lamps and the houses). The wind blows as hard as
the weather has it (`Conditions::wind`: a breeze on a fine day, still
air in a fog, a wind with the rain, harder in a storm), the way the
ride's smoke goes (`smoke::wind`), and the trees, the flowers and the
ferns sway in it: each of their corners says how far
(`geometry::FlatMesh::sways`, in its colour's fourth number as a
road's shine is: none at a tree's foot, most at its top, a tall tree
more than a short one, a tenth of its height or so in a storm;
`sways_by` for a flower, which nods more than its height says; near
the road, `SUPPLE_M`, a trunk is in pieces, `FlatMesh::stem`, and bows
from its foot to its crown rather than leaning as one stick), they are
kept in squares of their own
(`World::swaying`: the trees and the small undergrowth) and drawn with
crates/godot's `shaders/swaying.gdshader`: a gust goes down the wind,
long against a crown, a tree swinging a little across the wind too,
on Godot's own clock, so that Godot knows where
each corner was a frame before and what smooths the picture over the
frames follows the leaves (the hidden `--motion-vectors` of a debug
build draws that); they hold their lean while the world stands still;
without wind (`Materials::windy`) they are drawn with the one
material. A rain is now and then a storm
(`Weather::storm`, `--storm` always): a strike every quarter of a
minute or so as hard as it rains, one to three flashes in under half a
second that light everything and the haze (`light.rs`' `flash`) and a
bolt far off (`weather::lightning`, `bolt`); none in a tunnel nor while
the world stands still. When a shower gives way to the sun, a rainbow
stands opposite it for a couple of minutes, with its second bow, if the
sun is low enough (`rainbow.rs`, added to the sky by `sky.rs`).

`smoke.rs` is the chimneys' smoke (`route::building` gives the top of
an old house's): from the evening to the morning, from the houses whose
fire is lit (most in winter, some in spring and autumn, none in
summer), the nearest ten drawn as plumes that drift with the ride's
wind (`crates/godot`'s `smoke.rs`, Godot's particles).

`sound.rs` is what the game sounds like, made as it plays (no file
yet; CC0 recordings are welcome, the owner's choice of 2026-11-23):
the tyres on what the road is made of (the wind of the rider's speed
is left out for now: as noise it hurt the ears; it comes back softer,
heard by the owner first),
the freewheel's clicks when the legs stop (36 a turn of the wheel),
the chain's beat when they turn; the rain (none in a tunnel), the
thunder of a strike as many seconds after its flash as it was far at
the speed of sound, the air of the place, the echo of a tunnel; a
frame says what is heard (`Heard`), the mix follows it smoothly, and
the settings' Sound page says how loud (`config::Sound`: everything,
the bike, the world, or off: then nothing at all), silent while the
world stands still or a route gets ready. `crates/godot`'s `sound.rs`
pushes it into a stream as little ahead as the frames allow.

`SOUND_SAMPLES=dir cargo test -p rustine-game samples_to_listen_to --
--ignored` writes what it sounds like as WAV files.

`undergrowth.rs` is what lies and grows on the ground by the road, as
the season has it: boulders (where the ground is rock or steep, in the
scrub, now and then in the woods, mossy there, and the grass), flowers
at their feet and in the meadows and verges (spring and summer in the
north, the wet months in the south), ferns in the woods (rust in
autumn), mushrooms in autumn, fallen trunks and stumps; one thing at
most in a square of 3 m, drawn from its position, never on a road, a
way, what lies beside the road, in a house, the water, a pool, a
pitch, a cemetery or a roundabout, by a railway, against a wall or a
trunk. The ground where it is as steep as a cliff is bare rock
(`route::cell_color`), which snow does not hold to.

`life.rs` puts life around the road and the track (people, some
running, under an umbrella when it rains, out on the paths and tracks
at night with a torch, a runner a lamp on its forehead, which light the
ground as the night's lights do; dogs, cows, sheep, horses (the
herds around a stud farm or a riding centre, the BD TOPO's, `stables`),
roe deer, cars, tractors, birds and
birds of prey, squirrels, rabbits, other cyclists on the tracks, an
airliner that crosses the sky the camera shows; in the mountains,
paragliders turning in thermals over the slopes 150 m or more above
the road, by day in fair weather, `paragliders`; on the route's
greenways, cyclists met and overtaken, a family now and then, those
going the rider's way slower and pulling over onto the shoulder for
the rider who comes up behind them, `greenway_cyclists`): placed from what a
route says of its land, with numbers drawn from positions (`dice`), so
the same at every ride and on every machine. What does not move goes
into the world's own meshes (`life::still`), what moves is drawn from a
handful of shared meshes (`motion.rs` moves it). Nothing of it ever
stands or moves where a rider can ride (a rider may take the whole
width of the road): what is parked or walks keeps to the verge, and out
of the walls. It takes its place there from `Route::beside` and from
nowhere else, so that people and parked cars are never on each other's
ground, and keeps out of the mouths of the side roads. A squirrel is
only where the woods are (or along their edge): it runs to a tree that
stands near the road, climbs it and is lost in its leaves. A rabbit
bolts across the road into its burrow (a hole dug into the ground,
as low as its lowest side) and comes out again once nobody is near;
both run over the ground as it is, the road on its bank included
(`life::across`). From dusk to dawn, eyes shine now and
then in the woods by the road (`Watcher`: an owl's up a tree, a fox's,
a boar's or a deer's lower), drawn larger further away to stay a few
pixels across. A car parked on a slope leans as the road and the verge
do; none is parked where the ground under it falls away or rises into
it, nor with any of it on another road, its shoulder or its pavement,
nor beside a greenway (`Route::beside`: no strip to park on there).
The other roads of asphalt (`route::ways`) are drawn as roads are made, on a
profile of their own (`way_line`: level across, the ground's height
smoothed along, never under the ground, a dip narrower than some
twenty metres between two rises filled so that the edge of a band
brushing a bank makes no bumps, and brought to the road's
height over the last 25 m where they open onto it, down a cutting
where they come from higher ground, which reading the route cut for
them (`rustine_world::fine::ramps`): roads meet on the
level, as they do at the end of another road's bridge, its deck's
height, `onto_decks`; one profile along the pieces the data cut a
street in, end to end where nothing else meets them, `chain_of`: no
step from one to the next), with a bank where they stand above it, grown over as the
ground at its foot is; cars on them follow the same profile. Within
100 m of the route (`DRESSED_M`) a road of asphalt is built as the
route's own: its asphalt in pieces of slightly different shades, a
shoulder each side (the bank starting at its edge), a line along each
edge where it has two lanes, stopped where another way comes in, and
a street its darker gutters, its kerbs and its pavements instead
(none across another road nor on the route's, up to the edge of the
road it meets, metre by metre there: the pavements of two streets meet
at their corner, each kerb going round into the other road's edge, an
arc as round as the pavement is wide, the corner asphalt; not beyond
the end of a road that comes in, nor along one that goes on, and
ending in a kerb down into the ground wherever its band stops; a street
for people on foot none, nor a lane, under 2.5 m wide, a cycle lane
beside a street most often: asphalt and no more, which the route's
pavement goes on past, `paved_beside`, `opens`) (`dress`). Where a
mouth, its corners or its square stand over the ground beside them, a
face goes down to it (`skirt`): nothing to look under. Reading a route rounds
the corners of every way but a bridge (`crates/world`'s `rounded.rs`):
an arc as wide as its kind is built round, leaving the data's line by
a metre (a street, a path) or two and a half at most, its ends where
they were. So does
the route's road where it stands above the ground beside it, but over
the band of a way that comes in beside it (`off_bands`: a street that
comes in nearly along it). The
tracks, the paths and the roads of stones or earth are painted on the
ground (`paint_way`, laid by
`drape.rs` on the ground's triangles as they are drawn, cut only where
the ground bends under them): nothing of them stands above the ground
beside them, and what walks or rides on them goes on the ground. Within
150 m of the route (`PAINTED_NEAR_M`) their edges are a little uneven
and fade, ragged, into the ground's own colour (`ground_at`, under
every way's band), and within 100 m a track keeps grass between its
wheels and a path a darker worn line; further, a plain band. Beyond the shoulders of the
route's own road of stones or earth, its colour fades into the ground
the same way, never over the band of a way that comes in beside it
(a street nearly along it, its pavements). Where the route turns off
a road whose lines go on along another way, or onto one, the lines are
that road's and the route's own stop at the mouth (`turning_off`). A track or a path stops at the edge of the route's road and of
the other roads, square to the edge, and goes on beyond them; nothing
of it lies on a road. Where the route is no asphalt, it joins the
route's own track or stones with nothing between (`route::opens`: no
shoulder across its mouth); a road of asphalt that crosses them, or
that the route turns onto from them, is cut by nothing: its asphalt
goes on across the route's band (`paved_across`). Power lines are cut where they leave the world, hang from
pylons whose arms are across the line, sag between them and keep clear
of the ground; a pylon the data leaves out is never set on a road, and
one the data has whose legs would stand on the rider's road is moved
back from it; a pylon is as tall and wide as its line's voltage
(`pylon_size`: slim at 63 kV, tall at 400; as ever where it is not
said). `power.rs` draws the distribution network: a medium line's
concrete poles, its three bare wires on insulators along a crossarm; a
low line's lower poles of concrete or wood, its one black twisted
cable, and the brackets that hook it to a wall, tight along it; a pole
the data put on the rider's road or its shoulder moved back from it,
one it put on another road to that road's side,
one it put in a house a hook on its wall (a medium line's beside it),
the wires sagging less where they would come too near the ground or a
roof they pass over. No wire goes through a house: where the data's
line runs into one lower than its cable (its walls and roof as
`route::building` draws them, `route::walls_of`), the cable goes round
it the shorter way along its walls, on hooks just under its eaves, over
the windows and never across one, an arm out of the wall where the
cable comes to the house and leaves it (`Houses`,
`spots_of`; the hook of one house in the next one's wall let go, the
cable going on along their fronts).

`bridge.rs` holds up the road where the route says it is on a bridge:
the deck's sides and underside (as thick as the importer reckoned),
parapets, piers never on a way nor in the middle of a stream, and an
abutment at each end, with, beside the road, the deck's face to what
lies beyond from the top of its footway into the ground (`ends`:
where the bank beyond is lower than the deck, nothing under the end of
the footway to see the water through); beyond an end where the road
still stands high
above the ground, the parapets go on along it on a wall down to the
ground (`approaches`); nothing is placed by the road there, and what
passes under (a stream, a towpath) is drawn under it. Another road's
bridge (a way with heights) gets a lighter one. Beyond a bridge's
end, its approach's wall is drawn in from the deck's parapet to the
edge of the road's shoulder over the one point the footway narrows
over (`approach_inner`): nothing between the two to see the bank
through. An old bridge
(`BridgeStyle::Arches`) is of masonry (`Masonry`): arches some 14 m
apart, as high as the ground under them leaves room for, between piers
of stone, walls up to its parapets, a ring of lighter stones round
each arch, its vaults under the road, its parapets and its approaches'
walls of stone. A bridge 30 m long or 8 m high has a sign on the right
before it, where the road is back near the ground (`poi.rs`,
`bridge_signs`): its name (else a viaduct or a bridge), its length and
its height. Every pier is known (`piers_of`): what goes on the water
keeps clear of them.

`tunnel.rs` draws the route's tunnels: the bore from mouth to mouth
(walls of stone up to a vault, sooty at its crown; its kerbs and
walkways are the road's), lamps under its crown lit day and night, and
at each mouth a portal of stone: the ground, one sheet of heights,
cannot go both over the bore and down to the road in front of it, so
the few triangles that would climb across the mouth are left out
(`Mouth::opens`) and the portal's block, with an apron at the road's
level, stands where they were; its top follows the ground, column by
column, and its back is open on the bore as its face is. In it, dark
as at night as the eyes get used to it: the sky's light shut out of
its shadows and its haze (crates/godot's `light.rs`, `shade`), the
bike's lamps and its own lamps' lights on (`night::Lighting`, `dark`).
No rain nor snow falls in it (`tunnel::under`), and nothing by the
road is placed in it.

`aqueduct.rs` draws a canal over a valley (`Route::aqueducts`, found
as the route is read): one bridge of masonry arches (`bridge.rs`' own,
told by `Vaults` where a pier may stand: never on a road under it) as
wide as the canal and its two towpaths, its water between two copings,
drawn as water. `outbuilding.rs` gives the barns, the sheds and the
garages near the road what is in their walls (they were blind): a
garage's door or a barn's gate on the wall towards the road, a loft's
shutter, small windows, one at least on any wall that is not short.
The houses' windows go on round a front that curves, a wall of two metres
after another, and on as many floors as its height makes likely.
`fittings.rs` hangs on the houses near it their gutters and the pipe down
from one, and stands their bins at the foot of one in five, off the road;
a door has its letter box.

`railway.rs` lays a
railway on a profile of its own, with no bump in it: the ground's
evened over hundreds of metres, along all the pieces the map cuts the
line in, and raised where the ground would come through it as much as
that takes and less and less over a hundred metres (`even`,
`short_of`), its bridges straight (`deck_of`: the data's come down to
the ground at their ends, or have a road's hump); it comes over as long
to a bridge's height and to the road it crosses: ballast,
sleepers near the route, rails, the masts and wires of an electrified
line (never on a road or a way; along the line as one, its pieces
joined end to end where the file cuts it, at a bridge among others, so
that its wires go on over the bridge), its bridges; where it crosses the
route's road on the level, at the road's height, with the crossing's
boards and a St Andrew's cross on each side. `camping.rs` fills a
campsite with its pitches, in rows along its longest side (a tent, a
family's tent, a caravan and its car, a camper van, a mobile home on
its deck), never on a house, a way, the water, a pool, the road nor
against a tree; fewer tents out of summer, none in winter.

`cemetery.rs` walls a
cemetery (a way that runs along its wall leaves it whole, one that
goes through it opens it; where its ground stands higher than the
wall's foot, the wall holds it up and still stands its height above
it), opens its gate in the middle of the side that runs along the
nearest road, puts a cross in its
middle and graves in rows in those near the route. `pavement.rs` draws
what a street has besides: on each side of a crossing, where there is a
pavement and no mouth, a dropped kerb (a hole cut in the bands of the
kerb and the pavement, `Dropped::clear`, and what fills it), its strip
to feel and its bollards; the covers of the sewers and the grates along
the kerbs, which nobody maps: placed by `dice`, never by a crossing.
`car_park.rs` paves the car parks up to the pavements and the aisles
beside them, each an even slab on ground made even for it
(`Route::level_of`: `rustine_world`'s `fine::level`), its side straight
down (a track stops at it, and is its aisle), and near the route paints their bays: in rows
of three at least, along the aisles that go through (`Way::parking`) or
backed against its sides, each with room before it to drive (`ROOM_M`)
that no other bay takes, as deep as there is room for, 3.5 m at least. A
short one-way street that runs along a car park is its aisle
(`rustine_world`'s `tidy::aisles`): no pavement nor dashes. Cars
stand in some of the bays (`park`), as many as each car park's number
says, whole within 60 m of the route's road and their shape alone
further, seldom in the disabled's. The trees
that stand in one grow in planted islands with a kerb, those that touch
made one, which the bays keep off; from eight bays on, the one nearest
to a house is for the disabled, a hatched way beside it; nothing of the
undergrowth grows in one, and nobody parks across it.

`lake.rs` is life on and by the water near the road (a body of water
of 2000 m² at least): ducks and swans (not at sea), rowing boats, and on still
water pedalos and windsurfers on a larger lake, going round rings that
keep off the bank; a fish that jumps now and then; anglers on a grassy
bank; on a beach (sand by the water) people on their towels, parasols
and swimmers, by day, dry and in summer only; at night a fire at the
back of the beach with people around it and a guitar. On a wide river
(water that flows, its line in the data's streams put end to end;
barges where it is 40 m wide over 2 km, boats over 1 km: a small
river that widens for a while has none):
barges up and down it keeping to their right, by day and in the
evening, a few moored at the bank clear of bridges, and in summer by
day motorboats and jet skis: each round a ring (`river_round`), up
one side and down the other, turning about in an arc, moved over
gently to pass between the piers of a bridge; nothing goes through
anything. At sea (water at the sea's level, 30 ha at least): sailing
yachts going round out from the shore, a motor yacht in summer, a
llaüt fishing, and boats at anchor in a cove near the road, all turned
the same way (`at_sea`). Along the pontoons and the quays within 400 m
(`moored_at_the_works`), boats moored here and there, nobody aboard: a
rowing boat, a small motorboat, at a long pontoon a sailing yacht, all
on the water and clear of the other works. The water is drawn apart from the ground
(`route::terrain_parts`) and shines (`crates/godot`'s `mesh::water`:
smooth, small waves of noise that drift, the sun glittering on them;
darker and dull at night; it reflects the sky's colours of the hour
and, where the video settings say, `Video::reflections`, its banks, the
bridges and the boats); where the sea meets a side of the world, it
goes on beyond it to the horizon (`route::sea_beyond`). What a season
keeps home is left out when the ride is made ready
(`Lake::in_season`), what the hour or the rain keeps home is hidden
(`Lake::shown`).

`roundabout.rs` draws a roundabout's island (a kerb, an apron of
setts, a mound of grass, short of the route's road where it goes
round closer); on it, as large as it is, a blue balise facing each
road that comes in, its chevron the way round, a bed of shrubs,
cypresses (olive trees in the south) or, on the largest now and then,
a sculpture of the game's own on its plinth (a wheel, stones, an arch)
and, where a road comes into its ring (the route's own
way in too, not the ring's pieces nor a road that only goes out), the
dashed line it gives way at across the lanes that come in and on its
right, a few metres before, a post with the triangles of a roundabout
ahead and of give way; no dashes in the middle of a ring, and none
across the mouth of a ring's piece where the route goes onto it.

`poi.rs` draws the points of interest: benches, picnic tables,
fountains, calvaries, statues, wash houses and war memorials
(`heritage.rs`; and the houses dug into the cliffs, the BD TOPO's
troglodytes, their front at the foot of the rock) where they stand (off the road, the ways, the houses
and the water, as much room around them as they take and clear of the trees, facing the road
when it is near); the signs a rider reads stand on the verge beyond
all that lies beside the road, never on a bridge nor in a stream (a
river's name across the road from one that runs along it), in front of the
fences and walls (never in a garden) and clear of the trunks (never
just behind a tree; `poi.rs`' `Around`), turned to the rider
who comes, their words `Lettering`s in their colour, none on another
and none wider than its board (`Lettering::wide_m`: the game shell
measures them with its font); a street's plate on the wall of the
house at its corner, along the street near the road, where one stands
there (`on_the_corner`), else on its post; along the outside of a
tight bend (`BEND_RADIUS_M`) of a road whose ground falls away beyond
it (the ravine's side, `falls_away`), blue balises with a white
chevron pointing the way it turns (France's J4, `bend_balise`);
on a climb (`climbs`: 3 km and 120 m at 3 % at least), a cyclist's
milestone a kilometre apart before its top, on the right: the col's
name when its sign stands there, how far the summit is, how steep the
next kilometre and how high this one; a café, a restaurant, a bar,
a bakery or a shop on the route's street has its front in the wall of
its house that faces the road (`shop.rs`: `fronts` says where each is,
clear of the others of its house, on the route's road or, where its
house has no wall there, on another street near it, up to three steps
over the pavement where the ground rises behind the wall; the post
offices, the pharmacies and the banks have theirs too): a frame of painted wood, its
name on the fascia (`Lettering`, written by the game shell), else what
it is (`shop.*` in the catalogues), an awning over some, over the
pavement, never over the road. The wall is open behind its panes
(`Hole`: `route::wall_beside` leaves it, and no window of the house is
there), onto a room as deep as the house and the ground allow, laid out
for its trade (`room`): its counter, its shelves, its tables, whoever
serves. The rooms are drawn as the churches' glass is, by day as all
else and from the evening under their own lamps (`World::stained`,
`stained_lit`), the panes apart, clear (`World::panes`). The ground is
paved from it to the pavement before it (`forecourt`); on it, a slate
for what serves, a grocer's crates and a florist's buckets where there
is room; and one that serves a terrace
where the pavement leaves room
beyond the strips beside the road (its people by day in fair weather,
but in winter).

`road_signs.rs` chooses and draws the signs of the highway code, which
`poi.rs` stands after the others (`highway_sign`: on the right of who
each speaks to, a few metres back where there is no room, none on a
bridge, in a tunnel, on a greenway nor where the route is a track): from
the ground itself, a crossing and a hump for both ways, a tight bend out
of the villages, give way, no entry and one way where roads open onto
the route's; from OpenStreetMap (`Route::road_signs`), the stops, the
speed limits, the traffic lights and the schools. At a junction with a
road of two lanes, which way the next town is and how far, and it is
true: the roads are followed from there, piece after piece, to the first
of `Route::places` they come to (`Network`). The log says how many of
each found room.

`wall.rs` puts up the walls: where one would stand on the pavement, the
verge or where cars park, just beyond them, and beside another way it
runs along (`Ways::intrusion`); open where a way goes through, stopped
at a railway, in water, in a house and on a bridge.

`pitch.rs` draws the courts and the pitches with their lines, a
court's net and fence, a pitch's goals; a town hall has France's flags
over its door. `pool.rs` draws the pools, level under their coping. `vines.rs` the
rows of the vineyards within 100 m of the road, each parcel's turned
its own way (by its shade), as the season has them, off the roads and
the ways. In the south a
house the Catastro dates has the windows of its floors and, old, often
bare stone.

`night.rs` says where the night's light comes from: a handful of
lights, none casting a shadow, moved to the nearest street lamps, lit
windows, a fire on a beach, cars and walkers' torches as the rider
goes, and the bike's
own lamps (the rear one brighter under the brakes). A light is never a
new material: lamps are shown or hidden. The street lamps
(`street_lamps`: every 30 m along a street, one side then the other,
at the kerb) stand on no asphalt: not on the route's road where it
comes by again, nor on a road that comes in.

`traffic.rs` drives the cars: the other roads are a network (ends that
meet are a junction, an end by the rider's road a turning onto it),
each road driven as fast as cars go there on average where the file
says (`Way::speed` and the route's `speeds`, km/h: the BD TOPO's
`vitesse_moyenne_vl`, OpenStreetMap's `maxspeed` in Spain), and
a car on the rider's road follows the rules at the top of that file
(`manners`, tested; with riders together, for the one nearest to it,
and giving way to all): it gives way at a turning, keeps to the half of
the road the rider is not on, never overtakes into a car that comes
(one that goes by indicates: its left as it pulls out, its right as it
comes back, `Car::indicates`),
and is never run into from behind; on a single lane it pulls over
onto the verge and waits for the rider to go by, and does not overtake
at all; and it drives onto the rider's road only where that is a road
for cars long enough to drive and turn about on (asphalt, and none of
the route's greenways, `Route::greenway`). A change there keeps those
true.

`vehicles.rs` is what drives and is parked: cars of seven kinds (a
small car, a hatchback, a saloon, an estate, an SUV, a sports coupé, a
van) and two-wheelers of three (a roadster, a sports bike, a scooter),
as common as each is on the roads (`Vehicle::of`; a barge or a car
park has cars only, `car_of`). A car's body is shaped by its sections
along it (`Shape`), its glass set in its frame, its wheels with their
rims under their arches, its lamps, grille, bumpers, plates, mirrors,
door lines and handles, wipers; what some have (roof rails, a spoiler,
a sunroof, fog lamps, a ladder rack). A two-wheeler has its fork,
frame, engine, brakes, chain, tank or body, seat and exhaust, and when
it rides its rider in a helmet; parked, it leans on its stand. None is
wider than a car may be where it parks and where it passes a rider
(`life::CAR_HALF_M`, tested). Each driven vehicle's lamps shine from
where they are on it (`lamps_of`, `Vehicle::headlight`), its
indicators, amber on every body, flash where a car says
(`indicators_of`; `VEHICLES=dir cargo test -p rustine-game
vehicles_to_look_at -- --ignored` writes each vehicle's triangles, to
look at them outside the game), and a
two-wheeler leans into its bends as fast as it rides them
(`crates/godot`'s `traffic.rs`).
