//! `rustine-hub`: finds the controllers, trainers and sensors around the
//! bike and records what they say. First step towards the device layer of
//! Rustine.

mod annotate;
mod dump;
mod scan;

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use clap::{Parser, Subcommand};
use rustine_hub::ble;

#[derive(Parser)]
#[command(name = "rustine-hub", version, about)]
struct Cli {
    /// Bluetooth adapter to use, by index (0 = first one BlueZ reports).
    #[arg(long, global = true, default_value_t = 0)]
    adapter: usize,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List nearby Zwift controllers, trainers and sensors.
    Scan {
        /// How long to listen for advertisements, in seconds.
        #[arg(long, default_value_t = 10)]
        seconds: u64,
        /// Also list devices Rustine does not recognise.
        #[arg(long)]
        all: bool,
    },
    /// Connect to the devices found and record everything they send, as JSON
    /// lines, until Ctrl-C.
    Dump {
        /// How long to scan before connecting, in seconds.
        #[arg(long, default_value_t = 8)]
        scan_seconds: u64,
        /// Only devices whose name, address or kind contains this text
        /// (case-insensitive). Repeat to keep several.
        #[arg(long)]
        only: Vec<String>,
        /// Output file. Default: captures/dump-<unix time>.jsonl
        #[arg(long)]
        out: Option<PathBuf>,
        /// Do not write "RideOn" to Zwift controllers (they then stay
        /// silent, which is useful to see what they send unprompted).
        #[arg(long)]
        no_handshake: bool,
        /// Stop after this many seconds instead of waiting for Ctrl-C.
        #[arg(long)]
        seconds: Option<u64>,
        /// Also print the idle messages Zwift controllers send every second
        /// (they are always recorded in the file).
        #[arg(long, short)]
        verbose: bool,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let adapter = ble::adapter(cli.adapter).await?;
    match cli.command {
        Command::Scan { seconds, all } => {
            scan::run(&adapter, Duration::from_secs(seconds), all).await
        }
        Command::Dump {
            scan_seconds,
            only,
            out,
            no_handshake,
            seconds,
            verbose,
        } => {
            let options = dump::Options {
                scan: Duration::from_secs(scan_seconds),
                only,
                out,
                handshake: !no_handshake,
                stop_after: seconds.map(Duration::from_secs),
                verbose,
            };
            dump::run(&adapter, options).await
        }
    }
}
