//! Bluetooth LE side of Rustine: finds, connects and talks to controllers,
//! trainers and sensors. The `rustine-hub` command-line tool and the game
//! client are both built on it.

pub mod ble;
pub mod control;
pub mod erg;
pub mod feed;
