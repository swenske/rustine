"""Each route's profile and line, as small SVG paths for the posters.

Usage: python3 shapes.py ROUTE.json...  (prints one JSON object per route)
Profile: in a box of 300 x 56 (distance across, elevation up, the lowest at 56).
Line: north up, in a box of 100 x 100, centred.
"""
import json
import math
import sys


def rdp(points, eps):
    if len(points) < 3:
        return points
    (ax, ay), (bx, by) = points[0], points[-1]
    n = math.hypot(bx - ax, by - ay)
    best, k = -1.0, 0
    for m, (px, py) in enumerate(points[1:-1], 1):
        dist = (abs((bx - ax) * (py - ay) - (by - ay) * (px - ax)) / n) if n else math.hypot(px - ax, py - ay)
        if dist > best:
            best, k = dist, m
    if best > eps:
        return rdp(points[: k + 1], eps)[:-1] + rdp(points[k:], eps)
    return [points[0], points[-1]]


sys.setrecursionlimit(100000)
for path in sys.argv[1:]:
    d = json.load(open(path))
    line = d["line"]
    base = d.get("base", 0.0)
    dist = [0.0]
    for a, b in zip(line, line[1:]):
        dist.append(dist[-1] + math.hypot(b[0] - a[0], b[1] - a[1]))
    elev = [base + p[2] for p in line]
    lo, hi = min(elev), max(elev)
    span = max(hi - lo, 1.0)
    total = dist[-1]
    prof = [(dist[k] / total * 300, 56 - (elev[k] - lo) / span * 50) for k in range(len(line))]
    prof = rdp(prof, 0.3)
    prof_d = "M0,56 L" + " ".join(f"{x:.1f},{y:.1f}" for x, y in prof) + " L300,56 Z"
    xs = [p[0] for p in line]
    zs = [p[1] for p in line]
    w, h = max(xs) - min(xs), max(zs) - min(zs)
    s = 100 / max(w, h)
    ox = (100 - w * s) / 2 - min(xs) * s
    oz = (100 - h * s) / 2 - min(zs) * s
    pts = rdp([(x * s + ox, z * s + oz) for x, z in zip(xs, zs)], 0.35)
    line_d = "M" + " ".join(f"{x:.1f},{y:.1f}" for x, y in pts)
    climb = 0.0
    smooth = [sum(elev[max(0, k - 5): k + 6]) / len(elev[max(0, k - 5): k + 6]) for k in range(len(elev))]
    for a, b in zip(smooth, smooth[1:]):
        climb += max(0.0, b - a)
    print(json.dumps({
        "file": path.rsplit("/", 1)[-1],
        "name": d["name"],
        "closed": d["closed"],
        "length_km": round(d["length"] / 1000, 1),
        "climb_m": round(climb),
        "lo": round(lo), "hi": round(hi),
        "start": [round(line[0][0] * s + ox, 1), round(line[0][1] * s + oz, 1)],
        "profile": prof_d,
        "line": line_d,
    }, ensure_ascii=False))
