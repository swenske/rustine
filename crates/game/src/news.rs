//! What is new to a player: an option a release brought, marked "new"
//! where it is ([`NEWS`]) until the player has left the screen it is on
//! (the page of it, for one on a page of the settings).
//! A first start has nothing new (everything is); a configuration written
//! by an older game has what came since.

use crate::config::Config;
use crate::menus::Screen;
use crate::menus::settings::Tab;

/// Something new: its name in the configuration, the screen it is on,
/// and the page of the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct New {
    pub key: &'static str,
    pub screen: Screen,
    pub tab: Option<Tab>,
}

/// The country a rider says they are from (0.37), on the profile since
/// 0.50.
pub const COUNTRY: New = New {
    key: "country",
    screen: Screen::Profile,
    tab: None,
};
/// The Community tab (0.37).
pub const COMMUNITY: New = New {
    key: "community",
    screen: Screen::People,
    tab: None,
};
/// Whether the Ride's paddles brake, on the trainer's page (0.45).
pub const BRAKES: New = New {
    key: "brakes",
    screen: Screen::Settings,
    tab: Some(Tab::Trainer),
};

/// The routes' best times and stars, and the community's routes, on the
/// choice of a road (0.49).
pub const ROUTE_BOARDS: New = New {
    key: "route_boards",
    screen: Screen::Routes,
    tab: None,
};

/// What the game may tell the server, on the settings' Privacy page
/// (0.49): to be chosen by who had an account before.
pub const TELEMETRY: New = New {
    key: "telemetry",
    screen: Screen::Settings,
    tab: Some(Tab::Privacy),
};

/// The frames a second shown in a corner, on the video page (0.52).
pub const FPS: New = New {
    key: "fps",
    screen: Screen::Settings,
    tab: Some(Tab::Video),
};

/// The graphics card to draw with, on the video page of a computer that
/// has two (0.52).
pub const GPU: New = New {
    key: "gpu",
    screen: Screen::Settings,
    tab: Some(Tab::Video),
};

/// The rider's FTP and highest heart rate, their zones and the test, on
/// their profile's fitness page (0.53).
pub const FITNESS: New = New {
    key: "fitness",
    screen: Screen::Fitness,
    tab: None,
};

/// The colour of the bottle the rider drinks from, in the locker (0.57).
pub const BOTTLE: New = New {
    key: "bottle",
    screen: Screen::Locker,
    tab: None,
};

/// The sound, and its page of the settings (0.61).
pub const SOUND: New = New {
    key: "sound",
    screen: Screen::Settings,
    tab: Some(Tab::Sound),
};

/// The locker's new kit: gloves, socks, shoes, the jersey's pattern and
/// the brakes (0.63).
pub const KIT: New = New {
    key: "kit",
    screen: Screen::Locker,
    tab: None,
};

/// The pacers to ride with, on the choice of a road, and the ghosts of
/// the best times (0.64).
pub const COMPANY: New = New {
    key: "company",
    screen: Screen::Routes,
    tab: None,
};

/// The technical details under the frames a second, on the video page
/// (0.73).
pub const DETAILS: New = New {
    key: "details",
    screen: Screen::Settings,
    tab: Some(Tab::Video),
};

/// The warm-up's laps kept as a ride of their own, under the warm-up on
/// the choice of a road (0.73).
pub const WARM_UP_RIDE: New = New {
    key: "warm_up_ride",
    screen: Screen::Routes,
    tab: None,
};

/// The sessions to ride, their tab (0.76).
pub const TRAINING: New = New {
    key: "training",
    screen: Screen::Training,
    tab: None,
};

/// The HUD's page of the settings: what it shows, where and how (0.76).
pub const HUD: New = New {
    key: "hud",
    screen: Screen::Settings,
    tab: Some(Tab::Hud),
};

/// How many pixels the world is drawn with, on the video page (0.78).
pub const RENDER_SCALE: New = New {
    key: "render_scale",
    screen: Screen::Settings,
    tab: Some(Tab::Video),
};

/// The water mirroring what stands around it, on the video page (0.79).
pub const REFLECTIONS: New = New {
    key: "reflections",
    screen: Screen::Settings,
    tab: Some(Tab::Video),
};

/// The rain and the snow as drops and flakes of their own, on the video
/// page (0.79).
pub const FALLING: New = New {
    key: "falling",
    screen: Screen::Settings,
    tab: Some(Tab::Video),
};

/// The wind in the trees, on the video page (0.79).
pub const WIND: New = New {
    key: "wind",
    screen: Screen::Settings,
    tab: Some(Tab::Video),
};

/// What walls, roofs and roads are made of, on the video page (0.103).
pub const MATERIALS: New = New {
    key: "materials",
    screen: Screen::Settings,
    tab: Some(Tab::Video),
};

/// What to draw with, Vulkan or Direct3D 12, on the video page (0.80):
/// on Windows only.
pub const DRIVER: New = New {
    key: "driver",
    screen: Screen::Settings,
    tab: Some(Tab::Video),
};

/// The screen the game opens on, on the video page (0.80): on a computer
/// that has several.
pub const MONITOR: New = New {
    key: "monitor",
    screen: Screen::Settings,
    tab: Some(Tab::Video),
};

/// The picture handed to a screen in its high dynamic range, on the
/// video page (0.81): where a screen shows it.
pub const HDR: New = New {
    key: "hdr",
    screen: Screen::Settings,
    tab: Some(Tab::Video),
};

/// What the rider rides with besides the trainer (controllers, a heart
/// rate monitor), on the trainer's page (0.81): what the sign of the
/// devices misses.
pub const EQUIPMENT: New = New {
    key: "equipment",
    screen: Screen::Settings,
    tab: Some(Tab::Trainer),
};

/// Whether a trainer that speaks Zwift's protocol is driven with it and
/// its virtual gears, on the trainer's page (0.83).
pub const VIRTUAL_GEARS: New = New {
    key: "virtual_gears",
    screen: Screen::Settings,
    tab: Some(Tab::Trainer),
};

/// The server's virtual riders, ticked or not, on the choice of a road
/// (0.90).
pub const VIRTUAL_RIDERS: New = New {
    key: "virtual_riders",
    screen: Screen::Routes,
    tab: None,
};

/// The code a rider asks for before anyone rides as them on this
/// computer, on their profile (0.93): where several ride.
pub const PIN: New = New {
    key: "pin",
    screen: Screen::Profile,
    tab: None,
};

/// What the window's cross does, and the start with the computer, on the
/// settings' General page (0.93): where the game has an icon in the
/// notification area.
pub const TRAY: New = New {
    key: "tray",
    screen: Screen::Settings,
    tab: Some(Tab::General),
};

/// How far ahead the trainer is asked the road, and the measure of its
/// delay, on the trainer's page (0.94).
pub const ANTICIPATION: New = New {
    key: "anticipation",
    screen: Screen::Settings,
    tab: Some(Tab::Trainer),
};

/// What a computer has now of what not every computer has: said by the
/// game shell as it looks ([`Config::here`]), never kept. What is not
/// here is new to nobody, and stays to be seen the day it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Here {
    /// Several screens: one to choose.
    pub screens: bool,
    /// A screen that can be handed the picture in its high dynamic
    /// range, now.
    pub hdr: bool,
    /// Several riders this computer remembers (`crate::riders`): said by
    /// the menus.
    pub riders: bool,
    /// An icon of the game in the notification area.
    pub tray: bool,
}

/// What is new, the latest last. One leaves the list a release or two
/// after it came: by then, who updates has seen it.
pub const NEWS: [New; 30] = [
    COUNTRY,
    COMMUNITY,
    BRAKES,
    ROUTE_BOARDS,
    TELEMETRY,
    FPS,
    GPU,
    FITNESS,
    BOTTLE,
    SOUND,
    KIT,
    COMPANY,
    DETAILS,
    WARM_UP_RIDE,
    TRAINING,
    HUD,
    RENDER_SCALE,
    REFLECTIONS,
    FALLING,
    WIND,
    MATERIALS,
    DRIVER,
    MONITOR,
    HDR,
    EQUIPMENT,
    VIRTUAL_GEARS,
    VIRTUAL_RIDERS,
    PIN,
    TRAY,
    ANTICIPATION,
];

/// Whether something is not to be seen here: on this system, which never
/// has such a choice, or on this computer as it is now. It is new to
/// nobody then, marks no tab, and is not seen by who leaves its page.
fn not_here(config: &Config, new: New) -> bool {
    (new == DRIVER && crate::gpu::Driver::offered().len() < 2)
        || (new == MONITOR && !config.here.screens)
        || (new == HDR && !config.here.hdr)
        || (new == PIN && !config.here.riders)
        || (new == TRAY && !config.here.tray)
}

/// Whether the player has not seen it yet.
pub fn is_new(config: &Config, new: New) -> bool {
    !not_here(config, new) && !config.seen_news.iter().any(|seen| seen == new.key)
}

/// Whether a screen holds something the player has not seen yet.
pub fn on(config: &Config, screen: Screen) -> bool {
    NEWS.iter()
        .any(|new| new.screen == screen && is_new(config, *new))
}

/// Whether a screen holds something the player has not seen yet, but
/// for what is on a page that is not there (`absent`).
pub fn on_but(config: &Config, screen: Screen, absent: &[Tab]) -> bool {
    NEWS.iter().any(|new| {
        new.screen == screen
            && is_new(config, *new)
            && new.tab.is_none_or(|tab| !absent.contains(&tab))
    })
}

/// Whether a page of the settings does.
pub fn on_page(config: &Config, tab: Tab) -> bool {
    NEWS.iter()
        .any(|new| new.tab == Some(tab) && is_new(config, *new))
}

/// The player leaves `screen` (on that page of the settings): what is new
/// there is seen. Whether that changed the configuration.
pub fn seen_on(config: &mut Config, screen: Screen, tab: Option<Tab>) -> bool {
    let mut changed = false;
    for new in NEWS
        .iter()
        .filter(|new| new.screen == screen && (new.tab.is_none() || new.tab == tab))
    {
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
        assert!(is_new(&config, COUNTRY) && on(&config, Screen::Profile));
        assert!(on(&config, Screen::People) && !on(&config, Screen::Menu));
        // The profile is left: its news are seen, the others still new.
        assert!(seen_on(&mut config, Screen::Profile, None));
        assert!(!is_new(&config, COUNTRY) && is_new(&config, COMMUNITY));
        assert!(!seen_on(&mut config, Screen::Profile, None));
        // The brakes are new on the settings and their trainer's page;
        // leaving another page (the video's, whose frames counted it
        // sees) leaves them new, leaving that one sees them.
        assert!(on(&config, Screen::Settings) && on_page(&config, Tab::Trainer));
        assert!(on_page(&config, Tab::Video));
        assert!(seen_on(&mut config, Screen::Settings, Some(Tab::Video)));
        assert!(!on_page(&config, Tab::Video) && !is_new(&config, FPS) && !is_new(&config, GPU));
        assert!(is_new(&config, BRAKES));
        assert!(seen_on(&mut config, Screen::Settings, Some(Tab::Trainer)));
        assert!(!on_page(&config, Tab::Trainer));
        // The sound, on its own page.
        assert!(on_page(&config, Tab::Sound));
        assert!(seen_on(&mut config, Screen::Settings, Some(Tab::Sound)));
        assert!(!on_page(&config, Tab::Sound));
        // The HUD, on its own page too.
        assert!(on_page(&config, Tab::Hud));
        assert!(seen_on(&mut config, Screen::Settings, Some(Tab::Hud)));
        assert!(!on_page(&config, Tab::Hud));
        // What the game may tell is still new there, unless the server
        // has no such page; seen, nothing is.
        assert!(on(&config, Screen::Settings) && on_page(&config, Tab::Privacy));
        assert!(!on_but(&config, Screen::Settings, &[Tab::Privacy]));
        assert!(seen_on(&mut config, Screen::Settings, Some(Tab::Privacy)));
        assert!(!on(&config, Screen::Settings));
        // Kept with the rest.
        let again: Config = serde_json::from_str(&serde_json::to_string(&config).unwrap()).unwrap();
        assert!(!is_new(&again, COUNTRY));
        // A first start has nothing new.
        let first = Config::first_start();
        assert!(NEWS.iter().all(|new| !is_new(&first, *new)));
        // What a system never offers (another way to draw than Vulkan,
        // off Windows) is new to nobody there: no dot for nothing to see.
        let mut old: Config = serde_json::from_str(r#"{"language":"fr"}"#).unwrap();
        assert_eq!(
            is_new(&old, DRIVER),
            crate::gpu::Driver::offered().len() > 1
        );
        // Nor is what this computer lacks for now: the choice of a
        // screen, with one screen. Leaving the page does not see it.
        assert!(!is_new(&old, MONITOR));
        seen_on(&mut old, Screen::Settings, Some(Tab::Video));
        assert!(!on_page(&old, Tab::Video));
        // A second screen is plugged in: there it is, new, until its
        // page is left.
        old.here.screens = true;
        assert!(is_new(&old, MONITOR) && on_page(&old, Tab::Video));
        assert!(seen_on(&mut old, Screen::Settings, Some(Tab::Video)));
        assert!(!is_new(&old, MONITOR) && !on_page(&old, Tab::Video));
        // The same of a screen's high dynamic range: new once a screen
        // shows it, not before.
        assert!(!is_new(&old, HDR));
        old.here.hdr = true;
        assert!(is_new(&old, HDR) && on_page(&old, Tab::Video));
        old.here.hdr = false;
        assert!(!seen_on(&mut old, Screen::Settings, Some(Tab::Video)));
        old.here.hdr = true;
        assert!(seen_on(&mut old, Screen::Settings, Some(Tab::Video)));
        assert!(!is_new(&old, HDR));
        // A code to ride as oneself: new once several ride here.
        assert!(!is_new(&old, PIN));
        old.here.riders = true;
        assert!(is_new(&old, PIN) && on(&old, Screen::Profile));
        // What the cross does: where the game has an icon.
        assert!(!is_new(&old, TRAY));
        old.here.tray = true;
        assert!(is_new(&old, TRAY) && on_page(&old, Tab::General));
        // What a computer has is never kept with its settings.
        assert!(!serde_json::to_string(&old).unwrap().contains("here"));
    }
}
