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
  Reconstruction, which the game does not have (below).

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

The engine can use NVIDIA's DLSS for two things: a sharp picture made
from a smaller one (Super Resolution), and the cleaning of what rays find
(Ray Reconstruction, which Solari is designed around). The game uses
neither, and no published build can today:

1. **Licence.** DLSS comes as NVIDIA's SDK, under
   [NVIDIA's own licence](https://github.com/NVIDIA/DLSS/blob/v310.9.1/LICENSE.txt),
   which whoever builds with it has to accept, and which is not a free
   software licence. A game built with it contains NVIDIA's code (a
   static library) and ships NVIDIA's libraries beside it. Rustine is
   GPL-3.0-or-later and takes no dependency that is not compatible with
   it (`CLAUDE.md`, `make notices`): shipping DLSS takes a decision of
   the project's copyright holder (an additional permission, in the
   sense of section 7 of the GPL, for that one library), not a change
   somebody slips in.
2. **Toolchain.** NVIDIA's static library for Windows is built for
   Microsoft's compiler. The Windows game is built on Linux for
   `x86_64-pc-windows-gnu` (`docs/release.md`), which does not link it:
   a game with DLSS is built for `x86_64-pc-windows-msvc`, with
   Microsoft's libraries, and the installer and the self-update have to
   be tried again on that build.
3. **It cannot be half done.** The engine's DLSS code is only compiled
   with the SDK present (its "mock" switch removes the code altogether),
   so the game's side of it cannot even be checked to compile without
   accepting the licence. It is a few dozen lines once the two points
   above are settled: a project identifier before the engine's plugins,
   `Dlss<DlssRayReconstructionFeature>` on the camera where the engine
   says the card can, `Dlss<DlssSuperResolutionFeature>` as one more way
   of smoothing edges, and the two libraries in the installer with the
   notices NVIDIA asks for.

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
