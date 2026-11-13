//! The game's node, at the root of the main scene: a run of the game,
//! frame after frame.
//!
//! For now a ride: on the velodrome, or on a route (`--route`), its world
//! as `rustine-game` builds it, the rider, the light of the hour and the
//! weather, and the camera that follows;
//! `--screenshot` captures it as the Bevy game did. The rider's power is
//! the trainer's, the keyboard's, or simulated (`--demo`,
//! `--simulate-power`). Nothing is asked of the trainer yet: it is only
//! read.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use clap::{CommandFactory, FromArgMatches, Parser};
use glam::Vec3;
use godot::classes::directional_light_3d::ShadowMode;
use godot::classes::environment::{AmbientSource, BgMode, FogMode, ToneMapper};
use godot::classes::light_3d::Param;
use godot::classes::{
    Camera3D, CameraAttributesPractical, DirectionalLight3D, Environment, INode3D,
    Input as Keyboard, Node3D, Os, ProceduralSkyMaterial, RenderingServer, Sky, WorldEnvironment,
};
use godot::global::{Error, Key};
use godot::prelude::*;
use rustine_game::args::Args;
use rustine_game::config::Config;
use rustine_game::daylight::Daylight;
use rustine_game::devices::Devices;
use rustine_game::ride::{Input, RideSession, looking_to};
use rustine_game::rider::Colors;
use rustine_game::route::{self as roads, ROAD_HAZE_M};
use rustine_game::screenshot::Shots;
use rustine_game::weather::{self, Weather};
use rustine_game::window::parse_size;
use rustine_world::Route;
use tracing::{debug, info, warn};

use crate::convert::{quaternion, srgb, vector};
use crate::mesh::material;
use crate::rider::{Body, Rig};
use crate::world::Drawn;

/// Further than this from where it should be, the camera jumps there
/// instead of gliding (metres).
const CUT: f32 = 400.0;
/// The same on a road, where the camera is never far behind its rider.
const ROAD_CUT: f32 = 40.0;
/// The haze around the velodrome: where it starts, where it hides all.
const HAZE_M: (f32, f32) = (140.0, 900.0);
/// How often the log says what the devices read, seconds.
const READINGS_EVERY_S: f32 = 10.0;

#[derive(GodotClass)]
#[class(base = Node3D)]
pub struct RustineGame {
    base: Base<Node3D>,
    args: Args,
    config: Config,
    session: RideSession,
    /// The route ridden; none on the velodrome.
    route: Option<Arc<Route>>,
    drawn: Option<Drawn>,
    weather: Weather,
    hour: f32,
    devices: Devices,
    body: Option<Body>,
    camera: Option<Gd<Camera3D>>,
    /// Where the camera is, once it is somewhere.
    eye: Option<Vec3>,
    shots: Option<Shots>,
    /// Seconds since the game started.
    seconds: f32,
    /// Up and Down, as they were held at the last frame.
    held: (bool, bool),
    /// When the log last said what the devices read.
    readings_at: f32,
}

#[godot_api]
impl INode3D for RustineGame {
    fn init(base: Base<Node3D>) -> Self {
        Self {
            base,
            args: Args::parse_from(["rustine"]),
            config: Config::default(),
            session: RideSession::default(),
            route: None,
            drawn: None,
            weather: Weather::default(),
            hour: 0.0,
            devices: Devices::default(),
            body: None,
            camera: None,
            eye: None,
            shots: None,
            seconds: 0.0,
            held: (false, false),
            readings_at: 0.0,
        }
    }

    fn ready(&mut self) {
        crate::log::start();
        info!(
            "graphics: {}",
            RenderingServer::singleton().get_video_adapter_name()
        );
        self.args = command_line();
        self.config = Config::load();
        if let Some((width, height)) = self.args.size.as_deref().and_then(parse_size) {
            let size = Vector2i::new(width as i32, height as i32);
            if let Some(mut window) = self.base().get_window() {
                window.set_size(size);
            }
        }
        self.shots = Shots::of(&self.args);

        let material = material();
        self.route = self.args.route.clone().and_then(|asked| open_route(&asked));
        let drawn = match &self.route {
            Some(route) => Drawn::route(route, &material),
            None => Drawn::velodrome(&material),
        };
        self.base_mut().add_child(&drawn.root);
        self.drawn = Some(drawn);
        let look = self.config.appearance.unwrap_or_default();
        let body = Body::new(&Colors::from(&look), &material);
        self.base_mut().add_child(&body.root);
        self.body = Some(body);

        let held = weather::held(self.args.weather, self.config.ambiance.weather);
        self.weather = Weather::starting(held, weather::fresh_seed());
        self.hour = self.args.hour.unwrap_or(self.config.ambiance.start_hour);
        self.light(self.hour);
        let mut camera = Camera3D::new_alloc();
        camera.set_fov(45.0);
        camera.set_near(0.1);
        camera.set_far(6000.0);
        self.base_mut().add_child(&camera);
        camera.make_current();
        self.camera = Some(camera);

        self.session = RideSession::start(
            RideSession::default().rider,
            self.config.weight_kg,
            self.route.as_deref(),
            self.args.at,
        );
        self.devices
            .start(!self.args.no_bluetooth, self.args.adapter);
    }

    /// The game ends: the trainer is handed back and every device let go
    /// now, rather than whenever what is left of the game goes.
    fn exit_tree(&mut self) {
        self.devices.stop();
    }

    fn process(&mut self, delta: f64) {
        let dt = (delta as f32).min(0.1);
        self.seconds += delta as f32;
        let now = f64::from(self.seconds);
        self.devices.drain(now);
        let keys = Keyboard::singleton();
        if keys.is_key_pressed(Key::ESCAPE) {
            self.quit();
            return;
        }
        // Up and Down set the simulated power, ten watts a press.
        let held = (keys.is_key_pressed(Key::UP), keys.is_key_pressed(Key::DOWN));
        let pressed = |now: bool, before: bool| f32::from(u8::from(now && !before));
        let up_down = 10.0 * (pressed(held.0, self.held.0) - pressed(held.1, self.held.1));
        self.held = held;
        // Paddles: pushed in, they brake (so does Space); pulled out, they
        // move the rider's line: left paddle (or the Left key) down towards
        // the inside, right paddle (or Right) up the banking.
        let paddles = self.devices.paddles();
        let brake = if keys.is_key_pressed(Key::SPACE) {
            1.0
        } else {
            paddles.push
        };
        let steer = paddles.right_pull - paddles.left_pull
            + f32::from(u8::from(keys.is_key_pressed(Key::RIGHT)))
            - f32::from(u8::from(keys.is_key_pressed(Key::LEFT)));
        let devices = &self.devices;
        let trainer = devices
            .power_w(now)
            .filter(|_| !self.args.simulate_power)
            .map(|p| (p, devices.cadence_rpm(now).unwrap_or(0.0)));
        let input = Input {
            trainer,
            heart_rate: devices.heart_rate(now),
            simulate: self.args.demo || self.args.simulate_power,
            demo_power: self.args.demo_power,
            up_down,
            brake,
            steer,
        };
        if devices.bluetooth_on() && self.seconds - self.readings_at >= READINGS_EVERY_S {
            self.readings_at = self.seconds;
            info!(
                "devices: {}; trainer {:?}, controllers {:?}, heart strap {:?}; {:?} W, {:?} rpm, {:?} bpm",
                devices.status,
                devices.trainer,
                devices.controllers,
                devices.heart_strap,
                devices.power_w(now),
                devices.cadence_rpm(now),
                devices.heart_rate(now),
            );
        }
        let route = self.route.clone();
        self.session.step(&input, route.as_deref(), true, dt);
        let (position, rotation, pose) = self.session.pose(route.as_deref(), true, self.seconds);
        let held = weather::held(self.args.weather, self.config.ambiance.weather);
        self.weather.ride_on(held, dt);
        let conditions = self.weather.conditions;
        if let Some(drawn) = &mut self.drawn {
            // Lamps come on earlier under a grey sky.
            let night = (Daylight::at(self.hour).night + 0.3 * conditions.grey).min(1.0);
            drawn.show(night, conditions.cover);
        }
        let rig = Rig {
            crank_angle: self.session.crank_angle,
            wheel_angle: self.session.wheel_angle,
            stand: self.session.stand,
        };
        if let Some(body) = &mut self.body {
            body.place(position, rotation, rig);
        }

        let on_road = route.is_some();
        let (target, wanted) = if on_road && self.args.high {
            // From high above and behind: the country the road crosses.
            let target = pose.position + pose.forward * 260.0;
            let wanted =
                pose.position - pose.forward * 260.0 + Vec3::Y * 210.0 + pose.outward * 60.0;
            (target, wanted)
        } else if on_road {
            // Over the road behind the rider, looking up the road and at
            // the country ahead (`RiderPose::chase`).
            let behind = pose.position - pose.forward * 8.5 + Vec3::Y * 4.4;
            let (eye, look) = pose
                .chase
                .unwrap_or((behind, pose.position + pose.forward * 7.0));
            (look, eye)
        } else {
            // Behind the rider, above and outside the track.
            let target = pose.position + Vec3::Y;
            (
                target,
                target - pose.forward * 9.5 + Vec3::Y * 6.5 + pose.outward * 4.0,
            )
        };
        // Gliding there; but a jump is a cut, not a flight through the
        // houses.
        let cut = if on_road && !self.args.high {
            ROAD_CUT
        } else {
            CUT
        };
        let eye = match self.eye {
            Some(eye) if eye.distance(wanted) <= cut => eye.lerp(wanted, 1.0 - (-3.0 * dt).exp()),
            _ => wanted,
        };
        self.eye = Some(eye);
        if let Some(camera) = &mut self.camera {
            camera.set_position(vector(eye));
            camera.set_quaternion(quaternion(looking_to(target - eye, Vec3::Y)));
        }

        self.capture();
    }
}

impl RustineGame {
    /// The sun (or the moon) of this hour, the sky and the haze.
    fn light(&mut self, hour: f32) {
        let day = Daylight::at(hour);
        // A light under the horizon would light the haze from below: it
        // stays just over it.
        let towards = day.light.normalize_or(Vec3::Y);
        let towards = Vec3::new(towards.x, towards.y.max(0.03), towards.z).normalize();
        let up = if towards.y.abs() < 0.99 {
            Vec3::Y
        } else {
            Vec3::NEG_Z
        };
        let mut sun = DirectionalLight3D::new_alloc();
        sun.set_quaternion(quaternion(looking_to(-towards, up)));
        sun.set_color(srgb(day.light_color));
        sun.set_param(Param::ENERGY, 1.25 * day.illuminance / 12_000.0);
        sun.set_shadow(day.illuminance > 300.0);
        sun.set_shadow_mode(ShadowMode::PARALLEL_4_SPLITS);
        sun.set_param(Param::SHADOW_MAX_DISTANCE, 260.0);
        self.base_mut().add_child(&sun);

        let mut sky_material = ProceduralSkyMaterial::new_gd();
        sky_material.set_sky_top_color(srgb(day.zenith));
        sky_material.set_sky_horizon_color(srgb(day.horizon));
        sky_material.set_ground_horizon_color(srgb(day.horizon));
        sky_material.set_ground_bottom_color(srgb(day.horizon));
        let mut sky = Sky::new_gd();
        sky.set_material(&sky_material);

        let mut world = Environment::new_gd();
        world.set_background(BgMode::SKY);
        world.set_sky(&sky);
        world.set_ambient_source(AmbientSource::SKY);
        world.set_ambient_light_energy(1.6 + (0.4 - 1.6) * day.night);
        world.set_tonemapper(ToneMapper::AGX);
        world.set_glow_enabled(true);
        world.set_fog_enabled(true);
        world.set_fog_mode(FogMode::DEPTH);
        let haze = if self.route.is_some() {
            ROAD_HAZE_M
        } else {
            HAZE_M
        };
        world.set_fog_depth_begin(haze.0);
        world.set_fog_depth_end(haze.1);
        world.set_fog_light_color(srgb(day.horizon));
        world.set_fog_sky_affect(0.0);
        if !self.args.low {
            world.set_ssao_enabled(true);
            world.set_ssil_enabled(true);
        }
        // The camera opens up as it gets dark, as a camera does.
        let mut exposure = CameraAttributesPractical::new_gd();
        exposure.set_auto_exposure_enabled(true);
        exposure.set_auto_exposure_scale(0.45);
        exposure.set_auto_exposure_speed(4.0);
        exposure.set_auto_exposure_max_sensitivity(300.0);
        let mut node = WorldEnvironment::new_alloc();
        node.set_environment(&world);
        node.set_camera_attributes(&exposure);
        self.base_mut().add_child(&node);
    }

    /// Saves the frames `--screenshot` asks for, and closes the game once
    /// they are on the disk.
    fn capture(&mut self) {
        let now = self.seconds;
        let due = self.shots.as_mut().and_then(|shots| shots.due(now));
        if let Some(path) = due {
            let image = self
                .base()
                .get_viewport()
                .and_then(|viewport| viewport.get_texture())
                .and_then(|texture| texture.get_image());
            let saved = match image {
                Some(image) => image.save_png(path.to_string_lossy().as_ref()) == Error::OK,
                None => false,
            };
            match (&self.shots, saved) {
                (Some(shots), true) => {
                    shots.saved().fetch_add(1, Ordering::SeqCst);
                }
                _ => warn!("cannot save {}", path.display()),
            }
        }
        if self.shots.as_mut().is_some_and(|shots| shots.finished(now)) {
            self.quit();
        }
    }

    fn quit(&mut self) {
        self.base().get_tree().quit();
    }
}

/// The route asked for: a file, or the name of one of the routes
/// directory's.
fn open_route(asked: &Path) -> Option<Arc<Route>> {
    let found = roads::routes_dir()
        .map(|dir| roads::find(&dir))
        .unwrap_or_default();
    let path = roads::named(asked, &found);
    match roads::read(&path) {
        Ok(route) => Some(Arc::new(route)),
        Err(e) => {
            // The velodrome is still there to ride.
            warn!("route {}: {e}", path.display());
            None
        }
    }
}

/// What the game was told: what follows `--`, and what Godot left of the
/// rest (a shortcut of the Bevy game says `rustine.exe --low`). Godot's
/// own words are not the game's, and are let be.
fn command_line() -> Args {
    let os = Os::singleton();
    let mut words = vec!["rustine".to_string()];
    for said in [os.get_cmdline_args(), os.get_cmdline_user_args()] {
        words.extend(said.as_slice().iter().map(|word| word.to_string()));
    }
    debug!("command line: {words:?}");
    let read = Args::command()
        .ignore_errors(true)
        .try_get_matches_from(&words)
        .and_then(|matches| Args::from_arg_matches(&matches));
    match read {
        Ok(args) => args,
        Err(e) => {
            warn!("command line {words:?}: {e}");
            Args::parse_from(["rustine"])
        }
    }
}
