#!/usr/bin/env python3
"""Writes crates/server/web/sky.svg: the website's backdrop, the hills of hero.svg under a sky that turns from day
to night and back (two minutes), the sun going down behind the hills on the right while the moon comes up on the
left, the colours changing as they go, the stars out at night and now and then a shooting star; and on each line
of hills a little cyclist riding along it, one way or the other, another jersey and another bike each time it
comes by, a lamp lit at night.

Animated with SVG's own animations (no script, no style: the site's content security policy allows neither), so
that it plays as the page's background image. A reader who asks for less motion gets hero.svg (theme.css).

    python3 scripts/make-sky.py
"""
import math
import os

W, H = 1600, 900
DAY_S = 120          # a whole day and night, seconds
HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "crates", "server", "web", "sky.svg")

# The day as shares of the cycle: from dawn, the sun up until dusk, then night until the next dawn.
DAWN, MORNING, EVENING, DUSK, NIGHT, LATE = 0.0, 0.06, 0.46, 0.52, 0.58, 0.94

def times(*pairs):
    """keyTimes and values of an animation, from (time, value) pairs."""
    return ";".join(f"{t:.3f}" for t, _ in pairs), ";".join(v for _, v in pairs)

def colours(dawn, day, dusk, night):
    """A colour through the day: dawn's, day's, dusk's, night's, and back to dawn's."""
    return times((DAWN, dawn), (MORNING, day), (EVENING, day), (DUSK, dusk), (NIGHT, night), (LATE, night), (1.0, dawn))

def animate(attribute, pairs):
    key_times, values = pairs
    return (f'<animate attributeName="{attribute}" dur="{DAY_S}s" repeatCount="indefinite" '
            f'keyTimes="{key_times}" values="{values}"/>')

def arc(start, end, rise, steps=24):
    """Points along an arc over the hills, from x `start` to x `end`, `rise` pixels up at its highest."""
    points = []
    for k in range(steps + 1):
        u = k / steps
        x = start + (end - start) * u
        y = 820 - rise * math.sin(math.pi * u)
        points.append((x, y))
    return points

def course(points, shown_from, shown_to):
    """animateMotion keyTimes and values: along `points` from `shown_from` to `shown_to` of the cycle, under the
    ground the rest of the time (back to the start, unseen)."""
    under_start, under_end = (points[0][0], 1200), (points[-1][0], 1200)
    pairs = [(0.0, under_start)] if shown_from > 0 else []
    n = len(points) - 1
    pairs += [(shown_from + (shown_to - shown_from) * k / n, p) for k, p in enumerate(points)]
    if shown_to < 1:
        pairs += [(shown_to + 0.01, under_end), (1.0, under_start)]
    key_times = ";".join(f"{t:.4f}" for t, _ in pairs)
    values = ";".join(f"{x:.0f},{y:.0f}" for _, (x, y) in pairs)
    return key_times, values

def motion(pairs):
    key_times, values = pairs
    return (f'<animateMotion dur="{DAY_S}s" repeatCount="indefinite" calcMode="linear" '
            f'keyTimes="{key_times}" values="{values}"/>')

# The hills of hero.svg, from the furthest: their tops, and their colours by day, at dusk and at night.
HILLS = [
    ([(0, 610), (250, 440), (520, 590), (800, 470), (1090, 600), (1370, 450), (1600, 550)], "#c9cfa4", "#c49a83", "#3a4762"),
    ([(0, 700), (310, 570), (620, 690), (930, 585), (1250, 700), (1600, 615)], "#93b48b", "#a3836f", "#2f3e57"),
    ([(0, 785), (400, 690), (800, 775), (1200, 695), (1600, 765)], "#2a9d8f", "#6f7a72", "#22364a"),
    ([(0, 860), (1600, 805)], "#264653", "#2f3b4a", "#141f30"),
]
# A cyclist on each: how big, which way, how long it takes to cross.
RIDERS = [(0.7, 1, 70), (0.9, -1, 55), (1.15, 1, 42), (1.45, -1, 33)]

def ridge(top, way):
    """A line along a hill's top, a little beyond each side of the picture, the way a rider goes."""
    (x0, y0), (x1, y1) = top[0], top[1]
    (xa, ya), (xb, yb) = top[-2], top[-1]
    before = (-80, y0 - (y1 - y0) / (x1 - x0) * 80)
    after = (W + 80, yb + (yb - ya) / (xb - xa) * 80)
    points = [before] + top + [after]
    if way < 0:
        points = points[::-1]
    return "M" + " L".join(f"{x:.0f},{y:.0f}" for x, y in points)

def rider():
    """A little cyclist, its wheels on the ground at (0, 0), riding towards +x: its jersey and helmet in the colour
    of the `color` it is drawn with, its frame in the `stroke`; its lamp lit at night."""
    lamp = animate("opacity", times((DAWN, "0.9"), (MORNING, "0"), (EVENING, "0"), (DUSK, "0.9"), (1.0, "0.9")))
    return f"""<g id="rider">
    <circle cx="-9" cy="-6" r="6" fill="none" stroke="#2b2d42" stroke-width="1.6"/>
    <circle cx="9" cy="-6" r="6" fill="none" stroke="#2b2d42" stroke-width="1.6"/>
    <path d="M-9,-6 L-2,-6 L5,-15 L-4,-15 Z M5,-15 L9,-6 M-2,-6 L-5,-17 M3,-18 L7,-18" fill="none" stroke-width="1.6" stroke-linejoin="round"/>
    <path d="M-5,-18 L1,-26 L5,-22 L-1,-16 Z" fill="currentColor"/>
    <path d="M-2,-17 L0,-10 L-2,-6 M-1,-17 L3,-11 L1,-7" fill="none" stroke="#2b2d42" stroke-width="1.8" stroke-linecap="round"/>
    <path d="M1,-25 L6,-20" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>
    <circle cx="3" cy="-29" r="3" fill="#f2c9a0"/>
    <path d="M0,-30 Q3,-34 6,-30 Z" fill="currentColor"/>
    <circle cx="9" cy="-15" r="2.4" fill="#ffe7a8">{lamp}</circle>
  </g>"""

# What riders wear, and what they ride.
JERSEYS = ["#e76f51", "#2a9d8f", "#e9c46a", "#457b9d", "#8e6cbf", "#d62828", "#6a994e", "#f28482", "#f4a261",
           "#264653", "#f1faee", "#118ab2"]
FRAMES = ["#264653", "#e63946", "#1d3557", "#2a9d8f", "#f1faee", "#6c757d", "#ffb703", "#3a0ca3"]
# How many times a rider comes by before it wears what it wore the first time.
OUTFITS = 9

def shuffled(colours, seed, count):
    """`count` colours drawn from `colours`, the same at every drawing, never twice in a row."""
    out = []
    for _ in range(count):
        seed = (seed * 1103515245 + 12345) % 2**31
        pick = colours[seed % len(colours)]
        if out and pick == out[-1]:
            pick = colours[(seed + 1) % len(colours)]
        out.append(pick)
    return out

def outfits(n, crossing):
    """Each time rider `n` comes by (every `crossing` seconds, off the picture when it starts again), another
    jersey and another frame."""
    jerseys = shuffled(JERSEYS, 31 + 7 * n, OUTFITS)
    frames = shuffled(FRAMES, 97 + 13 * n, OUTFITS)
    key_times = ";".join(f"{k / OUTFITS:.4f}" for k in range(OUTFITS))
    def change(attribute, values):
        return (f'<animate attributeName="{attribute}" dur="{crossing * OUTFITS}s" repeatCount="indefinite" '
                f'calcMode="discrete" keyTimes="{key_times}" values="{";".join(values)}"/>')
    return change("color", jerseys) + change("stroke", frames)

def shooting_stars():
    """Now and then at night, a star falls: a streak that crosses a bit of the sky and is gone in a second."""
    seed, out = 4242, []
    for k in range(6):
        seed = (seed * 1103515245 + 12345) % 2**31
        start = NIGHT + 0.01 + (LATE - NIGHT - 0.03) * (k + (seed % 100) / 160) / 6
        seed = (seed * 1103515245 + 12345) % 2**31
        x, y = 200 + seed % 1200, 70 + (seed // 1200) % 220
        seed = (seed * 1103515245 + 12345) % 2**31
        # Down to the left or to the right, more or less steeply.
        way, slope = (-1 if seed % 2 else 1), 0.2 + (seed // 2 % 30) / 100
        dx, dy = 260 * way, 260 * slope
        end = start + 0.9 / DAY_S
        shown = (f'<animate attributeName="opacity" dur="{DAY_S}s" repeatCount="indefinite" '
                 f'keyTimes="0;{start:.4f};{start + 0.15 / DAY_S:.4f};{end - 0.3 / DAY_S:.4f};{end:.4f};1" values="0;0;1;1;0;0"/>')
        moves = (f'<animateTransform attributeName="transform" type="translate" dur="{DAY_S}s" repeatCount="indefinite" '
                 f'keyTimes="0;{start:.4f};{end:.4f};1" values="{x},{y};{x},{y};{x + dx:.0f},{y + dy:.0f};{x + dx:.0f},{y + dy:.0f}"/>')
        turn = math.degrees(math.atan2(dy, dx))
        out.append(f'<g opacity="0">{shown}{moves}<g transform="rotate({turn:.0f})">'
                   f'<polygon points="0,-1.6 0,1.6 -110,0" fill="#fffbe8"/><circle r="2.2" fill="#ffffff"/></g></g>')
    return "".join(out)

def stars():
    """A few stars, the same at every drawing: seen only at night."""
    seed, out = 7, []
    for _ in range(46):
        seed = (seed * 1103515245 + 12345) % 2**31
        x = seed % W
        seed = (seed * 1103515245 + 12345) % 2**31
        y = 30 + seed % 420
        seed = (seed * 1103515245 + 12345) % 2**31
        r = 1.0 + (seed % 10) / 8
        out.append(f'<circle cx="{x}" cy="{y}" r="{r:.1f}"/>')
    shown = animate("opacity", times((DAWN, "0"), (EVENING + 0.03, "0"), (NIGHT, "1"), (LATE, "1"), (1.0, "0")))
    return f'<g fill="#fdf7e8">{shown}{"".join(out)}</g>'

def main():
    sky = animate("fill", colours("#f3c9a4", "#f2dcb3", "#e8a27e", "#1e2944"))
    sun_path = arc(-40, 1640, 680)
    moon_path = arc(-40, 1640, 600)
    sun = motion(course(sun_path, DAWN, DUSK))
    moon = motion(course(moon_path, DUSK - 0.02, 1.0))
    sun_colour = animate("fill", colours("#f7c98f", "#f8ecd2", "#f3b383", "#f3b383"))
    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 {W} {H}" preserveAspectRatio="xMidYMax slice">',
        "<!-- Written by scripts/make-sky.py: change it there. -->",
        f"<defs>{rider()}</defs>",
        f'<rect width="{W}" height="{H}" fill="#f2dcb3">{sky}</rect>',
        stars(),
        shooting_stars(),
        f'<g><polygon points="-45,0 -22,-39 22,-39 45,0 22,39 -22,39" fill="#f8ecd2">{sun_colour}</polygon>{sun}</g>',
        f'<g><circle r="34" fill="#f4f1e6"/><circle cx="12" cy="-6" r="30" fill="#1e2944" opacity="0.18"/>{moon}</g>',
    ]
    for n, ((top, day, dusk, night), (scale, way, crossing)) in enumerate(zip(HILLS, RIDERS)):
        points = " ".join(f"{x},{y}" for x, y in top)
        shade = animate("fill", colours(dusk, day, dusk, night))
        parts.append(f'<polygon points="{points} {W},{H} 0,{H}" fill="{day}">{shade}</polygon>')
        flip = "" if way > 0 else ' transform="scale(1,-1)"'
        parts.append(
            f'<g><g transform="scale({scale})"><use href="#rider" xlink:href="#rider"{flip} color="#e76f51" stroke="#264653">{outfits(n, crossing)}</use></g>'
            f'<animateMotion dur="{crossing}s" repeatCount="indefinite" rotate="auto" path="{ridge(top, way)}"/></g>'
        )
    parts.append("</svg>")
    with open(OUT, "w", encoding="utf-8") as out:
        out.write("\n".join(parts) + "\n")
    print(f"wrote {os.path.relpath(OUT)}")

main()
