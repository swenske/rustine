# Rustine

Open-source indoor cycling game for Linux and Windows, in Rust. The README
holds the pitch, the roadmap and the design; this file holds the rules for
working on the code. Machine-specific setup (where builds run, which machine
is next to the bike) lives in `CLAUDE.local.md`, which is not committed.

## This repository is public

- Never commit internal hostnames, IP addresses, credentials, tokens or
  personal data.
- Raw captures (`captures/`, gitignored) contain device addresses and serial
  numbers. Tests may use excerpts, with addresses and serials replaced.
- Strava and other API secrets never go in the repository or in the client:
  OAuth token exchanges go through the server.

## Layout and boundaries

- `crates/proto`: wire formats only. No I/O, no async, no platform code.
  Every decoder has unit tests, ideally built from real captures.
- `crates/hub`: Bluetooth LE through btleplug (BlueZ on Linux, WinRT on
  Windows), tokio, and the `rustine-hub` CLI.
- Coming crates follow the README: `sim` (physics, gears, drafting), `world`
  (routes and their sources), `net`, `server`, `client` (Bevy). Shared logic
  goes in engine-independent crates; Bevy only appears in `client`.
- A route is a profile (distance → elevation, grade, coordinates). Video,
  procedural 3D and real topography are interchangeable ways of showing it.
- Linux and Windows are both first-class: no platform-only dependency in a
  shared crate, platform code behind `cfg`, and the Windows target must keep
  building.

## Hardware safety

- Nothing writes to a trainer unless the user asked for that command. `dump`
  only listens to trainers; its only write is `RideOn` to Zwift controllers.
- Never suggest or perform a controller firmware update: Zwift Ride firmware
  newer than 1.2.0 is locked to Zwift.
- When Zwift-protocol virtual shifting gets implemented, turn it off when
  the app stops or the trainer disconnects (KICKR CORE firmware 1.5.36 fixed
  a bug where it stayed on).

## Licence

Rustine is GPL-3.0-or-later (`LICENSE`, `license.workspace = true` in every
crate). Dependencies and any third-party code must be GPL-3.0 compatible:
MIT, Apache-2.0, BSD, ISC, Zlib, MPL-2.0, LGPL and the like are fine;
GPL-2.0-only, proprietary or non-commercial licences are not.

## Protocol sources

Protocol facts may come from public community work (see the README) and
from our captures. Do not copy code from projects under non-permissive
licences (BikeControl has been non-commercial since its `gpl3` tag):
reimplement from the facts. pymmog/virtual-cog's `zwift.proto` is in the
public domain (Unlicense) and is the reference for the Zwift trainer
protocol (`HubCommand`, `SimulationParam`, `PhysicalParam.GearRatioX10000`,
`HubRidingData`).

## Checks

All of these must pass before a commit:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --target x86_64-pc-windows-gnu   # Windows must keep building
```

## Conventions

- English for code, comments, docs and commit messages.
- Conventional Commits (`feat:`, `fix:`, `docs:`, `refactor:`, `test:`,
  `chore:`).
- Dependencies are declared once in the root `Cargo.toml`
  (`[workspace.dependencies]`) and lints in `[workspace.lints]`.
- Default rustfmt settings.
