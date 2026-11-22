//! Counting attempts, so that nobody can hammer the doors: sign-ups,
//! logins and password resets are limited for each address they come from,
//! and wrong passwords for each account they are tried on.

use std::collections::HashMap;
use std::sync::Mutex;

/// Counters are forgotten in bulk when this many are held.
const MAX_ENTRIES: usize = 50_000;

/// A kind of attempt, and who makes it.
type Key = (&'static str, String);
/// When the current window started, and how many attempts it has seen.
type Count = (i64, u32);

#[derive(Default)]
pub struct Limiter {
    hits: Mutex<HashMap<Key, Count>>,
}

impl Limiter {
    /// Counts an attempt and says whether it may go on: at most `max`
    /// attempts of this `kind` by `who` every `window` seconds.
    pub fn allow(&self, kind: &'static str, who: &str, max: u32, window: i64, now: i64) -> bool {
        let mut hits = self.hits.lock().unwrap_or_else(|e| e.into_inner());
        if hits.len() >= MAX_ENTRIES {
            hits.retain(|_, (start, _)| now - *start < 3600);
            if hits.len() >= MAX_ENTRIES {
                hits.clear();
            }
        }
        let entry = hits.entry((kind, who.to_string())).or_insert((now, 0));
        if now - entry.0 >= window {
            *entry = (now, 0);
        }
        entry.1 += 1;
        entry.1 <= max
    }

    /// Whether `who` has already made `max` attempts of this `kind` in the
    /// current window, without counting one more.
    pub fn exhausted(
        &self,
        kind: &'static str,
        who: &str,
        max: u32,
        window: i64,
        now: i64,
    ) -> bool {
        let hits = self.hits.lock().unwrap_or_else(|e| e.into_inner());
        hits.get(&(kind, who.to_string()))
            .is_some_and(|(start, count)| now - start < window && *count >= max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_many_per_window_for_each_kind_and_origin() {
        let limiter = Limiter::default();
        for _ in 0..3 {
            assert!(limiter.allow("login", "198.51.100.7", 3, 60, 1000));
        }
        assert!(!limiter.allow("login", "198.51.100.7", 3, 60, 1030));
        // Someone else, or something else, has its own count.
        assert!(limiter.allow("login", "198.51.100.8", 3, 60, 1030));
        assert!(limiter.allow("register", "198.51.100.7", 3, 60, 1030));
        // A new window starts a new count.
        assert!(limiter.allow("login", "198.51.100.7", 3, 60, 1060));
    }

    #[test]
    fn looking_counts_nothing() {
        let limiter = Limiter::default();
        assert!(!limiter.exhausted("failures", "lea", 2, 60, 1000));
        assert!(limiter.allow("failures", "lea", 2, 60, 1000));
        assert!(!limiter.exhausted("failures", "lea", 2, 60, 1001));
        assert!(limiter.allow("failures", "lea", 2, 60, 1002));
        assert!(limiter.exhausted("failures", "lea", 2, 60, 1003));
        assert!(limiter.exhausted("failures", "lea", 2, 60, 1003));
        // Over once the window is.
        assert!(!limiter.exhausted("failures", "lea", 2, 60, 1060));
    }
}
