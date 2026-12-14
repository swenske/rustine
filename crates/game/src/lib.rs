//! What the Rustine game is made of, whatever engine draws it: the world a
//! route or the velodrome is built into, what lives in it, the ride, and
//! the game's services (its server, its updates, its rides kept). No engine
//! here: the game shell (`crates/godot`, in Godot) turns its meshes into
//! the engine's and its state into a picture.

pub mod api;
pub mod args;
pub mod autostart;
pub mod away;
pub mod big_screen;
pub mod bridge;
pub mod camera;
pub mod camping;
pub mod car_park;
pub mod cemetery;
pub mod clock;
pub mod company;
pub mod compat;
pub mod config;
pub mod countries;
pub mod daylight;
pub mod details;
pub mod devices;
pub mod drape;
pub mod environment;
pub mod facts;
pub mod folders;
pub mod ftp_test;
pub mod geometry;
pub mod gpu;
pub mod heritage;
pub mod home_shots;
pub mod hud;
pub mod hud_layout;
pub mod hud_road;
pub mod hud_sample;
pub mod i18n;
pub mod icon_menu;
pub mod inspect;
pub mod instance;
pub mod join;
pub mod lake;
pub mod lap_board;
pub mod latency;
pub mod lava;
pub mod life;
pub mod listenbourg;
pub mod logfile;
pub mod map;
pub mod menus;
pub mod meteors;
pub mod motion;
pub mod nav;
pub mod news;
pub mod night;
pub mod opacity;
pub mod overview;
pub mod painted;
pub mod passing;
pub mod photo;
pub mod picture;
pub mod pitch;
pub mod poi;
pub mod pool;
pub mod poster;
pub mod power;
pub mod prepare;
pub mod presence;
pub mod proven;
pub mod railway;
pub mod rainbow;
pub mod recorder;
#[cfg(windows)]
pub mod registry;
pub mod reports;
pub mod ride;
pub mod rider;
pub mod riders;
pub mod roundabout;
pub mod route;
pub mod screenshot;
pub mod season;
pub mod secrets;
pub mod session;
pub mod session_road;
pub mod shared_routes;
pub mod smoke;
pub mod solids;
pub mod sound;
pub mod souvenirs;
pub mod steeple;
pub mod tally;
pub mod telemetry;
pub mod tower;
pub mod traffic;
pub mod trainer;
pub mod tray;
pub mod trust;
pub mod tunnel;
pub mod turbines;
pub mod undergrowth;
pub mod update;
pub mod vault;
pub mod vehicles;
pub mod velodrome;
pub mod vines;
pub mod wall;
pub mod warm_up;
pub mod waterworks;
pub mod weather;
pub mod window;
pub mod workouts;
pub mod zones;

/// The game is played by touch (Android's tablets): no window of its own,
/// no folder of its own to open, and its texts name no key, but where a
/// keyboard is what they speak of.
pub const TOUCH: bool = cfg!(target_os = "android");
