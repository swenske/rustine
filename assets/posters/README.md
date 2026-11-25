# Rustine's posters

Posters, a box sleeve and a few visuals of the game, in French and in
English (what the website shows in German too), kept as their sources: they
can still be changed.

| Board | What it is |
| --- | --- |
| A `Main` | Le Col: the Col du Lurenberg, a travel poster (a tweak picks the season) |
| B `Nuit` | The sun goes down: day and night (tweaks: a shooting star, eyes in the woods) |
| C `Rustine` | The word "rustine", as in a dictionary |
| K `Velodrome` | The velodrome, a travel poster, drawn from `velodrome.rs` |
| D `Jaquette` | A box sleeve: back, spine, front (a tweak picks the cover) |
| E `Capsule` | A 2:3 vignette (a tweak picks the band's colour) |
| F `Banniere` | A 1200×630 banner (a tweak picks the pair of pictures) |
| N° 01–15 `Voyage-NN-…` | "Les parcours de Rustine": a travel poster for each route the website shows (and N° 15, the owner's own loop, which it does not) |
| N° 2–6 `Listenbourg-NN-…` | "Les routes du Listenbourg": the game's own routes, a series apart (N° 1 is K, the velodrome): the Col du Lurenberg, the Col du Firn, the Grand Erg, the Glutberg, the Voie céleste (in the game as they load: `crates/server/web/img/affiches/<lang>/firn-large.webp`, `erg-large.webp`, `glutberg-large.webp`, `lumen-large.webp`), and `Listenbourg-Carte`, the map of its lands and roads; all on the website's home page, in a row of their own (`listenbourg-map`, `firn`, `erg`, `glutberg`, `lumen`, each also `-large`) |
| G `Topo` | The Col du Lurenberg as a topographic map, 1:25,000 on A4 |
| H `Ftp` | Twenty minutes: the FTP test |
| I `Tours` | One more lap: the lap board, in the game's own font of lights |
| J `Photo` | Photo mode (a tweak picks the picture) |

`NAME-en.dc.html` is the English copy of `NAME.dc.html`, and
`NAME-de.dc.html` the German one of a poster the website shows.

## The format

They are the files of a Design canvas on claude.ai: `project/canvas.json`
says where each board stands, its title and the notes between them, and
each board is a `.dc.html` file: HTML inside `<x-dc>` (its fonts and
classes in `<helmet>`), and at the bottom a small component whose
`renderVals()` gives what a `{{hole}}` shows, from the tweaks declared in
`data-props`. They are A4 at 96 dpi (794×1123) unless said otherwise.

To see them and change them on a canvas, publish the `project/` folder
into a Design artifact: the type brings its viewer (`support.js`, which is
not part of this repository). As text, they change like any HTML page.

## Images

A board names a picture by where the canvas keeps it, `/_blob/<id>`;
`images.json` says which file each one is:

| id | File |
| --- | --- |
| `f0c952ac5e0e2b5685edb2eb2a985b3a` | `images/parcours-col-selva.webp` |
| `501c1702c601b81a5895eebad54c4377` | `images/parcours-cretes.webp` |
| `929c5c00573fb5a8cbb5f6b0647d9593` | `images/parcours-port-de-la-selva.webp` |
| `54a0ca0497c1e8ffdc8276a78c06f436` | `images/parcours-montgo.webp` |
| `451448319299f98ff8dd878f94d24986` | `images/parcours-viosne.webp` |
| `77871c676c831364f408eb566ddbf42c` | `images/velodrome-above.webp` |
| `cc1649076c80c3743cefe63233b4d238` | `images/relief.webp` |
| `818a74752491a878f02406dc3aa43b12` | `images/contours.svg` |
| `6e766555e4cb62b08a0de201e671b716` | `images/col-hairpin.webp` |
| `c3c18f0ce343714c73e6c3186f17933d` | `images/col-village.webp` |

On another canvas, upload them and put their new ids in the boards.
The `parcours-…` pictures are the game's (`--clean`), `col-hairpin` and
`col-village` too, on the Col du Lurenberg, and `velodrome-above`, the
velodrome from above (the sleeve's), which the website showed until its
closing picture became a photo of the photo mode.

## What draws them

The scripts are in `scripts/posters/`:

- `shapes.py ROUTE.json…`: a route's profile and its line seen from
  above, as the SVG paths of a travel poster's band (a box of 300×56 and
  one of 100×100). A route's distance and climb are the website's
  (`crates/server/locales/*.toml`, `[web.home]`).
- `topo.py ROUTE.json OUT`: the Col du Lurenberg's map (`relief`,
  `contours.svg`, and the road and places the board draws), from the
  route file the game writes into its data directory's `generated/`.
- `velodrome.py` and `velodrome-poster.py OUT`: the velodrome in
  perspective, from the numbers of `crates/game/src/velodrome.rs`, and
  its board.
- `translate.py LANG project crates/game/src/lap_board.rs`: the copies
  in English (`en`, every board) and German (`de`, the travel posters),
  all written again from the French boards (the `-en` and `-de` files are
  not edited by hand; a French text changed is changed in its table
  there).
- `render.py` and `render.mjs`: the boards as pictures (below).

A new route gets the next number of the series, on the same template
(`CLAUDE.md`, Conventions), and its poster goes on the website's home
page.

## Pictures

`render.py html` writes each board as a plain page (its tweaks at their
defaults, its fonts from files: Archivo's variable font and Ubuntu's
Regular, Medium and Bold, from Google Fonts), which `render.mjs` draws
in Playwright's Chromium at a scale:

- for print, 6.2475: A2 at 300 dpi (4961×7016, the photo mode across),
  with the Col's relief drawn finer (`topo.py ROUTE OUT 7`, given with
  `--image`); the sleeve at its own size, 3.125 (273×183 mm at 300 dpi);
  then `render.py dpi 300` says so in the PNGs;
- for the website, 2, then made 660 pixels wide in WebP (quality 82):
  `crates/server/web/img/affiches/<lang>/<route>.webp`, the travel
  posters in the page's language, and for its FTP section the Col du
  Lurenberg's three (`lurenberg-map`, `ftp-test`, `lurenberg`: G, H, A);
  each also 1320 pixels wide (`…-large.webp`), shown when it is clicked.

`col-hairpin` and `col-village` are 1600×900: the photo mode's poster
comes out softer in A2 than the others.
