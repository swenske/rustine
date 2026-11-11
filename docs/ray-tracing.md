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
  in front of it, grass tints what stands on it;
- what glows is a light: the lit windows, the lamps of the cars.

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

- Shadow maps, "shadows in the creases", "shafts of sunlight" and "fine
  shadows" are off, and greyed out in the settings: rays do the first two
  better, and the last two are made with shadow maps.
- No MSAA: the renderer rays need (deferred) has one sample a pixel. TAA
  is the default and the one to keep: it is also what smooths the grain.
- The warm haze that fades the distance is not drawn on what rays light
  (the engine applies it in the light pass that Solari replaces). The sky
  and the clouds keep theirs.
- **Grain.** Rays give a noisy picture. The game asks Solari to reuse what
  rays find from pixel to pixel and from frame to frame (ReSTIR), and TAA
  blends frames: what is left is a fine grain, most visible in the shade
  and on what moves fast. Solari's real cleaning is DLSS Ray
  Reconstruction, which published builds do not have yet (below).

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
the grain away). The game has both, behind a feature of its build, `dlss`,
that **no published build has yet**.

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
game that uses it names NVIDIA and DLSS (the video settings do); NVIDIA
may update its part on players' machines, and asks to be told before a
*commercial* release.

### In the game

In a build that has it, the video settings gain an "NVIDIA DLSS" section,
laid out as NVIDIA's guidelines for games ask:

- **Super Resolution**: Off (the default), Auto, Quality, Balanced,
  Performance, Ultra Performance, DLAA. While it is on it is what smooths
  the edges, and the anti-aliasing setting is greyed out.
- **Ray Reconstruction**: when rays are traced and Super Resolution is
  on, on a card that does it. Solari then stops reusing samples (ReSTIR),
  which DLSS does not need.

On a card that is not NVIDIA's, or with a driver too old, the section
says that this card does not do DLSS, and nothing else changes.

### Building with it

```sh
git clone --depth 1 --branch v310.9.1 https://github.com/NVIDIA/DLSS.git
export DLSS_SDK=$PWD/DLSS      # the version the engine's binding is made for
export VULKAN_SDK=/usr         # where include/vulkan is (libvulkan-dev)
# and clang, for the bindings: apt install clang libclang-dev
cargo build --release -p rustine-client --features dlss
make check-dlss                # the lints, for a change to dlss.rs
```

The game looks for NVIDIA's libraries beside its own executable:
`libnvidia-ngx-dlss.so.310.9.1` and `libnvidia-ngx-dlssd.so.310.9.1` on
Linux (`$DLSS_SDK/lib/Linux_x86_64/rel`), `nvngx_dlss.dll` and
`nvngx_dlssd.dll` on Windows (`$DLSS_SDK/lib/Windows_x86_64/rel`).

### What is left before a published build has it

1. **It has never run on an NVIDIA card.** The Linux build links, starts
   and says "this card does not do DLSS" on a software renderer; that is
   all that could be tried where this was written. The first thing to do
   is to look at it on an RTX card.
2. **Windows.** NVIDIA's static library for Windows is built for
   Microsoft's compiler; the Windows game is built on Linux for
   `x86_64-pc-windows-gnu` (`docs/release.md`), which does not link it.
   A Windows game with DLSS is built for `x86_64-pc-windows-msvc`, with
   Microsoft's C runtime and SDK (under Microsoft's own terms), and ships
   that runtime; the installer and the self-update are to be tried again
   on that build (`make test-self-update`).
3. **The installer** has to carry NVIDIA's two libraries and the notices
   NVIDIA asks for (section 9.5 of the SDK's programming guide), and the
   download page to say that the game contains them.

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
written, a frame every second or two at a small size. The velodrome and
whole routes of thirty kilometres (2.5 million triangles) load and draw.
It has not yet been run on a graphics card: frame rates, the grain in
motion and the memory a whole route takes there are unknown, which is
what "experimental" means here.

One thing software rendering did show: a whole route in one buffer is
more than some drivers let a shader read at once. The game keeps mesh
buffers under half of what the card allows.
