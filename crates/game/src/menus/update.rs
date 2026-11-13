//! What the player sees of an update: how far its download and its
//! installation are, in words.

use crate::tr;

pub fn megabytes(bytes: u64) -> String {
    tr!(
        "common.megabytes",
        n = format!("{:.0}", bytes as f64 / 1_048_576.0)
    )
}

/// The share of a download that is done, 0 to 1.
pub fn share(received: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (received as f64 / total as f64).min(1.0) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_reads_well() {
        assert_eq!(megabytes(13_067_535), "12 Mo");
        assert_eq!(megabytes(0), "0 Mo");
        assert_eq!(share(0, 0), 0.0);
        assert_eq!(share(50, 100), 0.5);
        assert_eq!(share(150, 100), 1.0);
    }
}
