"""The velodrome of Rustine (crates/game/src/velodrome.rs) seen in perspective, as SVG
polygons for the travel poster N° 13. World: u east, v north, h up (metres)."""
import math, sys

LAP, R, W = 250.0, 22.0, 7.0
BLUE = 1.0
BANK_ST, BANK_BEND = 12.0, 42.0
ST = (LAP - 2 * math.pi * R) / 2
BEND = math.pi * R
FINISH = ST + BEND + ST / 2

def smooth(e0, e1, x):
    t = min(max((x - e0) / (e1 - e0), 0.0), 1.0)
    return t * t * (3 - 2 * t)

def station(s):
    s %= LAP
    if s < ST:
        u, v, du, dv, p = -ST / 2 + s, -R, 1.0, 0.0, None
    elif s < ST + BEND:
        a = -math.pi / 2 + (s - ST) / R
        u, v, du, dv, p = ST / 2 + R * math.cos(a), R * math.sin(a), -math.sin(a), math.cos(a), (s - ST) / BEND
    elif s < 2 * ST + BEND:
        u, v, du, dv, p = ST / 2 - (s - ST - BEND), R, -1.0, 0.0, None
    else:
        a = math.pi / 2 + (s - 2 * ST - BEND) / R
        u, v, du, dv, p = -ST / 2 + R * math.cos(a), R * math.sin(a), -math.sin(a), math.cos(a), (s - 2 * ST - BEND) / BEND
    prof = smooth(0, .3, p) * smooth(1, .7, p) if p is not None else 0.0
    bank = math.radians(BANK_ST + (BANK_BEND - BANK_ST) * prof)
    return (u, v), (du, dv), (dv, -du), bank

def surface(s, d):
    (u, v), _, (ou, ov), b = station(s)
    c, sn = math.cos(b), math.sin(b)
    return (u + ou * d * c, v + ov * d * c, d * sn), (-ou * sn, -ov * sn, c)

def bank_deg(s):
    return math.degrees(station(s)[3])

# --- camera ---------------------------------------------------------------
CAM = (-14.0, -86.0, 30.0)
TGT = (4.0, 8.0, 0.0)
F, CX, CY = 500.0, 397.0, 520.0

def sub(a, b): return tuple(x - y for x, y in zip(a, b))
def dot(a, b): return sum(x * y for x, y in zip(a, b))
def cross(a, b): return (a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0])
def norm(a):
    n = math.sqrt(dot(a, a)); return tuple(x / n for x in a)
FWD = norm(sub(TGT, CAM)); RIGHT = norm(cross(FWD, (0, 0, 1))); UP = cross(RIGHT, FWD)

def proj(p):
    d = sub(p, CAM); z = dot(d, FWD)
    return CX + F * dot(d, RIGHT) / z, CY - F * dot(d, UP) / z, z

def horizon_y():
    d = norm((FWD[0], FWD[1], 0)); far = tuple(c + 1e6 * x for c, x in zip(CAM, d))
    return proj(far)[1]

LIGHT = norm((-0.55, -0.45, 0.75))
def shade(hexc, n, lo=0.80, hi=0.30):
    k = lo + hi * max(0.0, dot(n, LIGHT))
    r, g, b = (int(hexc[i:i + 2], 16) for i in (1, 3, 5))
    f = lambda x: max(0, min(255, round(x * k)))
    return '#%02x%02x%02x' % (f(r), f(g), f(b))

polys = []  # (depth, svg)
def poly(pts3, color, depth=None, extra=''):
    pr = [proj(p) for p in pts3]
    if any(z <= 1 for _, _, z in pr):
        return
    z = depth if depth is not None else sum(p[2] for p in pr) / len(pr)
    pts = ' '.join('%.1f,%.1f' % (x, y) for x, y, _ in pr)
    polys.append((z, '<polygon points="%s" fill="%s"%s></polygon>' % (pts, color, extra)))

def facing(pts3, n):
    c = tuple(sum(p[i] for p in pts3) / len(pts3) for i in range(3))
    return dot(n, sub(CAM, c)) > 0

def samples():
    out = []
    for start, ln, n in ((0, ST, 8), (ST, BEND, 36), (ST + BEND, ST, 8), (2 * ST + BEND, BEND, 36)):
        out += [start + ln * i / n for i in range(n)]
    return out + [LAP]

WOOD, WOOD_D = '#d9a46a', '#c98f55'
BANDS = [(0.00, 0.14, None), (0.14, 0.26, '#2b2b2b'), (0.26, 0.78, None), (0.78, 0.90, '#d64545'),
         (0.90, 2.40, None), (2.40, 2.52, '#2f6db5'), (2.52, W, None)]

def build():
    S = samples()
    back = []  # infield + blue band: always under the track
    for s0, s1 in zip(S, S[1:]):
        row = int(s0 / 3) % 2 == 0
        a, n = surface(s0, 0); b, _ = surface(s0, W); c, _ = surface(s1, W); d, _ = surface(s1, 0)
        z = sum(proj(p)[2] for p in (a, b, c, d)) / 4
        poly([a, b, c, d], shade(WOOD_D if row else WOOD, n, 0.86, 0.22), depth=z)
        for d0, d1, col in BANDS:
            if col is None:
                continue
            a, _ = surface(s0, d0); b, _ = surface(s0, d1); c, _ = surface(s1, d1); d, _ = surface(s1, d0)
            poly([a, b, c, d], col, depth=z - 0.01)
        (i0, _, o0, _), (i1, _, o1, _) = station(s0), station(s1)
        A = (i0[0] - o0[0] * BLUE, i0[1] - o0[1] * BLUE, 0); B = (i0[0], i0[1], 0)
        C = (i1[0], i1[1], 0); D = (i1[0] - o1[0] * BLUE, i1[1] - o1[1] * BLUE, 0)
        back.append(([A, B, C, D], '#5f9fd6'))
        stripe = '#86b85a' if int(s0 / 6) % 2 == 0 else '#81b356'
        back.append(([A, D, (0, 0, 0)], stripe))
        # outer wall
        e0, _ = surface(s0, W); e1, _ = surface(s1, W)
        up = lambda e, h: (e[0], e[1], e[2] + h)
        g = lambda e: (e[0], e[1], -0.3)
        out = lambda e, o, k: (e[0] + o[0] * k, e[1] + o[1] * k, e[2])
        n_in = (-o0[0], -o0[1], 0)
        # inner face (white + blue stripe), seen from the infield side
        q1 = [e0, e1, up(e1, .75), up(e0, .75)]
        if facing(q1, n_in):
            poly(q1, shade('#f3eee2', n_in, .82, .25))
            poly([up(e0, .75), up(e1, .75), up(e1, 1.0), up(e0, 1.0)], '#2f6db5')
        poly([up(e0, 1.0), up(e1, 1.0), out(up(e1, 1.0), o1, .15), out(up(e0, 1.0), o0, .15)], '#f3eee2')
        q2 = [out(g(e0), o0, .15), out(g(e1), o1, .15), out(up(e1, 1.0), o1, .15), out(up(e0, 1.0), o0, .15)]
        n_out = (o0[0], o0[1], 0)
        if facing(q2, n_out):
            poly(q2, shade('#bdb4a2', n_out, .78, .30))
    for half, lift, col in ((0.25, .02, '#ffffff'), (0.07, .03, '#1f1f1f')):
        a, n = surface(FINISH - half, 0); b, _ = surface(FINISH - half, W)
        c, _ = surface(FINISH + half, W); d, _ = surface(FINISH + half, 0)
        lf = lambda p: tuple(x + y * lift for x, y in zip(p, n))
        poly([lf(a), lf(b), lf(c), lf(d)], col, depth=proj(surface(FINISH, 3.5)[0])[2] - 0.5)
    return back

def cuboid(c, half, color):
    (x, y, z), (hx, hy, hz) = c, half
    faces = [((0, 0, 1), [(x-hx, y-hy, z+hz), (x+hx, y-hy, z+hz), (x+hx, y+hy, z+hz), (x-hx, y+hy, z+hz)]),
             ((0, -1, 0), [(x-hx, y-hy, z-hz), (x+hx, y-hy, z-hz), (x+hx, y-hy, z+hz), (x-hx, y-hy, z+hz)]),
             ((-1, 0, 0), [(x-hx, y-hy, z-hz), (x-hx, y+hy, z-hz), (x-hx, y+hy, z+hz), (x-hx, y-hy, z+hz)]),
             ((1, 0, 0), [(x+hx, y-hy, z-hz), (x+hx, y+hy, z-hz), (x+hx, y+hy, z+hz), (x+hx, y-hy, z+hz)]),
             ((0, 1, 0), [(x-hx, y+hy, z-hz), (x+hx, y+hy, z-hz), (x+hx, y+hy, z+hz), (x-hx, y+hy, z+hz)])]
    dz = proj(c)[2]
    for n, f in faces:
        if facing(f, n):
            poly(f, shade(color, n), depth=dz)

def stand():
    half_len = ST / 2 - 2
    wall_v = R + W * math.cos(math.radians(BANK_ST)) + 0.15
    seats = ['#e07a5f', '#f2cc8f', '#81b29a', '#3d405b']
    items = []
    for t in range(7):
        v0 = wall_v + 1.5 + t; top = 1.2 + t * 0.55
        items.append(((0, v0 + .5, top / 2), (half_len, .5, top / 2), '#c9c0ad'))
        for b in range(6):
            x0 = -half_len + (b + .08) * (2 * half_len / 6); x1 = -half_len + (b + .92) * (2 * half_len / 6)
            items.append((((x0 + x1) / 2, v0 + .62, top + .18), ((x1 - x0) / 2, .2, .18), seats[(b + t) % 4]))
    backv = wall_v + 1.5 + 7
    roof_h = 1.2 + 7 * .55 + 3.2
    for i in range(6):
        x = -half_len + i * (2 * half_len / 5)
        items.append(((x, backv + .3, roof_h / 2), (.18, .18, roof_h / 2), '#3d405b'))
    items.append(((0, backv + .6, roof_h / 2), (half_len, .3, roof_h / 2), '#a9a296'))
    # draw far to near
    for c, h, col in sorted(items, key=lambda it: -proj(it[0])[2]):
        cuboid(c, h, col)
    # roof: a thin slab, slightly sloping down towards the track
    f0, f1 = wall_v - 1.0, backv + 1.5
    roof = [(-half_len - 1, f0, roof_h - .4), (half_len + 1, f0, roof_h - .4), (half_len + 1, f1, roof_h + .4), (-half_len - 1, f1, roof_h + .4)]
    front = [(-half_len - 1, f0, roof_h - .7), (half_len + 1, f0, roof_h - .7), (half_len + 1, f0, roof_h - .4), (-half_len - 1, f0, roof_h - .4)]
    z = proj((0, f0, roof_h))[2] - 1
    poly(roof, '#f3eee2', depth=z); poly(front, '#d8d0bf', depth=z - .1)

def tree(u, v, kind, size=1.0):
    bx, by, z = proj((u, v, 0))
    k = F / z * size
    if kind == 'fir':
        h, w = 9 * k, 3.2 * k
        s = ('<rect x="%.1f" y="%.1f" width="%.1f" height="%.1f" fill="#6b4f4b"></rect>' % (bx - .35 * k, by - 1.6 * k, .7 * k, 1.6 * k) +
             '<polygon points="%.1f,%.1f %.1f,%.1f %.1f,%.1f" fill="#3f7a52"></polygon>' % (bx, by - h, bx - w, by - 1.2 * k, bx + w, by - 1.2 * k) +
             '<polygon points="%.1f,%.1f %.1f,%.1f %.1f,%.1f" fill="#4f8f5f"></polygon>' % (bx, by - h, bx - w * .1, by - 1.2 * k, bx + w, by - 1.2 * k))
    else:
        r = 2.6 * k
        hexa = lambda cx, cy, rr: ' '.join('%.1f,%.1f' % (cx + rr * math.cos(math.pi / 6 + i * math.pi / 3), cy + rr * math.sin(math.pi / 6 + i * math.pi / 3)) for i in range(6))
        s = ('<rect x="%.1f" y="%.1f" width="%.1f" height="%.1f" fill="#6b4f4b"></rect>' % (bx - .3 * k, by - 3 * k, .6 * k, 3 * k) +
             '<polygon points="%s" fill="#6f9a4a"></polygon>' % hexa(bx, by - 3.2 * k - r * .6, r) +
             '<polygon points="%s" fill="#86ad5a"></polygon>' % hexa(bx - r * .25, by - 3.2 * k - r * .8, r * .55))
    polys.append((z, s))

def ground():
    out = []
    import random
    rnd = random.Random(13)
    step = 36.0
    us = [-216 + step * i for i in range(13)]
    vs = [-60 + step * j for j in range(11)]
    greens = ['#a3c46f', '#9cbf68', '#a9c977', '#97b963']
    for j in range(len(vs) - 1):
        for i in range(len(us) - 1):
            a, b, c, d = (us[i], vs[j], 0), (us[i+1], vs[j], 0), (us[i+1], vs[j+1], 0), (us[i], vs[j+1], 0)
            for tri in ([a, b, c], [a, c, d]):
                pr = [proj(p) for p in tri]
                if any(z <= 1 for _, _, z in pr):
                    continue
                out.append('<polygon points="%s" fill="%s"></polygon>' % (' '.join('%.0f,%.0f' % (x, y) for x, y, _ in pr), rnd.choice(greens)))
    return out

if __name__ == '__main__':
    print('horizon y', round(horizon_y(), 1), file=sys.stderr)
    for name, p in [('near wall mid', surface(ST / 2, W)[0]), ('near inner mid', surface(ST / 2, 0)[0]),
                    ('east bend apex out', surface(ST + BEND / 2, W)[0]), ('west bend apex out', surface(2 * ST + BEND * 1.5, W)[0]),
                    ('finish out', surface(FINISH, W)[0]), ('stand roof back', (0, R + W + 9.5, 8.6)),
                    ('near-left corner', surface(0, W)[0]), ('near-right corner', surface(ST, W)[0])]:
        x, y, z = proj(p); print('%-20s x %6.1f y %6.1f z %5.1f px/m %.1f' % (name, x, y, z, F / z), file=sys.stderr)


def setcam(cam, tgt, f, cy):
    global CAM, TGT, F, CY, FWD, RIGHT, UP
    CAM, TGT, F, CY = cam, tgt, f, cy
    FWD = norm(sub(TGT, CAM)); RIGHT = norm(cross(FWD, (0, 0, 1))); UP = cross(RIGHT, FWD)


def rider(s, d, jersey, scale_boost=1.6):
    p, _ = surface(s, d)
    x, y, z = proj(p)
    k = F / z * 0.058 * scale_boost
    _, (du, dv), _, _ = station(s)
    a = proj((p[0] + du, p[1] + dv, p[2]))
    flip = -1 if a[0] < x else 1
    g = ('<g transform="translate(%.1f,%.1f) scale(%.3f,%.3f)">' % (x, y, k * flip, k) +
         '<circle class="wheel" cx="-9" cy="-6" r="6"></circle><circle class="wheel" cx="9" cy="-6" r="6"></circle>'
         '<polyline class="frame" points="-9,-6 -1,-6 -4,-15 -9,-6"></polyline><polyline class="frame" points="-1,-6 6,-15 -4,-15"></polyline><polyline class="frame" points="6,-15 9,-6"></polyline>'
         '<polyline class="limb" points="-4,-16 2,-11 -1,-6"></polyline>'
         '<polyline class="torso" points="-4,-17 4,-23" style="stroke: %s"></polyline>'
         '<polyline class="limb" points="4,-23 7,-16"></polyline>'
         '<circle cx="6.5" cy="-26" r="3" fill="#fbf5ea" stroke="#2b2d42"></circle></g>' % jersey)
    return z, g


def scene():
    setcam((0.0, -62.0, 40.0), (0.0, 8.0, 0.0), 0, 0)
    ex = proj(surface(ST + BEND / 2, W)[0])[0] - 397  # F = 0 → 0; recompute with F 500
    setcam(CAM, TGT, 500.0, 500.0)
    ex = proj(surface(ST + BEND / 2, W)[0])[0] - 397
    setcam(CAM, TGT, 500.0 * 372 / ex, 500.0)
    setcam(CAM, TGT, F, CY + (470 - horizon_y()))
    hz = horizon_y()
    polys.clear()
    out = []
    # ground: flat, then faceted near the velodrome
    out.append('<rect x="0" y="%.1f" width="794" height="%.1f" fill="#a3c46f"></rect>' % (hz, 960 - hz))
    out += ground()
    back = build()
    for pts, col in back:
        pr = [proj(p) for p in pts]
        out.append('<polygon points="%s" fill="%s"></polygon>' % (' '.join('%.1f,%.1f' % (x, y) for x, y, _ in pr), col))
    stand()
    import random
    rnd = random.Random(7)
    spots = []
    tries = 0
    while len(spots) < 46 and tries < 5000:
        tries += 1
        u, v = rnd.uniform(-170, 170), rnd.uniform(-30, 230)
        du = max(abs(u) - ST / 2, 0.0)
        if math.hypot(du, v) < R + W + 6 or (abs(u) < 32 and v < 46):
            continue
        x, y, z = proj((u, v, 0))
        if not (10 < x < 784 and y < 955) or any(math.hypot(u - a, v - b) < 9 for a, b, _, _ in spots):
            continue
        spots.append((u, v, 'fir' if rnd.random() < .55 else 'round', rnd.uniform(.85, 1.25)))
    for u, v, kind, sz in spots:
        tree(u, v, kind, sz)
    out += [svg for _, svg in sorted(polys, key=lambda t: -t[0])]
    riders = [rider(ST / 2 + 4.5, .6, '#e76f51'), rider(ST / 2 + 2.3, .6, '#2a9d8f'), rider(ST / 2 + 0.1, .6, '#e9c46a'),
              rider(FINISH - 9, 2.0, '#3d405b')]
    # riders after the track, but under the trees in front of them
    return hz, out, riders


def profile_path():
    raw = [(i, 56 - bank_deg(FINISH + LAP * i / 300) / BANK_BEND * 48) for i in range(301)]
    keep = [p for k, p in enumerate(raw) if k in (0, 300) or abs(p[1] - raw[k - 1][1]) > 1e-6 or abs(p[1] - raw[k + 1][1]) > 1e-6]
    pts = ['%d,%.1f' % p for p in keep[::2] + ([keep[-1]] if (len(keep) - 1) % 2 else [])]
    return 'M0,56 L' + ' '.join(pts) + ' L300,56 Z'


def patch_path():
    a, b = 50 - ST / 2, 50 + ST / 2
    return 'M50,28 L%.2f,28 A22,22 0 0 0 %.2f,72 L%.2f,72 A22,22 0 0 0 %.2f,28 Z' % (a, a, b, b)
