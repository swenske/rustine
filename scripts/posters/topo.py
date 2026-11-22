"""The Col du Lurenberg as a topographic map: a shaded raster and SVG paths.

Usage: python3 topo.py ROUTE.json OUT_DIR [SCALE]
ROUTE.json is the file the game writes into its data directory's
`generated/` (crates/game/src/listenbourg.rs). Writes OUT_DIR/relief.ppm
(then `convert relief.ppm -quality 88 relief.webp`), OUT_DIR/contours.svg
(the contour lines and the village's houses, laid over the relief) and
OUT_DIR/topo.json (the road, its markers and the places, which the poster
draws itself). SCALE is the relief's pixels to the map's (2, the
canvas's; 7 for an A2 print).
"""
import base64
import json
import sys

import numpy as np

sys.setrecursionlimit(100000)

route, out = sys.argv[1], sys.argv[2]
d = json.load(open(route))
g = d["grid"]
base = d["base"]
nx, nz, cell, x0, z0 = g["nx"], g["nz"], g["cell"], g["x0"], g["z0"]
H = np.frombuffer(base64.b64decode(g["heights"]), dtype="<i2").astype(float) / 10 + base
H = H.reshape(nz + 1, nx + 1)
C = np.frombuffer(base64.b64decode(g["cover"]), dtype=np.uint8).reshape(nz, nx) & 15

# The window: the grid's whole width, the road's length with a margin.
W, HT = 600.0, 860.0
s = W / (nx * cell)
wx0 = x0
wz0 = -5560.0  # north edge
wz1 = wz0 + HT / s


def to_svg(x, z):
    return (x - wx0) * s, (z - wz0) * s


# --- The raster: cover tints, shaded by the relief (2x the map). ---
R = int(sys.argv[3]) if len(sys.argv) > 3 else 2
PW, PH = int(W * R), int(HT * R)
px = (np.arange(PW) + 0.5) / (s * R) + wx0
pz = (np.arange(PH) + 0.5) / (s * R) + wz0
gi = np.clip((px - x0) / cell, 0, nx - 1e-6)
gj = np.clip((pz - z0) / cell, 0, nz - 1e-6)
I, J = np.meshgrid(gi, gj)
i0, j0 = I.astype(int), J.astype(int)
fi, fj = I - i0, J - j0
h = (H[j0, i0] * (1 - fi) * (1 - fj) + H[j0, i0 + 1] * fi * (1 - fj)
     + H[j0 + 1, i0] * (1 - fi) * fj + H[j0 + 1, i0 + 1] * fi * fj)
# Shade: light from the north-west, 45 degrees up.
dzdx = np.gradient(h, axis=1) * (s * R)
dzdz = np.gradient(h, axis=0) * (s * R)
nxv, nzv, nyv = -dzdx, -dzdz, np.ones_like(h)
norm = np.sqrt(nxv**2 + nzv**2 + nyv**2)
light = np.array([-1.0, -1.0, 1.414])
light /= np.linalg.norm(light)
shade = (nxv * light[0] + nzv * light[1] + nyv * light[2]) / norm
shade = np.clip(shade, 0, 1)
flat = light[2]
shade = 1.0 + (shade - flat) * 0.55  # around 1 on the flat
tints = {
    0: (236, 233, 205),   # grass
    1: (243, 233, 198),   # crop
    2: (240, 237, 214),   # meadow
    3: (205, 222, 178),   # forest
    4: (168, 208, 220),   # water
    5: (238, 226, 206),   # garden
    10: (226, 226, 190),  # scrub
    13: (232, 222, 204),  # rock
}
cover = C[np.clip(j0, 0, nz - 1), np.clip(i0, 0, nx - 1)]
rgb = np.zeros((PH, PW, 3))
for code in np.unique(cover):
    rgb[cover == code] = tints.get(int(code), tints[0])
# Higher ground a little paler, as on a hypsometric sheet.
lift = np.clip((h - 400) / 1600, 0, 1)[..., None]
rgb = rgb * (1 - 0.18 * lift) + np.array([251, 245, 234]) * 0.18 * lift
rgb = np.clip(rgb * shade[..., None], 0, 255).astype(np.uint8)
with open(f"{out}/relief.ppm", "wb") as f:
    f.write(f"P6 {PW} {PH} 255\n".encode())
    f.write(rgb.tobytes())


# --- Contours: marching squares over the window's rows. ---
def rdp(points, eps):
    if len(points) < 3:
        return points
    a, b = np.array(points[0]), np.array(points[-1])
    ab = b - a
    n = np.hypot(*ab)
    pts = np.array(points[1:-1])
    if n == 0:
        dist = np.hypot(*(pts - a).T)
    else:
        dist = np.abs(ab[0] * (pts[:, 1] - a[1]) - ab[1] * (pts[:, 0] - a[0])) / n
    k = int(np.argmax(dist))
    if dist[k] > eps:
        left = rdp(points[: k + 2], eps)
        right = rdp(points[k + 1:], eps)
        return left[:-1] + right
    return [points[0], points[-1]]


ja = max(0, int((wz0 - 40 - z0) / cell))
jb = min(nz, int((wz1 + 40 - z0) / cell) + 1)
Hs = H[ja: jb + 1]
EDGES = {  # case -> pairs of edges (0 top, 1 right, 2 bottom, 3 left)
    1: [(3, 2)], 2: [(2, 1)], 3: [(3, 1)], 4: [(0, 1)], 5: [(3, 0), (2, 1)],
    6: [(0, 2)], 7: [(3, 0)], 8: [(3, 0)], 9: [(0, 2)], 10: [(3, 2), (0, 1)],
    11: [(0, 1)], 12: [(3, 1)], 13: [(2, 1)], 14: [(3, 2)],
}


def contour(level):
    above = Hs >= level
    tl, tr = above[:-1, :-1], above[:-1, 1:]
    br, bl = above[1:, 1:], above[1:, :-1]
    case = tl * 8 + tr * 4 + br * 2 + bl * 1
    segs = []
    js, iz = np.nonzero((case > 0) & (case < 15))
    for j, i in zip(js.tolist(), iz.tolist()):
        for e1, e2 in EDGES[int(case[j, i])]:
            segs.append((edge_key(j, i, e1), edge_key(j, i, e2)))
    # Chain the segments through the edges they share.
    ends = {}
    for k, (a, b) in enumerate(segs):
        ends.setdefault(a, []).append(k)
        ends.setdefault(b, []).append(k)
    used = [False] * len(segs)
    lines = []
    for k in range(len(segs)):
        if used[k]:
            continue
        used[k] = True
        a, b = segs[k]
        chain = [a, b]
        for direction in (1, 0):
            while True:
                tip = chain[-1] if direction else chain[0]
                nxt = [m for m in ends.get(tip, []) if not used[m]]
                if not nxt:
                    break
                m = nxt[0]
                used[m] = True
                p, q = segs[m]
                other = q if p == tip else p
                if direction:
                    chain.append(other)
                else:
                    chain.insert(0, other)
        lines.append([point(key, level) for key in chain])
    return lines


def edge_key(j, i, e):
    # An edge by its two nodes, sorted: shared by the two cells it parts.
    if e == 0:
        return ((j, i), (j, i + 1))
    if e == 1:
        return ((j, i + 1), (j + 1, i + 1))
    if e == 2:
        return ((j + 1, i), (j + 1, i + 1))
    return ((j, i), (j + 1, i))


def point(key, level):
    (ja_, ia), (jb_, ib) = key
    ha, hb = Hs[ja_, ia], Hs[jb_, ib]
    t = 0.5 if hb == ha else (level - ha) / (hb - ha)
    jj = ja_ + (jb_ - ja_) * t
    ii = ia + (ib - ia) * t
    x = x0 + ii * cell
    z = z0 + (ja + jj) * cell
    return to_svg(x, z)


def path(lines, eps):
    parts = []
    for line in lines:
        pts = rdp([tuple(p) for p in line], eps)
        if len(pts) < 2:
            continue
        span = max(p[0] for p in pts) - min(p[0] for p in pts) + max(p[1] for p in pts) - min(p[1] for p in pts)
        if span < 3:
            continue
        parts.append("M" + " ".join(f"{x:.1f},{y:.1f}" for x, y in pts))
    return "".join(parts)


minor, index = [], []
for level in range(400, 2000, 20):
    d_ = path(contour(level), 0.35)
    if d_:
        (index if level % 100 == 0 else minor).append(d_)

L = d["line"]
road = rdp([to_svg(p[0], p[1]) for p in L], 0.25)
road_d = "M" + " ".join(f"{x:.1f},{y:.1f}" for x, y in road)
marks = {p["number"]: to_svg(p["x"], p["z"]) for p in d["pois"] if p["kind"] == "marker"}
col = next(p for p in d["pois"] if p["kind"] == "col")
cafe = next(p for p in d["pois"] if p["kind"] == "cafe")
houses = [to_svg(sum(c[0] for c in b[2]) / len(b[2]), sum(c[1] for c in b[2]) / len(b[2])) for b in d["buildings"]]
steeple = to_svg(d["landmarks"][0]["x"], d["landmarks"][0]["z"])
# Index contour heights for labels: the highest ground and a few places.
peak = np.unravel_index(np.argmax(H), H.shape)
peak_xy = to_svg(x0 + peak[1] * cell, z0 + peak[0] * cell)
json.dump({
    "scale_px_per_m": s,
    "minor": "".join(minor),
    "index": "".join(index),
    "road": road_d,
    "marks": {k: [round(v[0], 1), round(v[1], 1)] for k, v in marks.items()},
    "col": [round(v, 1) for v in to_svg(col["x"], col["z"])],
    "col_m": col["number"],
    "cafe": [round(v, 1) for v in to_svg(cafe["x"], cafe["z"])],
    "houses": [[round(a, 1), round(b, 1)] for a, b in houses],
    "steeple": [round(v, 1) for v in steeple],
    "peak": [round(v, 1) for v in peak_xy],
    "peak_m": round(float(H.max())),
    "foot_m": round(float(L[0][2] + base)),
}, open(f"{out}/topo.json", "w"))

# The contours over the relief, with the village's houses (the hut at the
# top is drawn by the poster, as the refuge).
cafe_xy = to_svg(cafe["x"], cafe["z"])
village = [(x, y) for x, y in houses if abs(x - cafe_xy[0]) + abs(y - cafe_xy[1]) > 20]
with open(f"{out}/contours.svg", "w") as f:
    f.write("\n".join([
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W:g} {HT:g}" width="{W:g}" height="{HT:g}">',
        f'<path d="{"".join(minor)}" fill="none" stroke="#9a6a3c" stroke-width="0.5" stroke-opacity="0.5" stroke-linejoin="round"/>',
        f'<path d="{"".join(index)}" fill="none" stroke="#8a5a30" stroke-width="1.1" stroke-opacity="0.75" stroke-linejoin="round"/>',
        "".join(f'<rect x="{round(x, 1) - 2.2:.1f}" y="{round(y, 1) - 1.6:.1f}" width="4.4" height="3.2" fill="#2b2d42"/>' for x, y in village),
        "</svg>",
    ]))
print("minor", len("".join(minor)), "index", len("".join(index)), "road", len(road_d), "points", len(road))
