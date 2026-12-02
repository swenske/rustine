//! Release versions (`MAJOR.MINOR.PATCH`), compared number by number.

use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl Version {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// Reads `1.2.3`. A leading `v` is accepted, and whatever follows a `-`
    /// or a `+` (pre-release, build) is ignored.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text.strip_prefix('v').unwrap_or(text);
        let numbers = text.split(['-', '+']).next()?;
        let mut parts = numbers.split('.');
        let version = Self::new(
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
        );
        parts.next().is_none().then_some(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// The text is not a `MAJOR.MINOR.PATCH` version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidVersion;

impl fmt::Display for InvalidVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("expected a version such as 1.2.3")
    }
}

impl std::error::Error for InvalidVersion {}

impl FromStr for Version {
    type Err = InvalidVersion;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text).ok_or(InvalidVersion)
    }
}

/// The emoji that starts a line of what a release brings
/// (`release-notes/mail/`) said to the administrators of a server alone:
/// what changes for whoever runs one. The players' Monday mail and the
/// game's update page leave those lines out; the administrators have a
/// mail of their own.
pub const FOR_ADMINISTRATORS: &str = "\u{1f6e0}";

/// Whether a line of what a release brings is for the administrators
/// alone: its first word is [`FOR_ADMINISTRATORS`], with or without the
/// mark that asks for an emoji's colour picture (U+FE0F).
pub fn for_administrators(line: &str) -> bool {
    line.split_whitespace()
        .next()
        .is_some_and(|first| first.replace('\u{fe0f}', "") == FOR_ADMINISTRATORS)
}

/// The lines of what a release brings (`news`, a line a thing) for the
/// administrators (`administrators`) or for everybody else, trimmed, a
/// line each; empty when none is.
pub fn news_for(news: &str, administrators: bool) -> String {
    news.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && for_administrators(line) == administrators)
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_prints() {
        assert_eq!(Version::parse("1.2.3"), Some(Version::new(1, 2, 3)));
        assert_eq!(Version::parse(" v0.10.0 "), Some(Version::new(0, 10, 0)));
        assert_eq!(Version::parse("0.2.0-dev+abc"), Some(Version::new(0, 2, 0)));
        assert_eq!(Version::new(0, 2, 0).to_string(), "0.2.0");
        for bad in ["", "1.2", "1.2.3.4", "1.x.3", "-1.2.3", "1..3"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        assert_eq!("1.2".parse::<Version>(), Err(InvalidVersion));
    }

    #[test]
    fn the_administrators_lines_go_apart() {
        let news = "🚴 Ride\n\n🛠️ Admin, coloured\n  🛠 Admin, plain\n🔧 Fixed: 🛠️ not first";
        assert_eq!(news_for(news, false), "🚴 Ride\n🔧 Fixed: 🛠️ not first");
        assert_eq!(news_for(news, true), "🛠️ Admin, coloured\n🛠 Admin, plain");
        assert_eq!(news_for("🛠️ Admin", false), "");
        assert!(!for_administrators("🛠️x Not quite"));
        assert!(!for_administrators(""));
    }

    #[test]
    fn orders_by_number_not_by_text() {
        assert!(Version::new(0, 10, 0) > Version::new(0, 9, 9));
        assert!(Version::new(1, 0, 0) > Version::new(0, 99, 99));
        assert!(Version::new(0, 2, 1) > Version::new(0, 2, 0));
    }
}
