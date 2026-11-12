#!/usr/bin/env python3
"""What changed between two route files: which parts, and how much of each.

    route-diff.py OLD.route.json NEW.route.json

For whoever changes import-route.py and imports a route again: a change that was not meant to touch the trees
must leave `trees` alone. Lists are compared entry by entry; for the terrain, cell by cell.
"""
import base64, json, struct, sys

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
if not changed: print("the same route")
