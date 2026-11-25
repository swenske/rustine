//! A rider's training plan (`rustine_workout::plans`): which they follow,
//! on which days, and what of it they did, as the server saw it: a
//! session of the plan counts once the server judged it ridden
//! [`DONE_PM`] through at least ([`crate::activity::SessionResult`]), in
//! the plan's order; its FTP test, once the rider took an FTP from a test
//! (`crate::fitness::How::Test`). For the rider alone, as their FTP is.
//!
//! | Method | Path                 | Body      | Answer       |
//! |--------|----------------------|-----------|--------------|
//! | GET    | `/me/training`       | –         | [`Training`] |
//! | PUT    | `/me/training/plan`  | [`Enrol`] | [`Training`] |
//! | DELETE | `/me/training/plan`  | –         | [`Training`] |
//!
//! A `PUT` of the plan the rider follows changes their days and their
//! reminder and keeps what they did; of another, starts it afresh. A
//! reminder is a mail on a day a session is suggested, at the hour the
//! rider said (in their time), unless it was ridden already.

use serde::{Deserialize, Serialize};

/// The share of a session ridden for it to count, thousandths.
pub const DONE_PM: u16 = 800;

/// The plan a rider follows, and the plans they finished.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Training {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Following>,
    /// The plans finished, by their key, the latest last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub finished: Vec<Finished>,
}

/// A plan followed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Following {
    /// Its key and version (`rustine_workout::plans::at`).
    pub key: String,
    pub version: u16,
    /// When it started, Unix seconds.
    pub started_at: i64,
    /// The days of the week the rider rides: Monday the first bit.
    pub days: u8,
    /// Its items done, in their order.
    #[serde(default)]
    pub done: Vec<Done>,
    /// The hour of the reminder, in the rider's time; none, no mail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminder_hour: Option<u8>,
    /// The rider's time, seconds east of UTC, as their game said.
    #[serde(default)]
    pub utc_offset_s: i32,
}

/// An item of a plan done: when, and by which ride (none for a test,
/// done by an FTP taken from one) and its score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Done {
    pub at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ride: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<u8>,
}

/// A plan finished.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finished {
    pub key: String,
    pub at: i64,
}

/// A plan to follow, or the days and the reminder of the one followed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Enrol {
    pub key: String,
    pub days: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminder_hour: Option<u8>,
    #[serde(default)]
    pub utc_offset_s: i32,
}

impl Enrol {
    /// Whether a server can take it: a plan of the game's, days of the
    /// week, an hour of the day, a time of the Earth.
    pub fn fits(&self) -> bool {
        rustine_workout::plans::find(&self.key).is_some()
            && self.days & 0x80 == 0
            && self.days != 0
            && self.reminder_hour.is_none_or(|h| h < 24)
            && self.utc_offset_s.abs() <= 14 * 3600
    }
}

impl Following {
    /// Its plan, as followed.
    pub fn plan(&self) -> Option<&'static rustine_workout::plans::Plan> {
        rustine_workout::plans::at(&self.key, self.version)
    }

    /// Whether it is over: every item done.
    pub fn over(&self) -> bool {
        self.plan()
            .is_some_and(|plan| self.done.len() >= plan.len())
    }

    /// The day of `at` (Unix seconds) in the rider's time, since 1970.
    pub fn day_of(&self, at: i64) -> i64 {
        (at + i64::from(self.utc_offset_s)).div_euclid(86_400)
    }

    /// When the items still to do are suggested, from `now`: days since
    /// 1970 in the rider's time (`rustine_workout::plans::schedule`).
    pub fn schedule(&self, now: i64) -> Vec<i64> {
        let Some(plan) = self.plan() else {
            return Vec::new();
        };
        let items = plan.items();
        let today = self.day_of(now);
        // A session done today: the next one from tomorrow.
        let from = match self.done.last() {
            Some(done) if self.day_of(done.at) >= today => today + 1,
            _ => today,
        };
        let last_hard = self
            .done
            .iter()
            .enumerate()
            .rev()
            .find(|(k, _)| items.get(*k).is_some_and(|(_, item)| item.hard()))
            .map(|(_, done)| self.day_of(done.at));
        rustine_workout::plans::schedule(
            plan,
            self.done.len(),
            rustine_workout::plans::Days(self.days),
            from,
            last_hard,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-23, a Monday, at noon UTC.
    const MONDAY_NOON: i64 = 20_780 * 86_400 + 12 * 3600;

    #[test]
    fn what_a_server_takes() {
        let enrol = Enrol {
            key: "threshold".to_string(),
            days: 0b0010_1010,
            reminder_hour: Some(18),
            utc_offset_s: 3600,
        };
        assert!(enrol.fits());
        let wrong = [
            Enrol {
                key: "moon".to_string(),
                ..enrol.clone()
            },
            Enrol {
                days: 0,
                ..enrol.clone()
            },
            Enrol {
                days: 0x80,
                ..enrol.clone()
            },
            Enrol {
                reminder_hour: Some(24),
                ..enrol.clone()
            },
            Enrol {
                utc_offset_s: 15 * 3600,
                ..enrol.clone()
            },
        ];
        assert!(wrong.iter().all(|e| !e.fits()));
    }

    #[test]
    fn the_next_sessions_from_where_the_rider_is() {
        let monday = MONDAY_NOON / 86_400;
        let mut following = Following {
            key: "comeback".to_string(),
            version: 1,
            started_at: MONDAY_NOON,
            days: 0b0010_1010,
            done: Vec::new(),
            reminder_hour: None,
            utc_offset_s: 3600,
        };
        assert_eq!(following.schedule(MONDAY_NOON)[0], monday + 1);
        // The test done on Tuesday evening: the next on Thursday.
        following.done.push(Done {
            at: MONDAY_NOON + 86_400 + 7 * 3600,
            ride: None,
            score: None,
        });
        assert_eq!(
            following.schedule(MONDAY_NOON + 86_400 + 8 * 3600)[0],
            monday + 3
        );
        // Late at night UTC is the next day east of it.
        assert_eq!(
            following.day_of(monday * 86_400 + 23 * 3600 + 1800),
            monday + 1
        );
        assert!(!following.over());
        let left = following.plan().unwrap().len();
        following
            .done
            .extend(std::iter::repeat_n(following.done[0], left));
        assert!(following.over());
        assert!(following.schedule(MONDAY_NOON).is_empty());
    }
}
