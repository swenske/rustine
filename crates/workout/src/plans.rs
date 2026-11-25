//! The game's training plans: weeks of the catalogue's sessions, in their
//! order, and a test of the FTP to start and end the block. A plan goes
//! by its order, not by the calendar: the rider says on which days of the
//! week they ride, and each session still to do is suggested on the next
//! of those days ([`schedule`]); one missed is not lost, it slides on, and
//! two hard sessions never fall on two days in a row. One week in four
//! is easier. All of it in whole days (days since 1970 in the rider's own
//! time): no clock, no I/O.

use crate::catalogue::{self, Family};

/// What a plan asks on a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    /// A session of the catalogue, by its key.
    Session(&'static str),
    /// The FTP test (the game's, on the Col du Lurenberg).
    Test,
}

impl Item {
    /// Whether it is hard: an effort at the threshold or above, or a test.
    pub fn hard(self) -> bool {
        match self {
            Item::Test => true,
            Item::Session(key) => catalogue::find(key).is_some_and(|entry| {
                matches!(
                    entry.family,
                    Family::Threshold | Family::Vo2 | Family::Sprint
                )
            }),
        }
    }

    /// Its key in the catalogue; none for the test.
    pub fn key(self) -> Option<&'static str> {
        match self {
            Item::Session(key) => Some(key),
            Item::Test => None,
        }
    }
}

/// What a week of a plan is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// It builds.
    Load,
    /// An easier one, to take it in.
    Easy,
    /// It ends with a test.
    Test,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Week {
    pub kind: Kind,
    pub items: &'static [Item],
}

/// A plan of the game's, with a key that never changes and a version
/// that does when its weeks do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    pub key: &'static str,
    pub version: u16,
    pub weeks: &'static [Week],
}

use Item::{Session as S, Test as T};

const fn load(items: &'static [Item]) -> Week {
    Week {
        kind: Kind::Load,
        items,
    }
}
const fn easy(items: &'static [Item]) -> Week {
    Week {
        kind: Kind::Easy,
        items,
    }
}
const fn test(items: &'static [Item]) -> Week {
    Week {
        kind: Kind::Test,
        items,
    }
}

/// The plans, in the order the game shows them.
pub const PLANS: [Plan; 4] = [
    // Back after a break: endurance, the pedal stroke, a little sweet spot.
    Plan {
        key: "comeback",
        version: 1,
        weeks: &[
            load(&[T, S("endurance_60"), S("cadence")]),
            load(&[S("endurance_60"), S("sweet_spot_3x15"), S("endurance_60")]),
            load(&[S("endurance_90"), S("sweet_spot_3x15"), S("strength")]),
            test(&[S("recovery"), S("cadence"), T]),
        ],
    },
    // A winter of endurance and sweet spot.
    Plan {
        key: "foundations",
        version: 1,
        weeks: &[
            load(&[T, S("endurance_60"), S("cadence")]),
            load(&[S("endurance_90"), S("sweet_spot_3x15"), S("endurance_60")]),
            load(&[
                S("endurance_90"),
                S("sweet_spot_3x15"),
                S("strength"),
                S("endurance_60"),
            ]),
            easy(&[S("recovery"), S("cadence"), S("endurance_60")]),
            load(&[
                S("endurance_90"),
                S("sweet_spot_3x15"),
                S("endurance_60"),
                S("strength"),
            ]),
            load(&[
                S("endurance_90"),
                S("sweet_spot_3x15"),
                S("endurance_90"),
                S("cadence"),
            ]),
            load(&[
                S("endurance_90"),
                S("threshold_2x20"),
                S("endurance_60"),
                S("sweet_spot_3x15"),
            ]),
            test(&[S("recovery"), S("endurance_60"), T]),
        ],
    },
    // Watts at the threshold.
    Plan {
        key: "threshold",
        version: 1,
        weeks: &[
            load(&[T, S("sweet_spot_3x15"), S("endurance_90")]),
            load(&[
                S("threshold_2x20"),
                S("endurance_60"),
                S("sweet_spot_3x15"),
                S("endurance_90"),
            ]),
            load(&[
                S("over_unders"),
                S("endurance_60"),
                S("threshold_2x20"),
                S("endurance_90"),
            ]),
            easy(&[S("recovery"), S("cadence"), S("endurance_60")]),
            load(&[
                S("over_unders"),
                S("strength"),
                S("threshold_2x20"),
                S("endurance_90"),
            ]),
            test(&[S("recovery"), S("endurance_60"), T]),
        ],
    },
    // A block at the maximal aerobic power, after foundations.
    Plan {
        key: "vo2",
        version: 1,
        weeks: &[
            load(&[S("seiler_4x8"), S("endurance_90"), S("ronnestad_30_15")]),
            load(&[S("ronnestad_30_15"), S("endurance_90"), S("seiler_4x8")]),
            load(&[S("thirty_thirty"), S("seiler_4x4"), S("endurance_90")]),
            test(&[S("recovery"), S("cadence"), T]),
        ],
    },
];

/// The plan `key`, at its latest version.
pub fn find(key: &str) -> Option<&'static Plan> {
    PLANS.iter().find(|plan| plan.key == key)
}

/// The plan `key` at `version`: the one a rider follows, as long as a
/// game may still follow it.
pub fn at(key: &str, version: u16) -> Option<&'static Plan> {
    PLANS
        .iter()
        .find(|plan| plan.key == key && plan.version == version)
}

impl Plan {
    /// Its items in their order, each with its week (0 the first).
    pub fn items(&self) -> Vec<(usize, Item)> {
        self.weeks
            .iter()
            .enumerate()
            .flat_map(|(w, week)| week.items.iter().map(move |item| (w, *item)))
            .collect()
    }

    pub fn len(&self) -> usize {
        self.weeks.iter().map(|week| week.items.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The item after `done` of them, and its week; none once over.
    pub fn next(&self, done: usize) -> Option<(usize, Item)> {
        self.items().get(done).copied()
    }
}

/// The days of the week a rider rides: Monday the first bit, Sunday the
/// seventh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Days(pub u8);

impl Days {
    /// Every day of the week.
    pub const ALL: Days = Days(0x7f);

    /// Whether `day` (since 1970) is one of them.
    pub fn has(self, day: i64) -> bool {
        self.0 & (1 << weekday(day)) != 0
    }

    pub fn none(self) -> bool {
        self.0 & 0x7f == 0
    }

    pub fn count(self) -> u32 {
        (self.0 & 0x7f).count_ones()
    }
}

/// The day of the week of `day` (since 1970): 0 a Monday, 6 a Sunday.
pub fn weekday(day: i64) -> u8 {
    // 1970-01-01 was a Thursday.
    (day + 3).rem_euclid(7) as u8
}

/// When each item of `plan` still to do is suggested, in days since 1970:
/// the items after `done` of them, in their order, from `today` on, one on
/// each of the rider's `days`, a hard one never the day after another (the
/// last hard one done on `last_hard`). On no day at all, every day.
pub fn schedule(
    plan: &Plan,
    done: usize,
    days: Days,
    today: i64,
    last_hard: Option<i64>,
) -> Vec<i64> {
    let days = if days.none() { Days::ALL } else { days };
    let mut out = Vec::new();
    let mut day = today;
    let mut hard_on = last_hard;
    for (_, item) in plan.items().into_iter().skip(done) {
        loop {
            let after_hard = hard_on == Some(day - 1);
            if days.has(day) && !(item.hard() && after_hard) {
                break;
            }
            day += 1;
        }
        out.push(day);
        if item.hard() {
            hard_on = Some(day);
        }
        day += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-23, a Monday.
    const MONDAY: i64 = 20_780;

    #[test]
    fn every_plan_holds_sessions_of_the_catalogue() {
        for plan in PLANS {
            assert!(!plan.is_empty());
            for (_, item) in plan.items() {
                if let Item::Session(key) = item {
                    assert!(catalogue::find(key).is_some(), "{}: {key}", plan.key);
                }
            }
            // A block ends with a test, and a week in four or so is easier.
            assert_eq!(plan.items().last().map(|(_, item)| *item), Some(Item::Test));
            assert_eq!(at(plan.key, plan.version), Some(&plan));
        }
        assert_eq!(find("threshold").unwrap().weeks.len(), 6);
        assert_eq!(find("foundations").unwrap().weeks.len(), 8);
        assert!(find("nothing").is_none());
        assert!(Item::Test.hard());
        assert!(Item::Session("seiler_4x8").hard());
        assert!(!Item::Session("endurance_90").hard());
        assert!(!Item::Session("cadence").hard());
    }

    #[test]
    fn the_days_of_the_week() {
        assert_eq!(weekday(MONDAY), 0);
        assert_eq!(weekday(0), 3, "1970-01-01, a Thursday");
        assert_eq!(weekday(-1), 2);
        let tue_thu_sat = Days(0b0010_1010);
        assert!(!tue_thu_sat.has(MONDAY));
        assert!(tue_thu_sat.has(MONDAY + 1));
        assert!(tue_thu_sat.has(MONDAY + 5));
        assert_eq!(tue_thu_sat.count(), 3);
        assert!(Days(0).none());
    }

    #[test]
    fn sessions_go_in_their_order_on_the_days_chosen() {
        let plan = find("comeback").unwrap();
        // Tuesdays, Thursdays and Saturdays, from a Monday.
        let days = Days(0b0010_1010);
        let at = schedule(plan, 0, days, MONDAY, None);
        assert_eq!(at.len(), plan.len());
        assert_eq!(&at[..4], &[MONDAY + 1, MONDAY + 3, MONDAY + 5, MONDAY + 8]);
        // Three done: what is left, from where the rider is.
        let later = schedule(plan, 3, days, MONDAY + 7, None);
        assert_eq!(later[0], MONDAY + 8);
        assert_eq!(later.len(), plan.len() - 3);
        // Over: nothing left.
        assert!(schedule(plan, plan.len(), days, MONDAY, None).is_empty());
        // On no day said, every day.
        let every = schedule(plan, 0, Days(0), MONDAY, None);
        assert_eq!(&every[..3], &[MONDAY, MONDAY + 1, MONDAY + 2]);
    }

    #[test]
    fn two_hard_sessions_never_on_two_days_in_a_row() {
        // The block at the maximal aerobic power, every day: 30-30 then
        // Seiler's 4 × 4 have a day between.
        let plan = find("vo2").unwrap();
        let at = schedule(plan, 0, Days::ALL, MONDAY, None);
        for (k, pair) in plan.items().windows(2).enumerate() {
            if pair[0].1.hard() && pair[1].1.hard() {
                assert!(at[k + 1] - at[k] >= 2, "{k}: {:?}", pair);
            }
        }
        let items = plan.items();
        let k = items
            .iter()
            .position(|(_, item)| *item == Item::Session("seiler_4x4"))
            .unwrap();
        assert_eq!(at[k] - at[k - 1], 2);
        // A hard one ridden yesterday: today's hard one waits a day.
        let first = schedule(plan, 0, Days::ALL, MONDAY, Some(MONDAY - 1));
        assert_eq!(first[0], MONDAY + 1);
        // Not an easy one.
        let easy = schedule(plan, 1, Days::ALL, MONDAY, Some(MONDAY - 1));
        assert_eq!(easy[0], MONDAY);
    }
}
