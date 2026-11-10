//! The mails the server sends: an address to verify, an account approved,
//! a password to reset. Plain text, in French like everything the players
//! read.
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

/// What the mails are about, and the words they share.
pub struct Texts<'a> {
    /// The instance's name, as players know it.
    pub instance: &'a str,
    /// Where its website is, without a trailing slash.
    pub site: &'a str,
}

impl Texts<'_> {
    fn mail(&self, to: &str, subject: &str, lines: &[&str]) -> Mail {
        Mail {
            to: to.to_string(),
            subject: format!("{} : {subject}", self.instance),
            body: format!(
                "{}\n\n-- \n{} · {}\n",
                lines.join("\n"),
                self.instance,
                self.site
            ),
        }
    }

    /// The link that proves an address is read by whoever asked.
    pub fn verify(&self, to: &str, name: &str, token: &str) -> Mail {
        let link = format!("{}/verify#token={token}", self.site);
        self.mail(
            to,
            "confirme ton adresse e-mail",
            &[
                &format!("Bonjour {name},"),
                "",
                &format!("Tu as demandé un compte sur « {} ». Pour confirmer que cette adresse est bien la tienne, ouvre ce lien :", self.instance),
                "",
                &link,
                "",
                "Il est valable 48 heures. Une fois l'adresse confirmée, un administrateur validera ton compte et tu recevras un autre message.",
                "",
                "Si tu n'as rien demandé, ignore ce message : sans confirmation, la demande s'efface toute seule.",
            ],
        )
    }

    /// To the owner of an address someone tried to register again.
    pub fn already_registered(&self, to: &str) -> Mail {
        self.mail(
            to,
            "tu as déjà un compte",
            &[
                "Bonjour,",
                "",
                &format!("Quelqu'un, peut-être toi, vient de demander un compte sur « {} » avec cette adresse. Or elle a déjà un compte : aucun nouveau n'a été créé.", self.instance),
                "",
                &format!("Mot de passe oublié ? {}/reset", self.site),
                "",
                "Si ce n'était pas toi, tu n'as rien à faire.",
            ],
        )
    }

    /// To an administrator: an account waits for a decision.
    pub fn waiting(&self, to: &str, username: &str, email: &str, message: Option<&str>) -> Mail {
        let mut lines = vec![
            "Bonjour,".to_string(),
            String::new(),
            format!(
                "« {username} » ({email}) demande un compte sur « {} » et a confirmé son adresse.",
                self.instance
            ),
        ];
        if let Some(message) = message.filter(|m| !m.trim().is_empty()) {
            lines.push(String::new());
            lines.push(format!("Son message : {}", message.trim()));
        }
        lines.push(String::new());
        lines.push(format!("Pour valider ou refuser : {}/admin", self.site));
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        self.mail(to, &format!("{username} demande un compte"), &lines)
    }

    pub fn approved(&self, to: &str, name: &str, username: &str) -> Mail {
        self.mail(
            to,
            "ton compte est validé",
            &[
                &format!("Bonjour {name},"),
                "",
                &format!("Ton compte « {username} » sur « {} » est validé : tu peux te connecter dans le jeu.", self.instance),
                "",
                &format!("Pas encore le jeu ? {}/telecharger", self.site),
                "",
                "Bonne route !",
            ],
        )
    }

    pub fn rejected(&self, to: &str, name: &str) -> Mail {
        self.mail(
            to,
            "ta demande de compte",
            &[
                &format!("Bonjour {name},"),
                "",
                &format!(
                    "Ta demande de compte sur « {} » n'a pas été retenue par ses administrateurs.",
                    self.instance
                ),
            ],
        )
    }

    pub fn reset(&self, to: &str, name: &str, token: &str) -> Mail {
        let link = format!("{}/reset#token={token}", self.site);
        self.mail(
            to,
            "choisir un nouveau mot de passe",
            &[
                &format!("Bonjour {name},"),
                "",
                "Pour choisir un nouveau mot de passe, ouvre ce lien :",
                "",
                &link,
                "",
                "Il est valable une heure et ne sert qu'une fois. Si tu n'as rien demandé, ignore ce message : ton mot de passe ne change pas.",
            ],
        )
    }

    /// The link that proves a new address before it replaces the old one.
    pub fn new_address(&self, to: &str, name: &str, token: &str) -> Mail {
        let link = format!("{}/verify#token={token}", self.site);
        self.mail(
            to,
            "confirme ta nouvelle adresse",
            &[
                &format!("Bonjour {name},"),
                "",
                "Pour que cette adresse devienne celle de ton compte, ouvre ce lien :",
                "",
                &link,
                "",
                "Il est valable 48 heures. Sans confirmation, ton compte garde son adresse actuelle.",
            ],
        )
    }

    /// To an administrator of the directory: an instance was proposed.
    pub fn instance_proposed(&self, to: &str, handle: &str, url: &str, by: &str) -> Mail {
        self.mail(
            to,
            &format!("@{handle} demande à entrer dans l'annuaire"),
            &[
                "Bonjour,",
                "",
                &format!(
                    "« {by} » propose le serveur @{handle} ({url}) pour l'annuaire de « {} ».",
                    self.instance
                ),
                "",
                &format!("Pour l'accepter ou le refuser : {}/admin", self.site),
            ],
        )
    }

    pub fn test(&self, to: &str) -> Mail {
        self.mail(
            to,
            "essai d'envoi",
            &[
                "Bonjour,",
                "",
                "Ceci est un essai : si tu lis ce message, le serveur sait envoyer des e-mails.",
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXTS: Texts<'static> = Texts {
        instance: "Rustine",
        site: "https://rustine.example.org",
    };

    #[test]
    fn mails_carry_their_links() {
        let mail = TEXTS.verify("lea@example.org", "Léa", "TOKEN");
        assert_eq!(mail.to, "lea@example.org");
        assert_eq!(mail.subject, "Rustine : confirme ton adresse e-mail");
        // In the fragment: it reaches the page, never a server's log.
        assert!(
            mail.body
                .contains("https://rustine.example.org/verify#token=TOKEN\n")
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
                .contains("https://rustine.example.org/reset#token=T2\n")
        );
        let waiting = TEXTS.waiting(
            "seb@example.org",
            "lea",
            "lea@example.org",
            Some(" Coucou "),
        );
        assert_eq!(waiting.subject, "Rustine : lea demande un compte");
        assert!(waiting.body.contains("Son message : Coucou\n"));
        assert!(waiting.body.contains("https://rustine.example.org/admin"));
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
