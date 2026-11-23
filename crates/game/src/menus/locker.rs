//! The Vestiaire: the colours of the rider, tried on at once (the
//! weight and the country are the profile's, `profile.rs`).

use rustine_net::api::Profile;
use rustine_net::appearance::{Appearance, Brakes, Pattern, Rgb};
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
    /// The jersey's second colour, its pattern's.
    Jersey2,
    Sleeves,
    Shorts,
    Gloves,
    Socks,
    Shoes,
    Helmet,
    Frame,
    Wheels,
    Skin,
    Bottle,
}

impl Part {
    pub const ALL: [Self; 12] = [
        Self::Jersey,
        Self::Jersey2,
        Self::Sleeves,
        Self::Shorts,
        Self::Gloves,
        Self::Socks,
        Self::Shoes,
        Self::Helmet,
        Self::Frame,
        Self::Wheels,
        Self::Bottle,
        Self::Skin,
    ];

    /// Whether it came with the kit of 0.63 (`news::KIT`).
    pub fn is_new_kit(self) -> bool {
        matches!(
            self,
            Self::Jersey2 | Self::Gloves | Self::Socks | Self::Shoes
        )
    }

    /// The text that names it.
    pub fn label(self) -> &'static str {
        t(match self {
            Self::Jersey => "locker.jersey",
            Self::Jersey2 => "locker.jersey2",
            Self::Gloves => "locker.gloves",
            Self::Socks => "locker.socks",
            Self::Shoes => "locker.shoes",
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
            Self::Jersey2 => &mut look.jersey2,
            Self::Gloves => &mut look.gloves,
            Self::Socks => &mut look.socks,
            Self::Shoes => &mut look.shoes,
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

/// The locker's pages, a tab each: what fits without scrolling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Group {
    #[default]
    Jersey,
    Kit,
    Bike,
}

impl Group {
    pub const ALL: [Self; 3] = [Self::Jersey, Self::Kit, Self::Bike];

    /// The text that names it.
    pub fn label(self) -> &'static str {
        t(match self {
            Self::Jersey => "locker.group_jersey",
            Self::Kit => "locker.group_kit",
            Self::Bike => "locker.group_bike",
        })
    }

    /// Its parts, in the order the page shows them (the jersey's pattern
    /// under its second colour, the brakes under the rims).
    pub fn parts(self) -> &'static [Part] {
        match self {
            Self::Jersey => &[Part::Jersey, Part::Jersey2, Part::Sleeves],
            Self::Kit => &[
                Part::Shorts,
                Part::Gloves,
                Part::Socks,
                Part::Shoes,
                Part::Helmet,
                Part::Skin,
            ],
            Self::Bike => &[Part::Frame, Part::Wheels, Part::Bottle],
        }
    }
}

/// What a jersey's pattern is called.
pub fn pattern_name(pattern: Pattern) -> &'static str {
    t(match pattern {
        Pattern::Band => "locker.pattern_band",
        Pattern::Hoops => "locker.pattern_hoops",
        Pattern::Stripes => "locker.pattern_stripes",
        Pattern::TwoTone => "locker.pattern_two_tone",
        Pattern::PolkaDots => "locker.pattern_polka_dots",
        Pattern::Plain | Pattern::Unknown => "locker.pattern_plain",
    })
}

/// What a bike's brakes are called.
pub fn brakes_name(brakes: Brakes) -> &'static str {
    t(match brakes {
        Brakes::Rim => "locker.brakes_rim",
        Brakes::Disc | Brakes::Unknown => "locker.brakes_disc",
    })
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
    fn every_part_is_on_one_page_of_the_locker() {
        for part in Part::ALL {
            let pages = Group::ALL
                .iter()
                .filter(|g| g.parts().contains(&part))
                .count();
            assert_eq!(pages, 1, "{part:?}");
        }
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
            look.jersey2,
            look.sleeves,
            look.shorts,
            look.gloves,
            look.socks,
            look.shoes,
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
