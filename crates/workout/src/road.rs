//! The road a session is ridden on, made for it: its grade along it, so
//! that a rider who holds what the session asks climbs through its
//! efforts and tops out as each ends, rolls down its rests, and rides the
//! easy parts on the flat. The grade follows the intensity asked (from a
//! gentle descent at an easy one to 8 % at the hardest), smoothed over a
//! minute and a half so that short repeats make one climb; the last
//! seconds of a long effort are flat, its summit; the session's ride is
//! worked out second by second with the game's physics
//! (`rustine_sim::Rider`) to know where along the road each second falls;
//! a fifth more road follows, flat, for whoever rides on. In floats: the
//! road is the game's to draw, nobody judges it.

use rustine_sim::Rider;

use crate::model::{Role, Target, Workout};

/// The grades an intensity asks, thousandths of the FTP → rise over run,
/// between which it goes straight.
const GRADES: [(f32, f32); 7] = [
    (400.0, -0.015),
    (550.0, -0.01),
    (750.0, 0.0),
    (900.0, 0.02),
    (1050.0, 0.05),
    (1200.0, 0.07),
    (1500.0, 0.08),
];
/// The intensity of a free step, thousandths of the FTP.
const FREE_PM: f32 = 600.0;
/// The intensity is smoothed over this many seconds.
const SMOOTH_S: usize = 90;
/// An effort this long at least tops out at its end…
const SUMMIT_FROM_S: u32 = 120;
/// …flat for so many seconds.
const SUMMIT_S: u32 = 15;
/// The grade changes this much a second at most.
const GRADE_A_SECOND: f32 = 0.004;
/// The road after the session, a share of it.
const TAIL: f32 = 0.2;
/// The fastest a descent is ridden, m/s.
const MAX_MPS: f32 = 18.0;

/// The grade an intensity asks, rise over run.
pub fn grade_of(pm: f32) -> f32 {
    let (first, last) = (GRADES[0], GRADES[GRADES.len() - 1]);
    if pm <= first.0 {
        return first.1;
    }
    if pm >= last.0 {
        return last.1;
    }
    let k = GRADES.iter().position(|(at, _)| *at > pm).unwrap_or(1);
    let ((a, ga), (b, gb)) = (GRADES[k - 1], GRADES[k]);
    ga + (gb - ga) * (pm - a) / (b - a)
}

/// A session's road: its grade every `step_m` metres, and where the
/// session ends along it, metres.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub step_m: f32,
    pub grades: Vec<f32>,
    pub session_m: f32,
}

impl Profile {
    /// How high the road is at each of its steps, from 0 at its start.
    pub fn heights(&self) -> Vec<f32> {
        let mut y = 0.0;
        let mut out = vec![0.0];
        for g in &self.grades {
            y += g * self.step_m;
            out.push(y);
        }
        out
    }
}

/// The road of `workout` at `ftp_w`, for `rider` (their mass and the
/// bike's), in steps of `step_m` metres.
pub fn profile(workout: &Workout, ftp_w: u16, rider: &Rider, step_m: f32) -> Profile {
    let steps = workout.steps();
    // What each second asks, thousandths of the FTP, and where the long
    // efforts top out.
    let mut asked: Vec<f32> = Vec::new();
    let mut summit: Vec<bool> = Vec::new();
    for flat in &steps {
        let step = flat.step;
        for k in 0..step.seconds {
            asked.push(match step.target {
                Target::Power { .. } | Target::Max { .. } => {
                    f32::from(step.target_at(k).unwrap_or(0))
                }
                Target::Free => FREE_PM,
            });
            summit.push(
                step.role == Role::Work
                    && step.seconds >= SUMMIT_FROM_S
                    && k + SUMMIT_S >= step.seconds,
            );
        }
    }
    let n = asked.len();
    // Smoothed, then made a grade, flat where an effort tops out, and
    // changing gently.
    let half = SMOOTH_S / 2;
    let mut grade = vec![0.0f32; n];
    for t in 0..n {
        let (from, to) = (t.saturating_sub(half), (t + half + 1).min(n));
        let mean = asked[from..to].iter().sum::<f32>() / (to - from) as f32;
        grade[t] = if summit[t] { 0.0 } else { grade_of(mean) };
    }
    for t in 1..n {
        let prev = grade[t - 1];
        grade[t] = grade[t].clamp(prev - GRADE_A_SECOND, prev + GRADE_A_SECOND);
    }
    // The ride, second by second, at what is asked: how far each second
    // goes.
    let mut along = Vec::with_capacity(n + 1);
    let mut distance = 0.0f32;
    along.push(0.0);
    for t in 0..n {
        let watts = f32::from(ftp_w) * asked[t] / 1000.0;
        distance += rider.steady_speed_mps(watts.max(30.0), grade[t], MAX_MPS);
        along.push(distance);
    }
    // The grade at each step of the road: the second's it falls in.
    let session_m = distance;
    let count = (session_m * (1.0 + TAIL) / step_m).ceil() as usize;
    let mut grades = Vec::with_capacity(count);
    let mut t = 0;
    for k in 0..count {
        let s = (k as f32 + 0.5) * step_m;
        while t < n && along[t + 1] < s {
            t += 1;
        }
        grades.push(if t < n { grade[t] } else { 0.0 });
    }
    // Into the tail gently.
    let first_tail = (session_m / step_m) as usize;
    for k in first_tail.max(1)..grades.len() {
        let prev = grades[k - 1];
        let by = GRADE_A_SECOND * step_m / 6.0;
        grades[k] = grades[k].clamp(prev - by, prev + by);
    }
    Profile {
        step_m,
        grades,
        session_m,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue;

    #[test]
    fn the_grade_follows_the_intensity() {
        assert_eq!(grade_of(300.0), -0.015);
        assert!(grade_of(650.0).abs() < 0.006);
        assert_eq!(grade_of(1050.0), 0.05);
        assert_eq!(grade_of(2000.0), 0.08);
        assert!(grade_of(800.0) < grade_of(1000.0));
    }

    #[test]
    fn each_long_effort_tops_out_as_it_ends() {
        let workout = catalogue::find("seiler_4x8").unwrap().workout();
        let rider = Rider::default();
        let road = profile(&workout, 250, &rider, 4.0);
        let heights = road.heights();
        // Where each second of the ride at what is asked is: the same
        // physics the road was made with.
        let steps = workout.steps();
        let mut where_at = vec![0.0f32];
        let mut s = 0.0;
        let grade_at = |s: f32| road.grades[((s / 4.0) as usize).min(road.grades.len() - 1)];
        for flat in &steps {
            for k in 0..flat.step.seconds {
                let watts = 250.0 * f32::from(flat.step.target_at(k).unwrap_or(600)) / 1000.0;
                s += rider.steady_speed_mps(watts, grade_at(s), MAX_MPS);
                where_at.push(s);
            }
        }
        let height_at = |s: f32| heights[((s / 4.0) as usize).min(heights.len() - 1)];
        let mut efforts = 0;
        for flat in steps.iter().filter(|f| f.step.role == Role::Work) {
            let end = flat.end_s() as usize;
            efforts += 1;
            // The top is no higher than where the effort ends, but a
            // little: within a few seconds' riding of it.
            let at_end = height_at(where_at[end]);
            let after: f32 = (end..(end + 120).min(where_at.len() - 1))
                .map(|t| height_at(where_at[t]))
                .fold(f32::MIN, f32::max);
            let before = height_at(where_at[end - 300]);
            assert!(at_end > before + 40.0, "a climb: {before} → {at_end}");
            assert!(
                after < at_end + 1.5,
                "tops out at its end: {at_end}, then {after}"
            );
        }
        assert_eq!(efforts, 4);
        // A fifth more road, and the session ends where it says.
        let length = road.grades.len() as f32 * 4.0;
        assert!((length / road.session_m - 1.2).abs() < 0.01);
        assert!((road.session_m - where_at[where_at.len() - 1]).abs() < 50.0);
    }

    #[test]
    fn short_repeats_make_one_climb() {
        // Rønnestad's 30/15: a set of thirteen is one climb, no saw.
        let workout = catalogue::find("ronnestad_30_15").unwrap().workout();
        let road = profile(&workout, 250, &Rider::default(), 4.0);
        let steps = workout.steps();
        let set = steps
            .iter()
            .position(|f| f.step.role == Role::Work)
            .unwrap();
        let from = steps[set].start_s;
        // In the middle of the set, the grade stays up.
        let rider = Rider::default();
        let mut s = 0.0;
        let mut lows = 0;
        for flat in &steps {
            for k in 0..flat.step.seconds {
                let t = flat.start_s + k;
                let g = road.grades[((s / 4.0) as usize).min(road.grades.len() - 1)];
                if (from + 120..from + 400).contains(&t) && g < 0.03 {
                    lows += 1;
                }
                let watts = 250.0 * f32::from(flat.step.target_at(k).unwrap_or(600)) / 1000.0;
                s += rider.steady_speed_mps(watts, g, MAX_MPS);
            }
        }
        assert_eq!(lows, 0);
    }
}
