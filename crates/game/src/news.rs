//! What is new to a player: an option a release brought, marked "new"
//! where it is ([`NEWS`]) until the player has left the screen it is on.
//! A first start has nothing new (everything is); a configuration written
//! by an older game has what came since.

use crate::config::Config;
use crate::menus::Screen;

/// Something new: its name in the configuration, and the screen it is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct New {
    pub key: &'static str,
    pub screen: Screen,
}

/// The country a rider says they are from, in the locker (0.37).
pub const COUNTRY: New = New {
    key: "country",
    screen: Screen::Locker,
};
/// The Community tab (0.37).
pub const COMMUNITY: New = New {
    key: "community",
    screen: Screen::People,
};

/// What is new, the latest last. One leaves the list a release or two
/// after it came: by then, who updates has seen it.
pub const NEWS: [New; 2] = [COUNTRY, COMMUNITY];

/// Whether the player has not seen it yet.
pub fn is_new(config: &Config, new: New) -> bool {
    !config.seen_news.iter().any(|seen| seen == new.key)
}

/// Whether a screen holds something the player has not seen yet.
pub fn on(config: &Config, screen: Screen) -> bool {
    NEWS.iter()
        .any(|new| new.screen == screen && is_new(config, *new))
}

/// The player leaves `screen`: what is new there is seen. Whether that
/// changed the configuration.
pub fn seen_on(config: &mut Config, screen: Screen) -> bool {
    let mut changed = false;
    for new in NEWS.iter().filter(|new| new.screen == screen) {
        if is_new(config, *new) {
            config.seen_news.push(new.key.to_string());
            changed = true;
        }
    }
    changed
}

/// What a first start has seen: everything.
pub fn all_seen() -> Vec<String> {
    NEWS.iter().map(|new| new.key.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_came_since_is_new_until_its_screen_is_left() {
        // A configuration of an older game: everything listed is new.
        let mut config: Config = serde_json::from_str(r#"{"language":"fr"}"#).unwrap();
        assert!(is_new(&config, COUNTRY) && on(&config, Screen::Locker));
        assert!(on(&config, Screen::People) && !on(&config, Screen::Menu));
        // The locker is left: its news are seen, the others still new.
        assert!(seen_on(&mut config, Screen::Locker));
        assert!(!is_new(&config, COUNTRY) && is_new(&config, COMMUNITY));
        assert!(!seen_on(&mut config, Screen::Locker));
        // Kept with the rest.
        let again: Config = serde_json::from_str(&serde_json::to_string(&config).unwrap()).unwrap();
        assert!(!is_new(&again, COUNTRY));
        // A first start has nothing new.
        let first = Config::first_start();
        assert!(NEWS.iter().all(|new| !is_new(&first, *new)));
    }
}
