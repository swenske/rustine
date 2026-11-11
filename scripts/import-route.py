#!/usr/bin/env python3
"""Turns a GPX track into a Rustine route: the road, the relief around it and what stands on it.

    import-route.py TRACK.gpx OUT.json [CACHE_DIR] [--name NAME]

The route is called NAME, or as the track is in the GPX file.

Everything comes from public data of the French mapping agency (IGN, Licence Ouverte 2.0), fetched once
into CACHE_DIR (default: OUT.json's name + ".cache") from its Géoplateforme, for the track's surroundings:
- the relief: RGE ALTI, terrain and surface (with trees and roofs), 5 m;
- BD TOPO: buildings and their heights, woods, hedges, roads, streams and ponds, pylons and power lines,
  water towers, steeples and crosses, the names of the places;
- the Registre parcellaire graphique: every field, with what grows in it.
So it works for tracks in France. Standard library only. The route file is described in crates/world.

What is asked of the servers is a rectangle around the track, 800 m wider and rounded to 100 m.
"""
import array, base64, json, math, os, random, re, struct, sys, time, urllib.parse, urllib.request

args, name_given = sys.argv[1:], None
if "--name" in args[:-1]:
    name_given = args[args.index("--name") + 1]
    del args[args.index("--name"):args.index("--name") + 2]
if len(args) < 2 or any(a.startswith("--") for a in args):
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

def l93(lat, lon):
    n, C, xs, ys, e, lon0 = 0.7256077650532670, 11754255.426096, 700000.0, 12655612.049876, 0.0818191910428158, math.radians(3.0)
    phi, lam = math.radians(lat), math.radians(lon)
    L = math.log(math.tan(math.pi / 4 + phi / 2) * ((1 - e * math.sin(phi)) / (1 + e * math.sin(phi))) ** (e / 2))
    R = C * math.exp(-n * L); g = n * (lam - lon0)
    return xs + R * math.sin(g), ys - R * math.cos(g)

def load(name):
    return json.load(open(f"{cache}/{name}.json"))

LAYERS = {"batiment": "BDTOPO_V3:batiment", "vegetation": "BDTOPO_V3:zone_de_vegetation", "haie": "BDTOPO_V3:haie",
          "route": "BDTOPO_V3:troncon_de_route", "eau": "BDTOPO_V3:surface_hydrographique", "cours": "BDTOPO_V3:troncon_hydrographique",
          "ponctuel": "BDTOPO_V3:construction_ponctuelle", "pylone": "BDTOPO_V3:pylone", "ligne": "BDTOPO_V3:ligne_electrique",
          "reservoir": "BDTOPO_V3:reservoir", "habitation": "BDTOPO_V3:zone_d_habitation", "cimetiere": "BDTOPO_V3:cimetiere",
          "sport": "BDTOPO_V3:terrain_de_sport",
          "rpg": "IGNF_RPG_PARCELLES-AGRICOLES-CATEGORISEES_2024:parcelles_agricole_categorisees_2024"}
RASTERS = {"mnt": "ELEVATION.ELEVATIONGRIDCOVERAGE.HIGHRES", "mns": "ELEVATION.ELEVATIONGRIDCOVERAGE.HIGHRES.MNS"}

def get(url):
    for attempt in range(3):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "rustine-import-route"}), timeout=120) as r:
                return r.read()
        except Exception:
            if attempt == 2: raise
            time.sleep(3)

def fetch(bbox):
    """Downloads what the cache lacks for this rectangle (Lambert-93 metres)."""
    os.makedirs(cache, exist_ok=True)
    w, h = (bbox[2] - bbox[0]) // RES, (bbox[3] - bbox[1]) // RES
    box = ",".join(str(v) for v in bbox)
    for name, layer in RASTERS.items():
        if os.path.exists(f"{cache}/{name}.bil"): continue
        q = {"SERVICE": "WMS", "VERSION": "1.3.0", "REQUEST": "GetMap", "LAYERS": layer, "STYLES": "", "CRS": "EPSG:2154",
             "BBOX": box, "WIDTH": str(w), "HEIGHT": str(h), "FORMAT": "image/x-bil;bits=32"}
        data = get("https://data.geopf.fr/wms-r/wms?" + urllib.parse.urlencode(q))
        if len(data) != w * h * 4: sys.exit(f"{layer}: not the raster asked for: {data[:200]!r}")
        open(f"{cache}/{name}.bil", "wb").write(data)
        print(f"fetched {name}: {w} x {h} heights")
    for name, layer in LAYERS.items():
        if os.path.exists(f"{cache}/{name}.json"): continue
        features, start = [], 0
        while True:
            q = {"SERVICE": "WFS", "VERSION": "2.0.0", "REQUEST": "GetFeature", "TYPENAMES": layer, "SRSNAME": "EPSG:2154",
                 "BBOX": box + ",EPSG:2154", "OUTPUTFORMAT": "application/json", "COUNT": "1000", "STARTINDEX": str(start)}
            page = json.loads(get("https://data.geopf.fr/wfs/ows?" + urllib.parse.urlencode(q)))["features"]
            features += page
            if len(page) < 1000: break
            start += 1000
        json.dump(features, open(f"{cache}/{name}.json", "w"))
        print(f"fetched {name}: {len(features)}")
    json.dump({"bbox": bbox, "w": w, "h": h, "res": RES}, open(f"{cache}/dem.json", "w"))

text = open(gpx_path, encoding="utf-8").read()
track_l93 = [l93(float(a), float(b)) for a, b in re.findall(r'<trkpt[^>]*lat="([-0-9.]+)"[^>]*lon="([-0-9.]+)"', text)]
if len(track_l93) < 2:
    sys.exit("no track in this GPX file")
if not os.path.exists(f"{cache}/dem.json"):
    es, ns = [p[0] for p in track_l93], [p[1] for p in track_l93]
    fetch([int(math.floor((min(es) - PAD) / 100) * 100), int(math.floor((min(ns) - PAD) / 100) * 100),
           int(math.ceil((max(es) + PAD) / 100) * 100), int(math.ceil((max(ns) + PAD) / 100) * 100)])

# ---------------------------------------------------------------- the area and its relief
dem = json.load(open(f"{cache}/dem.json"))
XMIN, YMIN, XMAX, YMAX = dem["bbox"]; W, H = dem["w"], dem["h"]
E0, N0 = (XMIN + XMAX) / 2, (YMIN + YMAX) / 2
X0, Z0 = XMIN - E0, N0 - YMAX            # the north-west corner, in local metres (x east, z south)
def local(e, n): return e - E0, N0 - n
MNT = array.array("f"); MNT.frombytes(open(f"{cache}/mnt.bil", "rb").read())
MNS = array.array("f"); MNS.frombytes(open(f"{cache}/mns.bil", "rb").read())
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
track = [local(e, n) for e, n in track_l93]
closed = math.dist(track[0], track[-1]) < 30

def densify(points, step):
    out = [points[0]]
    for a, b in zip(points, points[1:]):
        d = math.dist(a, b)
        k = max(1, int(math.ceil(d / step)))
        out += [(a[0] + (b[0] - a[0]) * i / k, a[1] + (b[1] - a[1]) * i / k) for i in range(1, k + 1)]
    return out

roads_raw = load("route")
class Hash:
    def __init__(self, size): self.size, self.cells = size, {}
    def key(self, x, z): return int(math.floor(x / self.size)), int(math.floor(z / self.size))
    def add(self, x, z, item): self.cells.setdefault(self.key(x, z), []).append(item)
    def near(self, x, z, reach=1):
        kx, kz = self.key(x, z)
        for i in range(kx - reach, kx + reach + 1):
            for j in range(kz - reach, kz + reach + 1):
                yield from self.cells.get((i, j), ())

road_pts = Hash(25.0)
for n, f in enumerate(roads_raw):
    p = f["properties"]
    if p.get("nature") in ("Type autoroutier", "Bretelle") or p.get("etat_de_l_objet") not in (None, "En service"):
        continue
    pts = [(*local(c[0], c[1]), c[2] if len(c) > 2 else None) for c in f["geometry"]["coordinates"]]
    above = p.get("position_par_rapport_au_sol") not in (None, "0")
    for a, b in zip(pts, pts[1:]):
        d = math.dist(a[:2], b[:2])
        if d < 0.01: continue
        k = max(1, int(math.ceil(d / 3.0)))
        ux, uz = (b[0] - a[0]) / d, (b[1] - a[1]) / d
        for i in range(k + 1):
            t = i / k
            y = None if a[2] is None or b[2] is None else a[2] + (b[2] - a[2]) * t
            road_pts.add(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, y, ux, uz, above, n))

dense = densify(track, 5.0)
snapped, on_bridge, bridge_y, used = [], [], [], {}
for i, (x, z) in enumerate(dense):
    j0, j1 = max(i - 1, 0), min(i + 1, len(dense) - 1)
    dx, dz = dense[j1][0] - dense[j0][0], dense[j1][1] - dense[j0][1]
    dl = math.hypot(dx, dz) or 1.0
    dx, dz = dx / dl, dz / dl
    best = None
    for (rx, rz, ry, ux, uz, above, n) in road_pts.near(x, z):
        d = math.hypot(rx - x, rz - z)
        if d < 22.0 and abs(ux * dx + uz * dz) > 0.6 and (best is None or d < best[0]):
            best = (d, rx, rz, ry, above, n)
    if best:
        snapped.append((best[1], best[2])); on_bridge.append(best[4]); bridge_y.append(best[3]); used[best[5]] = used.get(best[5], 0) + 1
    else:
        snapped.append((x, z)); on_bridge.append(False); bridge_y.append(None)
moved = sorted(math.dist(a, b) for a, b in zip(dense, snapped))
print(f"track: {len(track)} points, {'closed' if closed else 'open'}; snapped {sum(1 for d in moved if d > 0)} of {len(dense)} samples to the roads, median move {moved[len(moved)//2]:.1f} m, largest {moved[-1]:.1f} m")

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

if closed: snapped = snapped[:-1]; on_bridge = on_bridge[:-1]; bridge_y = bridge_y[:-1]
line = smooth(snapped, 3, closed)
# Resample along the smoothed line, every STEP metres.
ring = line + [line[0]] if closed else line
cum = [0.0]
for a, b in zip(ring, ring[1:]): cum.append(cum[-1] + math.dist(a, b))
LENGTH = cum[-1]
count = int(round(LENGTH / STEP))
step = LENGTH / count
pts, bridge_at, seg = [], [], 0
for i in range(count if closed else count + 1):
    s = i * step
    while seg < len(cum) - 2 and cum[seg + 1] < s: seg += 1
    t = (s - cum[seg]) / max(cum[seg + 1] - cum[seg], 1e-9)
    a, b = ring[seg], ring[seg + 1]
    pts.append((a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t))
    k = min(seg, len(on_bridge) - 1)
    bridge_at.append(bridge_y[k] if on_bridge[k] else None)
# A bridge is one when its deck is well above the ground: over a stream in a pipe, the road is on the ground.
bridge_at = [by if by is not None and by - sample(MNT, x, z) > 1.0 else None for (x, z), by in zip(pts, bridge_at)]
# Heights: the terrain's, the road's own on a bridge; then smoothed, as a road is.
raw_y = [by if by is not None else sample(MNT, x, z) for (x, z), by in zip(pts, bridge_at)]
# Twice over some forty metres each way: a road has no kinks.
ys = [v[0] for v in smooth(smooth([(y,) for y in raw_y], 9, closed), 9, closed)]
climb = sum(max(0.0, ys[(i + 1) % len(ys)] - ys[i]) for i in range(len(ys) - (0 if closed else 1)))
grades = [(ys[(i + 1) % len(ys)] - ys[i - 1]) / (2 * step) for i in range(len(ys))]
print(f"route: {LENGTH/1000:.2f} km, {len(pts)} points, {min(ys):.0f}..{max(ys):.0f} m, climb {climb:.0f} m, steepest {max(grades)*100:.1f} % up / {min(grades)*100:.1f} % down, {sum(1 for b in bridge_at if b is not None)} points on bridges")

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

def off_the_line(x, z, reach=1):
    """How far (x, z) is from the route's line, the nearest of the route's points, the way from the line to
    (x, z), and the side of the road it is on (1 or -1)."""
    near = (1e9, -1)
    for i in route_hash.near(x, z, reach):
        d = math.hypot(pts[i][0] - x, pts[i][1] - z)
        if d < near[0]: near = (d, i)
    if near[1] < 0: return 1e9, -1, 0.0, 0.0, 1
    d, px, pz, a, b = min(to_segment(x, z, pts[a], pts[b]) + (a, b) for a, b in beside(near[1]))
    dx, dz = pts[b][0] - pts[a][0], pts[b][1] - pts[a][1]
    if d > 1e-6: return d, near[1], (x - px) / d, (z - pz) / d, (1 if dx * (z - pz) - dz * (x - px) >= 0 else -1)
    l = math.hypot(dx, dz) or 1.0                                     # on the line itself: say, to one side
    return 0.0, near[1], dz / l, -dx / l, -1

def route_distance(x, z, reach=1):
    return off_the_line(x, z, reach)[:2]

# ---------------------------------------------------------------- the terrain: heights at the nodes, a bench under the road
heights = [0.0] * ((NX + 1) * (NZ + 1))
for j in range(NZ + 1):
    for i in range(NX + 1):
        heights[j * (NX + 1) + i] = sample(MNT, X0 + i * CELL, Z0 + j * CELL)
FLAT, BLEND = ROAD_HALF + CELL * 1.45, ROAD_HALF + CELL * 4.0
benched = 0
for j in range(NZ + 1):
    for i in range(NX + 1):
        x, z = X0 + i * CELL, Z0 + j * CELL
        d, k = route_distance(x, z, 2)
        if d < BLEND and bridge_at[k] is None:
            t = 0.0 if d <= FLAT else (d - FLAT) / (BLEND - FLAT)
            t = t * t * (3 - 2 * t)
            heights[j * (NX + 1) + i] = (ys[k] - 0.12) * (1 - t) + heights[j * (NX + 1) + i] * t
            benched += 1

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
        (a, b) = next(beside(i))
        dx, dz = pts[b][0] - pts[a][0], pts[b][1] - pts[a][1]
        l = math.hypot(dx, dz) or 1.0
        for off in (-ROAD_HALF - SHOULDER, -ROAD_HALF, -ROAD_HALF / 2, 0.0, ROAD_HALF / 2, ROAD_HALF, ROAD_HALF + SHOULDER):
            px, pz = x - dz / l * off, z + dx / l * off
            over = ground(px, pz) - (ys[i] - 0.1)
            if over > 1e-6:
                ci, cj = min(max(int((px - X0) / CELL), 0), NX - 1), min(max(int((pz - Z0) / CELL), 0), NZ - 1)
                drop = math.ceil(over * 10) / 10
                for k in (cj * (NX + 1) + ci, cj * (NX + 1) + ci + 1, (cj + 1) * (NX + 1) + ci, (cj + 1) * (NX + 1) + ci + 1):
                    heights[k] -= drop
                carved += 1; again = True
    if not again: break

# How far from the route, per 40 m block: what is worth detail.
BLOCK = 40.0
BX, BZ = int(math.ceil((XMAX - XMIN) / BLOCK)), int(math.ceil((YMAX - YMIN) / BLOCK))
coarse = pts[::5]
far = [min(math.hypot(px - (X0 + (i + 0.5) * BLOCK), pz - (Z0 + (j + 0.5) * BLOCK)) for px, pz in coarse) for j in range(BZ) for i in range(BX)]
def distance_class(x, z):
    i, j = min(max(int((x - X0) / BLOCK), 0), BX - 1), min(max(int((z - Z0) / BLOCK), 0), BZ - 1)
    return far[j * BX + i]

# ---------------------------------------------------------------- what covers the ground, per cell
GRASS, CROP, MEADOW, FOREST, WATER, GARDEN, ORCHARD, FALLOW, SPORT, CEMETERY = range(10)
cover = bytearray(NX * NZ)          # GRASS
detail = bytearray(NX * NZ)         # low 4 bits: a tint within the class; high 4 bits: a shade per parcel

def rings_of(feature):
    g = feature["geometry"]
    polys = g["coordinates"] if g["type"] == "MultiPolygon" else [g["coordinates"]]
    for poly in polys:
        yield [[local(c[0], c[1]) for c in ring] for ring in poly]

def fill(poly, cell, x0, z0, nx, nz, paint):
    """Scan-line fill of a polygon (outer ring and holes, even-odd) over a grid of cells, by their centres."""
    zs = [p[1] for ring in poly for p in ring]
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
stats = {}
for f in load("rpg"):
    code = (f["properties"].get("code_cultu") or "").upper()
    shade = random.randrange(16)
    if code in MEADOWS: kind, tint = MEADOW, 0
    elif code.startswith("J"): kind, tint = FALLOW, 0
    elif code in ("VRC", "VRG", "PVP"): kind, tint = ORCHARD, 0
    else: kind, tint = CROP, CROPS.get(code, 9)
    stats[(kind, tint)] = stats.get((kind, tint), 0) + 1
    def paint(k, kind=kind, value=(shade << 4) | tint): cover[k] = kind; detail[k] = value
    for poly in rings_of(f): fill(poly, CELL, X0, Z0, NX, NZ, paint)
print("crop parcels by (class, tint):", sorted(stats.items()))

hedge_polys = []
for f in load("vegetation"):
    nature = f["properties"].get("nature") or ""
    if nature == "Haie":
        hedge_polys.append(f); continue
    if nature == "Verger": kind, tint = ORCHARD, 0
    elif "conif" in nature.lower(): kind, tint = FOREST, 2
    elif "mixte" in nature.lower(): kind, tint = FOREST, 1
    elif nature in ("Bois", "Peupleraie") or nature.startswith("Forêt"): kind, tint = FOREST, 0
    else: kind, tint = GRASS, 1                      # heath and the like
    shade = random.randrange(16)
    def paint(k, kind=kind, value=(shade << 4) | tint): cover[k] = kind; detail[k] = value
    for poly in rings_of(f): fill(poly, CELL, X0, Z0, NX, NZ, paint)
for name_, kind in (("sport", SPORT), ("cimetiere", CEMETERY), ("eau", WATER)):
    for f in load(name_):
        if name_ == "sport" and "terrain" not in (f["properties"].get("nature") or "").lower(): continue
        def paint(k, kind=kind): cover[k] = kind; detail[k] = 0
        for poly in rings_of(f): fill(poly, CELL, X0, Z0, NX, NZ, paint)

# The verge: grass along the road, whatever grows behind it. Water stays under a bridge, and nowhere else
# does it come up to the road.
for j in range(NZ):
    for i in range(NX):
        d, k = route_distance(X0 + i * CELL, Z0 + j * CELL)
        if cover[j * NX + i] == WATER:
            if d >= ROAD_HALF + SHOULDER + CELL or bridge_at[k] is not None: continue
        elif d >= ROAD_HALF + 6.5: continue
        cover[j * NX + i] = GRASS; detail[j * NX + i] = 8 << 4

# ---------------------------------------------------------------- buildings; the ground around them is garden
KINDS = {"Eglise": 2, "Chapelle": 3, "Château": 4, "Tour, donjon": 5}
buildings, pushed, removed = [], 0, 0
CLEAR = ROAD_HALF + SHOULDER + 0.35                  # from the road's middle to the nearest wall

def off_the_road(ring):
    """The outline, moved back if need be until no wall of it is on the road or its shoulders: the route's road
    is wider than many a village street. None when the road goes through the building."""
    moved = 0.0
    for _ in range(6):
        cx, cz = sum(x for x, _ in ring[:-1]) / (len(ring) - 1), sum(z for _, z in ring[:-1]) / (len(ring) - 1)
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
roof_mask = bytearray(W * H)                         # at the rasters' own 5 m: where a roof is, a tree is not
def area_of(ring): return abs(sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(ring, ring[1:]))) / 2
for f in load("batiment"):
    p = f["properties"]
    for poly in rings_of(f):
        ring = poly[0]
        area = area_of(ring)
        if area < 14: continue
        def mark(k): roof_mask[k] = 1
        fill([[(x, z) for x, z in ring]], RES, X0, Z0, W, H, mark)
        for x, z in ring:                            # and the pixels its corners touch
            c, r = int((x - X0) / RES), int((z - Z0) / RES)
            if 0 <= c < W and 0 <= r < H: roof_mask[r * W + c] = 1
        ring, moved = off_the_road(ring)
        if ring is None:
            removed += 1; continue
        if moved: pushed += 1
        if p.get("nature") in KINDS: kind = KINDS[p["nature"]]
        elif p.get("usage_1") in ("Agricole", "Industriel") or p.get("nature", "").startswith("Industriel"): kind = 1
        elif p.get("construction_legere") or p.get("usage_1") == "Annexe": kind = 6
        else: kind = 0
        height = p.get("hauteur") or (3.0 if kind == 6 else 6.0)
        buildings.append([kind, round(max(2.2, min(height, 30.0)), 1), [[round(x, 1), round(z, 1)] for x, z in ring[:-1]]])
        cx, cz = sum(x for x, _ in ring[:-1]) / (len(ring) - 1), sum(z for _, z in ring[:-1]) / (len(ring) - 1)
        reach = 1 + int(math.sqrt(area) / CELL / 2)
        ci, cj = int((cx - X0) / CELL), int((cz - Z0) / CELL)
        for j in range(cj - reach, cj + reach + 1):
            for i in range(ci - reach, ci + reach + 1):
                if 0 <= i < NX and 0 <= j < NZ and cover[j * NX + i] in (GRASS, MEADOW, FALLOW):
                    cover[j * NX + i] = GARDEN; detail[j * NX + i] = random.randrange(16) << 4
print(f"buildings: {pushed} moved back from the road, {removed} left out (the road goes through them)")
print(f"buildings: {len(buildings)} kept; kinds {sorted((k, sum(1 for b in buildings if b[0] == k)) for k in set(b[0] for b in buildings))}")

# ---------------------------------------------------------------- trees: forests, hedges, orchards, and what stands alone
def canopy(x, z): return sample(MNS, x, z) - sample(MNT, x, z)
trees = []                                            # x, z, height, kind (0 broadleaf, 1 conifer, 2 hedge, 3 orchard)
for j in range(NZ):
    for i in range(NX):
        k = j * NX + i
        if cover[k] not in (FOREST, ORCHARD): continue
        x, z = X0 + (i + 0.5) * CELL, Z0 + (j + 0.5) * CELL
        d = distance_class(x, z)
        if cover[k] == ORCHARD:
            if d < 700:
                for ox in (-2.5, 2.5):
                    for oz in (-2.5, 2.5): trees.append((x + ox, z + oz, 3.5 + random.random(), 3))
            continue
        share = 2.2 if d < 120 else 1.0 if d < 320 else 0.35 if d < 800 else 0.09
        n = int(share) + (1 if random.random() < share - int(share) else 0)
        tint = detail[k] & 15
        for _ in range(n):
            tx, tz = x + (random.random() - 0.5) * CELL, z + (random.random() - 0.5) * CELL
            h = canopy(tx, tz)
            h = min(max(h if h > 4 else 9 + random.random() * 8, 6.0), 30.0)
            conifer = tint == 2 or (tint == 1 and random.random() < 0.45)
            trees.append((tx, tz, h, 1 if conifer else 0))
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
hedge_lines = [[local(c[0], c[1]) for c in f["geometry"]["coordinates"]] for f in load("haie")]
for f in hedge_polys:
    for poly in rings_of(f): hedge_lines.append(poly[0])
for points in hedge_lines:
    mid = points[len(points) // 2]
    d = distance_class(*mid)
    if d > 900: continue
    for x, z in along(points, 4.5 if d < 300 else 9.0):
        h = canopy(x, z)
        trees.append((x + random.uniform(-1, 1), z + random.uniform(-1, 1), min(max(h if h > 1.5 else 3.5, 2.5), 14.0), 2))
hedge_trees = len(trees) - forest_trees
# What stands alone: the surface model says a crown where neither a roof nor a wood is.
lone = 0
for r in range(2, H - 2, 2):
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
        trees.append((x + random.uniform(-1.5, 1.5), z + random.uniform(-1.5, 1.5), min(best, 28.0), 0)); lone += 1
# None on the road itself.
trees = [t for t in trees if route_distance(t[0], t[1])[0] > ROAD_HALF + 1.2]
print(f"trees: {len(trees)} ({forest_trees} in woods, {hedge_trees} in hedges, {lone} standing alone)")

# ---------------------------------------------------------------- the other roads, the streams, what stands out
ROADS = {"Route à 1 chaussée": 0, "Route à 2 chaussées": 0, "Rond-point": 0, "Type autoroutier": 1, "Bretelle": 1, "Route empierrée": 2, "Chemin": 2, "Sentier": 3}
roads, dropped = [], 0
for n, f in enumerate(roads_raw):
    p = f["properties"]
    kind = ROADS.get(p.get("nature"))
    if kind is None: continue
    coords = f["geometry"]["coordinates"]
    points = [local(c[0], c[1]) for c in coords]
    on_route = sum(1 for x, z in densify(points, 4.0) if route_distance(x, z)[0] < 6.5)
    if on_route > 0.6 * len(densify(points, 4.0)):
        dropped += 1; continue
    width = p.get("largeur_de_chaussee") or {0: 5.0, 1: 8.0, 2: 3.0, 3: 1.2}[kind]
    road = {"kind": kind, "width": float(width), "points": [[round(x, 1), round(z, 1)] for x, z in points]}
    if p.get("position_par_rapport_au_sol") not in (None, "0") and len(coords[0]) > 2:
        road["heights"] = [round(c[2] - BASE, 2) for c in coords]      # a bridge: its own heights, not the ground's
    roads.append(road)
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
for f in load("cours"):
    p = f["properties"]
    if p.get("nature") != "Ecoulement naturel" or p.get("position_par_rapport_au_sol") not in (None, "0"): continue
    width = 2.2 if p.get("persistance") == "Permanent" else 1.0
    points, moved = beside_the_road([local(c[0], c[1]) for c in f["geometry"]["coordinates"]], width / 2)
    streams_moved += 1 if moved else 0
    if len(points) > 1:
        roads.append({"kind": 4, "width": width, "points": [[round(x, 1), round(z, 1)] for x, z in points]})
print(f"roads: {sum(1 for r in roads if r['kind'] < 4)} drawn, {dropped} under the route, {sum(1 for r in roads if r['kind'] == 4)} streams ({streams_moved} moved off the road)")

landmarks = []
def centre(feature):
    ring = next(rings_of(feature))[0]
    return sum(x for x, _ in ring[:-1]) / (len(ring) - 1), sum(z for _, z in ring[:-1]) / (len(ring) - 1)
for f in load("pylone"):
    x, z = local(*f["geometry"]["coordinates"][:2])
    landmarks.append({"kind": "pylon", "x": round(x, 1), "z": round(z, 1), "height": float(f["properties"].get("hauteur") or 27.0)})
for f in load("reservoir"):
    if "Château d'eau" != f["properties"].get("nature"): continue
    x, z = centre(f)
    landmarks.append({"kind": "water_tower", "x": round(x, 1), "z": round(z, 1), "height": float(f["properties"].get("hauteur") or 30.0)})
for f in load("ponctuel"):
    kind = {"Croix": "cross", "Clocher": "steeple", "Cheminée": "chimney", "Antenne": "antenna"}.get(f["properties"].get("nature"))
    if not kind: continue
    x, z = local(*f["geometry"]["coordinates"][:2])
    h = f["properties"].get("hauteur") or {"cross": 3.0, "steeple": max(18.0, min(canopy(x, z), 45.0)), "chimney": max(12.0, min(canopy(x, z), 40.0)), "antenna": max(15.0, min(canopy(x, z), 45.0))}[kind]
    landmarks.append({"kind": kind, "x": round(x, 1), "z": round(z, 1), "height": round(float(h), 1)})
wires = [[[round(x, 1), round(z, 1)] for x, z in (local(c[0], c[1]) for c in f["geometry"]["coordinates"])] for f in load("ligne")]

# ---------------------------------------------------------------- names: where the route enters a place
def inside(poly, x, z):
    hit = False
    for ring in poly:
        for a, b in zip(ring, ring[1:]):
            if (a[1] <= z) != (b[1] <= z) and x < a[0] + (z - a[1]) / (b[1] - a[1]) * (b[0] - a[0]): hit = not hit
    return hit
zones = []
for f in load("habitation"):
    p = f["properties"]
    if p.get("nature") not in ("Lieu-dit habité", "Quartier", "Château") or not p.get("toponyme"): continue
    for poly in rings_of(f): zones.append((int(p.get("importance") or 6), p["toponyme"], poly))
zones.sort(key=lambda zone: zone[0])
signs, current = [], None
for i, (x, z) in enumerate(pts):
    here = next((nm for _, nm, poly in zones if inside(poly, x, z)), None)
    if here != current and here is not None and (not signs or signs[-1]["name"] != here or i * step - signs[-1]["at"] > 800):
        signs.append({"at": round(i * step, 1), "name": here})
    current = here
places = [{"name": p["toponyme"], "x": round(cx, 1), "z": round(cz, 1), "importance": int(p.get("importance") or 6)}
          for f in load("habitation") for p in [f["properties"]] if p.get("toponyme") for cx, cz in [centre(f)]]
print("places on the way:", len(signs), "| landmarks:", sorted((k, sum(1 for l in landmarks if l["kind"] == k)) for k in set(l["kind"] for l in landmarks)), "| power lines:", len(wires))

# ---------------------------------------------------------------- the file
b64 = lambda data: base64.b64encode(bytes(data)).decode()
route = {
    "format": 1,
    "name": name,
    "sources": ["IGN: RGE ALTI, BD TOPO, Registre parcellaire graphique (Licence Ouverte 2.0)"],
    "closed": closed,
    "length": round(LENGTH, 1),
    "climb": round(climb, 1),
    "base": BASE,
    "line": [[round(x, 2), round(z, 2), round(y - BASE, 2)] for (x, z), y in zip(pts, ys)],
    "grid": {"x0": X0, "z0": Z0, "cell": CELL, "nx": NX, "nz": NZ,
             "heights": b64(struct.pack(f"<{len(heights)}h", *[int(round((h - BASE) * 10)) for h in heights])),
             "cover": b64(cover), "detail": b64(detail)},
    "buildings": buildings,
    "trees": [[round(x, 1), round(z, 1), round(h, 1), k] for x, z, h, k in trees],
    "roads": roads,
    "landmarks": landmarks,
    "wires": wires,
    "signs": signs,
    "places": places,
}
json.dump(route, open(out_path, "w"), ensure_ascii=False, separators=(",", ":"))
print(f"wrote {out_path}: {os.path.getsize(out_path) / 1e6:.1f} MB; grid {NX}x{NZ} cells of {CELL:.0f} m, base {BASE} m, {benched} nodes benched under the road, {carved} lowered again")
