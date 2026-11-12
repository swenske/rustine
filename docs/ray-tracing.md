# Ray tracing

"Lancer de rayons (expérimental)", at the bottom of the game's video
settings, works the light of the picture out by tracing rays, with
[Solari](https://docs.rs/bevy_solari), the ray tracing of the engine the
game is built on (Bevy). Both are experimental: Solari says so of itself,
and the game has only seen it run on a software renderer (see "What was
tried" below).

## What it does

Without it, the sun's shadows come from shadow maps, a flat ambient light
stands for the sky, and creases are darkened by a screen-space trick. With
it:

- the sun reaches a place or it does not, however far and however small
  what is in the way: shadows are where they should be, soft at their
  edges, with no map to run out of;
- the sky is a light around the world, of its own colours: the underside
  of a roof, the foot of a wall and the inside of a wood get what of it
  reaches them, and no more;
- what is lit sends some of its light on: a sunlit wall warms the street
  in front of it, grass tints what stands on it.

## What it takes

- A graphics card that traces rays, with a driver that says so: NVIDIA
  RTX (20 series and later), AMD Radeon RX 6000 and later, Intel Arc. The
  box is not shown ("this graphics card, or its driver, cannot trace
  rays") where it cannot.
- A powerful one: every pixel sends several rays, every frame.
- A restart: the choice is made when the game starts (the renderer is not
  the same, nor the meshes), and the settings say "applies the next time
  the game starts" until then.

"Mode léger" and ray tracing do not go together: the light mode wins, and
`--low` starts the game without rays whatever the settings say.

## What is different in a game that traces rays

- Shadows from shadow maps, "shadows in the creases" and "fine shadows"
  are off, and the last two greyed out in the settings: rays do the first
  two better, and the third is the size of the shadow maps. "Shafts of
  sunlight" stay: they are drawn in a haze that rays do not see, and the
  sun keeps a shadow map for them alone, which nothing else reads.
- **The sun is the one light.** The lit windows and the lamps of the cars
  glow where they are seen, but are no light to the rays: the engine
  shares the rays it sends towards lights out evenly among all of them,
  and with the 370 windows and lamps of a route of thirty kilometres the
  sun had one in 371. Shadows then came and went from one frame to the
  next, and what cleans the picture spread them into smears.
- No MSAA: the renderer rays need (deferred) has one sample a pixel. TAA
  is the default and the one to keep: it is also what smooths the grain.
- The warm haze that fades the distance is not drawn on what rays light
  (the engine applies it in the light pass that Solari replaces). The sky
  and the clouds keep theirs.
- **The whole country in small triangles.** On triangles tens of metres
  wide, what the engine works out of the light goes wrong: patches of a
  far hillside turn black from one frame to the next, and whatever cleans
  the picture drags them about. Far from the road, where the ground is
  otherwise drawn as slabs of forty metres, a game that traces rays draws
  every cell of it: two or three times the triangles of the ground (some
  seven million for a route in the mountains), in the graphics card's
  memory and when a ride starts.
- **A smaller sun.** Rays know how wide the sun is and draw the half-light
  its real width leaves around every shadow; what cleans the grain then
  spreads it wider. The sun is a fifth as wide to the rays: shadows have
  edges, as the shadow maps draw them and as flat faces ask for.
- **Grain.** Rays give a noisy picture. The game asks Solari to reuse what
  rays find from pixel to pixel and from frame to frame (ReSTIR), and TAA
  blends frames: what is left is a fine grain, most visible in the shade
  and on what moves fast. Solari's real cleaning is DLSS Ray
  Reconstruction (below), on NVIDIA's cards.

## If it goes wrong

A game that starts with rays leaves a mark beside its logs, a file it
holds for as long as it runs and takes away when it ends normally. A game
that finds a mark nobody holds (the last one crashed, froze and was
killed, or the driver gave up) turns the setting off, starts as usual and
says so in the video settings. Nothing to do by hand; to try again, tick
the box again.

The log (`Journaux`, at the bottom of the menus) says `ray tracing: on
(experimental)` when rays are traced, and names the graphics card.

## DLSS

The engine uses NVIDIA's DLSS for two things: a sharp picture made from a
smaller one (Super Resolution), and the cleaning of what rays find (Ray
Reconstruction, which Solari is designed around and which is what takes
the grain away). The game has both, in builds made with its `dlss`
feature.

### Why it is apart

DLSS is not free software. It comes as NVIDIA's SDK, under
[NVIDIA's licence](https://github.com/NVIDIA/DLSS/blob/v310.9.1/LICENSE.txt):
a game built with it contains NVIDIA's code (a static library) and ships
NVIDIA's libraries beside it. Rustine is GPL-3.0-or-later and takes no
other dependency that is not compatible with it; for this one, its
copyright holder has added a permission to the licence:
[LICENSE-DLSS.md](../LICENSE-DLSS.md). Nothing of NVIDIA's is in this
repository, and a build without the feature has nothing of it.

Whoever builds with the feature accepts NVIDIA's licence themselves. What
it asks, among other things: DLSS is for systems with NVIDIA graphics
cards; its libraries are passed on unchanged, with NVIDIA's notices; a
game that uses it names NVIDIA and DLSS (the video settings and the
download page do); NVIDIA may update its part on players' machines, and
asks to be told before a *commercial* release.

### In the game

In a build that has it, the video settings gain an "NVIDIA DLSS" section,
laid out as NVIDIA's guidelines for games ask:

- **Super Resolution**: Off (the default), Auto, Quality, Balanced,
  Performance, Ultra Performance, DLAA. While it is on it is what smooths
  the edges, and the anti-aliasing setting is greyed out.
- **Ray Reconstruction**: when rays are traced and Super Resolution is
  on, on a card that does it. Solari then stops reusing samples (ReSTIR),
  which DLSS does not need.

Like ray tracing, turning Super Resolution on or off **applies the next
time the game starts**: NVIDIA's code is started with the renderer,
before anybody knows what the graphics card is, so it is only started in
a game whose player asked for it. Nobody who did not ask depends on how
it behaves on a card that is not NVIDIA's; such a card, once asked, says
"this graphics card does not do DLSS" and nothing else changes. A game
that ends badly with DLSS on starts without it the next time, as with
rays, and says so. Changing from one mode to another is immediate.

### What it gives

Tried on an RTX 5080 (laptop), a route of thirty kilometres in a 1600 by
900 window, frames waiting for a 120 Hz screen: 119 frames a second
without rays, with rays, and with rays and DLSS. With rays alone the
picture has the grain described above, and a smear follows the rider;
with Ray Reconstruction it has neither.

### Building with it

On Linux, for Linux:

```sh
git clone --depth 1 --branch v310.9.1 https://github.com/NVIDIA/DLSS.git
export DLSS_SDK=$PWD/DLSS      # the version the engine's binding is made for
export VULKAN_SDK=/usr         # where include/vulkan is (libvulkan-dev)
# and clang, for the bindings: apt install clang libclang-dev
cargo build --release -p rustine-client --features dlss
make check-dlss                # the lints, for a change to dlss.rs
```

The game looks for NVIDIA's libraries beside its own executable:
`libnvidia-ngx-dlss.so.310.9.1` and `libnvidia-ngx-dlssd.so.310.9.1`
(`$DLSS_SDK/lib/Linux_x86_64/rel`).

For Windows, from Linux: `make installer DLSS=1`, which
[release.md](release.md) describes. NVIDIA's library for Windows takes
Microsoft's toolchain, so that game is built for
`x86_64-pc-windows-msvc`, and its installer carries `nvngx_dlss.dll` and
`nvngx_dlssd.dll`.

`--ray-tracing` and `--dlss MODE` (`auto`, `quality`… `dlaa`) start one
game with them whatever the settings say and without changing them, to
try them or to capture them; `--no-ray-tracing` and `--dlss off` start
one without, where the settings have them. With `--screenshot`, the log
says how many frames a second were drawn before the capture, and
`--screenshots 8` saves eight frames in a row instead of one: with the
rider standing still (`--demo-power=-100`), whatever differs between
them is what flickers, which no single picture shows.
`--screenshots-every 0.5` spaces them half a second apart, for what
wavers more slowly than from one frame to the next.

## How it is made

`crates/client/src/raytracing.rs` decides at start (`decide`), adds
Solari's plugins, and gives the rays every mesh that takes and stops
light (`trace`). Solari wants meshes without vertex colours, which is
where the game keeps its colours: in a game that traces rays,
`geometry::FlatMesh` builds them another way, each face pointing at its
colour in a palette (a 2048 by 1024 texture of two million colours, read
point by point), and the one material everything is drawn with reads the
palette. What is painted rather than lit (the sky, the clouds) keeps its
vertex colours and is left out of the rays' world.

`scene::Picture` is where the settings, the light mode and the rays are
reconciled, and it is tested; `scene::apply_quality` puts the result on
the camera.

## What was tried

Solari runs on Mesa's software renderer (lavapipe), which traces rays on
the processor: that is how the pictures were looked at while this was
written, a frame every second or two at a small size, and how the
velodrome and whole routes of thirty kilometres (2.5 million triangles)
were first seen to load and draw.

On a graphics card, it has been run on one, an RTX 5080 (above): rays
alone, and rays with DLSS. Other cards (AMD's, Intel's, older RTX), what
a whole route takes of their memory, and long rides are still to be
seen, which is what "experimental" means here.

One thing software rendering did show: a whole route in one buffer is
more than some drivers let a shader read at once. The game keeps mesh
buffers under half of what the card allows.
