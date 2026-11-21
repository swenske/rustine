//! What the Rustine game is made of, whatever engine draws it: the world a
//! route or the velodrome is built into, what lives in it, the ride, and
//! the game's services (its server, its updates, its rides kept). No engine
//! here: the game shell (`crates/godot`, in Godot) turns its meshes into
//! the engine's and its state into a picture.

pub mod api;
pub mod args;
pub mod bridge;
pub mod cemetery;
pub mod clock;
pub mod config;
pub mod countries;
pub mod daylight;
pub mod devices;
pub mod drape;
pub mod environment;
pub mod geometry;
pub mod gpu;
pub mod heritage;
pub mod hud;
pub mod i18n;
pub mod inspect;
pub mod lake;
pub mod lap_board;
pub mod life;
pub mod logfile;
pub mod map;
pub mod menus;
pub mod meteors;
pub mod motion;
pub mod nav;
pub mod news;
pub mod night;
pub mod overview;
pub mod photo;
pub mod picture;
pub mod pitch;
pub mod poi;
pub mod pool;
pub mod prepare;
pub mod presence;
pub mod railway;
pub mod rainbow;
pub mod recorder;
pub mod reports;
pub mod ride;
pub mod rider;
pub mod roundabout;
pub mod route;
pub mod screenshot;
pub mod season;
pub mod shared_routes;
pub mod smoke;
pub mod telemetry;
pub mod traffic;
pub mod trainer;
pub mod undergrowth;
pub mod update;
pub mod vehicles;
pub mod velodrome;
pub mod vines;
pub mod wall;
pub mod warm_up;
pub mod weather;
pub mod window;
pub mod zones;
