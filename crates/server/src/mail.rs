//! The mails the server sends: an address to verify, an account approved,
//! a password to reset, what a rider was told of. In the language of
//! whoever reads them (`locales/`, the `mail` texts), as plain text and,
//! beside it, as the website looks, its logo at the top and its message
//! on paper between the website's hills (`html_of`); each with its own
//! `Message-ID`, which a mail without is marked down for.
//!
//! Mails go through a queue and are sent in the background, a few tries
//! each. Without an SMTP server (development), they are written to the log
//! instead, links included.

use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};
#[cfg(test)]
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::extension::ClientId;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use tokio::sync::mpsc;

use crate::i18n::{self, Lang};
use rustine_i18n::Value;
use rustine_net::feedback::ReportStatus;
use rustine_net::security::EventKind;

/// Mails waiting to be sent; more are dropped.
const QUEUE: usize = 200;
/// Mails sent per hour at most, all recipients together: whatever happens,
/// the server does not become a way to flood mailboxes.
const HOURLY_BUDGET: u32 = 120;
/// Of which what riders are told of what others did (a follow, a bravo;
/// several in one mail), at most, all together and to one of them: those
/// never take the place of the mails an account needs.
const NOTICES_BUDGET: u32 = 40;
const NOTICES_EACH: u32 = 6;
const TRIES: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mail {
    pub to: String,
    pub subject: String,
    /// As plain text.
    pub body: String,
    /// The same in HTML, in the website's colours, its logo the inline
    /// image `cid:logo`, the sky and the first hills above it `cid:sky`,
    /// the other hills under it `cid:hills`.
    pub html: String,
    /// Pictures of its own its HTML shows (`cid:<name>`): JPEGs, the
    /// posters of the routes the mail that tells what is new names.
    pub pictures: Vec<(String, Vec<u8>)>,
}

/// A route new to the members, as the mail that tells what is new says
/// it ([`Texts::news`]).
#[derive(Debug, Clone, PartialEq)]
pub struct RouteNews<'a> {
    pub name: &'a str,
    pub length_m: f64,
    pub climb_m: f64,
    /// Whose track it was: a community route.
    pub author: Option<&'a str>,
    /// Its poster, small (a JPEG), in the reader's language where it has
    /// one.
    pub poster: Option<Vec<u8>>,
}

/// The logo at the top of a mail; above its message the website's sky and
/// its first hills, under it the others (`scripts/make-icons.sh`).
const LOGO: &[u8] = include_bytes!("../assets/mail-logo.png");
const SKY_PICTURE: &[u8] = include_bytes!("../assets/mail-sky.png");
const HILLS: &[u8] = include_bytes!("../assets/mail-hills.png");

/// The website's colours (`web/theme.css`).
const SKY: &str = "#f2dcb3";
const PAPER: &str = "#fbf5ea";
const INK: &str = "#2b2d42";
const ACCENT: &str = "#e76f51";
const MUTED: &str = "#8d867a";
/// The hills' last band, on which the mail ends (`web/hero.svg`).
const NIGHT: &str = "#264653";
const FONT: &str = "Ubuntu,'Segoe UI',Helvetica,Arial,sans-serif";

enum Sink {
    Queue(mpsc::Sender<Mail>),
    Log,
    #[cfg(test)]
    Capture(Arc<Mutex<Vec<Mail>>>),
}

pub struct Mailer {
    sink: Sink,
    /// The hour (Unix time / 3600) the count below is for.
    hour: AtomicI64,
    sent_this_hour: AtomicU32,
    /// The notices sent: the hour they are counted for, and how many to
    /// each address.
    notices: std::sync::Mutex<(i64, std::collections::HashMap<String, u32>)>,
}

impl Mailer {
    fn with(sink: Sink) -> Self {
        Self {
            sink,
            hour: AtomicI64::new(0),
            sent_this_hour: AtomicU32::new(0),
            notices: std::sync::Mutex::new((0, std::collections::HashMap::new())),
        }
    }

    /// Mails are written to the log.
    pub fn log() -> Self {
        Self::with(Sink::Log)
    }

    /// Mails are kept, for tests to read.
    #[cfg(test)]
    pub fn capture() -> (Self, Arc<Mutex<Vec<Mail>>>) {
        let mails = Arc::new(Mutex::new(Vec::new()));
        (Self::with(Sink::Capture(mails.clone())), mails)
    }

    /// Mails are sent through the SMTP server of `url`
    /// (`smtp://host:25`, `smtp://user:password@host:587?tls=required`,
    /// `smtps://…`), from `from`, announcing itself as `hello`. Needs a
    /// Tokio runtime: the queue is emptied by a task.
    pub fn smtp(url: &str, from: &str, hello: &str) -> Result<Self> {
        let from: Mailbox = from
            .parse()
            .with_context(|| format!("bad sender address: {from}"))?;
        let transport = transport(url, hello)?;
        let (tx, mut rx) = mpsc::channel::<Mail>(QUEUE);
        tokio::spawn(async move {
            while let Some(mail) = rx.recv().await {
                deliver(&transport, &from, &mail).await;
            }
        });
        Ok(Self::with(Sink::Queue(tx)))
    }

    /// Queues a mail. Never fails: a mail that cannot be sent is a line in
    /// the log, and whoever waits for it can ask again.
    pub fn send(&self, mail: Mail, now: i64) {
        if !self.within_budget(now) {
            tracing::error!(to = %mail.to, "mail not sent: hourly budget reached");
            return;
        }
        match &self.sink {
            Sink::Queue(tx) => {
                if let Err(e) = tx.try_send(mail) {
                    tracing::error!("mail not sent: {e}");
                }
            }
            Sink::Log => {
                tracing::info!(to = %mail.to, subject = %mail.subject, "mail (no SMTP server: not sent)\n{}", mail.body);
            }
            #[cfg(test)]
            Sink::Capture(mails) => mails.lock().unwrap().push(mail),
        }
    }

    /// Queues a mail that tells a rider of what another did: within the
    /// notices' own budget, and a few an hour to one address at most.
    /// Whether it went.
    pub fn notify(&self, mail: Mail, now: i64) -> bool {
        let allowed = {
            let mut notices = self.notices.lock().unwrap_or_else(|e| e.into_inner());
            let (hour, sent) = &mut *notices;
            if *hour != now / 3600 {
                *hour = now / 3600;
                sent.clear();
            }
            let all: u32 = sent.values().sum();
            let to = sent.entry(mail.to.to_lowercase()).or_default();
            let allowed = all < NOTICES_BUDGET && *to < NOTICES_EACH;
            if allowed {
                *to += 1;
            }
            allowed
        };
        if allowed {
            self.send(mail, now);
        } else {
            tracing::warn!(to = %mail.to, subject = %mail.subject, "notice not mailed: enough this hour");
        }
        allowed
    }

    fn within_budget(&self, now: i64) -> bool {
        let hour = now / 3600;
        if self.hour.swap(hour, Ordering::Relaxed) != hour {
            self.sent_this_hour.store(0, Ordering::Relaxed);
        }
        self.sent_this_hour.fetch_add(1, Ordering::Relaxed) < HOURLY_BUDGET
    }
}

fn transport(url: &str, hello: &str) -> Result<AsyncSmtpTransport<Tokio1Executor>> {
    Ok(AsyncSmtpTransport::<Tokio1Executor>::from_url(url)
        .context("bad SMTP URL")?
        .hello_name(ClientId::Domain(hello.to_string()))
        .timeout(Some(Duration::from_secs(30)))
        .build())
}

fn message(from: &Mailbox, mail: &Mail) -> Result<Message> {
    let to: Mailbox = mail.to.parse().context("bad recipient")?;
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|e| anyhow::anyhow!("no randomness: {e}"))?;
    let id: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let png: ContentType = "image/png".parse().context("PNG type")?;
    let jpeg: ContentType = "image/jpeg".parse().context("JPEG type")?;
    let logo = Attachment::new_inline("logo".to_string()).body(LOGO.to_vec(), png.clone());
    let sky = Attachment::new_inline("sky".to_string()).body(SKY_PICTURE.to_vec(), png.clone());
    let hills = Attachment::new_inline("hills".to_string()).body(HILLS.to_vec(), png);
    let mut related = MultiPart::related()
        .singlepart(SinglePart::html(mail.html.clone()))
        .singlepart(logo)
        .singlepart(sky)
        .singlepart(hills);
    for (name, picture) in &mail.pictures {
        related = related
            .singlepart(Attachment::new_inline(name.clone()).body(picture.clone(), jpeg.clone()));
    }
    Message::builder()
        .from(from.clone())
        .to(to)
        .subject(&mail.subject)
        // In the sender's domain, as the rest of what says who sent it.
        .message_id(Some(format!("<{id}@{}>", from.email.domain())))
        .multipart(
            MultiPart::alternative()
                .singlepart(SinglePart::plain(mail.body.clone()))
                .multipart(related),
        )
        .context("cannot build the mail")
}

/// Text made fit to stand in HTML.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A line of text in HTML: its links coral and clickable, and never
/// broken inside French quotes nor before the marks French puts a space
/// before.
fn line_of(text: &str) -> String {
    text.split(' ')
        .map(|word| {
            if word.starts_with("https://") || word.starts_with("http://") {
                format!(
                    "<a href=\"{0}\" style=\"color:{ACCENT};\">{0}</a>",
                    escape(word)
                )
            } else {
                escape(word)
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
        .replace("« ", "«&nbsp;")
        .replace(" »", "&nbsp;»")
        .replace(" :", "&nbsp;:")
        .replace(" ;", "&nbsp;;")
        .replace(" !", "&nbsp;!")
        .replace(" ?", "&nbsp;?")
}

/// A mail's text in HTML, as the website looks: its logo and the
/// instance's name, its paragraphs on paper, a link alone on its line a
/// coral button (`open` written on it, the address under it); the paper
/// across the whole width between the website's sky and its first hills
/// above and its hills rising from it below, and on their last band what
/// the plain text ends with. Tables and inline styles, which every mail
/// reader takes; pictures above and under the paper, never behind it,
/// which many leave out (Outlook on the web among them). A line that is
/// one of `headings` (a version, in the mail that tells what is new) is
/// in bold; the plain text has no such thing. A line of `pictures` has its
/// picture above it (a route's poster, small).
fn html_of(
    subject: &str,
    text: &str,
    instance: &str,
    site: &str,
    open: &str,
    headings: &[String],
    pictures: &[(String, String)],
) -> String {
    let paragraphs: String = text
        .trim()
        .split("\n\n")
        .map(|paragraph| {
            let paragraph = paragraph.trim();
            if !paragraph.contains(char::is_whitespace)
                && (paragraph.starts_with("https://") || paragraph.starts_with("http://"))
            {
                let link = escape(paragraph);
                format!(
                    "<p style=\"margin:24px 0;\"><a href=\"{link}\" style=\"display:inline-block;\
                     background:{ACCENT};color:#ffffff;font-weight:bold;text-decoration:none;\
                     padding:12px 24px;border-radius:10px;\">{}</a><br>\
                     <span style=\"font-size:12px;color:{MUTED};word-break:break-all;\">{link}</span></p>",
                    escape(open)
                )
            } else {
                let lines: Vec<String> = paragraph
                    .lines()
                    .map(|line| {
                        let above = pictures
                            .iter()
                            .find(|(said, _)| said == line.trim())
                            .map(|(_, name)| {
                                format!(
                                    "<img src=\"cid:{name}\" width=\"140\" alt=\"\" \
                                     style=\"display:block;width:140px;height:auto;border:0;\
                                     border-radius:6px;margin:12px 0 6px;\">"
                                )
                            })
                            .unwrap_or_default();
                        if headings.iter().any(|heading| heading == line.trim()) {
                            format!("{above}<strong>{}</strong>", line_of(line))
                        } else {
                            format!("{above}{}", line_of(line))
                        }
                    })
                    .collect();
                format!("<p style=\"margin:0 0 16px;\">{}</p>", lines.join("<br>"))
            }
        })
        .collect();
    let (instance, site_shown) = (escape(instance), escape(site));
    format!(
        "<!doctype html>\n<html><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width\">\
         <meta name=\"color-scheme\" content=\"light only\">\
         <meta name=\"supported-color-schemes\" content=\"light\"><title>{title}</title></head>\
         <body style=\"margin:0;padding:0;background:{SKY};\">\
         <table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" \
         bgcolor=\"{SKY}\" style=\"background:{SKY};\">\
         <tr><td style=\"font-size:0;line-height:0;\">\
         <img src=\"cid:sky\" width=\"100%\" alt=\"\" \
         style=\"display:block;width:100%;height:auto;border:0;\"></td></tr>\
         <tr><td align=\"center\" bgcolor=\"{PAPER}\" style=\"background:{PAPER};padding:8px 16px 0;\">\
         <table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" \
         bgcolor=\"{PAPER}\" style=\"max-width:560px;background:{PAPER};border-radius:16px;\">\
         <tr><td style=\"padding:28px 32px 8px;\">\
         <img src=\"cid:logo\" width=\"44\" height=\"44\" alt=\"\" \
         style=\"vertical-align:middle;border:0;\">\
         <span style=\"vertical-align:middle;padding-left:12px;font:bold 24px {FONT};\
         color:{INK};\">{instance}</span></td></tr>\
         <tr><td style=\"padding:12px 32px 16px;font:16px/1.5 {FONT};color:{INK};\">\
         {paragraphs}</td></tr></table></td></tr>\
         <tr><td bgcolor=\"{PAPER}\" style=\"background:{PAPER};padding:0;\
         font-size:0;line-height:0;\">\
         <img src=\"cid:hills\" width=\"100%\" alt=\"\" \
         style=\"display:block;width:100%;height:auto;border:0;\"></td></tr>\
         <tr><td align=\"center\" bgcolor=\"{NIGHT}\" style=\"background:{NIGHT};\
         padding:4px 16px 28px;font:13px {FONT};color:{SKY};\">{instance} · \
         <a href=\"{site_shown}\" style=\"color:{SKY};\">{site_shown}</a></td></tr>\
         </table></body></html>\n",
        title = escape(subject),
    )
}

async fn deliver(transport: &AsyncSmtpTransport<Tokio1Executor>, from: &Mailbox, mail: &Mail) {
    let message = match message(from, mail) {
        Ok(message) => message,
        Err(e) => {
            tracing::error!(to = %mail.to, "mail not sent: {e:#}");
            return;
        }
    };
    for attempt in 1..=TRIES {
        match transport.send(message.clone()).await {
            Ok(_) => {
                tracing::info!(to = %mail.to, subject = %mail.subject, "mail sent");
                return;
            }
            Err(e) if attempt < TRIES && !e.is_permanent() => {
                tracing::warn!(to = %mail.to, attempt, "mail not sent yet: {e}");
                tokio::time::sleep(Duration::from_secs(20 * u64::from(attempt))).await;
            }
            Err(e) => {
                tracing::error!(to = %mail.to, "mail not sent: {e}");
                return;
            }
        }
    }
}

/// Sends one mail now and waits for the SMTP server's answer: for
/// `rustine-server mail-test`.
pub async fn send_now(url: &str, from: &str, hello: &str, mail: &Mail) -> Result<String> {
    let from: Mailbox = from
        .parse()
        .with_context(|| format!("bad sender address: {from}"))?;
    let answer = transport(url, hello)?
        .send(message(&from, mail)?)
        .await
        .context("the SMTP server refused the mail")?;
    Ok(answer.message().collect::<Vec<_>>().join(" "))
}

/// What a rider is told of by mail: what another did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice<'a> {
    /// `who` (`username`) asks to follow them.
    Asked { who: &'a str, username: &'a str },
    /// `who` said yes to their asking.
    Accepted { who: &'a str },
    /// `who` gave their ride `ride` a bravo.
    Bravo { who: &'a str, ride: &'a str },
    /// `who` took their first place on the route `route`.
    FirstLost { who: &'a str, route: &'a str },
}

/// What the mails are about, and the language they are written in.
#[derive(Clone, Copy)]
pub struct Texts<'a> {
    /// The instance's name, as players know it.
    pub instance: &'a str,
    /// Where its website is, without a trailing slash.
    pub site: &'a str,
    /// The reader's language.
    pub lang: Lang,
}

/// A value of a mail: its name in the text, and what to write.
fn value<'a>(name: &'a str, text: &'a dyn std::fmt::Display) -> Value<'a> {
    (name, text)
}

impl Texts<'_> {
    /// The same, for a reader of this language: the server's own when they
    /// never said which they read.
    pub fn speaking(self, lang: Option<Lang>) -> Self {
        Self {
            lang: lang.unwrap_or_else(i18n::fallback),
            ..self
        }
    }

    /// A page of the website, in the reader's language.
    fn page(&self, path: &str) -> String {
        format!("{}/{}{path}", self.site, self.lang.code())
    }

    /// The mail the catalogue calls `kind` (`mail.<kind>.subject` and
    /// `.body`), with its values.
    fn mail(&self, to: &str, kind: &str, values: &[Value<'_>]) -> Mail {
        self.headed(to, kind, values, &[])
    }

    /// The same, the lines that are `headings` in bold in its HTML.
    fn headed(&self, to: &str, kind: &str, values: &[Value<'_>], headings: &[String]) -> Mail {
        let mut all = vec![value("instance", &self.instance)];
        all.extend_from_slice(values);
        let text = |part: &str| i18n::format(self.lang, &format!("mail.{kind}.{part}"), &all);
        self.compose(to, text("subject"), text("body"), headings)
    }

    /// A mail of this subject and this text.
    fn compose(&self, to: &str, subject: String, body: String, headings: &[String]) -> Mail {
        self.pictured(to, subject, body, headings, Vec::new())
    }

    /// The same, a picture above each line `pictures` names (its JPEG).
    fn pictured(
        &self,
        to: &str,
        subject: String,
        body: String,
        headings: &[String],
        pictures: Vec<(String, Vec<u8>)>,
    ) -> Mail {
        let open = i18n::format(self.lang, "mail.common.open", &[]);
        let named: Vec<(String, String)> = pictures
            .iter()
            .enumerate()
            .map(|(k, (line, _))| (line.clone(), format!("picture-{k}")))
            .collect();
        Mail {
            to: to.to_string(),
            html: html_of(
                &subject,
                &body,
                self.instance,
                self.site,
                &open,
                headings,
                &named,
            ),
            body: format!("{body}\n\n-- \n{} · {}\n", self.instance, self.site),
            subject,
            pictures: pictures
                .into_iter()
                .enumerate()
                .map(|(k, (_, picture))| (format!("picture-{k}"), picture))
                .collect(),
        }
    }

    /// The link that proves an address is read by whoever asked.
    pub fn verify(&self, to: &str, name: &str, token: &str) -> Mail {
        let link = format!("{}#token={token}", self.page("/verify"));
        self.mail(to, "verify", &[value("name", &name), value("link", &link)])
    }

    /// To the owner of an address someone tried to register again.
    pub fn already_registered(&self, to: &str) -> Mail {
        let link = self.page("/reset");
        self.mail(to, "already_registered", &[value("link", &link)])
    }

    /// To an administrator: an account waits for a decision.
    pub fn waiting(&self, to: &str, username: &str, email: &str, message: Option<&str>) -> Mail {
        let note = message
            .map(str::trim)
            .filter(|message| !message.is_empty())
            .map(|message| {
                let line = i18n::format(
                    self.lang,
                    "mail.waiting.note",
                    &[value("message", &message)],
                );
                format!("\n\n{line}")
            })
            .unwrap_or_default();
        let link = self.page("/admin");
        self.mail(
            to,
            "waiting",
            &[
                value("username", &username),
                value("email", &email),
                value("note", &note),
                value("link", &link),
            ],
        )
    }

    pub fn approved(&self, to: &str, name: &str, username: &str) -> Mail {
        let link = self.page("/telecharger");
        self.mail(
            to,
            "approved",
            &[
                value("name", &name),
                value("username", &username),
                value("link", &link),
            ],
        )
    }

    pub fn rejected(&self, to: &str, name: &str) -> Mail {
        self.mail(to, "rejected", &[value("name", &name)])
    }

    /// To the owner of an account whose address an administrator banned:
    /// the reason they gave.
    pub fn banned(&self, to: &str, name: &str, reason: &str) -> Mail {
        self.mail(
            to,
            "banned",
            &[value("name", &name), value("reason", &reason)],
        )
    }

    /// To the owner of a banned address someone asked an account with, or
    /// gave an account: it serves no account here.
    pub fn banned_address(&self, to: &str) -> Mail {
        self.mail(to, "banned_address", &[])
    }

    pub fn reset(&self, to: &str, name: &str, token: &str) -> Mail {
        let link = format!("{}#token={token}", self.page("/reset"));
        self.mail(to, "reset", &[value("name", &name), value("link", &link)])
    }

    /// What its owner is to hear of at once, of what happened to their
    /// account (`security.rs`): `detail` is the new address of an
    /// address replaced. Nothing for what the journal alone keeps.
    pub fn security(
        &self,
        to: &str,
        name: &str,
        kind: EventKind,
        detail: Option<&str>,
    ) -> Option<Mail> {
        let mailed = matches!(
            kind,
            EventKind::PasswordChanged
                | EventKind::PasswordReset
                | EventKind::ResetLinkMade
                | EventKind::EmailChanged
                | EventKind::FailedLogins
                | EventKind::MfaEnabled
                | EventKind::MfaDisabled
                | EventKind::RecoveryCodesRenewed
                | EventKind::RecoveryCodeUsed
                | EventKind::DeviceTrusted
                | EventKind::SecondFactorFailures
                | EventKind::MfaResetKept
                | EventKind::MfaResetDone
                | EventKind::PasskeyAdded
                | EventKind::ApiKeyCreated
                | EventKind::RecoveryKeyRenewed
                | EventKind::VaultDeleted
        );
        if !mailed {
            return None;
        }
        let (reset, account) = (self.page("/reset"), self.page("/compte"));
        let detail = detail.unwrap_or_default().trim();
        // A device that gave no name (Android's games up to 0.95) is told
        // of as such, never as « ».
        let code = match kind {
            EventKind::DeviceTrusted if detail.is_empty() => "device_trusted_unnamed",
            _ => kind.code(),
        };
        Some(self.mail(
            to,
            code,
            &[
                value("name", &name),
                value("reset", &reset),
                value("account", &account),
                value("address", &detail),
                value("device", &detail),
            ],
        ))
    }

    /// Whoever runs the server asked for the reader's second factors to go
    /// in a few days: the link keeps them.
    pub fn mfa_reset_asked(&self, to: &str, name: &str, token: &str) -> Mail {
        let link = format!("{}#token={token}", self.page("/securite"));
        let days = crate::mfa::RESET_DELAY_S / 86_400;
        self.mail(
            to,
            "mfa_reset_asked",
            &[
                value("name", &name),
                value("link", &link),
                value("days", &days),
            ],
        )
    }

    /// The link that proves a new address before it replaces the old one.
    pub fn new_address(&self, to: &str, name: &str, token: &str) -> Mail {
        let link = format!("{}#token={token}", self.page("/verify"));
        self.mail(
            to,
            "new_address",
            &[value("name", &name), value("link", &link)],
        )
    }

    /// To an administrator of the directory: an instance was proposed.
    pub fn instance_proposed(&self, to: &str, handle: &str, url: &str, by: &str) -> Mail {
        let link = self.page("/admin");
        self.mail(
            to,
            "instance_proposed",
            &[
                value("handle", &handle),
                value("url", &url),
                value("by", &by),
                value("link", &link),
            ],
        )
    }

    pub fn test(&self, to: &str) -> Mail {
        self.mail(to, "test", &[])
    }

    /// To an administrator: `username`'s game met a problem (`problem`, as
    /// it said it), and they sent it, with a word of theirs (`text`) or
    /// not.
    pub fn problem_reported(
        &self,
        to: &str,
        username: &str,
        version: &str,
        problem: &str,
        text: &str,
    ) -> Mail {
        let note = Some(text.trim())
            .filter(|text| !text.is_empty())
            .map(|text| {
                let line = i18n::format(self.lang, "mail.report.note", &[value("text", &text)]);
                format!("\n\n{line}")
            })
            .unwrap_or_default();
        let link = format!("{}#feedback", self.page("/admin"));
        self.mail(
            to,
            "report",
            &[
                value("username", &username),
                value("version", &version),
                value("problem", &problem),
                value("note", &note),
                value("link", &link),
            ],
        )
    }

    /// To an administrator: `username` proposes a track for a route.
    pub fn proposal(
        &self,
        to: &str,
        username: &str,
        name: &str,
        length_m: f64,
        note: &str,
    ) -> Mail {
        let note = Some(note.trim())
            .filter(|note| !note.is_empty())
            .map(|note| {
                let line = i18n::format(self.lang, "mail.proposal.note", &[value("text", &note)]);
                format!("\n\n{line}")
            })
            .unwrap_or_default();
        let km = format!("{:.1}", length_m / 1000.0);
        let link = format!("{}#proposals", self.page("/admin"));
        self.mail(
            to,
            "proposal",
            &[
                value("username", &username),
                value("name", &name),
                value("km", &km),
                value("note", &note),
                value("link", &link),
            ],
        )
    }

    /// To a member (`who`): the route `route` was made of their track
    /// `proposal`.
    pub fn proposal_published(&self, to: &str, who: &str, proposal: &str, route: &str) -> Mail {
        self.mail(
            to,
            "proposal_published",
            &[
                value("name", &who),
                value("proposal", &proposal),
                value("route", &route),
            ],
        )
    }

    /// To a member (`who`): their track `proposal` was declined, with the
    /// administrators' word or not.
    pub fn proposal_declined(
        &self,
        to: &str,
        who: &str,
        proposal: &str,
        answer: Option<&str>,
    ) -> Mail {
        let answer = answer
            .map(str::trim)
            .filter(|answer| !answer.is_empty())
            .map(|answer| {
                let line = i18n::format(
                    self.lang,
                    "mail.proposal_declined.answer",
                    &[value("text", &answer)],
                );
                format!("\n\n{line}")
            })
            .unwrap_or_default();
        self.mail(
            to,
            "proposal_declined",
            &[
                value("name", &who),
                value("proposal", &proposal),
                value("answer", &answer),
            ],
        )
    }

    /// To an administrator: `username` sent a comment.
    pub fn comment(&self, to: &str, username: &str, version: &str, text: &str) -> Mail {
        let link = format!("{}#feedback", self.page("/admin"));
        self.mail(
            to,
            "comment",
            &[
                value("username", &username),
                value("version", &version),
                value("text", &text),
                value("link", &link),
            ],
        )
    }

    /// To an administrator: `username` saw something wrong on the route
    /// `route`, `road_m` metres from its start, and says what (`text`).
    pub fn route_reported(
        &self,
        to: &str,
        username: &str,
        route: &str,
        road_m: f64,
        text: &str,
    ) -> Mail {
        let km = format!("{:.2}", road_m / 1000.0);
        let link = format!("{}#feedback", self.page("/admin"));
        self.mail(
            to,
            "route_report",
            &[
                value("username", &username),
                value("route", &route),
                value("km", &km),
                value("text", &text),
                value("link", &link),
            ],
        )
    }

    /// To a player (`who`): an administrator says where their report
    /// (which began with `recalled`) stands, with a word or not.
    pub fn report_answered(
        &self,
        to: &str,
        who: &str,
        recalled: &str,
        status: ReportStatus,
        answer: Option<&str>,
    ) -> Mail {
        let state = i18n::format(
            self.lang,
            &format!("mail.report_answered.{}", status.as_str()),
            &[],
        );
        let answer = answer
            .map(str::trim)
            .filter(|answer| !answer.is_empty())
            .map(|answer| {
                let line = i18n::format(
                    self.lang,
                    "mail.report_answered.answer",
                    &[value("text", &answer)],
                );
                format!("\n\n{line}")
            })
            .unwrap_or_default();
        let link = format!("{}#reports", self.page("/compte"));
        self.mail(
            to,
            "report_answered",
            &[
                value("name", &who),
                value("report", &recalled),
                value("state", &state),
                value("answer", &answer),
                value("link", &link),
            ],
        )
    }

    /// To a rider (`name`): what others did, in one mail; none when there
    /// is nothing to tell. One thing alone has a mail of its own.
    pub fn notices(&self, to: &str, name: &str, told: &[Notice<'_>]) -> Option<Mail> {
        Some(match *told {
            [] => return None,
            [Notice::Asked { who, username }] => self.follow_asked(to, name, who, username),
            [Notice::Accepted { who }] => self.follow_accepted(to, name, who),
            [Notice::Bravo { who, ride }] => self.bravo(to, name, who, ride),
            [Notice::FirstLost { who, route }] => self.first_lost(to, name, who, route),
            _ => self.digest(to, name, told),
        })
    }

    /// Several things told at once: a line for each, and a subject that
    /// says how many (bravos alone, from one rider or more, or news).
    fn digest(&self, to: &str, name: &str, told: &[Notice<'_>]) -> Mail {
        let line = |notice: &Notice<'_>| match *notice {
            Notice::Asked { who, username } => i18n::format(
                self.lang,
                "mail.digest.asked",
                &[value("who", &who), value("username", &username)],
            ),
            Notice::Accepted { who } => {
                i18n::format(self.lang, "mail.digest.accepted", &[value("who", &who)])
            }
            Notice::Bravo { who, ride } => i18n::format(
                self.lang,
                "mail.digest.bravo",
                &[value("who", &who), value("ride", &ride)],
            ),
            Notice::FirstLost { who, route } => i18n::format(
                self.lang,
                "mail.digest.first_lost",
                &[value("who", &who), value("route", &self.route_name(route))],
            ),
        };
        let lines = told.iter().map(line).collect::<Vec<_>>().join("\n");
        // Who gave the bravos, when all of it is bravos.
        let givers: Option<Vec<&str>> = told
            .iter()
            .map(|notice| match *notice {
                Notice::Bravo { who, .. } => Some(who),
                _ => None,
            })
            .collect();
        let (key, who) = match givers.as_deref() {
            Some([first, rest @ ..]) if rest.iter().all(|who| who == first) => {
                ("mail.digest.subject_bravos_from", *first)
            }
            Some(_) => ("mail.digest.subject_bravos", ""),
            None => ("mail.digest.subject", ""),
        };
        let subject = i18n::count(
            self.lang,
            key,
            told.len() as u64,
            &[value("instance", &self.instance), value("who", &who)],
        );
        let stop = i18n::format(self.lang, "mail.common.stop", &[]);
        let body = i18n::format(
            self.lang,
            "mail.digest.body",
            &[
                value("instance", &self.instance),
                value("name", &name),
                value("lines", &lines),
                value("stop", &stop),
            ],
        );
        self.compose(to, subject, body, &[])
    }

    /// A mail that tells a rider of what another did, ending with how to
    /// be told no more.
    fn notice(&self, to: &str, kind: &str, values: &[Value<'_>]) -> Mail {
        let stop = i18n::format(self.lang, "mail.common.stop", &[]);
        let mut all = values.to_vec();
        all.push(value("stop", &stop));
        self.mail(to, kind, &all)
    }

    /// To a rider: `who` (`username`) asks to follow them.
    fn follow_asked(&self, to: &str, name: &str, who: &str, username: &str) -> Mail {
        self.notice(
            to,
            "follow_asked",
            &[
                value("name", &name),
                value("who", &who),
                value("username", &username),
            ],
        )
    }

    /// To a rider: `who` said yes to their asking.
    fn follow_accepted(&self, to: &str, name: &str, who: &str) -> Mail {
        self.notice(
            to,
            "follow_accepted",
            &[value("name", &name), value("who", &who)],
        )
    }

    /// To a rider: `who` gave their ride `ride` a bravo.
    fn bravo(&self, to: &str, name: &str, who: &str, ride: &str) -> Mail {
        self.notice(
            to,
            "bravo",
            &[
                value("name", &name),
                value("who", &who),
                value("ride", &ride),
            ],
        )
    }

    /// To a rider: `who` took their first place on the route `route`.
    fn first_lost(&self, to: &str, name: &str, who: &str, route: &str) -> Mail {
        self.notice(
            to,
            "first_lost",
            &[
                value("name", &name),
                value("who", &who),
                value("route", &self.route_name(route)),
            ],
        )
    }

    /// A route's name as a mail says it: the velodrome's track in the
    /// reader's language.
    fn route_name(&self, route: &str) -> String {
        if route == rustine_net::ride::TRACK_ROUTE {
            i18n::format(self.lang, "mail.common.velodrome", &[])
        } else {
            route.to_string()
        }
    }

    /// To a rider: their plan suggests a session today.
    pub fn training_reminder(&self, to: &str, name: &str) -> Mail {
        self.mail(to, "training_reminder", &[value("name", &name)])
    }

    /// To a rider (`name`): what is new, a version after another, each
    /// with what it brought in the reader's language (`versions`); a
    /// version's name ("Rustine 0.50.0") in bold in the HTML; then the
    /// routes shared since (`routes`), each its poster small above it in
    /// the HTML where it has one.
    pub fn news(
        &self,
        to: &str,
        name: &str,
        versions: &[(&str, &str)],
        routes: &[RouteNews<'_>],
    ) -> Mail {
        let mut heads: Vec<String> = versions
            .iter()
            .map(|(version, _)| {
                i18n::format(self.lang, "mail.news.version", &[value("version", version)])
            })
            .collect();
        let mut parts: Vec<String> = heads
            .iter()
            .zip(versions)
            .map(|(head, (_, notes))| format!("{head}\n{}", notes.trim()))
            .collect();
        let mut pictures = Vec::new();
        if !routes.is_empty() {
            let head = i18n::format(self.lang, "mail.news.routes", &[]);
            let mut lines = vec![head.clone()];
            for route in routes {
                let km = format!("{:.1}", route.length_m / 1000.0);
                let climb = format!("{:.0}", route.climb_m);
                let mut said = vec![
                    value("route", &route.name),
                    value("km", &km),
                    value("climb", &climb),
                ];
                let key = match &route.author {
                    Some(author) => {
                        said.push(value("author", author));
                        "mail.news.route_by"
                    }
                    None => "mail.news.route",
                };
                let line = i18n::format(self.lang, key, &said);
                if let Some(poster) = &route.poster {
                    pictures.push((line.clone(), poster.clone()));
                }
                lines.push(line);
            }
            parts.push(lines.join("\n"));
            heads.push(head);
        }
        let versions = parts.join("\n\n");
        let stop = i18n::format(self.lang, "mail.common.stop", &[]);
        let all = [
            value("instance", &self.instance),
            value("name", &name),
            value("versions", &versions),
            value("stop", &stop),
        ];
        let text = |part: &str| i18n::format(self.lang, &format!("mail.news.{part}"), &all);
        self.pictured(to, text("subject"), text("body"), &heads, pictures)
    }

    /// To an administrator (`name`): what the versions change for whoever
    /// runs the server, a version after another (`versions`, its lines in
    /// the reader's language), its name in bold in the HTML; and where on
    /// the website it is turned off.
    pub fn admin_news(&self, to: &str, name: &str, versions: &[(&str, &str)]) -> Mail {
        let heads: Vec<String> = versions
            .iter()
            .map(|(version, _)| {
                i18n::format(self.lang, "mail.news.version", &[value("version", version)])
            })
            .collect();
        let said = heads
            .iter()
            .zip(versions)
            .map(|(head, (_, lines))| format!("{head}\n{}", lines.trim()))
            .collect::<Vec<_>>()
            .join("\n\n");
        let link = format!("{}#mails", self.page("/admin"));
        let all = [
            value("instance", &self.instance),
            value("name", &name),
            value("versions", &said),
            value("link", &link),
        ];
        let text = |part: &str| i18n::format(self.lang, &format!("mail.admin_news.{part}"), &all);
        self.pictured(to, text("subject"), text("body"), &heads, Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXTS: Texts<'static> = Texts {
        instance: "Rustine",
        site: "https://rustine.example.org",
        lang: Lang::Fr,
    };

    #[test]
    fn every_mail_is_whole_in_every_language() {
        for lang in Lang::ALL {
            let texts = TEXTS.speaking(Some(lang));
            let to = "lea@example.org";
            let mails = [
                texts.verify(to, "Léa", "T"),
                texts.already_registered(to),
                texts.waiting(to, "lea", to, Some("Coucou")),
                texts.waiting(to, "lea", to, None),
                texts.approved(to, "Léa", "lea"),
                texts.rejected(to, "Léa"),
                texts.banned(to, "Léa", "Des insultes dans les retours."),
                texts.banned_address(to),
                texts.reset(to, "Léa", "T"),
                texts.new_address(to, "Léa", "T"),
                texts.instance_proposed(to, "copains", "https://velo.example.net", "lea"),
                texts.test(to),
                texts.problem_reported(to, "lea", "0.49.0", "le parcours ne se lit pas", ""),
                texts.problem_reported(to, "lea", "0.49.0", "panic", "C'était au départ."),
                texts.comment(to, "lea", "0.49.0", "Bravo pour le jeu !"),
                texts.route_reported(to, "lea", "Tour du lac", 12_345.0, "Un arbre sur la route."),
                texts.report_answered(to, "Léa", "Un arbre", ReportStatus::Received, None),
                texts.report_answered(
                    to,
                    "Léa",
                    "Un arbre",
                    ReportStatus::InProgress,
                    Some("Je regarde."),
                ),
                texts.report_answered(to, "Léa", "Un arbre", ReportStatus::Done, Some("Merci !")),
                texts.report_answered(to, "Léa", "Un arbre", ReportStatus::Declined, None),
                texts.proposal(to, "lea", "Tour du lac", 24_600.0, ""),
                texts.proposal(to, "lea", "Tour du lac", 24_600.0, "Ma boucle du dimanche."),
                texts.proposal_published(to, "Léa", "Lac", "Tour du lac"),
                texts.proposal_declined(to, "Léa", "Lac", None),
                texts.proposal_declined(to, "Léa", "Lac", Some("Trop de nationales.")),
                texts.follow_asked(to, "Léa", "Tom", "tom"),
                texts.follow_accepted(to, "Léa", "Tom"),
                texts.bravo(to, "Léa", "Tom", "Tour du lac"),
                texts.first_lost(to, "Léa", "Tom", "Tour du lac"),
                texts.mfa_reset_asked(to, "Léa", "T"),
                texts.training_reminder(to, "Léa"),
                texts.news(
                    to,
                    "Léa",
                    &[
                        ("0.50.0", "🏆 Des temps\n🗺️ Des parcours"),
                        ("0.50.1", "🔧 Corrigé"),
                    ],
                    &[],
                ),
                texts.news(
                    to,
                    "Léa",
                    &[],
                    &[
                        RouteNews {
                            name: "Col du Firn",
                            length_m: 15_900.0,
                            climb_m: 1_060.0,
                            author: None,
                            poster: Some(vec![0xff, 0xd8, 0xff]),
                        },
                        RouteNews {
                            name: "Tour du lac",
                            length_m: 24_600.0,
                            climb_m: 210.0,
                            author: Some("Léa"),
                            poster: None,
                        },
                    ],
                ),
                texts.admin_news(
                    to,
                    "Léa",
                    &[("0.50.0", "🛠️ Un réglage"), ("0.50.1", "🛠️ Un autre")],
                ),
            ]
            .into_iter()
            .chain(
                DIGESTS
                    .iter()
                    .filter_map(|told| texts.notices(to, "Léa", told)),
            )
            .chain(
                EventKind::ALL
                    .into_iter()
                    .filter_map(|kind| texts.security(to, "Léa", kind, Some("tom@example.org"))),
            )
            .chain(texts.security(to, "Léa", EventKind::DeviceTrusted, Some(" ")));
            for mail in mails {
                // No text missing, no value left to fill, and the links
                // lead to the pages in the reader's language.
                for part in [&mail.subject, &mail.body] {
                    assert!(!part.contains(['⟦', '{', '}']), "{}: {part}", lang.code());
                }
                assert!(mail.subject.starts_with("Rustine"), "{}", mail.subject);
                assert!(!mail.subject.contains('\n'), "{}", mail.subject);
                assert!(!mail.body.contains("example.org/verify"), "{}", mail.body);
            }
            let link = format!(
                "https://rustine.example.org/{}/reset#token=T\n",
                lang.code()
            );
            assert!(texts.reset(to, "Léa", "T").body.contains(&link));
        }
        let german = TEXTS
            .speaking(Some(Lang::De))
            .approved("lea@example.org", "Léa", "lea");
        assert_eq!(german.subject, "Rustine: Dein Konto ist freigegeben");
        assert!(
            german
                .body
                .starts_with("Hallo Léa,\n\ndein Konto „lea“ auf „Rustine“ ist freigegeben")
        );
        assert!(
            german
                .body
                .contains("https://rustine.example.org/de/telecharger")
        );
        // Who never said their language is written to in the server's own.
        assert_eq!(TEXTS.speaking(None).lang, i18n::fallback());
    }

    /// Several things told at once: bravos from one rider, from several,
    /// and of every kind.
    const DIGESTS: [&[Notice<'static>]; 3] = [
        &[
            Notice::Bravo {
                who: "Yann",
                ride: "Tour du lac",
            },
            Notice::Bravo {
                who: "Yann",
                ride: "Col de la Croix",
            },
        ],
        &[
            Notice::Bravo {
                who: "Yann",
                ride: "Tour du lac",
            },
            Notice::Bravo {
                who: "Tom",
                ride: "Tour du lac",
            },
        ],
        &[
            Notice::Asked {
                who: "Tom",
                username: "tom",
            },
            Notice::Accepted { who: "Max" },
            Notice::Bravo {
                who: "Yann",
                ride: "Tour du lac",
            },
            Notice::FirstLost {
                who: "Yann",
                route: "Tour du lac",
            },
        ],
    ];

    #[test]
    fn a_device_is_named_in_its_mail_or_said_to_have_no_name() {
        let texts = TEXTS.speaking(Some(Lang::Fr));
        let to = "lea@example.org";
        let named = texts
            .security(
                to,
                "Léa",
                EventKind::DeviceTrusted,
                Some("PC-LEA (Windows)"),
            )
            .unwrap();
        assert!(
            named.body.contains("« PC-LEA (Windows) »"),
            "{}",
            named.body
        );
        for none in [None, Some(""), Some("  ")] {
            let mail = texts
                .security(to, "Léa", EventKind::DeviceTrusted, none)
                .unwrap();
            assert!(mail.body.contains("ne dit pas son nom"), "{}", mail.body);
            assert!(!mail.body.contains('«'), "{}", mail.body);
            assert_eq!(mail.subject, named.subject);
        }
    }

    #[test]
    fn what_a_rider_is_told_of_goes_in_one_mail() {
        let to = "lea@example.org";
        assert_eq!(TEXTS.notices(to, "Léa", &[]), None);
        // One thing alone: its own mail, as ever.
        let one = Notice::Bravo {
            who: "Yann",
            ride: "Tour du lac",
        };
        assert_eq!(
            TEXTS.notices(to, "Léa", &[one]),
            Some(TEXTS.bravo(to, "Léa", "Yann", "Tour du lac"))
        );
        let asked = Notice::Asked {
            who: "Tom",
            username: "tom",
        };
        assert_eq!(
            TEXTS.notices(to, "Léa", &[asked]).unwrap().subject,
            "Rustine : Tom veut te suivre"
        );
        assert_eq!(
            TEXTS
                .notices(to, "Léa", &[Notice::Accepted { who: "Max" }])
                .unwrap()
                .subject,
            "Rustine : Max a accepté ta demande"
        );

        // Several: a line each, under a subject that counts them.
        let subjects: Vec<String> = DIGESTS
            .iter()
            .map(|told| TEXTS.notices(to, "Léa", told).unwrap().subject)
            .collect();
        assert_eq!(
            subjects,
            [
                "Rustine : Yann a donné 2 bravos à tes sorties",
                "Rustine : 2 bravos pour tes sorties",
                "Rustine : 4 nouvelles de la Communauté",
            ]
        );
        let all = TEXTS.notices(to, "Léa", DIGESTS[2]).unwrap();
        assert_eq!(all.to, to);
        assert!(all.body.starts_with(
            "Bonjour Léa,\n\nDu nouveau pour toi sur « Rustine » :\n\n\
             • Tom (tom) demande à te suivre.\n\
             • Max a accepté ta demande : tu vois maintenant ses sorties.\n\
             • Yann a donné un bravo à ta sortie « Tour du lac ».\n\
             • Yann t'a pris la première place sur « Tour du lac ».\n\n\
             Pour tout voir : l'onglet Communauté du jeu.\n\n"
        ));
        // How to be told no more, as in every notice.
        assert!(
            all.body.contains("« Me prévenir par mail »"),
            "{}",
            all.body
        );
        // In HTML, a line each.
        assert!(
            all.html
                .contains("• Tom (tom) demande à te suivre.<br>• Max a accepté ta demande")
        );
        let german = TEXTS
            .speaking(Some(Lang::De))
            .notices(to, "Léa", DIGESTS[0])
            .unwrap();
        assert_eq!(
            german.subject,
            "Rustine: Yann hat 2 deiner Fahrten Kudos gegeben"
        );
        assert!(
            german
                .body
                .contains("• Yann hat deiner Fahrt „Col de la Croix“ Kudos gegeben.\n")
        );
        let english = TEXTS
            .speaking(Some(Lang::En))
            .notices(to, "Léa", DIGESTS[2])
            .unwrap();
        assert_eq!(english.subject, "Rustine: 4 updates from the Community");
        assert!(english.body.contains("• Tom (tom) asks to follow you.\n"));
        // The one form, which a digest never takes, says the same.
        for lang in Lang::ALL {
            for key in ["subject", "subject_bravos", "subject_bravos_from"] {
                let one = i18n::count(
                    lang,
                    &format!("mail.digest.{key}"),
                    1,
                    &[value("instance", &"Rustine"), value("who", &"Yann")],
                );
                assert!(
                    one.starts_with("Rustine") && !one.contains(['{', '⟦']),
                    "{one}"
                );
            }
        }
    }

    #[test]
    fn mails_carry_their_links() {
        let mail = TEXTS.verify("lea@example.org", "Léa", "TOKEN");
        assert_eq!(mail.to, "lea@example.org");
        assert_eq!(mail.subject, "Rustine : confirme ton adresse e-mail");
        // In the fragment: it reaches the page, never a server's log.
        assert!(
            mail.body
                .contains("https://rustine.example.org/fr/verify#token=TOKEN\n")
        );
        assert!(mail.body.starts_with("Bonjour Léa,\n"));
        assert!(
            mail.body
                .ends_with("-- \nRustine · https://rustine.example.org\n")
        );
        assert!(
            TEXTS
                .reset("lea@example.org", "Léa", "T2")
                .body
                .contains("https://rustine.example.org/fr/reset#token=T2\n")
        );
        let waiting = TEXTS.waiting(
            "seb@example.org",
            "lea",
            "lea@example.org",
            Some(" Coucou "),
        );
        assert_eq!(waiting.subject, "Rustine : lea demande un compte");
        assert!(waiting.body.contains("Son message : Coucou\n"));
        assert!(
            waiting
                .body
                .contains("https://rustine.example.org/fr/admin")
        );
        assert!(
            !TEXTS
                .waiting("seb@example.org", "lea", "lea@example.org", None)
                .body
                .contains("Son message")
        );
    }

    #[test]
    fn a_mail_is_a_valid_message() {
        let from: Mailbox = "Rustine <rustine@example.org>".parse().unwrap();
        let mail = TEXTS.approved("lea@example.org", "Léa", "lea");
        let bytes = message(&from, &mail).unwrap().formatted();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("From: Rustine <rustine@example.org>"));
        assert!(text.contains("To: lea@example.org"));
        // Its own name, in the sender's domain, never two alike.
        let id = |text: &str| {
            text.lines()
                .find(|l| l.starts_with("Message-ID: <"))
                .map(str::to_string)
        };
        let first = id(&text).expect("a Message-ID");
        assert!(first.ends_with("@example.org>"), "{first}");
        let again = message(&from, &mail).unwrap().formatted();
        assert_ne!(id(&String::from_utf8_lossy(&again)), Some(first));
        // The text, and beside it the page with its logo.
        assert!(text.contains("multipart/alternative"));
        assert!(text.contains("Content-Type: text/plain; charset=utf-8"));
        assert!(text.contains("Content-Type: text/html; charset=utf-8"));
        assert!(text.contains("Content-ID: <logo>"));
        assert!(text.contains("Content-ID: <sky>"));
        assert!(text.contains("Content-ID: <hills>"));
        assert_eq!(text.matches("Content-Type: image/png").count(), 3);
        // A recipient that is not an address never becomes a header.
        let bad = Mail {
            to: "lea@example.org\r\nBcc: x@example.org".into(),
            ..mail
        };
        assert!(message(&from, &bad).is_err());
    }

    #[test]
    fn a_mail_in_html_is_the_text_in_the_website_s_colours() {
        let mail = TEXTS.verify("lea@example.org", "<Léa>", "TOKEN");
        let html = &mail.html;
        assert!(html.contains("background:#f2dcb3") && html.contains("background:#fbf5ea"));
        assert!(html.contains("src=\"cid:logo\""));
        // The link alone on its line: a button, its address under it.
        let link = "https://rustine.example.org/fr/verify#token=TOKEN";
        assert!(html.contains(&format!("<a href=\"{link}\" style=\"display:inline-block;")));
        assert!(html.contains(">Ouvrir la page</a>"));
        // What a player typed is text, never HTML.
        assert!(html.contains("Bonjour &lt;Léa&gt;,") && !html.contains("<Léa>"));
        // A link within a sentence: a link.
        let again = TEXTS.already_registered("lea@example.org");
        assert!(again.html.contains(
            "<a href=\"https://rustine.example.org/fr/reset\" style=\"color:#e76f51;\">"
        ));
        // French quotes and marks hold to their words: never alone at the
        // end of a line.
        let bravo = TEXTS.bravo("lea@example.org", "Léa", "Tom", "Tour du lac");
        assert!(bravo.html.contains("ta sortie «&nbsp;Tour du lac&nbsp;»."));
        assert!(bravo.html.contains("mails&nbsp;: dans le jeu"));
        // What is new: each version's name in bold, in the HTML only, and
        // nothing else of the mail.
        let news = TEXTS.news(
            "lea@example.org",
            "Léa",
            &[
                ("0.50.0", "🏆 Des temps\nRustine 9.9.9 <b>"),
                ("0.50.1", "🔧 Corrigé"),
            ],
            &[],
        );
        assert!(
            news.html.contains(
                "<strong>Rustine 0.50.0</strong><br>🏆 Des temps<br>Rustine 9.9.9 &lt;b&gt;"
            ),
            "{}",
            news.html
        );
        assert!(
            news.html
                .contains("<strong>Rustine 0.50.1</strong><br>🔧 Corrigé")
        );
        assert_eq!(news.html.matches("<strong>").count(), 2, "{}", news.html);
        assert!(news.pictures.is_empty());
        // The routes shared since: under their heading, in bold, each its
        // poster above it where it has one, and what the members of their
        // track ride on.
        let routes = TEXTS.news(
            "lea@example.org",
            "Léa",
            &[("0.50.1", "🔧 Corrigé")],
            &[
                RouteNews {
                    name: "Col du Firn",
                    length_m: 15_900.0,
                    climb_m: 1_060.0,
                    author: None,
                    poster: Some(vec![0xff, 0xd8, 0xff]),
                },
                RouteNews {
                    name: "Tour du lac",
                    length_m: 24_600.0,
                    climb_m: 210.0,
                    author: Some("Léa"),
                    poster: None,
                },
            ],
        );
        assert!(
            routes.html.contains("<strong>Nouveaux parcours</strong>"),
            "{}",
            routes.html
        );
        assert_eq!(routes.html.matches("src=\"cid:picture-0\"").count(), 1);
        assert!(!routes.html.contains("cid:picture-1"));
        assert_eq!(
            routes.pictures,
            [("picture-0".to_string(), vec![0xff, 0xd8, 0xff])]
        );
        assert!(
            routes
                .body
                .contains("Col du Firn : 15.9 km, 1060 m de dénivelé"),
            "{}",
            routes.body
        );
        assert!(routes.body.contains("Léa"));
        let first = routes.body.find("Rustine 0.50.1").unwrap();
        assert!(first < routes.body.find("Nouveaux parcours").unwrap());
        assert!(news.body.contains("\nRustine 0.50.0\n🏆 Des temps") && !news.body.contains('*'));
        // What is new for the administrators: each version's name in bold,
        // and where the mail is turned off, the administration's page.
        let admins = TEXTS.admin_news("lea@example.org", "Léa", &[("0.50.0", "🛠️ Un réglage <b>")]);
        assert!(
            admins
                .html
                .contains("<strong>Rustine 0.50.0</strong><br>🛠️ Un réglage &lt;b&gt;"),
            "{}",
            admins.html
        );
        assert!(
            admins
                .body
                .contains("https://rustine.example.org/fr/admin#mails"),
            "{}",
            admins.body
        );
        assert_eq!(
            admins.subject,
            "Rustine : quoi de neuf pour les administrateurs ?"
        );
        // The paper across the whole width, the sky and the first hills
        // above it, the hills rising from it below, and on their last band,
        // in the sky's colour, what the text ends with. Pictures above and
        // under, none behind.
        let sky = html.find("src=\"cid:sky\"").expect("the sky");
        assert!(sky < html.find("background:#fbf5ea").unwrap());
        assert!(html[sky..].starts_with("src=\"cid:sky\" width=\"100%\" alt=\"\""));
        assert!(
            html.contains("bgcolor=\"#fbf5ea\" style=\"background:#fbf5ea;padding:8px 16px 0;\"")
        );
        assert!(!html.contains("background-image") && !html.contains("background=\""));
        let hills = html.find("src=\"cid:hills\"").expect("the hills");
        assert!(html.find("Bonjour").unwrap() < hills);
        assert!(html[hills..].starts_with("src=\"cid:hills\" width=\"100%\" alt=\"\""));
        let foot = &html[hills..];
        assert!(foot.contains("bgcolor=\"#264653\" style=\"background:#264653;"));
        assert!(foot.contains(
            "color:#f2dcb3;\">Rustine · <a href=\"https://rustine.example.org\" \
             style=\"color:#f2dcb3;\">"
        ));
    }

    #[test]
    fn the_mail_s_pictures_are_small_pngs() {
        for (picture, at_most) in [(LOGO, 10_000), (SKY_PICTURE, 40_000), (HILLS, 40_000)] {
            assert!(picture.starts_with(b"\x89PNG\r\n\x1a\n"));
            assert!(picture.len() < at_most, "{} bytes", picture.len());
        }
    }

    #[test]
    fn notices_never_take_the_place_of_an_account_s_mails() {
        let (mailer, mails) = Mailer::capture();
        let now = 1_000_000 * 3600;
        // A few an hour to one rider, whatever happens.
        for _ in 0..10 {
            mailer.notify(
                TEXTS.bravo("lea@example.org", "Léa", "Tom", "Tour du lac"),
                now,
            );
        }
        assert_eq!(mails.lock().unwrap().len(), NOTICES_EACH as usize);
        // Not many more to all of them.
        for n in 0..100 {
            mailer.notify(
                TEXTS.bravo(&format!("r{n}@example.org"), "R", "Tom", "T"),
                now,
            );
        }
        assert_eq!(mails.lock().unwrap().len(), NOTICES_BUDGET as usize);
        // The mails of an account still go, and the next hour notices again.
        mailer.send(TEXTS.verify("max@example.org", "Max", "T"), now);
        assert_eq!(mails.lock().unwrap().len(), NOTICES_BUDGET as usize + 1);
        mailer.notify(
            TEXTS.bravo("lea@example.org", "Léa", "Tom", "T"),
            now + 3600,
        );
        assert_eq!(mails.lock().unwrap().len(), NOTICES_BUDGET as usize + 2);
        // Each says how to be told no more.
        let bravo = TEXTS.bravo("lea@example.org", "Léa", "Tom", "Tour du lac");
        assert_eq!(bravo.subject, "Rustine : Tom a donné un bravo à ta sortie");
        assert!(bravo.body.contains("« Tour du lac »"));
        assert!(bravo.body.contains("Communauté"), "{}", bravo.body);
    }

    #[test]
    fn the_budget_caps_an_hour() {
        let (mailer, mails) = Mailer::capture();
        let now = 1_000_000 * 3600;
        for _ in 0..HOURLY_BUDGET + 5 {
            mailer.send(TEXTS.test("lea@example.org"), now);
        }
        assert_eq!(mails.lock().unwrap().len(), HOURLY_BUDGET as usize);
        mailer.send(TEXTS.test("lea@example.org"), now + 3600);
        assert_eq!(mails.lock().unwrap().len(), HOURLY_BUDGET as usize + 1);
    }
}
