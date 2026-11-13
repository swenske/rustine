//! Dates and times as the player's own clock shows them.

use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Datelike, Local, Offset, TimeZone, Timelike};

/// Now: Unix time, seconds.
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// How far east of UTC this computer's clock is at a Unix time, seconds.
pub fn local_offset_s(unix: i64) -> i32 {
    Local
        .timestamp_opt(unix, 0)
        .single()
        .map_or(0, |at| at.offset().fix().local_minus_utc())
}

/// What a clock `offset_s` east of UTC shows at a Unix time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

pub fn shown(unix: i64, offset_s: i32) -> Shown {
    let at = DateTime::from_timestamp(unix + i64::from(offset_s), 0).unwrap_or_default();
    Shown {
        year: at.year(),
        month: at.month(),
        day: at.day(),
        hour: at.hour(),
        minute: at.minute(),
    }
}

/// A length of time as a clock counts it: `1:02:03`.
pub fn span(seconds: u32) -> String {
    format!(
        "{}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clock_shows_its_own_time() {
        // 2026-11-11 08:05:00 UTC.
        let unix = 1_794_384_300;
        let utc = shown(unix, 0);
        assert_eq!(
            (utc.year, utc.month, utc.day, utc.hour, utc.minute),
            (2026, 11, 11, 8, 5)
        );
        // An hour east; and far enough west to be the day before.
        assert_eq!(shown(unix, 3600).hour, 9);
        let west = shown(unix, -9 * 3600);
        assert_eq!((west.day, west.hour), (10, 23));
        assert_eq!(span(3723), "1:02:03");
        assert_eq!(span(59), "0:00:59");
        assert!(now() > unix - 400 * 86_400);
    }
}
