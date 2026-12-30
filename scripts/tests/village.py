"""A village that does not exist, as France's public data would describe it: what import-route.py is tried on.

`build(directory)` writes a track (GPX) and the cache the importer would have fetched for it (the terrain and
surface rasters, the LiDAR's heights of what stands on the ground, and one file of features per layer of the BD TOPO
and of the Registre parcellaire graphique),
and returns their paths. Nothing is drawn at random: the same village every time, on every machine.

Everything is laid out in the route's own metres (x east, z south, the middle of the area at 0, 0), then moved to
Lambert-93 at a spot in the Bay of Biscay. One kilometre by six hundred metres:

- the road that is ridden, west to east, straight through the village (z = 0) and bending at both ends. Four
  stretches of it, as the BD TOPO cuts a road: two lanes and 6 m in the country, a piece of 15 m, the village's
  street (`urbain`, 5 m), then a single lane of 3.5 m. In the country it crosses a ravine with a river on a
  bridge of 52 m whose heights the data do not know (-1000), which the surface model sees, but for a lamp post
  on it and a gap through which it sees a barge on the river; on the single lane, a bridge over the stream
  that lies on the ground (the stream goes through a pipe);
- a side street that ends on the road, a lane with one direction that ends on that street, a road that shares
  forty metres with the ridden one and leaves it at a shallow angle, a track that crosses, a path that ends at
  the road, a road that goes under it in a tunnel (whose heights the data do not know: -1000), a path that
  crosses the ravine on a footbridge in two pieces, which the surface model does not see;
- a stream that comes through a wood and goes under the road, a pond with a hedge that runs into it and a
  bathing place on its shore (a beach where it is not water), a hedge
  along the road and across the path, a second wood (conifers) the track goes through, an orchard, a poplar
  plantation; the BD Forêt's species of the woods (chestnuts, Douglas firs, poplars); a pontoon and a slipway on
  the pond, a weir across the river and a quay along it; a regional park the road comes into;
  OpenStreetMap's fences; a riding centre by the meadow; two stations of Météo-France; a house dug into the hillside south of the single lane;
- sixteen buildings: fourteen houses, close enough to one another along the road for it to be a street (one of
  them three metres from its middle), a barn and a church, and the cemetery beside it; a cross, a pylon and its
  line; two fields and two vineyards; the village's name; the orthophotos of the square kilometres its houses stand in, the
  roofs dull as photos have them (a slate roof greyish blue, the roof terrace grey, the rest tiles);
- OpenStreetMap's points of interest: a café, a bakery, a hairdresser and a restaurant in houses on the street, a
  bench by the road, a picnic table in the meadow, drinking water by the church, a bench too far away, a post box;
- the road that is ridden is the D 914 and, up to the single lane, the V16 cycle route; a kilometre marker of it by
  the ravine, and one of another road on the track; a pass, the Col des Essais, by the single lane;
- a garden wall along the street that the side street goes through, a wall that holds up the ground of the country
  road's verge and that the track goes through, a wall across the single lane (as the data sometimes have one),
  and a bridge's parapet (which is not a wall: the bridge has its own);
- a campsite south of the single lane;
- a calvary at the village's west end, a statue of the Virgin at its east end, a wash house by the stream (which
  OpenStreetMap has too), a fountain by the drinking water (the same, twice), a war memorial in front of the
  church, a public pool and a pool in a garden, the tower of a transformer, the town hall (a house on the
  street), a tennis court, a football pitch and a rugby pitch (which is not drawn);
- a main railway of two electrified tracks from west to east, through the wood, over the ravine on a bridge
  the data give no heights to; a single track that crosses it, the road that is ridden and the road that leaves
  at a shallow angle, on the level; a line that is no longer used.

`build(directory, motorway=True)` makes another village, the same with a motorway: two carriageways from north
to south that cross the road that is ridden near its end, "on a bridge" where they cross it, at the height of
the ground, as the BD TOPO has it where the relief does not show the cutting the road goes through under them.
`build(directory, spur=True)` is the first village, ridden by somebody who went thirty metres back the way they
came and on again. `build(directory, sunken=True)` is the first village, but for its single lane, which runs
between banks two metres high at the east end, as the LiDAR's metre pixels see it and the relief's five blur it.
`build(directory, embankment=True)` is the first village with its single track on an embankment three and a half
metres high, which the road goes under (the relief has the embankment over it, the data the railway on the ground).
`build(directory, tunnel=True)` is the first village with a ridge fifteen metres high across its east end, which
its single lane goes through in a tunnel of 56 m (whose heights the data do not know); the single track and a
road cross the ridge over it. `build(directory, unsaid=True)` is the first village whose single lane goes through a
spur fourteen metres high and over a gully twelve metres deep that the data say nothing of: their road runs on at
its own heights, smoothly, which the relief and the LiDAR do not (the surface model sees the bridge's deck over the
gully); and whose street's heights in the data leap fifteen metres up and down on flat ground, as data sometimes do.
"""
import array, ast, json, math, os, struct

HERE = os.path.dirname(os.path.abspath(__file__))
IMPORTER = os.path.join(HERE, "..", "import-route.py")
NAME = "Villeneuve-les-Essais"
E0, N0 = 300_000, 6_500_000          # the middle of the area, Lambert-93: at sea
HALF_X, HALF_Z, RES = 500, 300, 5


def projection():
    """The importer's own Lambert-93, taken from its source: the track must land where the roads are."""
    with open(IMPORTER, encoding="utf-8") as script: source = script.read()
    function = next(n for n in ast.parse(source).body if isinstance(n, ast.FunctionDef) and n.name == "l93")
    scope = {"math": math}
    exec(ast.get_source_segment(source, function), scope)
    return scope["l93"]


def unproject(l93, e, n, lat=46.3, lon=-2.2):
    """The latitude and longitude that Lambert-93 sends to (e, n): Newton's method, from a guess near by."""
    for _ in range(20):
        e0, n0 = l93(lat, lon)
        if abs(e - e0) < 1e-6 and abs(n - n0) < 1e-6: break
        h = 1e-6
        e1, n1 = l93(lat + h, lon)
        e2, n2 = l93(lat, lon + h)
        a, b, c, d = (e1 - e0) / h, (e2 - e0) / h, (n1 - n0) / h, (n2 - n0) / h
        det = a * d - b * c
        lat, lon = lat + ((e - e0) * d - b * (n - n0)) / det, lon + (a * (n - n0) - c * (e - e0)) / det
    return lat, lon


def road_z(x):
    """Where the ridden road is: straight through the village, bending away at both ends."""
    if x > 200: return 0.0004 * (x - 200) ** 2
    if x < -200: return -0.0004 * (x + 200) ** 2
    return 0.0


RAVINE_X, RAVINE_HALF, RAVINE_DEEP = -200.0, 26.0, 9.0       # a ravine from north to south, and its river


SUNKEN, SUNK = (305.0, 355.0), 2.2      # where the single lane runs in a sunken lane, x, and how deep


def lane(x, z):
    """How much lower than the land around it the sunken lane is at (x, z): its floor four and a half metres either
    side of the road, banks two metres wide; it comes up to the land over fifteen metres at each end."""
    if not SUNKEN[0] - 15 < x < SUNKEN[1] + 15: return 0.0
    along = min(1.0, (x - SUNKEN[0] + 15) / 15, (SUNKEN[1] + 15 - x) / 15)
    across = abs(z - road_z(x))
    return SUNK * along * (1.0 if across <= 4.5 else max(0.0, 1.0 - (across - 4.5) / 2.0))


EMBANKMENT = 3.5                    # how high the single track's embankment is, in the fourth village


RIDGE_X, RIDGE_HALF, RIDGE_HIGH = 328.0, 38.0, 15.0     # the fifth village's ridge, from north to south
TUNNEL = (300, 356)                                     # where its single lane goes through it, x


SPUR = (135.0, 25.0, 14.0)            # the sixth village's spur and gully across its single lane: x, half width, height
GULLY = (230.0, 16.0, 12.0)


WRONG = (-20.0, 15.0, 15.0)             # where the sixth village's street has heights the data got wrong: x, half width, how much


def wrong(x):
    """How much higher than the street the data say it is at x, in the sixth village."""
    middle, half, high = WRONG
    return high * math.cos(math.pi / 2 * (x - middle) / half) ** 2 if abs(x - middle) < half else 0.0


def deck_seen(x, z):
    """Whether the surface model sees the sixth village's unsaid bridge at (x, z): over the gully, on the road."""
    middle, half, _ = GULLY
    return abs(x - middle) < half and abs(z - road_z(x)) < 3.0


def unsaid(x, z):
    """How much higher (the spur) or lower (the gully) than the land the sixth village is at (x, z)."""
    out = 0.0
    for (middle, half, high), sign in ((SPUR, 1.0), (GULLY, -1.0)):
        if abs(x - middle) < half: out += sign * high * math.cos(math.pi / 2 * (x - middle) / half) ** 2
    return out


def ridge(x, z):
    """How high the fifth village's ridge stands over the land at (x, z)."""
    if abs(x - RIDGE_X) >= RIDGE_HALF: return 0.0
    return RIDGE_HIGH * math.cos(math.pi / 2 * (x - RIDGE_X) / RIDGE_HALF) ** 2


def embankment(x, z):
    """How high the single track's embankment stands at (x, z): its top eight metres wide, its sides six."""
    points = next(points for name, points, *_ in RAILWAYS if name == "branch")
    d = min(segment(x, z, a, b) for a, b in zip(points, points[1:]))
    return EMBANKMENT * min(max(1.0 - (d - 4.0) / 6.0, 0.0), 1.0)


def segment(x, z, a, b):
    dx, dz = b[0] - a[0], b[1] - a[1]
    t = max(0.0, min(1.0, ((x - a[0]) * dx + (z - a[1]) * dz) / (dx * dx + dz * dz)))
    return math.hypot(x - a[0] - dx * t, z - a[1] - dz * t)


def ground(x, z):
    sunk = RAVINE_DEEP * math.cos(math.pi / 2 * (x - RAVINE_X) / RAVINE_HALF) ** 2 if abs(x - RAVINE_X) < RAVINE_HALF else 0.0
    return 42.0 + 0.012 * x - 0.008 * z + 2.5 * math.sin(x / 170) * math.cos(z / 130) - sunk


BRIDGE = (RAVINE_X - RAVINE_HALF, RAVINE_X + RAVINE_HALF)      # where the road's bridge starts and ends, x
HUMP = 0.5


def deck(x):
    """The top of the road's bridge: from the ground at one bank to the ground at the other, and a hump."""
    t = (x - BRIDGE[0]) / (BRIDGE[1] - BRIDGE[0])
    a, b = ground(BRIDGE[0], road_z(BRIDGE[0])), ground(BRIDGE[1], road_z(BRIDGE[1]))
    return a + (b - a) * t + HUMP * 4 * t * (1 - t)


def box(x0, z0, x1, z1):
    return [(x0, z0), (x1, z0), (x1, z1), (x0, z1), (x0, z0)]


def within(ring, x, z):
    hit = False
    for a, b in zip(ring, ring[1:]):
        if (a[1] <= z) != (b[1] <= z) and x < a[0] + (z - a[1]) / (b[1] - a[1]) * (b[0] - a[0]): hit = not hit
    return hit


# ---------------------------------------------------------------- what is there, in local metres
def along_the_road(x0, x1, step=10):
    xs = list(range(x0, x1, step)) + [x1]
    return [(x, road_z(x)) for x in xs]

# The ridden road's number, and the cycle route it is part of up to the single lane (with a walk, which is not one).
D914 = {"cpx_numero": "D914"}
V16 = {"cpx_toponyme_itineraire_autre": "V16 : Avenue Verte London - Paris/M1 - PR du Vexin Français",
       "cpx_nature_itineraire_autre": "Itinéraire cyclable/Itinéraire de randonnée pédestre"}
# name: nature, points, properties
ROADS = [
    ("country", "Route à 1 chaussée", along_the_road(-400, -226), {"nombre_de_voies": 2, "largeur_de_chaussee": 6.0, "urbain": False, "importance": "3", "vitesse_moyenne_vl": 72, "sens_de_circulation": "Double sens", **D914, **V16}),
    ("bridge", "Route à 1 chaussée", along_the_road(-226, -174), {"nombre_de_voies": 2, "largeur_de_chaussee": 6.0, "urbain": False, "importance": "3", "vitesse_moyenne_vl": 72, "sens_de_circulation": "Double sens", "position_par_rapport_au_sol": "1", **D914, **V16}),
    ("country beyond", "Route à 1 chaussée", along_the_road(-174, -150), {"nombre_de_voies": 2, "largeur_de_chaussee": 6.0, "urbain": False, "importance": "3", "vitesse_moyenne_vl": 72, "sens_de_circulation": "Double sens", **D914, **V16}),
    ("piece", "Route à 1 chaussée", along_the_road(-150, -135, 5), {"nombre_de_voies": 2, "largeur_de_chaussee": 6.0, "urbain": False, "importance": "3", "vitesse_moyenne_vl": 72, "sens_de_circulation": "Double sens", **D914, **V16}),
    ("village", "Route à 1 chaussée", along_the_road(-135, 100), {"nombre_de_voies": 2, "largeur_de_chaussee": 5.0, "urbain": True, "importance": "3", "vitesse_moyenne_vl": 38, "sens_de_circulation": "Double sens", "nom_voie_ban_gauche": "Grande Rue", **D914, **V16}),
    ("single", "Route à 1 chaussée", along_the_road(100, 266), {"nombre_de_voies": 1, "largeur_de_chaussee": 3.5, "urbain": False, "importance": "5", "sens_de_circulation": "Double sens", **D914}),
    ("culvert", "Route à 1 chaussée", along_the_road(266, 294), {"nombre_de_voies": 1, "largeur_de_chaussee": 3.5, "urbain": False, "importance": "5", "sens_de_circulation": "Double sens", "position_par_rapport_au_sol": "1", **D914}),
    ("single beyond", "Route à 1 chaussée", along_the_road(294, 400), {"nombre_de_voies": 1, "largeur_de_chaussee": 3.5, "urbain": False, "importance": "5", "sens_de_circulation": "Double sens", **D914}),
    ("side street", "Route à 1 chaussée", [(-40, -120), (-40, -80), (-40, -40), (-40, 0)], {"nombre_de_voies": 1, "largeur_de_chaussee": 4.0, "urbain": True, "importance": "5", "vitesse_moyenne_vl": 22, "sens_de_circulation": "Double sens", "nom_voie_ban_droite": "Rue de l'Église"}),
    ("one way", "Route à 1 chaussée", [(-100, -110), (-70, -110), (-40, -110)], {"nombre_de_voies": 1, "largeur_de_chaussee": 3.0, "urbain": True, "importance": "5", "sens_de_circulation": "Sens direct"}),
    ("shallow", "Route à 1 chaussée", [(150, 0), (170, 0), (190, 0), (230, -8), (270, -22), (330, -60), (380, -120)], {"nombre_de_voies": 2, "largeur_de_chaussee": 5.0, "urbain": False, "importance": "4", "sens_de_circulation": "Double sens"}),
    ("track", "Chemin", [(-250, -150), (-250, -60), (-250, 0), (-250, 60), (-250, 150)], {"nombre_de_voies": None, "largeur_de_chaussee": None, "urbain": False, "importance": "6", "vitesse_moyenne_vl": 1, "sens_de_circulation": "Sans objet"}),
    ("path", "Sentier", [(60, 140), (60, 80), (60, 30), (60, 1)], {"nombre_de_voies": None, "largeur_de_chaussee": None, "urbain": False, "importance": "6", "sens_de_circulation": "Sans objet"}),
    ("stony", "Route empierrée", [(200, 160), (200, 110), (200, 60)], {"nombre_de_voies": None, "largeur_de_chaussee": None, "urbain": False, "importance": "5", "sens_de_circulation": "Double sens"}),
    ("tunnel", "Route à 1 chaussée", [(-360, -150), (-360, -60), (-360, 40)], {"nombre_de_voies": 2, "largeur_de_chaussee": 6.0, "urbain": False, "importance": "4", "sens_de_circulation": "Double sens", "position_par_rapport_au_sol": "-1"}),
    ("path to the footbridge", "Sentier", [(-270, 60), (-226, 60)], {"nombre_de_voies": None, "largeur_de_chaussee": None, "urbain": False, "importance": "6", "sens_de_circulation": "Sans objet"}),
    ("footbridge", "Sentier", [(-226, 60), (-213, 60), (-200, 60)], {"nombre_de_voies": None, "largeur_de_chaussee": None, "urbain": False, "importance": "6", "sens_de_circulation": "Sans objet", "position_par_rapport_au_sol": "1"}),
    ("footbridge beyond", "Sentier", [(-174, 60), (-187, 60), (-200, 60)], {"nombre_de_voies": None, "largeur_de_chaussee": None, "urbain": False, "importance": "6", "sens_de_circulation": "Sans objet", "position_par_rapport_au_sol": "1"}),
    ("path from the footbridge", "Sentier", [(-174, 60), (-140, 60)], {"nombre_de_voies": None, "largeur_de_chaussee": None, "urbain": False, "importance": "6", "sens_de_circulation": "Sans objet"}),
    ("car park entrance", "Route à 1 chaussée", [(-80, -110), (-80, -120)], {"nombre_de_voies": 1, "largeur_de_chaussee": 4.0, "urbain": True, "importance": "5", "sens_de_circulation": "Double sens"}),
    ("car park aisle", "Route à 1 chaussée", [(-80, -120), (-80, -136), (-70, -136)], {"nombre_de_voies": 1, "largeur_de_chaussee": 4.0, "urbain": True, "importance": "5", "sens_de_circulation": "Double sens"}),
]
# The fifth village's single lane beyond the culvert, in three pieces, the middle one in a tunnel through the ridge.
SINGLE = {"nombre_de_voies": 1, "largeur_de_chaussee": 3.5, "urbain": False, "importance": "5", "sens_de_circulation": "Double sens", **D914}
THROUGH_THE_RIDGE = [
    ("single beyond", "Route à 1 chaussée", along_the_road(294, TUNNEL[0]), SINGLE),
    ("single tunnel", "Route à 1 chaussée", along_the_road(TUNNEL[0], TUNNEL[1], 8), {**SINGLE, "position_par_rapport_au_sol": "-1"}),
    ("single after", "Route à 1 chaussée", along_the_road(TUNNEL[1], 400), SINGLE),
]
# The motorway of the other village: each carriageway in three pieces, the middle one "on a bridge" over the road.
MOTORWAY_X = (330, 342)
def carriageway(x, north_to_south):
    pieces = [[(x, -35), (x, -20), (x, -5)], [(x, -5), (x, 7.5), (x, 20)], [(x, 20), (x, 100), (x, 200), (x, 290)]]
    if not north_to_south: pieces = [list(reversed(piece)) for piece in reversed(pieces)]
    return pieces
MOTORWAY = [(f"motorway {x} {k}", "Type autoroutier", piece,
             {"nombre_de_voies": 2, "largeur_de_chaussee": 10.5, "urbain": False, "importance": "1", "sens_de_circulation": "Sens direct",
              "position_par_rapport_au_sol": "1" if piece[0][1] in (-5, 20) and piece[-1][1] in (-5, 20) else "0"})
            for x, south in zip(MOTORWAY_X, (True, False)) for k, piece in enumerate(carriageway(x, south))]
# A roundabout north of the village's road, in four pieces of ring, and a road from it to the village's (with
# `roundabout`).
ROUNDABOUT, ROUNDABOUT_R = (150.0, -70.0), 12.0
def ring_piece(q):
    return [(ROUNDABOUT[0] + ROUNDABOUT_R * math.cos((q + t / 6) * math.pi / 2),
             ROUNDABOUT[1] + ROUNDABOUT_R * math.sin((q + t / 6) * math.pi / 2)) for t in range(7)]
RING = [(f"ring {q}", "Rond-point", ring_piece(q),
         {"nombre_de_voies": 2, "largeur_de_chaussee": 7.0, "urbain": False, "importance": "4", "sens_de_circulation": "Sens direct"})
        for q in range(4)] + [
       ("to the ring", "Route à 1 chaussée", [(150, -2), (150, -30), (150, -58)],
        {"nombre_de_voies": 2, "largeur_de_chaussee": 5.0, "urbain": False, "importance": "4", "sens_de_circulation": "Double sens"})]
# The heights the data give a road's points: the ground's, but where they are said here (-1000: not known).
HEIGHTS = {"tunnel": -1000.0, "single tunnel": -1000.0, "bridge": -1000.0, "culvert": -1000.0, "footbridge": -1000.0, "footbridge beyond": -1000.0}
STREAM = [(300, -280), (290, -150), (282, -40), (280, 3), (275, 100), (270, 250)]
RIVER = [(RAVINE_X, -300), (RAVINE_X, -100), (RAVINE_X, 0), (RAVINE_X, 100), (RAVINE_X, 300)]
LAMP, BARGE = (-207.5, 2.5), -192.5          # a pixel of the surface model on the deck, and a column of them
WOOD, CONIFERS = box(220, -260, 420, -40), box(-300, -150, -200, -50)
PARK = box(-300, -300, 500, 300)                    # a regional park the road comes into, west of the ravine
# The normals of the station that says them: mean temperatures and days of rain, January first.
MEAN_C = [5.1, 5.6, 8.0, 10.2, 13.6, 16.6, 18.8, 18.7, 15.9, 12.6, 8.4, 5.6]
LOW_C = [1.6, 1.4, 3.2, 4.8, 8.2, 11.0, 12.9, 12.8, 10.0, 7.5, 4.0, 2.0]
HIGH_C = [8.0, 9.2, 12.5, 15.6, 19.0, 22.3, 24.9, 24.9, 21.0, 16.4, 11.4, 8.6]
RAIN_DAYS = [12.0, 10.5, 10.0, 9.5, 9.0, 7.5, 6.5, 7.0, 8.0, 11.5, 13.0, 13.5]
POPLARS = box(300, 60, 370, 130)                     # a poplar plantation south of the single lane, its rows 7 m apart
# What is built at the water: a pontoon out into the pond from its east shore, a weir across the river, a quay
# along its west bank, a slipway into the pond (the BD TOPO's natures and nature_detaillee), and a pontoon too far.
WORKS = [("Quai", "Ponton", [(-276, 70), (-296, 70)]), ("Barrage", "Seuil", [(-209, 150), (-191, 150)]),
         ("Quai", None, [(-206.5, 170), (-206.5, 230)]), ("Quai", "Cale", [(-300, 106), (-300, 116)]),
         ("Quai", "Ponton", [(480, -290), (495, -290)])]
ORCHARD, POND = box(-120, 40, -60, 100), box(-330, 60, -280, 110)
BATHING = box(-345, 75, -305, 100)                   # a bathing place on the pond's west shore, half in its water
BATHING_POINT = box(-277.5, 82.5, -272.5, 87.5)      # and one by its east shore, a square of 5 m around a point
HEDGES = [[(-380, 85), (-300, 85)],          # into the pond
          [(0, 4.2), (120, 4.2)],            # along the road, a step from its shoulder, and across the path
          [(205, 240), (265, 240)]]          # under the tall trees of an avenue
AVENUE = box(200, 235, 270, 245)
WHEAT, MEADOW = box(-200, 120, 180, 280), box(-190, 20, -130, 110)
VINES, VINES_FIELD = box(380, 160, 440, 220), box(380, 230, 440, 290)       # a vineyard the BD TOPO has, one the RPG has
VILLAGE = box(-150, -130, 100, 60)
# outline, nature, usage, height
BUILDINGS = [
    (box(-120, -14, -110, -6), "Indifférenciée", "Résidentiel", 6.5),
    (box(-90, 6, -80, 16), "Indifférenciée", "Résidentiel", 5.5),
    (box(-60, -16, -50, -7), "Indifférenciée", "Résidentiel", 7.0),
    (box(-20, 7, -10, 17), "Indifférenciée", "Résidentiel", 6.0),
    (box(10, -17, 20, -8), "Indifférenciée", "Résidentiel", 8.0),
    (box(40, 3, 50, 11), "Indifférenciée", "Résidentiel", 6.0),          # three metres from the middle of the road
    (box(70, -15, 80, -6), "Indifférenciée", "Résidentiel", 5.0),
    (box(-30, -60, -22, -50), "Indifférenciée", "Résidentiel", 6.0),
    (box(-105, 6, -96, 15), "Indifférenciée", "Résidentiel", 6.0),
    (box(-75, -15, -66, -7), "Indifférenciée", "Résidentiel", 5.5),
    (box(-48, 6, -40, 14), "Indifférenciée", "Résidentiel", 6.5),
    (box(25, 6, 34, 15), "Indifférenciée", "Résidentiel", 6.0),
    (box(55, -16, 64, -8), "Indifférenciée", "Résidentiel", 7.0),
    (box(85, 6, 94, 14), "Indifférenciée", "Résidentiel", 5.5),
    (box(150, 60, 170, 75), "Indifférenciée", "Agricole", 7.0),
    (box(-5, -45, 15, -25), "Eglise", "Religieux", 14.0),
]
# OpenStreetMap's points of interest: what (node or way), where, its tags. The last bench is too far from the road.
POIS = [
    ("node", (-15.0, 9.0), {"amenity": "cafe", "name": "Café de la Place"}),
    ("node", (15.0, -10.0), {"shop": "bakery", "name": "Boulangerie  Martin"}),
    ("node", (75.0, -8.0), {"shop": "hairdresser"}),
    ("way", (45.0, 7.0), {"amenity": "restaurant", "name": "Auberge du Pont", "building": "yes"}),
    ("node", (120.0, 7.0), {"amenity": "bench"}),
    ("node", (-160.0, 40.0), {"leisure": "picnic_table"}),
    ("node", (5.0, -20.0), {"amenity": "drinking_water"}),
    ("node", (0.0, 250.0), {"amenity": "bench"}),
    ("node", (30.0, -30.0), {"amenity": "post_box"}),
]
# What the land registry's files say of five of the houses (by their place in BUILDINGS): walls, roof, floors, the
# year they stood by, and how high the roof rises above the gutter.
LOOKS = {
    0: ("10", "10", 2, "1850-01-01Z", 3.5),          # stone under tiles
    2: ("24", "20", 2, "1910-01-01Z", 3.0),          # millstone and brick under slate
    4: ("30", "40", 3, "1972-01-01Z", 0.2),          # concrete, a flat roof
    6: ("50", "10", 1, "1995-01-01Z", 2.5),          # blocks under tiles
    10: ("40", "10", 2, "1930-01-01Z", 3.2),         # brick under tiles
}
HIPPED_HOUSE = 6                             # the LiDAR sees the roof of this house, and it is hipped
# The colours the orthophotos show the roofs in: tiles but for the slate of house 2 and the terrace of house 4.
ROOFS = {2: (70, 76, 94), 4: (142, 140, 136)}
TILES_SEEN, FIELDS_SEEN = (112, 80, 70), (104, 118, 78)
CROWNS = [(190, 60), (-180, -40)]            # two trees that stand alone
CEMETERY = box(20, -80, 70, -50)
MAIN_LINE = {"nature": "Voie ferrée principale", "etat_de_l_objet": "En service", "nombre_de_voies": 2, "electrifie": True, "largeur": "Normale"}
# name, points, properties, the heights the data give (None: the ground's)
RAILWAYS = [
    ("main line west", [(-500, -200), (-400, -200), (-300, -200), (-226, -200)], {**MAIN_LINE, "position_par_rapport_au_sol": "0"}, None),
    ("main line bridge", [(-226, -200), (-200, -200), (-174, -200)], {**MAIN_LINE, "position_par_rapport_au_sol": "1"}, -1000.0),
    ("main line east", [(-174, -200), (0, -200), (200, -200), (400, -200), (500, -200)], {**MAIN_LINE, "position_par_rapport_au_sol": "0"}, None),
    ("branch", [(310, -300), (314, -200), (318, -60), (322, 0), (326, 150), (330, 300)],
     {"nature": "Voie ferrée principale", "etat_de_l_objet": "En service", "nombre_de_voies": 1, "electrifie": False, "largeur": "Normale", "position_par_rapport_au_sol": "0"}, None),
    ("disused", [(-480, 250), (-300, 280)],
     {"nature": "Sans objet", "etat_de_l_objet": "Non exploité", "nombre_de_voies": 1, "electrifie": False, "largeur": "Normale", "position_par_rapport_au_sol": "0"}, None),
]
CROSS, PYLON = (-160, -6), (350, 150)
WIRE = [(-450, 180), (350, 150), (480, 140)]
# Enedis's network: a medium line from the south to the transformer's tower, and from there a low one across the
# road to the house of the street, along whose wall it runs; the poles Enedis knows (none at the tower, one a little
# off the low line's bend), and one far from any line.
MEDIUM_LINE = [(-100, -250), (-100, -140), (-100, -30)]
LOW_LINE = [(-100, -30), (-70, -15), (-20, 6.8), (-15, 6.8), (-10.2, 6.8)]
POLES = [(-100, -250), (-100, -140), (-71.5, -15.5), (300, -250)]
CALVARY, VIRGIN, WASH_HOUSE, FOUNTAIN, MEMORIAL = (-138, 9), (102, -11), (287, -62), (6, -21), (-15, -22)
# nature, points
WALLS = [("Mur", [(-48, -5), (-30, -5), (-10, -5), (8, -5)]),          # along the street, at the edge of its pavement
         ("Mur de soutènement", [(-300, 6), (-270, 6.5), (-240, 6)]),  # the country road's verge, the track through it
         ("Mur", [(200, -25), (200, 25)]),                             # across the single lane
         ("Pont", [(-226, -3.5), (-174, -3.5)]),                       # the bridge's parapet
         ("Ruines", [(140, 40), (160, 42), (175, 55)])]                # the walls of a ruin beyond the village
# road, number, where: a marker of the ridden road by the ravine (on each side of it), one of another road on the track
MARKERS = [("D914", "3", (-300, 0)), ("D914", "3", (-300, 1)), ("D915", "4", (-250, 40))]
PASS = (330, 20)
POOL, GARDEN_POOL = box(120, 25, 132, 33), box(-118, -30, -110, -24)
CAMPSITE = box(140, 45, 195, 110)        # a campsite south of the single lane
CAR_PARK = box(-95, -142, -65, -118)     # a car park north of the one-way street, its aisle from it
STREET_PARKING = box(150, 6, 175, 26)    # one beside the street that leaves the village, OpenStreetMap's only
TENNIS, FOOTBALL = box(140, -60, 158, -24), box(-120, 150, -20, 215)
TRANSFORMER, TOWN_HALL = (-100, -30), box(-60, -16, -50, -7)          # a tower by the side street; the house that is the town hall


def canopy(x, z):
    """What stands on the ground at a point, metres: woods, an avenue, roofs, the two lone trees; the road's bridge, a lamp
    post on it, and a barge on the river seen beside it."""
    if BRIDGE[0] < x < BRIDGE[1] and abs(z - road_z(x)) < 3.5:
        if abs(x - BARGE) < 1: return 3.0
        return deck(x) - ground(x, z) + (6.0 if abs(x - LAMP[0]) < 1 and abs(z - LAMP[1]) < 1 else 0.0)
    for ring in (WOOD, CONIFERS):
        if within(ring, x, z): return 12.0 + 3.0 * math.sin(x / 7) * math.cos(z / 9)
    if within(AVENUE, x, z): return 14.0
    if within(POPLARS, x, z): return 20.0 + 2.0 * math.cos((x - 303.5) / 7 * 2 * math.pi) * math.cos((z - 63.5) / 7 * 2 * math.pi)
    for ring, _, _, height in BUILDINGS:
        if within(ring, x, z): return height
    for cx, cz in CROWNS:
        if abs(x - cx) < RES and abs(z - cz) < RES: return 9.0
    return 0.0


# ---------------------------------------------------------------- the same, as the sources give it
def lambert(x, z): return [E0 + x, N0 - z]

def feature(properties, kind, coordinates):
    return {"type": "Feature", "properties": properties, "geometry": {"type": kind, "coordinates": coordinates}}

def polygon(properties, ring): return feature(properties, "Polygon", [[lambert(x, z) for x, z in ring]])

def line(properties, points): return feature(properties, "LineString", [lambert(x, z) for x, z in points])

def point(properties, at): return feature(properties, "Point", lambert(*at))


def looks(n):
    """The BD TOPO's attributes of a building's looks, as it gives them: the walls' and the roof's materials, the
    floors, the year, the altitudes of the roof (its lowest at the gutter)."""
    if n not in LOOKS:
        return {"materiaux_des_murs": None, "materiaux_de_la_toiture": None, "nombre_d_etages": None, "date_d_apparition": None,
                "altitude_minimale_toit": None, "altitude_maximale_toit": None}
    walls, roof, floors, year, rise = LOOKS[n]
    ring, _, _, height = BUILDINGS[n]
    gutter = round(min(ground(x, z) for x, z in ring) + height, 1)
    return {"materiaux_des_murs": walls, "materiaux_de_la_toiture": roof, "nombre_d_etages": floors, "date_d_apparition": year,
            "altitude_minimale_toit": gutter, "altitude_maximale_toit": round(gutter + rise, 1)}


def layers(motorway=False, roundabout=False, tunnel=False, unsaid_=False):
    roads = [road for road in ROADS if not (tunnel and road[0] == "single beyond")] + (THROUGH_THE_RIDGE if tunnel else [])
    if unsaid_:
        # The street with its heights wrong, every five metres.
        roads = [(name, nature, along_the_road(-135, 100, 5) if name == "village" else points, properties)
                 for name, nature, points, properties in roads]
    said = lambda name, x, z: HEIGHTS.get(name, round(ground(x, z) + (wrong(x) if unsaid_ and name == "village" else 0.0), 2))
    return {
        "route": [feature({"nature": nature, "etat_de_l_objet": "En service", "position_par_rapport_au_sol": "0", **properties},
                          "LineString", [lambert(x, z) + [said(name, x, z)] for x, z in points])
                  for name, nature, points, properties in roads + (MOTORWAY if motorway else []) + (RING if roundabout else [])],
        "batiment": [polygon({"nature": nature, "usage_1": usage, "construction_legere": False, "hauteur": height, **looks(n)}, ring)
                     for n, (ring, nature, usage, height) in enumerate(BUILDINGS)],
        "vegetation": [polygon({"nature": "Bois"}, WOOD), polygon({"nature": "Forêt fermée de conifères"}, CONIFERS),
                       polygon({"nature": "Verger"}, ORCHARD), polygon({"nature": "Vigne"}, VINES),
                       polygon({"nature": "Peupleraie"}, POPLARS)],
        "foret": [polygon({"tfv": "Forêt fermée de châtaignier pur", "essence": "Châtaignier"}, WOOD),
                  polygon({"tfv": "Forêt fermée de douglas pur", "essence": "Douglas"}, CONIFERS),
                  polygon({"tfv": "Peupleraie", "essence": "Peuplier"}, POPLARS),
                  polygon({"tfv": "Forêt fermée à mélange de feuillus", "essence": "Feuillus"}, box(-480, 200, -420, 280))],
        "haie": [line({}, points) for points in HEDGES],
        "eau": [polygon({"nature": "Plan d'eau"}, POND), polygon({"nature": "Cours d'eau"}, box(RAVINE_X - 6, -300, RAVINE_X + 6, 300))],
        "cours": [line({"nature": "Ecoulement naturel", "position_par_rapport_au_sol": "0", "persistance": "Permanent"}, STREAM),
                  line({"nature": "Ecoulement naturel", "position_par_rapport_au_sol": "0", "persistance": "Permanent",
                        "cpx_toponyme_de_cours_d_eau": "le Ru"}, RIVER)],
        "ponctuel": [point({"nature": "Croix", "hauteur": None}, CROSS), point({"nature": "Calvaire", "hauteur": None}, CALVARY),
                     point({"nature": "Transformateur", "hauteur": None}, TRANSFORMER),
                     point({"nature": "Croix", "nature_detaillee": "Vierge", "hauteur": None}, VIRGIN)],
        "lineaire": [line({"nature": nature, "etat_de_l_objet": "En service"}, points) for nature, points in WALLS]
                    + [line({"nature": nature, "nature_detaillee": detail, "etat_de_l_objet": "En service"}, points)
                       for nature, detail, points in WORKS],
        "hydro_detail": [point({"nature": "Lavoir", "toponyme": None}, WASH_HOUSE), point({"nature": "Fontaine", "toponyme": None}, FOUNTAIN),
                         point({"nature": "Source", "toponyme": None}, (300, -200))],
        "oro_detail": [point({"nature": "Col", "toponyme": "Col des Essais"}, PASS), point({"nature": "Vallée", "toponyme": "Vallée du Ru"}, (300, -100))],
        "repere": [point({"route": road, "numero": number, "type_de_pr": "PR", "statut": "PR valide", "cote": "U"}, at) for road, number, at in MARKERS],
        "pylone": [point({"hauteur": 30.0}, PYLON)],
        "ligne": [line({"voltage": "63 kV"}, WIRE)],
        "reservoir": [],
        "habitation": [polygon({"nature": "Lieu-dit habité", "toponyme": NAME, "importance": "5",
                                "commune": NAME.upper().replace("-", " ")}, VILLAGE)],
        "cimetiere": [polygon({"nature": "Civil", "toponyme": None}, CEMETERY)],
        "transport": [polygon({"nature": "Parking", "nature_detaillee": None}, CAR_PARK)],
        "voie_ferree": [feature(properties, "LineString", [lambert(x, z) + [round(ground(x, z), 2) if fixed is None else fixed] for x, z in points])
                        for _, points, properties, fixed in RAILWAYS],
        "sport": [polygon({"nature": "Bassin de natation"}, POOL), polygon({"nature": "Terrain de tennis"}, TENNIS),
                  polygon({"nature": "Grand terrain de sport", "nature_detaillee": "Terrain de football"}, FOOTBALL),
                  polygon({"nature": "Grand terrain de sport", "nature_detaillee": "Terrain de rugby"}, box(-190, 160, -130, 220))],
        "zone": [polygon({"categorie": "Sport", "nature": "Baignade surveillée", "toponyme": None}, BATHING),
                 polygon({"categorie": "Sport", "nature": "Baignade surveillée", "toponyme": None}, BATHING_POINT),
                 polygon({"categorie": "Culture et loisirs", "nature": "Aire de détente", "toponyme": None}, box(-120, 110, -90, 130)),
                 polygon({"categorie": "Administratif ou militaire", "nature": "Mairie", "toponyme": "Mairie"}, TOWN_HALL),
                 polygon({"categorie": "Culture et loisirs", "nature": "Camping", "toponyme": "Camping du Ru"}, CAMPSITE),
                 polygon({"categorie": "Sport", "nature": "Centre équestre", "toponyme": None}, box(-190, 112, -170, 118)),
                 polygon({"categorie": "Divers privé", "nature": "Habitation troglodytique", "toponyme": None}, box(248, 28, 252, 32))],
        "estran": [],
        "parc": [polygon({"nature": "Parc naturel régional", "toponyme": "Parc Naturel Régional des Monts du Ru"}, PARK),
                 polygon({"nature": "Site Natura 2000", "toponyme": "Vallée du Ru"}, box(-500, -300, 500, 300))],
        "rpg": [polygon({"code_cultu": "BTH"}, WHEAT), polygon({"code_cultu": "PPH"}, MEADOW), polygon({"code_cultu": "VRC"}, VINES_FIELD)],
    }


def track(spur=False):
    """What somebody rode: the road, as a receiver would have it (a point every fifteen metres, a metre or two
    off). With `spur`, thirty metres back the way it came and on again, at x = -100."""
    points = []
    for i, x in enumerate(range(-380, 371, 15)):
        points.append((x, road_z(x) + 1.5 * math.sin(i * 1.7)))
        if spur and x == -110:
            points += [(b, road_z(b) + 1.0) for b in (-120, -130, -140, -130, -120)]
    return points


def orthophoto_squares():
    """The square kilometres (south-west corners, Lambert-93) the village's houses stand in."""
    return sorted({(int((E0 + x) // 1000) * 1000, int((N0 - z) // 1000) * 1000) for ring, *_ in BUILDINGS for x, z in ring})


def orthophoto(e, n):
    """The orthophoto of a square kilometre as the Géoplateforme serves it: an uncompressed RGB TIFF, a metre a
    pixel, from the north-west corner; the fields, and the roofs."""
    side = 1000
    pixels = bytearray(bytes(FIELDS_SEEN) * side * side)
    for k, (ring, *_) in enumerate(BUILDINGS):
        colour = bytes(ROOFS.get(k, TILES_SEEN))
        xs, zs = [x for x, _ in ring], [z for _, z in ring]
        for c in range(int(E0 + min(xs) - e) - 1, int(E0 + max(xs) - e) + 2):
            for r in range(int(n + side - (N0 - min(zs))) - 1, int(n + side - (N0 - max(zs))) + 2):
                if 0 <= c < side and 0 <= r < side and within(ring, e + c + 0.5 - E0, N0 - (n + side - r - 0.5)):
                    pixels[(r * side + c) * 3:(r * side + c) * 3 + 3] = colour
    tags = [(256, 4, side), (257, 4, side), (258, 3, 8), (259, 3, 1), (262, 3, 2), (273, 4, 0), (277, 3, 3), (278, 4, side), (279, 4, len(pixels))]
    start = 8 + 2 + 12 * len(tags) + 4
    head = b"II*\x00" + struct.pack("<I", 8) + struct.pack("<H", len(tags))
    head += b"".join(struct.pack("<HHII", tag, kind, 1, start if tag == 273 else value) for tag, kind, value in tags)
    return head + struct.pack("<I", 0) + bytes(pixels)


def build(directory, motorway=False, spur=False, sunken=False, embankment_=False, roundabout=False, tunnel=False,
          unsaid_=False):
    """Writes the track and the cache into `directory`; returns (gpx, cache). With `motorway`, the other village;
    with `spur`, the track goes out and back on itself once; with `sunken`, the single lane runs in a sunken lane;
    with `embankment_`, the single track runs on an embankment; with `roundabout`, a roundabout stands north of the
    village's road; with `tunnel`, the single lane goes through a ridge in a tunnel; with `unsaid_`, through a spur
    and over a gully the data say nothing of."""
    cache = os.path.join(directory, "cache")
    os.makedirs(cache, exist_ok=True)
    w, h = 2 * HALF_X // RES, 2 * HALF_Z // RES
    def write(name, data, mode="w"):
        with open(os.path.join(cache, name), mode) as out: out.write(data)
    write("dem.json", json.dumps({"bbox": [E0 - HALF_X, N0 - HALF_Z, E0 + HALF_X, N0 + HALF_Z], "w": w, "h": h, "res": RES}))
    def land(x, z):
        return (ground(x, z) - (lane(x, z) if sunken else 0.0) + (embankment(x, z) if embankment_ else 0.0)
                + (ridge(x, z) if tunnel else 0.0) + (unsaid(x, z) if unsaid_ else 0.0))
    mnt, mns = array.array("f"), array.array("f")
    for r in range(h):
        z = -HALF_Z + (r + 0.5) * RES
        for c in range(w):
            x = -HALF_X + (c + 0.5) * RES
            mnt.append(land(x, z)); mns.append(max(land(x, z) + canopy(x, z), ground(x, z) if unsaid_ and deck_seen(x, z) else -1e9))
    write("mnt.bil", mnt.tobytes(), "wb")
    write("mns.bil", mns.tobytes(), "wb")
    # The LiDAR's squares of 250 m, a metre a pixel: what the surface model has, from one of its pixels to the
    # next as smoothly as the importer samples it; nothing seen beyond the area, nor on the houses but one, whose
    # roof is hipped; and the ground.
    os.makedirs(os.path.join(cache, "lidar"), exist_ok=True)
    def stands(x, z):
        fx, fz = (x + HALF_X) / RES - 0.5, (z + HALF_Z) / RES - 0.5
        c, r = int(math.floor(fx)), int(math.floor(fz))
        tx, tz = fx - c, fz - r
        at = lambda c, r: mns[min(max(r, 0), h - 1) * w + min(max(c, 0), w - 1)] - mnt[min(max(r, 0), h - 1) * w + min(max(c, 0), w - 1)]
        return (at(c, r) * (1 - tx) + at(c + 1, r) * tx) * (1 - tz) + (at(c, r + 1) * (1 - tx) + at(c + 1, r + 1) * tx) * tz
    side = 250
    for e in range(E0 - HALF_X, E0 + HALF_X, side):
        for n in range(N0 - 500, N0 + 500, side):
            heights = array.array("f")
            for r in range(side):
                z = N0 - (n + side - r - 0.5)
                for c in range(side):
                    x = e + c + 0.5 - E0
                    heights.append(round(stands(x, z), 2) if abs(x) < HALF_X and abs(z) < HALF_Z else -9999.0)
            for house, (ring, _, _, tall) in enumerate(BUILDINGS):
                (x0, z0), (x1, z1) = ring[0], ring[2]
                for r in range(max(int(N0 - z1 - n), 0), min(int(N0 - z0 - n) + 1, side)):
                    z = N0 - (n + side - (side - 1 - r) - 0.5)
                    row = side - 1 - r
                    for c in range(max(int(E0 + x0 - e), 0), min(int(E0 + x1 - e) + 1, side)):
                        x = e + c + 0.5 - E0
                        if not within(ring, x, z): continue
                        u, v = abs(x - (x0 + x1) / 2), abs(z - (z0 + z1) / 2)
                        hipped = round(tall + 2.5 - 0.7 * max(v, u - (abs(x1 - x0) - abs(z1 - z0)) / 2), 2)
                        heights[row * side + c] = hipped if house == HIPPED_HOUSE else -9999.0
            write(os.path.join("lidar", f"{e}_{n}.bil"), heights.tobytes(), "wb")
            # And the ground itself, as it is, a metre a pixel.
            ground_seen = array.array("f")
            for r in range(side):
                z = N0 - (n + side - r - 0.5)
                for c in range(side):
                    x = e + c + 0.5 - E0
                    ground_seen.append(round(land(x, z), 2) if abs(x) < HALF_X and abs(z) < HALF_Z else -9999.0)
            write(os.path.join("lidar", f"mnt-{e}_{n}.bil"), ground_seen.tobytes(), "wb")
    for name, features in layers(motorway, roundabout, tunnel, unsaid_).items(): write(f"{name}.json", json.dumps(features))
    os.makedirs(os.path.join(cache, "ortho"), exist_ok=True)
    for e, n in orthophoto_squares():
        with open(os.path.join(cache, "ortho", f"{e}_{n}.tif"), "wb") as out: out.write(orthophoto(e, n))
    l93 = projection()
    # OpenStreetMap's points of interest, as Overpass answers (`out center tags`): nodes, and a way by its centre.
    elements = []
    for n, (kind, at, tags) in enumerate(POIS):
        lat, lon = unproject(l93, *lambert(*at))
        where = {"lat": round(lat, 7), "lon": round(lon, 7)}
        elements.append({"type": kind, "id": n + 1, **(where if kind == "node" else {"center": where}), "tags": tags})
    write("osm-pois.json", json.dumps({"elements": elements}))
    # And its post office, named as OpenStreetMap does.
    lat, lon = unproject(l93, *lambert(29.5, 8.0))
    write("osm-offices.json", json.dumps({"elements": [
        {"type": "node", "id": 401, "lat": round(lat, 7), "lon": round(lon, 7),
         "tags": {"amenity": "post_office", "name": "Villeneuve", "brand": "La Poste"}}]}))
    # What else OpenStreetMap has (`out tags geom`): the war memorial, the wash house again, the pool of a garden.
    def node(n, at, tags):
        lat, lon = unproject(l93, *lambert(*at))
        return {"type": "node", "id": n, "lat": round(lat, 7), "lon": round(lon, 7), "tags": tags}
    def way(n, ring, tags):
        geometry = [dict(zip(("lat", "lon"), (round(v, 7) for v in unproject(l93, *lambert(x, z))))) for x, z in ring]
        return {"type": "way", "id": n, "geometry": geometry, "tags": tags}
    # The bridges OpenStreetMap knows: the ravine's, of stone arches, with its name.
    write("osm-bridges.json", json.dumps({"elements": [
        way(201, along_the_road(-226, -174), {"highway": "secondary", "bridge": "yes", "bridge:name": "Pont du Ru",
                                             "bridge:structure": "arch"})]}))
    write("osm-extras.json", json.dumps({"elements": [
        node(101, MEMORIAL, {"historic": "memorial", "memorial": "war_memorial"}),
        node(102, (WASH_HOUSE[0] + 3, WASH_HOUSE[1] - 2), {"amenity": "lavoir"}),
        way(103, GARDEN_POOL, {"leisure": "swimming_pool"})]}))
    # What it paints on the road and sets beside it: a crossing of the village's street (and one not marked),
    # a speed table; a bus stop with its shelter, a fire hydrant, a post box.
    write("osm-markings.json", json.dumps({"elements": [
        node(301, (-20, 0.4), {"highway": "crossing", "crossing": "marked"}),
        node(302, (-60, 0.3), {"highway": "crossing", "crossing": "unmarked"}),
        node(303, (-110, 0.0), {"traffic_calming": "table"}),
        node(304, (-90, 7.0), {"highway": "bus_stop", "name": "Mairie", "shelter": "yes"}),
        node(305, (10, -6.0), {"emergency": "fire_hydrant"}),
        node(306, (-40, 6.5), {"amenity": "post_box"})]}))
    # The highway code's: a stop where the side street comes in, one far from the road, a school, and the limit.
    write("osm-signs.json", json.dumps({"elements": [
        node(501, (-40, -9), {"highway": "stop"}), node(502, (-40, -90), {"highway": "stop"}),
        node(503, (-85, 25), {"amenity": "school"}),
        way(504, along_the_road(-180, -20), {"highway": "secondary", "maxspeed": "50"}),
        way(505, along_the_road(-20, 180), {"highway": "secondary", "maxspeed": "30"})]}))
    # The weather there: two stations of Météo-France, the nearer one's sheet without its rain (as some are), the
    # other's whole, 300 m higher than the village (its temperatures come down by 6.5 °C a kilometre).
    os.makedirs(os.path.join(cache, "meteo"), exist_ok=True)
    lat, lon = unproject(l93, E0, N0)
    write("meteo/stations.geojson", json.dumps({"type": "FeatureCollection", "features": [
        {"type": "Feature", "properties": {"num": "99001001", "nom": "VILLENEUVE"}, "geometry": {"type": "Point", "coordinates": [lon, lat]}},
        {"type": "Feature", "properties": {"num": "99002001", "nom": "LES ESSAIS"}, "geometry": {"type": "Point", "coordinates": [lon + 0.05, lat]}}]}))
    def sheet(name, num, alt, rain):
        rows = [f"FICHE CLIMATOLOGIQUE;", ";", "Statistiques  1991-2020  et  records;",
                f"{name}      Indicatif : {num}, alt : {alt}m, lat : 46°18'00\"N, lon : 02°12'00\"W;", "",
                "            ;     Janv.;     Févr.;      Mars;     Avril;       Mai;      Juin;     Juil.;      Août;     Sept.;      Oct.;      Nov.;      Déc.;     Année;",
                "", "Température moyenne (Moyenne en °C);",
                "            ;" + ";".join(f"{t:10}" for t in MEAN_C) + ";      12.0;", "",
                "Température minimale (Moyenne en °C);",
                "            ;" + ";".join(f"{t:10}" for t in LOW_C) + ";       7.0;", "",
                "Température maximale (Moyenne en °C);",
                "            ;" + ";".join(f"{t:10}" for t in HIGH_C) + ";      17.0;", ""]
        if rain:
            rows += ["Nombre moyen de jours avec;", "Rr >=  1 mm ;" + ";".join(f"{d:10}" for d in RAIN_DAYS) + ";     120.0;"]
        return "\r\n".join(rows) + "\r\n"
    write("meteo/FICHECLIM_99001001.data", sheet("VILLENEUVE (99)", "99001001", 10, False))
    write("meteo/FICHECLIM_99002001.data", sheet("LES ESSAIS (99)", "99002001", 310, True))
    # Its fences: wire along the meadow, pickets in front of a house of the street, one across the road (cut there),
    # one too far away.
    write("osm-fences.json", json.dumps({"elements": [
        way(401, [(-190, 20), (-130, 20)], {"barrier": "fence"}),
        way(402, [(-20, 18.5), (-10, 18.5)], {"barrier": "fence", "fence_type": "pickets"}),
        way(403, [(120, -30), (120, 30)], {"barrier": "fence", "fence_type": "wood"}),
        way(404, [(-480, -280), (-470, -280)], {"barrier": "fence"})]}))
    def lonlat(x, z):
        lat, lon = unproject(l93, *lambert(x, z))
        return [round(lon, 7), round(lat, 7)]
    write("enedis.json", json.dumps({
        "medium": {"updated": "2026-07-03", "geometries": [{"type": "LineString", "coordinates": [lonlat(*p) for p in MEDIUM_LINE]}]},
        "low": {"updated": "2026-07-06", "geometries": [{"type": "LineString", "coordinates": [lonlat(*p) for p in LOW_LINE]}]},
        "poles": {"updated": "2026-07-07", "geometries": [{"type": "Point", "coordinates": lonlat(*p)} for p in POLES]}}))
    # Its car parks: the BD TOPO's again (kept once), one beside the street it does not have, one underground.
    write("osm-parkings.json", json.dumps({"elements": [
        way(501, CAR_PARK, {"amenity": "parking", "parking": "surface"}),
        way(502, STREET_PARKING, {"amenity": "parking", "parking": "street_side"}),
        way(503, box(-140, 30, -120, 50), {"amenity": "parking", "parking": "underground"})]}))
    gpx = os.path.join(directory, "track.gpx")
    with open(gpx, "w", encoding="utf-8") as out:
        out.write(f'<?xml version="1.0" encoding="UTF-8"?>\n<gpx version="1.1" creator="rustine tests"><trk><name>{NAME}</name><trkseg>\n')
        at = (46.3, -2.2)
        for x, z in track(spur):
            at = unproject(l93, E0 + x, N0 - z, *at)
            out.write(f'<trkpt lat="{at[0]:.7f}" lon="{at[1]:.7f}"></trkpt>\n')
        out.write("</trkseg></trk></gpx>\n")
    return gpx, cache
