//! `rustine-hub`: finds the controllers, trainers and sensors around the
//! bike and records what they say; and drives the trainer by hand, to try
//! on the bike what the game does with it.

mod annotate;
mod dump;
mod scan;
mod trainer;

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use clap::{Parser, Subcommand};
use rustine_hub::ble;
use rustine_proto::zwift::trainer::FIRST_GEAR;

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
    /// Drive the trainer by hand, as the game does: its resistance follows
    /// the grade typed in, and on a trainer that speaks Zwift's protocol
    /// the Ride's shifters (or + and -) shift 24 virtual gears; or it holds
    /// a power typed in (ERG). Writes to the trainer; quitting hands it
    /// back. Records what is said, as JSON lines.
    Trainer {
        /// FTMS even where the trainer speaks Zwift's protocol.
        #[arg(long)]
        ftms: bool,
        /// Output file. Default: captures/trainer-<unix time>.jsonl
        #[arg(long)]
        out: Option<PathBuf>,
        /// Grade to start on, percent.
        #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
        grade: f32,
        /// Virtual gear to start in, 1 (easiest) to 24.
        #[arg(long, default_value_t = FIRST_GEAR)]
        gear: usize,
        /// The rider's weight, kg, for the trainer's physics.
        #[arg(long, default_value_t = 75.0)]
        rider_kg: f32,
        /// The bike's weight, kg.
        #[arg(long, default_value_t = 8.0)]
        bike_kg: f32,
        /// Hold this power from the start (ERG), watts, once the legs turn
        /// at 50 rpm: the trainer makes the pedals as hard as it takes at
        /// any cadence. `p 180` changes it, `g` or `f` goes back to a grade.
        #[arg(long)]
        power: Option<u16>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    // The trainer is driven through the feed, which finds its own adapter.
    if let Command::Trainer {
        ftms,
        out,
        grade,
        gear,
        rider_kg,
        bike_kg,
        power,
    } = cli.command
    {
        let options = trainer::Options {
            adapter: cli.adapter,
            ftms,
            out,
            grade_pct: grade,
            gear,
            rider_kg,
            bike_kg,
            power_w: power,
        };
        return trainer::run(options).await;
    }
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
        Command::Trainer { .. } => unreachable!("handled above"),
    }
}
