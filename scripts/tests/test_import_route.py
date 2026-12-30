"""import-route.py, tried on a village that does not exist (village.py): offline, and in a few seconds.

    python3 -m unittest discover -s scripts/tests          (part of `make check`)

The route it makes of the village is kept beside this file, village.route.json, and the importer has to write
the same bytes again: a change to the pipeline that was not meant to change a route shows here, and one that was
shows exactly what it changed. After such a change, look at the difference (the failure lists which parts of the
file moved; scripts/route-diff.py says more), then:

    UPDATE_GOLDEN=1 python3 -m unittest discover -s scripts/tests

The village is a route like any other: `rustine --demo --route scripts/tests/village.route.json` rides it. The one
whose single lane goes through a ridge, village-tunnel.route.json, is kept the same way (the game's tests draw its
tunnel).
"""
import ast, base64, calendar, json, math, os, struct, subprocess, sys, tempfile, unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import village

HERE = os.path.dirname(os.path.abspath(__file__))
GOLDEN = os.path.join(HERE, "village.route.json")
# The village whose single lane goes through a ridge (`ThroughATunnel`), kept too: the game's tests draw its tunnel.
TUNNEL_GOLDEN = os.path.join(HERE, "village-tunnel.route.json")
ROAD, MOTORWAY, TRACK, PATH, STREAM = range(5)
GRASS, CROP, MEADOW, FOREST, WATER, GARDEN, ORCHARD = range(7)
VINEYARD = 11
SAND = 14
BROADLEAF, CONIFER, HEDGE, FRUIT_TREE, OLIVE_TREE, PINE = range(6)
ROAD_HALF = 2.75


def imported(motorway=False, spur=False, sunken=False, embankment=False, roundabout=False, tunnel=False, unsaid=False):
    """The village's route as the importer writes it now: the bytes of the file, and what it printed. With
    `motorway`, the other village's; with `spur`, from a track that goes out and back on itself once; with
    `sunken`, the village whose single lane is a sunken lane; with `roundabout`, with a roundabout by it; with
    `tunnel`, the village whose single lane goes through a ridge in a tunnel; with `unsaid`, through a spur and over
    a gully the data say nothing of."""
    with tempfile.TemporaryDirectory() as directory:
        gpx, cache = village.build(directory, motorway, spur, sunken, embankment, roundabout, tunnel, unsaid)
        out = os.path.join(directory, "village.route.json")
        run = subprocess.run([sys.executable, village.IMPORTER, gpx, out, cache], capture_output=True, text=True)
        if run.returncode != 0:
            raise AssertionError(f"import-route.py failed:\n{run.stdout}\n{run.stderr}")
        with open(out, "rb") as written: return written.read(), run.stdout


def to_segment(x, z, a, b):
    dx, dz = b[0] - a[0], b[1] - a[1]
    t = max(0.0, min(1.0, ((x - a[0]) * dx + (z - a[1]) * dz) / (dx * dx + dz * dz or 1e-9)))
    return math.hypot(x - a[0] - dx * t, z - a[1] - dz * t)


def off(points, x, z):
    """How far a point is from a line of points."""
    return min(to_segment(x, z, a, b) for a, b in zip(points, points[1:]))


def differences(old, new):
    """Which parts of two routes differ, in a line each."""
    said = []
    for key in sorted(set(old) | set(new)):
        a, b = old.get(key), new.get(key)
        if a == b: continue
        if isinstance(a, dict) and isinstance(b, dict):
            said += [f"{key}.{inner}" for inner in sorted(set(a) | set(b)) if a.get(inner) != b.get(inner)]
        elif isinstance(a, list) and isinstance(b, list):
            same = sum(1 for x, y in zip(a, b) if x == y)
            kept = sum(1 for x in b if x in a) if len(a) + len(b) < 20_000 else None
            said.append(f"{key}: {len(a)} -> {len(b)} entries, {same} unchanged in place"
                        + ("" if kept is None else f", {kept} of the new ones were there before"))
        else:
            said.append(f"{key}: {a!r} -> {b!r}" if a is None or b is None or len(repr(a)) < 60 else key)
    return said


class TheImporter(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.bytes, cls.log = imported()
        cls.route = json.loads(cls.bytes)

    def test_the_pipeline_is_pinned(self):
        if os.environ.get("UPDATE_GOLDEN"):
            with open(GOLDEN, "wb") as kept: kept.write(self.bytes)
        with open(GOLDEN, "rb") as kept: golden = kept.read()
        if golden != self.bytes:
            self.fail("the importer no longer writes scripts/tests/village.route.json as it is kept:\n  "
                      + "\n  ".join(differences(json.loads(golden), self.route) or ["(the same values, written differently)"])
                      + "\nmeant? UPDATE_GOLDEN=1 writes the new one")

    def test_a_bridge_says_its_name_its_make_and_how_high_it_is(self):
        # The ravine's bridge, as OpenStreetMap names it and says it is of arches, over a river nine metres down.
        line = self.route["line"]
        [ravine] = [b for b in self.route["bridges"] if line[b["from"]][0] < village.RAVINE_X < line[b["to"]][0]]
        self.assertEqual(ravine.get("name"), "Pont du Ru")
        self.assertEqual(ravine.get("style"), "arches")
        self.assertAlmostEqual(ravine["high"], village.RAVINE_DEEP, delta=3.0)

    def test_a_power_line_says_its_voltage_and_the_network_its_poles_and_hooks(self):
        # The BD TOPO's line of 63 kV.
        self.assertEqual(self.route["wire_kv"], [63])
        # Enedis's medium line, a pole at each of its points; its low line, a pole where Enedis has one (moved
        # there), at its end by the tower, and hooks along the house's wall; credited.
        [medium] = [l for l in self.route["power"] if l["kind"] == "medium"]
        self.assertEqual([tuple(p) for p in medium["points"]], [(-100.0, -250.0), (-100.0, -140.0), (-100.0, -30.0)])
        self.assertNotIn("walls", medium)
        [low] = [l for l in self.route["power"] if l["kind"] == "low"]
        self.assertEqual(low["points"][:2], [[-100.0, -30.0], [-71.5, -15.5]])
        self.assertEqual(low["walls"], [2, 3, 4])
        for k in low["walls"]:
            self.assertAlmostEqual(low["points"][k][1], 6.9, delta=0.01)
        self.assertTrue(any(s.startswith("Enedis:") and "2026-07-06" in s and "2026-07-07" in s
                            for s in self.route["sources"]))

    def test_a_car_park_is_kept_and_its_aisle_is_no_street(self):
        # The BD TOPO's (OpenStreetMap's again, kept once) and the one beside the street OpenStreetMap alone has;
        # not the one underground.
        boxes = sorted((min(x for x, _ in p), max(x for x, _ in p), min(z for _, z in p), max(z for _, z in p))
                       for p in self.route["car_parks"])
        self.assertEqual(boxes, [(-95.0, -65.0, -142.0, -118.0), (150.0, 175.0, 6.0, 26.0)])
        # Its aisle, and the short piece of road into it, its entrance: no street.
        aisles = [w for w in self.route["roads"] if w.get("parking")]
        self.assertEqual(len(aisles), 2)
        self.assertTrue(all("street" not in w for w in aisles))
        self.assertTrue(any([-80.0, -136.0] in w["points"] for w in aisles))
        self.assertTrue(any(w["points"][0] == [-80.0, -110.0] for w in aisles))
        # Its ground, as it is paved: in squares of 2.5 m, though it lies 120 m from the road, at the LiDAR's height.
        grid, cut = self.route["grid"], fine_of(self.route)
        under = [(i, j) for j in range(grid["nz"]) for i in range(grid["nx"])
                 if under_a_car_park(self.route, i, j) and grid["z0"] + j * grid["cell"] < -100]
        self.assertGreaterEqual(len(under), 6)
        for i, j in under:
            self.assertEqual(cut[j * grid["nx"] + i][0], 4, f"cell {i}, {j}")
        ground = ground_of(self.route)
        for x, z in ((-90.0, -138.0), (-80.0, -130.0), (-70.0, -122.0)):
            self.assertAlmostEqual(ground(x, z), village.ground(x, z), delta=0.15, msg=f"({x}, {z})")

    def test_a_campsite_near_the_road_is_kept(self):
        [camp] = self.route["campsites"]
        xs, zs = [x for x, _ in camp], [z for _, z in camp]
        self.assertAlmostEqual(min(xs), village.CAMPSITE[0][0], delta=0.5)
        self.assertAlmostEqual(max(zs), village.CAMPSITE[2][1], delta=0.5)

    def test_a_track_that_goes_out_and_back_goes_straight_on(self):
        written, log = imported(spur=True)
        route = json.loads(written)
        self.assertIn("out-and-back", log)
        line = route["line"]
        for a, b, c in zip(line, line[1:], line[2:]):
            ahead = (b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1])
            self.assertGreater(ahead, 0.0, f"the line turns back at {b}")
        self.assertAlmostEqual(route["length"], self.route["length"], delta=3.0)

    def test_the_fixture_has_one_of_everything(self):
        route = self.route
        self.assertEqual(route["format"], 1)
        self.assertEqual(route["name"], village.NAME)
        self.assertEqual(route["country"], "FR")
        self.assertFalse(route["closed"])
        self.assertAlmostEqual(route["length"], 750.0, delta=15.0)
        self.assertEqual(len(route["line"]), len(route["geo"]))
        kinds = {way["kind"] for way in route["roads"]}
        self.assertEqual(kinds, {ROAD, TRACK, PATH, STREAM})
        grid = route["grid"]
        cover = base64.b64decode(grid["cover"])
        self.assertEqual(len(cover), grid["nx"] * grid["nz"])
        for kind in (GRASS, CROP, MEADOW, FOREST, WATER, GARDEN, ORCHARD, VINEYARD):
            self.assertIn(kind, cover, f"no cell of cover {kind}")
        trees = {tree[3] for tree in route["trees"]}
        self.assertEqual(trees, {BROADLEAF, CONIFER, HEDGE, FRUIT_TREE})
        # The house that stood on the shoulder was moved back, not left out; the church is a church.
        self.assertEqual(len(route["buildings"]), len(village.BUILDINGS))
        self.assertIn("1 moved back from the road, 0 left out", self.log)
        self.assertIn(2, {building[0] for building in route["buildings"]})
        self.assertEqual({mark["kind"] for mark in route["landmarks"]}, {"pylon", "cross"})
        self.assertEqual(len(route["wires"]), 1)
        self.assertEqual([sign["name"] for sign in route["signs"]], [village.NAME])
        # Asphalt all along: the file then says nothing of surfaces.
        self.assertNotIn("surfaces", route)

    def test_no_tree_stands_on_a_way_in_a_stream_or_in_water(self):
        # The wood knows nothing of the stream that runs through it, nor the conifers of their track, nor the
        # hedge of the pond it ends in: the trees that would stand there are left out, and nothing else is.
        route, grid = self.route, self.route["grid"]
        cover = base64.b64decode(grid["cover"])
        ways = [(way, way["width"] / 2 + (1.0 if way["kind"] in (ROAD, MOTORWAY) else 0.6)) for way in route["roads"] if "heights" not in way]
        for x, z, height, kind in route["trees"]:
            for way, reach in ways:
                self.assertGreaterEqual(off(way["points"], x, z), reach, f"a tree at {x}, {z} stands on a way of kind {way['kind']}")
            i, j = int((x - grid["x0"]) / grid["cell"]), int((z - grid["z0"]) / grid["cell"])
            self.assertNotEqual(cover[j * grid["nx"] + i], WATER, f"a tree at {x}, {z} stands in water")
        self.assertRegex(self.log, r"[1-9]\d* left out on a way or in a stream, [1-9]\d* in the water")
        # What stands along them still does: the stream has its wood on both banks.
        stream = next(way for way in route["roads"] if way["kind"] == STREAM)
        banks = [tree for tree in route["trees"] if off(stream["points"], tree[0], tree[1]) < 8.0]
        self.assertGreater(len(banks), 30)

    def test_no_tree_stands_in_a_house(self):
        # Nor of the houses at the edge of the wood: no trunk inside one, nor against its wall.
        def foot(height, kind):
            return min(max(0.45 * height, 1.2), 1.9) if kind == HEDGE else 1.7 if kind == FRUIT_TREE else 0.6
        for _, _, ring in self.route["buildings"]:
            ring = ring + [ring[0]]
            for x, z, height, kind in self.route["trees"]:
                self.assertFalse(village.within(ring, x, z), f"a tree at {x}, {z} stands in a house")
                self.assertGreaterEqual(off(ring, x, z), foot(height, kind), f"a tree at {x}, {z} stands against a wall")

    def test_a_bush_by_the_road_keeps_its_whole_width_off_it(self):
        # The hedge along the village street is a step from the shoulder: its bushes, which reach the ground and
        # are as wide as they are, are moved back until none hangs over the road (those that would then stand
        # against a house are left out). A trunk may stand closer.
        line = [p[:2] for p in self.route["line"]]
        hedge = [tree for tree in self.route["trees"] if tree[3] == HEDGE and 0 <= tree[0] <= 120 and 0 < tree[1] < 12]
        self.assertGreater(len(hedge), 10)
        for x, z, height, kind in hedge:
            foot = min(max(0.45 * height, 1.2), 1.9)
            self.assertGreaterEqual(off(line, x, z), ROAD_HALF + 0.3 + foot, f"the bush at {x}, {z} hangs over the road")
        self.assertRegex(self.log, r"trees: [1-9]\d* moved back from the road")

    def test_no_tall_bush_stands_under_a_tree(self):
        # The surface model says the avenue's tops where its hedge is: no bush of 14 m, a row of trees instead, a
        # crown apart; and no tall bush anywhere against the leaves of a tree.
        trees = self.route["trees"]
        avenue = [tree for tree in trees if village.within(village.AVENUE, tree[0], tree[1])]
        self.assertGreater(len(avenue), 4)
        self.assertEqual({tree[3] for tree in avenue}, {BROADLEAF})
        self.assertRegex(self.log, r"hedges: [1-9]\d* bushes left out")
        leaves = lambda height: min(max(0.3 * height, 2.0), 6.5)
        for x, z, height, kind in trees:
            if kind != HEDGE: continue
            self.assertLessEqual(height, 5.0)
            if height <= 3.0: continue
            for ox, oz, tall, other in trees:
                if other == BROADLEAF: self.assertGreater(math.dist((x, z), (ox, oz)), leaves(tall) + 1.2)

    def test_a_route_says_what_kind_of_road_it_is(self):
        # The village's road as the data describe it: two lanes and six metres in the country, the street of the
        # village (five metres), then a single lane of 3.5 m. The piece of fifteen metres between the first two
        # is no stretch of its own. The data place the road in the village from x = -135 on; it is a street
        # from where the houses stand along it, a little further. The single lane starts where its road does.
        line = self.route["line"]
        starts = {kind: line[index][0] for index, kind in self.route["profiles"]}
        self.assertEqual([kind for _, kind in self.route["profiles"]], [0, 2, 1])
        self.assertEqual(self.route["profiles"][0][0], 0)
        self.assertTrue(-135.0 <= starts[2] <= -90.0, starts[2])
        self.assertAlmostEqual(starts[1], 100.0, delta=12.0)
        self.assertEqual([width for _, width in self.route["widths"]], [6.0, 5.0, 3.5])
        self.assertEqual([index for index, _ in self.route["widths"]], [index for index, _ in self.route["profiles"]])
        # And the other roads say what is known of them, and nothing of the rest.
        ways = {tuple(way["points"][-1]): way for way in self.route["roads"]}
        street, lane, shallow = ways[(-40.0, 0.0)], ways[(-40.0, -110.0)], ways[(380.0, -120.0)]
        self.assertEqual((street.get("lanes"), street.get("street"), street.get("oneway")), (1, True, None))
        self.assertEqual((lane.get("lanes"), lane.get("street"), lane.get("oneway")), (1, True, 1))
        self.assertEqual((shallow.get("lanes"), shallow.get("street"), shallow.get("oneway")), (2, None, None))
        for way in self.route["roads"]:
            if way["kind"] >= TRACK: self.assertFalse({"lanes", "oneway", "street", "foot"} & set(way))
            self.assertNotIn("foot", way)
        # A track of stones says so, and is as wide as the route's road of stones; one of earth and a path say
        # nothing of what they are made of, nor does a road of asphalt.
        stony = ways[(200.0, 60.0)]
        self.assertEqual((stony["kind"], stony["width"], stony.get("surface")), (TRACK, 3.8, 1))
        self.assertEqual([way for way in self.route["roads"] if "surface" in way], [stony])

    def test_side_roads_reach_the_asphalt(self):
        # A way that comes to the road ends on it, not a few metres short of it: the road that leaves at a
        # shallow angle was cut where it stops running along the route, 6.5 m from its middle.
        line = [p[:2] for p in self.route["line"]]
        for way in self.route["roads"]:
            if way["kind"] > PATH: continue
            points = way["points"]
            for end, before in ((points[0], points[1]), (points[-1], points[-2])):
                d = off(line, *end)
                coming = off(line, *before) > d + 0.5
                self.assertFalse(coming and 2.75 < d < 12.0, f"a way of kind {way['kind']} stops {d:.1f} m from the middle of the road, at {end}")
        shallow = next(way for way in self.route["roads"] if way["points"][-1] == [380.0, -120.0])
        self.assertLess(off(line, *shallow["points"][0]), 1.0)

    def test_a_tunnel_is_never_a_bridge(self):
        # The road that goes under the village's road in a tunnel, at heights the data do not know (-1000): it
        # is not drawn, and nothing of it pulls anything down.
        for way in self.route["roads"]:
            self.assertFalse(all(abs(x + 360) < 1 for x, _ in way["points"]), "the road in the tunnel is drawn")
            self.assertTrue(all(h > -5 for h in way.get("heights", [])), f"a way goes down to {min(way.get('heights', [0]))}")
        self.assertTrue(all(p[2] > -5 for p in self.route["line"]))

    def bridge(self):
        """The points of the line on the road's bridge, and the step between two points."""
        (bridge,) = self.route["bridges"]
        return range(bridge["from"], bridge["to"] + 1), self.route["length"] / (len(self.route["line"]) - 1)

    def test_a_bridge_is_whole_and_above_the_water(self):
        # The road crosses the ravine on a bridge the data place from one bank to the other, and whose heights they
        # do not know: the surface model says how high its deck is, though it sees a lamp post on it and, through a
        # gap, a barge on the river. It is a bridge from bank to bank, at the deck's height, well above the river.
        line, base = self.route["line"], self.route["base"]
        on, _ = self.bridge()
        self.assertAlmostEqual(line[on[0]][0], village.BRIDGE[0], delta=4.5)
        self.assertAlmostEqual(line[on[-1]][0], village.BRIDGE[1], delta=4.5)
        for x, z, y in line:
            if village.BRIDGE[0] + 4.5 < x < village.BRIDGE[1] - 4.5:
                self.assertIn(line.index([x, z, y]), on)
        for k in on:
            x, z, y = line[k]
            self.assertAlmostEqual(y + base, village.deck(x), delta=0.35, msg=f"the deck at x = {x}")
        river = min(on, key=lambda k: abs(line[k][0] - village.RAVINE_X))
        self.assertGreater(line[river][2] + base - village.ground(village.RAVINE_X, 0.0), village.RAVINE_DEEP - 1.5)
        self.assertRegex(self.log, r"bridge at km 0\.\d\d, 5\d m: [\d.]+ m above what it crosses, heights from the surface")

    def test_the_road_comes_to_its_bridge_gently(self):
        line = self.route["line"]
        on, step = self.bridge()
        for k in range(max(on[0] - 30, 1), min(on[-1] + 30, len(line) - 1)):
            grade = (line[k + 1][2] - line[k - 1][2]) / (2 * step)
            self.assertLess(abs(grade), 0.06, f"{grade * 100:.1f} % at x = {line[k][0]}")

    def test_a_bathing_place_is_a_beach_and_a_river_flows(self):
        # On the pond's shore: sand on the land, the pond's water where it reaches. A rest area is not a beach.
        grid = self.route["grid"]
        cover = base64.b64decode(grid["cover"])
        at = lambda x, z: cover[int((z - grid["z0"]) / grid["cell"]) * grid["nx"] + int((x - grid["x0"]) / grid["cell"])]
        self.assertEqual(at(-340, 88), SAND)
        self.assertEqual(at(-315, 88), WATER)
        self.assertNotEqual(at(-105, 120), SAND)
        # The pond's water lies still, the river's flows.
        detail = base64.b64decode(grid["detail"])
        tint = lambda x, z: detail[int((z - grid["z0"]) / grid["cell"]) * grid["nx"] + int((x - grid["x0"]) / grid["cell"])] & 15
        self.assertEqual(tint(-305, 85), 0)
        self.assertEqual(at(village.RAVINE_X, 150), WATER)
        self.assertEqual(tint(village.RAVINE_X, 150), 1)
        # One the BD TOPO marks by a point: a beach around it, as far as the water.
        self.assertEqual(at(-265, 85), SAND)
        self.assertEqual(at(-288, 85), WATER)
        self.assertNotEqual(at(-240, 85), SAND)

    def test_points_of_interest_by_the_road_with_their_names(self):
        pois = self.route["pois"]
        self.assertEqual(sorted({poi["kind"] for poi in pois}), ["bakery", "bench", "bus_stop", "cafe", "calvary", "col", "cycle_route",
                                                                 "hydrant", "lavoir", "marker", "memorial", "park", "picnic", "post_box", "restaurant",
                                                                 "river", "shop", "stables", "statue", "street", "town", "town_end", "townhall",
                                                                 "transformer", "troglodyte", "water"])
        # The bench out in the fields is too far to be seen; a post box among the shops is nothing to draw (those
        # of `osm-markings.json` are).
        self.assertEqual(sum(1 for poi in pois if poi["kind"] == "bench"), 1)
        names = {poi["kind"]: poi.get("name") for poi in pois}
        self.assertEqual(names["cafe"], "Café de la Place")
        self.assertEqual(names["bakery"], "Boulangerie Martin")
        shops = {poi.get("trade"): poi.get("name") for poi in pois if poi["kind"] == "shop"}
        # The hairdresser has no name; the post office says whose it is, not its town.
        self.assertEqual(shops, {"beauty": None, "post": "La Poste"})
        self.assertIsNone(names["bench"])
        self.assertTrue(any("OpenStreetMap" in source for source in self.route["sources"]))

    def test_the_signs_of_the_highway_code_near_the_road(self):
        signs = self.route["road_signs"]
        # The stop by the road, not the one up the side street; the school; where the limit falls to 30, not the 50
        # a village has by itself.
        self.assertEqual([s["kind"] for s in signs], ["limit", "school", "stop"])
        self.assertEqual(signs[0]["number"], 30)
        self.assertLess(abs(signs[0]["x"] + 20), 12)

    def test_the_small_things_of_a_village_once_each(self):
        pois = self.route["pois"]
        kinds = [poi["kind"] for poi in pois]
        # The wash house the BD TOPO and OpenStreetMap both have, the fountain by the drinking water: once each.
        for kind in ("calvary", "statue", "lavoir", "memorial", "water", "transformer", "townhall"):
            self.assertEqual(kinds.count(kind), 1, kind)
        at = {poi["kind"]: (poi["x"], poi["z"]) for poi in pois}
        self.assertEqual(at["calvary"], village.CALVARY)
        self.assertEqual(at["lavoir"], village.WASH_HOUSE)
        # The Virgin the BD TOPO files as a cross is a statue, not a cross.
        self.assertEqual(at["statue"], village.VIRGIN)
        self.assertEqual(sum(1 for mark in self.route["landmarks"] if mark["kind"] == "cross"), 1)

    def test_what_a_rider_reads_by_the_road(self):
        pois, line = self.route["pois"], [p[:2] for p in self.route["line"]]
        signs = {poi["kind"]: poi for poi in pois if poi["kind"] in ("col", "marker", "cycle_route")}
        # The pass, with its height; the marker of the road ridden, not the other road's; the cycle route's sign
        # where the road is part of it, once on these few hundred metres.
        self.assertEqual(signs["col"]["name"], "Col des Essais")
        self.assertAlmostEqual(signs["col"]["number"], village.ground(*village.PASS), delta=1.0)
        self.assertEqual((signs["marker"]["name"], signs["marker"]["number"]), ("D 914", 3))
        self.assertEqual(sum(1 for poi in pois if poi["kind"] == "marker"), 1)
        self.assertEqual(signs["cycle_route"]["name"], "V16")
        self.assertEqual(sum(1 for poi in pois if poi["kind"] == "cycle_route"), 1)
        self.assertLess(signs["cycle_route"]["x"], 100)
        # Each a few metres off the road, on the rider's right (the road goes east: south, +z).
        for sign in signs.values():
            self.assertLess(off(line, sign["x"], sign["z"]), 6.0)
            self.assertGreater(off(line, sign["x"], sign["z"]), ROAD_HALF)

    def test_what_openstreetmap_paints_on_the_road_and_sets_beside_it(self):
        line = self.route["line"]
        step = self.route["length"] / (len(line) - 1)
        def along(x):
            return step * min(range(len(line)), key=lambda k: abs(line[k][0] - x) + abs(line[k][1]))
        # The marked crossing and the table, where they are along the road; not the crossing that is not marked.
        marks = self.route["markings"]
        self.assertEqual(sorted(m["kind"] for m in marks), ["crossing", "table"])
        marks = sorted(marks, key=lambda m: m["kind"])
        self.assertLess(abs(marks[0]["at"] - along(-20)), 4.0)
        self.assertLess(abs(marks[1]["at"] - along(-110)), 4.0)
        # Beside the road: the bus stop, its name and its shelter; the hydrant, the post box.
        things = {poi["kind"]: poi for poi in self.route["pois"] if poi["kind"] in ("bus_stop", "hydrant", "post_box")}
        self.assertEqual(set(things), {"bus_stop", "hydrant", "post_box"})
        self.assertEqual((things["bus_stop"].get("name"), things["bus_stop"].get("number")), ("Mairie", 1))
        self.assertIn("© OpenStreetMap (ODbL)", self.route["sources"])

    def test_a_river_a_street_and_a_ruin_say_what_they_are(self):
        line = [p[:2] for p in self.route["line"]]
        pois = self.route["pois"]
        # The river's name on its sign before the bridge, on the right; the side street's at its corner, not the
        # village's own street.
        rivers = [poi for poi in pois if poi["kind"] == "river"]
        self.assertEqual([poi["name"] for poi in rivers], ["Le Ru"])
        self.assertLess(rivers[0]["x"], village.RAVINE_X, "before the bridge, going east")
        self.assertLess(off(line, rivers[0]["x"], rivers[0]["z"]), 6.0)
        streets = [poi for poi in pois if poi["kind"] == "street"]
        self.assertEqual([poi["name"] for poi in streets], ["Rue de l'Église"])
        self.assertLess(abs(streets[0]["x"] - (-40)), 3.0)
        # The ruin's walls, said to be.
        self.assertEqual(sum(1 for wall in self.route["walls"] if wall.get("ruin")), 1)

    def test_a_village_has_its_signs_where_the_road_comes_in_and_leaves(self):
        # The village bears its commune's name: its sign where the road comes into it, barred where it leaves.
        pois, line = self.route["pois"], [p[:2] for p in self.route["line"]]
        towns = {poi["kind"]: poi for poi in pois if poi["kind"] in ("town", "town_end")}
        self.assertEqual(set(towns), {"town", "town_end"})
        self.assertTrue(all(poi["name"] == village.NAME for poi in towns.values()))
        self.assertLess(towns["town"]["x"], towns["town_end"]["x"], "in, then out, going east")
        self.assertLess(abs(towns["town"]["x"] - (-150)), 15.0)
        self.assertLess(abs(towns["town_end"]["x"] - 100), 15.0)
        for sign in towns.values():
            self.assertLess(off(line, sign["x"], sign["z"]), 6.0)
            self.assertGreater(off(line, sign["x"], sign["z"]), ROAD_HALF)

    def test_the_lidar_sees_the_trees_and_a_roof(self):
        self.assertRegex(self.log, r"trees: \d+ near the road in place of [1-9]\d* the LiDAR saw \(8 squares of 8 flown\)")
        shapes = self.route["roof_shapes"]
        self.assertEqual(len(shapes), len(self.route["buildings"]))
        self.assertEqual([k for k, shape in enumerate(shapes) if shape >= 0], [village.HIPPED_HOUSE])
        self.assertEqual(shapes[village.HIPPED_HOUSE], 3)
        # Its ground: nowhere does the road run below it.
        self.assertIn("the road below the ground beside it: 0 stretches, 0 m\n", self.log)

    def test_the_ground_near_the_road_is_finer_and_whole(self):
        route, grid = self.route, self.route["grid"]
        nx, cell = grid["nx"], grid["cell"]
        cut = fine_of(route)
        coarse = ground_of(route, fine=False)
        line = [p[:2] for p in route["line"]]
        cover = base64.b64decode(grid["cover"])
        self.assertGreater(len(cut), 300)
        for number, (s, nodes) in cut.items():
            i, j = number % nx, number // nx
            middle = (grid["x0"] + (i + 0.5) * cell, grid["z0"] + (j + 0.5) * cell)
            # Under a car park, squares of 2.5 m however far it is.
            if under_a_car_park(route, i, j, touching=True):
                self.assertEqual(s, 4, f"cell {i}, {j} under a car park")
                continue
            d = off(line, *middle)
            # Squares of 2.5 m near the road, of 5 m further, none beyond fifty metres nor in water.
            if abs(d - 25.0) > 1.0: self.assertEqual(s, 4 if d < 25.0 else 2, f"cell {i}, {j}, {d:.0f} m from the road")
            self.assertLessEqual(d, 50.0)
            self.assertNotEqual(cover[number], WATER)
        # The ground there is the LiDAR's: the village's own, but on the road and beside it.
        ground = ground_of(route)
        for x in range(-350, 360, 7):
            for z in (-40.0, -27.0, 21.0, 33.0, 46.0):
                at = (x + 0.3, village.road_z(x) + z)
                if off(line, *at) > 20.0 and abs(at[0] - village.RAVINE_X) > 40:
                    if int((at[1] - grid["z0"]) / cell) * nx + int((at[0] - grid["x0"]) / cell) in cut:
                        self.assertAlmostEqual(ground(*at), village.ground(*at), delta=0.3)
        # No crack: along each side of a cut cell, the ground is the same from both sides.
        for number, (s, nodes) in cut.items():
            i, j = number % nx, number // nx
            for di, dj in ((1, 0), (0, 1), (-1, 0), (0, -1)):
                for t in [k / 8 for k in range(9)]:
                    # A point of the side, a hair inside this cell and a hair inside the other.
                    u, v = {(1, 0): (1.0, t), (0, 1): (t, 1.0), (-1, 0): (0.0, t), (0, -1): (t, 0.0)}[(di, dj)]
                    x, z = grid["x0"] + (i + u) * cell, grid["z0"] + (j + v) * cell
                    inward, outward = (x - di * 1e-3, z - dj * 1e-3), (x + di * 1e-3, z + dj * 1e-3)
                    self.assertAlmostEqual(ground(*inward), ground(*outward), delta=0.02,
                                           msg=f"a crack on side {di}, {dj} of cell {i}, {j}")
        self.assertRegex(self.log, r"the ground near the road: \d+ cells cut, \d+ in squares of 2.5 m")

    def test_tennis_and_football(self):
        self.assertEqual(sorted(p["kind"] for p in self.route["pitches"]), ["football", "tennis"])

    def test_pools_and_walls(self):
        self.assertEqual(len(self.route["pools"]), 2)
        walls = self.route["walls"]
        # The bridge's parapet is not a wall; the wall across the single lane is cut where the road is; the ruin's.
        self.assertEqual(len(walls), 5)
        self.assertEqual(sum(1 for wall in walls if wall.get("retaining")), 1)
        line = [p[:2] for p in self.route["line"]]
        for wall in walls:
            for a, b in zip(wall["points"], wall["points"][1:]):
                for t in (0.0, 0.25, 0.5, 0.75, 1.0):
                    x, z = a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t
                    self.assertGreater(off(line, x, z), 1.75, f"a wall at {x}, {z} is on the road")

    def test_water_stays_under_a_bridge(self):
        # Neither levelled for the road nor turned to grass beside it, and no tree stands on the deck.
        route, grid, base = self.route, self.route["grid"], self.route["base"]
        cover = base64.b64decode(grid["cover"])
        heights = [h / 10 for h in struct.unpack(f"<{(grid['nx'] + 1) * (grid['nz'] + 1)}h", base64.b64decode(grid["heights"]))]
        i, j = int((village.RAVINE_X - grid["x0"]) / grid["cell"]), int((0.0 - grid["z0"]) / grid["cell"])
        # (The terrain model's pixels are five metres apart: at the bottom of the ravine, it says a little more.)
        self.assertAlmostEqual(heights[j * (grid["nx"] + 1) + i] + base, village.ground(village.RAVINE_X, 0.0), delta=0.3)
        for dj in (-1, 0):
            for di in (-1, 0):
                self.assertEqual(cover[(j + dj) * grid["nx"] + i + di], WATER)
        on, _ = self.bridge()
        deck = [route["line"][k][:2] for k in on]
        for x, z, height, kind in route["trees"]:
            self.assertGreater(off(deck, x, z), ROAD_HALF + 1.4 + 1.5, f"a tree at {x}, {z} stands on the bridge")

    def test_water_lies_level(self):
        # The river lies at the bottom of the ravine, whose sides go up some three metres from its banks within a
        # cell of the terrain, and the pond in a gentle hollow: every cell of water is flat but for what the river
        # falls from one to the next (two in a hundred, as the village's land goes there), and the bank comes
        # down to it.
        grid = self.route["grid"]
        nx, nz = grid["nx"], grid["nz"]
        cover = base64.b64decode(grid["cover"])
        heights = struct.unpack(f"<{(nx + 1) * (nz + 1)}h", base64.b64decode(grid["heights"]))
        cells = 0
        for j in range(nz):
            for i in range(nx):
                if cover[j * nx + i] != WATER: continue
                corners = [heights[(j + b) * (nx + 1) + i + a] / 10 for a in (0, 1) for b in (0, 1)]
                self.assertLess(max(corners) - min(corners), 0.45, f"the water of cell {i}, {j} is not level: {corners}")
                cells += 1
        self.assertGreater(cells, 50)
        self.assertRegex(self.log, r"water: \d+ cells, [1-9]\d* corners brought down to its level")

    def test_a_side_bridge_has_its_deck(self):
        # The footbridge over the ravine is two pieces of the data, which meet over the river, and the surface
        # model does not see it: one deck from bank to bank, clear of the river, down to the ground at its ends.
        base = self.route["base"]
        decks = [way for way in self.route["roads"] if "heights" in way]
        self.assertEqual(len(decks), 2)
        points = [(p[0], p[1], h + base) for way in decks for p, h in zip(way["points"], way["heights"])]
        self.assertEqual({round(z) for _, z, _ in points}, {60})
        self.assertEqual((min(x for x, _, _ in points), max(x for x, _, _ in points)), village.BRIDGE)
        for x, z, y in points:
            if x in village.BRIDGE: self.assertAlmostEqual(y, village.ground(x, z), delta=0.3)
        middle = min(points, key=lambda p: abs(p[0] - village.RAVINE_X))
        self.assertGreater(middle[2] - village.ground(village.RAVINE_X, 60.0), 3.0)
        self.assertIn("2 on a bridge", self.log)

    def test_a_bridge_on_the_ground_is_a_road(self):
        # Over the stream in its pipe, the data's bridge lies on the ground: a road like the rest.
        line, base = self.route["line"], self.route["base"]
        on, _ = self.bridge()
        culvert = [k for k, p in enumerate(line) if 266 <= p[0] <= 294]
        self.assertTrue(culvert and not set(culvert) & set(on))
        for k in culvert:
            self.assertAlmostEqual(line[k][2] + base, village.ground(line[k][0], line[k][1]), delta=0.6)
        self.assertRegex(self.log, r"bridge at km 0\.\d\d, 3\d m: on the ground, a road")

    def test_railways_are_drawn(self):
        # The main line, two electrified tracks, in pieces as the data have it, over the ravine on a bridge clear
        # of the river; the single track that crosses the road on the level, whole; nothing of the disused line.
        railways, base = self.route["railways"], self.route["base"]
        main = [rail for rail in railways if rail.get("tracks") == 2]
        self.assertEqual(len(main), 3)
        self.assertTrue(all(rail.get("electric") for rail in main))
        (bridge,) = [rail for rail in railways if "heights" in rail]
        self.assertEqual(bridge["points"][0], [village.BRIDGE[0], -200.0])
        middle = min(zip(bridge["points"], bridge["heights"]), key=lambda pair: abs(pair[0][0] - village.RAVINE_X))
        self.assertGreater(middle[1] + base - village.ground(village.RAVINE_X, -200.0), 3.0)
        (branch,) = [rail for rail in railways if "tracks" not in rail]
        self.assertNotIn("electric", branch)
        line = [p[:2] for p in self.route["line"]]
        self.assertLess(min(off(line, *p) for p in branch["points"][2:4]), 30.0)
        self.assertLess(min(off(branch["points"], *p) for p in line), 1.0, "the branch does not cross the road")
        self.assertFalse(any(p[0] < -290 and p[1] > 200 for rail in railways for p in rail["points"]), "the disused line is drawn")
        self.assertRegex(self.log, r"railways: 4 pieces, [\d.]+ km \(1 on a bridge, from 1 with a deck\)")
        # No tree on them: the main line goes through the wood.
        for x, z, height, kind in self.route["trees"]:
            for rail in railways:
                if "heights" in rail: continue
                reach = 1.7 + (rail.get("tracks", 1) - 1) * 2.0 + 1.5
                self.assertGreaterEqual(off(rail["points"], x, z), reach, f"a tree at {x}, {z} stands on the railway")
        wood = [tree for tree in self.route["trees"] if 220 < tree[0] < 420 and -230 < tree[1] < -170]
        self.assertGreater(len(wood), 20)

    def test_the_trees_of_a_wood_are_of_its_species_and_poplars_stand_in_rows(self):
        # As the BD Forêt names them: the chestnuts of the wood, the Douglas firs of the conifers (conifers all), the
        # poplars of the plantation; nothing of the wood it says only "broadleaves" of, nor of a hedge or an orchard.
        trees, species = self.route["trees"], self.route["tree_species"]
        self.assertEqual(len(species), len(trees))
        CHESTNUT, POPLAR, DOUGLAS = 3, 4, 5
        def of(ring): return [(tree, kind) for tree, kind in zip(trees, species) if village.within(ring, tree[0], tree[1])]
        wood, conifers, poplars = of(village.WOOD), of(village.CONIFERS), of(village.POPLARS)
        self.assertGreater(len(wood), 100)
        self.assertTrue(all(kind == CHESTNUT and tree[3] == BROADLEAF for tree, kind in wood), wood[:5])
        self.assertGreater(len(conifers), 50)
        self.assertTrue(all(kind == DOUGLAS and tree[3] == CONIFER for tree, kind in conifers), conifers[:5])
        self.assertTrue(all(kind == 0 for tree, kind in zip(trees, species) if tree[3] in (HEDGE, FRUIT_TREE)))
        self.assertTrue(all(kind == POPLAR for _, kind in poplars))
        # The poplars in rows 7 m apart, along the plantation's sides: those the LiDAR does not see (beyond 60 m of
        # the road) on the grid, each with a neighbour 7 m away, and none nearer.
        line = [p[:2] for p in self.route["line"]]
        far = [tree for tree, _ in poplars if off(line, tree[0], tree[1]) > 65]
        self.assertGreater(len(far), 40)
        for tree in far:
            near = min(math.dist(tree[:2], other[:2]) for other, _ in poplars if other is not tree)
            self.assertAlmostEqual(near, 7.0, delta=0.3, msg=f"a poplar at {tree[:2]}")
        self.assertRegex(self.log, r"poplars: [1-9]\d* in rows")
        self.assertIn("BD Forêt", self.route["sources"][0])

    def test_the_weather_where_it_is_comes_from_the_nearest_station_that_says_it(self):
        normals = self.route["normals"]
        self.assertEqual(normals["station"], "LES ESSAIS (99)")
        self.assertEqual(normals["rain_days"], village.RAIN_DAYS)
        # Brought down from the station's 310 m to the route's height.
        height = self.route["base"] + sum(p[2] for p in self.route["line"]) / len(self.route["line"])
        for key, means in (("temperature", village.MEAN_C), ("low", village.LOW_C), ("high", village.HIGH_C)):
            for said, mean in zip(normals[key], means):
                self.assertAlmostEqual(said, mean - 0.0065 * (height - 310), delta=0.06)
        self.assertTrue(any("Météo-France" in source for source in self.route["sources"]))

    def test_fences_are_kept_near_the_road_and_cut_across_it(self):
        fences = self.route["fences"]
        kinds = sorted(fence.get("kind", "wire") for fence in fences)
        # The one across the road in two pieces, either side of it.
        self.assertEqual(kinds, ["pickets", "rails", "rails", "wire"])
        line = [p[:2] for p in self.route["line"]]
        for fence in fences:
            for x, z in fence["points"]:
                self.assertGreater(off(line, x, z), 2.75, f"a fence on the road at {x}, {z}")

    def test_cars_go_as_fast_as_the_bd_topo_says(self):
        # Along the route's road: 72 km/h in the country, 38 through the village, nothing said of the single lane.
        speeds = dict(map(tuple, self.route["speeds"]))
        line = self.route["line"]
        def speed_at(x):
            k = min(range(len(line)), key=lambda k: abs(line[k][0] - x))
            return speeds[max(i for i in speeds if i <= k)]
        self.assertEqual((speed_at(-300), speed_at(0), speed_at(200)), (72, 38, 0))
        # And on the side street; a track says no speed of a car.
        said = {way.get("speed") for way in self.route["roads"]}
        self.assertIn(22, said)
        self.assertNotIn(1, said)

    def test_a_park_has_its_sign_where_the_road_comes_into_it(self):
        # Once, its name as France writes it; nothing for a site of Natura 2000.
        parks = [poi for poi in self.route["pois"] if poi["kind"] == "park"]
        self.assertEqual([poi["name"] for poi in parks], ["Parc naturel régional des Monts du Ru"])
        self.assertLess(abs(parks[0]["x"] - (-300)), 60)

    def test_what_is_built_at_the_water_is_kept_near_the_road(self):
        # The pontoon, the weir, the quay and the slipway, as the BD TOPO has them; not the pontoon 300 m away.
        works = {work["kind"]: work["points"] for work in self.route["waterworks"]}
        self.assertEqual(sorted(works), ["pontoon", "quay", "slipway", "weir"])
        self.assertEqual(works["pontoon"], [[-276.0, 70.0], [-296.0, 70.0]])
        self.assertEqual(works["weir"], [[-209.0, 150.0], [-191.0, 150.0]])
        # No tree on them.
        for x, z, height, kind in self.route["trees"]:
            for points in works.values():
                self.assertGreater(off(points, x, z), 0.4, f"a tree at {x}, {z} stands on a waterwork")
        self.assertRegex(self.log, r"waterworks: \[\('pontoon', 1\)")

    def test_a_cemetery_has_its_outline_and_cypresses(self):
        (outline,) = self.route["cemeteries"]
        self.assertEqual(sorted(map(tuple, outline)), sorted(village.CEMETERY[:-1]))
        ring = village.CEMETERY
        cypresses = [tree for tree in self.route["trees"] if tree[3] == CONIFER and village.within(ring, tree[0], tree[1])]
        self.assertGreaterEqual(len(cypresses), 6)
        self.assertRegex(self.log, r"cemeteries: [1-9]\d* cypresses along their walls")

    def test_buildings_say_what_they_are_made_of(self):
        # What the land registry says of five of the village's houses, building by building; nothing of the rest.
        styles, buildings = self.route["styles"], self.route["buildings"]
        self.assertEqual(len(styles), len(buildings))
        self.assertTrue(all(len(style) == 5 for style in styles), "games 0.30 read five numbers a style")
        said = {0: [10, 10, 2, 1850, 35], 2: [24, 20, 2, 1910, 30], 4: [30, 40, 3, 1972, 2], 6: [50, 10, 1, 1995, 25],
                10: [40, 10, 2, 1930, 32]}
        for n, style in enumerate(styles):
            self.assertEqual(style, said.get(n, [0, 0, 0, 0, -1]), f"building {n}")

    def test_roofs_are_the_colour_the_orthophotos_show(self):
        # Every roof is coloured from the orthophotos, put right (photos are duller than roofs): house 2's slate
        # greyish blue, house 4's terrace grey, the tiles of the others reddish, and more so than seen.
        roofs = self.route["roofs"]
        self.assertEqual(len(roofs), len(self.route["buildings"]))
        colours = [((roof >> 16) & 255, (roof >> 8) & 255, roof & 255) for roof in roofs]
        self.assertTrue(all(roof >= 0 for roof in roofs))
        slate, terrace, tiles = colours[2], colours[4], colours[0]
        self.assertGreater(slate[2], slate[0] + 10)
        self.assertLess(abs(terrace[0] - terrace[2]), 15)
        self.assertGreater(tiles[0], tiles[2] + 20)
        self.assertGreater(tiles[0] - tiles[2], village.TILES_SEEN[0] - village.TILES_SEEN[2])
        self.assertRegex(self.log, r"roofs: 16 of 16 coloured from the orthophotos \(4 square km\)")

    def test_the_road_is_not_drawn_twice(self):
        # The stretches of the ridden road are roads of the data too, the shortest ones included: none is
        # written as another road. What goes on beyond the two ends of the ride is.
        line = [p[:2] for p in self.route["line"]]
        for way in self.route["roads"]:
            if way["kind"] != ROAD: continue
            self.assertTrue(any(off(line, *p) >= 6.5 for p in way["points"]), f"the road is drawn again from {way['points'][0]} to {way['points'][-1]}")
        # And the car park's entrance and aisle.
        self.assertEqual(sum(1 for way in self.route["roads"] if way["kind"] == ROAD), 7)


if __name__ == "__main__":
    unittest.main()


def triangles(nw, ne, sw, se, tx, tz):
    """A square's height, on the two triangles it is drawn with (split from its north-west to its south-east)."""
    return nw + (ne - nw) * tx + (se - ne) * tz if tx >= tz else nw + (sw - nw) * tz + (se - sw) * tx


def under_a_car_park(route, i, j, touching=False):
    """Whether cell (i, j) of the route's grid has some of a car park's box in it (or on its sides, `touching`)."""
    grid = route["grid"]
    x0, z0, cell = grid["x0"] + i * grid["cell"], grid["z0"] + j * grid["cell"], grid["cell"]
    below = (lambda a, b: a <= b) if touching else (lambda a, b: a < b)
    return any(below(min(x for x, _ in p), x0 + cell) and below(x0, max(x for x, _ in p))
               and below(min(z for _, z in p), z0 + cell) and below(z0, max(z for _, z in p))
               for p in route.get("car_parks", []))


def fine_of(route):
    """The route's finer ground near the road: {cell number: (squares each way, its nodes' heights row by row)}."""
    grid, base = route["grid"], route["base"]
    fine = grid.get("fine")
    if fine is None: return {}
    cells = struct.unpack(f"<{len(base64.b64decode(fine['cells'])) // 4}I", base64.b64decode(fine["cells"]))
    steps = base64.b64decode(fine["steps"])
    offsets = base64.b64decode(fine["offsets"])
    offsets = struct.unpack(f"<{len(offsets) // 2}h", offsets)
    coarse = ground_of(route, fine=False)
    out, at = {}, 0
    for cell, s in zip(cells, steps):
        i, j = cell % grid["nx"], cell // grid["nx"]
        nodes = []
        for b in range(s + 1):
            for a in range(s + 1):
                x, z = grid["x0"] + (i + a / s) * grid["cell"], grid["z0"] + (j + b / s) * grid["cell"]
                nodes.append(coarse(x, z) + offsets[at + b * (s + 1) + a] / 100)
        out[cell] = (s, nodes)
        at += (s + 1) ** 2
    assert at == len(offsets)
    return out


def ground_of(route, fine=True):
    """The route's ground, as the game reads it: on the triangles of its grid's cells, or of the squares of a cell
    cut finer near the road (the game then keeps it under the road and its strips)."""
    grid, base = route["grid"], route["base"]
    nx, nz, cell = grid["nx"], grid["nz"], grid["cell"]
    heights = struct.unpack(f"<{(nx + 1) * (nz + 1)}h", base64.b64decode(grid["heights"]))
    cut = fine_of(route) if fine else {}
    def at(x, z):
        fx = min(max((x - grid["x0"]) / cell, 0.0), nx - 1e-3)
        fz = min(max((z - grid["z0"]) / cell, 0.0), nz - 1e-3)
        i, j = int(fx), int(fz)
        tx, tz = fx - i, fz - j
        if j * nx + i in cut:
            s, nodes = cut[j * nx + i]
            u, v = tx * s, tz * s
            a, b = min(int(u), s - 1), min(int(v), s - 1)
            node = lambda a, b: nodes[b * (s + 1) + a]
            return triangles(node(a, b), node(a + 1, b), node(a, b + 1), node(a + 1, b + 1), u - a, v - b)
        node = lambda a, b: heights[(j + b) * (nx + 1) + i + a] / 10 + base
        return triangles(node(0, 0), node(1, 0), node(0, 1), node(1, 1), tx, tz)
    return at


class InASunkenLane(unittest.TestCase):
    """The village whose single lane runs between banks two metres high at its east end, which the relief's
    pixels of five metres blur and the LiDAR's of a metre see."""
    @classmethod
    def setUpClass(cls):
        written, cls.log = imported(sunken=True)
        cls.route = json.loads(written)

    def test_the_banks_stand_beside_the_road(self):
        line, base = self.route["line"], self.route["base"]
        ground, coarse = ground_of(self.route), ground_of(self.route, fine=False)
        lane = [k for k, (x, _, _) in enumerate(line) if village.SUNKEN[0] + 5 <= x <= village.SUNKEN[1] - 5]
        self.assertGreater(len(lane), 8)
        for k in lane:
            (x, z, y), (a, b) = line[k], (line[k - 1], line[k + 1])
            l = math.hypot(b[0] - a[0], b[1] - a[1])
            ux, uz = -(b[1] - a[1]) / l, (b[0] - a[0]) / l
            for side in (1, -1):
                # Up on either side, right beyond the verge, as high as the lane is deep; level with the road on
                # it (the game keeps it under the road).
                self.assertGreater(ground(x + side * ux * 7.5, z + side * uz * 7.5) - (y + base), village.SUNK - 0.6,
                                   f"no bank at x = {x:.0f}, side {side}")
                self.assertLess(abs(ground(x + side * ux * 1.5, z + side * uz * 1.5) - (y + base)), 0.3)
                # The grid's own ground, for games that read nothing finer: up within some ten metres.
                self.assertGreater(max(coarse(x + side * ux * d, z + side * uz * d) for d in (12.0, 14.0, 16.0)) - (y + base), 1.0)
        self.assertRegex(self.log, r"the road below the ground beside it: 1 stretches, [5-9]\d m; km 0\.\d\d for")

    def test_the_rest_is_as_it_was(self):
        # The village's own ground but where the lane is sunken, and where the road's heights go down to it.
        with open(GOLDEN, encoding="utf-8") as kept: golden = json.load(kept)
        mine, theirs = ground_of(self.route), ground_of(golden)
        for x in range(-350, 200, 10):
            for z in (-30.0, -12.0, 12.0, 30.0):
                self.assertAlmostEqual(mine(x, village.road_z(x) + z), theirs(x, village.road_z(x) + z), delta=0.05)


class ThroughATunnel(unittest.TestCase):
    """The village whose single lane goes through a ridge fifteen metres high in a tunnel: the road goes through on
    a line from one end to the other, under the ridge left as it is, and the file says where."""
    @classmethod
    def setUpClass(cls):
        cls.bytes, cls.log = imported(tunnel=True)
        cls.route = json.loads(cls.bytes)
        line = cls.route["line"]
        [tunnel] = cls.route["tunnels"]
        cls.inside = range(tunnel["from"], tunnel["to"] + 1)
        cls.mouths = (line[tunnel["from"]][0], line[tunnel["to"]][0])

    def test_the_tunnel_village_is_pinned(self):
        if os.environ.get("UPDATE_GOLDEN"):
            with open(TUNNEL_GOLDEN, "wb") as kept: kept.write(self.bytes)
        with open(TUNNEL_GOLDEN, "rb") as kept: golden = kept.read()
        if golden != self.bytes:
            self.fail("the importer no longer writes scripts/tests/village-tunnel.route.json as it is kept:\n  "
                      + "\n  ".join(differences(json.loads(golden), self.route) or ["(the same values, written differently)"])
                      + "\nmeant? UPDATE_GOLDEN=1 writes the new one")

    def test_the_tunnel_is_where_the_data_put_it(self):
        self.assertAlmostEqual(self.mouths[0], village.TUNNEL[0], delta=4.5)
        self.assertAlmostEqual(self.mouths[1], village.TUNNEL[1], delta=4.5)
        self.assertRegex(self.log, r"tunnel at km 0\.\d\d, [56]\d m: under 1\d\.\d m of ground at most")
        with open(GOLDEN) as golden: self.assertNotIn("tunnels", json.load(golden))

    def test_the_road_goes_through_and_not_over(self):
        line, base = self.route["line"], self.route["base"]
        heights = [y for _, _, y in line]
        inside = [heights[k] for k in self.inside]
        # No hump: never more than half a metre over the higher of its ends, and gentle.
        self.assertLess(max(inside), max(inside[0], inside[-1]) + 0.5)
        for k in self.inside:
            self.assertLess(abs(heights[k + 1] - heights[k - 1]) / 8.0, 0.05)
        # The ridge stands over it, as it was.
        ground = ground_of(self.route)
        x, z, y = line[self.inside[len(self.inside) // 2]]
        self.assertGreater(ground(x, z) - (y + base), village.RIDGE_HIGH - 4.0)
        self.assertAlmostEqual(ground(x, z), village.ground(x, z) + village.ridge(x, z), delta=0.6)

    def test_no_ground_comes_down_into_it(self):
        line, base = self.route["line"], self.route["base"]
        # Away from the mouths, where the game opens the ground: by a square of 2.5 m, or a cell of 10 m of the grid.
        for fine, away in ((True, 2), (False, 4)):
            ground = ground_of(self.route, fine)
            for k in list(self.inside)[away:-away]:
                (x, z, y), (a, b) = line[k], (line[k - 1], line[k + 1])
                l = math.hypot(b[0] - a[0], b[1] - a[1])
                ux, uz = -(b[1] - a[1]) / l, (b[0] - a[0]) / l
                for across in (-5.0, -2.5, 0.0, 2.5, 5.0):
                    self.assertGreater(ground(x + ux * across, z + uz * across) - (y + base), 6.5,
                                       f"the ground over the tunnel at x = {x:.0f}, {across} m across ({'fine' if fine else 'coarse'})")

    def test_the_ground_before_each_mouth_is_no_higher_than_the_road(self):
        # In the cutting, up to where the game opens the ground before the portal (a triangle of squares of 2.5 m
        # whose middle is within 2.5 m of it): else the ground climbs across the mouth and shuts it.
        line, base = self.route["line"], self.route["base"]
        ground = ground_of(self.route, True)
        for at, out in ((self.inside[0], self.inside[0] - 1), (self.inside[-1], self.inside[-1] + 1)):
            (x, z, y), b = line[at], line[out]
            l = math.hypot(b[0] - x, b[1] - z)
            ux, uz = (b[0] - x) / l, (b[1] - z) / l
            for before in (3.0, 3.5, 4.0, 5.0, 8.0):
                for across in (-2.5, 0.0, 2.5):
                    p = (x + ux * before - uz * across, z + uz * before + ux * across)
                    self.assertLess(ground(*p) - (y + base), 0.3,
                                    f"the ground {before} m before a mouth, {across} m across")

    def test_what_crosses_the_ridge_stays_on_it(self):
        # The road that leaves at a shallow angle climbs over the ridge, and is not cut over the tunnel; the
        # single track crosses over it, not on the level.
        shallow = [way for way in self.route["roads"] if way["kind"] == ROAD and any(x > 370 and z < -100 for x, z in way["points"])]
        self.assertTrue(shallow)
        self.assertNotRegex(self.log, r"under a railway")

    def test_the_rest_is_as_it_was(self):
        with open(GOLDEN, encoding="utf-8") as kept: golden = json.load(kept)
        mine, theirs = ground_of(self.route), ground_of(golden)
        for x in range(-350, 200, 10):
            for z in (-30.0, -12.0, 12.0, 30.0):
                self.assertAlmostEqual(mine(x, village.road_z(x) + z), theirs(x, village.road_z(x) + z), delta=0.05)
        line, gold = self.route["line"], golden["line"]
        for k in range(0, self.inside[0] - 40):
            self.assertAlmostEqual(line[k][2] + self.route["base"], gold[k][2] + golden["base"], delta=0.05)


class WhatTheDataDoNotSay(unittest.TestCase):
    """The village whose single lane goes through a spur and over a gully the data say nothing of: their road keeps
    its own heights, smoothly, where the relief (and the LiDAR) rise fourteen metres and fall twelve. The road goes
    through the one in a tunnel and over the other on a bridge, at its own heights."""
    @classmethod
    def setUpClass(cls):
        written, cls.log = imported(unsaid=True)
        cls.route = json.loads(written)

    def test_the_road_keeps_its_own_heights(self):
        self.assertRegex(self.log, r"a tunnel the data do not say at km 0\.5\d, [34]\d m: the road's own heights under 1\d\.\d m of the relief")
        self.assertRegex(self.log, r"a bridge the data do not say at km 0\.[56]\d, [23]\d m: the road's own heights 1\d\.\d m over the relief")
        line, base = self.route["line"], self.route["base"]
        for x, z, y in line:
            for middle, half, _ in (village.SPUR, village.GULLY):
                if abs(x - middle) < half:
                    self.assertAlmostEqual(y + base, village.ground(x, village.road_z(x)), delta=1.0, msg=f"at x = {x:.0f}")

    def test_heights_the_data_got_wrong_are_no_bridge(self):
        # The street, whose heights in the data leap up and down, stays on the ground.
        line, base = self.route["line"], self.route["base"]
        for x, z, y in line:
            if abs(x - village.WRONG[0]) < village.WRONG[1]:
                self.assertAlmostEqual(y + base, village.ground(x, village.road_z(x)), delta=1.0, msg=f"at x = {x:.0f}")
        self.assertFalse(any(abs(line[s["from"]][0] - village.WRONG[0]) < 40 for s in self.route.get("bridges", [])))

    def test_a_tunnel_and_a_bridge_are_where_they_are(self):
        line = self.route["line"]
        spans = lambda key: [(line[s["from"]][0], line[s["to"]][0]) for s in self.route.get(key, [])]
        self.assertTrue(any(a < village.SPUR[0] < b for a, b in spans("tunnels")), spans("tunnels"))
        self.assertTrue(any(a < village.GULLY[0] < b for a, b in spans("bridges")), spans("bridges"))
        with open(GOLDEN) as golden: self.assertNotIn("tunnels", json.load(golden))

    def test_the_road_through_the_tunnel_is_not_drawn_over_the_spur(self):
        # The data's road is on the ground there: it is the route, which goes through, not a way over the hill.
        line = self.route["line"]
        [tunnel] = self.route["tunnels"]
        inside = [line[k] for k in range(tunnel["from"] + 2, tunnel["to"] - 1)]
        for way in self.route["roads"]:
            for x, z in way["points"]:
                self.assertGreater(min(math.hypot(x - p[0], z - p[1]) for p in inside), 4.0,
                                   f"a way over the tunnel at ({x}, {z})")


class UnderARailway(unittest.TestCase):
    """The village whose single track runs on an embankment, which the data put on the ground: the road goes under
    it, as under a motorway, and it crosses the road on a deck."""
    @classmethod
    def setUpClass(cls):
        written, cls.log = imported(embankment=True)
        cls.route = json.loads(written)

    def test_the_road_goes_under_the_railway(self):
        line, base = self.route["line"], self.route["base"]
        self.assertRegex(self.log, r"under a railway at km 0\.\d\d: the route \d\.\d m down, 4\.\d m under its deck")
        decks = [rail for rail in self.route["railways"] if "heights" in rail and min(x for x, _ in rail["points"]) > 300]
        self.assertTrue(decks, "the branch has no deck over the road")
        for rail in decks:
            for (x, z), h in zip(rail["points"], rail["heights"]):
                road = min(line, key=lambda p: math.dist(p[:2], (x, z)))
                if off([p[:2] for p in line], x, z) < 3.0:
                    # Over the road, at the embankment's level, the road well under it.
                    self.assertAlmostEqual(h + base, village.ground(x, z) + village.EMBANKMENT, delta=0.6)
                    self.assertGreater(h - 1.0 - road[2], 4.0)
        # The rest of the railway is on the ground, and the other village's railway did not move.
        self.assertTrue(any("heights" not in rail and min(x for x, _ in rail["points"]) > 300 for rail in self.route["railways"]))


class ByARoundabout(unittest.TestCase):
    """The village with a roundabout north of its road, in four pieces of ring: the file says where it is, how large
    and how wide; the village without one says nothing of roundabouts."""
    @classmethod
    def setUpClass(cls):
        written, cls.log = imported(roundabout=True)
        cls.route = json.loads(written)

    def test_the_roundabout_is_found_whole(self):
        self.assertIn("roundabouts: 1 near the route", self.log)
        [(x, z, radius, width)] = self.route["roundabouts"]
        self.assertAlmostEqual(x, village.ROUNDABOUT[0], delta=0.3)
        self.assertAlmostEqual(z, village.ROUNDABOUT[1], delta=0.3)
        self.assertAlmostEqual(radius, village.ROUNDABOUT_R, delta=0.3)
        self.assertEqual(width, 7.0)
        with open(GOLDEN) as golden: self.assertNotIn("roundabouts", json.load(golden))


class UnderAMotorway(unittest.TestCase):
    """The other village: the road that is ridden goes under the motorway, which the data put on a bridge at the
    height of the ground."""
    @classmethod
    def setUpClass(cls):
        written, cls.log = imported(motorway=True)
        cls.route = json.loads(written)

    CLEAR, DECK = 4.5, 1.0

    def test_the_road_goes_under_the_motorway_in_a_cutting(self):
        line, base = self.route["line"], self.route["base"]
        step = self.route["length"] / (len(line) - 1)
        under = [k for k, p in enumerate(line) if village.MOTORWAY_X[0] - 6 <= p[0] <= village.MOTORWAY_X[1] + 6]
        self.assertTrue(under)
        for k in under:
            x, z, y = line[k]
            self.assertLess(y + base, village.ground(x, z) - self.CLEAR - self.DECK + 0.4, f"the road at x = {x} is not under the deck")
        # Down to it and up again gently.
        for k in range(max(under[0] - 40, 1), min(under[-1] + 40, len(line) - 1)):
            grade = (line[k + 1][2] - line[k - 1][2]) / (2 * step)
            self.assertLess(abs(grade), 0.065, f"{grade * 100:.1f} % at x = {line[k][0]}")
        # Away from it, the road is where it was.
        for k, (x, z, y) in enumerate(line):
            if x < 100: self.assertAlmostEqual(y + base, village.ground(x, z), delta=1.0 if abs(x - village.RAVINE_X) > 40 else 12.0)
        self.assertRegex(self.log, r"under a motorway at km 0\.\d\d: the route [4-7]\.\d m down, 4\.\d m under its deck")

    def test_the_motorway_keeps_its_level_on_a_deck(self):
        line, base = self.route["line"], self.route["base"]
        motorway = [way for way in self.route["roads"] if way["kind"] == MOTORWAY]
        decks = [way for way in motorway if "heights" in way]
        # Each carriageway on a deck, in as many pieces as the data cut it in.
        carriageways = {}
        for way in decks:
            carriageways.setdefault(round(way["points"][0][0]), []).extend(
                (x, z, h + base) for (x, z), h in zip(way["points"], way["heights"]))
        self.assertEqual(sorted(carriageways), list(village.MOTORWAY_X))
        for points in carriageways.values():
            points.sort(key=lambda p: p[1])
            # Over the road, at the ground's level, clear of the road under it.
            over = min(points, key=lambda p: off([q[:2] for q in line], p[0], p[1]))
            self.assertAlmostEqual(over[2], village.ground(over[0], over[1]), delta=0.6)
            road = min(line, key=lambda q: math.dist(q[:2], over[:2]))
            self.assertGreater(over[2] - self.DECK - (road[2] + base), self.CLEAR - 0.4)
            # Down to the ground as it was where it leaves the cutting, which it spans whole.
            for end in (points[0], points[-1]):
                self.assertAlmostEqual(end[2], village.ground(end[0], end[1]), delta=0.3)
                self.assertGreater(off([q[:2] for q in line], end[0], end[1]), 15.0)
        # Further away, on the ground.
        self.assertTrue(any("heights" not in way and max(z for _, z in way["points"]) > 100 for way in motorway))


def importer_parts(*names):
    """The importer's functions and constants of these names, taken from its source, to be tried alone."""
    with open(village.IMPORTER, encoding="utf-8") as source: tree = ast.parse(source.read())
    found = [node for node in tree.body
             if (isinstance(node, ast.FunctionDef) and node.name in names)
             or (isinstance(node, ast.Assign) and any(isinstance(t, ast.Tuple) and any(isinstance(e, ast.Name) and e.id in names for e in t.elts)
                                                      or isinstance(t, ast.Name) and t.id in names for t in node.targets))]
    scope = {"math": math}
    exec(compile(ast.Module(found, []), village.IMPORTER, "exec"), scope)
    return scope


class TheRouteByTheSameRoadAgain(unittest.TestCase):
    """Where the route comes by again (`one_road`): its stretches along the same street are as high as each other."""

    @classmethod
    def setUpClass(cls):
        cls.parts = importer_parts("one_road", "AGAIN_M", "AGAIN_APART_M", "AGAIN_EASE_M")

    def test_two_stretches_along_one_street_are_one_road(self):
        # East along z = 0 from x = 0 to 400 (at 9 m), then round a block and back west along z = 2 from x = 400 to
        # 100 (at 9.8 m: smoothed with the climb that follows), then up a hill to the north.
        step = 4.0
        out = [(x, 0.0) for x in range(0, 401, 4)]
        round_ = [(400.0, float(z)) for z in range(4, 200, 4)] + [(float(x), 200.0) for x in range(396, 300, -4)]
        back = [(float(x), 2.0) for x in range(400, 99, -4)]
        pts = out + round_ + back
        ys = [9.0] * len(out) + [9.0] * len(round_) + [9.8] * len(back)
        fixed = [False] * len(pts)
        heights, moved = self.parts["one_road"](pts, ys, fixed, False, step)
        self.assertGreater(moved, 100)
        # Where they run together, as high as each other.
        for i, (x, z) in enumerate(back):
            if 120 <= x <= 380:
                j = int(x // 4)
                self.assertAlmostEqual(heights[len(out) + len(round_) + i], heights[j], delta=0.01)
        # Nothing moved where the route runs alone (round the block).
        self.assertEqual(heights[len(out) + 20], 9.0)
        # Not where a stretch is fixed (a bridge): its heights are its own.
        held, _ = self.parts["one_road"](pts, ys, [True] * len(pts), False, step)
        self.assertEqual(held, ys)


class AStubOfRoadBesideTheRoute(unittest.TestCase):
    """What is left of the other carriageway of a dual road (`only_beside`) is let go, not a road that leaves."""

    @classmethod
    def setUpClass(cls):
        cls.parts = importer_parts("only_beside", "densify", "BESIDE_M", "BESIDE_LONGEST_M")

    @staticmethod
    def near(x, z):
        """The route along z = 0, eastwards."""
        return abs(z), (1.0, 0.0)

    def test_a_short_piece_along_the_route_is_left_out(self):
        only_beside = self.parts["only_beside"]
        self.assertTrue(only_beside([(10.0, 7.0), (30.0, 7.5)], self.near))
        # Longer: a road of its own beside the route; leaving it; or further from it.
        self.assertFalse(only_beside([(10.0, 7.0), (90.0, 7.5)], self.near))
        self.assertFalse(only_beside([(10.0, 7.0), (25.0, 30.0)], self.near))
        self.assertFalse(only_beside([(10.0, 15.0), (30.0, 15.0)], self.near))


class TheWeatherOfCatalonia(unittest.TestCase):
    """The normals the importer works out of the daily readings of a station of the XEMA (`daily_normals`), on
    readings made up here: in a month m, every day at m + 0.5 °C and m days of rain."""

    @classmethod
    def setUpClass(cls):
        with open(village.IMPORTER, encoding="utf-8") as source: tree = ast.parse(source.read())
        found = [node for node in tree.body if isinstance(node, ast.FunctionDef) and node.name == "daily_normals"]
        names = {"calendar": calendar}
        exec(compile(ast.Module(found, []), village.IMPORTER, "exec"), names)
        cls.normals = staticmethod(names["daily_normals"])

    @staticmethod
    def readings(years):
        rows = []
        for year in years:
            for month in range(1, 13):
                for day in range(1, calendar.monthrange(year, month)[1] + 1):
                    date = f"{year}-{month:02}-{day:02}T00:00:00.000"
                    rows.append({"data_lectura": date, "codi_variable": "1000", "valor": str(month + 0.5)})
                    rows.append({"data_lectura": date, "codi_variable": "1001", "valor": str(month + 5.0)})
                    rows.append({"data_lectura": date, "codi_variable": "1002", "valor": str(month - 3.0)})
                    rows.append({"data_lectura": date, "codi_variable": "1300", "valor": "2.4" if day <= month else "0.8"})
        return rows

    def test_a_month_is_its_mean_and_its_days_of_a_millimetre(self):
        temperatures, rain, lows, highs = self.normals(self.readings(range(2001, 2013)))
        self.assertEqual(temperatures, [m + 0.5 for m in range(1, 13)])
        self.assertEqual(rain, [float(m) for m in range(1, 13)])
        self.assertEqual((lows, highs), ([m - 3.0 for m in range(1, 13)], [m + 5.0 for m in range(1, 13)]))
        # Without the highs and lows, the rest.
        plain = [row for row in self.readings(range(2001, 2013)) if row["codi_variable"] in ("1000", "1300")]
        self.assertEqual(self.normals(plain)[2:], (None, None))

    def test_a_month_it_read_too_little_of_is_left_out(self):
        rows = self.readings(range(2001, 2013))
        # Half of a January, all of it wet and cold: not a month to count.
        rows += [{"data_lectura": f"2014-01-{day:02}T00:00:00.000", "codi_variable": variable, "valor": value}
                 for day in range(1, 16) for variable, value in (("1000", "-20"), ("1300", "30"))]
        rows.append({"data_lectura": "2005-03-01T00:00:00.000", "codi_variable": "1300", "valor": None})
        temperatures, rain, _, _ = self.normals(rows)
        self.assertEqual((temperatures[0], rain[0]), (1.5, 1.0))

    def test_fewer_than_ten_years_say_nothing(self):
        self.assertIsNone(self.normals(self.readings(range(2001, 2010))))
