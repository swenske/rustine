# Rustine

An open-source indoor cycling game for Linux, written in Rust: ride your smart
trainer through procedurally generated roads (or real topography), shift with
Zwift Ride controllers, and ride with friends.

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

## Build

Needs Rust (stable) and the D-Bus headers BlueZ is reached through:

```sh
sudo apt install pkg-config libdbus-1-dev bluez
cargo build --release
```

The binary only needs glibc 2.34 or newer, `libdbus-1` and a running
`bluetoothd`.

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

## Layout

```
crates/
├─ proto/   wire formats: Zwift controllers, FTMS, cycling power, heart rate (no I/O)
└─ hub/     Bluetooth LE through btleplug/BlueZ + the rustine-hub CLI
```

Planned, roughly in this order: virtual shifting on the trainer (FTMS
simulation first, Zwift's trainer protocol next), a 3D client (Bevy), seeded
procedural roads and terrain, real topography (GPX + elevation models +
OpenStreetMap), and a small multiplayer server for rides with friends. The
engine stays at the edge: protocols, physics and world generation are plain
crates shared by the client and the server.

## Protocol notes and credits

Talking to Zwift hardware relies on what the community has documented
publicly, notably [ajchellew/zwiftplay](https://github.com/ajchellew/zwiftplay),
[OpenBikeControl/bikecontrol](https://github.com/OpenBikeControl/bikecontrol)
and [pymmog/virtual-cog](https://github.com/pymmog/virtual-cog), checked
against our own captures. No code was copied from them. FTMS, Cycling Power
and Heart Rate follow the Bluetooth SIG specifications.

Rustine is an independent interoperability project, not affiliated with or
endorsed by Zwift, Inc. or Wahoo Fitness. Product names belong to their
owners and are used only to say what Rustine works with.
