//! The rider's fitness (`Screen::Fitness`, from the profile, on a server
//! that says `fitness`; `rustine_net::fitness`): the year they were born
//! and their sex, their FTP and highest heart rate (typed, or taken from
//! what their rides or their age say), the zones they make, how the FTP
//! went, and the VO2max their best five minutes say; and, when a ride
//! ends, what their rides say has changed, over the page (`offered`),
//! for them to take, decline or leave for later. What the account says
//! of the FTP and the heart is kept on this computer too
//! (`Config::zones`): the HUD's colours, offline as well.

use rustine_net::api::{Profile, UserInfo};
use rustine_net::fitness::{Decline, Fitness, How, Kind, Mark, Offer, SetFitness};

use super::{Menus, Reply, Screen};
use crate::api::{ApiError, Client};
use crate::config::{Config, DEFAULT_WEIGHT_KG};
use crate::i18n::t;
use crate::zones::{self, Sex, Zones};

/// A value on the page, and where it comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Typed {
    pub value: u16,
    pub how: How,
    /// The ride that said it.
    pub ride: Option<i64>,
}

/// What the page holds.
#[derive(Debug, Default)]
pub struct Page {
    /// What the server said, last.
    pub got: Option<Fitness>,
    pub failed: bool,
    /// What is on the page, typed or taken: none, nothing said yet.
    pub ftp: Option<Typed>,
    pub max_heart: Option<Typed>,
    pub birth_year: Option<u16>,
    pub sex: Option<String>,
    /// What the rides say has changed, over the page.
    pub offered: Option<Offer>,
    /// What a test said, over the page, before anything else.
    pub tested: Option<crate::ftp_test::Outcome>,
    /// The offers shown this session: not again.
    shown: Vec<(Kind, u16)>,
    /// The page it was opened from, where it is not the profile: back
    /// goes there (the Training tab, where no FTP is known yet).
    pub from: Option<Screen>,
}

/// How the FTP went: each value taken, from 0 (left, the first; bottom,
/// the lowest) to 1, with the watts at the bottom and the top, and the
/// first and last days.
#[derive(Debug, Clone, PartialEq)]
pub struct FtpChart {
    pub points: Vec<(f32, f32)>,
    pub low_w: u16,
    pub high_w: u16,
    pub from: i64,
    pub to: i64,
}

impl FtpChart {
    /// Of the FTPs taken, the oldest first; none before the first.
    pub fn of(history: &[Mark], now: i64) -> Option<Self> {
        let ftps: Vec<&Mark> = history.iter().filter(|m| m.kind == Kind::Ftp).collect();
        let first = ftps.first()?;
        // Up to now: the last value holds still.
        let (from, to) = (first.at, now.max(first.at + 1));
        let low = ftps.iter().map(|m| m.value).min()?;
        let high = ftps.iter().map(|m| m.value).max()?;
        // Twenty watts at least, the values in the middle.
        let span = f32::from(high - low).max(20.0);
        let bottom = f32::from(low) - (span - f32::from(high - low)) / 2.0 - span * 0.15;
        let height = span * 1.3;
        let x = |at: i64| (at - from) as f32 / (to - from) as f32;
        let y = |w: u16| (f32::from(w) - bottom) / height;
        let mut points = Vec::new();
        for (k, mark) in ftps.iter().enumerate() {
            // Steps: a value holds until the next.
            if k > 0 {
                points.push((x(mark.at), y(ftps[k - 1].value)));
            }
            points.push((x(mark.at), y(mark.value)));
        }
        points.push((1.0, y(ftps.last()?.value)));
        Some(Self {
            points,
            low_w: (bottom.max(0.0)).round() as u16,
            high_w: (bottom + height).round() as u16,
            from,
            to,
        })
    }
}

/// What the account says of the zones.
pub fn zones_of(fitness: &Fitness) -> Zones {
    Zones {
        ftp_w: fitness.ftp.map(|m| m.value),
        max_heart_bpm: fitness.max_heart.map(|m| m.value),
    }
}

impl Menus {
    /// Whether the server keeps riders' fitness.
    pub fn takes_fitness(&self) -> bool {
        self.user.is_some() && self.server_info.as_ref().is_some_and(|i| i.fitness)
    }

    /// Asks the server for the rider's fitness; `after_ride`: a ride just
    /// reached it, and what it offers is shown.
    pub fn fetch_fitness(&mut self, token: String, after_ride: bool) {
        if !self.takes_fitness() {
            return;
        }
        let server = self.server.clone();
        self.run_quietly(move || Reply::Fitness(Client::new(&server).fitness(&token), after_ride));
    }

    /// What the server said of the rider's fitness.
    pub(super) fn fitness_came(
        &mut self,
        answer: Result<Fitness, ApiError>,
        after_ride: bool,
        config: &mut Config,
    ) {
        let fitness = match answer {
            Ok(fitness) => fitness,
            Err(e) => {
                tracing::warn!("fitness: {}", e.message());
                self.fitness.failed = self.fitness.got.is_none();
                return;
            }
        };
        keep_zones(config, &fitness);
        // A test's word goes first, and says what the same ride would.
        if after_ride && self.fitness.offered.is_none() && self.fitness.tested.is_none() {
            let shown = &self.fitness.shown;
            self.fitness.offered = fitness
                .offers
                .iter()
                .find(|o| !shown.contains(&(o.kind, o.value)))
                .copied();
            if let Some(offer) = self.fitness.offered {
                self.fitness.shown.push((offer.kind, offer.value));
            }
        }
        if self.screen != Screen::Fitness || self.fitness.got.is_none() {
            self.fitness.ftp = fitness.ftp.map(typed);
            self.fitness.max_heart = fitness.max_heart.map(typed);
        }
        self.fitness.got = Some(fitness);
        self.fitness.failed = false;
    }

    /// Opens the page, as the account says it now, and asks again.
    pub fn open_fitness(&mut self, token: Option<String>) {
        let page = &mut self.fitness;
        if let Some(fitness) = &page.got {
            page.ftp = fitness.ftp.map(typed);
            page.max_heart = fitness.max_heart.map(typed);
        }
        if let Some(user) = &self.user {
            page.birth_year = user.birth_year;
            page.sex = user.sex.clone();
        }
        self.error = None;
        self.notice = None;
        self.fitness.from = (self.screen == Screen::Training).then_some(Screen::Training);
        self.screen = Screen::Fitness;
        if let Some(token) = token {
            self.fetch_fitness(token, false);
        }
    }

    /// An FTP typed; 0, none.
    pub fn type_ftp(&mut self, watts: u16) {
        if self.fitness.ftp.map_or(0, |f| f.value) != watts {
            self.fitness.ftp = (watts > 0).then(|| entered(watts));
        }
    }

    /// A highest heart rate typed; 0, none.
    pub fn type_max_heart(&mut self, bpm: u16) {
        if self.fitness.max_heart.map_or(0, |f| f.value) != bpm {
            self.fitness.max_heart = (bpm > 0).then(|| entered(bpm));
        }
    }

    /// What the rides of 90 days say of the FTP, onto the page.
    pub fn ftp_from_rides(&mut self) {
        let estimate = self.fitness.got.as_ref().and_then(|f| f.ftp_estimate);
        if let Some(e) = estimate {
            self.fitness.ftp = Some(Typed {
                value: e.value,
                how: How::Rides,
                ride: Some(e.ride),
            });
        }
    }

    /// What the rides of 90 days say of the highest heart rate.
    pub fn heart_from_rides(&mut self) {
        let estimate = self.fitness.got.as_ref().and_then(|f| f.heart_estimate);
        if let Some(e) = estimate {
            self.fitness.max_heart = Some(Typed {
                value: e.value,
                how: How::Rides,
                ride: Some(e.ride),
            });
        }
    }

    /// What the age said on the page says of the highest heart rate.
    pub fn heart_from_age(&mut self, now: i64) {
        if let Some(bpm) = self.heart_by_age(now) {
            self.fitness.max_heart = Some(Typed {
                value: bpm,
                how: How::Age,
                ride: None,
            });
        }
    }

    /// The highest heart rate the year of birth on the page says.
    pub fn heart_by_age(&self, now: i64) -> Option<u16> {
        let year = self.fitness.birth_year.filter(|y| *y > 0)?;
        Some(zones::max_heart_by_age(zones::age(
            year,
            zones::year_of(now),
        )))
    }

    /// Keeps what the page says: the year and the sex with the profile,
    /// the FTP and the heart where they changed, each with where it came
    /// from.
    pub fn save_fitness(&mut self, config: &Config) {
        let Some(token) = config.token.clone() else {
            return;
        };
        let page = &self.fitness;
        let got = page.got.as_ref();
        let changed = |typed: Option<Typed>, held: Option<Mark>| {
            typed.filter(|t| held.map(|h| h.value) != Some(t.value))
        };
        let ftp = changed(page.ftp, got.and_then(|f| f.ftp));
        let heart = changed(page.max_heart, got.and_then(|f| f.max_heart));
        let profile = Profile {
            birth_year: Some(page.birth_year.unwrap_or(0)),
            sex: Some(page.sex.clone().unwrap_or_default()),
            ..Profile::default()
        };
        let server = self.server.clone();
        self.run(move || {
            let client = Client::new(&server);
            let saved = (|| {
                let user = client.update_profile(&token, &profile)?;
                let mut fitness = None;
                if let Some(ftp) = ftp {
                    let set = SetFitness {
                        ftp_w: Some(ftp.value),
                        how: ftp.how,
                        ride: ftp.ride,
                        ..SetFitness::default()
                    };
                    fitness = Some(client.set_fitness(&token, &set)?);
                }
                if let Some(heart) = heart {
                    let set = SetFitness {
                        max_heart_bpm: Some(heart.value),
                        how: heart.how,
                        ride: heart.ride,
                        ..SetFitness::default()
                    };
                    fitness = Some(client.set_fitness(&token, &set)?);
                }
                let fitness = match fitness {
                    Some(fitness) => fitness,
                    None => client.fitness(&token)?,
                };
                Ok((user, fitness))
            })();
            Reply::FitnessSaved(saved)
        });
    }

    /// What the server said once the page was kept.
    pub(super) fn fitness_saved(
        &mut self,
        answer: Result<(UserInfo, Fitness), ApiError>,
        config: &mut Config,
    ) {
        match answer {
            Ok((user, fitness)) => {
                keep_zones(config, &fitness);
                self.fitness.ftp = fitness.ftp.map(typed);
                self.fitness.max_heart = fitness.max_heart.map(typed);
                self.fitness.birth_year = user.birth_year;
                self.fitness.sex = user.sex.clone();
                self.fitness.got = Some(fitness);
                self.user = Some(user);
                self.notice = Some(t("fitness.saved").to_string());
            }
            Err(e) => self.error = Some(e.message()),
        }
    }

    /// The rider takes what is offered over the page.
    pub fn take_offer(&mut self, token: Option<String>) {
        let (Some(offer), Some(token)) = (self.fitness.offered, token) else {
            return;
        };
        let set = SetFitness {
            ftp_w: (offer.kind == Kind::Ftp).then_some(offer.value),
            max_heart_bpm: (offer.kind == Kind::MaxHeart).then_some(offer.value),
            how: How::Rides,
            ride: Some(offer.ride),
        };
        let server = self.server.clone();
        self.fitness.offered = None;
        self.run(move || Reply::Fitness(Client::new(&server).set_fitness(&token, &set), false));
    }

    /// The rider says no to what is offered: it comes again only later,
    /// or further.
    pub fn decline_offer(&mut self, token: Option<String>) {
        let (Some(offer), Some(token)) = (self.fitness.offered.take(), token) else {
            return;
        };
        let decline = Decline {
            kind: offer.kind,
            value: offer.value,
        };
        let server = self.server.clone();
        self.run_quietly(move || {
            Reply::Declined(Client::new(&server).decline_fitness(&token, &decline))
        });
    }

    /// What is offered goes, for now (Escape, or B): the page shows it
    /// still.
    pub fn put_off_offer(&mut self) {
        self.fitness.offered = None;
    }

    /// A test was ridden to its end, and kept: what it says is offered, on
    /// a server that keeps it; what the same ride says, not again.
    pub fn test_done(&mut self, outcome: crate::ftp_test::Outcome) {
        if !self.takes_fitness() || !outcome.real {
            return;
        }
        self.fitness.tested = Some(outcome);
        self.fitness.shown.push((Kind::Ftp, outcome.ftp_w));
    }

    /// The rider keeps what the test said.
    pub fn take_test(&mut self, token: Option<String>) {
        let (Some(outcome), Some(token)) = (self.fitness.tested.take(), token) else {
            return;
        };
        let set = SetFitness {
            ftp_w: Some(outcome.ftp_w),
            how: How::Test,
            ..SetFitness::default()
        };
        let server = self.server.clone();
        self.run(move || Reply::Fitness(Client::new(&server).set_fitness(&token, &set), false));
    }

    /// What the test said goes (Escape, B, or no).
    pub fn put_off_test(&mut self) {
        self.fitness.tested = None;
    }

    /// The VO2max the best five minutes of 90 days say, mL/kg/min, for the
    /// weight kept on this computer.
    pub fn vo2max(&self, weight_kg: Option<f32>) -> Option<f32> {
        let curve = &self.fitness.got.as_ref()?.curve;
        let p5 = curve.iter().find(|b| b.s == 300)?;
        Some(zones::vo2max(p5.w, weight_kg.unwrap_or(DEFAULT_WEIGHT_KG)))
    }

    /// The middle VO2max of riders of the age and sex on the page.
    pub fn median_vo2max(&self, now: i64) -> Option<f32> {
        let year = self.fitness.birth_year.filter(|y| *y > 0)?;
        let sex = Sex::of(self.fitness.sex.as_deref())?;
        Some(zones::median_vo2max(
            zones::age(year, zones::year_of(now)),
            sex,
        ))
    }

    /// What share of riders of the age and sex on the page have a lower
    /// VO2max than this one, in percent (about).
    pub fn vo2max_rank(&self, vo2: f32, now: i64) -> Option<u8> {
        let year = self.fitness.birth_year.filter(|y| *y > 0)?;
        let sex = Sex::of(self.fitness.sex.as_deref())?;
        Some(zones::vo2max_rank(
            vo2,
            zones::age(year, zones::year_of(now)),
            sex,
        ))
    }

    /// The zones the page's values make.
    pub fn page_zones(&self) -> Zones {
        Zones {
            ftp_w: self.fitness.ftp.map(|f| f.value),
            max_heart_bpm: self.fitness.max_heart.map(|f| f.value),
        }
    }
}

fn typed(mark: Mark) -> Typed {
    Typed {
        value: mark.value,
        how: mark.how,
        ride: mark.ride,
    }
}

fn entered(value: u16) -> Typed {
    Typed {
        value,
        how: How::Entered,
        ride: None,
    }
}

/// What the account says of the zones, kept on this computer.
fn keep_zones(config: &mut Config, fitness: &Fitness) {
    let zones = zones_of(fitness);
    if config.zones != zones {
        config.zones = zones;
        let _ = config.save();
    }
}

#[cfg(test)]
mod tests {
    use rustine_net::api::ServerInfo;
    use rustine_net::fitness::Estimate;

    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn menus() -> Menus {
        let user: UserInfo = serde_json::from_str(
            r#"{"username":"lea","display_name":"Léa","is_admin":false,"birth_year":1985,"sex":"female"}"#,
        )
        .unwrap();
        let info: ServerInfo =
            serde_json::from_str(r#"{"name":"R","version":"0","initialized":true,"fitness":true}"#)
                .unwrap();
        Menus {
            user: Some(user),
            server_info: Some(info),
            screen: Screen::Menu,
            ..Menus::default()
        }
    }

    fn mark(kind: Kind, value: u16, at: i64) -> Mark {
        Mark {
            kind,
            value,
            at,
            how: How::Entered,
            ride: None,
        }
    }

    fn offer(kind: Kind, value: u16, was: u16) -> Offer {
        Offer {
            kind,
            value,
            was,
            ride: 7,
            at: NOW,
            effort: None,
        }
    }

    #[test]
    fn a_ride_that_reached_the_server_shows_what_it_offers_once() {
        let mut m = menus();
        let mut config = Config::default();
        let fitness = Fitness {
            ftp: Some(mark(Kind::Ftp, 250, NOW - 86_400)),
            offers: vec![offer(Kind::Ftp, 266, 250), offer(Kind::MaxHeart, 186, 182)],
            ..Fitness::default()
        };
        // At the start of a session, nothing is shown, but the HUD's
        // zones are kept.
        m.fitness_came(Ok(fitness.clone()), false, &mut config);
        assert_eq!(m.fitness.offered, None);
        assert_eq!(config.zones.ftp_w, Some(250));
        // After a ride: the first, then (once it went) the next.
        m.fitness_came(Ok(fitness.clone()), true, &mut config);
        assert_eq!(m.fitness.offered.map(|o| o.value), Some(266));
        m.put_off_offer();
        m.fitness_came(Ok(fitness.clone()), true, &mut config);
        assert_eq!(m.fitness.offered.map(|o| o.value), Some(186));
        m.put_off_offer();
        m.fitness_came(Ok(fitness), true, &mut config);
        assert_eq!(m.fitness.offered, None);
    }

    #[test]
    fn a_test_ridden_goes_first_and_its_ride_offers_nothing_more() {
        let mut m = menus();
        let mut config = Config::default();
        let outcome = crate::ftp_test::Outcome {
            ftp_w: 266,
            mean_w: 280,
            real: true,
            ramp: false,
        };
        m.test_done(outcome);
        assert_eq!(m.fitness.tested, Some(outcome));
        let fitness = Fitness {
            ftp: Some(mark(Kind::Ftp, 250, NOW - 86_400)),
            offers: vec![offer(Kind::Ftp, 266, 250)],
            ..Fitness::default()
        };
        m.fitness_came(Ok(fitness.clone()), true, &mut config);
        assert_eq!(m.fitness.offered, None);
        m.put_off_test();
        m.fitness_came(Ok(fitness), true, &mut config);
        assert_eq!(m.fitness.offered, None);
        // Power made up says nothing.
        m.test_done(crate::ftp_test::Outcome {
            real: false,
            ramp: false,
            ..outcome
        });
        assert_eq!(m.fitness.tested, None);
    }

    #[test]
    fn opened_from_the_training_tab_it_goes_back_there() {
        let mut m = menus();
        // From the Training tab, where no FTP is known yet: back there.
        m.screen = Screen::Training;
        m.open_fitness(None);
        assert_eq!(m.screen, Screen::Fitness);
        m.back(false);
        assert_eq!(m.screen, Screen::Training);
        // From the profile, as ever: back to it.
        m.screen = Screen::Profile;
        m.open_fitness(None);
        m.back(false);
        assert_eq!(m.screen, Screen::Profile);
    }

    #[test]
    fn the_page_takes_what_rides_and_age_say() {
        let mut m = menus();
        let mut config = Config::default();
        let fitness = Fitness {
            ftp: Some(mark(Kind::Ftp, 250, NOW - 86_400)),
            ftp_estimate: Some(Estimate {
                value: 262,
                at: NOW,
                ride: 3,
                effort: None,
            }),
            ..Fitness::default()
        };
        m.fitness_came(Ok(fitness), false, &mut config);
        m.open_fitness(None);
        assert_eq!(m.screen, Screen::Fitness);
        assert_eq!(m.fitness.birth_year, Some(1985));
        assert_eq!(
            m.fitness.ftp.map(|f| (f.value, f.how)),
            Some((250, How::Entered))
        );
        m.ftp_from_rides();
        assert_eq!(
            m.fitness.ftp,
            Some(Typed {
                value: 262,
                how: How::Rides,
                ride: Some(3)
            })
        );
        // Typed again, it is the rider's word.
        m.type_ftp(255);
        assert_eq!(m.fitness.ftp.map(|f| f.how), Some(How::Entered));
        // Born in 1985, 42 in 2027: 208 - 29.4.
        m.heart_from_age(NOW);
        assert_eq!(
            m.fitness.max_heart.map(|f| (f.value, f.how)),
            Some((179, How::Age))
        );
        assert_eq!(m.page_zones().max_heart_bpm, Some(179));
        let median = m.median_vo2max(NOW).unwrap();
        assert!((median - 25.492).abs() < 0.01, "{median}");
    }

    #[test]
    fn the_ftp_goes_in_steps_up_to_now() {
        let history = [
            mark(Kind::Ftp, 240, NOW - 100),
            mark(Kind::MaxHeart, 180, NOW - 90),
            mark(Kind::Ftp, 260, NOW - 50),
        ];
        let chart = FtpChart::of(&history, NOW).unwrap();
        let xs: Vec<f32> = chart.points.iter().map(|p| p.0).collect();
        assert_eq!(xs, [0.0, 0.5, 0.5, 1.0]);
        let ys: Vec<f32> = chart.points.iter().map(|p| p.1).collect();
        assert_eq!(ys[0], ys[1]);
        assert!(ys[2] > ys[1] && ys[3] == ys[2]);
        assert!(chart.low_w < 240 && chart.high_w > 260);
        assert_eq!(FtpChart::of(&history[1..2], NOW), None);
    }
}
