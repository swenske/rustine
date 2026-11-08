# Rustine

An open-source indoor cycling game for **Linux and Windows**, written in Rust:
ride your smart trainer on procedurally generated roads, real topography or
roads you filmed yourself, shift with Zwift Ride controllers, ride with
friends, and send your rides to Strava.

> *Rustine* is French for the patch you glue on a punctured inner tube.

**Status: very early.** What exists today is `rustine-hub`, a command-line
tool that finds the controllers, trainers and sensors around the bike and
records what they send. Everything else is a plan.

## Hardware

| Device | Firmware | Status |
|---|---|---|
| Zwift Ride controllers (V1) | 1.2.0 | target, being captured |
| Wahoo KICKR CORE (Zwift One, Zwift Cog) | 1.5.36 | target, being captured |
| Any FTMS trainer, BLE power meter, BLE heart rate strap | – | standard profiles, decoded |

> **Do not update your Zwift Ride controllers past firmware 1.2.0** (nor use a
> Click V2): later firmware only works with an app after a handshake that
> Zwift's servers renew about every 24 hours. Rustine will not try to get
> around that.

## Platforms

Linux and Windows are both first-class targets. Development happens on Linux
(BlueZ); Windows builds are cross-compiled and use the native Windows
Bluetooth LE API. Nothing in the shared crates may depend on one platform.

## Build

On Linux, Rust (stable) plus the D-Bus headers BlueZ is reached through:

```sh
sudo apt install pkg-config libdbus-1-dev bluez
cargo build --release
```

The Linux binary needs glibc 2.34 or newer, `libdbus-1` and a running
`bluetoothd`.

Windows binaries are cross-compiled from Linux:

```sh
sudo apt install gcc-mingw-w64-x86-64
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

The resulting `.exe` only depends on Windows system libraries. It has not
been run against real hardware on Windows yet.

## Usage

```sh
# What is around? Press a button on each controller, pedal to wake the trainer.
rustine-hub scan

# Connect to everything recognised and record what it sends until Ctrl-C.
rustine-hub dump
rustine-hub dump --only ride --seconds 60 --out captures/ride-buttons.jsonl
```

`dump` writes one JSON object per line (`captures/dump-<unix time>.jsonl` by
default): the devices and their advertisements, their GATT layout,
identity characteristics (model, firmware, battery), then every notification
with a timestamp and its raw bytes. The console shows the same stream with
what Rustine can already read (power, cadence, speed, heart rate, Zwift
message types and their protobuf fields).

The only thing `dump` ever writes to a device is `RideOn` to Zwift
controllers, which opens their session (`--no-handshake` skips it). Trainers
are only read and listened to.

## Roadmap

1. **Devices** *(in progress)*: decode the Ride controllers and read the
   trainer, tested against real captures.
2. **Riding**: rider physics and virtual shifting on the trainer, through
   FTMS simulation first, then Zwift's own trainer protocol, which handles
   gear changes in the trainer itself.
3. **Rides out**: FIT export marked as a virtual ride, and upload to Strava.
   Strava's OAuth needs a client secret that an open-source app cannot ship,
   so the token exchange goes through the Rustine server. Garmin Connect
   offers no upload API to independent apps today: rides are imported there
   from the FIT file.
4. **Video routes**, the first rideable milestone: film a road with a camera
   that records GPS in the video (GoPro HERO8 Black for instance), turn the
   track into a route (elevation from a terrain model, not from the GPS;
   stops removed) and play the video back at the rider's pace. Faces and
   number plates must be blurred before a video route is shared publicly.
5. **3D worlds**: a Bevy client, seeded procedural roads and terrain, then
   real topography (GPX, elevation models, OpenStreetMap).
6. **Rides with friends**: a small server relaying positions, with drafting.

## Design

- **A route is a profile**: distance → elevation, grade, coordinates. How it
  is shown (video, procedural 3D, real topography) is a separate layer; the
  trainer, physics, multiplayer and FIT export never look at it.
- **The engine stays at the edge**: protocols, physics and world generation
  are plain crates shared by the client and the server.

```
crates/
├─ proto/   wire formats: Zwift controllers, FTMS, cycling power, heart rate (no I/O)
└─ hub/     Bluetooth LE through btleplug + the rustine-hub CLI
```

## Protocol notes and credits

Talking to Zwift hardware relies on what the community has documented
publicly, notably [ajchellew/zwiftplay](https://github.com/ajchellew/zwiftplay),
[OpenBikeControl/bikecontrol](https://github.com/OpenBikeControl/bikecontrol)
and [pymmog/virtual-cog](https://github.com/pymmog/virtual-cog), checked
against our own captures. No code was copied from them. FTMS, Cycling Power
and Heart Rate follow the Bluetooth SIG specifications.

Rustine is an independent interoperability project, not affiliated with or
endorsed by Zwift, Inc., Wahoo Fitness, Strava, Garmin or GoPro. Product
names belong to their owners and are used only to say what Rustine works
with.

## License

Copyright © 2026 Sébastien Wenske.

Rustine is free software: you can redistribute it and/or modify it under the
terms of the GNU General Public License as published by the Free Software
Foundation, either version 3 of the License, or (at your option) any later
version. It is distributed in the hope that it will be useful, but WITHOUT
ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or
FITNESS FOR A PARTICULAR PURPOSE. See [LICENSE](LICENSE) for the full text.
