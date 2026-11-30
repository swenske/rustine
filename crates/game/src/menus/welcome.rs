//! A first start's way round what matters, once an account is logged in
//! (`Screen::Welcome`): what the rider rides with besides the trainer,
//! what the trainer does, the rider (their weight, the year they were
//! born, their sex, FTP and highest heart rate), Strava where the server
//! links it, the picture, then the Vestiaire. A step at a time, each
//! changing the settings at once as their own pages do (what the account
//! keeps of the rider goes to it as the step is left);
//! "Passer" leaves it for good. Offered once (`Config::welcome`): never
//! to a file of an older game, whose player knows their way.

use rustine_net::api::{Profile, UserInfo};
use rustine_net::fitness::{Fitness, SetFitness};

use super::{Menus, Reply, Screen};
use crate::api::{ApiError, Client};
use crate::config::Config;

/// A step of the way round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Step {
    /// Zwift's controllers, a heart rate monitor: what the sign of the
    /// devices misses.
    #[default]
    Equipment,
    /// The trainer follows the road, and how much of its grade.
    Trainer,
    /// The rider's weight, and on a server that keeps them, their FTP
    /// and highest heart rate: what each does, none needed.
    Rider,
    /// Rides sent on to Strava, on a server that links it.
    Strava,
    /// The light mode, the whole screen.
    Picture,
    /// On to the Vestiaire, the rider's colours.
    Locker,
}

/// Where the way round stands.
#[derive(Debug, Default)]
pub struct Welcome {
    pub step: Step,
    /// Whether the rider's step took the year and the sex the account
    /// says.
    seeded: bool,
}

impl Menus {
    /// The steps this account goes through: Strava only on a server that
    /// keeps rides and links it.
    pub fn welcome_steps(&self) -> Vec<Step> {
        let strava =
            self.keeps_rides() && self.server_info.as_ref().is_some_and(|info| info.strava);
        [
            Step::Equipment,
            Step::Trainer,
            Step::Rider,
            Step::Strava,
            Step::Picture,
            Step::Locker,
        ]
        .into_iter()
        .filter(|step| *step != Step::Strava || strava)
        .collect()
    }

    /// Which step is up, from 1, and of how many.
    pub fn welcome_place(&self) -> (usize, usize) {
        let steps = self.welcome_steps();
        let at = steps
            .iter()
            .position(|step| *step == self.welcome.step)
            .unwrap_or(0);
        (at + 1, steps.len())
    }

    /// Every frame: the way round comes up once the menu is, on a first
    /// start, for an account that has nothing else to go through first.
    pub(super) fn welcome_screen(&mut self, config: &Config) {
        if self.screen == Screen::Menu
            && config.welcome
            && self.user.is_some()
            && self.enrol.is_none()
            && self.feedback.form.is_none()
        {
            self.error = None;
            self.screen = Screen::Welcome;
            self.arrive_at_step(config);
        }
    }

    /// What a step needs once it is up: Strava's, what the server says of
    /// the link; the rider's, what the account says of the FTP and the
    /// heart already, and the year they were born and their sex as it
    /// says them (once: what was chosen stays when coming back).
    fn arrive_at_step(&mut self, config: &Config) {
        self.settings.linking = false;
        self.error = None;
        if self.welcome.step == Step::Rider
            && !self.welcome.seeded
            && let Some(user) = &self.user
        {
            self.fitness.birth_year = user.birth_year;
            self.fitness.sex = user.sex.clone();
            self.welcome.seeded = true;
        }
        let Some(token) = config.token.clone() else {
            return;
        };
        match self.welcome.step {
            Step::Strava if self.settings.connections.is_none() => self.fetch_connections(token),
            Step::Rider if self.fitness.got.is_none() => self.fetch_fitness(token, false),
            _ => {}
        }
    }

    /// What the rider's step chose, to the account where it changed (not
    /// a word otherwise): the year they were born and their sex with the
    /// profile, the FTP and the highest heart rate each as it came (typed,
    /// or the heart from the age). What it then says is kept as the
    /// fitness page's.
    fn keep_welcome_fitness(&mut self, config: &Config) {
        let Some(token) = config.token.clone().filter(|_| self.takes_fitness()) else {
            return;
        };
        let page = &self.fitness;
        let user = self.user.as_ref();
        let profile = (user.map(|u| (u.birth_year, u.sex.clone()))
            != Some((page.birth_year, page.sex.clone())))
        .then(|| Profile {
            birth_year: Some(page.birth_year.unwrap_or(0)),
            sex: Some(page.sex.clone().unwrap_or_default()),
            ..Profile::default()
        });
        let got = page.got.as_ref();
        let changed = |typed: Option<super::fitness::Typed>, held: Option<u16>| {
            typed.filter(|t| held != Some(t.value))
        };
        let ftp = changed(page.ftp, got.and_then(|f| f.ftp.map(|m| m.value)));
        let heart = changed(
            page.max_heart,
            got.and_then(|f| f.max_heart.map(|m| m.value)),
        );
        let sets: Vec<SetFitness> = [
            ftp.map(|t| SetFitness {
                ftp_w: Some(t.value),
                how: t.how,
                ride: t.ride,
                ..SetFitness::default()
            }),
            heart.map(|t| SetFitness {
                max_heart_bpm: Some(t.value),
                how: t.how,
                ride: t.ride,
                ..SetFitness::default()
            }),
        ]
        .into_iter()
        .flatten()
        .collect();
        if profile.is_none() && sets.is_empty() {
            return;
        }
        let server = self.server.clone();
        self.run_quietly(move || {
            let client = Client::new(&server);
            let kept = (|| {
                let user = profile
                    .map(|profile| client.update_profile(&token, &profile))
                    .transpose()?;
                let mut fitness = None;
                for set in &sets {
                    fitness = Some(client.set_fitness(&token, set)?);
                }
                Ok((user, fitness))
            })();
            Reply::WelcomeKept(kept)
        });
    }

    /// What the account says once the rider's step was kept.
    pub(super) fn welcome_kept(
        &mut self,
        answer: Result<(Option<UserInfo>, Option<Fitness>), ApiError>,
        config: &mut Config,
    ) {
        match answer {
            Ok((user, fitness)) => {
                if let Some(user) = user {
                    self.user = Some(user);
                }
                if let Some(fitness) = fitness {
                    self.fitness_came(Ok(fitness), false, config);
                }
            }
            Err(e) => tracing::warn!("first start's figures: {}", e.message()),
        }
    }

    /// On to the next step; from the last, to the Vestiaire, and the way
    /// round is over for good.
    pub fn welcome_next(&mut self, config: &mut Config) {
        if self.welcome.step == Step::Rider {
            self.keep_welcome_fitness(config);
        }
        let steps = self.welcome_steps();
        let at = steps
            .iter()
            .position(|step| *step == self.welcome.step)
            .unwrap_or(0);
        match steps.get(at + 1) {
            Some(next) => {
                self.welcome.step = *next;
                self.arrive_at_step(config);
            }
            None => self.welcome_over(config, Screen::Locker),
        }
    }

    /// Back to the step before; the first stays.
    pub fn welcome_back(&mut self, config: &Config) {
        let steps = self.welcome_steps();
        let at = steps
            .iter()
            .position(|step| *step == self.welcome.step)
            .unwrap_or(0);
        if let Some(before) = at.checked_sub(1).and_then(|k| steps.get(k)) {
            self.welcome.step = *before;
            self.arrive_at_step(config);
        }
    }

    /// Left for good: the home page; what the step up changed stays.
    pub fn welcome_skip(&mut self, config: &mut Config) {
        if self.welcome.step == Step::Rider {
            self.keep_welcome_fitness(config);
        }
        self.welcome_over(config, Screen::Menu);
    }

    fn welcome_over(&mut self, config: &mut Config, to: Screen) {
        config.welcome = false;
        let _ = config.save();
        self.settings.linking = false;
        self.error = None;
        self.welcome = Welcome::default();
        self.screen = to;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustine_net::api::ServerInfo;

    fn menus(strava: bool) -> Menus {
        let info: ServerInfo = serde_json::from_str(&format!(
            r#"{{"name":"Rustine","version":"0","initialized":true,"activities":true,"strava":{strava}}}"#
        ))
        .unwrap();
        Menus {
            user: serde_json::from_str(
                r#"{"username":"lea","display_name":"Léa","is_admin":false}"#,
            )
            .ok(),
            server_info: Some(info),
            screen: Screen::Menu,
            ..Menus::default()
        }
    }

    #[test]
    fn a_first_start_goes_round_once_and_ends_in_the_vestiaire() {
        let mut config = Config::first_start();
        assert!(config.welcome);
        let mut m = menus(false);
        m.welcome_screen(&config);
        assert_eq!(m.screen, Screen::Welcome);
        assert_eq!(m.welcome_place(), (1, 5));
        // Back from the first step: it stays.
        m.welcome_back(&config);
        assert_eq!(m.welcome.step, Step::Equipment);
        m.welcome_next(&mut config);
        assert_eq!(m.welcome.step, Step::Trainer);
        m.welcome_next(&mut config);
        assert_eq!(m.welcome.step, Step::Rider);
        // No Strava on this server: on to the picture.
        m.welcome_next(&mut config);
        assert_eq!(m.welcome.step, Step::Picture);
        m.welcome_back(&config);
        assert_eq!(m.welcome.step, Step::Rider);
        m.welcome_next(&mut config);
        m.welcome_next(&mut config);
        assert_eq!((m.welcome.step, m.welcome_place()), (Step::Locker, (5, 5)));
        m.welcome_next(&mut config);
        assert_eq!(m.screen, Screen::Locker);
        assert!(!config.welcome);
        // Once: the menu is the menu from now on.
        m.screen = Screen::Menu;
        m.welcome_screen(&config);
        assert_eq!(m.screen, Screen::Menu);
    }

    #[test]
    fn strava_has_its_step_where_the_server_links_it() {
        let m = menus(true);
        assert_eq!(m.welcome_steps().len(), 6);
        assert!(m.welcome_steps().contains(&Step::Strava));
    }

    #[test]
    fn the_ftp_and_the_heart_typed_go_to_the_account_where_they_changed() {
        let info: ServerInfo = serde_json::from_str(
            r#"{"name":"Rustine","version":"0","initialized":true,"fitness":true}"#,
        )
        .unwrap();
        let mut m = Menus {
            server_info: Some(info),
            ..menus(false)
        };
        let mut config = Config {
            token: Some("token".to_string()),
            ..Config::first_start()
        };
        m.welcome_screen(&config);
        m.welcome_next(&mut config);
        assert!(m.quiet.is_empty());
        // At the rider's step, what the account says is asked for.
        m.welcome_next(&mut config);
        assert_eq!(m.welcome.step, Step::Rider);
        assert_eq!(m.quiet.len(), 1);
        let held: rustine_net::fitness::Fitness = serde_json::from_str(
            r#"{"ftp":{"kind":"ftp","value":250,"how":"entered","at":1},"history":[]}"#,
        )
        .unwrap();
        m.fitness_came(Ok(held), false, &mut config);
        assert_eq!(m.fitness.ftp.map(|f| f.value), Some(250));
        // Nothing typed that it does not say: not a word to it.
        m.welcome_next(&mut config);
        assert_eq!(m.quiet.len(), 1);
        // Back, an FTP typed: it goes as the step is left.
        m.welcome_back(&config);
        m.type_ftp(262);
        m.type_max_heart(186);
        m.welcome_next(&mut config);
        assert_eq!(m.quiet.len(), 2);
        // The year and the sex the account does not say yet: with it.
        m.welcome_back(&config);
        assert_eq!(m.fitness.birth_year, None);
        m.fitness.birth_year = Some(1985);
        m.welcome_next(&mut config);
        assert_eq!(m.quiet.len(), 3);
        // Coming back keeps what was chosen, not what the account said.
        m.welcome_back(&config);
        assert_eq!(m.fitness.birth_year, Some(1985));
    }

    #[test]
    fn it_can_be_left_and_is_never_offered_to_who_played_before() {
        let mut config = Config::first_start();
        let mut m = menus(true);
        m.welcome_screen(&config);
        m.welcome_skip(&mut config);
        assert_eq!(m.screen, Screen::Menu);
        assert!(!config.welcome);
        // A file of an older game says nothing of it: no way round.
        let (old, _) = Config::read(r#"{"server":"https://rustine.example.org"}"#);
        assert!(!old.welcome);
        let mut m = menus(true);
        m.welcome_screen(&old);
        assert_eq!(m.screen, Screen::Menu);
        // Nor without an account.
        let mut nobody = Menus {
            screen: Screen::Menu,
            ..Menus::default()
        };
        nobody.welcome_screen(&Config::first_start());
        assert_eq!(nobody.screen, Screen::Menu);
    }
}
