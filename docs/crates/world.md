# `crates/world`: routes, their file and what reads it

What `crates/world` holds, part by part, and the rules each part
keeps. `CLAUDE.md` keeps the crate's boundaries and points here: read
the part you are about to change first (search this file), and keep it
true in the commit that changes the code, as `CLAUDE.md` itself.

`crates/world`: routes (a real road, its relief and its landscape): the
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
cafés, restaurants, bars, bakeries and shops within 70 m (and the post
offices, the pharmacies and the banks, as shops whose `trade` says it:
a game that does not know it draws a shop), with their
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
flown the trees are as they were (a hedge over 5 m tall is a row of
trees, a crown apart, where none stands already, and a bush over 3 m
is left out under a tree or against its leaves: the surface model
says the trees' tops where a hedge runs under them; `bushes_and_trees`,
and `tidy.rs`'s `bushes` for the files made before); and where the road runs below the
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
crack (made sure again when it is read, `seal`). Reading a route makes
the ground under each car park even (`fine::level`): a plane at the
height of the road that goes through it or by it, sloping across as the
ground does (9 % at most), and at the road's own height all along it
(`Level::at`), under its asphalt; where no road is near, the plane
nearest to what was there. Its nodes lie 5 cm under the slab the game
draws, none over it, the grid's own where a cell is not cut.
Reading a route puts
that ground under the road and all beside it (`fine::carve`), between
its nodes too: where a square's triangle would rise across them, its
nodes come down, those under the asphalt and the shoulder by a metre
at most, then the foot of the bank beside, never under the road (the
strip where cars park counts only in front of houses, where they
park). Where a road opens onto the route from higher ground (a street
off a terrace, the route in a cutting), the ground under its last
metres comes down to the height its profile in the game comes down to
the road by (`fine::ramps`, `fine::meeting`: smoothly over 25 m from
two metres beyond the road's edge, as `route::way_line` does), level
out to a square beyond its pavements, its banks rising a metre a metre
beyond, four metres deep at most: the game's ways rest on the highest
ground under them, and such a road stayed up and fell over its last
metres, the ground through its asphalt and its kerbs standing as walls.
What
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

The signs of the highway code OpenStreetMap knows go in `road_signs`: the
stops and the give ways within 25 m of the road, the traffic lights on
it, the schools within 60 m, and where the limit of the road the route
follows changes for a hundred metres (not the one a town, or the
country, has by itself). `places`, which files always had, are read for
the directions.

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
drawn as said (the ends of the other roads' bridges, a way with
heights, under the ground they rest on: the importer took it from the
relief's pixels, which an embankment's steep side pulled down by
metres; each is raised to it as far as its deck's top, `tidy::decks`;
a canal's bridge, which the data have as its two towpaths' decks side by
side and nothing between, the relief running the canal down into the
valley: told by the water on their axis beyond both ends, well above the
ground between, it is one `Aqueduct`, the canal held at its level up to
it on an embankment, `aqueduct.rs`;
trees on a way, in water or in a house, or at a tunnel's
mouth, where the game opens the ground for its portal and stands its
block of stone, `Route::at_a_portal`: `tidy.rs`, the importer keeping
them off the same; side roads that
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
which share no ground; none to park on beside a greenway,
`Route::on_greenway`, where no car comes). Where the route comes by again (back along the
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
