#!/usr/bin/env python3
"""Turns a GPX track into a Rustine route: the road, the relief around it and what stands on it.

    import-route.py TRACK.gpx OUT.json [CACHE_DIR] [--name NAME] [--country fr|es] [--region CODE]

The route is called NAME, or as the track is in the GPX file. The country is the one the track is in; near
the border between the two, it has to be said. The game files a route under the country it says it is in:
FR, ES, or a region filed apart (ES-CT, Catalonia); CODE says otherwise.

Everything comes from public data, fetched once into CACHE_DIR (default: OUT.json's name + ".cache") for the
track's surroundings: a rectangle around the track, 800 m wider and rounded to 100 m.

In France, from the mapping agency's Géoplateforme (IGN, Licence Ouverte 2.0):
- the relief: RGE ALTI, terrain and surface (with trees and roofs), 5 m; the sea is where it has no height, or 0;
- the orthophotos (BD ORTHO), 1 m, where there are buildings: the colour of their roofs;
- the LiDAR HD's height of what stands on the ground (MNH), 1 m, along the road: each tree near it;
- BD TOPO: buildings, their heights and what the land registry says of them (walls, roof, floors, year), woods,
  hedges, roads (their numbers, the cycle routes along them), railways, streams and ponds, bathing places (a
  beach), pylons and power lines, water towers, steeples and crosses, calvaries and statues, wash houses and
  fountains, walls, outdoor pools, mountain passes, the roads' kilometre markers, cemeteries, the names of the
  places;
- the Registre parcellaire graphique: every field, with what grows in it.

In Spain (the peninsula and the Balearic Islands):
- the relief: the MDT05 of the Instituto Geográfico Nacional (CC BY 4.0 scne.es), 5 m; the sea is where it is 0;
- SIGPAC (FEGA): every parcel of land and what it is used for;
- the PNOA's orthophotos (CC BY 4.0 scne.es), where there are buildings: the colour of their roofs;
- the Catastro: buildings, their parts and the floors of each, the year they were built, and the pools (not in
  the Basque Country nor in Navarre, which keep their own);
- OpenStreetMap (ODbL): roads, tracks and paths, railways, streams, beaches, power lines, cemeteries, the names of
  the places.

In both, from OpenStreetMap (ODbL): the points of interest by the road (benches, picnic tables, drinking water,
cafés, restaurants, bars, bakeries and shops, with their names), which no mapping agency publishes one by one;
war memorials, wash houses and mountain passes; in France the pools of gardens, in Spain the walls.
A route made with OpenStreetMap is under the ODbL too when it is passed on.

Standard library only. The route file is described in crates/world.
"""
import array, base64, calendar, colorsys, gzip, io, itertools, json, math, os, random, re, struct, sys, time, unicodedata, urllib.error, urllib.parse, urllib.request, zipfile, zlib

args, name_given, country, region_given = sys.argv[1:], None, None, None
for option in ("--name", "--country", "--region"):
    if option in args[:-1]:
        value = args[args.index(option) + 1]
        del args[args.index(option):args.index(option) + 2]
        if option == "--name": name_given = value
        elif option == "--country": country = value
        else: region_given = value
if len(args) < 2 or any(a.startswith("--") for a in args) or country not in (None, "fr", "es"):
    sys.exit(__doc__)
gpx_path, out_path = args[0], args[1]
cache = args[2] if len(args) > 2 else out_path + ".cache"
random.seed(20261111)
CELL = 10.0          # terrain grid, metres
STEP = 4.0           # spacing of the route's points, metres
ROAD_HALF = 2.75     # half the width of the route's road
SHOULDER = 0.9       # and the shoulder on each side of it
RES = 5              # the rasters' resolution, metres
PAD = 800            # how far around the track the world goes, metres
TREES = 60_000       # as many trees as a route may have
# What covers a cell of ground, and the kinds of trees: as crates/world reads them.
GRASS, CROP, MEADOW, FOREST, WATER, GARDEN, ORCHARD, FALLOW, SPORT, CEMETERY, SCRUB, VINEYARD, OLIVES, ROCK, SAND = range(15)
BROADLEAF, CONIFER, HEDGE, FRUIT_TREE, OLIVE_TREE, PINE = range(6)
# The species of a tree, where the forests' maps name it (`tree_species`; 0, not said): as crates/world reads them.
(OAK, BEECH, CHESTNUT, POPLAR, DOUGLAS, FIR, SCOTS_PINE, BLACK_PINE, LARCH, UMBRELLA_PINE, ALEPPO_PINE, CORK_OAK, HOLM_OAK,
 MARITIME_PINE) = range(1, 15)
NEEDLES = {DOUGLAS, FIR, SCOTS_PINE, BLACK_PINE, LARCH, UMBRELLA_PINE, ALEPPO_PINE, MARITIME_PINE}
SOUTHERN_PINES = {UMBRELLA_PINE, ALEPPO_PINE, MARITIME_PINE}        # the game's PINE, a wide crown on a bare trunk
# What a road is made of, and half its width: asphalt, stones, the earth of a track, a path.
PAVED, GRAVEL, TRACK, PATH = range(4)
HALF = {PAVED: ROAD_HALF, GRAVEL: 1.9, TRACK: 1.5, PATH: 0.75}
# What kind of road an asphalt one is: two lanes with their lines, a single lane, a street between houses.
LINED, SINGLE, STREET = range(3)

# ---------------------------------------------------------------- what every source needs
def get(url, data=None, timeout=120, missing=False, tries=3):
    """What a URL answers; None for a page that does not exist, when that is allowed. Asked `tries` times, waiting
    longer each time."""
    for attempt in range(tries):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, data=data, headers={"User-Agent": "rustine-import-route"}), timeout=timeout) as r:
                return r.read()
        except urllib.error.HTTPError as e:
            if missing and e.code == 404: return None
            if attempt == tries - 1: raise
        except Exception:
            if attempt == tries - 1: raise
        time.sleep(3 * 2 ** min(attempt, 4))

def get_range(url, at, size, tries=3):
    """Bytes `at` to `at + size` of what a URL serves (an HTTP range), asked `tries` times."""
    for attempt in range(tries):
        try:
            request = urllib.request.Request(url, headers={"User-Agent": "rustine-import-route", "Range": f"bytes={at}-{at + size - 1}"})
            with urllib.request.urlopen(request, timeout=120) as r: return r.read()
        except Exception:
            if attempt == tries - 1: raise
        time.sleep(3 * 2 ** min(attempt, 4))

class Cog:
    """A cloud-optimised GeoTIFF read over HTTP ranges: its full resolution only, of 32-bit floats in square tiles,
    deflated, with or without the horizontal predictor (what the ICGC serves). Needs numpy, which only Spain's
    LiDAR asks for."""
    def __init__(self, url):
        self.url, head = url, get_range(url, 0, 1 << 20)
        order = "<" if head[:2] == b"II" else ">"
        big = struct.unpack(order + "H", head[2:4])[0] == 43
        at = struct.unpack(order + "Q", head[8:16])[0] if big else struct.unpack(order + "I", head[4:8])[0]
        count = struct.unpack(order + ("Q" if big else "H"), head[at:at + (8 if big else 2)])[0]
        first, size = at + (8 if big else 2), 20 if big else 12
        sizes, formats, tags = {1: 1, 3: 2, 4: 4, 11: 4, 12: 8, 16: 8}, {1: "B", 3: "H", 4: "I", 11: "f", 12: "d", 16: "Q"}, {}
        for i in range(count):
            entry = head[first + i * size:first + (i + 1) * size]
            tag, kind = struct.unpack(order + "HH", entry[:4])
            n = struct.unpack(order + ("Q" if big else "I"), entry[4:12] if big else entry[4:8])[0]
            value = entry[12:20] if big else entry[8:12]
            if kind not in formats: continue
            length = sizes[kind] * n
            raw = value[:length] if length <= len(value) else None
            if raw is None:
                where = struct.unpack(order + ("Q" if big else "I"), value)[0]
                raw = head[where:where + length] if where + length <= len(head) else get_range(url, where, length)
            tags[tag] = struct.unpack(order + f"{n}{formats[kind]}", raw)
        self.order, self.width, self.tile_w, self.tile_h = order, tags[256][0], tags[322][0], tags[323][0]
        self.compression, self.predictor = tags[259][0], tags.get(317, (1,))[0]
        if tags[258][0] != 32 or tags.get(339, (1,))[0] != 3 or self.compression not in (1, 8, 32946):
            raise ValueError(f"not a COG of floats this reads: {url}")
        self.offsets, self.counts = tags[324], tags[325]
        self.pixel, self.x0, self.y0 = tags[33550][0], tags[33922][3], tags[33922][4]
        self.across = -(-self.width // self.tile_w)
        self.tiles = {}

    def tile(self, tx, ty):
        import numpy as np
        if (tx, ty) not in self.tiles:
            i = ty * self.across + tx
            if i >= len(self.counts) or self.counts[i] == 0: self.tiles[(tx, ty)] = None
            else:
                data = get_range(self.url, self.offsets[i], self.counts[i])
                if self.compression != 1: data = zlib.decompress(data)
                a = np.frombuffer(data, np.dtype(np.float32).newbyteorder(self.order)).reshape(self.tile_h, self.tile_w)
                if self.predictor == 2: a = np.cumsum(a.view(np.uint32), axis=1, dtype=np.uint32).view(np.float32)
                self.tiles[(tx, ty)] = a.astype(np.float32)
            if len(self.tiles) > 64: self.tiles.pop(next(iter(self.tiles)))
        return self.tiles[(tx, ty)]

    def window(self, west, north, w, h):
        """w x h pixels from the north-west corner (west, north), NaN where there are none."""
        import numpy as np
        c0, r0 = int(round((west - self.x0) / self.pixel)), int(round((self.y0 - north) / self.pixel))
        out = np.full((h, w), np.nan, dtype=np.float32)
        for ty in range(max(r0, 0) // self.tile_h, (r0 + h - 1) // self.tile_h + 1):
            for tx in range(max(c0, 0) // self.tile_w, (c0 + w - 1) // self.tile_w + 1):
                t = self.tile(tx, ty)
                if t is None: continue
                ys, xs = ty * self.tile_h, tx * self.tile_w
                a0, a1, b0, b1 = max(r0, ys), min(r0 + h, ys + self.tile_h), max(c0, xs), min(c0 + w, xs + self.tile_w)
                if a0 < a1 and b0 < b1: out[a0 - r0:a1 - r0, b0 - c0:b1 - c0] = t[a0 - ys:a1 - ys, b0 - xs:b1 - xs]
        return out

def json_of(url, tries=3):
    """What a URL answers, as JSON: asked again when what came is not (a busy server answers with nothing)."""
    for attempt in range(tries):
        data = get(url)
        try: return json.loads(data)
        except ValueError:
            if attempt == tries - 1: sys.exit(f"not JSON from {url[:120]}: {data[:200]!r}")
        time.sleep(3 * 2 ** attempt)

def l93(lat, lon):
    """Lambert-93, France's projection."""
    n, C, xs, ys, e, lon0 = 0.7256077650532670, 11754255.426096, 700000.0, 12655612.049876, 0.0818191910428158, math.radians(3.0)
    phi, lam = math.radians(lat), math.radians(lon)
    L = math.log(math.tan(math.pi / 4 + phi / 2) * ((1 - e * math.sin(phi)) / (1 + e * math.sin(phi))) ** (e / 2))
    R = C * math.exp(-n * L); g = n * (lam - lon0)
    return xs + R * math.sin(g), ys - R * math.cos(g)

def utm(lat, lon, zone):
    """UTM on the ETRS89 ellipsoid, northern hemisphere: Spain's projections (EPSG:25829 to 25831)."""
    a, f = 6378137.0, 1 / 298.257222101
    e2 = f * (2 - f)
    phi, lam, lam0 = math.radians(lat), math.radians(lon), math.radians(zone * 6 - 183)
    N = a / math.sqrt(1 - e2 * math.sin(phi) ** 2)
    T, C, A = math.tan(phi) ** 2, e2 / (1 - e2) * math.cos(phi) ** 2, math.cos(phi) * (lam - lam0)
    M = a * ((1 - e2 / 4 - 3 * e2 ** 2 / 64 - 5 * e2 ** 3 / 256) * phi - (3 * e2 / 8 + 3 * e2 ** 2 / 32 + 45 * e2 ** 3 / 1024) * math.sin(2 * phi)
             + (15 * e2 ** 2 / 256 + 45 * e2 ** 3 / 1024) * math.sin(4 * phi) - (35 * e2 ** 3 / 3072) * math.sin(6 * phi))
    x = 500000 + 0.9996 * N * (A + (1 - T + C) * A ** 3 / 6 + (5 - 18 * T + T * T + 72 * C - 58 * e2 / (1 - e2)) * A ** 5 / 120)
    y = 0.9996 * (M + N * math.tan(phi) * (A * A / 2 + (5 - T + 9 * C + 4 * C * C) * A ** 4 / 24 + (61 - 58 * T + T * T + 600 * C - 330 * e2 / (1 - e2)) * A ** 6 / 720))
    return x, y

def kv_of(said, per_kv):
    """A voltage as data say it (a number, or several separated by ";"), in kV: the highest; 0 when it says none."""
    try: return int(round(max(float(v) for v in said.replace(",", ".").split(";") if v.strip()) / per_kv))
    except ValueError: return 0


# Under this, a power line is the distribution network's, kV: drawn on poles, not pylons.
DISTRIBUTION_KV = 45


def densify(points, step):
    out = [points[0]]
    for a, b in zip(points, points[1:]):
        d = math.dist(a, b)
        k = max(1, int(math.ceil(d / step)))
        out += [(a[0] + (b[0] - a[0]) * i / k, a[1] + (b[1] - a[1]) * i / k) for i in range(1, k + 1)]
    return out

# What is left of a road that runs along the route (the other carriageway of a dual road, dropped where it runs
# within 6.5 m as the route itself): a short piece beside the route all along and running its way, which a game
# would draw as a stub of road in the grass.
BESIDE_M, BESIDE_LONGEST_M = 12.0, 60.0
def only_beside(piece, near):
    """Whether a piece of road (its points, x and z first) lies all along within BESIDE_M of the route, running its
    way, and is shorter than BESIDE_LONGEST_M; `near(x, z)` says how far the route's line is and which way it runs
    there (a unit vector)."""
    dense = densify([p[:2] for p in piece], 2.0)
    if sum(math.dist(a, b) for a, b in zip(dense, dense[1:])) >= BESIDE_LONGEST_M: return False
    for a, b in zip(dense, dense[1:]):
        d, (hx, hz) = near((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)
        length = math.dist(a, b) or 1.0
        if d > BESIDE_M or abs(((b[0] - a[0]) * hx + (b[1] - a[1]) * hz) / length) < 0.9: return False
    return True

class Hash:
    def __init__(self, size): self.size, self.cells = size, {}
    def key(self, x, z): return int(math.floor(x / self.size)), int(math.floor(z / self.size))
    def add(self, x, z, item): self.cells.setdefault(self.key(x, z), []).append(item)
    def near(self, x, z, reach=1):
        kx, kz = self.key(x, z)
        for i in range(kx - reach, kx + reach + 1):
            for j in range(kz - reach, kz + reach + 1):
                yield from self.cells.get((i, j), ())

def smooth(values, radius, loop):
    n, out = len(values), []
    for i in range(n):
        acc, wsum = [0.0] * len(values[0]), 0.0
        for k in range(-radius, radius + 1):
            j = i + k
            if loop: j %= n
            elif j < 0 or j >= n: continue
            w = radius + 1 - abs(k)
            wsum += w
            for c in range(len(acc)): acc[c] += values[j][c] * w
        out.append(tuple(a / wsum for a in acc))
    return out

# Where the route comes by again (back along the same street, or onto it from another), its stretches there are one
# road: each was smoothed along its own way, and one that climbs away soon after had lifted the other's heights
# where they ran together, a road over a road. A point of the line within AGAIN_M of a point of another stretch (at
# least AGAIN_APART_M further along) takes the mean of the two; the change eases out over AGAIN_EASE_M along each
# stretch where it leaves the other. Not on a bridge, in a tunnel or under a deck (`fixed`): their heights are theirs.
AGAIN_M, AGAIN_APART_M, AGAIN_EASE_M = 4.0, 100.0, 40.0
def one_road(pts, ys, fixed, closed, step):
    """The heights of the line `pts` (`ys`) with its stretches that run together as high as each other, and how many
    points were moved so."""
    n = len(pts)
    apart, ease = int(AGAIN_APART_M / step), max(1, int(round(AGAIN_EASE_M / step)))
    def gap(i, j): return min(abs(i - j), n - abs(i - j)) if closed else abs(i - j)
    cells = {}
    for i, (x, z) in enumerate(pts): cells.setdefault((int(math.floor(x / 8.0)), int(math.floor(z / 8.0))), []).append(i)
    shift = {}
    for i, (x, z) in enumerate(pts):
        if fixed[i]: continue
        cx, cz = int(math.floor(x / 8.0)), int(math.floor(z / 8.0))
        near = [(math.dist(pts[j], (x, z)), j) for dx in (-1, 0, 1) for dz in (-1, 0, 1)
                for j in cells.get((cx + dx, cz + dz), ()) if gap(i, j) > apart and not fixed[j]]
        near = [(d, j) for d, j in near if d < AGAIN_M]
        if near: shift[i] = (ys[min(near)[1]] - ys[i]) / 2
    if not shift: return ys, 0
    out = list(ys)
    for i, s in shift.items(): out[i] += s
    # Eased out from each end of a run of such points, along the stretch that leaves the other: the nearest run's
    # change, less and less.
    for i in range(n):
        if i in shift or fixed[i]: continue
        best = None
        for d in range(1, ease + 1):
            for q in (i - d, i + d):
                if closed: q %= n
                elif not 0 <= q < n: continue
                if q in shift:
                    best = (d, shift[q])
                    break
            if best: break
        if best:
            t = best[0] / (ease + 1)
            out[i] += best[1] * (1 - t * t * (3 - 2 * t))
    return out, len(shift)

def fill(poly, cell, x0, z0, nx, nz, paint):
    """Scan-line fill of a polygon (outer ring and holes, even-odd) over a grid of cells, by their centres."""
    zs = [p[1] for ring in poly for p in ring]
    if not zs: return
    r0 = max(int(math.floor((min(zs) - z0) / cell - 0.5)) + 1, 0)
    r1 = min(int(math.floor((max(zs) - z0) / cell - 0.5)), nz - 1)
    for r in range(r0, r1 + 1):
        zc = z0 + (r + 0.5) * cell
        xs = []
        for ring in poly:
            for a, b in zip(ring, ring[1:]):
                if (a[1] <= zc) != (b[1] <= zc):
                    xs.append(a[0] + (zc - a[1]) / (b[1] - a[1]) * (b[0] - a[0]))
        xs.sort()
        for xa, xb in zip(xs[::2], xs[1::2]):
            c0 = max(int(math.ceil((xa - x0) / cell - 0.5)), 0)
            c1 = min(int(math.floor((xb - x0) / cell - 0.5)), nx - 1)
            for c in range(c0, c1 + 1):
                paint(r * nx + c)

def area_of(ring): return abs(sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(ring, ring[1:]))) / 2

def inside(poly, x, z):
    hit = False
    for ring in poly:
        for a, b in zip(ring, ring[1:]):
            if (a[1] <= z) != (b[1] <= z) and x < a[0] + (z - a[1]) / (b[1] - a[1]) * (b[0] - a[0]): hit = not hit
    return hit

def middle_of(ring): return sum(x for x, _ in ring[:-1]) / (len(ring) - 1), sum(z for _, z in ring[:-1]) / (len(ring) - 1)

# ---------------------------------------------------------------- the sources, country by country
# A source fetches what its country publishes into the cache, then hands it over in the route's own metres
# (`local`, set once the area is known): roads, what covers the ground, hedges, buildings, streams, what
# stands out, power lines, the places and their names.
#
# Of a road it says what its data know, and None for what they do not: `lanes`, `measured` (the width of its
# carriageway, when somebody measured it: `width` is never None, and is a guess without it), `oneway` (1 the way
# its points go, -1 against them, 0 both ways), `street` (in a built-up place), `marked` (False: no line on
# it), `foot` (no cars), and `usual`, what a road of its class is when nothing else is said. `above` is 1 for a
# bridge, -1 for a tunnel, 0 on the ground; a height of a point is None when it is not known. Of a railway in
# service: its points, how many tracks it has, whether it is electrified, whether its gauge is narrow, `above`.
# What covers the ground comes with a tint within its class: water that flows (a river, a canal) has the tint 1, a
# lake, a pond or the sea 0. A cemetery is its outline. What a cache made before a source knew of something lacks is fetched
# (`fetch_more`).

OVERPASS = ("https://overpass-api.de/api/interpreter", "https://overpass.kumi.systems/api/interpreter")

def overpass(whats, around, out="tags geom", must=True):
    """What OpenStreetMap has of these selections within `around` (west, south, east, north, in degrees): the
    answer of one of its Overpass servers, as it comes. When none answers, the import stops; or, when it is not
    a `must`, the last error is raised."""
    box = f"({around[1]:.5f},{around[0]:.5f},{around[3]:.5f},{around[2]:.5f})"
    query = "[out:json][timeout:240];(" + "".join(f"{what}{box};" for what in whats) + f");out {out};"
    for attempt, server in enumerate(OVERPASS * 2):
        try:
            data = get(server, data=urllib.parse.urlencode({"data": query}).encode(), timeout=300)
            json.loads(data)["elements"]
            return data
        except Exception as e:
            if attempt == 2 * len(OVERPASS) - 1:
                if not must: raise
                sys.exit(f"OpenStreetMap does not answer: {e}")
            time.sleep(10)

def tiff_rgb(data):
    """An uncompressed RGB TIFF, as the Géoplateforme serves it: (width, height, pixels from the north-west corner,
    three bytes each). Its strips are put together; anything else is refused."""
    order = "<" if data[:2] == b"II" else ">"
    at = struct.unpack(order + "I", data[4:8])[0]
    tags = {}
    for i in range(struct.unpack(order + "H", data[at:at + 2])[0]):
        tag, kind, count, value = struct.unpack(order + "HHII", data[at + 2 + 12 * i:at + 14 + 12 * i])
        if kind == 3 and count == 1: value = value & 0xFFFF if order == "<" else value >> 16
        tags[tag] = (kind, count, value)
    def values(tag):
        kind, count, value = tags[tag]
        size = {3: 2, 4: 4}[kind]
        if count * size <= 4: return [value] if count == 1 else list(struct.unpack(order + ("H" if size == 2 else "I") * count, struct.pack(order + "I", value)[:count * size]))
        return list(struct.unpack(order + ("H" if size == 2 else "I") * count, data[value:value + count * size]))
    width, height = values(256)[0], values(257)[0]
    if values(259)[0] != 1 or values(277)[0] != 3: sys.exit("the orthophoto: not an uncompressed RGB image")
    pixels = b"".join(data[o:o + c] for o, c in zip(values(273), values(279)))
    return width, height, pixels

def bridge_said(tags):
    """What OpenStreetMap says of a bridge: its name (its own, or a road's that names a bridge), and whether it is
    of masonry arches (True), not (False), or nobody said (None)."""
    name = tags.get("bridge:name") or next((tags[k] for k in ("name", "name:fr", "name:es", "name:ca") if k in tags and re.search(
        r"\b(pont|viaduc|puente|pont|viaducte|viaducto|passerelle|pasarela)\b", tags[k], re.I)), None)
    structure, material = tags.get("bridge:structure"), tags.get("material") or tags.get("bridge:material")
    arches = True if structure == "arch" or material in ("stone", "masonry", "brick") else \
             False if structure or material else None
    return {"name": " ".join(name.split())[:40] if name else None, "arches": arches}

def cycle_codes(names):
    """The numbers of the cycle routes (EuroVelo's, France's véloroutes) among the names of the routes a road is
    part of, as the BD TOPO lists them ("V16 : Avenue Verte London - Paris/M1 - PR du Vexin Français"): the
    walks and the routes without a number are left out."""
    return tuple(sorted({m.group(1) + m.group(2) for m in (re.match(r"\s*(EV|V)\s?([0-9]{1,3})\b", name) for name in (names or "").split("/")) if m}))

def style_of(p):
    """What the BD TOPO knows of a building's looks (from the land registry's files, for about half of them):
    [walls, roof, floors, year, rise]. Walls and roof are the registry's two digits, a material each (0 unknown;
    walls: 1 stone, 2 millstone, 3 concrete, 4 brick, 5 blocks, 6 wood, 9 other; roof: 1 tiles, 2 slate,
    3 zinc or aluminium, 4 concrete, 9 other); floors as the registry counts them (0 unknown); the year it
    stood by (0 unknown); and how high its roof rises above its gutter, decimetres (-1 unknown). Five numbers, and
    no more: games 0.30 read exactly five (the colour of the roof is `roofs`, a list of its own)."""
    def number(value):
        try: return int(value)
        except (TypeError, ValueError): return 0
    try: year = int(str(p.get("date_d_apparition") or "")[:4])
    except ValueError: year = 0
    try: rise = min(max(round((float(p["altitude_maximale_toit"]) - float(p["altitude_minimale_toit"])) * 10), 0), 250)
    except (KeyError, TypeError, ValueError): rise = -1
    return [number(p.get("materiaux_des_murs")) % 100, number(p.get("materiaux_de_la_toiture")) % 100,
            min(number(p.get("nombre_d_etages")), 30), year if 1000 <= year <= 2100 else 0, rise]

class France:
    """The Géoplateforme of the Institut national de l'information géographique et forestière."""
    code, climate, sea = "fr", "temperate", True
    wood = (9.0, 8.0)        # a tree the surface model says nothing of: at least so tall, and up to so much more
    sources = ["IGN: RGE ALTI, LiDAR HD, BD TOPO, BD Forêt, Registre parcellaire graphique (Licence Ouverte 2.0)"]
    LAYERS = {"batiment": "BDTOPO_V3:batiment", "vegetation": "BDTOPO_V3:zone_de_vegetation", "haie": "BDTOPO_V3:haie",
              "route": "BDTOPO_V3:troncon_de_route", "eau": "BDTOPO_V3:surface_hydrographique", "cours": "BDTOPO_V3:troncon_hydrographique",
              "ponctuel": "BDTOPO_V3:construction_ponctuelle", "pylone": "BDTOPO_V3:pylone", "ligne": "BDTOPO_V3:ligne_electrique",
              "reservoir": "BDTOPO_V3:reservoir", "habitation": "BDTOPO_V3:zone_d_habitation", "cimetiere": "BDTOPO_V3:cimetiere",
              "sport": "BDTOPO_V3:terrain_de_sport", "voie_ferree": "BDTOPO_V3:troncon_de_voie_ferree",
              "zone": "BDTOPO_V3:zone_d_activite_ou_d_interet", "lineaire": "BDTOPO_V3:construction_lineaire",
              "transport": "BDTOPO_V3:equipement_de_transport",
              "hydro_detail": "BDTOPO_V3:detail_hydrographique", "oro_detail": "BDTOPO_V3:detail_orographique",
              "repere": "BDTOPO_V3:point_de_repere", "foret": "LANDCOVER.FORESTINVENTORY.V2:formation_vegetale",
              "parc": "BDTOPO_V3:parc_ou_reserve", "estran": "BDTOPO_V3:zone_d_estran",
              "rpg": "IGNF_RPG_PARCELLES-AGRICOLES-CATEGORISEES_2024:parcelles_agricole_categorisees_2024"}
    RASTERS = {"mnt": "ELEVATION.ELEVATIONGRIDCOVERAGE.HIGHRES", "mns": "ELEVATION.ELEVATIONGRIDCOVERAGE.HIGHRES.MNS"}
    ROADS = {"Route à 1 chaussée": 0, "Route à 2 chaussées": 0, "Rond-point": 0, "Type autoroutier": 1, "Bretelle": 1, "Route empierrée": 2, "Chemin": 2, "Sentier": 3}
    SURFACES = {"Route empierrée": GRAVEL, "Chemin": TRACK, "Sentier": PATH, "Escalier": PATH}
    KINDS = {"Eglise": 2, "Chapelle": 3, "Château": 4, "Tour, donjon": 5, "Serre": 7, "Silo": 8, "Fort, blockhaus, casemate": 9}
    CROPS = {"BTH": 0, "BTA": 0, "BTP": 0, "BDH": 0, "AVP": 0, "AVH": 0, "TTH": 0, "SGH": 0, "EPE": 0,     # wheat and the like
             "ORH": 1, "ORP": 1,                                                                           # barley
             "CZH": 2, "CZP": 2,                                                                           # rapeseed
             "MIS": 3, "MIE": 3, "MID": 3,                                                                 # maize
             "BTN": 4, "PTC": 4,                                                                           # beet, potatoes
             "TRN": 5,                                                                                     # sunflower
             "LIF": 6, "LIH": 6, "LIP": 6,                                                                 # flax
             "PHI": 7, "PPR": 7, "FVL": 7, "POI": 7, "FEV": 7,                                             # peas and beans
             "LUZ": 8}                                                                                      # alfalfa
    MEADOWS = {"PPH", "PRL", "PTR", "SPH", "SPL", "BOR", "MLG"}
    VINES = {"VRC", "VRT", "VRN", "RVI"}                  # vines for wine and for the table, young ones, replanted
    # The roads no car goes along but those of the people who live there: where cyclists ride (`greenways`).
    QUIET = {"Piste cyclable", "Sentier", "Chemin", "Route empierrée", "Escalier"}
    BEACHES = {"Baignade surveillée", "Plage"}           # zones d'activité ou d'intérêt that are beaches
    BEACH_M = 22.0                                        # how far a beach marked by a point reaches
    FLOWING = {"Cours d'eau", "Ecoulement naturel", "Ecoulement canalisé", "Canal"}

    def project(self, lat, lon): return l93(lat, lon)

    def region(self): return "FR"

    def fetch(self, bbox, around):
        """Downloads what the cache lacks for this rectangle (Lambert-93 metres)."""
        os.makedirs(cache, exist_ok=True)
        w, h = (bbox[2] - bbox[0]) // RES, (bbox[3] - bbox[1]) // RES
        box = ",".join(str(v) for v in bbox)
        for name, layer in self.RASTERS.items():
            if os.path.exists(f"{cache}/{name}.bil"): continue
            open(f"{cache}/{name}.bil", "wb").write(self.raster(layer, bbox, w, h))
            print(f"fetched {name}: {w} x {h} heights")
        self.fetch_layers(box)
        json.dump({"bbox": bbox, "w": w, "h": h, "res": RES}, open(f"{cache}/dem.json", "w"))

    def fetch_more(self, bbox, around):
        self.fetch_layers(",".join(str(v) for v in bbox))

    ORTHO_M = 1000                                       # an orthophoto tile is a square kilometre, at a metre a pixel

    def orthophoto(self, e, n):
        """The orthophoto of the square kilometre whose south-west corner is (e, n), Lambert-93: (width, height,
        RGB bytes from the north-west corner), fetched once into the cache."""
        os.makedirs(f"{cache}/ortho", exist_ok=True)
        path = f"{cache}/ortho/{e}_{n}.tif"
        if not os.path.exists(path):
            side = self.ORTHO_M
            q = {"SERVICE": "WMS", "VERSION": "1.3.0", "REQUEST": "GetMap", "LAYERS": "ORTHOIMAGERY.ORTHOPHOTOS", "STYLES": "",
                 "CRS": "EPSG:2154", "BBOX": f"{e},{n},{e + side},{n + side}", "WIDTH": str(side), "HEIGHT": str(side), "FORMAT": "image/tiff"}
            data = get("https://data.geopf.fr/wms-r/wms?" + urllib.parse.urlencode(q))
            if data[:4] not in (b"II*\x00", b"MM\x00*"): sys.exit(f"the orthophoto: not the image asked for: {data[:200]!r}")
            open(path, "wb").write(data)
        return tiff_rgb(open(path, "rb").read())

    LIDAR_M = 250                                        # a square of the LiDAR HD, at a metre a pixel

    def lidar(self, e, n):
        """The height of what stands on the ground (the LiDAR HD's MNH) over the square of LIDAR_M metres whose
        south-west corner is (e, n), Lambert-93, a metre a pixel from its north-west corner (-9999: not seen),
        fetched once into the cache; None where the LiDAR has not flown over most of it yet."""
        return self.lidar_square("MNH", f"{e}_{n}", e, n)

    def lidar_ground(self, e, n):
        """The same square of the LiDAR HD's ground (its MNT): the height of the ground itself, metres."""
        return self.lidar_square("MNT", f"mnt-{e}_{n}", e, n)

    def lidar_square(self, model, called, e, n):
        os.makedirs(f"{cache}/lidar", exist_ok=True)
        path, side = f"{cache}/lidar/{called}.bil", self.LIDAR_M
        if not os.path.exists(path):
            q = {"SERVICE": "WMS", "VERSION": "1.3.0", "REQUEST": "GetMap", "LAYERS": f"IGNF_LIDAR-HD_{model}_ELEVATION.ELEVATIONGRIDCOVERAGE.LAMB93",
                 "STYLES": "", "CRS": "EPSG:2154", "BBOX": f"{e},{n},{e + side},{n + side}", "WIDTH": str(side), "HEIGHT": str(side),
                 "FORMAT": "image/x-bil;bits=32"}
            data = get("https://data.geopf.fr/wms-r/wms?" + urllib.parse.urlencode(q))
            if len(data) != side * side * 4: sys.exit(f"the LiDAR: not the heights asked for: {data[:200]!r}")
            open(path, "wb").write(data)
        heights = array.array("f"); heights.frombytes(open(path, "rb").read())
        return heights if sum(1 for v in heights if v > -1000) > len(heights) // 2 else None

    # The largest side of a raster the service gives at once, in cells.
    PIECE = 4000

    def raster(self, layer, bbox, w, h):
        """A raster of w x h cells over bbox, its rows from the north: asked for in pieces of PIECE cells a side at
        most (the service refuses more than 5000), put side by side; a route that fits in one asks as it always did."""
        out = bytearray(w * h * 4)
        for y0 in range(0, h, self.PIECE):
            for x0 in range(0, w, self.PIECE):
                pw, ph = min(self.PIECE, w - x0), min(self.PIECE, h - y0)
                piece = (bbox[0] + x0 * RES, bbox[3] - (y0 + ph) * RES, bbox[0] + (x0 + pw) * RES, bbox[3] - y0 * RES)
                q = {"SERVICE": "WMS", "VERSION": "1.3.0", "REQUEST": "GetMap", "LAYERS": layer, "STYLES": "", "CRS": "EPSG:2154",
                     "BBOX": ",".join(str(v) for v in piece), "WIDTH": str(pw), "HEIGHT": str(ph), "FORMAT": "image/x-bil;bits=32"}
                data = get("https://data.geopf.fr/wms-r/wms?" + urllib.parse.urlencode(q))
                if len(data) != pw * ph * 4: sys.exit(f"{layer}: not the raster asked for: {data[:200]!r}")
                for row in range(ph):
                    at = ((y0 + row) * w + x0) * 4
                    out[at:at + pw * 4] = data[row * pw * 4:(row + 1) * pw * 4]
        return bytes(out)

    def fetch_layers(self, box):
        for name, layer in self.LAYERS.items():
            if os.path.exists(f"{cache}/{name}.json"): continue
            features, start = [], 0
            while True:
                q = {"SERVICE": "WFS", "VERSION": "2.0.0", "REQUEST": "GetFeature", "TYPENAMES": layer, "SRSNAME": "EPSG:2154",
                     "BBOX": box + ",EPSG:2154", "OUTPUTFORMAT": "application/json", "COUNT": "1000", "STARTINDEX": str(start)}
                page = json_of("https://data.geopf.fr/wfs/ows?" + urllib.parse.urlencode(q))["features"]
                features += page
                if len(page) < 1000: break
                start += 1000
            json.dump(features, open(f"{cache}/{name}.json", "w"))
            print(f"fetched {name}: {len(features)}")

    def load(self, name): return json.load(open(f"{cache}/{name}.json"))

    def rings_of(self, feature):
        g = feature["geometry"]
        polys = g["coordinates"] if g["type"] == "MultiPolygon" else [g["coordinates"]]
        for poly in polys:
            yield [[self.local(c[0], c[1]) for c in ring] for ring in poly]

    def centre(self, feature): return middle_of(next(self.rings_of(feature))[0])

    def roads(self):
        for f in self.load("route"):
            p = f["properties"]
            # The BD TOPO says -1000 for a height it does not know; its position is a number of levels, in text.
            try: level = int(p.get("position_par_rapport_au_sol") or 0)
            except ValueError: level = 0
            yield {"points": [(*self.local(c[0], c[1]), c[2] if len(c) > 2 and c[2] > -999 else None) for c in f["geometry"]["coordinates"]],
                   "kind": self.ROADS.get(p.get("nature")),
                   "snap": p.get("nature") not in ("Type autoroutier", "Bretelle") and p.get("etat_de_l_objet") in (None, "En service"),
                   "through": p.get("nature") == "Type autoroutier",
                   "above": (level > 0) - (level < 0),
                   "width": p.get("largeur_de_chaussee"), "surface": self.SURFACES.get(p.get("nature"), PAVED),
                   "lanes": p.get("nombre_de_voies"), "measured": p.get("largeur_de_chaussee"),
                   # A car's average speed along it, km/h (the BD TOPO says 0 or 1 of a track or a path).
                   "speed": p.get("vitesse_moyenne_vl") if isinstance(p.get("vitesse_moyenne_vl"), (int, float)) and p.get("vitesse_moyenne_vl") >= 15 else None,
                   "oneway": {"Sens direct": 1, "Sens inverse": -1}.get(p.get("sens_de_circulation"), 0),
                   "street": p.get("urbain"), "marked": None, "foot": False, "usual": LINED,
                   "number": p.get("cpx_numero"), "cycle": cycle_codes(p.get("cpx_toponyme_itineraire_autre")),
                   "ring": p.get("nature") == "Rond-point", "importance": int(p.get("importance") or 6) if str(p.get("importance") or "").isdigit() else 6,
                   "greenway": p.get("itineraire_vert") is True or p.get("nature") in self.QUIET or
                               p.get("acces_vehicule_leger") in ("Physiquement impossible", "Restreint aux ayants droit", "Interdit"),
                   "name": p.get("nom_voie_ban_gauche") or p.get("nom_voie_ban_droite")}

    def covers(self):
        """What covers the ground, in the order it is painted: a kind, a tint, a shade (True: one at random for the
        parcel) and polygons."""
        for f in self.load("rpg"):
            crop = (f["properties"].get("code_cultu") or "").upper()
            if crop in self.MEADOWS: kind, tint = MEADOW, 0
            elif crop.startswith("J"): kind, tint = FALLOW, 0
            elif crop in self.VINES: kind, tint = VINEYARD, 0
            elif crop in ("VRG", "PVP"): kind, tint = ORCHARD, 0
            else: kind, tint = CROP, self.CROPS.get(crop, 9)
            yield kind, tint, True, self.rings_of(f)
        for f in self.load("vegetation"):
            nature = f["properties"].get("nature") or ""
            if nature == "Haie": continue
            if nature == "Verger": kind, tint = ORCHARD, 0
            elif nature == "Vigne": kind, tint = VINEYARD, 0
            elif "conif" in nature.lower(): kind, tint = FOREST, 2
            elif "mixte" in nature.lower(): kind, tint = FOREST, 1
            elif nature in ("Bois", "Peupleraie") or nature.startswith("Forêt"): kind, tint = FOREST, 0
            else: kind, tint = GRASS, 1                      # heath and the like
            yield kind, tint, True, self.rings_of(f)
        # The foreshore, between the tides: sand and shingle are a beach, rocks rock.
        for f in self.load("estran"):
            kind = {"Sable": SAND, "Graviers ou galets": SAND, "Rocher": ROCK}.get(f["properties"].get("nature"))
            if kind is not None: yield kind, 0, None, list(self.rings_of(f))
        # A bathing place is a beach where it is not water (the water comes after it). The BD TOPO often marks
        # one by a square of a few metres around a point: the beach is then what lies within BEACH_M of it.
        for name, kind in (("sport", SPORT), ("cimetiere", CEMETERY), ("zone", SAND), ("eau", WATER)):
            for f in self.load(name):
                nature = f["properties"].get("nature") or ""
                if name == "sport" and "terrain" not in nature.lower(): continue
                rings = self.rings_of(f)
                if name == "zone":
                    if nature not in self.BEACHES: continue
                    rings = list(rings)
                    if all(area_of(poly[0]) < 400 for poly in rings):
                        cx, cz = middle_of(rings[0][0])
                        rings = [[[(cx + self.BEACH_M * math.cos(a * math.pi / 8), cz + self.BEACH_M * math.sin(a * math.pi / 8))
                                   for a in range(17)]]]
                # Water that flows has the tint 1 (a lake, a pond, the sea: 0).
                if name == "eau" and nature in self.FLOWING: yield kind, 1, 0, rings
                else: yield kind, 0, None, rings

    # The BD Forêt's species of a wood (its `essence`, that of three quarters of its trees at least, or of the most
    # in a mixture of pines), and what it does not name: broadleaves, conifers, a mixture.
    ESSENCES = {"Chênes décidus": ((OAK, 1.0),), "Chênes sempervirents": ((HOLM_OAK, 1.0),), "Hêtre": ((BEECH, 1.0),),
                "Châtaignier": ((CHESTNUT, 1.0),), "Peuplier": ((POPLAR, 1.0),), "Douglas": ((DOUGLAS, 1.0),),
                "Sapin, épicéa": ((FIR, 1.0),), "Pin sylvestre": ((SCOTS_PINE, 1.0),), "Pin laricio, pin noir": ((BLACK_PINE, 1.0),),
                "Pin maritime": ((MARITIME_PINE, 1.0),), "Pin d'Alep": ((ALEPPO_PINE, 1.0),),
                "Pin à crochets, pin cembro": ((SCOTS_PINE, 1.0),), "Pins mélangés": ((SCOTS_PINE, 0.5), (BLACK_PINE, 0.5)),
                "Mélèze": ((LARCH, 1.0),)}

    def woods(self):
        """The woods whose species the BD Forêt names: (polygons, ((species, share), …))."""
        for f in self.load("foret"):
            mix = self.ESSENCES.get(f["properties"].get("essence") or "")
            if mix and f.get("geometry"): yield list(self.rings_of(f)), mix

    def hedges(self):
        lines = [[self.local(c[0], c[1]) for c in f["geometry"]["coordinates"]] for f in self.load("haie")]
        for f in self.load("vegetation"):
            if (f["properties"].get("nature") or "") == "Haie":
                for poly in self.rings_of(f): lines.append(poly[0])
        return lines

    def buildings(self):
        """Outlines, what each building is, its height (to the gutter) when it is known, and what is known of
        its looks: `style_of`."""
        for f in self.load("batiment"):
            p = f["properties"]
            if p.get("nature") in self.KINDS: kind = self.KINDS[p["nature"]]
            elif p.get("usage_1") in ("Agricole", "Industriel") or (p.get("nature") or "").startswith("Industriel"): kind = 1
            elif p.get("construction_legere") or p.get("usage_1") == "Annexe": kind = 6
            else: kind = 0
            for poly in self.rings_of(f): yield poly[0], kind, p.get("hauteur"), style_of(p)

    def streams(self):
        for f in self.load("cours"):
            p = f["properties"]
            if p.get("nature") != "Ecoulement naturel" or p.get("position_par_rapport_au_sol") not in (None, "0"): continue
            # As wide as the data's class says: a few metres, or more (then often in water the BD TOPO draws too).
            wide = p.get("classe_de_largeur") in ("Entre 5 et 15 m", "Entre 15 et 50 m", "Plus de 50 m")
            yield [self.local(c[0], c[1]) for c in f["geometry"]["coordinates"]], 6.0 if wide else 2.2 if p.get("persistance") == "Permanent" else 1.0

    def landmarks(self, canopy):
        out = []
        for f in self.load("pylone"):
            x, z = self.local(*f["geometry"]["coordinates"][:2])
            out.append({"kind": "pylon", "x": round(x, 1), "z": round(z, 1), "height": float(f["properties"].get("hauteur") or 27.0)})
        for f in self.load("reservoir"):
            if "Château d'eau" != f["properties"].get("nature"): continue
            x, z = self.centre(f)
            out.append({"kind": "water_tower", "x": round(x, 1), "z": round(z, 1), "height": float(f["properties"].get("hauteur") or 30.0)})
        for f in self.load("ponctuel"):
            kind = {"Croix": "cross", "Clocher": "steeple", "Cheminée": "chimney", "Antenne": "antenna",
                    "Eolienne": "wind_turbine", "Phare": "lighthouse"}.get(f["properties"].get("nature"))
            if not kind or f["properties"].get("nature_detaillee") in self.STATUES: continue          # a statue: `heritage`
            x, z = self.local(*f["geometry"]["coordinates"][:2])
            # A wind turbine's height is its hub's.
            h = f["properties"].get("hauteur") or {"cross": 3.0, "steeple": max(18.0, min(canopy(x, z), 45.0)), "chimney": max(12.0, min(canopy(x, z), 40.0)),
                                                   "antenna": max(15.0, min(canopy(x, z), 45.0)), "wind_turbine": 100.0, "lighthouse": 15.0}[kind]
            out.append({"kind": kind, "x": round(x, 1), "z": round(z, 1), "height": round(float(h), 1)})
        return out

    def wires(self):
        return [[self.local(c[0], c[1]) for c in f["geometry"]["coordinates"]] for f in self.load("ligne")]

    def wire_kv(self):
        """The voltage of each of its lines, kV (0 unknown), in the order of `wires`: the BD TOPO's "63 kV"."""
        return [kv_of((f["properties"].get("voltage") or "").replace("kV", "").strip(), 1) for f in self.load("ligne")]

    def distribution(self): return []                 # Enedis's, fetched apart (`power`)

    STATUES = {"Vierge", "Statue"}                        # the BD TOPO files them as crosses

    def spots(self, name):
        """The points of a layer: (feature, x, z)."""
        for f in self.load(name):
            g = f["geometry"] or {}
            for c in ([g["coordinates"]] if g.get("type") == "Point" else g.get("coordinates") or [] if g.get("type") == "MultiPoint" else []):
                yield (f, *self.local(c[0], c[1]))

    def walls(self):
        """Walls, as lines: (points, whether it holds the ground up)."""
        for f in self.load("lineaire"):
            nature, g = f["properties"].get("nature"), f["geometry"] or {}
            if nature not in ("Mur", "Mur de soutènement") or f["properties"].get("etat_de_l_objet") not in (None, "En service"): continue
            for line in (g.get("coordinates") or [] if g.get("type") == "MultiLineString" else [g.get("coordinates") or []]):
                if len(line) > 1: yield [self.local(c[0], c[1]) for c in line], nature == "Mur de soutènement"

    # What the BD TOPO builds at the water (its constructions linéaires of nature Quai and Barrage, by their
    # nature_detaillee), as crates/world's WaterworkKind says them.
    WORKS = {("Quai", None): "quay", ("Quai", "Ponton"): "pontoon", ("Quai", "Débarcadère"): "pontoon", ("Quai", "Epi"): "groyne",
             ("Quai", "Jetée"): "jetty", ("Quai", "Jetée de dérivation"): "jetty", ("Quai", "Digue"): "jetty",
             ("Quai", "Cale"): "slipway", ("Barrage", None): "weir", ("Barrage", "Seuil"): "weir", ("Barrage", "Vanne"): "weir"}

    def waterworks(self):
        """Quays, pontoons, groynes, jetties, slipways and weirs, as lines: (kind, points)."""
        for f in self.load("lineaire"):
            p, g = f["properties"], f["geometry"] or {}
            kind = self.WORKS.get((p.get("nature"), p.get("nature_detaillee")))
            if not kind or p.get("etat_de_l_objet") not in (None, "En service"): continue
            for line in (g.get("coordinates") or [] if g.get("type") == "MultiLineString" else [g.get("coordinates") or []]):
                if len(line) > 1: yield kind, [self.local(c[0], c[1]) for c in line]

    def fences(self): return []                       # OpenStreetMap's (osm_fences)

    def ruins(self):
        """The walls of ruins, as lines."""
        for f in self.load("lineaire"):
            g = f["geometry"] or {}
            if f["properties"].get("nature") != "Ruines": continue
            for line in (g.get("coordinates") or [] if g.get("type") == "MultiLineString" else [g.get("coordinates") or []]):
                if len(line) > 1: yield [self.local(c[0], c[1]) for c in line]

    def rivers(self):
        """The named streams and rivers: (name, line)."""
        for f in self.load("cours"):
            called = f["properties"].get("cpx_toponyme_de_cours_d_eau")
            g = f["geometry"] or {}
            if called and g.get("type") == "LineString": yield called, [self.local(c[0], c[1]) for c in g["coordinates"]]

    def heritage(self):
        """The small things a village is known by: (kind, x, z) of calvaries, statues, wash houses and fountains."""
        for f, x, z in self.spots("ponctuel"):
            p = f["properties"]
            if p.get("nature") == "Calvaire": yield "calvary", x, z
            elif p.get("nature") == "Transformateur": yield "transformer", x, z
            elif p.get("nature_detaillee") in self.STATUES: yield "statue", x, z
        for f in self.load("zone"):
            if f["properties"].get("nature") == "Mairie": yield ("townhall", *self.centre(f))
            # A stud farm or a riding centre: the herds around it are horses.
            elif f["properties"].get("nature") in ("Haras", "Centre équestre"): yield ("stables", *self.centre(f))
            elif f["properties"].get("nature") == "Habitation troglodytique": yield ("troglodyte", *self.centre(f))
        for f, x, z in self.spots("hydro_detail"):
            kind = {"Lavoir": "lavoir", "Fontaine": "water"}.get(f["properties"].get("nature"))
            if kind: yield kind, x, z

    def passes(self):
        """The mountain passes: (name, x, z, altitude or None)."""
        for f, x, z in self.spots("oro_detail"):
            if f["properties"].get("nature") == "Col" and f["properties"].get("toponyme"): yield f["properties"]["toponyme"], x, z, None

    def markers(self):
        """The kilometre markers of the roads (their points de repère): (road number, the marker's number, x, z)."""
        for f, x, z in self.spots("repere"):
            p = f["properties"]
            if p.get("type_de_pr") not in ("PR", "PR0") or p.get("statut") not in (None, "PR valide") or not p.get("route"): continue
            try: yield p["route"], int(p.get("numero")), x, z
            except (TypeError, ValueError): pass

    def pitches(self):
        """Tennis courts and football pitches: (kind, outline)."""
        for f in self.load("sport"):
            p = f["properties"]
            nature, detail = p.get("nature") or "", p.get("nature_detaillee")
            if nature == "Terrain de tennis": kind = "tennis"
            elif nature == "Grand terrain de sport" and detail in (None, "Terrain de football"): kind = "football"
            else: continue
            for poly in self.rings_of(f): yield kind, poly[0]

    def pools(self):
        """The outlines of the outdoor pools the BD TOPO has: public ones (gardens' come from OpenStreetMap)."""
        for f in self.load("sport"):
            if (f["properties"].get("nature") or "") == "Bassin de natation":
                for poly in self.rings_of(f): yield poly[0]

    def railways(self):
        for f in self.load("voie_ferree"):
            p = f["properties"]
            if p.get("etat_de_l_objet") not in (None, "En service") or p.get("nature") in ("Tramway", "Métro", "Transport urbain"): continue
            try: level = int(p.get("position_par_rapport_au_sol") or 0)
            except ValueError: level = 0
            yield {"points": [(*self.local(c[0], c[1]), None) for c in f["geometry"]["coordinates"]],
                   "tracks": max(1, min(int(p.get("nombre_de_voies") or 1), 4)), "electric": bool(p.get("electrifie")),
                   "narrow": p.get("largeur") == "Etroite", "above": (level > 0) - (level < 0)}

    def cemeteries(self):
        for f in self.load("cimetiere"):
            for poly in self.rings_of(f): yield poly[0]

    def campsites(self):
        for f in self.load("zone"):
            if f["properties"].get("nature") != "Camping": continue
            for poly in self.rings_of(f): yield poly[0]

    def car_parks(self):
        """The outlines of its car parks in the open: its equipements de transport of nature "Parking" (not
        those underground nor in a building of their own)."""
        for f in self.load("transport"):
            p = f["properties"]
            if p.get("nature") != "Parking" or any(w in (p.get("nature_detaillee") or "").lower() for w in ("souterrain", "silo", "étage")):
                continue
            for poly in self.rings_of(f): yield poly[0]

    def place_at(self, x, z):
        """The name of the place a point is in, if it is in one."""
        if not hasattr(self, "zones"):
            self.zones = []
            for f in self.load("habitation"):
                p = f["properties"]
                if p.get("nature") not in ("Lieu-dit habité", "Quartier", "Château") or not p.get("toponyme"): continue
                for poly in self.rings_of(f): self.zones.append((int(p.get("importance") or 6), p["toponyme"], poly))
            self.zones.sort(key=lambda zone: zone[0])
        return next((name for _, name, poly in self.zones if inside(poly, x, z)), None)

    def places(self):
        return [{"name": p["toponyme"], "x": round(cx, 1), "z": round(cz, 1), "importance": int(p.get("importance") or 6)}
                for f in self.load("habitation") for p in [f["properties"]] if p.get("toponyme") for cx, cz in [self.centre(f)]]

    def parks(self):
        """The regional and national parks, whose signs stand where a road comes into them: (name, polygons). The
        BD TOPO writes their names with capitals France does not ("Parc Naturel Régional du Vexin Français")."""
        for f in self.load("parc"):
            p = f["properties"]
            if p.get("nature") not in ("Parc naturel régional", "Parc national") or not p.get("toponyme") or not f.get("geometry"): continue
            words = p["toponyme"].split()
            for k, word in enumerate(words[1:], 1):
                if word in ("Naturel", "Régional", "National", "Français", "Française") or word.lower() in ("du", "des", "de", "la", "le"):
                    words[k] = word.lower()
            yield " ".join(words), list(self.rings_of(f))

    def agglomerations(self):
        """The towns and villages that have their signs where a road comes into them: (name, polygons). The
        BD TOPO's inhabited places that bear the name of their commune, or the largest; not its hamlets."""
        def plain(name):
            name = unicodedata.normalize("NFKD", name or "").encode("ascii", "ignore").decode().lower()
            return " ".join(re.sub(r"[-'’]", " ", name).split())
        for f in self.load("habitation"):
            p = f["properties"]
            if p.get("nature") != "Lieu-dit habité" or not p.get("toponyme"): continue
            if plain(p["toponyme"]) != plain(p.get("commune")) and str(p.get("importance")) != "1": continue
            yield p["toponyme"], list(self.rings_of(f))


def protobuf(buf):
    """The fields of a protocol buffers message: number, wire type, value."""
    i, n = 0, len(buf)
    def varint():
        nonlocal i
        value = shift = 0
        while True:
            b = buf[i]; i += 1
            value |= (b & 127) << shift; shift += 7
            if b < 128: return value
    while i < n:
        key = varint()
        number, wire = key >> 3, key & 7
        if wire == 0: value = varint()
        elif wire == 2:
            size = varint()
            value = buf[i:i + size]; i += size
        elif wire == 5: value = buf[i:i + 4]; i += 4
        elif wire == 1: value = buf[i:i + 8]; i += 8
        else: raise ValueError(f"wire type {wire}")
        yield number, wire, value

def vector_tile(data):
    """What a Mapbox vector tile holds: for each feature, its properties and its rings, in fractions of the tile."""
    if data[:2] == b"\x1f\x8b": data = gzip.decompress(data)
    def packed(buf):
        out, value, shift = [], 0, 0
        for b in buf:
            value |= (b & 127) << shift; shift += 7
            if b < 128:
                out.append(value); value = shift = 0
        return out
    def value_of(buf):
        for number, _, v in protobuf(buf):
            if number == 1: return v.decode("utf-8", "replace")
            if number == 2: return struct.unpack("<f", v)[0]
            if number == 3: return struct.unpack("<d", v)[0]
            if number in (4, 5): return v
            if number == 6: return (v >> 1) ^ -(v & 1)
            if number == 7: return bool(v)
    for number, _, layer in protobuf(data):
        if number != 3: continue
        extent, keys, values, features = 4096, [], [], []
        for n, _, v in protobuf(layer):
            if n == 2: features.append(v)
            elif n == 3: keys.append(v.decode())
            elif n == 4: values.append(value_of(v))
            elif n == 5: extent = v
        for feature in features:
            tags, geometry = [], []
            for n, _, v in protobuf(feature):
                if n == 2: tags = packed(v)
                elif n == 4: geometry = packed(v)
            rings, ring, x, y, i = [], [], 0, 0, 0
            while i < len(geometry):
                command, count = geometry[i] & 7, geometry[i] >> 3
                i += 1
                if command == 7:                     # close the ring
                    if ring: rings.append(ring + [ring[0]])
                    ring = []
                    continue
                for _ in range(count):
                    x += (geometry[i] >> 1) ^ -(geometry[i] & 1); y += (geometry[i + 1] >> 1) ^ -(geometry[i + 1] & 1)
                    i += 2
                    if command == 1 and ring:        # a new ring starts
                        rings.append(ring); ring = []
                    ring.append((x / extent, y / extent))
            if ring: rings.append(ring)
            yield {keys[a]: values[b] for a, b in zip(tags[::2], tags[1::2])}, rings


class Spain:
    """The Instituto Geográfico Nacional, SIGPAC, the Catastro and OpenStreetMap."""
    code, climate, sea = "es", "mediterranean", True
    wood = (5.0, 5.0)
    sources = ["Obra derivada de MDT05 y PNOA CC-BY 4.0 scne.es · Catastro · SIGPAC (FEGA) · © OpenStreetMap (ODbL)"]
    ZOOM = 14                # of the SIGPAC tiles: some 1.8 km each
    # What SIGPAC says a parcel is used for, and what covers it. Roads (CA) are left as they are.
    USES = {"TA": (CROP, 0), "TH": (CROP, 4), "IV": (CROP, 9),
            "FO": (FOREST, 1), "PA": (SCRUB, 1), "PR": (SCRUB, 0), "MT": (SCRUB, 0), "PS": (MEADOW, 0),
            "VI": (VINEYARD, 0), "VO": (VINEYARD, 0), "VF": (VINEYARD, 0),
            "OV": (OLIVES, 0), "OF": (OLIVES, 0), "OC": (OLIVES, 0), "FL": (OLIVES, 0),
            "FY": (ORCHARD, 0), "FS": (ORCHARD, 0), "FF": (ORCHARD, 0), "FV": (ORCHARD, 0),
            "CI": (ORCHARD, 0), "CF": (ORCHARD, 0), "CS": (ORCHARD, 0), "CV": (ORCHARD, 0),
            "AG": (SAND, 1),                                  # beds of streams, dry most of the year
            "IM": (ROCK, 0), "ZU": (GARDEN, 0), "ZC": (GARDEN, 0), "ED": (GARDEN, 0)}
    # OpenStreetMap's ways: what they are drawn as, how wide, and whether a track on a bike may follow them.
    # How important a road is, as the BD TOPO counts (1, a motorway, to 6, a track or a path).
    IMPORTANCE = {"motorway": 1, "trunk": 1, "primary": 2, "secondary": 3, "tertiary": 4, "unclassified": 5,
                  "residential": 5, "living_street": 5, "service": 6, "track": 6, "path": 6, "cycleway": 6, "footway": 6}
    HIGHWAYS = {"motorway": (1, 9.0, False), "motorway_link": (1, 6.0, False),
                "trunk": (0, 7.5, True), "trunk_link": (0, 6.0, True), "primary": (0, 7.0, True), "primary_link": (0, 6.0, True),
                "secondary": (0, 6.5, True), "secondary_link": (0, 5.5, True), "tertiary": (0, 5.5, True), "tertiary_link": (0, 5.0, True),
                "unclassified": (0, 4.5, True), "residential": (0, 5.0, True), "living_street": (0, 4.5, True),
                "service": (0, 3.5, True), "road": (0, 4.5, True), "pedestrian": (0, 4.0, True),
                "track": (2, 3.0, True), "cycleway": (3, 2.0, True), "path": (3, 1.2, False), "footway": (3, 1.2, False), "bridleway": (3, 1.5, False)}
    # What OpenStreetMap says a way is made of; where it says nothing, a track is earth and a path a path.
    SURFACES = {"asphalt": PAVED, "paved": PAVED, "concrete": PAVED, "concrete:plates": PAVED, "concrete:lanes": PAVED, "paving_stones": PAVED,
                "sett": PAVED, "cobblestone": PAVED, "chipseal": PAVED,
                "gravel": GRAVEL, "fine_gravel": GRAVEL, "compacted": GRAVEL, "pebblestone": GRAVEL,
                "unpaved": TRACK, "dirt": TRACK, "earth": TRACK, "ground": TRACK, "grass": TRACK, "sand": TRACK, "mud": TRACK}
    NATURAL = {"water": (WATER, 0), "beach": (SAND, 0), "sand": (SAND, 0), "bare_rock": (ROCK, 0), "scree": (ROCK, 0), "cliff": (ROCK, 0)}

    def __init__(self, lon): self.zone = int((lon + 180) // 6) + 1

    def project(self, lat, lon): return utm(lat, lon, self.zone)

    LIDAR_M = 250                                        # a square of the ICGC's LiDAR, at a metre a pixel
    ICGC = {"surface": "https://datacloud.icgc.cat/datacloud/model-superficies/tif_unzip/model-superficies-lidar-catalunya-1m-2021-2023.tif",
            "ground": "https://datacloud.icgc.cat/datacloud/model-elevacions-terreny/tif_unzip/model-elevacions-terreny-lidar-catalunya-1m-2021-2023.tif"}

    def lidar(self, e, n):
        """In Catalonia, the height of what stands on the ground over the square of LIDAR_M metres whose south-west
        corner is (e, n), UTM 31, a metre a pixel from its north-west corner (-9999: not seen): the ICGC's surface
        less its ground (its LiDAR of 2021 to 2023, CC BY 4.0), fetched once into the cache; None elsewhere, without
        numpy, or where it has not flown over most of it."""
        if not hasattr(self, "catalonia"): self.catalonia = self.zone == 31 and self.region() == "ES-CT"
        if not self.catalonia: return None
        os.makedirs(f"{cache}/lidar", exist_ok=True)
        path, side = f"{cache}/lidar/{e}_{n}.bil", self.LIDAR_M
        if not os.path.exists(path):
            try: import numpy as np
            except ImportError: return None
            if not hasattr(self, "cogs"): self.cogs = {name: Cog(url) for name, url in self.ICGC.items()}
            top, ground = (self.cogs[name].window(e, n + side, side, side) for name in ("surface", "ground"))
            heights = top - ground
            heights[~np.isfinite(heights) | (top < -1000) | (ground < -1000)] = -9999.0
            open(path, "wb").write(heights.astype("<f4").tobytes())
        heights = array.array("f"); heights.frombytes(open(path, "rb").read())
        if sum(1 for v in heights if v > -1000) <= len(heights) // 2: return None
        self.icgc_used = True
        return heights

    def region(self):
        """Catalonia is filed apart: its provinces are Barcelona, Girona, Lleida and Tarragona. The area is
        in the province most of its municipalities are in."""
        provinces = [name[:2] for name in os.listdir(f"{cache}/catastro")]
        return "ES-CT" if provinces and max(set(provinces), key=provinces.count) in ("08", "17", "25", "43") else "ES"

    def tiles(self, around):
        n = 2 ** self.ZOOM
        def tile(lon, lat): return int((lon + 180) / 360 * n), int((1 - math.asinh(math.tan(math.radians(lat))) / math.pi) / 2 * n)
        (x0, y1), (x1, y0) = tile(around[0], around[1]), tile(around[2], around[3])
        return [(x, y) for y in range(y0, y1 + 1) for x in range(x0, x1 + 1)]

    def fetch(self, bbox, around):
        """Downloads what the cache lacks for this rectangle: `bbox` in the metres of the UTM zone, `around` the
        same in degrees (west, south, east, north)."""
        os.makedirs(f"{cache}/sigpac", exist_ok=True); os.makedirs(f"{cache}/catastro", exist_ok=True)
        w, h = (bbox[2] - bbox[0]) // RES, (bbox[3] - bbox[1]) // RES
        if not os.path.exists(f"{cache}/mnt.bil"):
            # The relief, two kilometres at a time, on the 5 m grid of the zone.
            crs, heights, side = f"http://www.opengis.net/def/crs/EPSG/0/{25800 + self.zone}", array.array("f", bytes(4 * w * h)), 2000
            for y in range(bbox[1], bbox[3], side):
                for x in range(bbox[0], bbox[2], side):
                    x1, y1 = min(x + side, bbox[2]), min(y + side, bbox[3])
                    cols, rows = (x1 - x) // RES, (y1 - y) // RES
                    text = get("https://servicios.idee.es/wcs-inspire/mdt?SERVICE=WCS&VERSION=2.0.1&REQUEST=GetCoverage&COVERAGEID=Elevacion25830_5"
                               f"&FORMAT=application/asc&SUBSETTINGCRS={crs}&OUTPUTCRS={crs}&SUBSET=x({x},{x1})&SUBSET=y({y},{y1})&SCALESIZE=x({cols}),y({rows})").decode("ascii", "replace")
                    if "ncols" not in text.lower(): sys.exit(f"the relief: not the grid asked for: {text[:300]!r}")
                    words = text[text.lower().index("ncols"):].split()
                    at = 0
                    while not re.fullmatch(r"-?[0-9.]+(e[-+]?[0-9]+)?", words[at], re.I): at += 2      # the header: names and values
                    values = words[at:at + cols * rows]
                    if len(values) != cols * rows: sys.exit(f"the relief: {len(values)} heights for {cols} x {rows}")
                    row0, col0 = (bbox[3] - y1) // RES, (x - bbox[0]) // RES
                    for r in range(rows):
                        for c in range(cols):
                            v = float(values[r * cols + c])
                            heights[(row0 + r) * w + col0 + c] = v if v > -1000 else 0.0
            open(f"{cache}/mnt.bil", "wb").write(heights.tobytes())
            print(f"fetched the relief: {w} x {h} heights")
        towns = set()
        for x, y in self.tiles(around):
            path = f"{cache}/sigpac/{self.ZOOM}-{x}-{y}.pbf"
            if not os.path.exists(path):
                open(path, "wb").write(get(f"https://sigpac-hubcloud.es/mvt/recinto@3857@pbf/{self.ZOOM}/{x}/{y}.pbf", missing=True) or b"")
            for properties, _ in vector_tile(open(path, "rb").read()):
                if "provincia" in properties: towns.add((properties["provincia"], properties["municipio"]))
        print(f"fetched SIGPAC: {len(self.tiles(around))} tiles, {len(towns)} municipalities")
        feeds = {}
        for province, town in sorted(towns):
            path = f"{cache}/catastro/{province:02d}{town:03d}.zip"
            if os.path.exists(path): continue
            if province not in feeds:
                feeds[province] = (get(f"https://www.catastro.hacienda.gob.es/INSPIRE/buildings/{province:02d}/ES.SDGC.bu.atom_{province:02d}.xml", missing=True) or b"").decode("utf-8", "replace")
            found = re.search(rf'href="([^"]*A\.ES\.SDGC\.BU\.{province:02d}{town:03d}\.zip)"', feeds[province])
            data = get(urllib.parse.quote(found.group(1), safe=":/"), missing=True) if found else None
            if not data: print(f"no buildings from the Catastro for municipality {province:02d}{town:03d}")
            open(path, "wb").write(data or b"")
        if not os.path.exists(f"{cache}/osm.json"):
            whats = ('way["highway"]', 'way["waterway"]', 'way["natural"~"^(water|beach|sand|bare_rock|scree)$"]', 'way["power"="line"]',
                     'node["power"="tower"]', 'node["place"~"^(city|town|village|hamlet)$"]',
                     'node["man_made"~"^(lighthouse|water_tower|mast|tower|chimney|cross)$"]', 'node["historic"="wayside_cross"]',
                     'nwr["amenity"="place_of_worship"]')
            data = self.overpass(whats, around)
            open(f"{cache}/osm.json", "wb").write(data)
            print(f"fetched OpenStreetMap: {len(json.loads(data)['elements'])} elements")
        json.dump({"bbox": bbox, "w": w, "h": h, "res": RES, "country": "es", "around": around}, open(f"{cache}/dem.json", "w"))
        self.fetch_more(bbox, around)

    def overpass(self, whats, around): return overpass(whats, around)

    ORTHO_M = 1000                                       # an orthophoto tile is a square kilometre, at a metre a pixel

    def orthophoto(self, e, n):
        """The PNOA's orthophoto of the square kilometre whose south-west corner is (e, n), in the metres of the UTM
        zone: (width, height, RGB bytes from the north-west corner), fetched once into the cache; None when the
        server will not give it (it has its moments): the roofs there have the colours of their kind, and the next
        import asks again."""
        os.makedirs(f"{cache}/ortho", exist_ok=True)
        path = f"{cache}/ortho/{e}_{n}.tif"
        if not os.path.exists(path):
            side = self.ORTHO_M
            q = {"SERVICE": "WMS", "VERSION": "1.3.0", "REQUEST": "GetMap", "LAYERS": "OI.OrthoimageCoverage", "STYLES": "",
                 "CRS": f"EPSG:{25800 + self.zone}", "BBOX": f"{e},{n},{e + side},{n + side}", "WIDTH": str(side), "HEIGHT": str(side),
                 "FORMAT": "image/tiff"}
            try: data = get("https://www.ign.es/wms-inspire/pnoa-ma?" + urllib.parse.urlencode(q), timeout=180, tries=5)
            except Exception as error:
                print(f"the orthophoto of {e}, {n}: the PNOA does not give it ({error}): its roofs keep the colours of their kind")
                return None
            if data[:4] not in (b"II*\x00", b"MM\x00*"): sys.exit(f"the orthophoto: not the image asked for: {data[:200]!r}")
            open(path, "wb").write(data)
        return tiff_rgb(open(path, "rb").read())

    def fetch_more(self, bbox, around):
        """What caches made before railways and cemeteries were read lack: they are asked for apart."""
        if not os.path.exists(f"{cache}/mfe.json"):
            # The Mapa Forestal's woods that have trees, and their species; when it does not answer, the woods go
            # without, and the next import asks again.
            try:
                woods, start = [], 0
                while True:
                    q = {"service": "WFS", "version": "2.0.0", "request": "GetFeature", "typeNames": "foto_fija_mfe:ff_form_arbolada",
                         "count": "1000", "startIndex": str(start), "outputFormat": "application/json", "srsName": "EPSG:4326",
                         "propertyName": "nom_sp1,nm_o1,nom_sp2,nm_o2,nom_sp3,nm_o3,geom",
                         "CQL_FILTER": f"id_sp1 > 0 AND BBOX(geom, {around[0]}, {around[1]}, {around[2]}, {around[3]}, 'EPSG:4326')"}
                    page = json.loads(get("https://iepnb.gob.es/geoserver/foto_fija_mfe/wfs?" + urllib.parse.urlencode(q), timeout=180))["features"]
                    woods += page
                    if len(page) < 1000: break
                    start += 1000
                json.dump(woods, open(f"{cache}/mfe.json", "w"))
                print(f"fetched the Mapa Forestal: {len(woods)} woods")
            except Exception as error:
                print(f"the Mapa Forestal does not answer ({error}): the woods go without their species")
        if not os.path.exists(f"{cache}/osm-more.json"):
            data = self.overpass(('way["railway"~"^(rail|narrow_gauge|light_rail|preserved)$"]', 'way["landuse"="cemetery"]',
                                  'way["amenity"="grave_yard"]'), around)
            open(f"{cache}/osm-more.json", "wb").write(data)
            print(f"fetched OpenStreetMap's railways and cemeteries: {len(json.loads(data)['elements'])} elements")

    def osm(self, kind, more=False):
        name = "more_elements" if more else "elements"
        if not hasattr(self, name):
            setattr(self, name, json.load(open(f"{cache}/{'osm-more' if more else 'osm'}.json"))["elements"])
        return [e for e in getattr(self, name) if e["type"] == kind and "tags" in e]

    def line(self, way): return [self.local(*self.project(p["lat"], p["lon"])) for p in way.get("geometry", ())]

    def spot(self, node): return self.local(*self.project(node["lat"], node["lon"]))

    def roads(self):
        for way in self.osm("way"):
            tags = way["tags"]
            what = self.HIGHWAYS.get(tags.get("highway"))
            if not what or tags.get("area") == "yes" or tags.get("service") in ("parking_aisle", "driveway", "drive-through"): continue
            kind, width, snap = what
            measured = None
            try: width = measured = min(max(float(tags["width"].replace(",", ".").split()[0]), 1.0), 14.0)
            except (KeyError, ValueError, IndexError): pass
            highway = tags.get("highway")
            lanes = int(tags["lanes"]) if tags.get("lanes", "").isdigit() else None
            oneway = -1 if tags.get("oneway") == "-1" else 1 if tags.get("oneway") in ("yes", "true", "1") or tags.get("junction") == "roundabout" else 0
            # A street: where people live, or wherever a pavement runs along it. Elsewhere the houses will say.
            street = True if highway in ("residential", "living_street", "pedestrian") or tags.get("sidewalk") in ("both", "left", "right", "yes", "separate") else None
            points = self.line(way)
            if len(points) < 2: continue
            # A bridge or a tunnel has its own heights; they are not known, and are drawn from its two ends.
            own = 1 if tags.get("bridge", "no") != "no" else -1 if tags.get("tunnel", "no") not in ("no", "building_passage") else 0
            surface = self.SURFACES.get(tags.get("surface"), {2: TRACK, 3: PAVED if tags.get("highway") == "cycleway" else PATH}.get(kind, PAVED))
            if kind == 3 and surface == TRACK: surface = PATH                    # a path is narrow whatever it is made of
            yield {"points": [(x, z, None) for x, z in points], "kind": kind, "snap": snap, "above": own, "width": width, "surface": surface,
                   "through": highway == "motorway",
                   "lanes": lanes, "measured": measured, "oneway": oneway, "street": street,
                   "speed": int(tags["maxspeed"]) if tags.get("maxspeed", "").isdigit() and int(tags["maxspeed"]) >= 15 else None,
                   "marked": False if tags.get("lane_markings") == "no" else None, "foot": highway == "pedestrian",
                   "usual": SINGLE if highway in ("unclassified", "service", "road", "track", "cycleway") else LINED,
                   "number": tags.get("ref"), "cycle": (), "ring": tags.get("junction") in ("roundabout", "circular"),
                   "importance": self.IMPORTANCE.get(highway, 6), "bridge": bridge_said(tags) if own > 0 else None,
                   "greenway": highway in ("cycleway", "track", "path", "footway", "bridleway") or
                               tags.get("motor_vehicle") == "no" or tags.get("access") == "no",
                   "name": tags.get("name")}

    def covers(self):
        for x, y in self.tiles(self.around):
            n = 2 ** self.ZOOM
            for properties, rings in vector_tile(open(f"{cache}/sigpac/{self.ZOOM}-{x}-{y}.pbf", "rb").read()):
                what = self.USES.get(properties.get("uso_sigpac"))
                if not what or not rings: continue
                # A parcel keeps its shade from one tile to the next.
                shade = sum(int(properties.get(key) or 0) * weight for key, weight in (("municipio", 13), ("poligono", 31), ("parcela", 17), ("recinto", 5))) % 16
                poly = []
                for ring in rings:
                    points = []
                    for u, v in ring:
                        lon = (x + u) / n * 360 - 180
                        lat = math.degrees(math.atan(math.sinh(math.pi * (1 - 2 * (y + v) / n))))
                        points.append(self.local(*self.project(lat, lon)))
                    poly.append(points)
                yield what[0], what[1], shade, [poly]
        for way in self.osm("way"):
            what = self.NATURAL.get(way["tags"].get("natural"))
            points = self.line(way)
            if not what or len(points) <= 3 or points[0] != points[-1]: continue
            # Water that flows has the tint 1 (a lake, a pond, the sea: 0).
            if what[0] == WATER and way["tags"].get("water") in ("river", "canal", "stream", "ditch", "drain"): yield WATER, 1, 0, [[points]]
            else: yield what[0], what[1], None, [[points]]

    def hedges(self):
        return [points for kind, points in self.topography() if kind == "hedge"]

    # In Catalonia, the ICGC's Topografia territorial (CC BY 4.0): a GeoPackage of ten gigabytes the importer does
    # not download itself, read where it lies on this machine (ICGC_TOPOGRAPHY says where, else TOPOGRAPHY), what
    # of it lies near the route kept in the cache. What it says, as what the route has: walls, retaining walls, the
    # top edges of the terraces' banks (the dry-stone walls of the Cap de Creus), wire fences, hedges.
    TOPOGRAPHY = os.environ.get("ICGC_TOPOGRAPHY") or os.path.expanduser("~/icgc/topografia-territorial-v1r0-2024.gpkg")
    TOPOGRAPHY_KINDS = {"mur, tàpia": "wall", "mur de contenció": "retaining", "marge superior de bancal": "terrace",
                        "filat": "fence", "tanca de vegetació": "hedge"}
    TOPOGRAPHY_NEAR = 400.0

    def topography(self):
        """What the ICGC's topography says near the route: (kind, points); nothing outside Catalonia, nor without
        it (the walls come from OpenStreetMap alone then)."""
        if hasattr(self, "topo"): return self.topo
        self.topo = []
        if not (self.zone == 31 and self.region() == "ES-CT"): return self.topo
        path = f"{cache}/icgc-topography.json"
        if not os.path.exists(path):
            if not os.path.exists(self.TOPOGRAPHY):
                print(f"the ICGC's topography is not at {self.TOPOGRAPHY}: Catalonia's walls and terraces come from OpenStreetMap alone")
                return self.topo
            json.dump(self.read_topography(), open(path, "w"))
        self.topo = [(kind, [self.local(e, n) for e, n in line]) for kind, line in json.load(open(path))]
        if self.topo: self.topography_used = True
        return self.topo

    def read_topography(self):
        """The lines of TOPOGRAPHY_KINDS near the route, read from the GeoPackage (UTM 31 metres): its R-trees
        asked square by square along the route, each geometry (the GeoPackage's header, then WKB) read as lines."""
        import sqlite3
        db = sqlite3.connect(f"file:{self.TOPOGRAPHY}?mode=ro", uri=True)
        kinds = {}
        for table in ("construccions_tipus", "relleu_tipus", "cobertes_sol_tipus"):
            for code, name in db.execute(f'select tipus, "descripció_tipus" from {table}'):
                if name in self.TOPOGRAPHY_KINDS: kinds[code] = self.TOPOGRAPHY_KINDS[name]
        columns = dict(db.execute("select table_name, column_name from gpkg_geometry_columns"))
        side = 250.0
        squares = set()
        reach = int(self.TOPOGRAPHY_NEAR // side) + 1
        for x, z in pts[::10]:
            e, n = x + E0, N0 - z
            for i in range(-reach, reach + 1):
                for j in range(-reach, reach + 1): squares.add((int(e // side) + i, int(n // side) + j))
        def lines_of(blob):
            flags = blob[3]
            at = 8 + {0: 0, 1: 32, 2: 48, 3: 48, 4: 64}[(flags >> 1) & 7]
            out = []
            def read(at):
                order = "<" if blob[at] == 1 else ">"
                kind, = struct.unpack_from(order + "I", blob, at + 1)
                dims = 3 if kind & 0x80000000 or 1000 <= (kind & 0xffff) < 3000 else 2
                if kind & 0x40000000 or (kind & 0xffff) >= 3000: dims += 1
                base = (kind & 0xffff) % 1000
                at += 5
                if base == 2:
                    count, = struct.unpack_from(order + "I", blob, at); at += 4
                    values = struct.unpack_from(order + "d" * (count * dims), blob, at)
                    out.append([(round(values[k], 1), round(values[k + 1], 1)) for k in range(0, len(values), dims)])
                    return at + 8 * count * dims
                if base == 5:
                    count, = struct.unpack_from(order + "I", blob, at); at += 4
                    for _ in range(count): at = read(at)
                    return at
                raise ValueError(f"a geometry of WKB type {kind}")
            read(at)
            return out
        found = []
        for table in ("_25_construccions_l", "_65_relleu_l", "_70_cobertes_sol_l"):
            if table not in columns: continue
            key = [row[1] for row in db.execute(f"pragma table_info({table})") if row[5]][0]
            ids = set()
            for i, j in squares:
                ids.update(row[0] for row in db.execute(
                    f"select id from rtree_{table}_{columns[table]} where minx <= ? and maxx >= ? and miny <= ? and maxy >= ?",
                    ((i + 1) * side, i * side, (j + 1) * side, j * side)))
            ids = sorted(ids)
            for k in range(0, len(ids), 500):
                chunk = ids[k:k + 500]
                for code, blob in db.execute(f"select tipus, {columns[table]} from {table} where {key} in ({','.join('?' * len(chunk))})", chunk):
                    if code in kinds and blob: found += [(kinds[code], line) for line in lines_of(blob) if len(line) > 1]
        print(f"read the ICGC's topography: {sorted((kind, sum(1 for k, _ in found if k == kind)) for kind in set(k for k, _ in found))}")
        return found

    # The Mapa Forestal's species (its scientific names), and what it does not name stays as it is.
    SPECIES = {"Quercus suber": CORK_OAK, "Quercus ilex": HOLM_OAK, "Quercus rotundifolia": HOLM_OAK, "Pinus pinea": UMBRELLA_PINE,
               "Pinus halepensis": ALEPPO_PINE, "Pinus pinaster": MARITIME_PINE, "Pinus nigra": BLACK_PINE,
               "Pinus sylvestris": SCOTS_PINE, "Pinus uncinata": SCOTS_PINE, "Castanea sativa": CHESTNUT, "Fagus sylvatica": BEECH,
               "Abies alba": FIR, "Picea abies": FIR, "Pseudotsuga menziesii": DOUGLAS}

    def species_named(self, name):
        name = (name or "").strip()
        if name in self.SPECIES: return self.SPECIES[name]
        if name.startswith("Populus"): return POPLAR
        if name.startswith("Larix"): return LARCH
        if name.split(" ")[:1] == ["Quercus"] and name.split(" ")[1:2] in (["robur"], ["petraea"], ["pubescens"], ["humilis"],
                                                                              ["faginea"], ["pyrenaica"], ["canariensis"]): return OAK
        return 0

    def woods(self):
        """The woods whose species the Mapa Forestal names: (polygons, ((species, share), …)), each species its share
        in tenths of its trees, the rest unnamed (0)."""
        if not os.path.exists(f"{cache}/mfe.json"): return
        for f in json.load(open(f"{cache}/mfe.json")):
            p, g = f["properties"], f.get("geometry")
            mix = [(self.species_named(p.get(f"nom_sp{k}")), p.get(f"nm_o{k}") or 0) for k in (1, 2, 3)]
            mix = [(kind, share / 10.0) for kind, share in mix if share > 0]
            if not g or not any(kind for kind, _ in mix): continue
            rest = 1.0 - sum(share for _, share in mix)
            if rest > 0.05: mix.append((0, rest))
            polys = g["coordinates"] if g["type"] == "MultiPolygon" else [g["coordinates"]]
            self.mfe_used = True
            yield [[[self.local(*self.project(lat, lon)) for lon, lat, *_ in ring] for ring in poly] for poly in polys], tuple(mix)

    def catastro(self):
        """The Catastro's files of the municipalities, those in the route's UTM zone: (name, archive)."""
        for name in sorted(os.listdir(f"{cache}/catastro")):
            if not os.path.getsize(f"{cache}/catastro/{name}"): continue
            yield name, zipfile.ZipFile(f"{cache}/catastro/{name}")

    def in_zone(self, name, text):
        zone = re.search(r'srsName="[^"]*EPSG::258([0-9]{2})"', text)
        if zone and int(zone.group(1)) == self.zone: return True
        print(f"{name}: not in UTM zone {self.zone}, left out")
        return False

    def outlines(self, body):
        """The outer rings of a feature of the Catastro, in the route's metres."""
        for ring in re.findall(r"<gml:exterior>.*?<gml:posList[^>]*>([^<]+)</gml:posList>", body, re.S):
            numbers = [float(v) for v in ring.split()]
            outline = [self.local(e, n) for e, n in zip(numbers[::2], numbers[1::2])]
            if len(outline) >= 4: yield outline

    def buildings(self):
        """A building as the Catastro has it, or, when its parts do not all have as many floors (a house of two
        floors, its garage of one, a yard of none), each part with floors as a building of its own. Its style
        says its floors and the year it was built ([0, 0, floors, year, -1]: nothing of its materials)."""
        if hasattr(self, "built"): return self.built
        worship = [self.spot(n) for n in self.osm("node") if n["tags"].get("amenity") == "place_of_worship"]
        for way in self.osm("way"):
            points = self.line(way)
            if way["tags"].get("amenity") == "place_of_worship" and len(points) > 2: worship.append(middle_of(points + [points[0]]))
        self.built = []
        for name, archive in self.catastro():
            parts = {}
            for member in archive.namelist():
                if member.endswith(".buildingpart.gml"):
                    for part, body in re.findall(r'<bu-ext2d:BuildingPart gml:id="([^"]+?)_part[0-9]+">(.*?)</bu-ext2d:BuildingPart>', archive.read(member).decode("utf-8", "replace"), re.S):
                        count = re.search(r"numberOfFloorsAboveGround>([0-9]+)<", body)
                        if count: parts.setdefault(part, []).append((int(count.group(1)), list(self.outlines(body))))
            for member in archive.namelist():
                if not member.endswith(".building.gml"): continue
                text = archive.read(member).decode("utf-8", "replace")
                if not self.in_zone(f"buildings of {name}", text): continue
                for ident, body in re.findall(r'<bu-ext2d:Building gml:id="([^"]+)">(.*?)</bu-ext2d:Building>', text, re.S):
                    own = parts.get(ident, [])
                    floors = max((f for f, _ in own), default=None)
                    if floors == 0 or ">ruin<" in body: continue      # a yard, a pool; what has fallen down
                    use = re.search(r"currentUse>([^<]*)<", body)
                    kind = 1 if use and use.group(1)[:1] in "23" else 0
                    built = re.search(r"<bu-core2d:beginning>([0-9]{4})-", body)
                    year = int(built.group(1)) if built and 1000 <= int(built.group(1)) <= 2100 else 0
                    def style(f): return [0, 0, min(f or 0, 30), year, -1] if f or year else None
                    whole = []
                    for outline in self.outlines(body):
                        cx, cz = middle_of(outline)
                        if not self.on_the_grid(cx, cz): continue
                        if any(inside([outline], x, z) for x, z in worship): kind = 2
                        whole.append(outline)
                    if not whole: continue
                    if kind != 2 and len({f for f, _ in own}) > 1:
                        for f, rings in own:
                            if f == 0: continue
                            for outline in rings: self.built.append((outline, kind, 2.8 * f + 0.4, style(f)))
                    else:
                        for outline in whole: self.built.append((outline, kind, 2.8 * floors + 0.4 if floors else None, style(floors)))
        return self.built

    def pools(self):
        """The Catastro's open-air pools."""
        for name, archive in self.catastro():
            for member in archive.namelist():
                if not member.endswith(".otherconstruction.gml"): continue
                text = archive.read(member).decode("utf-8", "replace")
                if not self.in_zone(f"pools of {name}", text): continue
                for body in re.findall(r"<bu-ext2d:OtherConstruction .*?</bu-ext2d:OtherConstruction>", text, re.S):
                    if ">openAirPool<" in body: yield from self.outlines(body)

    # What the BD TOPO gives France and Spain gets from OpenStreetMap (`osm_extras`), or not at all.
    def pitches(self): return []

    def walls(self):
        """In Catalonia, the walls of the ICGC's topography: (points, whether it holds the ground up); the tops of
        the terraces' banks, dry-stone walls holding the ground up, within 200 m of the road."""
        for kind, points in self.topography():
            if kind in ("wall", "retaining"): yield points, kind == "retaining"
            elif kind == "terrace" and any(route_distance(x, z, 17)[0] < 200.0 for x, z in points[::4] + points[-1:]):
                yield points, True

    def fences(self):
        return [points for kind, points in self.topography() if kind == "fence"]

    def waterworks(self): return []                    # OpenStreetMap's, fetched apart (osm_waterworks)

    def ruins(self): return []

    def rivers(self):
        for way in self.osm("way"):
            tags = way["tags"]
            if tags.get("waterway") in ("river", "stream", "canal") and tags.get("name"):
                points = self.line(way)
                if len(points) > 1: yield tags["name"], points
    def heritage(self): return []

    def agglomerations(self): return []                   # Spain's towns' signs are not France's
    def parks(self): return []
    def passes(self): return []
    def markers(self): return []

    def streams(self):
        for way in self.osm("way"):
            tags = way["tags"]
            width = {"river": 6.0, "canal": 4.0, "stream": 2.2}.get(tags.get("waterway"))
            # What runs dry in summer is not drawn as water; nor what goes through a pipe.
            if not width or tags.get("intermittent") == "yes" or "tunnel" in tags: continue
            points = self.line(way)
            if len(points) > 1: yield points, width

    def landmarks(self, canopy):
        out = []
        for node in self.osm("node"):
            tags = node["tags"]
            what = ("pylon", 27.0) if tags.get("power") == "tower" else {
                "water_tower": ("water_tower", 30.0), "mast": ("antenna", 25.0), "tower": ("antenna", 20.0), "chimney": ("chimney", 20.0),
                "cross": ("cross", 3.0), "lighthouse": ("lighthouse", 15.0)}.get(tags.get("man_made"))
            if tags.get("historic") == "wayside_cross": what = ("cross", 3.0)
            if not what: continue
            try: height = min(max(float(tags["height"].replace(",", ".").split()[0]), 2.0), 80.0)
            except (KeyError, ValueError, IndexError): height = what[1]
            x, z = self.spot(node)
            if self.on_the_grid(x, z): out.append({"kind": what[0], "x": round(x, 1), "z": round(z, 1), "height": round(height, 1)})
        return out

    def lines(self):
        """Its power lines and their voltage, kV (0 unknown): OpenStreetMap's, in volts."""
        return [(line, kv_of(way["tags"].get("voltage", ""), 1000)) for line, way in
                ((self.line(way), way) for way in self.osm("way") if way["tags"].get("power") == "line") if len(line) > 1]

    def wires(self): return [line for line, kv in self.lines() if not 0 < kv < DISTRIBUTION_KV]

    def wire_kv(self): return [kv for _, kv in self.lines() if not 0 < kv < DISTRIBUTION_KV]

    def distribution(self):
        """The lines of the distribution network among its power lines: under DISTRIBUTION_KV, medium voltage."""
        return [("medium", line) for line, kv in self.lines() if 0 < kv < DISTRIBUTION_KV]

    def railways(self):
        for way in self.osm("way", more=True):
            tags = way["tags"]
            if "railway" not in tags: continue
            points = self.line(way)
            if len(points) < 2: continue
            try: tracks = max(1, min(int(tags.get("tracks", "1")), 4))
            except ValueError: tracks = 1
            above = 1 if tags.get("bridge", "no") != "no" else -1 if tags.get("tunnel", "no") != "no" else 0
            yield {"points": [(x, z, None) for x, z in points], "tracks": tracks,
                   "electric": tags.get("electrified", "no") not in ("no", ""), "narrow": tags.get("railway") == "narrow_gauge"
                   or tags.get("gauge", "1435") not in ("1435", "1668", "1435;1668", "1668;1435"), "above": above}

    def campsites(self): return []

    def car_parks(self): return []                     # OpenStreetMap's, fetched apart (osm_parkings)

    def cemeteries(self):
        for way in self.osm("way", more=True):
            if way["tags"].get("landuse") == "cemetery" or way["tags"].get("amenity") == "grave_yard":
                ring = self.line(way)
                if len(ring) > 3 and ring[0] == ring[-1]: yield ring

    def named(self):
        if not hasattr(self, "villages"):
            self.villages = [(self.spot(n), n["tags"]["name"], {"city": 1, "town": 2, "village": 4, "hamlet": 6}[n["tags"]["place"]])
                             for n in self.osm("node") if n["tags"].get("place") in ("city", "town", "village", "hamlet") and n["tags"].get("name")]
        return self.villages

    def place_at(self, x, z):
        """A place is entered where houses stand close together; its name is the nearest village's."""
        if not hasattr(self, "houses"):
            self.houses = Hash(60.0)
            for outline, *_ in self.buildings(): self.houses.add(*middle_of(outline), 1)
        if sum(1 for _ in self.houses.near(x, z)) < 8: return None
        best = None
        for (px, pz), name, importance in self.named():
            d = math.hypot(px - x, pz - z)
            reach = 700.0 if importance == 6 else 2500.0
            if d < reach and (best is None or d / reach < best[0]): best = (d / reach, name)
        return best[1] if best else None

    def places(self):
        return [{"name": name, "x": round(x, 1), "z": round(z, 1), "importance": importance}
                for (x, z), name, importance in self.named() if self.on_the_grid(x, z)]


def country_of(lat, lon):
    """France or Spain, from where the middle of the track is; None when that does not say."""
    if 27.0 < lat < 30.0 and lon < -13.0: sys.exit("the Canary Islands are not done yet")
    spain = 35.8 < lat < 43.9 and -9.5 < lon < 4.5
    france = 41.2 < lat < 51.2 and -5.3 < lon < 9.7
    if spain and france:
        # The Pyrenees, as a line from the Bidasoa to Cap Cerbère; within some forty kilometres of it, who knows.
        if lon < -1.8: return "es"
        if lon > 3.4: return "es" if lat < 41.0 else "fr"
        off = lat - (43.35 + (42.43 - 43.35) * (lon + 1.79) / (3.18 + 1.79))
        return "fr" if off > 0.35 else "es" if off < -0.35 else None
    return "es" if spain else "fr" if france else None

# ---------------------------------------------------------------- the track, and what is known around it
text = open(gpx_path, encoding="utf-8").read()
track_ll = [(float(a), float(b)) for a, b in re.findall(r'<trkpt[^>]*lat="([-0-9.]+)"[^>]*lon="([-0-9.]+)"', text)]
if len(track_ll) < 2:
    sys.exit("no track in this GPX file")
lats, lons = [p[0] for p in track_ll], [p[1] for p in track_ll]
known = json.load(open(f"{cache}/dem.json")) if os.path.exists(f"{cache}/dem.json") else None
country = country or (known or {}).get("country") or ("fr" if known else None) or country_of(sum(lats) / len(lats), sum(lons) / len(lons))
if country is None:
    sys.exit("France or Spain? This track is too close to the border, or in neither: say --country fr or --country es")
SRC = Spain(sum(lons) / len(lons)) if country == "es" else France()
track_projected = [SRC.project(lat, lon) for lat, lon in track_ll]
if known is None:
    es, ns = [p[0] for p in track_projected], [p[1] for p in track_projected]
    lat_pad = (PAD + 300) / 111_000
    lon_pad = lat_pad / math.cos(math.radians(sum(lats) / len(lats)))
    SRC.fetch([int(math.floor((min(es) - PAD) / 100) * 100), int(math.floor((min(ns) - PAD) / 100) * 100),
               int(math.ceil((max(es) + PAD) / 100) * 100), int(math.ceil((max(ns) + PAD) / 100) * 100)],
              [round(min(lons) - lon_pad, 4), round(min(lats) - lat_pad, 4), round(max(lons) + lon_pad, 4), round(max(lats) + lat_pad, 4)])

# ---------------------------------------------------------------- the area and its relief
dem = json.load(open(f"{cache}/dem.json"))
if known is not None: SRC.fetch_more(dem["bbox"], dem.get("around"))
XMIN, YMIN, XMAX, YMAX = dem["bbox"]; W, H = dem["w"], dem["h"]
E0, N0 = (XMIN + XMAX) / 2, (YMIN + YMAX) / 2
X0, Z0 = XMIN - E0, N0 - YMAX            # the north-west corner, in local metres (x east, z south)
def local(e, n): return e - E0, N0 - n
SRC.local, SRC.around = local, dem.get("around")
SRC.on_the_grid = lambda x, z: X0 <= x <= -X0 and Z0 <= z <= -Z0
MNT = array.array("f"); MNT.frombytes(open(f"{cache}/mnt.bil", "rb").read())
if min(MNT) <= -1000:
    # Where the terrain model has no height, beyond the coast: the sea, at its level; and its pixels along the
    # coast, which the service blends with that nothing, as low.
    MNT = array.array("f", (v if v > 0.0 else 0.0 for v in MNT))
SURFACE = os.path.exists(f"{cache}/mns.bil")          # the surface model: with trees and roofs
MNS = array.array("f")
if SURFACE: MNS.frombytes(open(f"{cache}/mns.bil", "rb").read())
else: MNS = MNT
assert len(MNT) == W * H == len(MNS)

def sample(raster, x, z):
    """Bilinear, at local (x, z); pixel centres are RES/2 inside the corner."""
    fx, fz = (x - X0) / RES - 0.5, (z - Z0) / RES - 0.5
    c, r = int(math.floor(fx)), int(math.floor(fz))
    tx, tz = fx - c, fz - r
    c0, c1 = min(max(c, 0), W - 1), min(max(c + 1, 0), W - 1)
    r0, r1 = min(max(r, 0), H - 1), min(max(r + 1, 0), H - 1)
    a, b = raster[r0 * W + c0], raster[r0 * W + c1]
    cc, d = raster[r1 * W + c0], raster[r1 * W + c1]
    return (a * (1 - tx) + b * tx) * (1 - tz) + (cc * (1 - tx) + d * tx) * tz

BASE = math.floor(min(MNT))
NX, NZ = int((XMAX - XMIN) / CELL), int((YMAX - YMIN) / CELL)        # cells; nodes are one more each way

# ---------------------------------------------------------------- the track, snapped to the roads
name = name_given or (re.findall(r"<trk>.*?<name>([^<]*)</name>", text, re.S) or re.findall(r"<name>([^<]*)</name>", text) or ["Route"])[0].strip()
track = [local(e, n) for e, n in track_projected]
closed = math.dist(track[0], track[-1]) < 30

# ---------------------------------------------------------------- bridges: their decks
def thick(span): return min(max(0.8 + span / 150.0, 0.8), 2.2)          # how thick a deck is, by its span (crates/game)
DECK_BEYOND = 1.4             # how far a deck goes beyond the edge of the road on it: a footway, a parapet (crates/world)

def quadratic(us, values):
    """The a + b u + c u² nearest to the values, by least squares."""
    m = [[0.0] * 4 for _ in range(3)]
    for u, v in zip(us, values):
        row = (1.0, u, u * u)
        for i in range(3):
            for j in range(3): m[i][j] += row[i] * row[j]
            m[i][3] += row[i] * v
    for i in range(3):
        pivot = max(range(i, 3), key=lambda r: abs(m[r][i]))
        m[i], m[pivot] = m[pivot], m[i]
        if abs(m[i][i]) < 1e-9: return None
        for r in range(3):
            if r != i:
                f = m[r][i] / m[i][i]
                m[r] = [a - f * b for a, b in zip(m[r], m[i])]
    return [m[i][3] / m[i][i] for i in range(3)]

def deck_of(points, ends, meet=False, own_ends=None):
    """The deck of a bridge along `points` (its middle, every few metres, from one bank to the other) whose ends
    stand on ground this high: its height at each point, whether it is a bridge at all (with something under it
    to pass over), how far its underside is above what it crosses there, and what said how high it is.

    Where the surface model sees it, a gentle curve through what it sees along its middle: the highest of three
    points across (a footbridge is narrower than a pixel is wide), and of those what lies near the curve (not the
    water or a barge seen beside a narrow deck, nor a lamp post, a car or an arch on it). Otherwise (in Spain,
    or where it sees nothing), from the ground at one end to the ground at the other and as much of a hump as
    clears what it crosses: 2 m and the deck's thickness, 5 m over a span of more than 60 m; a hump never
    makes it steeper than 6 % at its ends, and what clearing takes beyond that raises the whole deck, which the
    road then climbs to. With `meet`, its ends come down to the ground they stand on (another road's bridge,
    which the next piece of that road goes on from). It is a bridge when the ground under it goes well below
    the line between the ground at its own two ends (`own_ends`, the banks' by default)."""
    n = len(points)
    cum = [0.0]
    for a, b in zip(points, points[1:]): cum.append(cum[-1] + math.dist(a, b))
    span = cum[-1] or 1.0
    t = [c / span for c in cum]
    par = [4 * u * (1 - u) for u in t]
    lin = [ends[0] + (ends[1] - ends[0]) * u for u in t]
    under = [sample(MNT, x, z) for x, z in points]
    inside = [i for i, u in enumerate(t) if 0.05 < u < 0.95] or list(range(n))
    middle = [i for i, u in enumerate(t) if 0.2 <= u <= 0.8] or inside
    own = own_ends or ends
    dip = max(own[0] + (own[1] - own[0]) * t[i] - under[i] for i in inside)
    heights, source, real = None, "clearance", dip > 2.0
    if SURFACE and n >= 4:
        seen = []
        for i in range(n):
            a, b = points[max(i - 1, 0)], points[min(i + 1, n - 1)]
            l = math.dist(a, b) or 1.0
            ax, az = -(b[1] - a[1]) / l, (b[0] - a[0]) / l
            seen.append(max(sample(MNS, points[i][0] + ax * o, points[i][1] + az * o) for o in (-1.5, 0.0, 1.5)))
        # A first curve through the median of every five (a lamp post or a car is gone), then again and again
        # through what lies close to the last one, more strictly below it than above: what is seen through a gap
        # in a deck is the water or a barge, and what is seen of a deck narrower than a pixel is lower than it.
        smoothed = [sorted(seen[max(i - 2, 0):i + 3])[len(seen[max(i - 2, 0):i + 3]) // 2] for i in range(n)]
        kept = [i for i in inside if seen[i] - under[i] >= 1.5]
        enough = lambda kept: len(kept) >= max(4, 0.3 * len(inside)) and min(t[i] for i in kept) <= 0.3 and max(t[i] for i in kept) >= 0.7
        fit, values = None, smoothed
        for round_ in range(6):
            if not enough(kept): break
            tried = quadratic([t[i] for i in kept], [values[i] for i in kept])
            if tried is None: break
            fit, values = tried, seen
            curve = [fit[0] + fit[1] * u + fit[2] * u * u for u in t]
            again = [i for i in inside if seen[i] - under[i] >= 1.5 and -0.3 <= seen[i] - curve[i] <= 0.8]
            if again == kept: break
            kept = again
        if fit is not None:
            ends_grade = max(abs(fit[1]), abs(fit[1] + 2 * fit[2])) / span
            above = sorted(curve[i] - under[i] for i in inside)
            if ends_grade < 0.08:
                heights, source, real = curve, "surface", real or above[len(above) // 2] > 3.0
    if heights is None:
        level = min(under[i] for i in inside) + (5.0 if span > 60 else 2.0) + thick(span)
        cap = 0.015 * span
        hump = min(max([0.0] + [(level - lin[i]) / par[i] for i in middle if par[i] > 0.3]), cap)
        lift = max([0.0] + [level - lin[i] - hump * par[i] for i in middle])
        heights = [l + lift + hump * p for l, p in zip(lin, par)]
    if meet:
        # Down to the ground at each end, over as much of it as keeps that under 8 %, a third of it at most.
        for end, ground in ((0, ends[0]), (n - 1, ends[1])):
            gap = ground - heights[end]
            reach = min(max(abs(gap) * 1.5 / 0.08, 8.0), span / 3)
            for i in range(n):
                d = cum[i] if end == 0 else span - cum[i]
                if d < reach:
                    w = 1 - d / reach
                    heights[i] += gap * w * w * (3 - 2 * w)
    low = min(inside, key=lambda i: under[i])
    return heights, real, heights[low] - thick(span) - under[low], source

def bridge_chains(known=None):
    """The bridges of the data (roads, or railways), whole: their pieces (a bank to the middle of the river, the
    middle to the other bank) joined end to end. Lists of (piece, reversed); a piece that meets more than one
    other at an end goes alone."""
    roads_known = known if known is not None else globals()["roads_known"]
    pieces = [n for n, road in enumerate(roads_known) if road["above"] > 0 and road.get("kind", 0) is not None and len(road["points"]) > 1]
    key = lambda p: (round(p[0] * 2), round(p[1] * 2))
    at = {}
    for n in pieces:
        for end in (roads_known[n]["points"][0], roads_known[n]["points"][-1]): at.setdefault(key(end), []).append(n)
    done, chains = set(), []
    for n in pieces:
        if n in done: continue
        # Back to one end of the chain, then forward to the other.
        chain, reverse = [(n, False)], set([n])
        for forward in (True, False):
            m, flip = n, not forward
            while True:
                points = roads_known[m]["points"]
                end = key(points[0] if flip else points[-1])
                others = [o for o in at.get(end, ()) if o != m]
                if len(others) != 1 or len(at[end]) != 2 or others[0] in reverse: break
                o = others[0]
                o_flip = key(roads_known[o]["points"][-1]) == end
                reverse.add(o)
                if forward: chain.append((o, o_flip))
                else: chain.insert(0, (o, not o_flip))
                m, flip = o, o_flip                  # the end of it that is not the joint: its first point when reversed going on
        done |= reverse
        chains.append(chain)
    return chains

def give_decks(known):
    """Gives the pieces of the data's bridges their decks, whole bridge by whole bridge: every eight metres, at the
    deck's height; on the ground (no heights) where it is no bridge. How many pieces have one."""
    decks = 0
    for chain in bridge_chains(known):
        decks += give_deck(known, chain)
    return decks

def give_deck(roads_known, chain):
    # The whole of it, every four metres, and where each piece of it starts along it.
    line, starts, decks = [], [], 0
    for n, flip in chain:
        points = [p[:2] for p in roads_known[n]["points"]]
        if flip: points.reverse()
        starts.append(len(line) and sum(math.dist(a, b) for a, b in zip(line, line[1:])))
        line += points if not line else points[1:]
    dense = densify(line, 4.0)
    cum = [0.0]
    for a, b in zip(dense, dense[1:]): cum.append(cum[-1] + math.dist(a, b))
    heights, real, _, _ = deck_of(dense, (sample(MNT, *dense[0]), sample(MNT, *dense[-1])), meet=True)
    def height_at(s):
        k = min(max(next((i for i, c in enumerate(cum) if c >= s), len(cum) - 1), 1), len(cum) - 1)
        u = (s - cum[k - 1]) / max(cum[k] - cum[k - 1], 1e-9)
        return heights[k - 1] + (heights[k] - heights[k - 1]) * min(max(u, 0.0), 1.0)
    for (n, flip), start in zip(chain, starts):
        road = roads_known[n]
        points = [p[:2] for p in road["points"]]
        if flip: points.reverse()
        # Every eight metres, so that the deck keeps its hump; on the ground (no heights) when it is no bridge.
        points = densify(points, 8.0)
        at = [start]
        for a, b in zip(points, points[1:]): at.append(at[-1] + math.dist(a, b))
        placed = [(x, z, height_at(s) if real else None) for (x, z), s in zip(points, at)]
        if flip: placed.reverse()
        road["points"] = placed
        decks += real
    return decks

roads_known = list(SRC.roads())
side_decks = give_decks(roads_known)
# The railways: what goes through a tunnel is not seen; their bridges get decks as the roads' do.
railways_known = [rail for rail in SRC.railways() if rail["above"] >= 0 and len(rail["points"]) > 1]
rail_decks = give_decks(railways_known)
road_pts = Hash(25.0)
for n, road in enumerate(roads_known):
    if not road["snap"]: continue
    for a, b in zip(road["points"], road["points"][1:]):
        d = math.dist(a[:2], b[:2])
        if d < 0.01: continue
        k = max(1, int(math.ceil(d / 3.0)))
        ux, uz = (b[0] - a[0]) / d, (b[1] - a[1]) / d
        for i in range(k + 1):
            t = i / k
            # A route on a road in a tunnel is taken at the ground's height (a road that dips under a crossing
            # while its side lanes stay up is the usual case): only a bridge has heights of its own.
            road_pts.add(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, ux, uz, max(road["above"], 0), n))

def out_and_back(points):
    """Where a line goes out and back on itself (a few tens of metres the wrong way and back, as a GPS that lost
    its way, a rider who turned about, or a track snapped to a road beside its own), the road does not: the
    stretches (i, j) whose points between are left out, the line going straight on from i to j. Not a hairpin,
    whose two legs go opposite ways."""
    def heading(a, b):
        d = math.dist(a, b) or 1.0
        return (b[0] - a[0]) / d, (b[1] - a[1]) / d
    cuts, i = [], 1
    while i < len(points) - 2:
        run, j = 0.0, i + 1
        while j < len(points) - 1 and run < 150.0:
            run += math.dist(points[j - 1], points[j])
            back = math.dist(points[i], points[j])
            if back < 8.0 and run > 2 * back + 15.0:
                before, after = heading(points[i - 1], points[i]), heading(points[j], points[j + 1])
                if before[0] * after[0] + before[1] * after[1] > 0.7:
                    cuts.append((i, j))
                    i = j - 1
                    break
            j += 1
        i += 1
    return cuts

def without(values, cuts):
    """The values of a line but for those its cuts leave out."""
    gone = {k for i, j in cuts for k in range(i + 1, j)}
    return [v for k, v in enumerate(values) if k not in gone]

dense = densify(track, 5.0)
cuts = out_and_back(dense)
dense = without(dense, cuts)
snapped, on_bridge, on_way, on_road = [], [], [], []
for i, (x, z) in enumerate(dense):
    j0, j1 = max(i - 1, 0), min(i + 1, len(dense) - 1)
    dx, dz = dense[j1][0] - dense[j0][0], dense[j1][1] - dense[j0][1]
    dl = math.hypot(dx, dz) or 1.0
    dx, dz = dx / dl, dz / dl
    best = None
    for (rx, rz, ux, uz, above, n) in road_pts.near(x, z):
        d = math.hypot(rx - x, rz - z)
        if d < 22.0 and abs(ux * dx + uz * dz) > 0.6 and (best is None or d < best[0]):
            best = (d, rx, rz, above, n)
    if best:
        snapped.append((best[1], best[2])); on_bridge.append(best[3]); on_way.append(roads_known[best[4]]["surface"]); on_road.append(best[4])
    else:
        snapped.append((x, z)); on_bridge.append(0); on_way.append(None); on_road.append(None)
moved = sorted(math.dist(a, b) for a, b in zip(dense, snapped))
print(f"track: {len(track)} points, {'closed' if closed else 'open'}; snapped {sum(1 for d in moved if d > 0)} of {len(dense)} samples to the roads, median move {moved[len(moved)//2]:.1f} m, largest {moved[-1]:.1f} m")

# Snapped to a road beside its own for a moment, the track may go out and back too.
snapped_cuts = out_and_back(snapped)
snapped, on_bridge, on_way, on_road = (without(v, snapped_cuts) for v in (snapped, on_bridge, on_way, on_road))
if cuts or snapped_cuts: print(f"track: {len(cuts) + len(snapped_cuts)} out-and-back spurs left out")
if closed: snapped = snapped[:-1]; on_bridge = on_bridge[:-1]; on_way = on_way[:-1]; on_road = on_road[:-1]
line = smooth(snapped, 3, closed)

# ---------------------------------------------------------------- roundabouts
def roundabouts():
    """The roundabouts in the data (the BD TOPO's `Rond-point`, OpenStreetMap's `junction=roundabout`): the middle of
    each ring, the radius of its middle line and its width (crates/world, Roundabout). The pieces of a ring share
    their ends; what does not go round a middle is no ring."""
    rings = []
    for road in roads_known:
        if not road.get("ring") or road["above"] != 0 or len(road["points"]) < 2: continue
        ring = {"ends": [road["points"][0][:2], road["points"][-1][:2]], "pieces": [road]}
        for other in [r for r in rings if any(math.dist(e, f) < 1.0 for e in ring["ends"] for f in r["ends"])]:
            rings.remove(other); ring["ends"] += other["ends"]; ring["pieces"] += other["pieces"]
        rings.append(ring)
    found = []
    for ring in rings:
        points = [p for road in ring["pieces"] for p in densify([q[:2] for q in road["points"]], 1.0)]
        cx, cz = sum(x for x, _ in points) / len(points), sum(z for _, z in points) / len(points)
        radius = sum(math.dist(p, (cx, cz)) for p in points) / len(points)
        round_it = {int((math.atan2(z - cz, x - cx) + math.pi) / (2 * math.pi) * 12) % 12 for x, z in points}
        if len(round_it) < 11 or not 3.0 <= radius <= 60.0: continue
        if max(abs(math.dist(p, (cx, cz)) - radius) for p in points) > max(3.0, radius * 0.4): continue
        widths = sorted(float(road["width"]) for road in ring["pieces"] if road["width"])
        found.append((cx, cz, radius, widths[len(widths) // 2] if widths else 6.0))
    return found
rings = roundabouts()

def round_the_rings(points):
    """The line smoothed cuts across the middle of a roundabout it goes round: on the ring, it goes round on the
    ring's middle line, and comes onto it (and leaves it) gently, over some ten metres."""
    out = []
    # Only those it goes round, not one it passes by.
    gone_round = [(cx, cz, r, w) for cx, cz, r, w in rings
                  if min(math.hypot(x - cx, z - cz) for x, z in points) < r + w / 4]
    for x, z in points:
        for cx, cz, r, w in gone_round:
            d = math.hypot(x - cx, z - cz)
            reach = w / 2 + 10.0
            if d < 0.3 * r or d >= r + reach: continue
            to = r if d <= r else r + (d - r) ** 2 / reach
            x, z = cx + (x - cx) / d * to, cz + (z - cz) / d * to
        out.append((x, z))
    return out
line = round_the_rings(line)
# Resample along the smoothed line, every STEP metres.
ring = line + [line[0]] if closed else line
cum = [0.0]
for a, b in zip(ring, ring[1:]): cum.append(cum[-1] + math.dist(a, b))
LENGTH = cum[-1]
count = int(round(LENGTH / STEP))
step = LENGTH / count
pts, decked, surface, along_road, seg = [], [], [], [], 0
for i in range(count if closed else count + 1):
    s = i * step
    while seg < len(cum) - 2 and cum[seg + 1] < s: seg += 1
    t = (s - cum[seg]) / max(cum[seg + 1] - cum[seg], 1e-9)
    a, b = ring[seg], ring[seg + 1]
    pts.append((a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t))
    k = min(seg, len(on_bridge) - 1)
    decked.append(on_bridge[k] > 0)
    surface.append(on_way[k]); along_road.append(on_road[k])
# What the road is made of, point by point: off any known way, what it was before; and a stretch shorter than
# some thirty metres (a road crossed, a few metres along a path beside the track) is not a change of surface.
for i in range(len(surface)):
    if surface[i] is None: surface[i] = next((s for s in surface[i - 1::-1] + surface[:i:-1] if s is not None), PAVED)
i = 0
while i < len(surface):
    j = i
    while j < len(surface) and surface[j] == surface[i]: j += 1
    if j - i < 8 and i > 0: surface[i:j] = [surface[i - 1]] * (j - i)
    i = j
off_asphalt = sum(1 for s in surface if s != PAVED)
route_hash = Hash(25.0)
for i, (x, z) in enumerate(pts): route_hash.add(x, z, i)
def to_segment(x, z, a, b):
    """The distance from (x, z) to the segment from a to b, and the point of the segment it is measured to."""
    dx, dz = b[0] - a[0], b[1] - a[1]
    t = max(0.0, min(1.0, ((x - a[0]) * dx + (z - a[1]) * dz) / (dx * dx + dz * dz or 1e-9)))
    px, pz = a[0] + dx * t, a[1] + dz * t
    return math.hypot(x - px, z - pz), px, pz

def beside(i):
    """The route's segments on each side of its point i."""
    for a, b in ((i - 1, i), (i, i + 1)):
        if closed: yield a % len(pts), b % len(pts)
        elif a >= 0 and b < len(pts): yield a, b

# The route's points in a tunnel (found below, with the bridges): the road there is under the hill.
tube = [False] * len(pts)

def off_the_line(x, z, reach=1, ground=True):
    """How far (x, z) is from the route's line, the nearest of the route's points, the way from the line to
    (x, z), and the side of the road it is on (1 or -1). On the ground (`ground`), where everything else is, the
    road in a tunnel is not there: what lies over it, or beyond the mouth of the tunnel, is far from the road."""
    near = (1e9, -1)
    for i in route_hash.near(x, z, reach):
        if ground and tube[i]: continue
        d = math.hypot(pts[i][0] - x, pts[i][1] - z)
        if d < near[0]: near = (d, i)
    if near[1] < 0: return 1e9, -1, 0.0, 0.0, 1
    sides = [(a, b) for a, b in beside(near[1]) if not ground or not (tube[a] or tube[b])]
    if ground and len(sides) < len(list(beside(near[1]))):
        # At a tunnel's mouth (its first point, q): beyond it, over the tunnel, is far.
        m = near[1]
        q = next(b if a == m else a for a, b in beside(m) if tube[a] or tube[b])
        if (x - pts[q][0]) * (pts[q][0] - pts[m][0]) + (z - pts[q][1]) * (pts[q][1] - pts[m][1]) > 0: return 1e9, -1, 0.0, 0.0, 1
        if not sides:
            d = near[0]
            if d < 1e-6: return 0.0, m, 1.0, 0.0, -1
            return d, m, (x - pts[m][0]) / d, (z - pts[m][1]) / d, 1
    d, px, pz, a, b = min(to_segment(x, z, pts[a], pts[b]) + (a, b) for a, b in sides)
    dx, dz = pts[b][0] - pts[a][0], pts[b][1] - pts[a][1]
    if d > 1e-6: return d, near[1], (x - px) / d, (z - pz) / d, (1 if dx * (z - pz) - dz * (x - px) >= 0 else -1)
    l = math.hypot(dx, dz) or 1.0                                     # on the line itself: say, to one side
    return 0.0, near[1], dz / l, -dx / l, -1

def route_distance(x, z, reach=1, ground=True):
    return off_the_line(x, z, reach, ground)[:2]

# The route's bridges: where it was snapped onto one of the data's, whole. A few points off it (the track
# wandering onto the bridge beside it) do not cut it in two, and it reaches the ends of the data's bridge,
# which the track may have come onto late. Over a stream in a pipe, at the ground's height, it is a road.
count_pts = len(pts)
def wrap(i): return i % count_pts if closed else min(max(i, 0), count_pts - 1)
def stretches(flags):
    """Where flags are true: (first, number of points); around the start of a loop, first + number goes past
    its end."""
    if all(flags): return [(0, len(flags))]
    start = next(i for i in range(len(flags)) if not flags[i]) if closed else 0
    out, i = [], 0
    while i < len(flags):
        if not flags[(start + i) % len(flags)]: i += 1; continue
        j = i
        while j + 1 < len(flags) and flags[(start + j + 1) % len(flags)]: j += 1
        out.append(((start + i) % len(flags), j - i + 1))
        i = j + 1
    return out
for first, number in stretches([not d for d in decked]):
    ends_open = not closed and (first == 0 or first + number == count_pts)
    if number <= 6 and not ends_open and len(stretches(decked)) > 1:
        for j in range(number): decked[(first + j) % count_pts] = True
chains_of = {}
for chain in bridge_chains():
    for n, _ in chain: chains_of[n] = chain
bridges, bridge_at, spans_said = [], [None] * count_pts, []
for first, number in (stretches(decked) if any(decked) else []):
    # As far as the data's bridge goes along the route.
    lo, hi = 0, number - 1
    for n in {along_road[(first + j) % count_pts] for j in range(number)} - {None}:
        for piece, _ in chains_of.get(n, [(n, False)]):
            if roads_known[piece]["above"] <= 0: continue
            for x, z in densify([p[:2] for p in roads_known[piece]["points"]], 4.0):
                d, k = route_distance(x, z)
                if k < 0 or d > 8.0: continue
                off = (k - first) % count_pts if closed else k - first
                if closed and off > count_pts / 2: off -= count_pts
                if -15 <= off <= number + 15: lo, hi = min(lo, off), max(hi, off)
    if not closed: lo, hi = max(lo, -first), min(hi, count_pts - 1 - first)
    at = [wrap(first + j) for j in range(lo, hi + 1)]
    if len(at) < 2: continue
    # It stands on the banks: the highest ground at each end and up to twelve metres beyond (the data's bridge
    # may stop on the slope of a gully that its deck crosses at the top of).
    ends = (max(sample(MNT, *pts[wrap(first + lo - j)]) for j in range(4)),
            max(sample(MNT, *pts[wrap(first + hi + j)]) for j in range(4)))
    # A road that starts or ends on a bridge has no bank at that end: there, the deck is as high as at the other.
    if not closed and at[0] == 0: ends = (ends[1], ends[1])
    if not closed and at[-1] == count_pts - 1: ends = (ends[0], ends[0])
    heights, real, clears, source = deck_of([pts[i] for i in at], ends, own_ends=(sample(MNT, *pts[at[0]]), sample(MNT, *pts[at[-1]])))
    span = (len(at) - 1) * step
    if not real:
        print(f"bridge at km {at[0] * step / 1000:.2f}, {span:.0f} m: on the ground, a road")
        continue
    bridges.append((at[0], at[-1]))
    for i, h in zip(at, heights): bridge_at[i] = h
    spans_said.append((at, span, clears, source, ends))
ground_tiles = {}
def lidar_ground_at(x, z):
    """The LiDAR's ground at local (x, z), metres; None where it has not flown."""
    side = SRC.LIDAR_M
    e, n = x + E0, N0 - z
    key = (int(e // side) * side, int(n // side) * side)
    if key not in ground_tiles: ground_tiles[key] = SRC.lidar_ground(*key)
    tile = ground_tiles[key]
    if tile is None: return None
    v = tile[(side - 1 - int(n - key[1])) * side + int(e - key[0])]
    return v if v > -1000 else None
def median_seen(values):
    """The median of what was seen, if most of it was."""
    seen = sorted(v for v in values if v is not None)
    return seen[len(seen) // 2] if 2 * len(seen) > len(values) else None
# The route's tunnels: where it was snapped onto a road the data put in a tunnel, as far as that tunnel goes along
# the route. Where the ground stands TUNNEL_COVER or more over the line from the ground at one end to the ground at
# the other, the road goes through on that line, under the hill left as it is (crates/world, Tunnel), and what
# stands on the ground knows it is not there (`off_the_line`). A road that dips under a crossing, the ground hardly
# over it, is taken at the ground's height as ever.
TUNNEL_COVER, TUNNEL_SHORTEST = 8.0, 30.0
spans_in = []                                        # (first, last) of each, unwrapped round a loop's start
for n in sorted({r for r in along_road if r is not None and roads_known[r]["above"] < 0}):
    # As far as the data's tunnel goes along the route, from a point that was snapped onto it.
    r0 = along_road.index(n)
    lo, hi = 0, 0
    along = densify([p[:2] for p in roads_known[n]["points"]], 4.0)
    for x, z in along:
        d, k = route_distance(x, z)
        if k < 0 or d > 8.0: continue
        off = k - r0
        if closed: off = (off + count_pts // 2) % count_pts - count_pts // 2
        if abs(off) > len(along) + 15: continue      # the route by it again, elsewhere
        lo, hi = min(lo, off), max(hi, off)
    spans_in.append((r0 + lo, r0 + hi))

# What the data do not say. Along a road of the BD TOPO, its own heights (measured along it, the bias of a metre or
# two they may have against the relief taken out, the median of the difference over 200 m each way) are smooth where
# the relief, which knows nothing of a tunnel and leaves a bridge out, is not: through a spur it goes up by many
# metres and down again, over a gully down and up. Where it stands UNSAID_HUMP or more over the road's own line, and
# the LiDAR's ground says so too where it has flown, the road goes through a tunnel there; where it lies UNSAID_DIP
# or more under it, the LiDAR's too, and the surface model sees something at its level (the deck, or the trees over
# the gully), the road is on a bridge, at its own heights. From where the relief leaves the road's line to where it
# meets it again, UNSAID_LONGEST at most; and only where the road's own line is a road's, no steeper than
# UNSAID_STEEPEST: heights of the data that leap up and down on flat ground are wrong, not a bridge.
UNSAID_HUMP, UNSAID_DIP, UNSAID_LONGEST, UNSAID_MEETS, UNSAID_STEEPEST = TUNNEL_COVER, 5.0, 300.0, 1.5, 0.08
def own_height(n, x, z):
    """The height the data give road n at its point nearest (x, z); None where they give none."""
    best = None
    points = roads_known[n]["points"]
    for a, b in zip(points, points[1:]):
        if a[2] is None or b[2] is None: continue
        d, px, pz = to_segment(x, z, a[:2], b[:2])
        if best is None or d < best[0]:
            t = math.dist(a[:2], (px, pz)) / (math.dist(a[:2], b[:2]) or 1.0)
            best = (d, a[2] + (b[2] - a[2]) * t)
    return best[1] if best is not None and best[0] < 8.0 else None
measured = {n for n in set(along_road) - {None}
            if roads_known[n]["above"] == 0 and any(p[2] is not None for p in roads_known[n]["points"])}
unsaid_humps, unsaid_dips, expected = [], [], [None] * count_pts
if measured:
    relief = [sample(MNT, x, z) for x, z in pts]
    own = [own_height(along_road[i], *pts[i]) if along_road[i] in measured and bridge_at[i] is None else None
           for i in range(count_pts)]
    apart = [relief[i] - own[i] if own[i] is not None else None for i in range(count_pts)]
    for i in range(count_pts):
        if own[i] is None: continue
        around = sorted(v for v in (apart[wrap(i + j)] for j in range(-50, 51)) if v is not None)
        if len(around) >= 20: expected[i] = own[i] + around[len(around) // 2]
    off = [relief[i] - expected[i] if expected[i] is not None else 0.0 for i in range(count_pts)]
    seen = lambda i: lidar_ground_at(*pts[i]) if hasattr(SRC, "lidar_ground") else None
    for sign, least, found in ((1, UNSAID_HUMP, unsaid_humps), (-1, UNSAID_DIP, unsaid_dips)):
        for first, number in stretches([sign * v >= least for v in off]):
            core = [wrap(first + j) for j in range(number)]
            lo, hi = first, first + number - 1
            while (closed or lo > 0) and expected[wrap(lo - 1)] is not None and sign * off[wrap(lo - 1)] > UNSAID_MEETS and hi - lo < count_pts: lo -= 1
            while (closed or hi < count_pts - 1) and expected[wrap(hi + 1)] is not None and sign * off[wrap(hi + 1)] > UNSAID_MEETS and hi - lo < count_pts: hi += 1
            if (hi - lo) * step > UNSAID_LONGEST or any(expected[wrap(i)] is None for i in range(lo, hi + 1)): continue
            line = [expected[wrap(i)] for i in range(lo - 3, hi + 4) if expected[wrap(i)] is not None]
            if any(abs(b - a) > UNSAID_STEEPEST * 3 * step for a, b in zip(line, line[3:])): continue
            lidar = median_seen([seen(i) for i in core])
            if lidar is not None and sign * (lidar - max(expected[i] for i in core) * (sign > 0) - min(expected[i] for i in core) * (sign < 0)) < least / 2: continue
            if sign < 0 and SURFACE:
                def across(i):
                    (a, b) = next(beside(i))
                    l = math.dist(pts[a], pts[b]) or 1.0
                    ux, uz = -(pts[b][1] - pts[a][1]) / l, (pts[b][0] - pts[a][0]) / l
                    return max(sample(MNS, pts[i][0] + ux * o, pts[i][1] + uz * o) for o in (-1.5, 0.0, 1.5))
                surface_seen = sorted(across(i) for i in core)
                if surface_seen[len(surface_seen) // 2] < min(expected[i] for i in core) - 2.0: continue
            found.append((lo, hi))
    for lo, hi in unsaid_humps:
        print(f"a tunnel the data do not say at km {wrap(lo) * step / 1000:.2f}, {(hi - lo) * step:.0f} m: the road's own heights under "
              f"{max(off[wrap(i)] for i in range(lo, hi + 1)):.1f} m of the relief")
    spans_in += unsaid_humps
unsaid_tube = {wrap(i) for lo, hi in unsaid_humps for i in range(lo, hi + 1)}   # where the data's road goes through
merged = []
for first, last in sorted(spans_in):                 # pieces of one tunnel, a few metres apart at most, are one
    if merged and first <= merged[-1][1] + 6: merged[-1] = (merged[-1][0], max(merged[-1][1], last))
    else: merged.append((first, last))
tunnels = []                                         # (its points, the ground at its ends, the most ground over it)
for first, last in merged:
    if not closed: first, last = max(first, 0), min(last, count_pts - 1)
    at = [wrap(i) for i in range(first, last + 1)]
    span = (len(at) - 1) * step
    if len(at) < 2 or any(bridge_at[i] is not None for i in at): continue
    # Its ends: the floor of the cutting before each mouth, the lowest of the ground a few metres out.
    ends = (min(sample(MNT, *pts[wrap(at[0] - j)]) for j in range(1, 4)),
            min(sample(MNT, *pts[wrap(at[-1] + j)]) for j in range(1, 4)))
    over = max(sample(MNT, *pts[i]) - (ends[0] + (ends[1] - ends[0]) * j / (len(at) - 1)) for j, i in enumerate(at))
    if over < TUNNEL_COVER or span < TUNNEL_SHORTEST:
        print(f"a road in a tunnel at km {at[0] * step / 1000:.2f}, {span:.0f} m: {over:.1f} m of ground over it at most, taken at the ground's height")
        continue
    tunnels.append((at, ends, over))
    for i in at: tube[i] = True
for lo, hi in unsaid_dips:
    # A bridge the data do not say, at the road's own heights, as the data's are held up (`bridge.rs` of crates/game).
    at = [wrap(i) for i in range(lo, hi + 1)]
    if any(tube[i] or bridge_at[i] is not None for i in at): continue
    deck = [expected[i] for i in at]
    clears = max(deck[j] - sample(MNT, *pts[i]) for j, i in enumerate(at))
    span = (len(at) - 1) * step
    print(f"a bridge the data do not say at km {at[0] * step / 1000:.2f}, {span:.0f} m: the road's own heights {clears:.1f} m over the relief")
    bridges.append((at[0], at[-1]))
    for i, h in zip(at, deck): bridge_at[i] = h; decked[i] = True
    spans_said.append((at, span, clears, "road's own heights", (deck[0], deck[-1])))
# Heights: the terrain's, smoothed, as a road is, twice over some forty metres each way: a road has no kinks. Over
# a bridge, from the bank at one end to the bank at the other, as if the road went on along the banks; through a
# tunnel, from the ground at one end to the ground at the other.
raw_y = [sample(MNT, x, z) for x, z in pts]
for at, _, _, _, ends in spans_said:
    for j, i in enumerate(at): raw_y[i] = ends[0] + (ends[1] - ends[0]) * j / (len(at) - 1)
for at, ends, _ in tunnels:
    for j, i in enumerate(at): raw_y[i] = ends[0] + (ends[1] - ends[0]) * j / (len(at) - 1)
ys = [v[0] for v in smooth(smooth([(y,) for y in raw_y], 9, closed), 9, closed)]
# A deck is as it was worked out, and the road as it was smoothed is moved up or down near each of its ends to
# meet it: by all the difference at the end, by less and less further away, straight but for its first and last
# fifths, which ease in and out; over the fewest metres (36 to 204) that keep it under 6 %, or the gentlest.
EASE = 0.2
def ramp(x):
    c = 1 / (1 - EASE)
    if x < EASE: return c * x * x / (2 * EASE)
    if x > 1 - EASE: return 1 - c * (1 - x) ** 2 / (2 * EASE)
    return c * (x - EASE / 2)
for at, _, _, _, _ in spans_said:
    for end, outward in ((at[0], -1), (at[-1], 1)):
        gap = bridge_at[end] - ys[end]
        def moved(reach):
            """The road beyond this end, moved over `reach` metres; and how steep it is at most there."""
            out = []
            for i in range(1, math.ceil(reach / step) + 2):
                q = end + outward * i
                if not closed and not 0 <= q < count_pts: break
                if bridge_at[q % count_pts] is not None: break
                y = ys[q % count_pts] + (gap * (1 - ramp(i * step / reach)) if i * step < reach else 0.0)
                out.append((q % count_pts, y))
            grades = [abs(b - a) / step for a, b in zip([bridge_at[end]] + [y for _, y in out], [y for _, y in out])]
            return out, max(grades, default=0.0)
        tries = [moved(float(reach)) for reach in range(36, 205, 12)]
        best = next((t for t in tries if t[1] <= 0.06), min(tries, key=lambda t: t[1]))
        for q, y in best[0]: ys[q] = y
for at, _, _, _, _ in spans_said:
    for i in at: ys[i] = bridge_at[i]
for at, span, clears, source, _ in spans_said:
    near = [wrap(at[0] + j) for j in range(-30, len(at) + 30)]
    steepest = max(abs(ys[wrap(i + 1)] - ys[wrap(i - 1)]) / (2 * step) for i in near)
    print(f"bridge at km {at[0] * step / 1000:.2f}, {span:.0f} m: {clears:.1f} m above what it crosses, heights from the {source}; "
          f"{steepest * 100:.1f} % at most within 120 m")
for at, _, over in tunnels:
    near = [wrap(at[0] + j) for j in range(-30, len(at) + 30)]
    steepest = max(abs(ys[wrap(i + 1)] - ys[wrap(i - 1)]) / (2 * step) for i in near)
    print(f"tunnel at km {at[0] * step / 1000:.2f}, {(len(at) - 1) * step:.0f} m: under {over:.1f} m of ground at most; "
          f"{steepest * 100:.1f} % at most within 120 m")
# Under a motorway: one never meets another road on the level. Where the route crosses one (its carriageways, not
# the slip roads, which meet roundabouts on the level) that the data neither put in a tunnel nor on a bridge the
# ground dips under (`give_decks` found none), the route goes under it in a cutting, as deep as a lorry and a deck
# take, and the motorway keeps its own level on a deck over it. The data often put it "on a bridge" where the
# relief does not show the cutting (narrower than its pixels): where the surface model sees that deck over the
# route, it is as high as seen, and the cutting only as deep as what is missing; where they say nothing, it is so
# all the same. A motorway well below the route is one the route goes over: left as it is.
UNDER_CLEAR, UNDER_DECK = 4.5, 1.0                   # what passes under, and the deck's thickness
CUT_FLAT, CUT_BLEND = ROAD_HALF + 3.0, ROAD_HALF + 16.0    # the cutting's floor and its sides, from the road's middle
natural_ys = list(ys)
crossings = []                                       # (route point, the motorway's level there, how far either way)
for n, road in enumerate(roads_known):
    if not road.get("through") or road["above"] < 0: continue
    if road["above"] > 0 and all(p[2] is not None for p in road["points"]): continue     # a deck of its own already
    along = densify([p[:2] for p in road["points"]], 2.0)
    before = None
    for q, (x, z) in enumerate(along):
        d, k, _, _, side = off_the_line(x, z)
        if k < 0 or d > 8.0:
            before = None; continue
        if before is not None and before[1] != side and min(before[0], d) < 3.0 and bridge_at[k] is None and not decked[k]:
            # Its level: the ground along it, beyond the route's own bench and what the relief saw of the cutting.
            ground_by = [sample(MNT, *p) for p in along if 10.0 <= math.dist(p, (x, z)) <= 40.0]
            if not ground_by: continue
            level = sorted(ground_by)[len(ground_by) // 2]
            if road["above"] > 0 and sample(MNS, x, z) - ys[k] >= 2.5: level = max(level, sample(MNS, x, z))
            if level < ys[k] - 2.0:
                print(f"a motorway under the route at km {k * step / 1000:.2f}: left as it is"); continue
            # How much of the route is under it: its width across the route, and a step more on each side.
            (a, b), (c, e) = along[max(q - 1, 0)], pts[wrap(k + 1)]
            ux, uz = x - a, z - b
            vx, vz = c - pts[k][0], e - pts[k][1]
            sine = abs(ux * vz - uz * vx) / ((math.hypot(ux, uz) * math.hypot(vx, vz)) or 1.0)
            reach = (float(road["width"] or 9.0) / 2 + 3.0) / max(sine, 0.4)
            crossings.append((k, level, math.ceil(reach / step)))
        before = (d, side)
# Nor does a railway on an embankment: one the data put on the ground (in Spain, the street goes through a tunnel under
# it) that crosses the route with the ground along it RAIL_OVER above the road or more is crossed as a motorway is, the
# route under it and the railway on a deck at its level. Lower than that, it crosses on the level.
RAIL_OVER = 2.0
under_rails, rails_over = [], set()                  # route points where a railway passes over, and which
for n, rail in enumerate(railways_known):
    if rail["above"] > 0 and all(p[2] is not None for p in rail["points"]): continue
    along = densify([p[:2] for p in rail["points"]], 2.0)
    before = None
    for q, (x, z) in enumerate(along):
        d, k, _, _, side = off_the_line(x, z)
        if k < 0 or d > 8.0:
            before = None; continue
        if before is not None and before[1] != side and min(before[0], d) < 3.0 and bridge_at[k] is None and not decked[k]:
            ground_by = [sample(MNT, *p) for p in along if 10.0 <= math.dist(p, (x, z)) <= 40.0]
            if ground_by:
                level = sorted(ground_by)[len(ground_by) // 2]
                if level - ys[k] >= RAIL_OVER:
                    (a, b), (c, e) = along[max(q - 1, 0)], pts[wrap(k + 1)]
                    ux, uz = x - a, z - b
                    vx, vz = c - pts[k][0], e - pts[k][1]
                    sine = abs(ux * vz - uz * vx) / ((math.hypot(ux, uz) * math.hypot(vx, vz)) or 1.0)
                    reach = (1.7 + (rail["tracks"] - 1) * 2.0 + 3.0) / max(sine, 0.4)
                    crossings.append((k, level, math.ceil(reach / step)))
                    under_rails.append(k); rails_over.add(n)
        before = (d, side)
underpasses = []                                     # (first, last point under it, its level)
for k, level, reach in sorted(crossings):
    # The two carriageways of one motorway are one passage under it.
    if underpasses and (k - reach) - underpasses[-1][1] <= 20:
        lo, hi, was = underpasses[-1]
        underpasses[-1] = (lo, max(hi, k + reach), max(was, level))
    else:
        underpasses.append((k - reach, k + reach, level))
if not closed: underpasses = [(max(lo, 0), min(hi, count_pts - 1), level) for lo, hi, level in underpasses]
level_at = {}                                        # route point -> the level of the motorway it goes under
for lo, hi, level in underpasses:
    floor = level - UNDER_DECK - UNDER_CLEAR
    for i in range(lo, hi + 1): ys[wrap(i)] = min(ys[wrap(i)], floor)
    # Down to it and up again as the road comes to a bridge, but only ever down: over the fewest metres (36 to
    # 204) that keep it under 6 %, or the gentlest, stopping short of a bridge or another passage.
    for end, outward in ((wrap(lo), -1), (wrap(hi), 1)):
        gap = ys[end] - natural_ys[end]
        if gap >= -0.01: continue
        def lowered_by(reach):
            out, whole = [], True
            for i in range(1, math.ceil(reach / step) + 2):
                q = end + outward * i
                if not closed and not 0 <= q < count_pts: break
                q %= count_pts
                if bridge_at[q] is not None or any(l <= q <= h for l, h, _ in underpasses):
                    whole = False; break
                y = min(ys[q], ys[q] + (gap * (1 - ramp(i * step / reach)) if i * step < reach else 0.0))
                out.append((q, y))
            grades = [abs(b - a) / step for a, b in zip([ys[end]] + [y for _, y in out], [y for _, y in out])]
            return out, max(grades, default=0.0), whole
        tries = [lowered_by(float(reach)) for reach in range(36, 205, 12)]
        whole = [t for t in tries if t[2]] or tries
        best = next((t for t in whole if t[1] <= 0.06), min(whole, key=lambda t: t[1]))
        for q, y in best[0]: ys[q] = y
for lo, hi, level in underpasses:
    # Under it, whether the route went down or not; and where it did.
    for i in range(lo - 60, hi + 61):
        q = wrap(i)
        if lo <= i <= hi or natural_ys[q] - ys[q] > 0.3: level_at[q] = max(level_at.get(q, level), level)
    middle = wrap((lo + hi) // 2)
    near = [wrap(lo + j) for j in range(-30, hi - lo + 30)]
    steepest = max(abs(ys[wrap(i + 1)] - ys[wrap(i - 1)]) / (2 * step) for i in near)
    what = "a railway" if any(lo <= k <= hi for k in under_rails) else "a motorway"
    print(f"under {what} at km {middle * step / 1000:.2f}: the route {natural_ys[middle] - ys[middle]:.1f} m down, "
          f"{level - UNDER_DECK - ys[middle]:.1f} m under its deck; {steepest * 100:.1f} % at most within 120 m")
ys, again = one_road(pts, ys, [bridge_at[i] is not None or tube[i] or i in level_at for i in range(count_pts)],
                     closed, step)
if again: print(f"the route by the same road again: {again} points as high as the other stretch there")
climb = sum(max(0.0, ys[(i + 1) % len(ys)] - ys[i]) for i in range(len(ys) - (0 if closed else 1)))
grades = [(ys[(i + 1) % len(ys)] - ys[i - 1]) / (2 * step) for i in (range(len(ys)) if closed else range(1, len(ys) - 1))]
print(f"route: {LENGTH/1000:.2f} km, {len(pts)} points, {min(ys):.0f}..{max(ys):.0f} m, climb {climb:.0f} m, steepest {max(grades)*100:.1f} % up / {min(grades)*100:.1f} % down, {sum(1 for b in bridge_at if b is not None)} points on bridges")
if off_asphalt:
    print("surface:", ", ".join(f"{name} {100 * sum(1 for s in surface if s == code) / len(surface):.0f} %" for code, name in ((PAVED, "paved"), (GRAVEL, "gravel"), (TRACK, "track"), (PATH, "path"))))

def close_to_the_route(metres, across, down):
    """The squares of a grid of CELL metres (`across` by `down` of them, counted from the north-west corner) that
    have a point of the route within `metres` of their own corner: the only ones worth a closer look."""
    reach, squares = int(metres / CELL) + 2, set()
    for x, z in pts:
        i, j = int((x - X0) / CELL), int((z - Z0) / CELL)
        for jj in range(max(j - reach, 0), min(j + reach + 1, down)):
            for ii in range(max(i - reach, 0), min(i + reach + 1, across)): squares.add((jj, ii))
    return sorted(squares)

# ---------------------------------------------------------------- the road below the ground beside it
# A sunken lane, a road cut into a hillside: the relief's pixels of 5 m blur its banks, and the bench under the road
# would level them. The LiDAR HD's ground (its MNT, a metre a pixel, in squares of LIDAR_M beside what stands on it)
# says where the ground a few metres beyond the road's shoulder stands CUT_RISE above the road, CUT_LONG metres on
# at least: on that side, the ground is the road's only up to its verge (BANK_FLAT), rises to its own height by
# BANK_BLEND, and is not benched beyond. Where the LiDAR has not flown, the road is benched as ever.
CUT_RISE, CUT_LONG, CUT_DEEPEST = 1.0, 30.0, 8.0
BANK_FLAT, BANK_BLEND = ROAD_HALF + SHOULDER + 1.0, ROAD_HALF + 10.0
def banks():
    """Side of the road (1 or -1, as off_the_line says) -> the route's points with a bank on it."""
    banked = {1: set(), -1: set()}
    if not hasattr(SRC, "lidar_ground"): return banked
    rises = {1: [False] * count_pts, -1: [False] * count_pts}
    for i, (x, z) in enumerate(pts):
        if bridge_at[i] is not None or i in level_at or tube[i]: continue
        (a, b) = next(beside(i))
        dx, dz = pts[b][0] - pts[a][0], pts[b][1] - pts[a][1]
        l = math.hypot(dx, dz) or 1.0
        ux, uz = -dz / l, dx / l                     # towards side 1
        road = median_seen([lidar_ground_at(x + ux * o, z + uz * o) for o in (-1.0, 0.0, 1.0)])
        if road is None: continue
        for s in (1, -1):
            bank = median_seen([lidar_ground_at(x + s * ux * o, z + s * uz * o) for o in (ROAD_HALF + SHOULDER + 1.5 * m for m in range(1, 6))])
            rises[s][i] = bank is not None and CUT_RISE <= bank - road <= CUT_DEEPEST
    for s in (1, -1):
        for first, number in stretches([not r for r in rises[s]]):        # a point or two missed does not cut a bank
            ends_open = not closed and (first == 0 or first + number == count_pts)
            if number <= 2 and not ends_open:
                for q in range(number): rises[s][(first + q) % count_pts] = True
        for first, number in stretches(rises[s]):
            if number * step >= CUT_LONG: banked[s].update((first + q) % count_pts for q in range(number))
    found = stretches([i in banked[1] or i in banked[-1] for i in range(count_pts)])
    print(f"the road below the ground beside it: {len(found)} stretches, {sum(n for _, n in found) * step:.0f} m"
          + "".join(f"; km {f * step / 1000:.2f} for {n * step:.0f} m" for f, n in found[:6]))
    return banked
banked = banks()

# ---------------------------------------------------------------- the terrain: heights at the nodes, a bench under the road
heights = [0.0] * ((NX + 1) * (NZ + 1))
for j in range(NZ + 1):
    for i in range(NX + 1):
        heights[j * (NX + 1) + i] = sample(MNT, X0 + i * CELL, Z0 + j * CELL)
FLAT, BLEND = ROAD_HALF + CELL * 1.45, ROAD_HALF + CELL * 4.0
benched = 0
for j, i in close_to_the_route(BLEND, NX + 1, NZ + 1):
    x, z = X0 + i * CELL, Z0 + j * CELL
    d, k, _, _, on_side = off_the_line(x, z, 2)
    if k in banked[on_side] and d < BLEND:
        # A bank: up from the verge to the ground the LiDAR saw, and nothing further is touched.
        if d >= BANK_BLEND: continue
        own = median_seen([lidar_ground_at(x + a, z + b) for a in (-1.5, 0.0, 1.5) for b in (-1.5, 0.0, 1.5)])
        if own is None: own = heights[j * (NX + 1) + i]
        t = min(max((d - BANK_FLAT) / (BANK_BLEND - BANK_FLAT), 0.0), 1.0)
        t = t * t * (3 - 2 * t)
        heights[j * (NX + 1) + i] = (ys[k] - 0.12) * (1 - t) + max(own, ys[k] - 0.12) * t
        benched += 1
        continue
    # Under a motorway, a cutting: a narrow floor, and its sides up to the ground as it was.
    flat, blend = (CUT_FLAT, CUT_BLEND) if k in level_at else (FLAT, BLEND)
    if d < blend and bridge_at[k] is None:
        t = 0.0 if d <= flat else (d - flat) / (blend - flat)
        t = t * t * (3 - 2 * t)
        heights[j * (NX + 1) + i] = (ys[k] - 0.12) * (1 - t) + heights[j * (NX + 1) + i] * t
        benched += 1
# Over a tunnel, the hill as it is, but nowhere lower than TUNNEL_OVER above the road over its vault and its walls
# (TUNNEL_BESIDE from the road's middle, as crates/world builds them, and a cell more): no triangle of the ground
# comes down into it. The game opens the ground at its mouths.
TUNNEL_OVER, TUNNEL_BESIDE = 6.8, 5.5
def over_a_tunnel(x, z, beyond):
    """How high the ground has to be at least at (x, z) to cover a tunnel, metres; None away from any."""
    d, k, _, _, _ = off_the_line(x, z, 2, ground=False)
    return ys[k] + TUNNEL_OVER if k >= 0 and tube[k] and d < TUNNEL_BESIDE + beyond else None
# Before a tunnel's mouth, its cutting: as wide as its portal, the ground no higher than the road for TUNNEL_FLOOR
# metres, rising beyond at one in one.
TUNNEL_FLOOR = 12.0
mouths = []                                          # (its first point, the way into it)
for at, _, _ in tunnels:
    for first, second in ((at[0], at[1]), (at[-1], at[-2])):
        dx, dz = pts[second][0] - pts[first][0], pts[second][1] - pts[first][1]
        l = math.hypot(dx, dz) or 1.0
        mouths.append((first, dx / l, dz / l))
def before_a_mouth(x, z):
    """How high the ground may be at most at (x, z), in the cutting before a tunnel's mouth; None elsewhere."""
    for q, ux, uz in mouths:
        along = (x - pts[q][0]) * ux + (z - pts[q][1]) * uz
        across = abs((x - pts[q][0]) * -uz + (z - pts[q][1]) * ux)
        if -TUNNEL_FLOOR <= along <= 0.0 and across <= TUNNEL_BESIDE + 6.0:
            return ys[q] - 0.12 + max(0.0, across - TUNNEL_BESIDE)
    return None
raised, covering = 0, set()                         # nodes over a tunnel, which nothing lowers again
for j, i in (close_to_the_route(TUNNEL_BESIDE + CELL, NX + 1, NZ + 1) if tunnels else []):
    least = over_a_tunnel(X0 + i * CELL, Z0 + j * CELL, CELL)
    if least is None or before_a_mouth(X0 + i * CELL, Z0 + j * CELL) is not None: continue
    covering.add(j * (NX + 1) + i)
    if heights[j * (NX + 1) + i] < least:
        heights[j * (NX + 1) + i] = least
        raised += 1
if raised: print(f"tunnels: {raised} nodes of the ground raised over them")

# The ground is stored to the decimetre; and nowhere does it stand above the road, whatever the data say
# (a bridge the terrain model knows nothing of, a bank steeper than the bench).
heights = [BASE + round((h - BASE) * 10) / 10 for h in heights]
def ground(x, z):
    fx, fz = (x - X0) / CELL, (z - Z0) / CELL
    i, j = min(max(int(fx), 0), NX - 1), min(max(int(fz), 0), NZ - 1)
    tx, tz = fx - i, fz - j
    k = j * (NX + 1) + i
    return (heights[k] * (1 - tx) + heights[k + 1] * tx) * (1 - tz) + (heights[k + NX + 1] * (1 - tx) + heights[k + NX + 2] * tx) * tz
carved = 0
for _ in range(8):
    again = False
    for i, (x, z) in enumerate(pts):
        if tube[i]: continue
        (a, b) = next(beside(i))
        dx, dz = pts[b][0] - pts[a][0], pts[b][1] - pts[a][1]
        l = math.hypot(dx, dz) or 1.0
        for off in (-ROAD_HALF - SHOULDER, -ROAD_HALF, -ROAD_HALF / 2, 0.0, ROAD_HALF / 2, ROAD_HALF, ROAD_HALF + SHOULDER):
            px, pz = x - dz / l * off, z + dx / l * off
            over = ground(px, pz) - (ys[i] - 0.1)
            if over > 1e-6:
                ci, cj = min(max(int((px - X0) / CELL), 0), NX - 1), min(max(int((pz - Z0) / CELL), 0), NZ - 1)
                drop = math.ceil(over * 10) / 10
                corners = (cj * (NX + 1) + ci, cj * (NX + 1) + ci + 1, (cj + 1) * (NX + 1) + ci, (cj + 1) * (NX + 1) + ci + 1)
                if covering.intersection(corners): continue          # a cell over a tunnel's mouth: the game opens it
                for k in corners:
                    heights[k] -= drop
                carved += 1; again = True
    if not again: break

# How far from the route, per 40 m block: what is worth detail. Further than 1200 m, it is just far.
BLOCK = 40.0
BX, BZ = int(math.ceil((XMAX - XMIN) / BLOCK)), int(math.ceil((YMAX - YMIN) / BLOCK))
coarse = Hash(400.0)
for px, pz in pts[::5]: coarse.add(px, pz, (px, pz))
far = [min((math.hypot(px - (X0 + (i + 0.5) * BLOCK), pz - (Z0 + (j + 0.5) * BLOCK)) for px, pz in coarse.near(X0 + (i + 0.5) * BLOCK, Z0 + (j + 0.5) * BLOCK, 3)), default=1e9)
       for j in range(BZ) for i in range(BX)]
def distance_class(x, z):
    i, j = min(max(int((x - X0) / BLOCK), 0), BX - 1), min(max(int((z - Z0) / BLOCK), 0), BZ - 1)
    return far[j * BX + i]

# ---------------------------------------------------------------- what covers the ground, per cell
cover = bytearray(NX * NZ)          # GRASS
detail = bytearray(NX * NZ)         # low 4 bits: a tint within the class; high 4 bits: a shade per parcel
stats = {}
for kind, tint, shade, polys in SRC.covers():
    if shade is True: shade = random.randrange(16)
    stats[(kind, tint)] = stats.get((kind, tint), 0) + 1
    def paint(k, kind=kind, value=0 if shade is None else (shade << 4) | tint): cover[k] = kind; detail[k] = value
    for poly in polys: fill(poly, CELL, X0, Z0, NX, NZ, paint)
print("parcels by (cover, tint):", sorted(stats.items()))
# The species of the woods, where the forests' maps name them: a mixture of species and their shares, per cell.
mixes, wood_at, plantations = [()], array.array("H", bytes(2 * NX * NZ)), []
for polys, mix in SRC.woods():
    mixes.append(mix)
    def mark(k, n=len(mixes) - 1): wood_at[k] = n
    for poly in polys: fill(poly, CELL, X0, Z0, NX, NZ, mark)
    # Poplars are planted, in rows.
    if dict(mix).get(POPLAR, 0.0) >= 0.9: plantations += polys
def mix_at(x, z):
    i, j = int((x - X0) // CELL), int((z - Z0) // CELL)
    return mixes[wood_at[j * NX + i]] if 0 <= i < NX and 0 <= j < NZ else ()
print(f"woods whose species are known: {len(mixes) - 1}, {len(plantations)} of poplars")
if SRC.sea:
    # The sea, and what lies as low: where the terrain model says 0.
    for j in range(NZ):
        for i in range(NX):
            if sample(MNT, X0 + (i + 0.5) * CELL, Z0 + (j + 0.5) * CELL) <= 0.05:
                cover[j * NX + i] = WATER; detail[j * NX + i] = 0

# The verge: grass along the road, whatever grows behind it. Water stays under a bridge, and nowhere else
# does it come up to the road.
for j, i in close_to_the_route(ROAD_HALF + SHOULDER + CELL, NX, NZ):
    d, k = route_distance(X0 + i * CELL, Z0 + j * CELL)
    if cover[j * NX + i] == WATER:
        if d >= ROAD_HALF + SHOULDER + CELL or bridge_at[k] is not None: continue
    elif d >= (ROAD_HALF + 6.5 if surface[k] == PAVED else HALF[surface[k]] + 1.5): continue      # a track has no lawn beside it
    cover[j * NX + i] = GRASS; detail[j * NX + i] = 8 << 4

# ---------------------------------------------------------------- water lies level
# A river, a lake or the sea is flat. A cell of water takes the corners of the terrain it lies on, and at its edge
# some of them are on the bank, a few metres higher (and near a road, its bench may have raised them): each cell of
# water comes down to the level of the water there, the lowest corner the terrain model gives the cells of water
# around it (two cells each way, through water), and the bank slopes down to it.
water_at = {k: None for k in range(NX * NZ) if cover[k] == WATER}
if water_at:
    measured = {}
    def measured_at(i, j):
        if (i, j) not in measured:
            measured[(i, j)] = BASE + round((sample(MNT, X0 + i * CELL, Z0 + j * CELL) - BASE) * 10) / 10
        return measured[(i, j)]
    for k in water_at:
        i, j = k % NX, k // NX
        water_at[k] = min(measured_at(i + a, j + b) for a in (0, 1) for b in (0, 1))
    for _ in range(2):
        lower = {}
        for k, level in water_at.items():
            i, j = k % NX, k // NX
            for b in (-1, 0, 1):
                for a in (-1, 0, 1):
                    if 0 <= i + a < NX and 0 <= j + b < NZ:
                        theirs = water_at.get((j + b) * NX + i + a)
                        if theirs is not None and theirs < level: level = theirs
            lower[k] = level
        water_at = lower
    brought = 0
    for k, level in water_at.items():
        i, j = k % NX, k // NX
        for n in (j * (NX + 1) + i, j * (NX + 1) + i + 1, (j + 1) * (NX + 1) + i, (j + 1) * (NX + 1) + i + 1):
            if heights[n] > level + 1e-6:
                heights[n] = level; brought += 1
    print(f"water: {len(water_at)} cells, {brought} corners brought down to its level")

# ---------------------------------------------------------------- buildings; the ground around them is garden
buildings, pushed, removed = [], 0, 0
CLEAR = ROAD_HALF + SHOULDER + 0.35                  # from the road's middle to the nearest wall

def off_the_road(ring):
    """The outline, moved back if need be until no wall of it is on the road or its shoulders: the route's road
    is wider than many a village street. None when the road goes through the building."""
    moved = 0.0
    for _ in range(6):
        cx, cz = middle_of(ring)
        radius = max(math.hypot(x - cx, z - cz) for x, z in ring)
        reach = 1 + int((radius + CLEAR) / 25.0)
        middle, _, ux, uz, _ = off_the_line(cx, cz, reach)
        if middle > radius + CLEAR: return ring, moved
        worst = None
        for a, b in zip(ring, ring[1:]):
            pieces = max(1, int(math.ceil(math.dist(a, b))))
            for q in range(pieces):
                d, _, vx, vz, _ = off_the_line(a[0] + (b[0] - a[0]) * q / pieces, a[1] + (b[1] - a[1]) * q / pieces)
                if d < CLEAR:
                    side = d * (vx * ux + vz * uz)           # how far on the building's own side of the road
                    worst = side if worst is None else min(worst, side)
        if worst is None: return ring, moved
        if middle < 0.5: return None, moved
        step_back = CLEAR - worst + 0.05
        moved += step_back
        if moved > 9.0: return None, moved
        ring = [(x + ux * step_back, z + uz * step_back) for x, z in ring]
    return None, moved
roof_mask = bytearray(W * H)                         # at the rasters' own 5 m: where a roof or a deck is, a tree is not
def mask_deck(points, reach):
    for x, z in densify(points, 2.0):
        for dc in range(-int(reach / RES) - 1, int(reach / RES) + 2):
            for dr in range(-int(reach / RES) - 1, int(reach / RES) + 2):
                c, r = int((x - X0) / RES) + dc, int((z - Z0) / RES) + dr
                cx, cz = X0 + (c + 0.5) * RES, Z0 + (r + 0.5) * RES
                if 0 <= c < W and 0 <= r < H and math.hypot(cx - x, cz - z) < reach + RES * 0.71: roof_mask[r * W + c] = 1
for first, last in bridges:
    at = [wrap(first + j) for j in range((last - first) % count_pts + 1)]
    mask_deck([pts[i] for i in at], HALF[surface[first]] + DECK_BEYOND + 1.5)
for road in roads_known:
    if road["above"] > 0 and road["kind"] is not None and all(p[2] is not None for p in road["points"]):
        mask_deck([p[:2] for p in road["points"]], float(road["width"] or 5.0) / 2 + 1.5)
styles = []
# The orthophotos of the square kilometres buildings stand in, and what each roof looks like in them: the middle
# of the colours seen inside its outline, half a metre from its edges (a gutter, a shadow, a garden).
seen_roofs, ortho_tiles = [], {}
def roof_seen(ring):
    xs, zs = [x for x, _ in ring], [z for _, z in ring]
    samples = []
    for i in range(int((max(xs) - min(xs)) / 1.0) + 1):
        for j in range(int((max(zs) - min(zs)) / 1.0) + 1):
            x, z = min(xs) + 0.5 + i, min(zs) + 0.5 + j
            if not inside([ring], x, z) or min(to_segment(x, z, a, b)[0] for a, b in zip(ring, ring[1:])) < 0.5: continue
            e, n = x + E0, N0 - z
            square = (int(e // SRC_ORTHO) * SRC_ORTHO, int(n // SRC_ORTHO) * SRC_ORTHO)
            if square not in ortho_tiles:
                ortho_tiles[square] = SRC.orthophoto(*square)
            tile = ortho_tiles[square]
            if tile is None: return None
            w, h, pixels = tile
            c, r = int((e - square[0]) * w / SRC_ORTHO), int((square[1] + SRC_ORTHO - n) * h / SRC_ORTHO)
            if 0 <= c < w and 0 <= r < h: samples.append(pixels[(r * w + c) * 3:(r * w + c) * 3 + 3])
    if len(samples) < 4: return None
    return tuple(sorted(sample[k] for sample in samples)[len(samples) // 2] for k in range(3))
SRC_ORTHO = getattr(SRC, "ORTHO_M", 1000)
for ring, kind, height, style in SRC.buildings():
    area = area_of(ring)
    if area < 14: continue
    seen = roof_seen(ring) if hasattr(SRC, "ORTHO_M") else None
    def mark(k): roof_mask[k] = 1
    fill([[(x, z) for x, z in ring]], RES, X0, Z0, W, H, mark)
    for x, z in ring:                            # and the pixels its corners touch
        c, r = int((x - X0) / RES), int((z - Z0) / RES)
        if 0 <= c < W and 0 <= r < H: roof_mask[r * W + c] = 1
    ring, moved = off_the_road(ring)
    if ring is None:
        removed += 1; continue
    if moved: pushed += 1
    height = height or (3.0 if kind == 6 else 6.0)
    buildings.append([kind, round(max(2.2, min(height, 30.0)), 1), [[round(x, 1), round(z, 1)] for x, z in ring[:-1]]])
    styles.append(style or [0, 0, 0, 0, -1])
    seen_roofs.append(seen)
    cx, cz = middle_of(ring)
    reach = 1 + int(math.sqrt(area) / CELL / 2)
    ci, cj = int((cx - X0) / CELL), int((cz - Z0) / CELL)
    for j in range(cj - reach, cj + reach + 1):
        for i in range(ci - reach, ci + reach + 1):
            if 0 <= i < NX and 0 <= j < NZ and cover[j * NX + i] in (GRASS, MEADOW, FALLOW):
                cover[j * NX + i] = GARDEN; detail[j * NX + i] = random.randrange(16) << 4
print(f"buildings: {pushed} moved back from the road, {removed} left out (the road goes through them)")
# The orthophotos are duller than a roof looks (haze, a low contrast) and differ from one flight to the next:
# what is seen is stretched from the darkest roofs to the brightest (a few in a hundred left out at each end), the
# three channels alike so that no colour is cast, and given back some of the colour the haze took (`put_right`). A
# roof that looks green is under a tree, and keeps its material's colour.
seen_all = [seen for seen in seen_roofs if seen is not None]
if len(seen_all) >= 20:
    light = sorted(sum(c) / 3 for c in seen_all)
    dark, bright = light[len(light) * 3 // 100], light[len(light) * 97 // 100]
    how = f"stretched by {len(seen_all)} roofs"
else:
    dark, bright, how = 40.0, 200.0, "as most photos need"
def put_right(seen):
    r, g, b = (min(max((seen[k] - dark) / max(bright - dark, 1.0), 0.0), 1.0) * 0.72 + 0.12 for k in range(3))
    if g > r * 1.06 and g > b * 1.06: return None                          # leaves over it
    hue, saturation, value = colorsys.rgb_to_hsv(r, g, b)
    if r > g * 1.05 and r > b:
        # A red roof is tiles, and tiles are terracotta to brown, never pink nor salmon (the photos lean to
        # magenta in the shade and the haze, and wash out what is light): orange-red at most, as vivid as tiles
        # are, never pale.
        hue = min(max(hue, 16 / 360), 28 / 360)
        saturation, value = min(max(saturation * 1.3, 0.52), 0.7), min(value, 0.66)
    else:
        # Anything else (slate, metal, a terrace, render): the colour the haze took, given back, and no purple.
        if r > g and b > g: hue = (230 if b > r else 10) / 360
        # A light roof leaning to red is a pale grey, not a pink: a little of its colour, no more.
        warm = hue < 40 / 360 or hue > 330 / 360
        saturation, value = min(saturation * 1.4, 0.12 if warm else 0.3), min(value, 0.76)
    return [round(min(max(v * 255, 20), 235)) for v in colorsys.hsv_to_rgb(hue, saturation, value)]
roofs = []
for seen in seen_roofs:
    rgb = put_right(seen) if seen is not None else None
    roofs.append(-1 if rgb is None else (rgb[0] << 16) | (rgb[1] << 8) | rgb[2])
coloured = sum(1 for roof in roofs if roof >= 0)
print(f"roofs: {coloured} of {len(styles)} coloured from the orthophotos ({len(ortho_tiles)} square km), put right {how}")
print(f"buildings: {len(buildings)} kept; kinds {sorted((k, sum(1 for b in buildings if b[0] == k)) for k in set(b[0] for b in buildings))}")

# ---------------------------------------------------------------- cemeteries
# Their outlines: the game puts up their walls and their graves. Along the inside of the wall of those near the
# road, cypresses, drawn from a die of their own (the other trees are drawn as they always were).
cemeteries = []
for ring in SRC.cemeteries():
    if ring[0] != ring[-1]: ring = ring + [ring[0]]
    if area_of(ring) < 100 or not SRC.on_the_grid(*middle_of(ring)): continue
    cemeteries.append(ring)
print(f"cemeteries: {len(cemeteries)}")

# ---------------------------------------------------------------- car parks
# Those near the route, as their outlines: OpenStreetMap's car parks in the open (on the surface, or beside the
# street; not underground, nor in a building of their own), fetched once into the cache (when it does not answer, the
# route goes without, and the next import asks again); in France the BD TOPO's too, where it draws one (its
# equipements de transport of nature "Parking": the many it marks with a square of 25 m² are let go), one both have
# kept once. The game paves them; a road of the data that runs mostly in one is its aisle (`parking`), drawn as its
# asphalt, with no kerb, pavement nor line beside it.
CAR_PARKS_NEAR, CAR_PARKS_PATH = 300.0, f"{cache}/osm-parkings.json"
CAR_PARK_LEAST_M2 = 60.0                               # under this, a car park is a mark, not its outline
OPEN_PARKINGS = {None, "surface", "street_side"}
def osm_parkings():
    if not os.path.exists(CAR_PARKS_PATH):
        lat_pad = 400 / 111_000
        lon_pad = lat_pad / math.cos(math.radians(sum(lats) / len(lats)))
        around = [round(min(lons) - lon_pad, 4), round(min(lats) - lat_pad, 4), round(max(lons) + lon_pad, 4), round(max(lats) + lat_pad, 4)]
        try: data = overpass(['way["amenity"="parking"]'], around, must=False)
        except Exception as e:
            print(f"OpenStreetMap does not answer ({e}): no car parks from it this time")
            return []
        open(CAR_PARKS_PATH, "wb").write(data)
        print(f"fetched OpenStreetMap's car parks: {len(json.loads(data)['elements'])} elements")
    return [[local(*SRC.project(q["lat"], q["lon"])) for q in e.get("geometry") or ()]
            for e in json.load(open(CAR_PARKS_PATH))["elements"]
            if e["type"] == "way" and e.get("tags", {}).get("parking") in OPEN_PARKINGS]
car_parks, car_parks_from_osm = [], False
for ring, from_osm in [(r, False) for r in SRC.car_parks()] + [(r, True) for r in osm_parkings()]:
    if len(ring) < 3: continue
    if ring[0] != ring[-1]: ring = ring + [ring[0]]
    if area_of(ring) < CAR_PARK_LEAST_M2: continue
    cx, cz = middle_of(ring)
    if not SRC.on_the_grid(cx, cz) or route_distance(cx, cz, int(CAR_PARKS_NEAR // 25) + 2)[0] > CAR_PARKS_NEAR: continue
    # One the BD TOPO has already, or that holds one it has: kept once.
    if from_osm and any(inside([kept], cx, cz) or inside([ring], *middle_of(kept)) for kept in car_parks): continue
    car_parks.append(ring)
    car_parks_from_osm |= from_osm
car_park_boxes = [(min(x for x, _ in r), max(x for x, _ in r), min(z for _, z in r), max(z for _, z in r)) for r in car_parks]
def in_a_car_park(x, z):
    return any(b[0] <= x <= b[1] and b[2] <= z <= b[3] and inside([r], x, z) for r, b in zip(car_parks, car_park_boxes))
def an_aisle(points):
    """Whether a road runs mostly in a car park: its aisle."""
    dense = densify([p[:2] for p in points], 2.0)
    return bool(car_parks) and sum(1 for x, z in dense if in_a_car_park(x, z)) >= 0.6 * len(dense)
print(f"car parks: {len(car_parks)}")

def canopy(x, z): return sample(MNS, x, z) - sample(MNT, x, z)
trees = []                                            # x, z, height, kind
for j in range(NZ):
    for i in range(NX):
        k = j * NX + i
        if cover[k] not in (FOREST, ORCHARD, OLIVES, SCRUB): continue
        x, z = X0 + (i + 0.5) * CELL, Z0 + (j + 0.5) * CELL
        d = distance_class(x, z)
        if cover[k] == ORCHARD:
            if d < 700:
                for ox in (-2.5, 2.5):
                    for oz in (-2.5, 2.5): trees.append((x + ox, z + oz, 3.5 + random.random(), FRUIT_TREE))
            continue
        if cover[k] == OLIVES:
            # An olive tree every ten metres or so.
            if d < 500: trees.append((x + (random.random() - 0.5) * 3, z + (random.random() - 0.5) * 3, 3.5 + random.random() * 1.5, OLIVE_TREE))
            continue
        if cover[k] == SCRUB:
            # Bushes along the road; where the pasture is wooded, a pine here and there.
            if d < 160 and random.random() < 0.2:
                trees.append((x + (random.random() - 0.5) * CELL, z + (random.random() - 0.5) * CELL, 1.2 + random.random() * 1.6, HEDGE))
            if detail[k] & 15 == 1 and d < 500 and random.random() < 0.1:
                trees.append((x + (random.random() - 0.5) * CELL, z + (random.random() - 0.5) * CELL, 5.0 + random.random() * 4.0, PINE))
            continue
        share = 2.2 if d < 120 else 1.0 if d < 320 else 0.35 if d < 800 else 0.09
        n = int(share) + (1 if random.random() < share - int(share) else 0)
        tint = detail[k] & 15
        for _ in range(n):
            tx, tz = x + (random.random() - 0.5) * CELL, z + (random.random() - 0.5) * CELL
            h = canopy(tx, tz)
            h = min(max(h if h > 4 else SRC.wood[0] + random.random() * SRC.wood[1], 6.0), 30.0)
            conifer = tint == 2 or (tint == 1 and random.random() < 0.45)
            trees.append((tx, tz, h, (PINE if SRC.climate == "mediterranean" else CONIFER) if conifer else BROADLEAF))
# A poplar plantation near the road: its trees in rows along its longest side, POPLAR_ROW_M apart each way, as tall
# as the surface model says (else as poplars grow), in place of those its cells were given.
POPLAR_ROW_M, POPLARS_NEAR = 7.0, 320.0
def planted(x, z): return dict(mix_at(x, z)).get(POPLAR, 0.0) >= 0.9 and distance_class(x, z) < POPLARS_NEAR
trees = [t for t in trees if not planted(t[0], t[1])]
rows = 0
for poly in plantations:
    ring = poly[0]
    a, b = max(zip(ring, ring[1:]), key=lambda ab: math.dist(*ab))
    length = math.dist(a, b)
    if length < 1: continue
    ux, uz = (b[0] - a[0]) / length, (b[1] - a[1]) / length
    us = [(x - a[0]) * ux + (z - a[1]) * uz for x, z in ring]
    vs = [-(x - a[0]) * uz + (z - a[1]) * ux for x, z in ring]
    u = math.floor(min(us) / POPLAR_ROW_M) * POPLAR_ROW_M + POPLAR_ROW_M / 2
    while u < max(us):
        v = math.floor(min(vs) / POPLAR_ROW_M) * POPLAR_ROW_M + POPLAR_ROW_M / 2
        while v < max(vs):
            x, z = a[0] + ux * u - uz * v, a[1] + uz * u + ux * v
            i, j = int((x - X0) // CELL), int((z - Z0) // CELL)
            if (0 <= i < NX and 0 <= j < NZ and cover[j * NX + i] == FOREST and inside(poly, x, z) and planted(x, z)):
                h = canopy(x, z)
                trees.append((x, z, min(max(h if h > 6 else 18.0 + 6.0 * ((i * 7919 + j * 104729) % 100) / 100, 8.0), 30.0), BROADLEAF))
                rows += 1
            v += POPLAR_ROW_M
        u += POPLAR_ROW_M
print(f"poplars: {rows} in rows")
forest_trees = len(trees)
def along(points, spacing):
    cumd = 0.0; nxt = spacing * random.random()
    for a, b in zip(points, points[1:]):
        d = math.dist(a, b)
        while nxt <= cumd + d and d > 0:
            t = (nxt - cumd) / d
            yield a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t
            nxt += spacing * (0.75 + random.random() * 0.5)
        cumd += d
for points in SRC.hedges():
    mid = points[len(points) // 2]
    d = distance_class(*mid)
    if d > 900: continue
    for x, z in along(points, 4.5 if d < 300 else 9.0):
        h = canopy(x, z)
        trees.append((x + random.uniform(-1, 1), z + random.uniform(-1, 1), min(max(h if h > 1.5 else 3.5, 2.5), 14.0), HEDGE))
hedge_trees = len(trees) - forest_trees
# What stands alone: the surface model says a crown where neither a roof nor a wood is.
lone = 0
for r in range(2, H - 2, 2) if SURFACE else ():
    for c in range(2, W - 2, 2):
        best, where = 0.0, None
        for rr in (r, r + 1):
            for cc in (c, c + 1):
                h = MNS[rr * W + cc] - MNT[rr * W + cc]
                if h > best and not roof_mask[rr * W + cc]: best, where = h, (cc, rr)
        if best < 5.5: continue
        cc, rr = where
        if any(roof_mask[(rr + a) * W + cc + b] for a in (-1, 0, 1) for b in (-1, 0, 1)): continue
        x, z = X0 + (cc + 0.5) * RES, Z0 + (rr + 0.5) * RES
        i, j = min(int((x - X0) / CELL), NX - 1), min(int((z - Z0) / CELL), NZ - 1)
        if cover[j * NX + i] in (FOREST, ORCHARD, WATER): continue
        d = distance_class(x, z)
        if d > 600 or (d > 250 and random.random() < 0.6): continue
        if route_distance(x, z)[0] < ROAD_HALF + 1.5: continue
        trees.append((x + random.uniform(-1.5, 1.5), z + random.uniform(-1.5, 1.5), min(best, 28.0), BROADLEAF)); lone += 1
# Near the road, the trees as the LiDAR saw them (in France, the LiDAR HD's height of what stands on the ground,
# a metre a pixel): each crown where it is and as tall as it is, in place of what the woods and the surface model
# at 5 m put there. A crown is the highest point around, 4 m up at least (lower, a bush, a lorry, a shelter: who
# knows), wide enough not to be a pole, none closer
# to a higher one than a quarter of its height; never on a roof, a deck, a pylon nor a steeple. Hedges keep their
# bushes, orchards their fruit trees; where the LiDAR has not flown yet, the trees stay as they were.
LIDAR_NEAR = 60.0
seen_trees, covered, mnh_tiles = [], set(), {}
if hasattr(SRC, "LIDAR_M"):
    side = SRC.LIDAR_M
    squares = set()
    for x, z in pts[::3]:
        for dx in (-LIDAR_NEAR, 0.0, LIDAR_NEAR):
            for dz in (-LIDAR_NEAR, 0.0, LIDAR_NEAR):
                e, n = x + dx + E0, N0 - (z + dz)
                squares.add((int(e // side) * side, int(n // side) * side))
    tall_things = [(m["x"], m["z"]) for m in SRC.landmarks(canopy)]
    accepted = Hash(10.0)
    for e, n in sorted(squares):
        mnh = SRC.lidar(e, n)
        if mnh is None: continue
        covered.add((e, n)); mnh_tiles[(e, n)] = mnh
        west, north = e - E0, N0 - (n + side)                            # its north-west corner, in local metres
        houses_here = bytearray(side * side)
        def mark(k): houses_here[k] = 1
        for _, _, outline in buildings:
            xs, zs = [p[0] for p in outline], [p[1] for p in outline]
            if max(xs) < west - 2 or min(xs) > west + side + 2 or max(zs) < north - 2 or min(zs) > north + side + 2: continue
            fill([[(x, z) for x, z in outline] + [tuple(outline[0])]], 1.0, west, north, side, side, mark)
        peaks = []
        for r in range(1, side - 1):
            row = r * side
            for c in range(1, side - 1):
                k = row + c
                v = mnh[k]
                if v < 4.0 or houses_here[k]: continue
                around = (mnh[k - side - 1], mnh[k - side], mnh[k - side + 1], mnh[k - 1],
                          mnh[k + 1], mnh[k + side - 1], mnh[k + side], mnh[k + side + 1])
                if max(around) > v or sum(1 for a in around if a > 0.5 * v) < 6: continue
                if any(houses_here[k + d] for d in (-side, side, -1, 1)): continue
                peaks.append((v, west + c + 0.5, north + r + 0.5))
        for v, x, z in sorted(peaks, reverse=True):
            if route_distance(x, z, 3)[0] > LIDAR_NEAR: continue
            reach = min(max(0.25 * v, 1.5), 5.0)
            if any(math.hypot(ax - x, az - z) < max(reach, areach) for ax, az, areach in accepted.near(x, z)): continue
            c5, r5 = int((x - X0) / RES), int((z - Z0) / RES)
            if 0 <= c5 < W and 0 <= r5 < H and roof_mask[r5 * W + c5]: continue
            if any(math.hypot(tx - x, tz - z) < 8.0 for tx, tz in tall_things): continue
            accepted.add(x, z, (x, z, reach))
            i, j = min(max(int((x - X0) / CELL), 0), NX - 1), min(max(int((z - Z0) / CELL), 0), NZ - 1)
            tint = detail[j * NX + i] & 15
            if cover[j * NX + i] == ORCHARD: kind = FRUIT_TREE
            elif cover[j * NX + i] == FOREST and (tint == 2 or tint == 1 and (int(x * 10) * 7919 + int(z * 10)) % 100 < 45):
                # In the south, the pines of the Mediterranean.
                kind = PINE if SRC.climate != "temperate" else CONIFER
            else: kind = BROADLEAF
            seen_trees.append((x, z, min(v, 30.0), kind))
    def seen_by_the_lidar(x, z):
        e, n = x + E0, N0 - z
        return (int(e // side) * side, int(n // side) * side) in covered and route_distance(x, z, 3)[0] <= LIDAR_NEAR
    kept = [t for t in trees if t[3] in (HEDGE, FRUIT_TREE, OLIVE_TREE) or not seen_by_the_lidar(t[0], t[1])]
    print(f"trees: {len(trees) - len(kept)} near the road in place of {len(seen_trees)} the LiDAR saw ({len(covered)} squares of {len(squares)} flown)")
    trees = kept + seen_trees

# ---------------------------------------------------------------- the shapes of the roofs near the road
# What the LiDAR saw of each roof near the road, in the frame the game builds a house in (its longest wall gives the
# way of its walls; the ridge runs the longer of the two ways): flat, two slopes with the ridge the long way or
# across, or hipped. The heights inside its outline (half a metre from its walls) are fitted by each shape in turn;
# the one that fits best, clearly, is kept. Nothing where the LiDAR has not flown or too little was seen, nor for a
# roof of one slope (a lean-to), which the game has no shape for.
FLAT_ROOF, ALONG, ACROSS, HIPPED = range(4)
def lidar_at(x, z):
    e, n = x + E0, N0 - z
    side = SRC.LIDAR_M
    tile = mnh_tiles.get((int(e // side) * side, int(n // side) * side))
    if tile is None: return None
    c, r = int(e % side), side - 1 - int(n % side)
    v = tile[r * side + c]
    return v if v > -1000 else None
def roof_shape(outline):
    ring = [(p[0], p[1]) for p in outline]
    longest, axis = 0.0, (1.0, 0.0)
    for a, b in zip(ring, ring[1:] + ring[:1]):
        d = math.dist(a, b)
        if d > longest: longest, axis = d, ((b[0] - a[0]) / d, (b[1] - a[1]) / d)
    across = (-axis[1], axis[0])
    us, vs = [p[0] * axis[0] + p[1] * axis[1] for p in ring], [p[0] * across[0] + p[1] * across[1] for p in ring]
    hu, hv = (max(us) - min(us)) / 2, (max(vs) - min(vs)) / 2
    cu, cv = (max(us) + min(us)) / 2, (max(vs) + min(vs)) / 2
    if hu < hv: axis, across, hu, hv, cu, cv = across, axis, hv, hu, cv, cu             # u: the way the ridge runs
    if hv < 2.0: return None
    closed = ring + [ring[0]]
    xs, zs = [p[0] for p in ring], [p[1] for p in ring]
    samples = []
    for gx in range(int(min(xs)), int(max(xs)) + 1):
        for gz in range(int(min(zs)), int(max(zs)) + 1):
            x, z = gx + 0.5, gz + 0.5
            if not inside([closed], x, z) or min(to_segment(x, z, a, b)[0] for a, b in zip(closed, closed[1:])) < 0.5: continue
            h = lidar_at(x, z)
            if h is None: return None
            samples.append((x * axis[0] + z * axis[1] - cu, x * across[0] + z * across[1] - cv, h))
    if len(samples) < 25: return None
    def misfit(feature):
        """How far the heights are from falling evenly with `feature` (from the ridge): RMS, and the slope."""
        fs, hs = [feature(u, v) for u, v, _ in samples], [h for _, _, h in samples]
        mf, mh = sum(fs) / len(fs), sum(hs) / len(hs)
        sff = sum((f - mf) ** 2 for f in fs)
        slope = sum((f - mf) * (h - mh) for f, h in zip(fs, hs)) / sff if sff > 1e-6 else 0.0
        return math.sqrt(sum((h - mh - slope * (f - mf)) ** 2 for f, h in zip(fs, hs)) / len(fs)), -slope
    heights = sorted(h for _, _, h in samples)
    if heights[len(heights) * 9 // 10] - heights[len(heights) // 10] < 0.7: return FLAT_ROOF
    fits = {ALONG: misfit(lambda u, v: abs(v)), ACROSS: misfit(lambda u, v: abs(u)),
            HIPPED: misfit(lambda u, v: max(abs(v), abs(u) - (hu - hv)))}
    best = min(fits, key=lambda k: fits[k][0])
    # One slope, from one wall to the other: a lean-to.
    if min(misfit(lambda u, v: v)[0], misfit(lambda u, v: u)[0]) < 0.8 * fits[best][0]: return None
    if best == ACROSS and fits[ACROSS][0] > 0.8 * fits[ALONG][0]: best = ALONG
    if best == HIPPED and fits[HIPPED][0] > 0.85 * fits[ALONG][0]: best = ALONG
    return best if fits[best][1] > 0.2 else None
shapes = [-1] * len(buildings)
if mnh_tiles:
    for n, (_, _, outline) in enumerate(buildings):
        cx, cz = sum(p[0] for p in outline) / len(outline), sum(p[1] for p in outline) / len(outline)
        if route_distance(cx, cz, 3)[0] > LIDAR_NEAR: continue
        shape = roof_shape(outline)
        if shape is not None: shapes[n] = shape
    print(f"roofs: {sum(1 for s in shapes if s >= 0)} shaped by the LiDAR near the road "
          f"({', '.join(f'{sum(1 for s in shapes if s == k)} {name}' for k, name in ((FLAT_ROOF, 'flat'), (ALONG, 'the long way'), (ACROSS, 'across'), (HIPPED, 'hipped')))})")
# None on the road itself; they stand closer to a path than to a road.
def clear_of_trees(x, z):
    d, k = route_distance(x, z)
    if k >= 0 and bridge_at[k] is not None: return d > HALF[surface[k]] + DECK_BEYOND + 1.5      # the deck, and its parapet
    return k < 0 or d > HALF[surface[k]] + 1.2
trees = [t for t in trees if clear_of_trees(t[0], t[1])]
# A hedge knows nothing of the trees that grow in it: the surface model says their tops, and a "bush" of 14 m stood under
# the planes of an avenue. A hedge too tall to be one is a row of trees, where none stands already; a bush taller than
# undergrowth goes where it is under a tree or against its leaves. The game does the same as it reads a route
# (crates/world, tidy.rs, `bushes`), a few centimetres less strictly.
HEDGE_MOST, UNDERGROWTH = 5.0, 3.0
def crown_of(height, kind):
    """How far around its middle a tree's leaves go, about as the game draws them."""
    if kind == HEDGE: return min(max(0.45 * height, 1.2), 3.2)
    if kind == FRUIT_TREE: return 1.7
    if kind == OLIVE_TREE: return 0.5 * height
    if kind == PINE: return min(max(0.42 * height, 2.2), 5.5)
    if kind == CONIFER: return min(max(0.2 * height, 1.6), 4.5)
    return min(max(0.3 * height, 2.0), 6.5)
def bushes_and_trees(trees):
    crowns = Hash(25.0)
    def clear(x, z, own): return not any(math.dist((x, z), (ox, oz)) < leaves + own + 0.05 for ox, oz, leaves in crowns.near(x, z))
    for x, z, h, kind in trees:
        if kind != HEDGE: crowns.add(x, z, (x, z, crown_of(h, kind)))
    stand = []
    for x, z, h, kind in trees:
        if kind == HEDGE and h > HEDGE_MOST:
            kind = BROADLEAF
            leaves = crown_of(h, kind)
            if not clear(x, z, leaves * 0.5): continue
            crowns.add(x, z, (x, z, leaves))
        stand.append((x, z, h, kind))
    return [t for t in stand if t[3] != HEDGE or t[2] <= UNDERGROWTH or clear(t[0], t[1], crown_of(t[2], HEDGE))]
before = len(trees)
trees = bushes_and_trees(trees)
print(f"hedges: {before - len(trees)} bushes left out under trees or against them")
if len(trees) > TREES:
    # A long route through woods and groves has more trees than a game can draw: all of the first rows along
    # the road, and of the others as many as there is room for.
    first = [distance_class(t[0], t[1]) < 80 for t in trees]
    share = max(0.0, TREES - sum(first)) / (len(trees) - sum(first))
    planted = len(trees)
    trees = [t for t, near in zip(trees, first) if near or random.random() < share]
    print(f"trees: {planted} is too many, {len(trees)} kept")
print(f"trees: {len(trees)} ({forest_trees} in woods and scrub, {hedge_trees} in hedges, {lone} standing alone)")
cypresses = 0
for ring in cemeteries:
    cx, cz = middle_of(ring)
    if distance_class(cx, cz) > 900: continue
    die = random.Random(int(cx * 10) * 7919 + int(cz * 10))
    clockwise = sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(ring, ring[1:])) < 0
    for a, b in zip(ring, ring[1:]):
        d = math.dist(a, b)
        if d < 6: continue
        ux, uz = (b[0] - a[0]) / d, (b[1] - a[1]) / d
        nx_, nz_ = (-uz, ux) if not clockwise else (uz, -ux)               # into the cemetery
        for k in range(int(d // 14)):
            t = (k + 0.5) * d / int(d // 14)
            x, z = a[0] + ux * t + nx_ * 1.8, a[1] + uz * t + nz_ * 1.8
            if inside([ring], x, z):
                trees.append((x, z, 7.0 + 4.0 * die.random(), CONIFER)); cypresses += 1
print(f"cemeteries: {cypresses} cypresses along their walls")

# ---------------------------------------------------------------- the other roads, the streams, what stands out
def over_the_cutting(piece):
    """A motorway's piece, in parts: on the ground, or on a deck over a cutting the route goes under (with its
    heights: its level over the cutting's floor, the ground as it was where the cutting's sides meet it). Parts
    share their ends; one too short to be drawn on its own goes with the deck beside it."""
    flat = [p[:2] for p in piece]
    dense = densify(flat, 4.0) if len(flat) > 1 else flat
    marks = [route_distance(x, z) for x, z in dense]
    over = [k in level_at and d < CUT_BLEND + 3.0 for d, k in marks]
    if not any(over): return [(piece, None)]
    def height(at):
        (x, z), (d, k) = dense[at], marks[at]
        if k not in level_at: return sample(MNT, x, z)
        w = min(max((d - CUT_FLAT) / (CUT_BLEND + 3.0 - CUT_FLAT), 0.0), 1.0)
        w = w * w * (3 - 2 * w)
        return level_at[k] * (1 - w) + sample(MNT, x, z) * w
    runs, i = [], 0
    while i < len(dense):
        j = i
        while j < len(dense) and over[j] == over[i]: j += 1
        runs.append([i, j, over[i]])
        i = j
    for r, run in enumerate(runs):
        length = sum(math.dist(dense[q], dense[q + 1]) for q in range(run[0], run[1] - 1)) + 4.0
        if not run[2] and length < 8.0 and (r > 0 or r + 1 < len(runs)): run[2] = True
    parts = []
    for i, j, deck in runs:
        if parts and parts[-1][2] == deck: parts[-1][1] = j
        else: parts.append([i, j, deck])
    out = []
    for i, j, deck in parts:
        a, b = max(i - 1, 0), min(j + 1, len(dense))          # each part shares its ends with the next
        points = [(x, z, None) for x, z in dense[a:b]]
        out.append((points, [height(q) for q in range(a, b)] if deck else None))
    return out

roads, dropped = [], 0
ridden = set(along_road)
def along_the_route(x, z):
    """How far the route's line is from (x, z), and which way it runs there."""
    d, k = route_distance(x, z, 2)
    if k < 0: return math.inf, (1.0, 0.0)
    (ax, az), (bx, bz) = pts[wrap(k - 1)], pts[wrap(k + 1)]
    length = math.hypot(bx - ax, bz - az) or 1.0
    return d, ((bx - ax) / length, (bz - az) / length)
for n, road in enumerate(roads_known):
    kind = road["kind"]
    if kind is None or road["above"] < 0: continue                      # what goes through a tunnel is not seen
    # A track of stones as wide as the route's road of stones, one of earth as its track: where they meet, one road.
    width = float(road["width"] or (2 * HALF[GRAVEL] if kind == 2 and road["surface"] == GRAVEL else {0: 5.0, 1: 8.0, 2: 3.0, 3: 1.2}[kind]))
    own = road["above"] > 0 and all(p[2] is not None for p in road["points"])     # a bridge: its own heights, not the ground's
    # Every four metres, with its height: is the road under the route there?
    dense = [road["points"][0]]
    for a, b in zip(road["points"], road["points"][1:]):
        k = max(1, int(math.ceil(math.dist(a[:2], b[:2]) / 4.0)))
        dense += [tuple(None if a[c] is None or b[c] is None else a[c] + (b[c] - a[c]) * q / k for c in range(3)) for q in range(1, k + 1)]
    off = [route_distance(p[0], p[1])[0] for p in dense]
    # Where the route goes through a tunnel the data do not say, the way it is (on the ground in the data) runs
    # through it too: it is the route there, not a way over the hill.
    if unsaid_tube and not own:
        for q, p in enumerate(dense):
            d, k = route_distance(p[0], p[1], ground=False)
            if k in unsaid_tube and tube[k] and d < 6.5: off[q] = min(off[q], d)
    under = [d < 6.5 for d in off]
    # A piece of the route's own road, however short: it is drawn already; its bridge too, but for what goes on
    # beyond the start or the end of a road that has ends, which is drawn (at the deck's level there).
    beyond = own and not closed and n in (along_road[0], along_road[-1]) and not all(under)
    if (all(under) and not own) or (own and n in ridden and sum(under) * 2 >= len(under) and not beyond):
        dropped += 1; continue
    # Where it runs along the route for more than a crossing takes, it is the route: only the rest is drawn.
    pieces, i = [], 0
    while i < len(dense):
        j = i
        while j < len(dense) and under[j] == under[i]: j += 1
        if under[i] and j - i >= 6: pieces.append(None)
        elif pieces and pieces[-1] is not None: pieces[-1] = (pieces[-1][0], j)
        else: pieces.append((i, j))
        i = j
    def towards_the_road(at, way):
        """The points of a cut stretch, from its end `at` on, that bring a side road down to the route's road:
        as long as they come closer, until one is on the asphalt. None for a road that only runs beside it."""
        found, q = [], at
        while 0 <= q < len(dense) and under[q] and len(found) < 10 and (not found or off[q] < off[found[-1]]):
            found.append(q)
            if off[q] < 1.0: return found
            q += way
        return None
    kept = []
    for piece in pieces:
        if piece is None: continue
        i, j = piece
        before = towards_the_road(i - 1, -1) if i > 0 else None
        after = towards_the_road(j, 1) if j < len(dense) else None
        kept.append([dense[q] for q in reversed(before or [])] + dense[i:j] + [dense[q] for q in after or []])
    if len(kept) == 1 and len(pieces) == 1: kept = [road["points"]]             # untouched: as it was given
    if len(kept) < len(pieces): dropped += 1
    kept = [(piece, [p[2] for p in piece] if own else None) for piece in kept]
    if beyond:
        # Its deck meets the route's where the route starts or ends on it.
        def met(piece, heights):
            ends = [(math.dist(piece[e][:2], pts[k]), e, k) for e in (0, -1) for k in (0, count_pts - 1)]
            _, e, k = min(ends)
            return [h + ys[k] - heights[e] for h in heights]
        kept = [(piece, met(piece, heights) if heights else None) for piece, heights in kept]
    if road.get("through") and level_at and not own: kept = [part for piece, _ in kept for part in over_the_cutting(piece)]
    for piece, own_heights in kept:
        if len(piece) < 2 or sum(math.dist(a[:2], b[:2]) for a, b in zip(piece, piece[1:])) < 8.0: continue
        if not own_heights and kind < 2 and only_beside(piece, along_the_route):
            dropped += 1
            continue
        way = {"kind": kind, "width": width, "points": [[round(p[0], 1), round(p[1], 1)] for p in piece]}
        if own_heights: way["heights"] = [round(h - BASE, 2) for h in own_heights]
        # What it is made of, where that is not what its kind says (a road asphalt, a track earth, a path a path): a
        # game draws it as the route's road made of the same. Games up to 0.41 draw it by its kind.
        if road["surface"] != {0: PAVED, 1: PAVED, 2: TRACK, 3: PATH}[kind]: way["surface"] = road["surface"]
        # A car park's aisle: drawn as its asphalt, nothing beside it (games up to 0.74 draw it as a road).
        aisle = kind == 0 and not own and an_aisle(piece)
        if aisle: way["parking"] = True
        if kind < 2:
            # What is known of a road, and only that: a game takes the rest as it always did.
            if road["lanes"]: way["lanes"] = int(road["lanes"])
            if road["oneway"]: way["oneway"] = road["oneway"]
            if road["street"] and not aisle: way["street"] = True
            if road["foot"]: way["foot"] = True
            if road.get("speed"): way["speed"] = int(road["speed"])
        roads.append(way)
# A short piece of road that comes into an aisle is the car park's entrance: an aisle too.
ENTRANCE_M = 25.0
aisle_ends = [p for w in roads if w.get("parking") for p in (w["points"][0], w["points"][-1])]
for way in roads:
    if way["kind"] != 0 or way.get("parking") or way.get("heights") or not aisle_ends: continue
    ends = (way["points"][0], way["points"][-1])
    if sum(math.dist(a, b) for a, b in zip(way["points"], way["points"][1:])) < ENTRANCE_M and \
       any(math.dist(e, a) < 1.0 for e in ends for a in aisle_ends):
        way["parking"] = True
        way.pop("street", None)
def beside_the_road(points, half):
    """A stream that runs on the route's road, wider than the real one, is moved to its edge, on the side it
    comes from; one that crosses does it once, straight across. Under a bridge it is left alone."""
    if not any(route_distance(x, z, 2)[0] < 50.0 for x, z in densify(points, 20.0)): return points, 0
    clear = ROAD_HALF + SHOULDER + 0.6 + half
    dense = densify(points, 3.0)
    marks = [off_the_line(x, z) for x, z in dense]
    on_road = [m[1] >= 0 and m[0] < clear and bridge_at[m[1]] is None for m in marks]
    out, moved, i = [], 0, 0
    while i < len(dense):
        j = i
        while j < len(dense) and on_road[j]: j += 1
        if j == i:
            out.append(dense[i]); i += 1; continue
        # Points i to j - 1 are on the road: which side the stream comes from, which side it leaves by.
        before = marks[i - 1][4] if i > 0 else None
        after = marks[j][4] if j < len(dense) else None
        first, last = before or after or marks[i][4], after or before or marks[i][4]
        for q in range(i, j):
            d, _, ux, uz, own = marks[q]
            side = first if q < (i + j) / 2 else last
            way = 1.0 if own == side else -1.0
            out.append((dense[q][0] + ux * way * (clear - way * d), dense[q][1] + uz * way * (clear - way * d)))
        moved += j - i
        i = j
    kept = [out[0]]
    for point in out[1:]:
        if math.dist(kept[-1], point) > 0.5: kept.append(point)
    return kept, moved
streams_moved = 0
for points, width in SRC.streams():
    points, moved = beside_the_road(points, width / 2)
    streams_moved += 1 if moved else 0
    if len(points) > 1:
        roads.append({"kind": 4, "width": width, "points": [[round(x, 1), round(z, 1)] for x, z in points]})
# ---------------------------------------------------------------- the railways
def bed_half(tracks): return 1.7 + (tracks - 1) * 2.0          # half the width of a railway's ballast (crates/world)
railways = []
for n, rail in enumerate(railways_known):
    if not any(SRC.on_the_grid(p[0], p[1]) for p in rail["points"]): continue
    piece = {"points": [[round(p[0], 1), round(p[1], 1)] for p in rail["points"]]}
    if rail["tracks"] > 1: piece["tracks"] = rail["tracks"]
    if rail["electric"]: piece["electric"] = True
    if rail["narrow"]: piece["narrow"] = True
    if rail["above"] > 0 and all(p[2] is not None for p in rail["points"]): piece["heights"] = [round(p[2] - BASE, 2) for p in rail["points"]]
    elif n in rails_over:
        # Over the route on a deck where the route goes under it, on the ground on either side.
        parts = over_the_cutting(rail["points"])
        if len(parts) > 1 or parts[0][1] is not None:
            for points, deck in parts:
                if len(points) < 2: continue
                part = {**piece, "points": [[round(p[0], 1), round(p[1], 1)] for p in points]}
                if deck: part["heights"] = [round(h - BASE, 2) for h in deck]
                railways.append(part)
            continue
    railways.append(piece)
print(f"railways: {len(railways)} pieces, {sum(math.dist(a, b) for r in railways for a, b in zip(r['points'], r['points'][1:])) / 1000:.1f} km "
      f"({sum(1 for r in railways if 'heights' in r)} on a bridge, from {rail_decks} with a deck)")
print(f"roads: {sum(1 for r in roads if r['kind'] < 4)} drawn ({sum(1 for r in roads if 'heights' in r)} on a bridge, from {side_decks} pieces with a deck), {dropped} cut where the route runs, {sum(1 for r in roads if r['kind'] == 4)} streams ({streams_moved} moved off the road)")

# ---------------------------------------------------------------- what OpenStreetMap adds to the mapping agencies
# War memorials, wash houses and mountain passes in both countries; in France the pools of gardens, which the BD
# TOPO does not have, and in Spain the walls. Fetched once into the cache, for the track's surroundings. When
# OpenStreetMap does not answer, the route goes without them, and the next import asks again.
EXTRAS_PATH = f"{cache}/osm-extras.json"
def osm_extras():
    if not os.path.exists(EXTRAS_PATH):
        lat_pad = 400 / 111_000
        lon_pad = lat_pad / math.cos(math.radians(sum(lats) / len(lats)))
        around = [round(min(lons) - lon_pad, 4), round(min(lats) - lat_pad, 4), round(max(lons) + lon_pad, 4), round(max(lats) + lat_pad, 4)]
        whats = ['nwr["historic"="memorial"]', 'nwr["amenity"="lavoir"]', 'node["mountain_pass"="yes"]', 'node["natural"="saddle"]["name"]',
                 'way["leisure"="swimming_pool"]' if SRC.code == "fr" else 'way["barrier"~"^(wall|retaining_wall)$"]']
        try: data = overpass(whats, around, must=False)
        except Exception as e:
            print(f"OpenStreetMap does not answer ({e}): no memorials, wash houses, passes, pools nor walls from it this time")
            return None
        open(EXTRAS_PATH, "wb").write(data)
        print(f"fetched OpenStreetMap's memorials, wash houses, passes, pools and walls: {len(json.loads(data)['elements'])} elements")
    return json.load(open(EXTRAS_PATH))["elements"]
extras = osm_extras() or []
# What OpenStreetMap paints on the road and sets beside it: the crossings, the speed tables and humps; the bus
# stops, the fire hydrants, the post boxes; and the kilometre markers of the roads (which Spain's data lack).
# Fetched once into the cache as the extras are; when OpenStreetMap does not answer, the route goes without them.
MARKINGS_PATH = f"{cache}/osm-markings.json"
def osm_markings():
    if not os.path.exists(MARKINGS_PATH):
        lat_pad = 400 / 111_000
        lon_pad = lat_pad / math.cos(math.radians(sum(lats) / len(lats)))
        around = [round(min(lons) - lon_pad, 4), round(min(lats) - lat_pad, 4), round(max(lons) + lon_pad, 4), round(max(lats) + lat_pad, 4)]
        whats = ['node["highway"~"^(crossing|milestone|bus_stop)$"]', 'node["traffic_calming"~"^(table|hump|bump|cushion)$"]',
                 'node["emergency"="fire_hydrant"]', 'node["amenity"="post_box"]']
        try: data = overpass(whats, around, must=False)
        except Exception as e:
            print(f"OpenStreetMap does not answer ({e}): no crossings, humps, bus stops, hydrants, post boxes nor markers from it this time")
            return None
        open(MARKINGS_PATH, "wb").write(data)
        print(f"fetched OpenStreetMap's crossings, humps, bus stops, hydrants, post boxes and markers: {len(json.loads(data)['elements'])} elements")
    return json.load(open(MARKINGS_PATH))["elements"]
marked = osm_markings() or []
osm_used = car_parks_from_osm                           # whether the route has something of these
def element_line(e): return [local(*SRC.project(p["lat"], p["lon"])) for p in e.get("geometry") or ()]
def element_at(e):
    """Where an element of OpenStreetMap is, in the route's metres: a node, or the middle of a way."""
    if "lat" in e: return local(*SRC.project(e["lat"], e["lon"]))
    points = element_line(e)
    return (sum(x for x, _ in points) / len(points), sum(z for _, z in points) / len(points)) if points else None

# The campsites within CAMPS_NEAR of the route: their outlines, which the game fills with tents, caravans and
# mobile homes. The BD TOPO's in France; in Spain OpenStreetMap's, fetched once into the cache as its extras are.
CAMPS_NEAR, CAMPS_PATH = 300.0, f"{cache}/osm-camps.json"
def osm_camps():
    if SRC.code == "fr": return []
    if not os.path.exists(CAMPS_PATH):
        lat_pad = 400 / 111_000
        lon_pad = lat_pad / math.cos(math.radians(sum(lats) / len(lats)))
        around = [round(min(lons) - lon_pad, 4), round(min(lats) - lat_pad, 4), round(max(lons) + lon_pad, 4), round(max(lats) + lat_pad, 4)]
        try: data = overpass(['nwr["tourism"~"^(camp_site|caravan_site)$"]'], around, must=False)
        except Exception as e:
            print(f"OpenStreetMap does not answer ({e}): no campsites this time")
            return []
        open(CAMPS_PATH, "wb").write(data)
    rings = []
    for e in json.load(open(CAMPS_PATH))["elements"]:
        if e.get("type") == "way": rings.append(element_line(e))
        elif e.get("type") == "relation":
            rings += [[local(*SRC.project(p["lat"], p["lon"])) for p in m.get("geometry") or ()]
                      for m in e.get("members", []) if m.get("role") == "outer"]
    return [ring for ring in rings if len(ring) > 3 and math.dist(ring[0], ring[-1]) < 1.0]
def polygon_area(ring): return abs(sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(ring, ring[1:]))) / 2
campsites = [ring for ring in list(SRC.campsites()) + osm_camps()
             if polygon_area(ring) >= 400.0 and any(route_distance(x, z, 13)[0] <= CAMPS_NEAR for x, z in densify(ring, 20.0))]
print(f"campsites: {len(campsites)} near the route")

# The route's bridges: their names, and whether each is of masonry arches. What OpenStreetMap says of a bridge (in
# Spain its road says it, `bridge_said`; in France its bridges are fetched once into the cache, as its extras are, and
# when it does not answer the route goes without and the next import asks again), or its name (a footbridge is a light
# one, a viaduct of stone); else, a bridge of a lane or a path (as the BD TOPO counts importance, 5 or 6), or of stones
# or earth, 12 m long and 3 m over what it crosses at least, is an old one, of stone: a modern one carries a road.
BRIDGES_PATH = f"{cache}/osm-bridges.json"
def osm_bridges():
    if SRC.code != "fr" or not bridges: return []
    if not os.path.exists(BRIDGES_PATH):
        lat_pad = 100 / 111_000
        lon_pad = lat_pad / math.cos(math.radians(sum(lats) / len(lats)))
        around = [round(min(lons) - lon_pad, 4), round(min(lats) - lat_pad, 4), round(max(lons) + lon_pad, 4), round(max(lats) + lat_pad, 4)]
        try: data = overpass(['way["bridge"]["highway"]'], around, must=False)
        except Exception as e:
            print(f"OpenStreetMap does not answer ({e}): no bridges' names this time")
            return []
        open(BRIDGES_PATH, "wb").write(data)
    found = [(element_line(e), bridge_said(e["tags"])) for e in json.load(open(BRIDGES_PATH))["elements"]
             if e.get("type") == "way" and "tags" in e]
    return [(line, said) for line, said in found if line and (said["name"] or said["arches"] is not None)]
known_bridges = osm_bridges()
def bridge_of(at):
    """A bridge of the route along its points `at`: its name, whether it is of masonry arches, how high its deck
    stands over the ground at most, metres."""
    roads_on = [along_road[i] for i in at if along_road[i] is not None]
    road = roads_known[max(set(roads_on), key=roads_on.count)] if roads_on else None
    said = dict((road or {}).get("bridge") or {"name": None, "arches": None})
    on = set(at)
    for line, osm in known_bridges:
        marks = [route_distance(x, z) for x, z in line]
        if 2 * sum(1 for d, k in marks if k in on and d < 8.0) >= len(marks):
            said = {"name": osm["name"] or said["name"], "arches": osm["arches"] if osm["arches"] is not None else said["arches"]}
    high = max(bridge_at[i] - sample(MNT, *pts[i]) for i in at)
    arches = said["arches"]
    if arches is None and said["name"]:
        # A footbridge is a light one; a viaduct, of stone.
        if re.search(r"\b(passerelle|pasarela|footbridge)\b", said["name"], re.I): arches = False
        elif re.search(r"\bviadu(c|cte|cto|kt)\b", said["name"], re.I): arches = True
    if arches is None:
        arches = (road is not None and (road.get("importance", 6) >= 5 or road["surface"] != PAVED)
                  and (len(at) - 1) * step >= 12.0 and high >= 3.0)
    return said["name"], arches, high

# ---------------------------------------------------------------- pools
# Outdoor pools (the Catastro's, the BD TOPO's public ones, OpenStreetMap's in French gardens) near the route,
# moved back from the road as a house is; one the agency and OpenStreetMap both have is kept once.
POOLS_NEAR = 400.0
pools = []
osm_pools = [element_line(e) for e in extras if e["type"] == "way" and e.get("tags", {}).get("leisure") == "swimming_pool"
             and e["tags"].get("indoor") != "yes" and e["tags"].get("covered") != "yes" and e["tags"].get("location") not in ("indoor", "roof", "rooftop")]
for outline in [(p, False) for p in SRC.pools()] + [(p, True) for p in osm_pools]:
    outline, from_osm = outline
    if len(outline) < 3: continue
    if outline[0] != outline[-1]: outline = outline + [outline[0]]
    if not 6 <= area_of(outline) <= 2500: continue
    cx, cz = middle_of(outline)
    if not SRC.on_the_grid(cx, cz) or off_the_line(cx, cz, 17)[0] > POOLS_NEAR: continue
    outline, _ = off_the_road(outline)
    if outline is None or any(math.dist(middle_of(outline), middle_of(p + [p[0]])) < 3.0 for p in pools): continue
    pools.append([[round(x, 1), round(z, 1)] for x, z in outline[:-1]])
    osm_used |= from_osm
print(f"pools: {len(pools)} near the route")


# ---------------------------------------------------------------- walls
# Walls near the route (the BD TOPO's in France, OpenStreetMap's in Spain), and those that hold the ground up.
# Never across the route's road: a wall is cut where it would stand on its carriageway (the game keeps it off the
# pavements and the verges, and off the other ways).
WALLS_NEAR = 400.0
walls = []
# In Catalonia, the ICGC's walls where its topography is read, rather than OpenStreetMap's.
osm_walls = [(element_line(e), e["tags"]["barrier"] == "retaining_wall") for e in extras
             if e["type"] == "way" and e.get("tags", {}).get("barrier") in ("wall", "retaining_wall")
             and not (SRC.code == "es" and any(kind in ("wall", "retaining") for kind, _ in SRC.topography()))]
def on_carriageway(x, z):
    d, k = route_distance(x, z)
    return k >= 0 and d < HALF[surface[k]] + 0.3
def straightened(points):
    """The points a line needs: those where it turns."""
    kept = [points[0]]
    for i in range(1, len(points) - 1):
        if to_segment(points[i][0], points[i][1], kept[-1], points[i + 1])[0] > 0.05: kept.append(points[i])
    return kept + [points[-1]]
for points, retaining, from_osm, ruin in ([(p, r, False, False) for p, r in SRC.walls()] + [(p, r, True, False) for p, r in osm_walls]
                                          + [(p, False, False, True) for p in SRC.ruins()]):
    if len(points) < 2: continue
    dense = densify(points, 2.0)
    if not any(SRC.on_the_grid(x, z) and route_distance(x, z, 17)[0] < WALLS_NEAR for x, z in dense[::10] + dense[-1:]): continue
    piece = []
    for spot in dense + [None]:
        if spot is not None and SRC.on_the_grid(*spot) and not on_carriageway(*spot):
            piece.append(spot); continue
        if len(piece) > 1 and math.dist(piece[0], piece[-1]) >= 2.0:
            wall = {"points": [[round(x, 1), round(z, 1)] for x, z in straightened(piece)]}
            if retaining: wall["retaining"] = True
            if ruin: wall["ruin"] = True
            walls.append(wall)
            osm_used |= from_osm
        piece = []
print(f"walls: {len(walls)} pieces, {sum(math.dist(a, b) for w in walls for a, b in zip(w['points'], w['points'][1:])) / 1000:.1f} km, "
      f"{sum(1 for w in walls if w.get('retaining'))} holding the ground up, {sum(1 for w in walls if w.get('ruin'))} of ruins")

# ---------------------------------------------------------------- what is built at the water
# The quays, pontoons, groynes, jetties, slipways and weirs near the route (the BD TOPO's; in Spain
# OpenStreetMap's, fetched once into the cache: when it does not answer, the route goes without), cut where they
# would stand on the route's carriageway.
WORKS_NEAR = 300.0
WATER_PATH = f"{cache}/osm-water.json"
def osm_waterworks():
    if SRC.code != "es": return []
    if not os.path.exists(WATER_PATH):
        lat_pad = 400 / 111_000
        lon_pad = lat_pad / math.cos(math.radians(sum(lats) / len(lats)))
        around = [round(min(lons) - lon_pad, 4), round(min(lats) - lat_pad, 4), round(max(lons) + lon_pad, 4), round(max(lats) + lat_pad, 4)]
        whats = ['way["man_made"~"^(pier|groyne|breakwater)$"]', 'way["waterway"~"^(weir|dam)$"]']
        try: data = overpass(whats, around, must=False)
        except Exception as e:
            print(f"OpenStreetMap does not answer ({e}): no piers, breakwaters nor weirs from it this time")
            return []
        open(WATER_PATH, "wb").write(data)
        print(f"fetched OpenStreetMap's piers, breakwaters and weirs: {len(json.loads(data)['elements'])} elements")
    works = []
    for e in json.load(open(WATER_PATH))["elements"]:
        tags = e.get("tags", {})
        if e["type"] != "way" or tags.get("area") == "yes": continue
        if tags.get("waterway") in ("weir", "dam"): kind = "weir"
        elif tags.get("man_made") == "pier": kind = "pontoon" if tags.get("floating") == "yes" else "jetty"
        else: kind = "jetty"                              # the Mediterranean's groynes and breakwaters are of rocks
        works.append((kind, element_line(e)))
    return works
waterworks = []
for kind, points in list(SRC.waterworks()) + osm_waterworks():
    if len(points) < 2: continue
    dense = densify(points, 1.0)
    if not any(SRC.on_the_grid(x, z) and route_distance(x, z, 17)[0] < WORKS_NEAR for x, z in dense[::10] + dense[-1:]): continue
    piece = []
    for spot in dense + [None]:
        if spot is not None and SRC.on_the_grid(*spot) and not on_carriageway(*spot):
            piece.append(spot); continue
        if len(piece) > 1 and math.dist(piece[0], piece[-1]) >= 1.5:
            waterworks.append({"kind": kind, "points": [[round(x, 1), round(z, 1)] for x, z in straightened(piece)]})
            osm_used |= SRC.code == "es"
        piece = []
print(f"waterworks: {sorted((k, sum(1 for w in waterworks if w['kind'] == k)) for k in set(w['kind'] for w in waterworks))}")

# ---------------------------------------------------------------- fences
# OpenStreetMap's fences within 150 m of the route (fetched once into the cache: when it does not answer, the route
# goes without), as their kind says (wire where it says nothing), cut where they would stand on the route's
# carriageway.
FENCES_NEAR = 150.0
FENCES_PATH = f"{cache}/osm-fences.json"
FENCE_KINDS = {"wood": "rails", "split_rail": "rails", "rails": "rails", "pickets": "pickets", "palisade": "pickets",
               "metal": "railing", "railing": "railing", "bars": "railing", "metal_bars": "railing", "panel": "panel",
               "board": "panel", "hoarding": "panel", "concrete": "panel"}
def osm_fences():
    if not os.path.exists(FENCES_PATH):
        lat_pad = 400 / 111_000
        lon_pad = lat_pad / math.cos(math.radians(sum(lats) / len(lats)))
        around = [round(min(lons) - lon_pad, 4), round(min(lats) - lat_pad, 4), round(max(lons) + lon_pad, 4), round(max(lats) + lat_pad, 4)]
        try: data = overpass(['way["barrier"="fence"]'], around, must=False)
        except Exception as e:
            print(f"OpenStreetMap does not answer ({e}): no fences from it this time")
            return []
        open(FENCES_PATH, "wb").write(data)
        print(f"fetched OpenStreetMap's fences: {len(json.loads(data)['elements'])} elements")
    return [(FENCE_KINDS.get(e.get("tags", {}).get("fence_type")), element_line(e))
            for e in json.load(open(FENCES_PATH))["elements"] if e["type"] == "way"]
fences = []
for kind, points, from_osm in [(k, p, True) for k, p in osm_fences()] + [(None, p, False) for p in SRC.fences()]:
    if len(points) < 2: continue
    dense = densify(points, 2.0)
    if not any(SRC.on_the_grid(x, z) and route_distance(x, z, 17)[0] < FENCES_NEAR for x, z in dense[::10] + dense[-1:]): continue
    piece = []
    for spot in dense + [None]:
        if spot is not None and SRC.on_the_grid(*spot) and not on_carriageway(*spot):
            piece.append(spot); continue
        if len(piece) > 1 and math.dist(piece[0], piece[-1]) >= 2.0:
            fence = {"points": [[round(x, 1), round(z, 1)] for x, z in straightened(piece)]}
            if kind: fence["kind"] = kind
            fences.append(fence)
            osm_used |= from_osm
        piece = []
print(f"fences: {len(fences)} pieces, {sum(math.dist(a, b) for f in fences for a, b in zip(f['points'], f['points'][1:])) / 1000:.1f} km")

# ---------------------------------------------------------------- tennis courts and football pitches
# Those near the route (the BD TOPO's), as their outlines; none the route's road runs through.
PITCHES_NEAR = 300.0
pitches = []
for kind, outline in SRC.pitches():
    if outline[0] != outline[-1]: outline = outline + [outline[0]]
    if not 150 <= area_of(outline) <= 15000: continue
    cx, cz = middle_of(outline)
    if not SRC.on_the_grid(cx, cz) or off_the_line(cx, cz, 13)[0] > PITCHES_NEAR: continue
    if any(on_carriageway(x, z) for x, z in densify(outline, 2.0)): continue
    pitches.append({"kind": kind, "points": [[round(x, 1), round(z, 1)] for x, z in outline[:-1]]})
print(f"pitches: {sorted((k, sum(1 for p in pitches if p['kind'] == k)) for k in set(p['kind'] for p in pitches))}")

# ---------------------------------------------------------------- trees keep off the ways, the streams, the water and the houses
# Decided on what the file says (positions to the decimetre, the ways and the houses as they are written), so that
# the game, which checks the same when it reads a route, finds nothing left to take out. A wood knows nothing of
# the path that goes through it, nor a hedge of the pond it runs into, nor either of the houses at their edge.
def foot(height, kind):
    """How far around its middle a tree stands at the height of a rider: a trunk, or a bush down to the ground."""
    if kind == HEDGE: return min(max(0.45 * height, 1.2), 1.9)
    if kind == FRUIT_TREE: return 1.7
    if kind == OLIVE_TREE: return min(0.5 * height, 2.0)
    return 0.6
way_parts = Hash(25.0)
for rail in railways:
    if "heights" in rail: continue
    for a, b in zip(rail["points"], rail["points"][1:]):
        for x, z in densify([a, b], 12.0): way_parts.add(x, z, (a, b, bed_half(rail.get("tracks", 1)) + 1.5))
for way in roads:
    if "heights" in way: continue                    # a bridge: what stands under it stays
    reach = way["width"] / 2 + (1.0 if way["kind"] in (0, 1) else 0.6)
    for a, b in zip(way["points"], way["points"][1:]):
        for x, z in densify([a, b], 12.0): way_parts.add(x, z, (a, b, reach))
def on_a_way(x, z):
    return any(to_segment(x, z, a, b)[0] < reach + 0.05 for a, b, reach in way_parts.near(x, z))
house_parts = Hash(25.0)
for n, (_, _, ring) in enumerate(buildings):
    xs, zs = [p[0] for p in ring], [p[1] for p in ring]
    for gx in range(int(math.ceil((max(xs) - min(xs)) / 12.0)) + 1):
        for gz in range(int(math.ceil((max(zs) - min(zs)) / 12.0)) + 1):
            house_parts.add(min(min(xs) + 12.0 * gx, max(xs)), min(min(zs) + 12.0 * gz, max(zs)), n)
def in_a_house(x, z, margin):
    """Inside a building, or within `margin` of one of its walls."""
    for n in set(house_parts.near(x, z)):
        ring = buildings[n][2] + [buildings[n][2][0]]
        if inside([ring], x, z) or any(to_segment(x, z, a, b)[0] < margin for a, b in zip(ring, ring[1:])): return True
    return False
pool_parts = Hash(25.0)
for n, outline in enumerate(pools):
    for x, z in densify(outline + [outline[0]], 10.0): pool_parts.add(x, z, n)
wall_parts = Hash(25.0)
for wall in walls:
    for a, b in zip(wall["points"], wall["points"][1:]):
        for x, z in densify([a, b], 12.0): wall_parts.add(x, z, (a, b, 0.0))
WORK_HALF = {"quay": 0.4, "pontoon": 1.0, "groyne": 0.15, "jetty": 2.0, "slipway": 2.0, "weir": 0.6}
for work in waterworks:
    for a, b in zip(work["points"], work["points"][1:]):
        for x, z in densify([a, b], 12.0): wall_parts.add(x, z, (a, b, WORK_HALF[work["kind"]]))
def in_a_pool_or_a_wall(x, z, margin):
    """In a pool or within `margin` of its edge; or within `margin` of a wall or of what is built at the water."""
    for n in set(pool_parts.near(x, z)):
        ring = pools[n] + [pools[n][0]]
        if inside([ring], x, z) or any(to_segment(x, z, a, b)[0] < margin for a, b in zip(ring, ring[1:])): return True
    return any(to_segment(x, z, a, b)[0] < margin + 0.25 + half for a, b, half in wall_parts.near(x, z))
def in_water(x, z):
    """Water at a point, as the game draws the ground (crates/world, Grid::cut_corner): the cell's cover, but for
    a corner of it that its three neighbours, alike and unlike it, take. On the cut itself, either."""
    fx, fz = (x - X0) / CELL, (z - Z0) / CELL
    i, j = int(math.floor(fx)), int(math.floor(fz))
    if not (0 <= i < NX and 0 <= j < NZ): return False
    said = lambda i, j: (cover[j * NX + i], detail[j * NX + i])
    tx, tz = fx - i, fz - j
    ai, aj = i + 1 if tx >= 0.5 else i - 1, j + 1 if tz >= 0.5 else j - 1
    if 0 <= ai < NX and 0 <= aj < NZ and said(ai, aj) != said(i, j) and said(ai, aj) == said(ai, j) == said(i, aj):
        corner = min(tx, 1 - tx) + min(tz, 1 - tz)
        if corner < 0.49: return cover[aj * NX + ai] == WATER
        if corner < 0.51: return WATER in (cover[j * NX + i], cover[aj * NX + ai])
    return cover[j * NX + i] == WATER
standing, moved_back, on_ways, in_the_water, in_houses, by_pools = [], 0, 0, 0, 0, 0
for x, z, h, kind in trees:
    x, z, h = round(x, 1), round(z, 1), round(h, 1)
    d, k, ux, uz, _ = off_the_line(x, z)
    need = HALF[surface[k]] + max(1.2, 0.3 + foot(h, kind)) if k >= 0 else 0.0
    if d < need + 0.05:
        # A bush that would hang over the road: a little further back, where it is its whole width away.
        x, z = round(x + ux * (need + 0.15 - d), 1), round(z + uz * (need + 0.15 - d), 1)
        moved_back += 1
        # Where the road comes back on itself, back from one stretch is onto the other.
        if off_the_line(x, z)[0] < need + 0.05:
            on_ways += 1; continue
    if on_a_way(x, z): on_ways += 1
    elif in_water(x, z): in_the_water += 1
    elif in_a_house(x, z, foot(h, kind) + 0.05): in_houses += 1
    elif in_a_pool_or_a_wall(x, z, foot(h, kind) + 0.05): by_pools += 1
    else: standing.append((x, z, h, kind))
print(f"trees: {moved_back} moved back from the road, {on_ways} left out on a way or in a stream, {in_the_water} in the water, "
      f"{in_houses} in a house, {by_pools} in a pool or a wall; {len(standing)} stand")
trees = bushes_and_trees(standing)                     # again: some were moved back, and the cemeteries have theirs

# The species of each tree in a wood the forests' maps name, drawn by its position among the wood's shares: a
# conifer of a wood of conifers whatever the dice said where it was mixed, and the other way round. Hedges,
# orchards, olive groves and what stands alone are as they were.
tree_species, named = [], {}
for n, (x, z, h, kind) in enumerate(trees):
    species = 0
    if kind in (BROADLEAF, CONIFER, PINE):
        die = ((int(round(x * 10)) * 7919 + int(round(z * 10)) * 104729) % 1000) / 1000.0
        for kind_of_wood, share in mix_at(x, z):
            if die < share:
                species = kind_of_wood
                break
            die -= share
    if species:
        trees[n] = (x, z, h, PINE if species in SOUTHERN_PINES else CONIFER if species in NEEDLES else BROADLEAF)
        named[species] = named.get(species, 0) + 1
    tree_species.append(species)
print(f"trees of a known species: {sorted(named.items())}")

landmarks = SRC.landmarks(canopy)
wires = [[[round(x, 1), round(z, 1)] for x, z in wire] for wire in SRC.wires()]
# The voltage of each, kV (0 unknown): the game draws their pylons by it.
wire_kv = SRC.wire_kv()

# ---------------------------------------------------------------- the distribution network's lines and poles
# Its overhead lines, of medium voltage (HTA, some 20 kV) and low (BT), and their poles: Enedis's in France (the
# lines under the Licence Ouverte 2.0, the poles under the ODbL), OpenStreetMap's minor lines and poles in Spain;
# fetched once into the cache (when the source does not answer, the route goes without, and the next import asks
# again). A line near the route is written as its supports, in order (crates/world, PowerLine): a pole where the
# data have one; where a low line runs along a house, a hook on its wall (`walls`: their indices); else a pole at
# each point of a medium line, and where a low one turns; and more poles on a span longer than they stand apart.
POWER_NEAR = {"medium": 400.0, "low": 250.0}           # how near the route a line comes, to be drawn
POLE_EVERY = {"medium": 100.0, "low": 40.0}            # how far apart a line's poles stand, at most, metres
POLE_SNAP_M, WALL_SNAP_M = 3.0, 1.0                    # how near a point of a line a pole, or a wall, is its support
ENEDIS = "https://opendata.enedis.fr/api/explore/v2.1/catalog/datasets"
ENEDIS_SETS = {"medium": ("reseau-hta", "lignes-aeriennes-moyenne-tension-hta"),
               "low": ("reseau-bt", "lignes-aeriennes-basse-tension-bt"),
               "poles": ("position-geographique-des-poteaux-hta-et-bt", "position-geographique-des-poteaux-hta-et-bt")}
POWER_PATH = f"{cache}/enedis.json" if SRC.code == "fr" else f"{cache}/osm-power.json"
def power_around():
    """The rectangle the network is asked for: the track's, and 500 m around it (longitude, latitude)."""
    lat_pad = 500 / 111_000
    lon_pad = lat_pad / math.cos(math.radians(sum(lats) / len(lats)))
    return [round(min(lons) - lon_pad, 4), round(min(lats) - lat_pad, 4), round(max(lons) + lon_pad, 4), round(max(lats) + lat_pad, 4)]
def power_source():
    """The network's lines [(kind, points)], its poles [(x, z)], in the route's metres, and what to credit."""
    def at(lon, lat): return local(*SRC.project(lat, lon))
    if SRC.code != "fr":
        if not os.path.exists(POWER_PATH):
            try: data = overpass(['way["power"="minor_line"]', 'node["power"="pole"]'], power_around(), must=False)
            except Exception as e:
                print(f"OpenStreetMap does not answer ({e}): no minor power lines from it this time")
                return SRC.distribution(), [], None
            open(POWER_PATH, "wb").write(data)
            print(f"fetched OpenStreetMap's minor power lines and poles: {len(json.loads(data)['elements'])} elements")
        elements = json.load(open(POWER_PATH))["elements"]
        lines = [("medium", element_line(e)) for e in elements if e["type"] == "way"]
        poles = [at(e["lon"], e["lat"]) for e in elements if e["type"] == "node"]
        return SRC.distribution() + lines, poles, None
    if not os.path.exists(POWER_PATH):
        box = ", ".join(str(v) for v in power_around())
        got = {}
        try:
            for name, (dataset, slug) in ENEDIS_SETS.items():
                query = urllib.parse.urlencode({"where": f"in_bbox(geometry, {box})"})
                features = json.loads(get(f"{ENEDIS}/{dataset}/exports/geojson?{query}", timeout=600))["features"]
                updated = (json_of(f"https://www.data.gouv.fr/api/1/datasets/{slug}/").get("last_update") or "")[:10]
                got[name] = {"updated": updated, "geometries": [f["geometry"] for f in features if f.get("geometry")]}
        except Exception as e:
            print(f"Enedis does not answer ({e}): no distribution lines this time")
            return [], [], None
        json.dump(got, open(POWER_PATH, "w"))
        print("fetched Enedis's network: " + ", ".join(f"{k} {len(v['geometries'])}" for k, v in got.items()))
    got = json.load(open(POWER_PATH))
    lines = []
    for kind in ("medium", "low"):
        for g in got[kind]["geometries"]:
            parts = [g["coordinates"]] if g["type"] == "LineString" else g["coordinates"] if g["type"] == "MultiLineString" else []
            lines += [(kind, [at(lon, lat) for lon, lat, *_ in part]) for part in parts]
    poles = [at(*g["coordinates"][:2]) for g in got["poles"]["geometries"] if g["type"] == "Point"]
    lines_updated = max(got["medium"]["updated"], got["low"]["updated"])
    credit = (f"Enedis: lignes aériennes HTA et BT (Licence Ouverte 2.0, {lines_updated}), "
              f"poteaux (ODbL, {got['poles']['updated']})") if lines else None
    return lines, poles, credit
network, network_poles, power_credit = power_source()
pole_hash = Hash(10.0)
for x, z in network_poles:
    if SRC.on_the_grid(x, z): pole_hash.add(x, z, (x, z))
wall_hash = Hash(20.0)
for _, _, outline in buildings:
    for a, b in zip(outline, outline[1:] + outline[:1]):
        for x, z in densify([a, b], 10.0): wall_hash.add(x, z, (tuple(a), tuple(b)))
def pole_near(x, z):
    near = [p for p in pole_hash.near(x, z) if math.dist(p, (x, z)) < POLE_SNAP_M]
    return min(near, key=lambda p: math.dist(p, (x, z))) if near else None
def wall_near(x, z):
    """The point of a house's wall within WALL_SNAP_M of (x, z), a hand's breadth out of it; None."""
    best = None
    for a, b in set(wall_hash.near(x, z)):
        d, px, pz = to_segment(x, z, a, b)
        if d < WALL_SNAP_M and (best is None or d < best[0]): best = (d, px, pz, a, b)
    if best is None: return None
    _, px, pz, a, b = best
    # Out of the wall, on the side the line is.
    nx, nz = b[1] - a[1], a[0] - b[0]
    length = math.hypot(nx, nz) or 1.0
    side = 1.0 if (x - px) * nx + (z - pz) * nz >= 0 else -1.0
    return px + side * nx / length * 0.1, pz + side * nz / length * 0.1
def turns(a, b, c):
    """How much a line turns at b, radians."""
    h1, h2 = math.atan2(b[1] - a[1], b[0] - a[0]), math.atan2(c[1] - b[1], c[0] - b[0])
    return abs((h2 - h1 + math.pi) % (2 * math.pi) - math.pi)
power = []
for kind, points in network:
    pieces, piece = [], []
    for x, z in points:
        if SRC.on_the_grid(x, z): piece.append((x, z)); continue
        if len(piece) > 1: pieces.append(piece)
        piece = []
    if len(piece) > 1: pieces.append(piece)
    reach = int(POWER_NEAR[kind] // 25) + 2
    for piece in pieces:
        if not any(route_distance(x, z, reach)[0] < POWER_NEAR[kind] for x, z in densify(piece, 20.0)): continue
        supports = []                                  # (x, z, on a wall)
        for i, (x, z) in enumerate(piece):
            pole = pole_near(x, z)
            wall = wall_near(x, z) if kind == "low" and pole is None else None
            end = i in (0, len(piece) - 1)
            if pole is not None: support = (*pole, False)
            elif wall is not None: support = (*wall, True)
            elif kind == "medium" or end or turns(piece[i - 1], piece[i], piece[i + 1]) > math.radians(20): support = (x, z, False)
            else: continue
            if supports and math.dist(supports[-1][:2], support[:2]) < 1.0: continue
            supports.append(support)
        # More poles on a span longer than they stand apart (but along a wall, or where one would stand on the
        # route's road or by it: the span stays as it is).
        spaced = supports[:1]
        for a, b in zip(supports, supports[1:]):
            span = math.dist(a[:2], b[:2])
            if not (a[2] and b[2]) and span > POLE_EVERY[kind] * 1.5:
                n = math.ceil(span / POLE_EVERY[kind])
                more = [(a[0] + (b[0] - a[0]) * k / n, a[1] + (b[1] - a[1]) * k / n, False) for k in range(1, n)]
                if not any(route_distance(x, z)[0] < HALF[PAVED] + 3.0 for x, z, _ in more): spaced += more
            spaced.append(b)
        if len(spaced) < 2: continue
        line = {"kind": kind, "points": [[round(x, 1), round(z, 1)] for x, z, _ in spaced]}
        hooks = [i for i, (_, _, on) in enumerate(spaced) if on]
        if hooks: line["walls"] = hooks
        power.append(line)
        osm_used |= SRC.code != "fr"
print(f"distribution lines: {sorted((k, sum(1 for l in power if l['kind'] == k)) for k in ('medium', 'low'))}, "
      f"{sum(len(l['points']) - len(l.get('walls', [])) for l in power)} poles, "
      f"{sum(len(l.get('walls', [])) for l in power)} hooks on walls")

# ---------------------------------------------------------------- names: where the route enters a place
signs, current = [], None
for i, (x, z) in enumerate(pts):
    if tube[i]: continue                             # in a tunnel, the sign is at its mouth
    here = SRC.place_at(x, z)
    if here != current and here is not None and (not signs or signs[-1]["name"] != here or i * step - signs[-1]["at"] > 2500):
        signs.append({"at": round(i * step, 1), "name": here})
    current = here
places = SRC.places()
print("places on the way:", len(signs), "| landmarks:", sorted((k, sum(1 for l in landmarks if l["kind"] == k)) for k in set(l["kind"] for l in landmarks)), "| power lines:", len(wires))

# ---------------------------------------------------------------- what kind of road the route is on
# Stretch by stretch, from the road of the data each point was snapped to. A street has houses along it, and
# is not one the data place out of any built-up area (to them, a road is in one for kilometres between two
# villages: only the houses tell where the street is); a single lane is one the data count one lane on, or
# measure narrower than two take, or say bears no line; and where nothing is known, what a road of its class
# usually is.
houses = Hash(50.0)
for _, _, outline in buildings:
    cx, cz = middle_of(outline + [outline[0]])
    houses.add(cx, cz, (cx, cz))
def kind_of(i):
    """What the road is at a point of the line and how wide its carriageway was measured; None off any road."""
    if surface[i] != PAVED: return LINED, None
    if along_road[i] is None: return None
    road = roads_known[along_road[i]]
    lanes, width = road["lanes"], road["measured"]
    if road["street"] is not False and not tube[i] and sum(1 for hx, hz in houses.near(*pts[i]) if math.hypot(hx - pts[i][0], hz - pts[i][1]) < 50.0) >= 5:
        return STREET, width
    if lanes == 1 and (width is None or width < 5.0): return SINGLE, width
    if width is not None and width < 4.5: return SINGLE, width
    if road["marked"] is False: return SINGLE, width
    if lanes is None and width is None: return road["usual"], None
    return LINED, width
known_kinds = [kind_of(i) for i in range(len(pts))]
for i in range(len(known_kinds)):
    if known_kinds[i] is None: known_kinds[i] = next((k for k in known_kinds[i - 1::-1] + known_kinds[:i:-1] if k is not None), (LINED, None))
profile = [kind for kind, _ in known_kinds]
# A stretch shorter than some forty metres is not a change of road: a junction crossed, a few metres snapped to
# the street beside.
i = 0
while i < len(profile):
    j = i
    while j < len(profile) and profile[j] == profile[i]: j += 1
    if j - i < 10 and i > 0: profile[i:j] = [profile[i - 1]] * (j - i)
    i = j
# As wide, all along a stretch, as the middle one of what was measured on it.
carriageway, i = [0.0] * len(profile), 0
while i < len(profile):
    j = i
    while j < len(profile) and profile[j] == profile[i]: j += 1
    measured = sorted(w for kind, w in known_kinds[i:j] if w is not None and kind == profile[i])
    if measured: carriageway[i:j] = [round(float(measured[len(measured) // 2]), 1)] * (j - i)
    i = j
print("road:", ", ".join(f"{name} {100 * sum(1 for k in profile if k == code) / len(profile):.0f} %" for code, name in ((LINED, "two lanes"), (SINGLE, "single lane"), (STREET, "street"))),
      f"| width measured on {100 * sum(1 for w in carriageway if w) / len(carriageway):.0f} %")
# How fast cars go along it, km/h (the BD TOPO's average speed of a car on each piece of road, OpenStreetMap's
# limit in Spain; 0 where nothing is said): all along a stretch of road, as the most of it says.
road_speed, i = [0] * len(pts), 0
while i < len(pts):
    j = i
    while j < len(pts) and along_road[j] == along_road[i]: j += 1
    said = roads_known[along_road[i]].get("speed") if along_road[i] is not None and surface[i] == PAVED else None
    road_speed[i:j] = [int(said or 0)] * (j - i)
    i = j
i = 0
while i < len(road_speed):
    j = i
    while j < len(road_speed) and road_speed[j] == road_speed[i]: j += 1
    if j - i < 10 and i > 0: road_speed[i:j] = [road_speed[i - 1]] * (j - i)
    i = j
print(f"cars' speeds said on {100 * sum(1 for v in road_speed if v) / len(road_speed):.0f} % of the road")

# ---------------------------------------------------------------- where the road is on Earth
def unproject(e, n, lat, lon):
    """The latitude and longitude whose projection is (e, n), found from a guess near by: Newton's method on
    the source's own projection, which is all that is known of it."""
    for _ in range(12):
        e0, n0 = SRC.project(lat, lon)
        if abs(e - e0) < 1e-5 and abs(n - n0) < 1e-5: break
        h = 1e-6
        e1, n1 = SRC.project(lat + h, lon)
        e2, n2 = SRC.project(lat, lon + h)
        a, b, c, d = (e1 - e0) / h, (e2 - e0) / h, (n1 - n0) / h, (n2 - n0) / h
        det = a * d - b * c
        lat, lon = lat + ((e - e0) * d - b * (n - n0)) / det, lon + (a * (n - n0) - c * (e - e0)) / det
    return lat, lon
geo, guess, off = [], (sum(lats) / len(lats), sum(lons) / len(lons)), 0.0
for x, z in pts:
    guess = unproject(E0 + x, N0 - z, *guess)
    off = max(off, math.dist(SRC.project(*guess), (E0 + x, N0 - z)))
    geo.append([round(guess[0], 6), round(guess[1], 6)])
assert off < 0.001, f"the road is {off} m from where its coordinates say"
region = region_given or SRC.region()
print(f"filed under {region}; the road lies between {min(g[0] for g in geo):.2f} and {max(g[0] for g in geo):.2f} north")

# ---------------------------------------------------------------- points of interest
# From OpenStreetMap, in both countries (the BD TOPO knows places as zones, not a bench nor a café): benches,
# picnic tables and drinking water by the road and the paths near it; cafés, restaurants, bars, bakeries and shops
# on the route's streets, with their names. Fetched once into the cache, for the track's surroundings.
POI_NEAR = {"bench": 120, "picnic": 120, "water": 120, "cafe": 70, "restaurant": 70, "bar": 70, "bakery": 70, "shop": 70}
# What has a front on the street and is no shop to OpenStreetMap: its trade (`Poi::trade`).
OFFICES = {"post_office": "post", "pharmacy": "pharmacy", "bank": "bank"}
def poi_kind(tags):
    amenity, shop = tags.get("amenity"), tags.get("shop")
    if amenity == "bench": return "bench"
    if tags.get("leisure") == "picnic_table" or tags.get("tourism") == "picnic_site": return "picnic"
    if amenity in ("drinking_water", "fountain"): return "water"
    if amenity in ("cafe", "ice_cream"): return "cafe"
    if amenity in ("restaurant", "fast_food"): return "restaurant"
    if amenity in ("bar", "pub", "biergarten"): return "bar"
    if shop in ("bakery", "pastry"): return "bakery"
    if amenity in OFFICES: return "shop"
    if shop and shop not in ("vacant", "no"): return "shop"
    return None
# What a shop sells, as its front shows it (crates/world, Poi::trade): OpenStreetMap's kinds of shop, in a few trades.
TRADES = {"grocery": ("convenience", "supermarket", "greengrocer", "deli", "general", "farm", "organic", "wine", "alcohol",
                      "beverages", "frozen_food", "health_food"),
          "butcher": ("butcher", "cheese", "seafood"),
          "fashion": ("clothes", "shoes", "boutique", "fashion", "bag", "jewelry", "accessories", "fabric"),
          "flowers": ("florist", "garden_centre"),
          "books": ("books", "newsagent", "stationery", "tobacco", "kiosk", "gift"),
          "beauty": ("hairdresser", "beauty", "cosmetics", "perfumery", "chemist")}
def trade_of(tags):
    return OFFICES.get(tags.get("amenity")) or next((trade for trade, shops in TRADES.items() if tags.get("shop") in shops), None)
pois_path = f"{cache}/osm-pois.json"
if not os.path.exists(pois_path):
    lat_pad = 400 / 111_000
    lon_pad = lat_pad / math.cos(math.radians(sum(lats) / len(lats)))
    area = [round(min(lons) - lon_pad, 4), round(min(lats) - lat_pad, 4), round(max(lons) + lon_pad, 4), round(max(lats) + lat_pad, 4)]
    data = overpass(('node["amenity"~"^(bench|drinking_water|fountain|cafe|ice_cream|restaurant|fast_food|bar|pub|biergarten)$"]',
                     'node["leisure"="picnic_table"]', 'nwr["tourism"="picnic_site"]', 'nwr["shop"]',
                     'way["amenity"~"^(cafe|ice_cream|restaurant|fast_food|bar|pub|biergarten)$"]'), area, out="center tags")
    open(pois_path, "wb").write(data)
    print(f"fetched OpenStreetMap's points of interest: {len(json.loads(data)['elements'])} elements")
# The post offices, the pharmacies and the banks: fetched apart, for the caches made before they were asked for;
# when OpenStreetMap does not answer, the route goes without them.
OFFICES_PATH = f"{cache}/osm-offices.json"
def osm_offices():
    if not os.path.exists(OFFICES_PATH):
        lat_pad = 400 / 111_000
        lon_pad = lat_pad / math.cos(math.radians(sum(lats) / len(lats)))
        around = [round(min(lons) - lon_pad, 4), round(min(lats) - lat_pad, 4), round(max(lons) + lon_pad, 4), round(max(lats) + lat_pad, 4)]
        try: data = overpass([f'nwr["amenity"~"^({"|".join(OFFICES)})$"]'], around, out="center tags", must=False)
        except Exception as e:
            print(f"OpenStreetMap does not answer ({e}): no post office, pharmacy nor bank from it this time")
            return []
        open(OFFICES_PATH, "wb").write(data)
        print(f"fetched OpenStreetMap's post offices, pharmacies and banks: {len(json.loads(data)['elements'])} elements")
    return json.load(open(OFFICES_PATH))["elements"]
pois, seen_places = [], set()
for element in json.load(open(pois_path))["elements"] + osm_offices():
    # One that is a shop too is in both.
    place = (element.get("type"), element.get("id"))
    if place in seen_places: continue
    seen_places.add(place)
    tags = element.get("tags", {})
    kind = poi_kind(tags)
    spot = (element["lat"], element["lon"]) if "lat" in element else (element["center"]["lat"], element["center"]["lon"]) if "center" in element else None
    if kind is None or spot is None: continue
    x, z = local(*SRC.project(*spot))
    if not SRC.on_the_grid(x, z) or route_distance(x, z, 5)[0] > POI_NEAR[kind]: continue
    poi = {"kind": kind, "x": round(x, 1), "z": round(z, 1)}
    # A post office is filed under its town's name: its front says whose it is.
    whose = (tags.get("brand") or tags.get("operator") if tags.get("amenity") == "post_office" else None) or tags.get("name")
    called = " ".join((whose or "").split())
    if called and kind not in ("bench", "picnic", "water"): poi["name"] = called[:40]
    if kind == "shop" and trade_of(tags): poi["trade"] = trade_of(tags)
    pois.append(poi)
pois.sort(key=lambda poi: (poi["kind"], poi["x"], poi["z"]))
print(f"points of interest: {len(pois)} by the road, {sorted((k, sum(1 for p in pois if p['kind'] == k)) for k in set(p['kind'] for p in pois))}")
osm_used |= bool(pois)

# The small things a village is known by, near the road: calvaries, statues, wash houses and fountains, the old
# towers of the transformers, the town halls (the BD TOPO's), war memorials and wash houses (OpenStreetMap's);
# one both have is kept once.
HERITAGE_NEAR = {"calvary": 150, "statue": 150, "lavoir": 150, "memorial": 150, "transformer": 150, "townhall": 150, "water": POI_NEAR["water"],
                 "stables": 500, "troglodyte": 150}
MEMORIALS = {"war_memorial": "memorial", "obelisk": "memorial", "stele": "memorial", "statue": "statue"}
found = [(kind, x, z, False) for kind, x, z in SRC.heritage()]
for e in extras:
    tags = e.get("tags", {})
    kind = "lavoir" if tags.get("amenity") == "lavoir" else MEMORIALS.get(tags.get("memorial")) if tags.get("historic") == "memorial" else None
    spot = element_at(e) if kind else None
    if spot: found.append((kind, *spot, True))
more = []
for kind, x, z, from_osm in found:
    if not SRC.on_the_grid(x, z) or route_distance(x, z, 7)[0] > HERITAGE_NEAR[kind]: continue
    if any(p["kind"] == kind and math.hypot(p["x"] - x, p["z"] - z) < 25.0 for p in pois + more): continue
    more.append({"kind": kind, "x": round(x, 1), "z": round(z, 1)})
    osm_used |= from_osm
# What a rider reads by the road: where it goes over a pass, its name and its height; the kilometre markers of the
# road it is on (its number, and theirs); the signs of a cycle route it follows. Each at the right of the road, a
# little off it (the game sets it on the verge).
def by_the_road(i):
    a, b = pts[wrap(i - 1)], pts[wrap(i + 1)]
    dx, dz = b[0] - a[0], b[1] - a[1]
    length = math.hypot(dx, dz) or 1.0
    reach = HALF[surface[i]] + 2.0
    return round(pts[i][0] - dz / length * reach, 1), round(pts[i][1] + dx / length * reach, 1)
passes = [(name, x, z, altitude, False) for name, x, z, altitude in SRC.passes()]
for e in extras:
    tags = e.get("tags", {})
    if e["type"] == "node" and tags.get("name") and (tags.get("mountain_pass") == "yes" or tags.get("natural") == "saddle"):
        try: altitude = float(tags["ele"].replace(",", ".").split()[0])
        except (KeyError, ValueError, IndexError): altitude = None
        passes.append((tags["name"], *element_at(e), altitude, True))
for called, x, z, altitude, from_osm in passes:
    called = " ".join(called.split())[:40]
    d, i = route_distance(x, z, 3)
    if i < 0 or d > 60.0 or not SRC.on_the_grid(x, z): continue
    if any(p["kind"] == "col" and p["name"] == called for p in more): continue
    more.append({"kind": "col", "x": by_the_road(i)[0], "z": by_the_road(i)[1], "name": called,
                 "number": int(round(altitude if altitude is not None else sample(MNT, x, z)))})
    osm_used |= from_osm
def spaced(number):
    """A road's number as its markers write it: "D 14"."""
    return re.sub(r"^([A-Za-z]+)\s*(?=[0-9])", r"\1 ", number.strip())
# In Spain, OpenStreetMap's kilometre markers on the route's road, its number theirs.
milestones = []
for e in marked:
    tags = e.get("tags", {})
    if SRC.code != "es" or tags.get("highway") != "milestone" or "lat" not in e: continue
    try: number = int(float((tags.get("distance") or tags.get("pk") or "").replace(",", ".").split()[0]))
    except (ValueError, IndexError): continue
    x, z = element_at(e)
    d, i = route_distance(x, z)
    if i < 0 or d > 15.0 or along_road[i] is None or not roads_known[along_road[i]]["number"]: continue
    milestones.append((roads_known[along_road[i]]["number"], number, x, z))
    osm_used = True
for road_number, number, x, z in list(SRC.markers()) + milestones:
    d, i = route_distance(x, z)
    if i < 0 or d > 15.0 or along_road[i] is None: continue
    if (roads_known[along_road[i]]["number"] or "").replace(" ", "") != road_number.replace(" ", ""): continue
    # The data have a marker on each side of some roads: one is enough.
    if any(p["kind"] == "marker" and p["name"] == spaced(road_number) and p["number"] == number for p in more): continue
    more.append({"kind": "marker", "x": by_the_road(i)[0], "z": by_the_road(i)[1], "name": spaced(road_number), "number": number})
cycle = [roads_known[r]["cycle"] if r is not None else () for r in along_road]
for keep in (False, True):
    # A stretch shorter than some forty metres is not a change: a junction crossed, a few metres snapped beside.
    i = 0
    while i < len(cycle):
        j = i
        while j < len(cycle) and cycle[j] == cycle[i]: j += 1
        if not keep and j - i < 10 and i > 0: cycle[i:j] = [cycle[i - 1]] * (j - i)
        elif keep and cycle[i] and (j - i) * step >= 200:
            for at in range(i + int(30 / step), j - int(100 / step), int(2000 / step)):
                if tube[at]: continue
                more.append({"kind": "cycle_route", "x": by_the_road(at)[0], "z": by_the_road(at)[1], "name": " ".join(cycle[i])})
        i = j
# What is painted on the route's road (OpenStreetMap's): a crossing's stripes, a speed table's teeth, a hump's;
# a few metres from its ends at least, never in a tunnel, once each.
ZEBRAS = {"marked", "zebra", "traffic_signals", "uncontrolled"}
markings = []
for e in marked:
    tags = e.get("tags", {})
    if tags.get("highway") == "crossing":
        painted_ = (tags.get("crossing") in ZEBRAS or tags.get("crossing_ref") == "zebra"
                    or tags.get("crossing:markings") not in (None, "no"))
        if not painted_ or tags.get("crossing") in ("unmarked", "no"): continue
        kind = "crossing"
    elif tags.get("traffic_calming") == "table": kind = "table"
    elif tags.get("traffic_calming") in ("hump", "bump", "cushion"): kind = "bump"
    else: continue
    spot = element_at(e)
    if not spot: continue
    d, i = route_distance(*spot)
    if i < 0 or d > 2.5 or tube[i] or surface[i] != PAVED: continue
    at = round(i * step, 1)
    if not closed and not 8.0 <= at <= LENGTH - 8.0: continue
    if any(m["kind"] == kind and abs(m["at"] - at) < 8.0 for m in markings): continue
    markings.append({"kind": kind, "at": at})
    osm_used = True
markings.sort(key=lambda m: (m["at"], m["kind"]))
# Beside the road, within 25 m: the bus stops (their shelters), the fire hydrants, the post boxes.
STREET_THINGS = {"bus_stop": ("highway", "bus_stop"), "hydrant": ("emergency", "fire_hydrant"), "post_box": ("amenity", "post_box")}
for e in marked:
    tags = e.get("tags", {})
    kind = next((k for k, (key, value) in STREET_THINGS.items() if tags.get(key) == value), None)
    if not kind or "lat" not in e: continue
    x, z = element_at(e)
    d, i = route_distance(x, z, 7)
    if i < 0 or d > 25.0 or not SRC.on_the_grid(x, z): continue
    if any(p["kind"] == kind and math.hypot(p["x"] - x, p["z"] - z) < 12.0 for p in more): continue
    thing = {"kind": kind, "x": round(x, 1), "z": round(z, 1)}
    if kind == "bus_stop":
        called = " ".join((tags.get("name") or "").split())
        if called: thing["name"] = called[:40]
        if tags.get("shelter") == "yes": thing["number"] = 1
    more.append(thing)
    osm_used = True
print(f"painted on the road: {sorted((k, sum(1 for m in markings if m['kind'] == k)) for k in set(m['kind'] for m in markings))}")
# The signs of the highway code (crates/world, RoadSign; crates/game's `road_signs.rs` places and draws them, with
# those the ground says by itself): the stops, the give ways and the traffic lights, the schools near the road, and
# where its speed limit changes. Fetched once into the cache; without an answer, the route goes without them.
SIGNS_PATH = f"{cache}/osm-signs.json"
def osm_signs():
    if not os.path.exists(SIGNS_PATH):
        pad = 60 / 111_000
        wide = pad / math.cos(math.radians(sum(lats) / len(lats)))
        around = [round(min(lons) - wide, 4), round(min(lats) - pad, 4), round(max(lons) + wide, 4), round(max(lats) + pad, 4)]
        try: data = overpass(['node["highway"~"^(stop|give_way|traffic_signals)$"]', 'nwr["amenity"="school"]',
                              'way["highway"]["maxspeed"]'], around, must=False)
        except Exception as e:
            print(f"OpenStreetMap does not answer ({e}): no stop, traffic light, school nor speed limit from it this time")
            return []
        open(SIGNS_PATH, "wb").write(data)
        print(f"fetched OpenStreetMap's stops, traffic lights, schools and speed limits: {len(json.loads(data)['elements'])} elements")
    return json.load(open(SIGNS_PATH))["elements"]
road_signs, limited = [], {}
AT_A_JUNCTION = {"stop": "stop", "give_way": "give_way", "traffic_signals": "lights"}
for e in osm_signs():
    tags = e.get("tags", {})
    if tags.get("maxspeed", "").isdigit() and e["type"] == "way":
        # Filed by squares of twenty metres, for the points of the route it runs under.
        line_ = element_line(e)
        for (ax, az), (bx, bz) in zip(line_, line_[1:]):
            pieces = max(1, math.ceil(math.hypot(bx - ax, bz - az) / 8.0))
            for k in range(pieces + 1):
                x, z = ax + (bx - ax) * k / pieces, az + (bz - az) * k / pieces
                limited.setdefault((int(x // 20), int(z // 20)), []).append((ax, az, bx, bz, int(tags["maxspeed"])))
    kind = "school" if tags.get("amenity") == "school" else AT_A_JUNCTION.get(tags.get("highway"))
    spot = element_at(e) if kind else None
    if not spot or not SRC.on_the_grid(*spot): continue
    d, i = route_distance(*spot, 6)
    if i < 0 or d > {"school": 60.0, "lights": 12.0}.get(kind, 25.0): continue
    if any(s["kind"] == kind and math.hypot(s["x"] - spot[0], s["z"] - spot[1]) < {"school": 150.0, "lights": 40.0}.get(kind, 3.0)
           for s in road_signs): continue
    road_signs.append({"kind": kind, "x": round(spot[0], 1), "z": round(spot[1], 1)})
def limit_at(i):
    """The limit of the road the route follows there: the nearest road's that runs along it, within eight metres."""
    x, z = pts[i]
    (ax, az), (bx, bz) = pts[wrap(i - 1)], pts[wrap(i + 1)]
    dx, dz = bx - ax, bz - az
    best = None
    for cell in itertools.product(range(int(x // 20) - 1, int(x // 20) + 2), range(int(z // 20) - 1, int(z // 20) + 2)):
        for px, pz, qx, qz, speed in limited.get(cell, ()):
            ex, ez = qx - px, qz - pz
            if abs(dx * ex + dz * ez) < 0.9 * math.hypot(dx, dz) * math.hypot(ex, ez): continue
            t = min(max(((x - px) * ex + (z - pz) * ez) / ((ex * ex + ez * ez) or 1.0), 0.0), 1.0)
            d = math.hypot(x - px - ex * t, z - pz - ez * t)
            if d < 8.0 and (best is None or d < best[0]): best = (d, speed)
    return best[1] if best else None
# Where a new limit starts and holds for a hundred metres: a sign, unless the road says it by itself (the limit in
# towns, whose sign is the town's; in France, the country's).
IN_TOWN, IN_THE_COUNTRY = 50, 80 if SRC.code == "fr" else 90
before, run, since = None, None, 0
for i in range(count_pts):
    speed = limit_at(i)
    if speed is None: continue
    if speed != run: run, since = speed, i
    if speed != before and (i - since) * step >= 100.0:
        if before is not None and not (speed == IN_THE_COUNTRY or speed == IN_TOWN and before >= IN_THE_COUNTRY):
            x, z = by_the_road(since)
            road_signs.append({"kind": "limit", "x": x, "z": z, "number": speed})
        elif before is None and speed not in (IN_TOWN, IN_THE_COUNTRY):
            x, z = by_the_road(since)
            road_signs.append({"kind": "limit", "x": x, "z": z, "number": speed})
        before = speed
road_signs.sort(key=lambda s: (s["kind"], s["x"], s["z"]))
osm_used |= bool(road_signs)
print(f"signs of the highway code: {sorted((k, sum(1 for s in road_signs if s['kind'] == k)) for k in set(s['kind'] for s in road_signs))}")
# Where the route crosses a named stream or river, its name on a blue sign a dozen metres before it (30 m before
# the bridge over it, clear of the bridge's own sign), on the right
# (France's custom; OpenStreetMap's names in Spain), never in a tunnel, once a name in 300 m.
def crossing(a, b, c, d):
    """Whether segment ab crosses segment cd."""
    def side(p, q, r): return (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    return side(a, b, c) * side(a, b, d) < 0 and side(c, d, a) * side(c, d, b) < 0
xs_route, zs_route = [p[0] for p in pts], [p[1] for p in pts]
for called, river in SRC.rivers():
    if max(x for x, _ in river) < min(xs_route) or min(x for x, _ in river) > max(xs_route) or \
       max(z for _, z in river) < min(zs_route) or min(z for _, z in river) > max(zs_route): continue
    called = " ".join(called.split())[:40]
    called = called[:1].upper() + called[1:]
    for a, b in zip(river, river[1:]):
        middle = ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)
        reach = max(1, int(math.dist(a, b) / 2 / 25.0) + 2)
        for i in route_hash.near(*middle, reach):
            j = i + 1 if i + 1 < len(pts) else (0 if closed else None)
            if j is None or tube[i] or not crossing(a, b, pts[i], pts[j]): continue
            # Before the bridge it goes under, where there is one.
            def spans(first, last): return first <= i <= last if first <= last else (i >= first or i <= last)
            start = next((first for first, last in bridges if spans(first, last)), None)
            # Clear of the bridge's own sign, a few metres before it.
            k = wrap(i - max(1, round(12.0 / step))) if start is None else wrap(start - max(1, round(30.0 / step)))
            x, z = by_the_road(k)
            if any(p["kind"] == "river" and p["name"] == called and math.hypot(p["x"] - x, p["z"] - z) < 300.0 for p in more): continue
            more.append({"kind": "river", "x": x, "z": z, "name": called})
# Where a named street opens onto the route in a village, its name on a plate at its corner (the BD TOPO's names,
# OpenStreetMap's in Spain): a few metres into it, which the game moves to the corner; not the route's own street.
for road in roads_known:
    called = " ".join((road.get("name") or "").split())[:40]
    if not called or len(road["points"]) < 2: continue
    for end, next_ in ((road["points"][0], road["points"][1]), (road["points"][-1], road["points"][-2])):
        d, i = route_distance(end[0], end[1])
        if i < 0 or tube[i] or profile[i] != STREET or d > HALF[surface[i]] + 4.0: continue
        if along_road[i] is not None and " ".join((roads_known[along_road[i]].get("name") or "").split())[:40] == called: continue
        dx, dz = next_[0] - end[0], next_[1] - end[1]
        length = math.hypot(dx, dz) or 1.0
        into = HALF[surface[i]] + 5.0 - d
        x, z = round(end[0] + dx / length * into, 1), round(end[1] + dz / length * into, 1)
        if any(p["kind"] == "street" and p["name"] == called and math.hypot(p["x"] - x, p["z"] - z) < 60.0 for p in more): continue
        more.append({"kind": "street", "x": x, "z": z, "name": called})
# Where the route comes into a town or a village, its sign (white, bordered in red), and where it leaves it, the
# same barred: at the right of the road, a stay of 150 m at least, never in a tunnel.
TOWN_STAY_M = 150.0
for called, outlines in SRC.agglomerations():
    boxes = [(min(p[0] for p in o[0]), max(p[0] for p in o[0]), min(p[1] for p in o[0]), max(p[1] for p in o[0]))
             for o in outlines]
    within = [any(b[0] <= x <= b[1] and b[2] <= z <= b[3] and inside(o, x, z) for o, b in zip(outlines, boxes))
              for x, z in pts]
    i = 0
    while i < len(pts):
        if not within[i]:
            i += 1
            continue
        j = i
        while j < len(pts) and within[j]: j += 1
        if (j - i) * step >= TOWN_STAY_M:
            for kind, at in (("town", i), ("town_end", j - 1)):
                # Where the route starts or ends in it, it neither comes in nor leaves.
                if at in (0, len(pts) - 1) or tube[at]: continue
                x, z = by_the_road(at)
                if any(p["kind"] == kind and p["name"] == called[:40] and math.hypot(p["x"] - x, p["z"] - z) < 300.0 for p in more): continue
                more.append({"kind": kind, "x": x, "z": z, "name": called[:40]})
        i = j
# Where the route comes into a regional or a national park, its sign (brown): at the right of the road, 400 m in it
# at least; none where the route starts in it. A park's outline has thousands of points: the route's line is looked
# at every 40 m.
PARK_STAY_M = 400.0
every = max(1, round(40.0 / step))
for called, outlines in SRC.parks():
    boxes = [(min(p[0] for p in o[0]), max(p[0] for p in o[0]), min(p[1] for p in o[0]), max(p[1] for p in o[0]))
             for o in outlines]
    within = [any(b[0] <= x <= b[1] and b[2] <= z <= b[3] and inside(o, x, z) for o, b in zip(outlines, boxes))
              for x, z in pts[::every]]
    i = 0
    while i < len(within):
        if not within[i]:
            i += 1
            continue
        j = i
        while j < len(within) and within[j]: j += 1
        at = i * every
        if (j - i) * every * step >= PARK_STAY_M and i > 0 and not tube[at]:
            x, z = by_the_road(at)
            more.append({"kind": "park", "x": x, "z": z, "name": called[:60]})
        i = j
more.sort(key=lambda poi: (poi["kind"], poi["x"], poi["z"]))
print(f"by the road: {sorted((k, sum(1 for p in more if p['kind'] == k)) for k in set(p['kind'] for p in more))}")
pois = sorted(pois + more, key=lambda poi: (poi["kind"], poi["x"], poi["z"]))
sources = SRC.sources if not osm_used or any("OpenStreetMap" in s for s in SRC.sources) else SRC.sources + ["© OpenStreetMap (ODbL)"]
if getattr(SRC, "icgc_used", False): sources = sources + ["ICGC: LiDAR de Catalunya 2021-2023 (CC BY 4.0)"]
if getattr(SRC, "mfe_used", False): sources = sources + ["MITECO: Mapa Forestal de España (CC BY 4.0)"]
if getattr(SRC, "topography_used", False): sources = sources + ["ICGC: Topografia territorial (CC BY 4.0)"]
if power and power_credit: sources = sources + [power_credit]

# ---------------------------------------------------------------- the ground near the road, finer
# The grid's cells of 10 m blur the ground beside the road (a bank, a ditch, a road on a dike), and the bench under
# the road levels it. Where the LiDAR HD has flown, the cells within FINE_FAR of the road are cut into squares of
# 5 m, those within FINE_NEAR into squares of 2.5 m, at the height of the LiDAR's ground (the median of nine of its
# pixels). Where no LiDAR's ground is served (Spain), all of them into squares of 5 m at the relief's height, which
# says no finer: no bench beside a mountain road, its slopes up and down as they are. Near the road, that ground moves with the road as the route has it smoothed against the road as the
# LiDAR saw it (no more than ROAD_MOVED), so that what lay level with the road still does. The nodes on a side
# shared with a cell that is not cut (water, where the LiDAR has not flown, beyond FINE_FAR) are the grid's, the
# middles of a side shared by a cell of 2.5 m and one of 5 m lie between its ends: the ground has no cracks. The
# cells a car park lies in (as far from the road as car parks are kept) are cut as finely as the data say, at the
# ground's height: the ground it is paved on as it is, where the grid's cells blur it into a slope its aisles, level
# across, stand above. The
# file says each node as how far it is from the grid's own ground there, as the game reads that (two triangles a
# cell, split from its north-west to its south-east node, its heights to the decimetre). The game keeps the ground
# under the road and its strips (`fine.rs` of crates/world).
FINE_NEAR, FINE_FAR, FINE_EVERY = 25.0, 50.0, 2.5           # metres; the finest squares
ROAD_MOVED, MOVED_NEAR, MOVED_FAR = 1.5, 10.0, 30.0
STORED = [int(round((h - BASE) * 10)) / 10 for h in heights]        # as the game reads the grid
def coarse_game(x, z):
    fx = min(max((x - X0) / CELL, 0.0), NX - 1e-3)
    fz = min(max((z - Z0) / CELL, 0.0), NZ - 1e-3)
    i, j = int(fx), int(fz)
    tx, tz = fx - i, fz - j
    k = j * (NX + 1) + i
    nw, ne, sw, se = STORED[k], STORED[k + 1], STORED[k + NX + 1], STORED[k + NX + 2]
    return nw + (ne - nw) * tx + (se - ne) * tz if tx >= tz else nw + (sw - nw) * tz + (se - sw) * tx
def fine_ground():
    """The cells cut ({cell: squares each way}) and the height of each node of the finest lattice they use, by its
    indices from the grid's north-west corner, metres above BASE."""
    lidar = hasattr(SRC, "lidar_ground")
    per = int(round(CELL / FINE_EVERY))
    near = per if lidar else per // 2                # the relief's pixels of 5 m say no finer
    def point(x, z):
        """The ground at (x, z), metres: the LiDAR's, else the relief's."""
        return lidar_ground_at(x, z) if lidar else sample(MNT, x, z)
    # How far the route's road was moved from the one the ground has, along it.
    moved = [None] * count_pts
    for i, (x, z) in enumerate(pts):
        if bridge_at[i] is not None or i in level_at or tube[i]: continue
        (a, b) = next(beside(i))
        dx, dz = pts[b][0] - pts[a][0], pts[b][1] - pts[a][1]
        l = math.hypot(dx, dz) or 1.0
        real = median_seen([point(x - dz / l * o, z + dx / l * o) for o in (-1.0, 0.0, 1.0)])
        if real is not None and abs(ys[i] - real) <= ROAD_MOVED: moved[i] = ys[i] - real
    moved = [median_seen([moved[wrap(i + o)] for o in range(-3, 4)]) or 0.0 for i in range(count_pts)]
    seen_at = {}
    def seen(I, J):
        """The ground at node (I, J) of the finest lattice, above BASE."""
        if (I, J) not in seen_at:
            x, z = X0 + I * FINE_EVERY, Z0 + J * FINE_EVERY
            v = median_seen([point(x + a, z + b) for a in (-1.0, 0.0, 1.0) for b in (-1.0, 0.0, 1.0)]) if lidar else point(x, z)
            seen_at[(I, J)] = None if v is None else v - BASE
        return seen_at[(I, J)]
    steps = {}
    for j, i in close_to_the_route(FINE_FAR + CELL, NX, NZ):
        if cover[j * NX + i] == WATER: continue
        d, _ = route_distance(X0 + (i + 0.5) * CELL, Z0 + (j + 0.5) * CELL, 3, ground=False)
        if d > FINE_FAR: continue
        s = near if d <= FINE_NEAR else per // 2
        if all(seen(i * per + a * (per // s), j * per + b * (per // s)) is not None for a in range(s + 1) for b in range(s + 1)):
            steps[j * NX + i] = s
    # The cells a car park lies in: each that holds a point of its outline (every metre) or whose middle or corners
    # lie in it.
    for ring in car_parks:
        cells = {(int((x - X0) // CELL), int((z - Z0) // CELL)) for x, z in densify(ring, 1.0)}
        xs, zs = [x for x, _ in ring], [z for _, z in ring]
        for j in range(max(int((min(zs) - Z0) // CELL), 0), min(int((max(zs) - Z0) // CELL), NZ - 1) + 1):
            for i in range(max(int((min(xs) - X0) // CELL), 0), min(int((max(xs) - X0) // CELL), NX - 1) + 1):
                if any(inside([ring], X0 + (i + a) * CELL, Z0 + (j + b) * CELL) for a, b in ((0.5, 0.5), (0, 0), (1, 0), (0, 1), (1, 1))):
                    cells.add((i, j))
        for i, j in sorted(cells):
            if not (0 <= i < NX and 0 <= j < NZ) or cover[j * NX + i] == WATER or steps.get(j * NX + i) == near: continue
            if all(seen(i * per + a * (per // near), j * per + b * (per // near)) is not None for a in range(near + 1) for b in range(near + 1)):
                steps[j * NX + i] = near
    lattice = {}
    def at(I, J):
        if (I, J) in lattice: return lattice[(I, J)]
        x, z = X0 + I * FINE_EVERY, Z0 + J * FINE_EVERY
        touching = [(ci, cj) for ci in ((I // per - 1, I // per) if I % per == 0 else (I // per,))
                    for cj in ((J // per - 1, J // per) if J % per == 0 else (J // per,))]
        cut = [steps.get(cj * NX + ci, 0) if 0 <= ci < NX and 0 <= cj < NZ else 0 for ci, cj in touching]
        if 0 in cut: value = coarse_game(x, z)
        elif min(cut) < per and (I % 2 or J % 2):
            # The middle of a side shared with a coarser cell: between its ends.
            ends = ((I, J - 1), (I, J + 1)) if I % per == 0 else ((I - 1, J), (I + 1, J))
            value = (at(*ends[0]) + at(*ends[1])) / 2
        else:
            value = seen(I, J)
            if value is None: value = coarse_game(x, z)
            else:
                d, k = route_distance(x, z, 2)
                if k >= 0 and d < MOVED_FAR: value += moved[k] * min(max((MOVED_FAR - d) / (MOVED_FAR - MOVED_NEAR), 0.0), 1.0)
            if tunnels:
                # In the cutting before a mouth, the ground no higher than the road, though the tunnel's first
                # point is near: else a node a metre or two before the portal stands over the vault, and the
                # ground climbs across the mouth.
                least, most = over_a_tunnel(x, z, FINE_EVERY), before_a_mouth(x, z)
                if most is not None: value = min(value, most - BASE)
                elif least is not None: value = max(value, least - BASE)
        lattice[(I, J)] = value
        return value
    return steps, at
fine_steps, fine_at = fine_ground()
fine_offsets = []
for cell in sorted(fine_steps):
    i, j, s = cell % NX, cell // NX, fine_steps[cell]
    every = int(round(CELL / FINE_EVERY)) // s
    for b in range(s + 1):
        for a in range(s + 1):
            x, z = X0 + i * CELL + a * CELL / s, Z0 + j * CELL + b * CELL / s
            fine_offsets.append(min(max(int(round((fine_at(i * s * every + a * every, j * s * every + b * every) - coarse_game(x, z)) * 100)), -32768), 32767))
fine_squares = sum(s * s for s in fine_steps.values())
print(f"the ground near the road: {len(fine_steps)} cells cut, {sum(1 for s in fine_steps.values() if s == 4)} in squares of "
      f"{FINE_EVERY} m; {fine_squares} squares, {len(fine_offsets)} nodes")

# No tree at a tunnel's mouth: the game opens the ground there and stands its portal's block of stone and its apron,
# a square of the ground and a half each way of its face, the bore TUNNEL_BESIDE wide (crates/world,
# `Route::at_a_portal`, the same rule, which this one is a few centimetres stricter than). A trunk stood in the air in
# front of a portal, or rose through its stone and its vault.
def at_a_portal(x, z, beyond):
    for at, _, _ in tunnels:
        if len(at) < 2: continue
        for end, after in ((at[0], at[1]), (at[-1], at[-2])):
            (px, pz), (qx, qz) = pts[end], pts[after]
            length = math.hypot(qx - px, qz - pz)
            if length < 1e-6: continue
            ix, iz = (qx - px) / length, (qz - pz) / length
            along, across = (x - px) * ix + (z - pz) * iz, (z - pz) * ix - (x - px) * iz
            i, j = int((px - X0) // CELL), int((pz - Z0) // CELL)
            square = CELL / max(fine_steps.get(j * NX + i, 0), 1) if 0 <= i < NX and 0 <= j < NZ else CELL
            if abs(along) <= 1.5 * square + 0.8 + beyond and abs(across) <= TUNNEL_BESIDE + 0.75 * square + 1.25 + beyond:
                return True
    return False
at_portals = {n for n, (x, z, h, kind) in enumerate(trees) if at_a_portal(x, z, foot(h, kind) + 0.05)}
if at_portals:
    trees = [tree for n, tree in enumerate(trees) if n not in at_portals]
    tree_species = [species for n, species in enumerate(tree_species) if n not in at_portals]
    print(f"trees: {len(at_portals)} at a tunnel's mouth left out")

# Nor in what is built that is no house (a wash house, a monument, a bus shelter): the game's rule (crates/world, tidy.rs),
# a few centimetres stricter.
BUILT_AROUND = {"lavoir": 4.2, "memorial": 1.9, "transformer": 1.9, "bus_stop": 1.9, "calvary": 1.3, "statue": 1.3}
built = [(poi["x"], poi["z"], BUILT_AROUND[poi["kind"]]) for poi in pois if poi["kind"] in BUILT_AROUND]
in_a_monument = {n for n, (x, z, h, kind) in enumerate(trees)
                 if any(math.dist((x, z), (px, pz)) < around + foot(h, kind) * 0.5 + 0.05 for px, pz, around in built)}
if in_a_monument:
    trees = [tree for n, tree in enumerate(trees) if n not in in_a_monument]
    tree_species = [species for n, species in enumerate(tree_species) if n not in in_a_monument]
    print(f"trees: {len(in_a_monument)} in a wash house or a monument left out")

# The roundabouts near the route (found with the roads, `rings`), those the file says.
round_abouts = [[round(x, 2), round(z, 2), round(r, 2), round(w, 1)] for x, z, r, w in rings
                 if route_distance(x, z, 12)[0] <= 300.0]
print(f"roundabouts: {len(round_abouts)} near the route")

# ---------------------------------------------------------------- the weather where it is
# What the weather is like there month by month, as the station nearest to it (in distance and in height, 100 m as
# much as a km) that says so over the years of 1991-2020: the mean temperature, brought to the route's mean height
# (6.5 °C a kilometre), the mean of the days' lowest and highest temperatures (`low`, `high`: where the station
# says them, brought to that height too), and the days with a millimetre of rain or more. In France, Météo-France's (its
# climatological sheets, its normals of 1991-2020); in Catalonia, the Servei Meteorològic de Catalunya's (the
# daily readings of its automatic stations, the XEMA, which the Generalitat opens: worked out here over the
# years it read, ten at least). What is fetched is kept in the cache (`meteo/`, `meteocat/`); when it does not
# answer, the route goes without, and a game draws its weather as it always did.
METEO = "https://meteofrance.s3.sbg.io.cloud.ovh.net/data/synchro_ftp/REF_STATION"
XEMA = "https://analisi.transparenciacatalunya.cat/resource"
def climate_sheet(text):
    """A sheet's station, its height, and its normals month by month: (name, metres, temperatures, rain days, lows,
    highs), or None where it lacks the temperatures or the rain; the lows and highs None where it lacks them."""
    lines = text.splitlines()
    head = next((l for l in lines if "Indicatif" in l), "")
    found = re.search(r"^\s*(.*?)\s+Indicatif.*alt\s*:\s*(-?\d+)\s*m", head)
    def row(after, label=None):
        for k, line in enumerate(lines):
            if line.strip().startswith(after):
                for nxt in lines[k + 1:k + 12]:
                    cells = [c.strip() for c in nxt.split(";")]
                    if (label is None and cells[0] == "") or (label is not None and cells[0].replace(" ", "") == label):
                        values = [0.0 if c == "." else float(c) if re.fullmatch(r"-?[\d.]+", c) else None for c in cells[1:13]]
                        return values if len(values) == 12 and None not in values else None
        return None
    temperatures = row("Température moyenne (Moyenne en °C)")
    rain = row("Nombre moyen de jours avec", "Rr>=1mm")
    lows, highs = row("Température minimale (Moyenne en °C)"), row("Température maximale (Moyenne en °C)")
    if not found or not temperatures or not rain: return None
    if not lows or not highs: lows = highs = None
    return found.group(1).strip(), float(found.group(2)), temperatures, rain, lows, highs
def daily_normals(rows):
    """From a station's daily readings (`data_lectura`, `codi_variable`: 1000 the mean temperature, 1001 the
    highest, 1002 the lowest, 1300 the rain, mm; `valor`), its normals month by month, (temperatures, rain days,
    lows, highs): of each month, the years it read nine days in ten at least, ten years at least; None where it has
    not; the lows and highs None where it has not for them."""
    months = {}
    for row in rows:
        try: value = float(row["valor"])
        except (KeyError, TypeError, ValueError): continue
        day = row["data_lectura"]
        months.setdefault((int(day[:4]), int(day[5:7])), {}).setdefault(row["codi_variable"], []).append(value)
    temperatures, rain, lows, highs = [], [], [], []
    for month in range(1, 13):
        heat, wet, low, high = [], [], [], []
        for (year, m), said in sorted(months.items()):
            if m != month: continue
            days = calendar.monthrange(year, m)[1]
            mean, fell = said.get("1000", []), said.get("1300", [])
            if len(mean) >= 0.9 * days: heat.append(sum(mean) / len(mean))
            if len(fell) >= 0.9 * days: wet.append(sum(1 for mm in fell if mm >= 1.0) * days / len(fell))
            for code, into in (("1002", low), ("1001", high)):
                said_ = said.get(code, [])
                if len(said_) >= 0.9 * days: into.append(sum(said_) / len(said_))
        if len(heat) < 10 or len(wet) < 10: return None
        temperatures.append(round(sum(heat) / len(heat), 1))
        rain.append(round(sum(wet) / len(wet), 1))
        lows.append(round(sum(low) / len(low), 1) if len(low) >= 10 else None)
        highs.append(round(sum(high) / len(high), 1) if len(high) >= 10 else None)
    if None in lows or None in highs: lows = highs = None
    return temperatures, rain, lows, highs
def meteocat():
    """In Catalonia, the normals of the XEMA's station nearest in distance and in height that says them."""
    os.makedirs(f"{cache}/meteocat", exist_ok=True)
    try:
        path = f"{cache}/meteocat/stations.json"
        if not os.path.exists(path):
            open(path, "wb").write(get(f"{XEMA}/yqwd-vj5e.json?" + urllib.parse.urlencode({"$limit": 1000})))
        stations = [s for s in json.load(open(path)) if re.fullmatch(r"[A-Z0-9]{1,4}", s.get("codi_estacio", ""))]
        lat, lon = sum(lats) / len(lats), sum(lons) / len(lons)
        def km(s):
            return math.hypot((float(s["longitud"]) - lon) * 111.32 * math.cos(math.radians(lat)), (float(s["latitud"]) - lat) * 110.54)
        height = sum(ys) / len(ys)
        found = []
        for s in sorted(stations, key=km)[:8]:
            code = s["codi_estacio"]
            path = f"{cache}/meteocat/{code}-daily.json"
            if not os.path.exists(path):
                where = (f"codi_estacio='{code}' AND codi_variable in('1000','1001','1002','1300') AND "
                         "data_lectura between '1991-01-01T00:00:00' and '2020-12-31T23:59:59'")
                query = {"$select": "data_lectura,codi_variable,valor", "$where": where, "$order": "data_lectura", "$limit": 100000}
                open(path, "wb").write(get(f"{XEMA}/7bvh-jvq2.json?" + urllib.parse.urlencode(query)))
            said = daily_normals(json.load(open(path)))
            if said is not None:
                altitude = float(s["altitud"])
                found.append((km(s) + abs(altitude - height) / 100.0, km(s), code, s["nom_estacio"], altitude, said))
        if found:
            _, away, code, station, altitude, (temperatures, rain, lows, highs) = min(found)
            print(f"the weather: {station} ({code}), {away:.1f} km away, {altitude:.0f} m against the route's {height:.0f} m")
            return said_normals(station, altitude, height, temperatures, rain, lows, highs)
    except Exception as error:
        print(f"the Meteocat does not answer ({error}): the route goes without its weather")
    return None
def said_normals(station, altitude, height, temperatures, rain, lows, highs):
    """The normals as the file says them, the temperatures brought from the station's height to the route's."""
    lapse = -0.0065 * (height - altitude)
    said = {"station": station, "temperature": [round(t + lapse, 1) for t in temperatures], "rain_days": rain}
    if lows and highs:
        said["low"] = [round(t + lapse, 1) for t in lows]
        said["high"] = [round(t + lapse, 1) for t in highs]
    return said
def normals():
    """What the weather is like there, and whose word it is: (normals, credit), or (None, None)."""
    if SRC.code == "fr":
        return meteo_france(), "Météo-France: fiches climatologiques 1991-2020 (Licence Ouverte 2.0)"
    if region == "ES-CT":
        return meteocat(), ("Generalitat de Catalunya. Servei Meteorològic de Catalunya: dades diàries de la XEMA "
                            "(Llicència oberta d'ús d'informació - Catalunya)")
    return None, None
def meteo_france():
    os.makedirs(f"{cache}/meteo", exist_ok=True)
    try:
        if not os.path.exists(f"{cache}/meteo/stations.geojson"):
            open(f"{cache}/meteo/stations.geojson", "wb").write(get(f"{METEO}/liste_fiches_clim.geojson"))
        stations = json.load(open(f"{cache}/meteo/stations.geojson"))["features"]
        lat, lon = sum(lats) / len(lats), sum(lons) / len(lons)
        def km(f):
            slon, slat = f["geometry"]["coordinates"][:2]
            return math.hypot((slon - lon) * 111.32 * math.cos(math.radians(lat)), (slat - lat) * 110.54)
        height = sum(ys) / len(ys)
        # Of the eight nearest that say it, the one nearest in distance and in height (100 m as much as a km).
        found = []
        for f in sorted(stations, key=km)[:8]:
            num = f["properties"]["num"]
            path = f"{cache}/meteo/FICHECLIM_{num}.data"
            if not os.path.exists(path): open(path, "wb").write(get(f"{METEO}/FICHECLIM_{num}.data"))
            sheet = climate_sheet(open(path, encoding="utf-8", errors="replace").read())
            if sheet is not None: found.append((km(f) + abs(sheet[1] - height) / 100.0, km(f), num, sheet))
        if found:
            _, away, num, (station, altitude, temperatures, rain, lows, highs) = min(found)
            print(f"the weather: {station} ({num}), {away:.1f} km away, {altitude:.0f} m against the route's {height:.0f} m")
            return said_normals(station, altitude, height, temperatures, rain, lows, highs)
    except Exception as error:
        print(f"Météo-France does not answer ({error}): the route goes without its weather")
    return None
climate, credit = normals()
if climate: sources = sources + [credit]

# ---------------------------------------------------------------- the file
b64 = lambda data: base64.b64encode(bytes(data)).decode()
route = {
    "format": 1,
    "name": name,
    "country": region,
    "sources": sources,
    "closed": closed,
    "length": round(LENGTH, 1),
    "climb": round(climb, 1),
    "base": BASE,
    "line": [[round(x, 2), round(z, 2), round(y - BASE, 2)] for (x, z), y in zip(pts, ys)],
    "geo": geo,
    "grid": {"x0": X0, "z0": Z0, "cell": CELL, "nx": NX, "nz": NZ,
             "heights": b64(struct.pack(f"<{len(heights)}h", *[int(round((h - BASE) * 10)) for h in heights])),
             "cover": b64(cover), "detail": b64(detail),
             **({"fine": {"cells": b64(struct.pack(f"<{len(fine_steps)}I", *sorted(fine_steps))),
                          "steps": b64([fine_steps[c] for c in sorted(fine_steps)]),
                          "offsets": b64(struct.pack(f"<{len(fine_offsets)}h", *fine_offsets))}} if fine_steps else {})},
    "buildings": buildings,
    "trees": [[round(x, 1), round(z, 1), round(h, 1), k] for x, z, h, k in trees],
    "roads": roads,
    "landmarks": landmarks,
    "wires": wires,
    "signs": signs,
    "places": places,
}
if SRC.climate != "temperate": route["climate"] = SRC.climate
if any(tree_species): route["tree_species"] = tree_species
if waterworks: route["waterworks"] = waterworks
if climate: route["normals"] = climate
if fences: route["fences"] = fences
# The voltage of each power line, kV, in the order of `wires` (0 unknown); and the distribution network's lines, as
# their supports (crates/world, PowerLine).
if any(wire_kv): route["wire_kv"] = wire_kv
if power: route["power"] = power
if markings: route["markings"] = markings
if road_signs: route["road_signs"] = road_signs
if off_asphalt:
    # From this point of the line on, this surface.
    route["surfaces"] = [[i, s] for i, s in enumerate(surface) if i == 0 or s != surface[i - 1]]
# What kind of road it is and how wide (0: not measured), the same way; a file says nothing of a road that is
# two lanes all along, nor of one nobody measured.
if any(profile): route["profiles"] = [[i, k] for i, k in enumerate(profile) if i == 0 or k != profile[i - 1]]
if any(carriageway): route["widths"] = [[i, w] for i, w in enumerate(carriageway) if i == 0 or w != carriageway[i - 1]]
if any(road_speed): route["speeds"] = [[i, v] for i, v in enumerate(road_speed) if i == 0 or v != road_speed[i - 1]]
# Where the road is on a bridge: from a point of the line to another (to one before it, round the start of a loop).
def said_of_bridge(first, last):
    name, arches, high = bridge_of([wrap(i) for i in range(first, first + ((last - first) % count_pts if closed else last - first) + 1)])
    return {"from": first, "to": last, **({"style": "arches"} if arches else {}), **({"name": name} if name else {}),
            "high": round(high, 1)}
# Where the road is on a bridge, and what it is (crates/world, Bridge): of masonry arches, its name, how high.
if bridges: route["bridges"] = [said_of_bridge(first, last) for first, last in bridges]
# Where it goes through a tunnel, the same way; the ground over it is the hill's.
if tunnels: route["tunnels"] = [{"from": at[0], "to": at[-1]} for at, _, _ in tunnels]
# Where it runs on a greenway, a cycle path or a track no car takes, 200 m at least (a few metres of road between
# two are none): where cyclists ride, the same way.
quiet = [along_road[i] is not None and bool(roads_known[along_road[i]].get("greenway")) for i in range(count_pts)]
for first, number in (stretches([not q for q in quiet]) if any(quiet) else []):
    if number <= 10 and not (not closed and (first == 0 or first + number == count_pts)):
        for j in range(number): quiet[(first + j) % count_pts] = True
greenways = [(first, (first + number - 1) % count_pts) for first, number in (stretches(quiet) if any(quiet) else [])
             if number * step >= 200.0 and number < count_pts]
if greenways: route["greenways"] = [{"from": first, "to": last} for first, last in greenways]
if railways: route["railways"] = railways
# What is known of each building's looks, building by building (crates/world, Style); nothing when nothing is.
if any(style != [0, 0, 0, 0, -1] for style in styles): route["styles"] = styles
# The colour of each building's roof as the orthophotos show it, put right: 0xRRGGBB, -1 unknown.
if any(roof >= 0 for roof in roofs): route["roofs"] = roofs
# The shape of each building's roof as the LiDAR saw it: 0 flat, 1 two slopes the long way, 2 across, 3 hipped, -1
# unknown (crates/world, Style::shape).
if any(shape >= 0 for shape in shapes): route["roof_shapes"] = shapes
if cemeteries: route["cemeteries"] = [[[round(x, 1), round(z, 1)] for x, z in ring[:-1]] for ring in cemeteries]
# Car parks: their outlines (crates/world, `car_parks`).
if car_parks: route["car_parks"] = [[[round(x, 1), round(z, 1)] for x, z in ring[:-1]] for ring in car_parks]
# Campsites: their outlines (crates/world, `campsites`).
if campsites: route["campsites"] = [[[round(x, 1), round(z, 1)] for x, z in ring[:-1]] for ring in campsites]
# Points of interest (crates/world, Poi): a kind, where, and the name of a café, a restaurant, a bar or a shop.
if pois: route["pois"] = pois
# Outdoor pools: their outlines (crates/world, `pools`).
if pools: route["pools"] = pools
# Walls: their lines, and whether they hold the ground up (crates/world, Wall).
if walls: route["walls"] = walls
# Tennis courts and football pitches: their kind and outline (crates/world, Pitch).
if pitches: route["pitches"] = pitches
# Roundabouts: the middle of each ring, the radius of its middle line, its width (crates/world, Roundabout).
if round_abouts: route["roundabouts"] = round_abouts
json.dump(route, open(out_path, "w"), ensure_ascii=False, separators=(",", ":"))
print(f"wrote {out_path}: {os.path.getsize(out_path) / 1e6:.1f} MB; grid {NX}x{NZ} cells of {CELL:.0f} m, base {BASE} m, {benched} nodes benched under the road, {carved} lowered again")
