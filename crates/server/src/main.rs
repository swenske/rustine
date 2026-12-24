//! `rustine-server`: accounts, the website and downloads today; rides with
//! friends and federation later.

mod achievements;
mod api;
mod app;
mod auth;
mod cli;
mod db;
mod directory;
mod error;
mod extract;
mod home;
mod i18n;
mod keys;
mod mail;
mod maintenance;
mod mfa;
mod news;
mod notices;
mod passkeys;
mod picture;
mod presence;
mod push;
mod ratelimit;
mod remote;
mod security;
mod state;
mod strava;
#[cfg(test)]
mod testutil;
mod training;
#[cfg(test)]
mod vault_page;
mod virtual_riders;
mod web;

use std::io::{Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use clap::Parser;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use rustine_net::api::Registration;
use rustine_net::security::EventKind;

use crate::cli::{Cli, Command, Options};
use crate::mail::Mailer;
use crate::security::Happened;
use crate::state::{AppState, Settings};

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        None | Some(Command::Serve) => serve(cli.options),
        Some(Command::Healthcheck) => healthcheck(cli.options.listen),
        Some(Command::Backup { file }) => backup(&cli.options.database(), &file),
        Some(Command::MailTest { address }) => mail_test(&cli.options, &address),
        Some(Command::ResetLink { username }) => reset_link(&cli.options, &username),
        Some(Command::MfaReset { username }) => mfa_reset(&cli.options, &username),
        Some(Command::Identity { action }) => identity(&cli.options, action),
        Some(Command::DirectoryKey { file }) => directory_key(&file),
    }
}

/// The SMTP server and the sender, when mails are really sent.
fn smtp(options: &Options) -> Result<Option<(&str, &str)>> {
    match (options.smtp_url.as_deref(), options.mail_from.as_deref()) {
        (Some(url), Some(from)) => Ok(Some((url, from))),
        (Some(_), None) => bail!("an SMTP server needs a sender: --mail-from"),
        (None, _) => Ok(None),
    }
}

/// What a dependency may log at most, whatever `RUST_LOG` asks for: at
/// `trace` ureq dumps the bytes it exchanges with Strava, its tokens and
/// the application's secret among them (`docs/security.md`). The tests
/// look for every secret they meet in a log at `trace` (`testutil.rs`).
fn quiet() -> Targets {
    Targets::new()
        .with_default(LevelFilter::TRACE)
        .with_target("ureq_proto", LevelFilter::DEBUG)
}

#[tokio::main]
async fn serve(options: Options) -> Result<()> {
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with(quiet())
        .with(
            tracing_subscriber::fmt::layer()
                .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stdout())),
        )
        .init();

    std::fs::create_dir_all(&options.data)
        .with_context(|| format!("cannot create {}", options.data.display()))?;
    let backups = options.backups();
    let conn = db::open(&options.database(), &backups)?;
    let setup = if db::has_admin(&conn)? {
        None
    } else {
        let code = auth::SetupCode::generate()?;
        announce(&code);
        Some(code)
    };

    let site = options.site()?;
    let registration = Registration::from(options.registration);
    if registration == Registration::Approval && site.is_none() {
        bail!("taking new accounts needs --public-url: the mails link to it");
    }
    let mailer = match smtp(&options)? {
        Some((url, from)) => {
            if site.is_none() {
                bail!("sending mail needs --public-url: the mails link to it");
            }
            Mailer::smtp(url, from, &options.hello()?)?
        }
        None => {
            if registration == Registration::Approval {
                tracing::warn!("no SMTP server (--smtp-url): mails are written to this log");
            }
            Mailer::log()
        }
    };

    let handle = match options.handle.as_deref().map(str::trim) {
        Some(handle) => {
            if rustine_net::rules::validate_username(handle).is_err() {
                bail!(
                    "the handle takes lowercase letters, digits, '.', '_' and '-', 3 to 32 of them"
                );
            }
            Some(handle.to_string())
        }
        None => None,
    };
    let mut keys = keys::Keys::load(&options.data, db::has_sealed_secrets(&conn)?)?;
    tracing::info!(key = %keys.instance().key(), "this server's identity");
    // Strava's tokens kept before they were sealed are, from now on.
    let sealed = db::seal_strava_tokens(&conn, &keys.strava())?;
    if sealed > 0 {
        tracing::info!(sealed, "Strava's tokens sealed with the server's key");
    }
    if options.directory {
        // A directory lists at least the server that keeps it.
        let (Some(handle), Some(site)) = (&handle, &site) else {
            bail!("a directory needs --handle and --public-url: it lists this server first");
        };
        let own = rustine_net::directory::Instance {
            handle: handle.clone(),
            name: options.name.clone(),
            url: site.to_ascii_lowercase(),
            key: Some(keys.instance().key()),
            ..Default::default()
        };
        db::list_own_instance(&conn, &own)?;
        tracing::info!(%handle, "directory of instances kept here");
        match &options.directory_key {
            Some(path) => {
                keys = keys.with_directory(path)?;
                let key = keys.directory().map(|k| k.key()).unwrap_or_default();
                tracing::info!(%key, "the directory's list is signed");
            }
            None => tracing::warn!(
                "no --directory-key: the directory's list is not signed, and games built with \
                 RUSTINE_DIRECTORY_KEYS will not take it"
            ),
        }
    }

    let mfa = options.mfa_settings()?;
    if let Some(deadline) = mfa
        .deadline
        .filter(|_| mfa.policy == rustine_net::mfa::Policy::Required)
    {
        tracing::info!(
            deadline,
            "two-step verification required of every account from the deadline"
        );
    }

    let strava = options.strava()?;
    if strava.is_some() && site.is_none() {
        bail!("an application at Strava needs --public-url: Strava sends players back to it");
    }
    if strava.is_some() {
        tracing::info!("players can link their Strava account");
    }

    // Who answers for the notifications pushed to the riders' phones: the
    // sender of the mails, else the website where it is encrypted.
    let push_contact = push::contact(options.mail_from.as_deref(), site.as_deref());
    match &push_contact {
        Some(_) => tracing::info!("notifications are pushed to the riders' phones"),
        None => tracing::info!(
            "no notification is pushed to phones: it takes --mail-from, or --public-url in https"
        ),
    }

    let settings = Settings {
        name: options.name,
        trusted_proxies: options.trusted_proxies,
        web_dir: options.web_dir,
        download_dir: options.download_dir,
        min_client: options.min_client,
        failure_delay: Duration::from_millis(500),
        public_url: site,
        registration,
        handle,
        directory: options.directory,
        strava,
        routes_dir: Some(options.data.join("routes")),
        home_dir: Some(options.data.join("home")),
        mfa,
        push_contact,
        push_via: options.push_url,
    };
    let state = AppState::new(conn, setup, settings, mailer, keys)?;
    // What this version brought, for the next Monday's mail.
    news::keep_this_release(&state, db::now())?;
    maintenance::spawn(state.clone(), backups);
    notices::spawn(state.clone());
    presence::spawn(state.clone());
    push::spawn(state.clone());
    strava::spawn(state.clone());
    training::spawn(state.clone());

    let listener = tokio::net::TcpListener::bind(options.listen)
        .await
        .with_context(|| format!("cannot listen on {}", options.listen))?;
    tracing::info!(listen = %options.listen, version = env!("CARGO_PKG_VERSION"), "rustine-server ready");
    let service = app::app(state.clone()).into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, service)
        .with_graceful_shutdown(async move {
            shutdown().await;
            // Riders' connections would otherwise keep the server up.
            state.room().close();
        })
        .await?;
    tracing::info!("stopped");
    Ok(())
}

fn announce(code: &auth::SetupCode) {
    let rule = "=".repeat(64);
    tracing::warn!("{rule}");
    tracing::warn!("No administrator yet. Setup code: {}", code.display());
    tracing::warn!("Enter it in the Rustine app to create the administrator account.");
    tracing::warn!("A new code is generated at each start until then.");
    tracing::warn!("{rule}");
}

async fn shutdown() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}

/// Asks the server listening on `listen`, on this machine, whether it can
/// serve.
fn healthcheck(listen: SocketAddr) -> Result<()> {
    let mut target = listen;
    if target.ip().is_unspecified() {
        target.set_ip(match target {
            SocketAddr::V4(_) => Ipv4Addr::LOCALHOST.into(),
            SocketAddr::V6(_) => Ipv6Addr::LOCALHOST.into(),
        });
    }
    let timeout = Duration::from_secs(3);
    let mut stream = TcpStream::connect_timeout(&target, timeout)
        .with_context(|| format!("no server on {target}"))?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    // In one write: one packet, and a server that answers and closes after
    // its first read does not reset the connection.
    let request = format!(
        "GET {} HTTP/1.0\r\nHost: localhost\r\n\r\n",
        app::HEALTH_PATH
    );
    stream.write_all(request.as_bytes())?;
    let mut answer = String::new();
    stream
        .take(256)
        .read_to_string(&mut answer)
        .context("no answer")?;
    let status_line = answer.lines().next().unwrap_or_default();
    if status_line.split(' ').nth(1) != Some("200") {
        bail!("unhealthy: {status_line}");
    }
    Ok(())
}

#[tokio::main]
async fn mail_test(options: &Options, address: &str) -> Result<()> {
    let Some((url, from)) = smtp(options)? else {
        bail!("no SMTP server: --smtp-url and --mail-from");
    };
    let site = options.site()?.unwrap_or_default();
    let texts = mail::Texts {
        instance: &options.name,
        site: &site,
        lang: i18n::fallback(),
    };
    let answer = mail::send_now(url, from, &options.hello()?, &texts.test(address)).await?;
    println!("accepted by the SMTP server: {answer}");
    Ok(())
}

/// A reset link for an account whose mail does not arrive. Never in
/// silence: the account's journal keeps it, and its owner is told by mail
/// when one can be sent.
#[tokio::main]
async fn reset_link(options: &Options, username: &str) -> Result<()> {
    let Some(site) = options.site()? else {
        bail!("the link starts with the public URL: --public-url");
    };
    let conn = db::open_existing(&options.database())?;
    let Some((user, _)) = db::find_user(&conn, username)? else {
        bail!("no account named {username}");
    };
    let texts = mail::Texts {
        instance: &options.name,
        site: &site,
        lang: i18n::fallback(),
    };
    let happened = Happened::by_operator(EventKind::ResetLinkMade);
    let mail = security::write(&conn, texts, &user, happened, db::now())
        .context("cannot note the link in the account's journal (has the server started once since its update?)")?;
    let token = auth::new_token()?;
    db::put_token(
        &conn,
        &auth::token_hash(&token),
        user.id,
        db::Purpose::Reset,
        user.email.as_deref().unwrap_or_default(),
        3600,
    )?;
    println!("{site}/reset#token={token}");
    println!("valid for an hour, once; give it to {} only", user.username);
    match (mail, smtp(options)?) {
        (Some(mail), Some((url, from))) => {
            match mail::send_now(url, from, &options.hello()?, &mail).await {
                Ok(_) => println!("{} is told by mail that this link was made", user.username),
                Err(e) => println!("{} could not be told by mail: {e:#}", user.username),
            }
        }
        (Some(_), None) => println!("no SMTP server: {} is not told by mail", user.username),
        (None, _) => println!("{} has no address: not told by mail", user.username),
    }
    Ok(())
}

/// Asks for USER's second factors to go in a few days, for someone who
/// lost them with their recovery codes. Never in silence: they are told by
/// mail first (no mail, nothing is asked), can keep them until then, and
/// their journal keeps it.
#[tokio::main]
async fn mfa_reset(options: &Options, username: &str) -> Result<()> {
    let Some(site) = options.site()? else {
        bail!("the mail links to the website: --public-url");
    };
    let Some((url, from)) = smtp(options)? else {
        bail!(
            "the account's owner is told by mail first, which needs an SMTP server: \
             --smtp-url and --mail-from"
        );
    };
    let conn = db::open_existing(&options.database())?;
    let Some((user, _)) = db::find_user(&conn, username)? else {
        bail!("no account named {username}");
    };
    if !db::has_second_factor(&conn, user.id)? {
        bail!("{username} has no second factor");
    }
    let Some(to) = user.email.clone() else {
        bail!("{username} has no address to be told at");
    };
    let now = db::now();
    let token = auth::new_token()?;
    let texts = mail::Texts {
        instance: &options.name,
        site: &site,
        lang: i18n::fallback(),
    };
    let told = texts
        .speaking(user.lang)
        .mfa_reset_asked(&to, &user.display_name, &token);
    mail::send_now(url, from, &options.hello()?, &told)
        .await
        .context("the mail to the account's owner was not sent: nothing was asked")?;
    db::ask_mfa_reset(
        &conn,
        user.id,
        now + mfa::RESET_DELAY_S,
        &auth::token_hash(&token),
    )?;
    let happened = Happened::by_operator(EventKind::MfaResetAsked);
    security::write(&conn, texts, &user, happened, now)?;
    println!(
        "{username}'s second factors go in {} days, unless they keep them; they were told by mail",
        mfa::RESET_DELAY_S / 86_400
    );
    Ok(())
}

/// This server's identity: its key, and what a directory is given to list
/// it with that key; or a new key, which the old one signs.
fn identity(options: &Options, action: Option<cli::IdentityAction>) -> Result<()> {
    let path = keys::Keys::instance_path(&options.data);
    match action.unwrap_or(cli::IdentityAction::Show) {
        cli::IdentityAction::Show => {
            let signer = keys::seed_of(&path, false)
                .context("no identity yet: the server makes it at its first start")?;
            println!("key: {}", signer.key());
            match (options.site()?, options.handle.as_deref()) {
                (Some(site), Some(handle)) => {
                    let listing = signer.listing(&site.to_ascii_lowercase(), handle, db::now());
                    println!("listing: {}", serde_json::to_string(&listing)?);
                    println!("(what a directory's form takes to list this server with its key)");
                }
                _ => println!(
                    "no listing: --public-url and --handle say where and who this server is"
                ),
            }
        }
        cli::IdentityAction::Rotate => {
            let conn = db::open_existing(&options.database())?;
            let rotation = keys::rotate_instance(&options.data, db::now(), |rotation| {
                db::add_rotation(&conn, rotation)
            })?;
            println!("new key: {}", rotation.to);
            println!("the old one signed it: games that met this server follow");
            println!("a directory listing it needs the new listing: rustine-server identity");
        }
    }
    Ok(())
}

/// The key a directory signs its list with, made at `file` if missing:
/// its public key is what games are built with.
fn directory_key(file: &Path) -> Result<()> {
    let signer = keys::seed_of(file, true)?;
    println!("{}", signer.key());
    Ok(())
}

fn backup(database: &Path, file: &Path) -> Result<()> {
    if file.exists() {
        bail!("{} already exists", file.display());
    }
    let conn = db::open_existing(database)?;
    db::backup_to(&conn, file)?;
    println!("{} written", file.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;
    use crate::testutil::temp_dir;

    /// A one-request HTTP server answering with `status_line`.
    fn answer_once(status_line: &'static str) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut byte = [0u8; 1];
            while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                request.push(byte[0]);
            }
            assert!(request.starts_with(b"GET /healthz HTTP/1.0\r\n"));
            let answer = format!("{status_line}\r\ncontent-length: 3\r\n\r\nok\n");
            let _ = stream.write_all(answer.as_bytes());
        });
        addr
    }

    #[test]
    fn healthcheck_follows_the_status() {
        assert!(healthcheck(answer_once("HTTP/1.0 200 OK")).is_ok());
        assert!(healthcheck(answer_once("HTTP/1.1 200 OK")).is_ok());
        assert!(healthcheck(answer_once("HTTP/1.1 503 Service Unavailable")).is_err());
        // Nothing listens there any more.
        let gone = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        assert!(healthcheck(gone).is_err());
    }

    #[test]
    fn a_reset_link_is_never_made_in_silence() {
        let dir = temp_dir("cli-reset-link");
        let database = dir.join("rustine.db");
        let conn = db::open(&database, &dir.join("backups")).unwrap();
        let lea = db::create_user(
            &conn,
            &db::NewUser {
                username: "lea",
                display_name: "Léa",
                password_hash: "",
                is_admin: false,
                email: Some("lea@example.org"),
                state: rustine_net::api::AccountState::Active,
                message: None,
                lang: None,
            },
        )
        .unwrap();
        drop(conn);
        let data = dir.to_str().unwrap();
        let cli = Cli::parse_from([
            "rustine-server",
            "--data",
            data,
            "--public-url",
            "https://rustine.example.org",
        ]);
        reset_link(&cli.options, "lea").unwrap();
        assert!(reset_link(&cli.options, "nobody").is_err());
        let conn = db::open_existing(&database).unwrap();
        let events = db::security_events(&conn, lea.id).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(
            (events[0].kind, events[0].by),
            (
                EventKind::ResetLinkMade,
                rustine_net::security::Actor::Operator
            )
        );
        drop(conn);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn backup_copies_an_existing_database_once() {
        let dir = temp_dir("cli-backup");
        let database = dir.join("rustine.db");
        let copy = dir.join("copy.db");
        // No database: nothing is created, nothing is copied.
        assert!(backup(&database, &copy).is_err());
        assert!(!database.exists() && !copy.exists());

        drop(db::open(&database, &dir.join("backups")).unwrap());
        backup(&database, &copy).unwrap();
        assert!(!db::has_admin(&db::open_existing(&copy).unwrap()).unwrap());
        assert!(backup(&database, &copy).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
