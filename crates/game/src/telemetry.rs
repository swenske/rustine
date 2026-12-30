//! What the game tells its server of how it is played, as far as the
//! player lets it (`rustine_net::telemetry`, chosen kind by kind in the
//! settings' Privacy page or when asking for an account): the devices
//! used this run with what they say of themselves, the time played and the
//! settings in use, the computer. The game shell counts the time and says
//! what the computer is; the menus send the report (`Menus::tell`), at the
//! start of a session and at the end of each ride. Nothing is told that
//! the player did not tick.

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

use rustine_hub::control::Protocol;
use rustine_net::telemetry::{Consent, Device, Report, System, Usage};
use rustine_proto::DeviceKind;

use crate::config::Config;
use crate::devices::Devices;

/// The time played and the frames drawn since the last report.
#[derive(Debug, Default)]
pub struct Telemetry {
    menus_s: f64,
    riding_s: f64,
    rides: u32,
    /// Frames drawn while riding, and in how long.
    frames: (u64, f64),
}

impl Telemetry {
    /// A frame of `dt` seconds went by, riding or in the menus.
    pub fn frame(&mut self, dt: f64, riding: bool) {
        if !(0.0..1.0).contains(&dt) {
            return;
        }
        if riding {
            self.riding_s += dt;
            self.frames.0 += 1;
            self.frames.1 += dt;
        } else {
            self.menus_s += dt;
        }
    }

    /// A ride started.
    pub fn ride_started(&mut self) {
        self.rides += 1;
    }

    /// The frames a second while riding, since the last report.
    pub fn fps(&self) -> Option<f32> {
        (self.frames.1 >= 10.0).then_some((self.frames.0 as f64 / self.frames.1) as f32)
    }

    /// What there is to tell of this computer (`computer`), as far as
    /// `consent` goes: none when it goes nowhere. What was counted starts
    /// again.
    pub fn report(
        &mut self,
        consent: Consent,
        computer: &str,
        system: Option<System>,
        devices: &Devices,
        config: &Config,
    ) -> Option<Report> {
        if !consent.any() {
            return None;
        }
        let counted = std::mem::take(self);
        let report = Report {
            computer: computer.to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            system: system.filter(|_| consent.system).map(|system| System {
                fps: counted.fps(),
                bluetooth: devices.adapter.clone(),
                ..system
            }),
            devices: consent
                .devices
                .then(|| told_devices(devices))
                .filter(|seen| !seen.is_empty()),
            usage: consent.usage.then(|| Usage {
                menus_s: counted.menus_s.round() as u32,
                riding_s: counted.riding_s.round() as u32,
                rides: counted.rides,
                settings: settings(config),
            }),
        };
        Some(report)
    }
}

/// This computer's number in what the game tells: the one drawn before,
/// else one drawn now (to be saved).
pub fn computer(config: &mut Config) -> String {
    config
        .computer
        .get_or_insert_with(|| {
            let drawn = RandomState::new().build_hasher().finish();
            format!("{drawn:016x}")
        })
        .clone()
}

/// What a device is to the game, as a report says it.
fn kind(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::FtmsTrainer | DeviceKind::FecTrainer => "trainer",
        DeviceKind::CyclingPower => "power",
        DeviceKind::HeartRate => "heart_rate",
        DeviceKind::ZwiftController(_) => "controller",
    }
}

/// The devices connected this run, with what they said of themselves.
pub fn told_devices(devices: &Devices) -> Vec<Device> {
    devices
        .seen
        .iter()
        .map(|seen| Device {
            kind: kind(seen.kind).to_string(),
            name: seen.name.clone(),
            manufacturer: seen.info.manufacturer.clone(),
            model: seen.info.model.clone(),
            firmware: seen.info.firmware.clone(),
            hardware: seen.info.hardware.clone(),
            software: seen.info.software.clone(),
            protocol: seen.protocol.map(|protocol| {
                match protocol {
                    Protocol::Ftms => "ftms",
                    Protocol::Levels => "levels",
                    Protocol::Fec => "fec",
                    Protocol::Zwift => "zwift",
                }
                .to_string()
            }),
        })
        .collect()
}

/// The settings in use, by the names the game gives them.
pub fn settings(config: &Config) -> BTreeMap<String, String> {
    let video = &config.video;
    let trainer = &config.trainer;
    let ambiance = &config.ambiance;
    let on = |b: bool| if b { "on" } else { "off" }.to_string();
    let mut all = BTreeMap::new();
    let mut put = |key: &str, value: String| {
        all.insert(key.to_string(), value);
    };
    put("language", config.language.clone().unwrap_or_default());
    put("video.light_mode", on(config.low_graphics));
    put("video.fullscreen", on(video.fullscreen));
    put(
        "video.window",
        video
            .size
            .map_or_else(String::new, |(w, h)| format!("{w}×{h}")),
    );
    put("video.vsync", on(video.vsync));
    put("video.hdr", on(video.hdr));
    put("video.anti_aliasing", format!("{:?}", video.anti_aliasing));
    put("video.render_scale", video.render_scale.to_string());
    put("video.bloom", on(video.bloom));
    put("video.sharpening", on(video.sharpening));
    put("video.bokeh", on(video.bokeh));
    put("video.ambient_occlusion", on(video.ambient_occlusion));
    put("video.light_shafts", on(video.light_shafts));
    put("video.reflections", on(video.reflections));
    put("video.falling", on(video.falling));
    put("video.wind", on(video.wind));
    put("video.materials", on(video.materials));
    put("video.fine_shadows", on(video.fine_shadows));
    put("video.fps", on(video.fps));
    put(
        "video.gpu",
        if video.gpu.is_some() {
            "chosen"
        } else {
            "auto"
        }
        .to_string(),
    );
    put(
        "video.screen",
        if video.monitor.is_some() {
            "chosen"
        } else {
            "auto"
        }
        .to_string(),
    );
    put(
        "video.driver",
        match video.driver {
            crate::gpu::DriverChoice::Auto => "auto",
            crate::gpu::DriverChoice::Vulkan => "vulkan",
            crate::gpu::DriverChoice::Direct3d12 => "d3d12",
        }
        .to_string(),
    );
    put("trainer.resistance", on(trainer.resistance));
    put("trainer.difficulty", trainer.difficulty_pct.to_string());
    put("trainer.brakes", on(trainer.brakes));
    put("ambiance.start_hour", format!("{:.1}", ambiance.start_hour));
    put("ambiance.time_passes", on(ambiance.time_passes));
    put("ambiance.weather", format!("{:?}", ambiance.weather));
    put("ambiance.season", format!("{:?}", ambiance.season));
    put("warm_up", on(config.warm_up.on));
    put("warm_up.laps", config.warm_up.laps().to_string());
    put("warm_up.keep", on(config.warm_up.keep));
    // Not the weight: it is the player's vault's (`rustine_net::vault`).
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system() -> System {
        System {
            os: "Linux".to_string(),
            ram_mb: 64_000,
            ..System::default()
        }
    }

    #[test]
    fn nothing_is_told_but_what_the_player_ticked() {
        let mut telemetry = Telemetry::default();
        let (devices, config) = (Devices::default(), Config::default());
        telemetry.frame(0.5, false);
        assert_eq!(
            telemetry.report(Consent::default(), "0", Some(system()), &devices, &config),
            None
        );
        let only_usage = Consent {
            usage: true,
            ..Consent::default()
        };
        let report = telemetry
            .report(
                only_usage,
                "0123456789abcdef",
                Some(system()),
                &devices,
                &config,
            )
            .unwrap();
        assert_eq!((report.system, report.devices), (None, None));
        let usage = report.usage.unwrap();
        assert_eq!(
            usage.menus_s, 1,
            "half a second, counted before nothing went"
        );
        assert_eq!(
            usage.settings["trainer.difficulty"],
            config.trainer.difficulty_pct.to_string()
        );
    }

    #[test]
    fn the_time_and_the_frames_are_counted_until_told() {
        let mut telemetry = Telemetry::default();
        telemetry.ride_started();
        for _ in 0..1200 {
            telemetry.frame(1.0 / 60.0, true);
        }
        telemetry.frame(2.0, false);
        assert_eq!(telemetry.fps().map(f32::round), Some(60.0));
        let all = Consent {
            devices: true,
            usage: true,
            system: true,
        };
        let report = telemetry
            .report(
                all,
                "0123456789abcdef",
                Some(system()),
                &Devices::default(),
                &Config::default(),
            )
            .unwrap();
        assert_eq!(report.system.unwrap().fps.map(f32::round), Some(60.0));
        assert_eq!(report.devices, None, "no device, nothing to say");
        let usage = report.usage.unwrap();
        assert_eq!((usage.riding_s, usage.rides), (20, 1));
        // Told: counted again from nothing.
        assert_eq!(telemetry.fps(), None);
    }

    #[test]
    fn a_computer_is_named_once() {
        let mut config = Config::default();
        let first = computer(&mut config);
        assert!(rustine_net::telemetry::valid_computer(&first));
        assert_eq!(computer(&mut config), first);
    }
}
