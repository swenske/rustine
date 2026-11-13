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
use godot::classes::base_material_3d::Flags;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::{
    Camera3D, INode3D, Input as Keyboard, MeshInstance3D, Node3D, Os, RenderingServer,
    StandardMaterial3D,
};
use godot::global::{Error, Key};
use godot::prelude::*;
use rustine_game::args::Args;
use rustine_game::config::Config;
use rustine_game::daylight::{Clock, Daylight, EVENING};
use rustine_game::devices::Devices;
use rustine_game::hud::{Hud, Signs};
use rustine_game::night::Lighting;
use rustine_game::picture::Picture;
use rustine_game::presence::Presence;
use rustine_game::ride::{Input, RideSession, looking_to};
use rustine_game::rider::Colors;
use rustine_game::route::{self as roads, ROAD_HAZE_M};
use rustine_game::screenshot::Shots;
use rustine_game::traffic::Rider;
use rustine_game::trainer::{self, road_grade};
use rustine_game::weather::{self, RAIN_BOX, RAIN_FALLS, Weather};
use rustine_game::window::parse_size;
use rustine_world::ROAD_HALF_WIDTH;
use rustine_world::Route;
use tracing::{debug, info, warn};

use crate::convert::{quaternion, vector};
use crate::hud::HudView;
use crate::life::{Eye, Life, Models};
use crate::light::{Light, painted_dim};
use crate::mesh::{array_mesh, glow_at, material, painted};
use crate::night::{NightLights, placed};
use crate::rider::{Body, Rig};
use crate::sky::Sky;
use crate::together::Together;
use crate::traffic::Traffic;
use crate::world::Drawn;

/// Further than this from where it should be, the camera jumps there
/// instead of gliding (metres).
const CUT: f32 = 400.0;
/// The same on a road, where the camera is never far behind its rider.
const ROAD_CUT: f32 = 40.0;
/// The haze around the velodrome: where it starts, where it hides all.
const HAZE_M: (f32, f32) = (140.0, 900.0);
/// The camera's field of view, up and down, degrees: the Bevy game's.
const FOV_DEG: f32 = 45.0;
/// How often the light and the sky are made the hour's, seconds.
const PAINT_EVERY_S: f32 = 0.5;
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
    clock: Clock,
    light: Option<Light>,
    sky: Option<Sky>,
    night_lights: Option<NightLights>,
    life: Option<Life>,
    hud: Option<HudView>,
    presence: Presence,
    together: Option<Together>,
    signs: Signs,
    traffic: Option<Traffic>,
    /// The rain around the camera, and how far it has fallen.
    rain: Option<(Gd<MeshInstance3D>, Gd<StandardMaterial3D>)>,
    fallen: f32,
    /// What the cars' lamps glow with.
    car_lamps: Option<[(Gd<StandardMaterial3D>, f32); 2]>,
    /// Seconds since the light and the sky were last made the hour's.
    since_painted: f32,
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
    /// + and -, the same.
    shifting: (bool, bool),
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
            clock: Clock::default(),
            light: None,
            sky: None,
            night_lights: None,
            life: None,
            hud: None,
            presence: Presence::default(),
            together: None,
            signs: Signs::default(),
            traffic: None,
            rain: None,
            fallen: 0.0,
            car_lamps: None,
            since_painted: 0.0,
            devices: Devices::default(),
            body: None,
            camera: None,
            eye: None,
            shots: None,
            seconds: 0.0,
            held: (false, false),
            shifting: (false, false),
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
        rustine_game::i18n::start(self.config.language.as_deref());
        let video = self.args.video(&self.config.video);
        let asked = self.args.size.as_deref().and_then(parse_size);
        if let Some(mut window) = self.base().get_window() {
            crate::video::window(&mut window, &video, asked);
        }
        let picture = Picture::of(self.args.low, &video);
        if let Some(mut viewport) = self.base().get_viewport() {
            crate::video::smoothing(&mut viewport, &picture);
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
        let models = Models::new(&material);
        let life = match &self.route {
            Some(route) => Life::route(route, &models),
            None => Life::velodrome(&models),
        };
        self.base_mut().add_child(&life.root);
        self.life = Some(life);
        if let Some(route) = self.route.clone() {
            let traffic = Traffic::of(route, &models);
            self.base_mut().add_child(&traffic.root);
            self.traffic = Some(traffic);
        }
        self.car_lamps = Some([models.lamp.clone(), models.rear_lamp.clone()]);
        // The rain: streaks in a box around the camera, two boxes high,
        // which fall through it; painted, in the haze.
        let mut streaks = painted();
        streaks.set_flag(Flags::DISABLE_FOG, false);
        let mut rain = MeshInstance3D::new_alloc();
        rain.set_mesh(&array_mesh(&weather::rain()));
        rain.set_material_override(&streaks);
        rain.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        rain.set_visible(false);
        self.base_mut().add_child(&rain);
        self.rain = Some((rain, streaks));
        let look = self.config.appearance.unwrap_or_default();
        let body = Body::new(&Colors::from(&look), &material);
        self.base_mut().add_child(&body.root);
        self.body = Some(body);

        let held = weather::held(self.args.weather, self.config.ambiance.weather);
        self.weather = Weather::starting(held, weather::fresh_seed());
        self.clock = Clock::starting(self.args.hour, self.config.ambiance.start_hour);
        let mut light = Light::new();
        light.picture(&picture);
        self.base_mut().add_child(&light.sun);
        self.base_mut().add_child(&light.node);
        light.set(&self.daylight(), self.haze());
        self.light = Some(light);
        let night_lights = NightLights::new();
        self.base_mut().add_child(&night_lights.root);
        self.night_lights = Some(night_lights);
        if self.route.is_some() {
            let mut sky = Sky::new();
            sky.paint(&self.daylight(), painted_dim(&self.daylight()));
            self.base_mut().add_child(&sky.root);
            self.sky = Some(sky);
        }
        let mut camera = Camera3D::new_alloc();
        camera.set_fov(FOV_DEG);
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
        // Together, on the track, with an account; a demo rides alone.
        if !self.args.demo
            && self.route.is_none()
            && let (Some(server), Some(token)) =
                (self.config.server.clone(), self.config.token.clone())
        {
            self.presence.connect(&server, token);
            let together = Together::new(&material);
            self.base_mut().add_child(&together.root);
            self.together = Some(together);
        }
        let hud = HudView::new();
        self.base_mut().add_child(&hud.layer);
        self.hud = Some(hud);
    }

    /// The game ends: the trainer is handed back and every device let go
    /// now, rather than whenever what is left of the game goes.
    fn exit_tree(&mut self) {
        self.devices.stop();
        self.presence.leave();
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
        // The gears: + and -, and the Ride's shifters, on a trainer that
        // has them.
        let shifting = (
            keys.is_key_label_pressed(Key::PLUS) || keys.is_key_pressed(Key::KP_ADD),
            keys.is_key_label_pressed(Key::MINUS) || keys.is_key_pressed(Key::KP_SUBTRACT),
        );
        let by = pressed(shifting.0, self.shifting.0) - pressed(shifting.1, self.shifting.1);
        self.shifting = shifting;
        self.devices.shift(by as i32, true);
        // What is asked of the trainer, every frame: the feed writes only
        // what changed, and only what the player asked for
        // (`trainer::wish`: never in a demo nor with simulated power).
        let grade = route
            .as_deref()
            .map_or(0.0, |route| road_grade(route, self.session.road_m()));
        self.devices.wish(trainer::wish(
            &self.config,
            self.args.demo,
            self.args.simulate_power,
            grade,
            self.devices.gear,
        ));
        self.session.step(&input, route.as_deref(), true, dt);
        let (position, rotation, pose) = self.session.pose(route.as_deref(), true, self.seconds);
        let held = weather::held(self.args.weather, self.config.ambiance.weather);
        self.weather.ride_on(held, dt);
        let passes = self.config.ambiance.time_passes && !self.args.hold_hour;
        self.clock.ride_on(passes, dt);
        let conditions = self.weather.conditions;
        // Lamps come on earlier under a grey sky.
        let night = (Daylight::at(self.clock.hour).night + 0.3 * conditions.grey).min(1.0);
        let dim = painted_dim(&self.daylight());
        if let Some(drawn) = &mut self.drawn {
            drawn.show(night, conditions.cover, dim);
        }
        // The light and the sky, the hour's, twice a second.
        self.since_painted += dt;
        if self.since_painted >= PAINT_EVERY_S {
            self.since_painted = 0.0;
            let (daylight, haze) = (self.daylight(), self.haze());
            if let Some(light) = &mut self.light {
                light.set(&daylight, haze);
            }
            if let Some(sky) = &mut self.sky {
                sky.paint(&daylight, painted_dim(&daylight));
            }
        }
        let rig = Rig {
            crank_angle: self.session.crank_angle,
            wheel_angle: self.session.wheel_angle,
            stand: self.session.stand,
        };
        let braking = self.session.brake > 0.05;
        if let Some(body) = &mut self.body {
            body.place(position, rotation, rig);
            body.lamps(night >= EVENING, braking, dim);
        }
        if let Some(traffic) = &mut self.traffic {
            traffic.drive(
                Some(Rider {
                    d: self.session.road_m() as f32,
                    across: self.session.lateral_m - ROAD_HALF_WIDTH,
                    speed: self.session.motion.speed_mps,
                }),
                dt,
            );
        }
        if let Some(lamps) = &mut self.car_lamps {
            for (material, strongest) in lamps {
                glow_at(material, *strongest, dim);
            }
        }
        if let Some(lights) = &mut self.night_lights {
            let cars = self
                .traffic
                .as_ref()
                .map(Traffic::placed)
                .unwrap_or_default();
            let lighting = Lighting::now(
                self.clock.hour,
                conditions.grey,
                self.drawn
                    .as_ref()
                    .and_then(|drawn| drawn.nightscape.as_ref()),
                placed(position, rotation),
                braking,
                &cars,
            );
            lights.place(&lighting);
        }
        if let Some(sky) = &mut self.sky {
            sky.carry(pose.position);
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
        self.fallen = (self.fallen + dt * RAIN_FALLS) % RAIN_BOX.y;
        if let Some((rain, streaks)) = &mut self.rain {
            let shown = conditions.rain > 0.4;
            if rain.is_visible() != shown {
                rain.set_visible(shown);
            }
            // Two boxes high, the lower one around the camera, falling by
            // one box and again.
            rain.set_position(vector(eye - Vec3::Y * (RAIN_BOX.y * 0.75 + self.fallen)));
            streaks.set_albedo(Color::from_rgb(dim, dim, dim));
        }
        if let Some(light) = &mut self.light {
            light.focus(eye.distance(pose.position + Vec3::Y * 0.9));
        }
        if let Some(together) = &mut self.together {
            together.step(&mut self.presence, &mut self.session, now, dt, eye);
        }
        if let Some(life) = &mut self.life {
            let looking = Eye {
                at: eye,
                forward: (target - eye).normalize_or(Vec3::NEG_Z),
                half_fov: (FOV_DEG / 2.0).to_radians(),
            };
            life.step(self.seconds, dt, pose.position, &looking, night, dim);
        }
        if let Some(camera) = &mut self.camera {
            camera.set_position(vector(eye));
            camera.set_quaternion(quaternion(looking_to(target - eye, Vec3::Y)));
        }

        self.signs
            .ride_on(route.as_deref(), self.session.road_m(), dt);
        let hud = Hud::of(
            &self.session,
            &self.devices,
            &self.presence,
            route.as_deref(),
            self.signs.shown(),
            // A demo has nowhere to go back to.
            true,
        );
        let size = self
            .base()
            .get_viewport()
            .map(|v| v.get_visible_rect().size);
        if let (Some(view), Some(size)) = (&mut self.hud, size) {
            view.show(&hud, size);
        }

        self.capture();
    }
}

impl RustineGame {
    /// The light of this hour, under this weather.
    fn daylight(&self) -> Daylight {
        Daylight::at(self.clock.hour).weathered(&self.weather.conditions)
    }

    /// As far as the haze of the place lets one see, or the weather.
    fn haze(&self) -> (f32, f32) {
        let base = if self.route.is_some() {
            ROAD_HAZE_M
        } else {
            HAZE_M
        };
        self.weather.conditions.haze(base)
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
