//! Command line and environment.

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};
use rustine_net::version::Version;

#[derive(Parser)]
#[command(name = "rustine-server", version, about)]
pub struct Cli {
    #[command(flatten)]
    pub options: Options,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
    /// Run the server (what happens without a command).
    Serve,
    /// Succeed if the server on this machine answers; for a container
    /// health check.
    Healthcheck,
    /// Write a consistent copy of the database to FILE. The server may be
    /// running.
    Backup {
        /// Where to write the copy; the file must not exist yet.
        file: PathBuf,
    },
}

#[derive(Args)]
pub struct Options {
    /// Address and port to listen on.
    #[arg(
        long,
        env = "RUSTINE_LISTEN",
        default_value = "0.0.0.0:7425",
        global = true
    )]
    pub listen: SocketAddr,
    /// Directory holding the database and its copies.
    #[arg(long, env = "RUSTINE_DATA", default_value = "data", global = true)]
    pub data: PathBuf,
    /// Name shown to players when they connect.
    #[arg(long, env = "RUSTINE_NAME", default_value = "Rustine", global = true)]
    pub name: String,
    /// Reverse proxies in front of this server, as comma-separated
    /// addresses: only their `X-Forwarded-For` is believed.
    #[arg(
        long,
        env = "RUSTINE_TRUSTED_PROXIES",
        value_delimiter = ',',
        global = true
    )]
    pub trusted_proxies: Vec<IpAddr>,
    /// Directory whose files replace or add to the built-in website, e.g.
    /// the legal notice of this instance.
    #[arg(long, env = "RUSTINE_WEB_DIR", global = true)]
    pub web_dir: Option<PathBuf>,
    /// Directory served under `/download/`: installers and the update
    /// manifest.
    #[arg(long, env = "RUSTINE_DOWNLOAD_DIR", global = true)]
    pub download_dir: Option<PathBuf>,
    /// Oldest game version this server accepts, e.g. 0.3.0.
    #[arg(long, env = "RUSTINE_MIN_CLIENT", global = true)]
    pub min_client: Option<Version>,
}

impl Options {
    pub fn database(&self) -> PathBuf {
        self.data.join("rustine.db")
    }

    pub fn backups(&self) -> PathBuf {
        self.data.join("backups")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_port_is_the_shared_one() {
        let cli = Cli::parse_from(["rustine-server"]);
        assert_eq!(cli.options.listen.port(), rustine_net::DEFAULT_PORT);
        assert!(cli.command.is_none());
        assert!(cli.options.trusted_proxies.is_empty());
    }

    #[test]
    fn options_and_commands() {
        let cli = Cli::parse_from([
            "rustine-server",
            "--trusted-proxies",
            "192.0.2.1,2001:db8::2",
            "--min-client",
            "0.3.0",
            "--data",
            "/var/lib/rustine",
        ]);
        assert_eq!(cli.options.trusted_proxies.len(), 2);
        assert_eq!(cli.options.min_client, Some(Version::new(0, 3, 0)));
        assert_eq!(
            cli.options.database(),
            PathBuf::from("/var/lib/rustine/rustine.db")
        );

        let cli = Cli::parse_from(["rustine-server", "backup", "copy.db", "--data", "d"]);
        assert!(matches!(cli.command, Some(Command::Backup { .. })));
        assert_eq!(cli.options.backups(), PathBuf::from("d/backups"));
        assert!(Cli::try_parse_from(["rustine-server", "--min-client", "new"]).is_err());
    }
}
