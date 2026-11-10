//! Rules both sides enforce, so the client can explain a refusal before
//! the server has to.

use std::fmt;

/// Why a user name is refused. User names end up in `name@instance`
/// identities: 3 to 32 characters, lowercase letters, digits, `.`, `_` and
/// `-`, starting with a letter or a digit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsernameError {
    Length,
    Characters,
    Start,
}

impl fmt::Display for UsernameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Length => "the user name must have 3 to 32 characters",
            Self::Characters => "the user name may only use a-z, 0-9, '.', '_' and '-'",
            Self::Start => "the user name must start with a letter or a digit",
        })
    }
}

pub fn validate_username(name: &str) -> Result<(), UsernameError> {
    if !(3..=32).contains(&name.len()) {
        return Err(UsernameError::Length);
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
    {
        return Err(UsernameError::Characters);
    }
    if !name.starts_with(|c: char| c.is_ascii_alphanumeric()) {
        return Err(UsernameError::Start);
    }
    Ok(())
}

pub const PASSWORD_MIN_CHARS: usize = 10;
pub const PASSWORD_MAX_CHARS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordError {
    TooShort,
    TooLong,
}

impl fmt::Display for PasswordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort => write!(
                f,
                "the password must have at least {PASSWORD_MIN_CHARS} characters"
            ),
            Self::TooLong => write!(
                f,
                "the password must have at most {PASSWORD_MAX_CHARS} characters"
            ),
        }
    }
}

pub fn validate_password(password: &str) -> Result<(), PasswordError> {
    match password.chars().count() {
        n if n < PASSWORD_MIN_CHARS => Err(PasswordError::TooShort),
        n if n > PASSWORD_MAX_CHARS => Err(PasswordError::TooLong),
        _ => Ok(()),
    }
}

pub const EMAIL_MAX_BYTES: usize = 254;
/// Longest message to the administrator when asking for an account.
pub const MESSAGE_MAX_CHARS: usize = 500;

/// Why an e-mail address is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailError {
    Length,
    Shape,
}

impl fmt::Display for EmailError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Length => "the e-mail address is too long",
            Self::Shape => "this does not look like an e-mail address",
        })
    }
}

/// Checks that an address looks like one: `name@domain.tld`, in ASCII. It
/// does not try to be RFC 5322; the mail sent to the address is the real
/// test.
pub fn validate_email(email: &str) -> Result<(), EmailError> {
    if email.len() > EMAIL_MAX_BYTES {
        return Err(EmailError::Length);
    }
    let Some((local, domain)) = email.split_once('@') else {
        return Err(EmailError::Shape);
    };
    let local_ok = (1..=64).contains(&local.len())
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..")
        && local
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+-/=?^_`{|}~.".contains(c));
    let labels: Vec<&str> = domain.split('.').collect();
    let label_ok = |label: &&str| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    let domain_ok = labels.len() >= 2
        && labels.iter().all(label_ok)
        && labels
            .last()
            .is_some_and(|tld| tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic()));
    if local_ok && domain_ok {
        Ok(())
    } else {
        Err(EmailError::Shape)
    }
}

/// What tells two addresses apart: nothing but their case.
pub fn email_key(email: &str) -> String {
    email.trim().to_ascii_lowercase()
}

/// Names nobody gets when asking for an account: they read as the server
/// speaking.
const RESERVED_USERNAMES: &[&str] = &[
    "admin",
    "administrateur",
    "administrator",
    "anonymous",
    "moderateur",
    "moderator",
    "official",
    "officiel",
    "root",
    "rustine",
    "serveur",
    "server",
    "staff",
    "support",
    "system",
];

pub fn is_reserved_username(name: &str) -> bool {
    RESERVED_USERNAMES.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emails() {
        for good in [
            "seb@example.org",
            "prenom.nom+velo@mail.example.co.uk",
            "a@b.fr",
            "o'neil_42@sub-domain.example.org",
        ] {
            assert_eq!(validate_email(good), Ok(()), "{good}");
        }
        for bad in [
            "",
            "seb",
            "seb@",
            "@example.org",
            "seb@localhost",
            "seb@example",
            "seb@@example.org",
            "seb@exa mple.org",
            "se b@example.org",
            ".seb@example.org",
            "seb..x@example.org",
            "seb@-example.org",
            "seb@example.o",
            "seb@example.123",
            "séb@example.org",
            "seb@example.org\r\nBcc: x@example.org",
            "<seb@example.org>",
        ] {
            assert_eq!(validate_email(bad), Err(EmailError::Shape), "{bad}");
        }
        let long = format!("{}@example.org", "a".repeat(250));
        assert_eq!(validate_email(&long), Err(EmailError::Length));
        assert_eq!(email_key(" Seb@Example.ORG "), "seb@example.org");
    }

    #[test]
    fn reserved_names() {
        assert!(is_reserved_username("admin"));
        assert!(is_reserved_username("rustine"));
        assert!(!is_reserved_username("seb"));
        // The list is searched as is: keep it lowercase.
        assert!(
            RESERVED_USERNAMES
                .iter()
                .all(|n| validate_username(n).is_ok())
        );
    }

    #[test]
    fn usernames() {
        assert!(validate_username("seb").is_ok());
        assert!(validate_username("s.wenske-42_x").is_ok());
        assert_eq!(validate_username("se"), Err(UsernameError::Length));
        assert_eq!(validate_username("Seb"), Err(UsernameError::Characters));
        assert_eq!(validate_username("-seb"), Err(UsernameError::Start));
        assert_eq!(
            validate_username("seb@home"),
            Err(UsernameError::Characters)
        );
        assert_eq!(
            validate_username(&"a".repeat(33)),
            Err(UsernameError::Length)
        );
    }

    #[test]
    fn passwords() {
        assert_eq!(validate_password("short"), Err(PasswordError::TooShort));
        assert!(validate_password("long enough").is_ok());
        assert!(validate_password("éééééééééé").is_ok());
        assert_eq!(
            validate_password(&"x".repeat(257)),
            Err(PasswordError::TooLong)
        );
    }
}
