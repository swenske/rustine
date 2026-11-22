//! The Vestiaire: the colours of the rider, tried on at once (the
//! weight and the country are the profile's, `profile.rs`).

use rustine_net::api::Profile;
use rustine_net::appearance::{Appearance, Rgb};
use rustine_net::countries::is_country;

use super::{Menus, Reply};
use crate::api::Client;
use crate::config::Config;
use crate::i18n::t;

/// Colours for the kit and the bike: the game's own palette, and a few
/// more that sit well next to it.
pub const KIT: &[u32] = &[
    0xe76f51, 0xf4a261, 0xe9c46a, 0x80b918, 0x2a9d8f, 0x3a86ff, 0x264653, 0x6a4c93, 0xef476f,
    0xd62828, 0xf4f1de, 0x8d99ae, 0x2b2d42, 0x1b1b1e,
];
pub const SKIN: &[u32] = &[0xf6d7c3, 0xe9c4a6, 0xd9a47c, 0xb97f55, 0x8d5a3b, 0x5c3a24];

/// The weights the cyclist can say, kg.
pub const WEIGHT_KG: (f32, f32) = (35.0, 150.0);

/// A part of the rider that has its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    Jersey,
    Sleeves,
    Shorts,
    Helmet,
    Frame,
    Wheels,
    Skin,
    Bottle,
}

impl Part {
    pub const ALL: [Self; 8] = [
        Self::Jersey,
        Self::Sleeves,
        Self::Shorts,
        Self::Helmet,
        Self::Frame,
        Self::Wheels,
        Self::Bottle,
        Self::Skin,
    ];

    /// The text that names it.
    pub fn label(self) -> &'static str {
        t(match self {
            Self::Jersey => "locker.jersey",
            Self::Sleeves => "locker.sleeves",
            Self::Shorts => "locker.shorts",
            Self::Helmet => "locker.helmet",
            Self::Frame => "locker.frame",
            Self::Wheels => "locker.wheels",
            Self::Skin => "locker.skin",
            Self::Bottle => "locker.bottle",
        })
    }

    /// The colours it can have.
    pub fn palette(self) -> &'static [u32] {
        match self {
            Self::Skin => SKIN,
            _ => KIT,
        }
    }

    /// Its colour in a look.
    pub fn of(self, look: &mut Appearance) -> &mut Rgb {
        match self {
            Self::Jersey => &mut look.jersey,
            Self::Sleeves => &mut look.sleeves,
            Self::Shorts => &mut look.shorts,
            Self::Helmet => &mut look.helmet,
            Self::Frame => &mut look.frame,
            Self::Wheels => &mut look.wheels,
            Self::Skin => &mut look.skin,
            Self::Bottle => &mut look.bottle,
        }
    }
}

impl Menus {
    /// The country the rider says they are from, to be saved with the
    /// locker; none, they say none.
    pub fn choose_country(&mut self, code: Option<&str>) {
        self.country = code.filter(|c| is_country(c)).map(str::to_string);
    }

    /// Keeps the locker's choices: on this computer, and the colours with
    /// the account.
    pub fn save_locker(&mut self, config: &Config) {
        let _ = config.save();
        match config.token.clone() {
            Some(token) => {
                let server = self.server.clone();
                let profile = Profile {
                    appearance: Some(config.appearance.unwrap_or_default()),
                    ..Profile::default()
                };
                self.run(move || {
                    Reply::Profile(Client::new(&server).update_profile(&token, &profile))
                });
            }
            None => self.notice = Some(t("locker.saved_here").to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_country_is_one_of_the_list_or_none() {
        let mut m = Menus::default();
        m.choose_country(Some("FR"));
        assert_eq!(m.country.as_deref(), Some("FR"));
        m.choose_country(Some("XL"));
        assert_eq!(m.country, None);
        m.choose_country(Some("DE"));
        m.choose_country(None);
        assert_eq!(m.country, None);
    }

    #[test]
    fn every_part_has_its_colour_and_the_default_is_on_offer() {
        let defaults = Appearance::default();
        let mut look = defaults;
        for (n, part) in Part::ALL.iter().enumerate() {
            // The default can be picked again after trying another.
            let current = *part.of(&mut look);
            assert!(part.palette().contains(&current.0), "{}", part.label());
            // Each part is its own.
            *part.of(&mut look) = Rgb(n as u32);
        }
        let all = [
            look.jersey,
            look.sleeves,
            look.shorts,
            look.helmet,
            look.frame,
            look.wheels,
            look.bottle,
            look.skin,
        ];
        for (n, colour) in all.iter().enumerate() {
            assert_eq!(colour.0, n as u32);
        }
    }
}
