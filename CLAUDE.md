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
  repository, to check ours is fine). A file says who made it
  (`fit::Maker`): Rustine, but the one a player imports into Garmin
  Connect says an Edge 830, as Garmin counts no independent maker's ride
  in a training load (the owner's choice of 2026-11-18). `fec.rs` is
  FE-C over Bluetooth (Tacx's service: ANT+'s Fitness Equipment pages in
  ANT messages), written from the public descriptions (openant,
  GoldenCheetah's, the community's), never from the ANT+ documents
  behind Garmin's adopter agreement.
- `crates/hub`: Bluetooth LE through btleplug (BlueZ on Linux, WinRT on
  Windows), tokio, and the `rustine-hub` CLI. `feed.rs` is what the game
  sees of the devices (a trainer's FTMS Feature read once connected: it
  holds a power asked, `Event::HoldsPower`; a cadence counted from the
  power service's crank, else the speed and cadence service's, else as
  the trainer says it); `control.rs` drives a trainer from what the game
  wishes (`Plan` decides what to write and when, tested without
  Bluetooth: a road, a gear, or a power to hold, ERG, within what the
  trainer says it holds and 1500 W, no road nor gear meanwhile and both
  at once after), with Zwift's protocol, FTMS, FTMS by resistance levels
  on a machine that takes no road (an exercise bike: the Domyos EB140 B;
  `Protocol::Levels`, the grade made a level, `level_share`, within the
  levels it says, 1 to 15 where it says none, on one byte where it
  refuses two, `Event::Resistance`; control asked again, every 3 s at
  most, where the machine says it took it back), or FE-C over Bluetooth where there
  is no FTMS (`DeviceKind::FecTrainer`, `Protocol::Fec`: Van Rysel's
  first D500, older Tacx; what it can do asked once it is driven, a flat
  road when it is handed back). FE-C, levels and the estimated power are
  on trial until tried on a bike (`feed::Options::trials`, the settings'
  `config::Trainer::trials`, unticked at first, from the next start;
  `rustine-hub trainer` has them): unticked, the game does exactly what
  it did before them (an FE-C trainer read as a power meter, nothing
  more read nor written); `erg.rs`'s `Guard` keeps a power held from stalling the
  legs (asked from 50 rpm, let go under 45 for 2 s until 65, a big rise
  over 3 s, or, `at_once`, only from the road); `rustine-hub trainer`
  goes through the same feed. A device
  that says nothing for 5 s is asked whether it is still connected
  (WinRT never ends the notifications of a device that is gone, which
  then stayed "connected" and was never connected again); a heart rate
  monitor silent for 15 s is subscribed to again, then let go
  (`Event::Silent`).
- `crates/sim`: physics shared by client and server. No I/O.
- `crates/workout`: structured training sessions (`rustine_workout`), no
  I/O: a session's parts (`model.rs`: steps and repeats of them, targets
  in thousandths of the FTP, a ramp's from one to the other, all out on
  a floor, or free, whole seconds, a range of cadence), the game's own
  (`catalogue.rs`: written from published protocols, Seiler's 4 × 8,
  Rønnestad's 30/15, Tabata's…, each with a key that never changes and
  a version a server judges a ride on; never a session copied from
  another game), and how a ride follows one (`run.rs`'s `Runner`: the
  ride's seconds held against it, its clock going on only while the
  rider pushes, a few seconds freewheeling counted once the pedals turn
  again; each second of an effort in its band or not, under it fine
  elsewhere, an all-out step judged on its mean; the seconds the trainer
  held the power, ERG, counted apart and judged as the others; a score
  out of 100 and a line for each part), and the plans (`plans.rs`: weeks
  of the catalogue's sessions and the FTP test, each plan with a key and
  a version; `schedule` suggests each item still to do on the next of the
  rider's days, in their order, never a hard one the day after another,
  in whole days of the rider's time); `zwo.rs` reads a `.zwo` file
  (Zwift's format, as the community describes it: never a session of
  Zwift's) into a session, what it does not know let go and counted. The
  ramp test is in the catalogue (`RAMP_TEST`: a minute at a time, 6 % of
  the FTP harder each; the FTP 75 % of the best minute). `road.rs` is a
  session's own road: its grade every few metres, from the intensity
  asked smoothed over a minute and a half (a gentle descent at an easy
  one, 8 % at the hardest; short repeats one climb), flat over the last
  seconds of a long effort, laid along by the game's physics at what is
  asked, so that its top falls where the effort ends (tested), a fifth
  more road after (in floats: nobody judges it). All of it in whole numbers: a server that runs
  it again on a ride's samples (`WorkoutRun::replay`) finds what the
  game found, to the last figure (tested).
- `crates/i18n`: the languages (French, English, German) and the
  catalogues of texts: TOML, dotted keys, `{name}` values, `one`/`other`
  forms for a number. No I/O; the game and the server embed their own
  catalogues (`crates/game/locales/`, `crates/server/locales/`). The
  countries' names (`[countries]` of the game's catalogues, the codes in
  `rustine_net::countries` and `crates/game/src/countries.rs`) are the
  Unicode CLDR's, written by `scripts/make-countries.py` (on the box,
  Babel): never by hand; their licence goes with the notices.
- `crates/world`: routes (a real road, its relief and its landscape): the
  file format and what reads it, no I/O and no engine. One is made in
  code: `listenbourg.rs`, the Col du Lurenberg, in Listenbourg beside the
  velodrome, a road that only climbs (25 km at a steady 5 %, but for the
  village at its foot) up a mountainside in traverses and hairpins, the
  ground made to the road's heights and benched under it as the importer
  benches it (tested: the grade, no descent, no ground over the road); the
  same file every time, its `VERSION` changed with what it makes (and
  pinned to the byte by a test: what else is made of its pieces leaves
  it be). `corridor.rs` makes the road of a session (from
  `rustine_workout::road`'s grades) in the mountains of Listenbourg: a
  valley winding northwards that never turns back (its heading within
  60° of north, so it never comes near itself), the ground at a latitude
  as high as the road there and its sides rising from it, benched and
  carved under the road as the col's; meadows, conifers (larches among
  the firs, `tree_species`), scrub, rock; a lake of a glacier's where the
  road runs flat (its water's tint 2, turquoise), ice up high (a rock's
  tint 1), snow above the file's `snowline` (`Route::snowline`, summer's,
  lower the rest of the year: `route.rs`' `cell_color`), each land its
  own (`Land`: `VALLEY` for a session's road, `FIRN` for the Col du
  Firn, a route of Listenbourg's from the village of Lärchenwald up to
  the Firnenhorn's glacier, 15.9 km and some 1 060 m, a flat by its lake
  at the seventh kilometre, the same file every time, `FIRN_VERSION`;
  `ERG`, a desert, `Land::desert`: dunes along the wind, a gentle side
  and a steep one in shade, the reg by the road, tables of red sandstone
  with flat tops, an oasis' pool, date palms and houses of earth under
  roof terraces, its climate `desert`, its normals its own; for the
  Grand Erg, from the oasis of Palmenau across the dunes and up a valley
  into the last of the Tables de Rotfels, 28.3 km, `grand_erg`,
  `ERG_VERSION`; `VOLCANO`, a volcano, `Terrain::Volcano`: its flank as
  high, so far from its crater, as the road is there (so that the road
  lies on it), cones of cinders and their craters, a flow of lava
  poured from some, ash, old flows, vines by the village, maritime
  pines, houses of basalt, a crater at the road's end with a lava lake
  in it, shallow, the road's last metres on a spur over it, fumaroles
  (`vents`, `Route::vents`); for the Glutberg, from Aschenbach to its
  crater, 19.8 km and some 1 090 m, `le_glutberg`, `GLUT_VERSION`;
  `CITY`, a city, `Terrain::City`: flat, avenues along the road and
  streets across it (`roads`, streets with their traffic), its blocks
  paved (a garden's tint 1, `tower.rs`' `PLAZA`) or parks, towers of
  glass on them (the file's `towers`, `Route::towers`, `GlassTower`),
  none on a street nor within 40 m of the road, the road on a skyway
  over it all (a bridge of style `skyway`, `BridgeStyle::Skyway`: no
  bench under it), onto the roof of a last tower, at night (the file's
  `hour`, `Route::hour`: a ride starts at it unless the player unticks
  `Ambiance::route_hour`); for the Voie céleste,
  across Lumenstadt to the Tour Lumen, 22 km, `la_voie_celeste`,
  `LUMEN_VERSION`); a file that says `session` (`Route::session`):
  ridden alone, no board, no climb timed, no stars. A volcano's ground (rock's tints 4 to 6,
  basalt, lava, old flows; sand's 4 and 5, ash and cinders, whatever
  the climate: `lava.rs`) is drawn in its colours; its lava apart, a
  little above the ground, glowing (crates/godot's `mesh::lava_at`: by
  day under the glow's threshold, or so large a lake tints the whole
  picture), its light at night with the fires (`night.rs`); its boulders
  of basalt, none on the lava; its fumaroles smoke day and night, seen
  from further off (`smoke::plumes`' `vents`). A city's towers
  (`tower.rs`): boxes of glass in a look of their own, spandrels every
  other floor, a tall one stepping back, a plant room on the roof, their
  offices lit in strips from the evening (with the windows, `glowing`),
  some ringed in neon under their roof; a skyway (`bridge.rs`): white
  sides, parapets of glass, one slim column a pier, neon along its
  parapets (cyan on the left, magenta on the right) and its deck lit at
  night (`bridge::neon`); the neon, glowing day and night, drawn as the
  lava is (`World::neon`, crates/godot's `mesh::neon_at`); nothing grows
  on a city's paving. A desert (`Climate::Desert`,
  read as temperate by an older game) has its sand and sandstone by their
  tints (`route.rs`' `desert_ground`), a warm haze (`Daylight::tinted`),
  red rocks and no flowers (`undergrowth.rs`), and its date palms
  (`Species::DatePalm`, `trees_in`'s `palm`). The
  other route files are
  made by `scripts/import-route.py` from a GPX track and public data (one
  class per country, `France` and `Spain`, hands the same things to a
  common pipeline: a change to the pipeline must leave a French route
  byte for byte as it was, unless it is meant to change it.
  `scripts/tests/` holds that: the importer is run on a village that does
  not exist, built as France's data would describe it, and has to write
  the route kept there again; `scripts/route-diff.py` says what a change
  moved in a real route). Where the track goes out and back on itself (a
  few tens of metres the wrong way and back; a hairpin's legs go
  opposite ways and are kept), the route goes straight on. Where it
  comes by again along the same street, its stretches are as high as
  each other there (`one_road`: each was smoothed along its own way), and
  what is left of a road running beside it (the other carriageway of a
  dual road, short and within 12 m all along, `only_beside`) is let go,
  not drawn as a stub of road in the grass. A bridge is
  decided whole, from bank to bank,
  over something well below its ends (over a stream in a pipe it is a
  road); its deck is the surface model's where that sees it, else as high
  as clears what it crosses (`deck_of`), and the road is moved near its
  ends to meet it gently (a route that starts or ends on one has its
  deck as high there as at its other end, and what of it goes on beyond
  is drawn, at that level); a tunnel is never taken for a bridge. A
  bridge says what it is (`Bridge`: `style`, `name`, `high`): its name
  and whether it is of masonry arches as OpenStreetMap says (in Spain
  on its road; in France its bridges, fetched once, `osm-bridges.json`),
  or its name (a footbridge is a light one, a viaduct of stone), else one
  of a lane or a path (the BD TOPO's importance 5 or 6) or of stones or
  earth, 12 m long and 3 m high at least, is an old one, of stone. Where the route goes through a tunnel the data have, one the
  ground stands 8 m or more over (above the line from the ground at one
  end to the ground at the other; less, a road that dips under a
  crossing, is taken at the ground's height as ever), the road goes on
  that line under the hill left as it is, which is raised over the bore
  where it would come into it (`TUNNEL_OVER_M`); the file says where
  (`tunnels`, `Tunnel`), and what stands on the ground knows the road is
  not there, nor beyond the tunnel's first point (the importer's
  `off_the_line`, crates/world's `Line`): no bench, verge, bank or fine
  ground moved to the road, no tree, house, way or stream moved or cut
  over it, no street, no crossing on the level, no sign in it
  (`build(tunnel=True)`, kept as `village-tunnel.route.json`); before
  each mouth, its cutting, the ground no higher than the road for 12 m
  as wide as its portal, right up to it (the cutting wins over the
  ground raised over the bore: a node a metre before the portal is the
  cutting's). What the
  data do not say: a road of the BD TOPO has its own heights, smooth
  (their bias against the relief taken out), where the relief, which
  knows nothing of a tunnel and leaves a bridge out, rises and falls;
  where it stands 8 m or more over them, the LiDAR's ground agreeing,
  the road goes through a tunnel, where it lies 5 m or more under them
  and the surface model sees something at their level, over a bridge at
  those heights, 300 m long at most; never where the data's heights
  leap (steeper than 8 %: they are wrong there, not a bridge)
  (`build(unsaid_=True)`); the data's road through such a tunnel, on
  the ground in the data, is the route there and is not drawn over the
  hill. A
  motorway never crosses a road on the level: where the route meets one
  (`Type autoroutier`, OSM's `motorway`; not their slip roads, which
  meet roundabouts on the level) that is neither in a tunnel nor on a
  bridge the ground dips under, the route goes under it in a cutting,
  4.5 m under a deck of 1 m (the deck as high as the surface model sees
  it where the data say it is a bridge), and the motorway keeps its level
  on a deck over the cutting, whose piers the game never sets on the
  route's road (`scripts/tests`' other village, `build(motorway=True)`).
  Nor does a railway on an embankment the data put on the ground (the
  ground along it 2 m or more above the road where it crosses it; in
  Spain the street goes through a tunnel under it): the route goes under
  it the same way, the railway on a deck (`build(embankment_=True)`). Every
  cell of water lies level, the bank sloping down to it; water that flows
  (a river, a canal) has the tint 1, a lake, a pond or the sea 0 (a
  game draws a stream's line only where it is no water). A
  foreshore (the BD TOPO's `zone_d_estran`) is sand where it is sand or
  shingle, rock where it is rock; a
  bathing place (the BD TOPO's `Baignade surveillée`, often a square of
  a few metres around a point: then what lies within 22 m of it) is a
  beach where it is not water; in Spain OpenStreetMap's beaches. The
  points of interest by the road come from OpenStreetMap in both
  countries (`pois`: benches, picnic tables, drinking water within 120 m,
  cafés, restaurants, bars, bakeries and shops within 70 m, with their
  names and a shop's trade, `grocery`, `butcher`, `fashion`, `flowers`,
  `books` or `beauty` from its kind of shop; `rustine_world::Poi`, a kind
  a game does not know is let go),
  and a route that has some credits it in its `sources`. So do the small
  things of a village within 150 m (the BD TOPO's calvaries, statues
  of the Virgin, which it files as crosses, wash houses and fountains,
  the towers of transformers, the town halls;
  OpenStreetMap's war memorials and wash houses: one both have is kept
  once) and what a rider reads by the road, on its right (a pass's sign,
  its name and height; the road's kilometre markers, the BD TOPO's
  points de repère of the road the route is on; a cycle route's sign
  where the route follows one, its number from the BD TOPO's
  itineraries, every 2 km). The outdoor pools near the route
  (`pools`: the Catastro's, the BD TOPO's public ones, OpenStreetMap's
  in French gardens) and the walls (`walls`, `Wall`: the BD TOPO's, in
  Spain OpenStreetMap's; `retaining` holds the ground up), cut where
  they would stand on the route's carriageway; no tree stands in either.
  The BD TOPO's tennis courts and football pitches within 300 m
  (`pitches`, `Pitch`), its greenhouses and silos (building kinds 7
  and 8, which older games draw as houses), its forts, blockhouses and
  casemates (kind 9, of concrete, low and blind), its wind turbines and
  lighthouses (landmarks `wind_turbine`, its height its hub's, and
  `lighthouse`; a turbine's rotor turns, `turbines.rs`, all a route's
  facing the west-south-west). The roundabouts within
  300 m (`roundabouts`, `Roundabout`: the BD TOPO's `Rond-point`,
  OpenStreetMap's `junction=roundabout`; pieces of ring that share their
  ends, going all round a middle): each its middle, the radius of its
  ring's middle line and its width; the route's line, which smoothing
  cuts across a ring it goes round, goes round on its middle line and
  comes onto it gently (`round_the_rings`; `build(roundabout=True)`).
  What OpenStreetMap adds is fetched once (`osm-extras.json`); when it
  does not answer, the route goes without and the next import asks
  again. So is what it paints on the road and sets beside it
  (`osm-markings.json`): the marked crossings, the speed tables and humps
  on the route's road (`markings`, `Marking`: along it, painted by
  `route.rs`' `markings`, a zebra's stripes along the road, a table's
  teeth where its ramps rise), the bus stops (a shelter where it says),
  fire hydrants and post boxes within 25 m (`pois`; a hydrant stands on
  the grass just beyond the pavement, else on it against what stands at
  its back, never in a garden, `poi.rs`), and in Spain the
  kilometre markers of the route's road. Where the route comes into a
  town or a village of the BD TOPO that bears its commune's name, and
  where it leaves it, its sign by the road (`town`, `town_end`: white
  bordered in red, barred on the way out). Where it crosses a named
  stream or river (the BD TOPO's, OpenStreetMap's in Spain), its name on
  a blue sign before it (`river`; 30 m before the bridge over it); where
  a named street opens onto it in a village, its name on a blue plate at
  its corner (`street`, the BAN's names); the BD TOPO's ruins are broken
  walls (`Wall::ruin`: low and high, gaps, mossy). Where it comes into a
  regional or a national park (the BD TOPO's `parc_ou_reserve`, 400 m in
  it at least, not where it starts), the park's sign, brown (`park`). What
  is built at the water within 300 m (`waterworks`, `Waterwork`: the BD
  TOPO's quays, pontoons, groynes, jetties, slipways and weirs, by the
  `nature_detaillee` of its `Quai` and `Barrage`; in Spain
  OpenStreetMap's piers, breakwaters and weirs, fetched once,
  `osm-water.json`), cut where it would stand on the route's
  carriageway; no tree stands on it, and no boat, swimmer nor towel
  (`Route::by_the_works`); `waterworks.rs` draws it. OpenStreetMap's fences
  within 150 m (`fences`, `Fence`: wire where its kind is not said,
  rails, pickets, railings, panels; fetched once, `osm-fences.json`), cut
  where they would stand on the route's carriageway; `wall.rs` puts them
  up as it does the walls, and the game puts no paddock fence of its own
  where a real one runs. The power lines say their voltage, kV (`wire_kv`,
  beside `wires`: the BD TOPO's 63 to 400 kV, OpenStreetMap's in Spain,
  where a line under 45 kV is the distribution network's). That network
  near the road (`power`, `PowerLine`: within 400 m a medium voltage
  line, 250 m a low one) is Enedis's in France (its overhead HTA and BT
  lines under the Licence Ouverte 2.0, its poles under the ODbL, credited
  with their dates; fetched once, `enedis.json`) and OpenStreetMap's minor
  lines and poles in Spain (`osm-power.json`), each line written as its
  supports: a pole where the data have one, a hook on a house's wall
  where a low line runs along it (`walls`), else a pole at each point of
  a medium line and where a low one turns, and more on a span longer than
  they stand apart (none on the route's road). In Catalonia, the ICGC's Topografia
  territorial (CC BY 4.0; a GeoPackage of ten gigabytes the importer reads
  where it lies on the machine, `ICGC_TOPOGRAPHY`, and does not download,
  what of it is near the route kept in the cache, `icgc-topography.json`)
  gives the walls in place of OpenStreetMap's, the retaining walls, the
  top edges of the terraces' banks within 200 m (dry-stone walls holding
  the ground up), wire fences and hedges. In Spain a building whose parts have not all as many floors is
  one building per part with floors, and its style says its floors and
  the year it was built (the Catastro's); its roof's colour is the
  PNOA's orthophotos', put right as in France. Railways in
  service and cemeteries come from the BD TOPO (OpenStreetMap in Spain),
  and so do the campsites within 300 m (`campsites`; in Spain fetched
  once, `osm-camps.json`). The car parks within 300 m (`car_parks`):
  OpenStreetMap's in the open (on the surface or beside the street, not
  underground nor in a building; fetched once, `osm-parkings.json`), and
  in France the BD TOPO's equipements de transport of nature "Parking"
  where it draws one (the many it marks with a square of 25 m² are let
  go), one both have kept once; a road of the data that runs mostly in
  one is its aisle (`Way::parking`: no street, drawn as its asphalt, with
  nothing beside it, no line down its middle, its bank paved where it
  stands above the car park). Where the route runs on a greenway, a cycle
  path or a track no car takes (the BD TOPO's access and kind of way,
  OpenStreetMap's `highway` and `motor_vehicle`), 200 m at least, the file
  says so (`greenways`).
  Within 60 m of the road in France, and in Catalonia (the ICGC's
  surface less its ground, its LiDAR of 2021 to 2023 read from its
  cloud-optimised GeoTIFFs, `Cog`, CC BY 4.0: pines where France has
  conifers, the olives kept), the trees are those the LiDAR HD
  saw (its height of what stands on the ground, a metre a pixel, in
  squares of 250 m in the cache's `lidar/`): a crown each, 4 m up at
  least, never on a roof, a deck, a pylon nor a steeple; hedges keep
  their bushes and orchards their fruit trees, and where it has not
  flown the trees are as they were; and where the road runs below the
  ground beside it (a sunken lane, a road cut into a hillside: the
  LiDAR's ground, `lidar/mnt-…`, a metre or more above the road a few
  metres beyond its shoulder, 30 m on at least), that side of the grid
  is not benched: the ground rises from the verge to its own height
  within some ten metres (the grid's cells allow no closer; the relief's
  pixels of 5 m blurred those banks, and the bench levelled them);
  `build(sunken=True)` is the village whose single lane is one. Where
  the forests' maps name what grows in a wood (the BD Forêt's species in
  France, the Mapa Forestal de España's, MITECO, CC BY 4.0, in Spain), its
  trees are of that species, in its shares (`tree_species`, beside
  `trees`; `Species` in `crates/world`): a conifer of a wood of conifers
  whatever a mixed wood's dice said, and the game draws each as it grows
  (`route.rs`' `trees_in`: a poplar tall and narrow, an oak wide, a
  beech's grey bark, a Scots pine's crown high on its orange trunk, an
  Aleppo pine leaning, a cork oak's red foot, the evergreen oaks green in
  winter, a larch gold then bare; a tree whose species is not said is
  drawn as ever); a poplar plantation near the road (300 m) has its trees
  in rows 7 m apart along its longest side. Within
  50 m of the road the ground is finer (`grid.fine`, `crates/world`'s
  `fine.rs`; a game that does not read it has the grid's): the cells
  cut in squares of 2.5 m (within 25 m) or 5 m, at the height of the
  LiDAR's ground (in Spain, where none is served, all in squares of 5 m
  at the relief's: no bench beside a mountain road), and so are those a
  car park lies in, however far, in its finest squares: its ground as it
  is paved, which cells of 10 m blur into a slope its aisles stand
  above; moved near the road by as much as the route's road
  was against the LiDAR's (1.5 m at most, so that what lay level with
  the road still does); a node on a side shared with a cell not cut
  (water, not flown) is the grid's, the middle of one shared by a cell
  of 2.5 m and one of 5 m lies between its ends, so the ground has no
  crack (made sure again when it is read, `seal`). Reading a route puts
  that ground under the road and all beside it (`fine::carve`), between
  its nodes too: where a square's triangle would rise across them, its
  nodes come down, those under the asphalt and the shoulder by a metre
  at most, then the foot of the bank beside, never under the road (the
  strip where cars park counts only in front of houses, where they
  park); what
  stands on the ground stands on it (`Grid::height`), and `route.rs`
  draws each square (`fine_cell`), a corner another field takes cut
  along the same line as in a cell of the grid's;
  what a cache made before a source knew of something lacks is fetched
  apart (`fetch_more`);
  In France a building's style comes with it (`styles`, a list beside
  `buildings`: walls and roof materials, floors, year, how high its
  roof rises: five numbers, which games 0.30 read and no more; and in
  `roofs`, a list of its own, the colour of its roof as the IGN's
  orthophotos show it, put right; and in `roof_shapes`, near the road,
  its shape as the LiDAR HD saw it, in the frame the game builds the
  house in: flat, two slopes the long way or across, hipped, a lean-to
  left unknown; `Style` in `crates/world`); the game colours
  its walls by what they are made of and its roof as it was seen (else
  by its material), gives it its real roof (flat, two
  slopes, or hipped on a recent house; one with wings whose roof slopes
  rises from every wall, `hipped`), as many rows of windows as it
  has floors (none whose sill the ground in front of it, or the street's
  pavement, would cover: a house stands on the lowest of its ground,
  and on a slope shows four fifths of its height at least on its
  uphill side, its downhill side a basement more, `standing`;
  a low one of a floor, lower and shorter windows),
  windows of its era, and a chimney if it is old. A building
  nothing is known of is drawn as it always was. A church's or a
  chapel's windows are lancets of stained glass (`stained_glass`), one in
  every bay between its buttresses and on every side of its apse: deep
  glass in its lead, a border, a ground of small pieces and on it a
  saint under a gable, or now and then a cyclist in a medallion of sky;
  drawn apart from the world (`World::stained`), lit by the day, and at
  night instead lit from behind in their colours (`World::stained_lit`,
  crates/godot's `mesh::backlit`, not so bright that the tone mapping
  washes them out to pastels); a steeple (`steeple.rs`) rises above its
  nave, a clock on each face of its tower (their hands at the world's
  hour, drawn again every tenth of a minute, crates/godot's `clocks.rs`;
  their faces lit at night, a warm white, `DIAL_LIT`) and an iron cross
  on its spire.
  `crates/game`'s `route.rs` builds their world and `ride.rs` rides them
  (the slope goes to the physics). What the menus show of a route is its
  `Overview` (`Route::overview` reads the road and passes the rest over:
  its profile, its line seen from above, its steepest climb, what is off
  the asphalt), read on a thread by `crates/game`'s `overview.rs`, which
  also tells how long it takes at 2.5 W/kg
  (`rustine_sim::Rider::steady_speed_mps`) and whether it is a road or a
  gravel route (`Ground`: a fifth of it off the asphalt; a list knows
  it from `Summary::unpaved`, a server's route once its overview is
  read). `crates/game`'s `map.rs` fits a route's line in a square (north
  up), for the menus and the HUD's map. A route made from someone's
  track is personal data: never in the repository, nor in a test (but
  the simplified line and profile on its poster, see Conventions).
  Reading a route also puts right what a file says that is not to be
  drawn as said (trees on a way, in water or in a house, `tidy.rs`, the
  importer keeping them off the same; side roads that
  stop short of the road, `junction.rs`: carried on to it straight, or
  the shortest way when straight on runs beside it; one that ends on its
  shoulder or its pavement whatever it joins, which is where two streets
  meet the route's; the ways that all start a few metres off the
  route's line, where it cuts a corner the data turn sharply, the
  shortest way: none is left without its mouth, and no pavement runs
  across a street), and works out what everything
  placed along the road goes by: what kind of road it is and how wide
  (`Profile`, said by the file or two lanes), where another way opens
  onto it (`Mouth`: as much of the edge as its band takes beside the
  road, more than its middle says where it comes in aslant; on each
  stretch of a street the route rides twice; across the start of a
  loop), and the strips beside it (`Route::beside`: one for a
  car to pull over on a single lane, one for people, one for parked cars,
  which share no ground). Where the route comes by again (back along the
  same street, onto it from another), what lies beside one stretch of its
  road (verge, kerb, pavement, bank, lines) stops at the other's asphalt,
  a pavement in a kerb down to it (`route::Again`); and the corners of
  pavement a mouth leaves lie on neither the road nor a way that comes in
  there. Where a road of asphalt comes into the route's street, alone
  and no more than some 60° aslant, the
  street's kerb and pavement go on past its mouth (`paved_past`), cut
  where its band comes in (on its own side of the road only), and go
  round into its edges (`route::Rounded`: an arc as round as keeps it
  within the pavement's width, 3 m at most, where each edge of the way
  meets the route's edge as it is drawn: in a bend, one before it and
  the other after, `mouth_edge`), the corner they leave asphalt; a
  street's pavement joins the route's. Ways that end together get a
  patch of the widest's ground (`patches`), but not on the route's road,
  whose mouths join them to it.
  Where several come in together on the same side (their stretches of
  the edge overlap), all roads of asphalt across it, the ground from the
  edge to where each one's band starts is a small square of asphalt
  (`route::Square`, the convex shape that holds them), the route's
  pavement stopping at it, and only its two outer corners round (`Past`).
  On a bridge (`Route::bridges`, `on_bridge`) the
  road has a kerb and a footway up to a parapet (`deck_half_width_at`),
  nowhere to park nor to pull over, no tree near it, and nothing opens
  onto it; in a tunnel (`Route::tunnels`, `in_tunnel`), a kerb and a
  walkway up to its wall (`bore_half_width_at`), and nothing on the
  ground is near it (`Line`). Under a bridge, the fine ground is not
  put under the road but where it would rise through the deck, at its
  ends. A route may say where its railways run (`Railway`: tracks,
  electrified, heights on a bridge; `Rails` keeps trees, fields and
  animals off them, `Route::by_a_railway`) and its cemeteries' outlines.
  A way says what it is made of where its kind does not (`Way::surface`:
  a track of stones, as wide as the route's road of stones, a path of
  asphalt), and is drawn as the route's road made of the same
  (`route::way_color`, a track's grass in its middle).
  A new thing a file may say is optional, and a
  file that does not say it is read, drawn and ridden exactly as before.
- `crates/net`: API types and the rules both sides enforce (user names,
  passwords, versions, the countries a rider may say they are from:
  `countries.rs`, ISO 3166-1 and `XK`). No I/O. The server answers in
  English with an `ErrorCode`; the client words the code in its language.
  The API only grows:
  new fields are optional (`#[serde(default)]`), because a game meets a
  newer server before it updates. `activity.rs` is a ride: its samples, a
  column each, one value a second, what they add up to (worked out by the
  server, never taken from a game) and what makes them a ride; the
  session it followed, as ridden (`NewActivity::workout`) and as the
  server judged it again on the samples (`SessionResult::judge`: one the
  catalogue does not hold as sent, the rider's own, without its key).
  `fitness.rs` is what a rider's rides say of them (`Bests`: the best
  power over durations from 5 s to an hour, on a trainer only, and the
  highest heart rate held 5 s, its first minute left out; worked out by
  whoever holds the samples) and their FTP and highest heart rate: an
  effort of 8 to 60 minutes at `p` watts says an FTP of
  `p × (t / 1 h)^0.0467` (95 % of twenty minutes, 91 % of eight), and
  what the rides say is offered, never taken (`Fitness::of`: a rise as
  soon as a ride shows it, a fall only from three hard rides, the heart
  at 93 % of its highest, against an FTP six weeks old; an offer
  declined comes again a month later, or further).
- `crates/vault`: the keys of what is kept sealed (`rustine_vault`): a
  versioned envelope (XChaCha20-Poly1305), keys derived and tags (HKDF,
  HMAC-SHA256), and in `password.rs` what a password gives (Argon2id with
  the account's salt: a proof the server keeps a hash of, a key it never
  sees; a data key wrapped by it and by a recovery key). No I/O and
  nothing drawn at random (the caller gives it); it builds for
  WebAssembly. Secrets are zeroized and their `Debug` says nothing.
- `crates/vault-wasm`: `password.rs` for the website's pages,
  `crates/server/web/vault.wasm`, made by `scripts/make-vault-wasm.sh`
  and committed (again after a change to `crates/vault`: a test of the
  server runs the file against the game's code with wasmi, and fails on a
  stale one). Its exports take pointers into its memory: with
  `crates/godot`, the only crate where `unsafe` is allowed, on those
  exports only (the owner's choice of 2026-11-22).
- `crates/server`: axum + SQLite (rusqlite, bundled) + Argon2. No secret
  is ever logged, at any level: every server of a test logs at `trace`
  and fails on a secret it saw go by (`testutil.rs`: a field that carries
  a new kind of secret goes into its `SECRET_FIELDS`), and what a
  dependency dumps of the bytes it exchanges is held down whatever
  `RUST_LOG` says (`quiet` in `main.rs`, the game's `logfile::QUIET`;
  `docs/security.md`, "Logs"). Session
  tokens are stored as SHA-256 hashes; the first account needs the one-time
  setup code printed in the log. A password is proven, never sent, where
  the server says `sign_in` 2 (`rustine_net::proof`, `docs/security.md`):
  the game or the page stretches it with the account's salt, the server
  keeps a hash of the proof; an account made before gets its keys at a
  game's sign-in (after its second factor), and older games are then told
  to update; a game that saw it never sends that password again
  (`crates/game`'s `proven.rs`, `trust.rs`). It also serves the website from
  `crates/server/web/` (built into the binary; no inline script or style,
  the content security policy forbids them), `/download/` and `/healthz`.
  Behind its pages, hills under a sky that turns from day to night with
  cyclists riding along them (`sky.svg`, written by `scripts/make-sky.py`,
  animated by SVG alone), still (`hero.svg`) for a reader who asks for
  less motion; the home page's opening and closing pictures are the
  owner's photos from the game's photo mode (`img/`, each also twice as
  large), and its routes are shown by their travel posters in the
  reader's language (`img/affiches/<lang>/`), in a row
  drawn in a random order that chevrons scroll sideways (`index.js`); so
  is its FTP section, the Col du Lurenberg's three posters (its map, the
  test, the col); a poster clicked opens large over the page darkened
  (a link to its large picture where scripts do not run); all made from
  `assets/posters/` (its README).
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
  only this site's own pages can use (`extract.rs`). The mails (`mail.rs`),
  in the reader's language, are plain text and the same in HTML in the
  website's colours with its logo, its message on paper between the
  website's hills (`assets/mail-logo.png`, `mail-sky.png` above it and
  `mail-hills.png` under it, made by `scripts/make-icons.sh`:
  pictures above and under, never behind, which many mail readers do not
  show, Outlook on the web among them), what people typed escaped, a
  version's name in bold in the HTML of the mail that tells what is new;
  each has its own `Message-ID`. Web pages put what people typed in the page
  as text (`textContent`), never as HTML. The account's page and the
  administrators' (`/compte`, `/admin`) show one section at a time, from
  a menu beside it (a row of tabs on a phone; `site.js`' `sections`), the
  one the address names (a mail links to `/admin#feedback`); the way
  around the site shows an administrator logged in their page, which the
  server renders (`{{admin_hidden}}`). A member logged in finds their
  profile in the way around the site and no longer how to ask for an
  account (`{{member_hidden}}`, `{{guest_hidden}}`, as the server renders
  them; `site.js`' `navMember` follows every `GET /me`). `/profil`
  (`profil.js`) is what a member finds of themselves: their card, their
  rides as the server keeps them (never their seconds; a `.fit` only
  where they are not sealed), who they follow and who follows them, and
  what they achieved, worded by the page in the game's own words
  (`[js.achievement]` of the server's catalogues, copied from
  `crates/game/locales`' `[achievements]`: a test fails on an achievement
  without its words or its badge there; the catalogue itself from
  `GET /achievements`, `rustine_net::achievements::listed`). `/guide`
  (`guide.html`) is the game's manual, for players: its pictures are the
  game's own screens in the three languages (`img/guide/<lang>/`, made by
  `scripts/make-guide-shots.sh` from a debug build: again after a change
  to a screen it shows), its list of what there is to achieve written by
  the server from the same catalogue and words (`i18n.rs`'
  `achievements`), its section of the devices supported (`#devices`,
  kept true with `crates/hub` and `compat.rs`: what each kind does, what
  is on trial, what not yet), and a text of a page holds no markup but a
  link (a key's name is the page's to dress). `/sitemap.xml` lists the pages that
  do not say `noindex`, in the three languages with their alternates, on
  a server that knows its address; a page for members or administrators
  says `noindex`. The administrators see when an account was last used
  (`users.seen_at`, noted at sign-in and with a session, every ten
  minutes at most) and the version of the game it last played with
  (`users.game_version`: the game's `User-Agent`, `Rustine/<version>`;
  never a browser's); an administrator's account labelled "Admin", one
  linked with Strava "Strava" (`AdminUser::strava`), whose link an
  administrator takes back ("Revoke Strava",
  `DELETE /admin/users/{id}/strava`: its tokens given back to Strava,
  noted in its journal), and above them how many are linked of how many
  the application takes (`GET /admin/strava`, `StravaCapacity`).
  `home.rs` is the home page's pictures (`rustine_net::home`): the game's
  own two until an administrator gives others on the admin page, which
  frames each in the page's shape (`web/crop.js`: a canvas, dragged and
  zoomed, no library); a WebP or a JPEG of exactly 1240 × 698, and the
  same twice as large, read without being decoded and kept with nothing
  but the picture in it (`picture.rs`), in the data directory (`home/`),
  served with the website's own (`/img/shots/`). They are one lot: the
  page shows two of them drawn at random, never the same, one at its
  opening and one at its close (one alone at its opening, the game's own
  at its close), and where there are more its script changes one, then
  the other half a turn later, never both at once, each to a picture
  neither shows, laid over it and fading in, never the page between them
  (`index.js`, `.shot.over`), not for a reader who asks for less
  motion.
  `api/keys.rs` is the administrators' API keys (`rustine_net::keys`,
  `docs/security.md`, "API keys"): made on the admin page for a tool,
  shown once, kept hashed, each for one kind of thing (`Scope::Feedback`:
  read and answer the reports, `extract::FeedbackReader`), worth what
  their maker is.
  `api/feedback.rs` is what players tell the administrators
  (`rustine_net::feedback`): a problem their game met, a comment, or
  something wrong they saw on a route (from the photo mode: what they
  wrote, which it needs, where it was, `Place`, and its picture, a JPEG
  sent apart once by its sender, `report_pictures`, checked by its first
  bytes), kept with the end of the game's log when it came with it (what
  a page of the website sends says `web` where a game says its version,
  and nothing of a system); each
  mailed to the administrators, who alone read them, on the admin page,
  and say where each stands with a word to its sender (`ReportStatus`,
  `/answer`: the sender mailed); a player reads theirs again, with their
  route proposals, on their account's page (`/me/feedback`, `#reports`).
  `api/telemetry.rs` is what players let their game tell
  (`rustine_net::telemetry`): kind by kind (their devices with their
  firmware, their play time and settings, their computer), chosen with
  the account (`users.telemetry`, nothing at first, offered when asking
  for one) and changed from the game's settings; a report keeps only what
  is consented to, per computer (a number the game drew), and what is
  taken back is erased at once. Only the administrators read it, on the
  admin page.
  A rider's profile (`PUT /me/profile`, `rustine_net::api::Profile`):
  their first and last names, asked for with the account (on the
  website's form, and the game's where the server says `profiles`), which
  only they and the administrators read; the name others see, made of
  them at first (`short_name`: "Léa M."), then chosen again once in
  `RENAME_DAYS`; where they ride and their page at Strava
  (`strava_athlete`: only `https://www.strava.com/athletes/<number>`),
  which members see on their card (`/riders/{name}`); their picture
  (`/me/avatar`): a PNG the game made, square, `AVATAR_PX` at most, kept
  with only its header, palette, transparency and pixels (never what a
  photo says of itself), shown to members (`/riders/{name}/avatar`) and
  taken away by an administrator if need be. Everything is checked
  before anything is kept.
  `directory.rs` is the directory of instances (`--directory`): read by
  anyone, proposed to by this server's players, decided by its
  administrators. It never fetches an address it is given.
  `presence.rs` is riding together (`rustine_net::ride`, a WebSocket):
  the server relays where each game says its rider is, bounded, and
  simulates nothing; one seat per account, on the track or in the room
  of a route (`?route=`, a digest of its name and length: the server
  never learns which route), each hearing only those of its own, and
  the signs a rider sends them from the icons' menu (`Emote`, one every
  `EMOTE_EVERY_S` at most, the rest let go).
  `api/activities.rs` keeps rides (`rustine_net::activity`): a game names
  each ride itself, so one sent twice is kept once; the session it
  followed judged again on its samples as they come, sealed or not
  (`session_results`: what it came to, the session as ridden, what the
  achievements count of it; one not to be judged let go, the ride kept;
  whole journeys in `api/training_flows.rs`), given back with the ride
  to its rider (`ActivitySummary::session`); the samples are
  stored compressed beside what they add up to, or, from a game whose
  rider's vault is open, sealed in it (`NewActivity::sealed`, read once
  as they came to work out what is kept, then only the seal kept, a copy
  as they came for Strava until Strava has it; rides kept before sealed
  again by the game, `PUT /activities/{id}/sealed`, once the server needs
  them no more; a game asks for them sealed, `?sealed=1`, and opens them,
  `crates/game`'s `vault.rs`); a rider's rides are shown
  to nobody else, administrators included (somebody else's is a 404),
  but to the followers they accepted, and to them only what each adds up
  to; and their fastest whole lap of a route on a trainer that
  followed at least half the road's grade all along it (the samples'
  `grade_pct`, `MIN_GRADE_PCT`; a ride of a game before 0.50 does not
  say, and its laps count), which the server works out from the samples (`Samples::best_lap_s`, the route's
  length said by the game, and where along it the ride began when not on
  its line, `NewActivity::route_from_m`: a lap is from the line to the
  line; a game before 0.49 said none: its rides go
  on the board of the route shared under their route's name, as long as
  its file says it is, when they come, when it is shared and every hour,
  `place_old_rides`), goes on that route's board with their name,
  and how that lap went, second by second (`lap_traces`,
  `Samples::best_lap_trace`: the distance from its line, nothing else
  of the ride), a ghost every member may ride against
  (`GET /routes/ghost`; older rides traced by the hourly housekeeping,
  `trace_old_laps`; of one kept sealed, the game that opens it says how
  its lap went, `PUT /activities/{id}/lap`, taken only where it is the
  lap the board knows); and each rider's best up each climb of the
  route, as the games find them (`NewActivity::climbs`, `poi::climb_spans`,
  timed by the server from the samples, `Samples::best_climb_s`, the same
  rule as a lap; `climb_times`, `Board::climbs`), the fastest over 90
  days with their name painted on the road before the top (`painted.rs`,
  `crates/godot`'s `painted.rs`; `--painted NAME` shows it), for every
  member to see (`api/routes.rs`' `board`: each active rider's
  best over 90 days and since the beginning, and the stars riders gave
  it, shown only as their average; a route is its room there, the
  digest riding together names it by, shared or not, whole journeys in
  `api/boards_flows.rs`). `api/social.rs` is who follows whom (`rustine_net::social`, whole
  journeys in `api/social_flows.rs`): to follow is to ask, and nothing of
  a rider shows before they said yes; a follower sees a ride's summary
  (`FeedRide`: never its seconds, its file nor where it went) and may
  give it a bravo, whose ride it is sees who did; a rider not active,
  oneself or unknown is a 404 alike. Members find each other by name
  (`/social/riders`), as riding together shows their names already. A
  follower is told who of those they follow rides now (`/social/riding`,
  `RidingNow`, on a server that says `riding_now`: the room of their
  route, how far along, how fast, as `presence.rs` has them; nothing
  kept, and nothing of anyone who did not say yes), to go and ride beside
  them.
  A rider is told (`notices`, `/social/notices`) of who asks to follow
  them, who said yes, who gave a bravo, who took their first place on a
  route's board (over 90 days or since the beginning: `firsts_lost`, a
  table beside `notices`, whose numbers it gives below zero): once each,
  no longer once taken
  back (done again, it is the same notice, seen and mailed as it was),
  and by mail unless they turned that kind off (`/me/mails`) or saw it
  in the game first: not at once, but all of a rider's in one mail once
  nothing more came for five minutes, or half an hour after the first
  (`notices.rs`, every minute); those mails have a budget of their own,
  a few an hour to anyone (`Mailer::notify`), never taking the place of
  an account's. What is new is mailed too, on Monday mornings at most
  once a week (`news.rs`): each version a server runs is kept with what
  `release-notes/mail/` says of it (a line a thing, its emoji first, in
  the three languages, written with the change like the release notes),
  and a member hears, in one mail, of those that came since they were
  last told (and since they joined), unless they said no; and of the
  routes shared new since (`route_news`, a table filled when a route of
  a name not shared yet is, never by a route replaced nor one shared
  before it; `db::route_news`), each with its poster in the reader's
  language made a small JPEG (`news::small_poster`, the `image` crate),
  an inline picture of the HTML above its line (`Mail::pictures`). `/stats` adds
  up what all the members rode, for the game's home page; the website's
  shows the same sums to everyone (`web.rs`' `together`: kilometres,
  metres climbed, hours, no names; how many members waits until they are
  more). Both also add up the work at the pedals (as many kilocalories)
  and the turns of the pedals, on a trainer only
  (`activities.pedal_turns`, counted from a ride's cadence; an older ride
  sealed since is told by its mean cadence over the time it moved).
  `training.rs` and `api/training.rs` keep the training plan a rider
  follows (`rustine_net::training`, `plan_enrolments`, `plans_finished`;
  for them alone): its next item done by a session the server judged,
  in its order and ridden `DONE_PM` through, or by an FTP taken from a
  test; a reminder mailed on a day a session is suggested, at the hour
  the rider chose in their time, once that day, only where they asked
  for one (`remind`, every minute). Whole journeys in
  `api/training_flows.rs`.
  `api/fitness.rs` keeps a rider's FTP and highest heart rate as they
  take them (`fitness_marks`, the latest theirs, how and from which ride),
  works out what each ride says of them when it comes (`activities.bests`;
  older rides by the hourly housekeeping, `measure_old_rides`), offers
  what the rides of 90 days say and remembers what was declined
  (`fitness_declined`); with the year they were born and their sex (on
  their profile), all for them alone (whole journeys in
  `api/fitness_flows.rs`).
  `achievements.rs` works out what riders achieve
  (`rustine_net::achievements`: a catalogue of keys and their tiers,
  Listenbourg's own roads ridden whole among them, their rooms from
  `rustine_world::corridor::roads` and the col's, a
  secret one kept so until reached) from what the server keeps (what
  rides add up to, their bests against the FTP of their day, the
  catalogue's sessions as it judged them, their efforts at the FTP or
  above counted where ridden at the FTP of their day, the boards,
  bravos, proposals, fitness marks), never from what a game
  says, but for the souvenirs (`Def::souvenir`, shown apart as such):
  the rides whose game said it saw a rainbow, a shooting star,
  lightning, falling snow or the night (`activity::Souvenir`, kept with
  the ride, `activities.souvenirs`); a tier kept with when it was first
  reached, never lost;
  measured again when a ride comes, when a rider or another member
  looks, and every hour. Each rider says who sees theirs
  (`users.achievements_audience`: their accepted followers at first, or
  every member) and puts three on their card (`users.showcase`), which
  every member sees either way (`api/achievements.rs`; whole journeys in
  `api/achievements_flows.rs`).
  `api/routes.rs` shares routes with the members
  (`rustine_net::routes`): an administrator sends a route file from the
  website's admin page, the server reads it as the game does
  (`rustine_world`) and keeps it gzipped in the data directory
  (`routes/`, out of the database and its daily copies); a file of the
  same name replaces the route, and keeps its travel posters (a WebP a
  language, an administrator's to give and take back on the admin page,
  one at a time or many at once, each file named after its route and
  its language, `Chaussée Jules-César.fr.webp`; beside the route's file:
  `routes/<id>.poster.<lang>.webp`, listed in `SharedRoute::posters`). Members list them and download them,
  nobody else. A member may propose a track for a route
  (`api/proposals.rs`, `rustine_net::routes::NewProposal`, from the
  website's account page or the game): a GPX file, read by
  `rustine_world::gpx` to know what it is (a kilometre at least), kept
  gzipped in the database until an administrator decides, the
  administrators mailed; one downloads it from the admin page, makes its
  route with the importer, out of the server, and publishes that file
  from the proposal (`POST /admin/routes?proposal=`): the route then says
  whose track it was (`SharedRoute::author`, the member's name while
  they are active; replaced later, it still does), a community route.
  Declined, or published, the track is let go and its member told by
  mail; a deleted account takes its proposals along, not its routes.
  What a server stores about people is said on its privacy page
  (`web.privacy` in the catalogues): a change to one is a change to the
  other.
  `strava.rs` and `api/connections.rs` send rides on to Strava
  (`rustine_net::connections`, `docs/strava.md`), with the application a
  server's administrator registered. A linking starts in the game, or
  from the account's page, "Services connectés" (`compte.js`, which opens
  only Strava's own address, as the game does; a member also proposes
  another service to the administrators there, a comment), and
  ends on the website's `/strava` page, which names the account and
  links nothing before a click: what Strava sends back does not say who
  started. Strava's tokens stay in the database: never in an answer,
  never in the log, and given back to Strava when a link or an account
  goes. Strava lets an application link so many athletes
  (`--strava-athletes`, `App::athletes`): once that many accounts are
  linked, a link is refused before the player goes there
  (`ErrorCode::StravaFull`), but for an account linked already. Calls to
  Strava block: on the blocking pool, and never while
  holding the database (`state.db()` is not re-entrant: a function that
  takes it says so). Rides on their way are a queue in the database,
  worked by one task; the tests talk to a Strava of their own
  (`api/strava_flows.rs`), which is also how a new call to Strava gets
  tested.
- `crates/game`: what the game is made of, whatever engine draws it
  (glam, no engine): the world a route or the track is built into
  (`geometry::FlatMesh`, one colour per face, and the builders: no art
  assets), what lives in it and the traffic, the hour and the weather,
  the ride (`RideSession::step`), the rider (`rider.rs`: its meshes and
  how its parts move, from its own `Rig`; there can be several; now and
  then, every 100 kJ or so of work and when the riding is easy, it
  bends down to the bottle in its cage on the down tube and drinks,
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
  `reports.rs` keeps the problems the game met (a panic, from the log's
  hook, but what BlueZ's client panics about as the game closes and its
  runtime stops, `logfile::let_go`: logged and no more; a route file
  that would not be read) as files of the data
  directory, the same one counted once, until the player says whether
  the administrators are to hear of them: `menus/feedback.rs` offers
  each on an account's pages (on a server that says `feedback`), what
  would go shown on demand, the log without the player's folder; it is
  also the comment written from the bar ("Envoyer un commentaire", left
  of "Se déconnecter"). Nothing is sent without the player's word.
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
  each, a hexagon in the colour of its group once reached (its tier
  under it), grey with how far along before; who sees them; three to
  put on the card, which shows them to the other members. Asked for once
  a session and again when a ride reached the server; what was reached
  since the player last looked carries a red dot
  (`Config::achievements_seen`). `--preview achievements` shows it.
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
  the ride is kept (`menus/fitness.rs`, before anything the ride offers).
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
  (the icons' menu closed) on to the next step; once over, its summary (`Screen::SessionDone`:
  its score and stars, what was held, the power against what was asked,
  a line for each part, the time in each zone, how much of it the
  trainer held the power). No warm-up laps before it (it has its own),
  no company; the trainer follows the road's grade as on any road, or,
  ticked under where to ride it (at first where the trainer says it
  holds a power, `Devices::holds_power`), holds the power each step asks
  (ERG, `Session::hold` through `rustine_hub::erg::Guard`, the next
  step at once, taken up from the road over three seconds; a free step,
  one all out and the end on the road, and so while the legs slow down),
  the Ride's shifters setting it a percent harder or easier a press
  (`Session::bias`, 20 at most) while it holds it; the journal says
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
  (1080 high at least, 1920 wide at 16:9, `hud_layout::screen_of`): the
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
  the metres climbed, the seconds in each zone, the mean power, the
  power and the heart second by second over five minutes). The icons'
  menu (`icon_menu.rs`): ▲ on the Ride's pad, or Tab, opens it in a
  ride, its look the reminder's; the cameras (`camera.rs`: behind as
  ever, close, beside, in front, a drone, turning round; over the road
  itself on a route, above the ground everywhere; the one taken kept,
  `Layout::camera`), then the signs to send (`rustine_net::ride::Emote`,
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
  `menus/welcome.rs` is a first start's way round what matters
  (`Screen::Welcome`, crates/godot's `screens/welcome.rs`), once an
  account is logged in and the vault has asked what it had to: what the
  rider rides with, what the trainer does, Strava where the server links
  it, the light mode and the whole screen, then the Vestiaire; each step
  the same ticks as the settings' own pages, followed at once; left for
  good with a word. Only a first start asks for it (`Config::welcome`,
  set by `Config::first_start`, never by a file of an older game), and a
  page looked at with `--preview` never (`--preview welcome`,
  `welcome-trainer`, `-strava`, `-picture`, `-locker` show its steps).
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
  long as the ride lasts, ease off down the hills and go by a slower one
  on its left; and ghosts, the laps of the route's board as they went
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
  `inspect.rs` looks a route (or the velodrome's track, a loop of its
  lap) over rather than riding it ("Inspecter le parcours" under
  "Rouler"): the rider set along the road (`RideSession::place`), played
  at a chosen pace or paused, moved ten
  or a hundred metres by the arrows or to any place by a click on the
  HUD's profile, the distance in metres, round a loop its laps (one
  more over its line going on, one less going back); nothing kept,
  nobody met, the
  trainer left alone as in a demo. `--demo --route F --inspect` shows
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
  presses keys and moves the mouse, without anyone at them.
  `lap_board.rs` says the laps a rider has done (none until the first
  is over): on a loop, a gantry over
  the road a few metres after the start, its posts beyond what lies
  beside it where nothing else stands (houses, ways, water, trees,
  railways, bridges), on the edge of the pavements in a street lined
  with houses (just beyond them where they start at the kerb, short of
  where cars park); under a banner in Rustine's colours, a panel of
  orange lights writes them in capitals (`lit`, a font of five by seven
  of its own), glowing by night as by day; at the velodrome, the same
  panel and banner on two legs at the edge of the infield after the
  finish line. A road with ends has none.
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
  (`--route F` for a route).
  `recorder.rs` keeps a ride started from the menu of an account: a line
  for each second of the ride's own clock in a journal
  (`rides/<id>.rec` in the data directory), and a line for what the ride
  saw as soon as it is seen (`souvenir,rainbow`: `souvenirs.rs`, from
  what the picture shows, ten minutes of dark for the night), and once
  it is over what it is called, its laps said when more than one
  (`title,Tour du lac (3 tours)`: `recorder::titled`, the laps as the
  boards count them, `RideSession::laps_ridden`; a session's ride is
  called after the session and the road, `ride_title.session`, and says
  in its first line which session it follows, and a line `skip` where a
  step was left early, which it sends with the ride,
  `NewActivity::workout`, which a server judges again, one before 0.76
  lets go; a ride's page says what the server made of it,
  `rides::session_lines`; a
  line a newer game wrote that this one does not know is let go), locked
  while it is written,
  sent when the ride ends or at the next login, and deleted once the
  server has it; a journal is only ever sent to the server and the
  account it was ridden for. A route ridden whole and kept (a lap of a
  loop, a road to its end) asks for its stars when the ride ends
  (`menus/boards.rs`, on a server that says `boards`), and a route's
  details show its best times (under the list) and its stars.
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
  The menus make two kinds of calls (`menus/mod.rs`): the one a screen
  waits for (`Menus::run`, one at a time, with a spinner) and those
  nothing waits for (`Menus::run_quietly`), which go with the session.
  The menus go from the bike too: `nav.rs` makes the Ride's buttons
  moves (the left pad moves, A takes, B goes back, the shifters change
  tabs in the menus only), a press taken from every state the
  controllers send, as the shifters' are; where back goes from each
  screen is the model's (`Menus::back`), and in a ride it asks first
  whether the ride is to end (Escape the same).
  `menus/people.rs` is the community tab (a server that says `social`):
  the rides of those followed with their bravos, what the player is told
  of (its unseen counted in a red dot on the tab, seen as soon as the tab
  shows it, marked new there until it is left), the
  requests to say yes or no to, a search, who follows whom, and of what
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
  beside the settings until it has drawn, and one that never drew
  undoes the choice, the page saying so; on Windows, what to draw with,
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
  first, `config::Trainer::brakes`; and what the rider rides with besides
  it, `controllers` and `heart`, ticked at first: unticked, one that is
  not there is not missed, and one that is there is used all the same;
  whether a trainer that speaks Zwift's protocol is driven with it and
  its virtual gears, `Trainer::virtual_gears`, as the rider says they ride
  with Zwift's controllers until they say otherwise (Zwift too shifts
  virtually only with one): unticked, FTMS and the bike's gears,
  `Wish::ftms_only`, the trainer taken again at once the other way).
  A new setting is
  a field whose default is what a first start has; a file written by an
  older or a newer game never loses the rest of what it says (tests in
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
  trainer has them (Zwift's protocol). The game's speed comes from the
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
  it.
  The other roads of asphalt (`route::ways`) are drawn as roads are made, on a
  profile of their own (`way_line`: level across, the ground's height
  smoothed along, never under the ground, a dip narrower than some
  twenty metres between two rises filled so that the edge of a band
  brushing a bank makes no bumps, and brought to the road's
  height over the last 25 m where they open onto it: roads meet on the
  level; one profile along the pieces the data cut a street in, end to
  end where nothing else meets them, `chain_of`: no step from one to the
  next), with a bank where they stand above it, grown over as the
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
  the end of a road that comes in, nor along one that goes on; a street
  for people on foot none) (`dress`). Reading a route rounds
  the corners of every way but a bridge (`crates/world`'s `rounded.rs`):
  an arc as wide as its kind is built round, leaving the data's line by
  a metre (a street, a path) or two and a half at most, its ends where
  they were. So does
  the route's road where it stands above the ground beside it. The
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
  the same way. Where the route turns off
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
  the wires sagging less where they would come too near the ground.
  `bridge.rs` holds up the road where the route says it is on a bridge:
  the deck's sides and underside (as thick as the importer reckoned),
  parapets, piers never on a way nor in the middle of a stream, and an
  abutment at each end; beyond an end where the road still stands high
  above the ground, the parapets go on along it on a wall down to the
  ground (`approaches`); nothing is placed by the road there, and what
  passes under (a stream, a towpath) is drawn under it. Another road's
  bridge (a way with heights) gets a lighter one. An old bridge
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
  `railway.rs` lays a
  railway on a profile of its own (gentler than a road's): ballast,
  sleepers near the route, rails, the masts and wires of an electrified
  line (never on a road or a way), its bridges; where it crosses the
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
  middle and graves in rows in those near the route. `car_park.rs` paves
  the car parks, their asphalt laid on the ground as paint is (under the
  paths and tracks that cross them), and near the route paints their
  bays on both sides of their aisles, square to them (as deep as the car
  park leaves room for, 3.5 m at least), or along their sides where they
  have none, never one across another; nothing of the undergrowth grows
  in one.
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
  and the water, as much room around them as they take, facing the road
  when it is near); the signs a rider reads stand on the verge beyond
  all that lies beside the road, never on a bridge, in front of the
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
  a bakery or a shop on the route's street has its front on the wall of
  its house that faces the road (an awning over the pavement, never over
  the road; its name on a board, `Lettering`, written by the game
  shell; under it, its window and its door, and what shows its trade,
  `shop_window`: a bakery's loaves, a curtain and a slate on the pavement
  for what serves, a grocer's crates and a florist's buckets out on the
  pavement where there is room, a boutique's figures, a butcher's, a
  bookshop's, a hairdresser's window), and one that serves a terrace
  where the pavement leaves room
  beyond the strips beside the road (its people by day in fair weather,
  but in winter).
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
  for cars long enough to drive and turn about on. A change there keeps
  those true.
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
- `crates/godot`: the game, in Godot 4.7 (up to 0.26 it was a Bevy game,
  `crates/client`, whose look it took): a library Godot loads
  (godot-rust, `godot/rustine.gdextension`), whose `RustineGame` node
  (`game.rs`) is the root of `godot/main.tscn`. It draws what
  `rustine-game` says: the world and the course of a ride (`world.rs`,
  `course.rs`), the light of the hour and the weather (`light.rs`, its
  sky a shader, `shaders/sky.gdshader`, on the velodrome and behind the
  menus as on a route; `sky.rs`, the rainbow and the shooting star added
  to it), the night's lights (`night.rs`), life and traffic, the
  riders (`rider.rs`, leaning into the bends of a road as fast as they
  ride them, `ride::lean_into`; `together.rs` for the others, their
  names above them, their country's flag before: `flags.rs`, one picture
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
  dial in the zones' colours with an FTP mark), and the time in each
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
  trainer, where the power comes from), and
  the menus (`menus/`, built in code from
  `rustine_game::menus`, again whenever what they show changes, the
  focus coming back to the control of the same key, `ui::FOCUS`): an
  account's pages under a bar of tabs (home, routes, rides, community,
  locker:
  `menus/tabs.rs` in `crates/game`, `screens/bar.rs`), what comes before
  an account or stops it all in a panel in the middle, over the world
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
  dry, and its answer to the rain; it leaves the corners where they are,
  so Godot draws the squares' shadows and depth as every plain
  surface's), another for what sways in the wind (`swaying`,
  `shaders/swaying.gdshader`, which moves the corners: only the trees
  and the small undergrowth are drawn with it), others for what is
  painted (an aircraft, the rain)
  and what glows; the riders' own (the rider's, those riding together,
  the pacers: `mesh::riders`), whose silhouette shows in a light coral through
  a tree or a house that hides one (Godot's stencil, X-ray), but in the
  photo mode. Where the weather hides the land sooner than a fine day's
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
  `--moves down,a,…` plays moves as if from a Ride. The crate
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
  `--rendering-driver` says otherwise for a run) and waits for it.
  `godot/` is the Godot
  project in text files (`project.godot`, scenes, `export_presets.cfg`,
  the icons): the game runs with `godot --path godot -- <the game's
  options>` once `cargo build -p rustine-godot` has built the library
  (in a fresh checkout, `godot --headless --path godot --import` first),
  and the options Godot does not know reach the game as well (the
  installer's light-mode shortcut says `rustine.exe --low`).
- `scripts/game.sh` builds the game a release is made of: the library of
  `crates/godot` (for Windows `x86_64-pc-windows-msvc`, through
  cargo-xwin; `make check` keeps building `x86_64-pc-windows-gnu`), then
  Godot's export of `godot/` around it (`export_presets.cfg`, which says
  the version the executable carries). `make linux-archive` makes the Linux game, which the manifest offers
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
  strictly newer version, a download checked against it; the manifest
  also carries what is new at more length, `news`, the weekly mail's
  lines of `release-notes/mail/`, which the game lists when it offers
  the update, each with its emoji, `Offer::news_in`, in a box that
  scrolls; without the mark that asks a mail reader for an emoji's
  colour picture, U+FE0F, which the game's fonts drew as a little box
  after some: `scripts/make-manifest.sh` leaves it out, and so does
  `NewsLine::of`; a release that says none has its short notes there). A change to either goes
  through `make test-self-update` (Wine, two release builds), and
  `docs/release.md` stays true. `assets/icon/` holds the logo, and
  `scripts/make-icons.sh` makes the game's icons (`godot/icon.*`) and the
  website's from it.
- `.gitlab-ci.yml`: the pipeline (`docs/release.md`, "From a pipeline").
  The checks below on every branch, and a release from a tag, in an image
  of the tools that it builds itself (`deploy/ci/Dockerfile`: free
  software only, Godot and its export templates included; Microsoft's
  SDK comes from the runner, never from an image). The version is nobody's to edit: `semantic-release`
  (`.releaserc.yml`) works it out from the commits when a release is asked
  for, and `scripts/set-version.sh` writes it everywhere it is.
  `deploy/server/rustine-deploy` is all a pipeline may do on the machine
  of a server: it publishes a game only if its manifest is signed and
  names that installer (and that Linux archive). `renovate.json` says
  what Renovate proposes (godot-rust together, as it goes with a
  version of Godot: the one of `godot/project.godot` and of the
  pipeline's image).
- Shared logic goes in engine-independent crates; Godot only appears in
  `crates/godot` and `godot/`.
- A route is a profile (distance → elevation, grade, coordinates). Video,
  procedural 3D and real topography are interchangeable ways of showing it.
- Linux and Windows are both first-class: no platform-only dependency in a
  shared crate, platform code behind `cfg`, and the Windows target must keep
  building.

## Hardware safety

- Nothing writes to a trainer unless the user asked for that command (an
  FE-C trainer is asked what it can do only once it is driven): in
  the game, while "the trainer follows the grade" is ticked
  (`config::Trainer`: ticked at a first start, at 50 %, as in Zwift, the
  owner's choice of 2026-11-17; never in `--demo` nor with
  `--simulate-power`; unticked, nothing is written); on the command
  line, `rustine-hub trainer` (a power to hold, ERG, only with `--power`
  or `p W` typed: FTMS's Set Target Power, or Zwift's
  `HubCommand.PowerTarget`, field 3, both tried on the owner's KICKR
  CORE on 2026-11-25, Zwift's the quicker). In the game, a power is held
  only in a session the rider ticked ERG for, on a trainer that says it
  holds one (`trainer::erg_offered`; never in `--demo` nor with
  `--simulate-power`), through `erg::Guard`; the trainer is the
  session's until it is over (a flat road between its powers where the
  box is unticked), then as the box says. `dump` only listens to
  trainers; its only write is `RideOn` to Zwift controllers.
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
GPL-2.0-only, proprietary or non-commercial licences are not. Godot is
MIT; what it is made of is in `godot/GODOT-COPYRIGHT.txt`, which the
notices carry. (Games 0.20 to 0.26 had NVIDIA DLSS under a permission
of the copyright holder, `LICENSE-DLSS.md` of those tags; it went with
them, and is no precedent.)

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
cargo check --release    # what only debug builds have (--preview) stays out
cargo build --target x86_64-pc-windows-gnu   # Windows must keep building
python3 -m unittest discover -s scripts/tests   # the route importer
```

A new dependency also goes through `make notices`, which fails on a licence
`about.toml` does not accept.

The pipeline runs all of this again on every branch and, where the
installer or the updater changed, both tests under Wine: a red pipeline
is to be looked at, not waited out.

Some changes take more, because `make check` cannot see what they touch:

- the installer, the updater, `scripts/game.sh`, or what the game is
  exported with (`godot/export_presets.cfg`): `make test-installer` and
  `make test-self-update`. While players may still have 0.26, a change
  to the installer also goes through `make test-self-update FROM=v0.26.0
  DLSS=1` (on the box: it builds that tag's Bevy game, with NVIDIA's
  SDK), the passage from the last Bevy game (`docs/release.md`).
- `deploy/server/rustine-deploy`: `deploy/server/test-deploy.sh`, which
  needs Docker (a registry and a server of its own, thrown away).
- `crates/server/web/`: a look at the pages in a browser.
- what the picture is made with (`crates/godot`'s `light.rs`,
  `video.rs`, `mesh.rs`, `sky.rs`, `shaders/`; `geometry.rs`): a ride captured in the
  full picture and in the light mode, by day and by night.

To see what the game looks like without a person in front of it, run it
with `godot --path godot -- --demo --screenshot shot.png` (add
`--server <addr>` instead of `--demo` to capture the menus, `--route
FILE` to ride a route; with routes in the routes directory and no
`--route`, a demo opens on the choice of a road; `--hour` and `--weather`
hold the hour and the weather, `--clean` leaves the HUD out) and look at the image; the log of a
`--screenshot` run says how many frames a second were drawn, and what a
frame of them took (from a frame to the next and the longest of them,
a jolt no mean shows; of which the game's own work, Godot getting the
picture ready, the processor telling the graphics card what to draw;
and the card drawing it: what is left of a frame is Godot's and the
driver's, and the wait for the card where the card is behind) and drew
(its draw calls and
triangles): how two builds, or two graphics cards, are compared
(`--still-life` leaves out all that lives and drives, to tell what it
costs, `--no-shadows` the shadows; `--measure FILE` adds that to a file, a line a run with the
graphics card, the picture and the options, as the log keeps only the
last two runs, and the line then also says how the run began: how long
the game took to be there and its route to be ready, and of all its
frames since, the longest and those of more than 50 ms, with the pipelines
compiled, which is what tells a first start from the next and one
rendering driver from another; Godot's own `--gpu-index N` and
`--rendering-driver vulkan|d3d12` draw a run on another card or with
another driver without touching the settings, and on Windows
`scripts/measure-drivers.ps1` runs them all, cold, Godot's caches for the
game emptied, then warm). It runs on
Mesa's software renderer (lavapipe) under Xvfb, slowly. A picture does
not show what flickers: `--screenshots 8` saves eight frames in a row,
and with the rider still (`--demo-power=-100`) what differs between
them does (`--screenshots-every 0.5` spaces them out, for what wavers
more slowly). The hidden `--hdr` keeps the window's picture as the
light is up to the screen (the HUD and the menus mixed over the world
as light mixes) and asks the screen for its high dynamic range, whatever
the settings say: what HDR changes, seen without a screen that shows it.
A capture of such a window is read in floating numbers and made a
file's along sRGB's curve, before it is brought to eight bits
(`screenshot::srgb8`). The menus and the HUD are to look the same with
it as without: a change to what they lay over the picture is captured
both ways.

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
  offers the update, to people who are not developers. Its `mail/` says
  it again for the server's weekly mail, at more length (a dozen lines
  at most), a line a thing, each its emoji for what it is about, from a
  palette wide enough that a mail of several versions is no column of
  gears (the owner's wish of 2026-11-27): 🚴 riding, 🎯 training, 📅
  plans, 📡 devices, 🎮 the HUD and the menus, 🎨 the locker, 🏆 times,
  🏅 achievements, 📊 figures, 👥 community; 🗺️ routes, 🏡 villages and
  what is built, ⛪ heritage, 🚧 roads and junctions, 🚦 signs and
  markings, 🌳 trees and animals, 🌊 water, ⛅ weather and sky, 🌙 night,
  🚗 traffic, 🔊 sound, 📸 the photo mode, 🖼️ posters; 🖥️ the picture,
  ⚡ speed, 🔐 the account, 🔒 privacy, 🌐 the website, ✉️ mails, 📖 the
  guide, 👋 first steps, ⬆️ updates, 🛠️ administration, ⚙️ a setting
  that is none of these, 🔧 fixes, last. The game lists the same lines
  when it offers the update, with its own fonts: the script holds the
  palette and refuses an emoji that is not of it, and a new one goes
  there once the update page (`--preview update`) is seen to draw it.
  Kept up to date the same way. What a player
  sees or can do, in everyday words: no technical term, nothing of how;
  several changes share a line, and fixes come last in a few words
  ("Corrigé : …"). A change players will notice is said there, in the
  commit that makes it, rewriting the whole so that it stays that short;
  the first one after a release starts the text again.
- Dependencies are declared once in the root `Cargo.toml`
  (`[workspace.dependencies]`) and lints in `[workspace.lints]`.
- Default rustfmt settings.
- Every route the website shows has its travel poster, in the series
  "Les parcours de Rustine" (the owner's wish of 2026-11-22): a new route
  gets the next number, on the series' template (its name large at the
  top, the place drawn below in flat low-poly shapes with the sun and a
  rider in coral, an ink band with where it goes, a line of what it is,
  its distance and climb as the website says them, its real profile, its
  line seen from above in the logo's patch, and "rustine" with the
  website's address small in orange, bottom right). The game's own
  places in Listenbourg have theirs in a series of their own, « Les
  routes du Listenbourg » (the owner's choice of 2026-11-25), on the same
  template and numbered apart: N° 1 the velodrome, N° 2 the Col du
  Lurenberg, N° 3 the Col du Firn, N° 4 the Grand Erg, N° 5 the
  Glutberg, N° 6 the Voie céleste, a region's route the next, and the
  map of them all (`Listenbourg-Carte`), on the website's home page in a
  row of their own (the Col
  du Lurenberg's first poster, A, `Main`, stays on the website's FTP
  row; the game shows N° 2 as the col loads), each in
  the three languages, which the game shows as the route loads
  (`listenbourg.rs`). Every poster has its
  English copy, and the travel posters, which the website shows, their
  German one. Their sources are in `assets/posters/` (its README says
  how they are seen, changed and exported), the copies written by
  `scripts/posters/translate.py`, and what draws their data and their
  pictures in `scripts/posters/`; a new route's poster goes on the
  website's home page too. A route's line and profile on its poster,
  simplified, with no coordinates nor scale, are the one thing of a track
  the repository holds (the owner's choice of 2026-11-22).
