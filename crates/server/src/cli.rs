//! Command line and environment.

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use rustine_net::api::Registration;
use rustine_net::mfa::Policy;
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
    /// Send a test mail to ADDRESS through the SMTP server and show its
    /// answer.
    MailTest { address: String },
    /// Print a link that lets USER choose a new password, valid for an
    /// hour: for an account whose mail does not arrive. Its owner is told
    /// by mail, and its journal keeps it.
    ResetLink { username: String },
    /// Take USER's second factors away in three days, for someone who lost
    /// them and their recovery codes: they are told by mail at once, and
    /// can keep them until then. Needs an SMTP server.
    MfaReset { username: String },
    /// This server's identity: its key, and what a directory is given to
    /// list it with that key (needs --public-url and --handle).
    Identity {
        #[command(subcommand)]
        action: Option<IdentityAction>,
    },
    /// Make the key a directory signs its list with, at FILE (kept there,
    /// out of the database), or read it, and print its public key: the
    /// one games are built with (RUSTINE_DIRECTORY_KEYS).
    DirectoryKey { file: PathBuf },
}

#[derive(Subcommand)]
pub enum IdentityAction {
    /// Print the key and the listing (what `identity` alone does).
    Show,
    /// Replace the key with a new one, which the old one signs: games that
    /// met the server follow; a directory has to be given the new
    /// listing. The server must not be running.
    Rotate,
}

/// What is asked of the accounts without a second factor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum MfaArg {
    /// Offered; never asked for.
    Optional,
    /// Asked for at sign-in; it can be put off a month.
    Recommended,
    /// Asked for until --mfa-deadline; after it, an account without one
    /// can only add one.
    Required,
}

impl From<MfaArg> for Policy {
    fn from(arg: MfaArg) -> Self {
        match arg {
            MfaArg::Optional => Self::Optional,
            MfaArg::Recommended => Self::Recommended,
            MfaArg::Required => Self::Required,
        }
    }
}

/// Whether accounts can be asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RegistrationArg {
    /// No: accounts exist, none can be asked for.
    Closed,
    /// Yes: an e-mail address to verify, then an administrator's approval.
    Approval,
}

impl From<RegistrationArg> for Registration {
    fn from(arg: RegistrationArg) -> Self {
        match arg {
            RegistrationArg::Closed => Self::Closed,
            RegistrationArg::Approval => Self::Approval,
        }
    }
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
    /// Where players reach this server, e.g. https://rustine.example.org:
    /// the start of every link sent by mail. Needed to take new accounts.
    #[arg(long, env = "RUSTINE_PUBLIC_URL", global = true)]
    pub public_url: Option<String>,
    /// The SMTP server mails go through: smtp://host:25,
    /// smtp://user:password@host:587?tls=required or smtps://host. Without
    /// it, mails are written to the log.
    #[arg(long, env = "RUSTINE_SMTP_URL", global = true)]
    pub smtp_url: Option<String>,
    /// Who the mails come from, e.g. "Rustine <rustine@example.org>".
    #[arg(long, env = "RUSTINE_MAIL_FROM", global = true)]
    pub mail_from: Option<String>,
    /// Whether accounts can be asked for.
    #[arg(
        long,
        env = "RUSTINE_REGISTRATION",
        value_enum,
        default_value = "closed",
        global = true
    )]
    pub registration: RegistrationArg,
    /// What is asked of the accounts without a second factor (two-step
    /// verification).
    #[arg(
        long,
        env = "RUSTINE_MFA",
        value_enum,
        default_value = "recommended",
        global = true
    )]
    pub mfa: MfaArg,
    /// With --mfa required: the day (YYYY-MM-DD, UTC) from which an account
    /// needs a second factor. Until then it is asked for at each sign-in.
    #[arg(long, env = "RUSTINE_MFA_DEADLINE", global = true)]
    pub mfa_deadline: Option<String>,
    /// With --directory: the file of the key its list is signed with (see
    /// `rustine-server directory-key`). Without it, the list is not
    /// signed.
    #[arg(long, env = "RUSTINE_DIRECTORY_KEY", global = true)]
    pub directory_key: Option<PathBuf>,
    /// The short name of this instance, as in lea@rustine: lowercase
    /// letters, digits, ".", "_" and "-".
    #[arg(long, env = "RUSTINE_HANDLE", global = true)]
    pub handle: Option<String>,
    /// Keep a directory of instances: this one, and those its
    /// administrators accept. Needs --handle and --public-url.
    #[arg(long, env = "RUSTINE_DIRECTORY", global = true)]
    pub directory: bool,
    /// The identifier of this server's own application at Strava
    /// (strava.com/settings/api): with its secret, players can link their
    /// Strava account and have their rides sent there. Needs
    /// --public-url, whose host is the application's "authorization
    /// callback domain". See docs/strava.md.
    #[arg(long, env = "RUSTINE_STRAVA_CLIENT_ID", global = true)]
    pub strava_client_id: Option<String>,
    /// The secret of that application: from the environment rather than
    /// the command line, which others on the machine can read.
    #[arg(
        long,
        env = "RUSTINE_STRAVA_CLIENT_SECRET",
        hide_env_values = true,
        global = true
    )]
    pub strava_client_secret: Option<String>,
    /// How many athletes the application at Strava takes (its "athlete
    /// capacity" on strava.com/settings/api: one for a new application,
    /// more once Strava raised it): once that many accounts are linked, a
    /// link is refused here, before the player goes to Strava for
    /// nothing. Not said: no limit counted here.
    #[arg(long, env = "RUSTINE_STRAVA_ATHLETES", global = true)]
    pub strava_athletes: Option<u32>,
    /// Where Strava is: only ever something else in tests.
    #[arg(
        long,
        env = "RUSTINE_STRAVA_URL",
        default_value = crate::strava::SITE,
        hide = true,
        global = true
    )]
    pub strava_url: String,
    /// Where notifications go instead of the phones' push services: only
    /// ever something in tests.
    #[arg(long, env = "RUSTINE_PUSH_URL", hide = true, global = true)]
    pub push_url: Option<String>,
}

impl Options {
    pub fn database(&self) -> PathBuf {
        self.data.join("rustine.db")
    }

    pub fn backups(&self) -> PathBuf {
        self.data.join("backups")
    }

    /// The public URL without a trailing slash, checked.
    pub fn site(&self) -> anyhow::Result<Option<String>> {
        let Some(url) = self.public_url.as_deref().map(str::trim) else {
            return Ok(None);
        };
        let url = url.trim_end_matches('/');
        let host = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
            .unwrap_or_default();
        if host.is_empty() || host.contains('/') {
            anyhow::bail!("the public URL must look like https://rustine.example.org, not {url}");
        }
        Ok(Some(url.to_string()))
    }

    /// What is asked of the accounts without a second factor.
    pub fn mfa_settings(&self) -> anyhow::Result<crate::mfa::Settings> {
        let policy = Policy::from(self.mfa);
        let deadline = match self.mfa_deadline.as_deref().map(str::trim) {
            Some(day) => Some(midnight_utc(day).ok_or_else(|| {
                anyhow::anyhow!("--mfa-deadline is a day such as 2027-01-31, not {day}")
            })?),
            None => None,
        };
        if policy == Policy::Required && deadline.is_none() {
            anyhow::bail!(
                "--mfa required needs --mfa-deadline: the day from which accounts need a \
                 second factor, so that nobody is locked out without warning"
            );
        }
        Ok(crate::mfa::Settings { policy, deadline })
    }

    /// This server's application at Strava, when both halves of it are
    /// given.
    pub fn strava(&self) -> anyhow::Result<Option<crate::strava::App>> {
        let given = |value: &Option<String>| {
            value
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_string)
        };
        match (
            given(&self.strava_client_id),
            given(&self.strava_client_secret),
        ) {
            (Some(client_id), Some(client_secret)) => Ok(Some(crate::strava::App {
                client_id,
                client_secret,
                site: self.strava_url.trim_end_matches('/').to_string(),
                athletes: self.strava_athletes.filter(|n| *n > 0),
            })),
            (None, None) => Ok(None),
            _ => anyhow::bail!(
                "an application at Strava is an identifier and a secret: \
                 --strava-client-id and --strava-client-secret"
            ),
        }
    }

    /// The name the server gives itself to the SMTP server: its public
    /// host.
    pub fn hello(&self) -> anyhow::Result<String> {
        let site = self.site()?.unwrap_or_default();
        let host = site.split("://").nth(1).unwrap_or("localhost");
        Ok(host.split(':').next().unwrap_or(host).to_string())
    }
}

/// The Unix time of 00:00 UTC on `day` (`YYYY-MM-DD`).
fn midnight_utc(day: &str) -> Option<i64> {
    let mut parts = day.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let date: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&date) {
        return None;
    }
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + date - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - 719_468) * 86_400)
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

    #[test]
    fn public_urls() {
        let with = |url: &str| Cli::parse_from(["rustine-server", "--public-url", url]).options;
        assert_eq!(
            with("https://rustine.example.org/")
                .site()
                .unwrap()
                .as_deref(),
            Some("https://rustine.example.org")
        );
        assert_eq!(
            with("https://rustine.example.org").hello().unwrap(),
            "rustine.example.org"
        );
        assert_eq!(
            with("http://box.example.net:7425").hello().unwrap(),
            "box.example.net"
        );
        assert!(with("rustine.example.org").site().is_err());
        assert!(with("https://rustine.example.org/play").site().is_err());
        let none = Cli::parse_from(["rustine-server"]).options;
        assert_eq!(none.site().unwrap(), None);
        assert_eq!(none.strava().unwrap(), None);
        assert_eq!(none.registration, RegistrationArg::Closed);
        let open = Cli::parse_from(["rustine-server", "--registration", "approval"]).options;
        assert_eq!(
            Registration::from(open.registration),
            Registration::Approval
        );
    }

    #[test]
    fn an_application_at_strava_is_two_things() {
        let with = |args: &[&str]| {
            let mut all = vec!["rustine-server"];
            all.extend_from_slice(args);
            Cli::parse_from(all).options
        };
        let both = with(&[
            "--strava-client-id",
            "1234",
            "--strava-client-secret",
            " hush ",
        ]);
        let app = both.strava().unwrap().unwrap();
        assert_eq!(
            (app.client_id.as_str(), app.client_secret.as_str()),
            ("1234", "hush")
        );
        assert_eq!(app.site, "https://www.strava.com");
        assert_eq!(app.athletes, None);
        let ten = with(&[
            "--strava-client-id",
            "1234",
            "--strava-client-secret",
            "hush",
            "--strava-athletes",
            "10",
        ]);
        assert_eq!(ten.strava().unwrap().unwrap().athletes, Some(10));
        assert!(with(&["--strava-client-id", "1234"]).strava().is_err());
        assert!(with(&["--strava-client-secret", "hush"]).strava().is_err());
        // An empty variable, as a compose file leaves it, is no application.
        let empty = with(&["--strava-client-id", "", "--strava-client-secret", ""]);
        assert_eq!(empty.strava().unwrap(), None);
    }

    #[test]
    fn days_are_read_as_utc_midnights() {
        assert_eq!(midnight_utc("1970-01-01"), Some(0));
        assert_eq!(midnight_utc("2000-03-01"), Some(951_868_800));
        assert_eq!(midnight_utc("2027-01-31"), Some(1_801_353_600));
        for wrong in ["2027-13-01", "2027-01", "tomorrow", "2027-01-01-01"] {
            assert_eq!(midnight_utc(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn requiring_needs_a_deadline() {
        let cli =
            |args: &[&str]| Cli::parse_from(["rustine-server"].iter().chain(args).copied()).options;
        assert_eq!(
            cli(&[]).mfa_settings().unwrap(),
            crate::mfa::Settings {
                policy: Policy::Recommended,
                deadline: None
            }
        );
        assert!(cli(&["--mfa", "required"]).mfa_settings().is_err());
        let required = cli(&["--mfa", "required", "--mfa-deadline", "2027-01-31"])
            .mfa_settings()
            .unwrap();
        assert_eq!(required.deadline, Some(1_801_353_600));
    }
}
