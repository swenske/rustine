#!/usr/bin/env python3
"""What changed between two route files: which parts, and how much of each.

    route-diff.py OLD.route.json NEW.route.json

For whoever changes import-route.py and imports a route again: a change that was not meant to touch the trees
must leave `trees` alone. Lists are compared entry by entry; for the terrain, cell by cell; the road's line
point by point against the old line, saying where along it (in km) it moved. Then the bridges of both, and the other roads by kind
(on a bridge: with heights of their own).
"""
import base64, json, math, struct, sys

if len(sys.argv) != 3: sys.exit(__doc__)
old, new = (json.load(open(path, encoding="utf-8")) for path in sys.argv[1:])
changed = False

def say(text):
    global changed
    changed = True
    print(text)

for key in sorted(set(old) | set(new)):
    a, b = old.get(key), new.get(key)
    if a == b: continue
    if key == "grid":
        for inner in sorted(set(a) | set(b)):
            x, y = a.get(inner), b.get(inner)
            if x == y: continue
            if inner in ("heights", "cover", "detail") and x and y:
                x, y = base64.b64decode(x), base64.b64decode(y)
                if inner == "heights":
                    x, y = struct.unpack(f"<{len(x) // 2}h", x), struct.unpack(f"<{len(y) // 2}h", y)
                moved = sum(1 for p, q in zip(x, y) if p != q)
                say(f"grid.{inner}: {moved} of {len(x)} differ" + ("" if len(x) == len(y) else f" (and {len(x)} became {len(y)})"))
            else:
                say(f"grid.{inner}: {x!r} -> {y!r}")
    elif key == "line" and isinstance(a, list) and isinstance(b, list) and a and b:
        # Where along the road it moved, and how much: each new point against the old line where it is nearest (a
        # loop that starts a little further along has every point a little further along, which is no move), in
        # plan and in height, stretch by stretch.
        step = (new.get("length") or 0) / max(len(b) - (0 if new.get("closed") else 1), 1)
        ratio = (len(a) - 1) / max(len(b) - 1, 1)
        def against_old(i, p):
            best = None
            around = int(i * ratio)
            for k in range(around - 8, around + 8):
                if not (0 <= k < len(a) - 1) and not old.get("closed"): continue
                u, v = a[k % len(a)], a[(k + 1) % len(a)]
                dx, dz = v[0] - u[0], v[1] - u[1]
                t = max(0.0, min(1.0, ((p[0] - u[0]) * dx + (p[1] - u[1]) * dz) / (dx * dx + dz * dz or 1e-9)))
                d = math.hypot(p[0] - u[0] - dx * t, p[1] - u[1] - dz * t)
                if best is None or d < best[0]: best = (d, p[2] - (u[2] + (v[2] - u[2]) * t))
            return best or (0.0, 0.0)
        moves = [against_old(i, p) for i, p in enumerate(b)]
        # (In plan, a point slid along a bend is a few centimetres off the old line's chords.)
        moved = [i for i, (d, dy) in enumerate(moves) if d > 0.2 or abs(dy) > 0.05]
        say(f"line: {len(moved)} of {len(b)} points moved, by {max((abs(moves[i][1]) for i in moved), default=0):.2f} m at most in height"
            f" and {max((moves[i][0] for i in moved), default=0):.2f} m in plan")
        stretches, start = [], None
        for k, n in zip(moved, moved[1:] + [None]):
            start = k if start is None else start
            if n is None or n > k + 1:
                stretches.append((start, k)); start = None
        for first, last in stretches[:20]:
            most = max((moves[k][1] for k in range(first, last + 1)), key=abs)
            aside = max(moves[k][0] for k in range(first, last + 1))
            print(f"    km {first * step / 1000:.2f}..{last * step / 1000:.2f}: {most:+.2f} m at most, {aside:.2f} m aside")
        if len(stretches) > 20: print(f"    and {len(stretches) - 20} stretches more")
    elif isinstance(a, list) and isinstance(b, list):
        before = {}
        for entry in a:
            text = json.dumps(entry, sort_keys=True)
            before[text] = before.get(text, 0) + 1
        kept = 0
        for entry in b:
            text = json.dumps(entry, sort_keys=True)
            if before.get(text, 0) > 0:
                before[text] -= 1; kept += 1
        say(f"{key}: {len(a)} -> {len(b)} entries; {kept} as they were, {len(a) - kept} gone or changed, {len(b) - kept} new or changed")
        if a and b and isinstance(a[0], dict) and isinstance(b[0], dict):
            gained = sorted({k for entry in b for k in entry} - {k for entry in a for k in entry})
            if gained: print(f"    new in {key}: {', '.join(gained)}")
    elif a is None:
        say(f"{key}: new ({len(b)} entries)" if isinstance(b, list) else f"{key}: new, {b!r}")
    elif b is None:
        say(f"{key}: gone")
    else:
        say(f"{key}: {a!r} -> {b!r}")
# What a reader wants to see at once: the bridges, and the other roads by what they are.
step = (new.get("length") or 0) / max(len(new.get("line", [])) - (0 if new.get("closed") else 1), 1)
for name, route in (("old", old), ("new", new)):
    bridges = route.get("bridges") or []
    if bridges:
        print(f"{name} bridges: " + ", ".join(f"km {b['from'] * step / 1000:.2f}..{b['to'] * step / 1000:.2f}" for b in bridges))
    ways = route.get("roads") or []
    kinds = {}
    for way in ways:
        what = (way.get("kind"), "on a bridge" if way.get("heights") else "")
        kinds[what] = kinds.get(what, 0) + 1
    if old.get("roads") != new.get("roads"):
        print(f"{name} roads by kind: " + ", ".join(f"{k[0]}{' ' + k[1] if k[1] else ''}: {n}" for k, n in sorted(kinds.items(), key=str)))
if not changed: print("the same route")
