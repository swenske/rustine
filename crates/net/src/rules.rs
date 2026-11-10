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

#[cfg(test)]
mod tests {
    use super::*;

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
