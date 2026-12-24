//! Messages exchanged between Rustine clients and servers, so both sides
//! share one definition. No I/O.

pub mod achievements;
pub mod activity;
pub mod api;
pub mod appearance;
pub mod connections;
pub mod countries;
pub mod directory;
pub mod feedback;
pub mod fitness;
pub mod home;
pub mod identity;
pub mod keys;
pub mod meetups;
pub mod mfa;
pub mod proof;
pub mod push;
pub mod remote;
pub mod ride;
pub mod routes;
pub mod rules;
pub mod security;
pub mod social;
pub mod telemetry;
pub mod training;
pub mod vault;
pub mod version;

/// Port a Rustine server listens on unless told otherwise.
pub const DEFAULT_PORT: u16 = 7425;
