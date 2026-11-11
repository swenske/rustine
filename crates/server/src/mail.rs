//! The mails the server sends: an address to verify, an account approved,
//! a password to reset. Plain text, in the language of whoever reads them
//! (`locales/`, the `mail` texts).
//!
//! Mails go through a queue and are sent in the background, a few tries
//! each. Without an SMTP server (development), they are written to the log
//! instead, links included.

use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};
#[cfg(test)]
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use lettre::message::Mailbox;
use lettre::message::header::ContentType;
use lettre::transport::smtp::extension::ClientId;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use tokio::sync::mpsc;

use crate::i18n::{self, Lang};
use rustine_i18n::Value;

/// Mails waiting to be sent; more are dropped.
const QUEUE: usize = 200;
/// Mails sent per hour at most, all recipients together: whatever happens,
/// the server does not become a way to flood mailboxes.
const HOURLY_BUDGET: u32 = 120;
const TRIES: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mail {
    pub to: String,
    pub subject: String,
    pub body: String,
}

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
}

impl Mailer {
    fn with(sink: Sink) -> Self {
        Self {
            sink,
            hour: AtomicI64::new(0),
            sent_this_hour: AtomicU32::new(0),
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
    Message::builder()
        .from(from.clone())
        .to(to)
        .subject(&mail.subject)
        .header(ContentType::TEXT_PLAIN)
        .body(mail.body.clone())
        .context("cannot build the mail")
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
        let mut all = vec![value("instance", &self.instance)];
        all.extend_from_slice(values);
        let text = |part: &str| i18n::format(self.lang, &format!("mail.{kind}.{part}"), &all);
        Mail {
            to: to.to_string(),
            subject: text("subject"),
            body: format!(
                "{}\n\n-- \n{} · {}\n",
                text("body"),
                self.instance,
                self.site
            ),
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

    pub fn reset(&self, to: &str, name: &str, token: &str) -> Mail {
        let link = format!("{}#token={token}", self.page("/reset"));
        self.mail(to, "reset", &[value("name", &name), value("link", &link)])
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
                texts.reset(to, "Léa", "T"),
                texts.new_address(to, "Léa", "T"),
                texts.instance_proposed(to, "copains", "https://velo.example.net", "lea"),
                texts.test(to),
            ];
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
        assert!(text.contains("Content-Type: text/plain; charset=utf-8"));
        // A recipient that is not an address never becomes a header.
        let bad = Mail {
            to: "lea@example.org\r\nBcc: x@example.org".into(),
            ..mail
        };
        assert!(message(&from, &bad).is_err());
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
