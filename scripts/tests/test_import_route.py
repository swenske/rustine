"""import-route.py, tried on a village that does not exist (village.py): offline, and in a few seconds.

    python3 -m unittest discover -s scripts/tests          (part of `make check`)

The route it makes of the village is kept beside this file, village.route.json, and the importer has to write
the same bytes again: a change to the pipeline that was not meant to change a route shows here, and one that was
shows exactly what it changed. After such a change, look at the difference (the failure lists which parts of the
file moved; scripts/route-diff.py says more), then:

    UPDATE_GOLDEN=1 python3 -m unittest discover -s scripts/tests

The village is a route like any other: `rustine --demo --route scripts/tests/village.route.json` rides it.
"""
import base64, json, os, subprocess, sys, tempfile, unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import village

HERE = os.path.dirname(os.path.abspath(__file__))
GOLDEN = os.path.join(HERE, "village.route.json")
ROAD, MOTORWAY, TRACK, PATH, STREAM = range(5)
GRASS, CROP, MEADOW, FOREST, WATER, GARDEN, ORCHARD = range(7)
BROADLEAF, CONIFER, HEDGE, FRUIT_TREE = range(4)


def imported():
    """The village's route as the importer writes it now: the bytes of the file, and what it printed."""
    with tempfile.TemporaryDirectory() as directory:
        gpx, cache = village.build(directory)
        out = os.path.join(directory, "village.route.json")
        run = subprocess.run([sys.executable, village.IMPORTER, gpx, out, cache], capture_output=True, text=True)
        if run.returncode != 0:
            raise AssertionError(f"import-route.py failed:\n{run.stdout}\n{run.stderr}")
        with open(out, "rb") as written: return written.read(), run.stdout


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
        for kind in (GRASS, CROP, MEADOW, FOREST, WATER, GARDEN, ORCHARD):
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


if __name__ == "__main__":
    unittest.main()
