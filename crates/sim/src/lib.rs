//! Ride simulation shared by the client and the server: how fast a rider
//! goes for a given power on a given grade. No I/O, no engine.
//!
//! The model is the usual one for road cycling: the rider's power, minus
//! drivetrain losses, works against rolling resistance, gravity and air
//! drag; what is left accelerates rider and bike.

/// Standard gravity, m/s².
pub const G: f32 = 9.806_65;

/// Physical description of a rider on a bike.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rider {
    /// Rider plus bike, kg.
    pub mass_kg: f32,
    /// Drag area (drag coefficient × frontal area), m². About 0.32 on the
    /// hoods, 0.25 in the drops, 0.20 on a time-trial bike.
    pub cda_m2: f32,
    /// Rolling resistance coefficient: about 0.004 on good asphalt, 0.0025
    /// on velodrome boards.
    pub crr: f32,
    /// Share of the measured power that reaches the wheel.
    pub drivetrain_efficiency: f32,
    /// Air density, kg/m³ (1.225 at sea level, 15 °C).
    pub air_density: f32,
}

impl Default for Rider {
    fn default() -> Self {
        Self {
            mass_kg: 75.0 + 8.0,
            cda_m2: 0.32,
            crr: 0.004,
            drivetrain_efficiency: 0.975,
            air_density: 1.225,
        }
    }
}

impl Rider {
    /// Forces opposing the motion at `speed` on `grade` (rise over run,
    /// 0.05 = 5 %), in newtons. Negative downhill when gravity helps more
    /// than drag and rolling cost.
    pub fn resistance_n(&self, speed_mps: f32, grade: f32) -> f32 {
        let angle = grade.atan();
        let rolling = self.crr * self.mass_kg * G * angle.cos();
        let gravity = self.mass_kg * G * angle.sin();
        let drag = 0.5 * self.air_density * self.cda_m2 * speed_mps * speed_mps;
        rolling + gravity + drag
    }

    /// Power needed to hold `speed` on `grade`, in watts at the pedals.
    pub fn power_for_speed_w(&self, speed_mps: f32, grade: f32) -> f32 {
        self.resistance_n(speed_mps, grade) * speed_mps / self.drivetrain_efficiency
    }

    /// The speed `power_w` holds on `grade` once the bike has settled, m/s,
    /// up to `max_mps` (a descent is not ridden flat out). Below the speed
    /// sought the power needed is less than the power given, above it more:
    /// it is found by halving.
    pub fn steady_speed_mps(&self, power_w: f32, grade: f32, max_mps: f32) -> f32 {
        let (mut low, mut high) = (0.0_f32, max_mps);
        if self.power_for_speed_w(high, grade) <= power_w {
            return high;
        }
        for _ in 0..40 {
            let mid = 0.5 * (low + high);
            if self.power_for_speed_w(mid, grade) < power_w {
                low = mid;
            } else {
                high = mid;
            }
        }
        0.5 * (low + high)
    }
}

/// Below this speed the pedalling force is computed as if the rider
/// already rolled at it, so that power can start the bike from rest.
const MIN_PROPULSION_SPEED: f32 = 0.5;

/// Deceleration of full braking, m/s²: firm, well short of a skid.
pub const MAX_BRAKING: f32 = 3.5;

/// Longest physics step; longer frames are cut into several steps.
const MAX_STEP_S: f32 = 1.0 / 120.0;

/// Where a rider is and how fast they go.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Motion {
    pub speed_mps: f32,
    /// Distance covered since the start, m.
    pub distance_m: f64,
    /// Riding time since the start, s.
    pub elapsed_s: f64,
}

impl Motion {
    /// Advances by `dt` seconds with the rider pushing `power_w` on
    /// `grade`. The rider never rolls backwards, and a stopped bike only
    /// leaves under power.
    pub fn step(&mut self, rider: &Rider, power_w: f32, grade: f32, dt: f32) {
        self.step_braking(rider, power_w, grade, 0.0, dt);
    }

    /// Like [`Motion::step`], with the brakes applied: `brake` from 0
    /// (released) to 1 (full braking, [`MAX_BRAKING`] m/s²).
    pub fn step_braking(&mut self, rider: &Rider, power_w: f32, grade: f32, brake: f32, dt: f32) {
        if dt.is_nan() || dt <= 0.0 {
            return;
        }
        let power = power_w.max(0.0) * rider.drivetrain_efficiency;
        let steps = (dt / MAX_STEP_S).ceil().max(1.0);
        let h = dt / steps;
        for _ in 0..steps as u32 {
            let v = self.speed_mps;
            let drive = power / v.max(MIN_PROPULSION_SPEED);
            let braking = if v > 0.0 {
                brake.clamp(0.0, 1.0) * MAX_BRAKING
            } else {
                0.0
            };
            let accel = (drive - rider.resistance_n(v, grade)) / rider.mass_kg - braking;
            let next = (v + accel * h).max(0.0);
            // A stopped rider stands with a foot on the ground: without
            // power the bike stays where it is. Rolling resistance does
            // not push it backwards, and a descent does not take it away.
            let next = if v == 0.0 && power == 0.0 { 0.0 } else { next };
            self.distance_m += f64::from((v + next) * 0.5 * h);
            self.speed_mps = next;
        }
        self.elapsed_s += f64::from(dt);
    }

    pub fn speed_kmh(&self) -> f32 {
        self.speed_mps * 3.6
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(rider: &Rider, power: f32, grade: f32) -> Motion {
        let mut m = Motion::default();
        for _ in 0..(600 * 60) {
            m.step(rider, power, grade, 1.0 / 60.0);
        }
        m
    }

    #[test]
    fn the_steady_speed_is_where_the_simulation_settles() {
        let rider = Rider::default();
        for (power, grade) in [(200.0, 0.0), (250.0, 0.06), (150.0, -0.03), (80.0, 0.1)] {
            let settled = settle(&rider, power, grade).speed_mps;
            let found = rider.steady_speed_mps(power, grade, 30.0);
            assert!(
                (settled - found).abs() < 0.05,
                "{power} W on {grade}: {settled} settled, {found} found"
            );
        }
        // Down a steep hill, no faster than asked.
        assert_eq!(rider.steady_speed_mps(200.0, -0.12, 16.0), 16.0);
    }

    #[test]
    fn steady_speed_on_the_flat() {
        let rider = Rider::default();
        let kmh = settle(&rider, 200.0, 0.0).speed_kmh();
        assert!((33.0..37.0).contains(&kmh), "{kmh} km/h at 200 W");
        // The steady state is where power balances resistance.
        let v = kmh / 3.6;
        assert!((rider.power_for_speed_w(v, 0.0) - 200.0).abs() < 1.0);
    }

    #[test]
    fn climbing_is_slower() {
        let rider = Rider::default();
        let flat = settle(&rider, 250.0, 0.0).speed_kmh();
        let climb = settle(&rider, 250.0, 0.08).speed_kmh();
        assert!(
            (11.0..14.0).contains(&climb),
            "{climb} km/h at 250 W on 8 %"
        );
        assert!(climb < flat / 2.5);
    }

    #[test]
    fn coasting_stops_and_never_goes_backwards() {
        let rider = Rider::default();
        let mut m = Motion {
            speed_mps: 10.0,
            ..Motion::default()
        };
        for _ in 0..(300 * 60) {
            m.step(&rider, 0.0, 0.0, 1.0 / 60.0);
            assert!(m.speed_mps >= 0.0);
        }
        assert!(m.speed_mps < 0.5);
        let mut m = Motion::default();
        m.step(&rider, 0.0, 0.05, 1.0);
        assert_eq!(m.speed_mps, 0.0);
    }

    #[test]
    fn braking_stops_the_bike() {
        let rider = Rider::default();
        let stop_time = |brake: f32| {
            let mut m = Motion {
                speed_mps: 10.0,
                ..Motion::default()
            };
            let mut t = 0.0;
            while m.speed_mps > 0.0 && t < 60.0 {
                m.step_braking(&rider, 0.0, 0.0, brake, 1.0 / 60.0);
                t += 1.0 / 60.0;
            }
            t
        };
        let full = stop_time(1.0);
        assert!((2.0..3.0).contains(&full), "{full} s at full brake");
        assert!(stop_time(0.4) > full * 1.8);
        // Braking does not push a stopped bike backwards.
        let mut m = Motion::default();
        m.step_braking(&rider, 0.0, 0.0, 1.0, 1.0);
        assert_eq!(m.speed_mps, 0.0);
    }

    #[test]
    fn a_stopped_bike_waits_for_its_rider_on_a_descent() {
        let rider = Rider::default();
        // Stopped on a descent: a foot on the ground, the bike stays.
        let mut m = Motion::default();
        m.step(&rider, 0.0, -0.06, 5.0);
        assert_eq!((m.speed_mps, m.distance_m), (0.0, 0.0));
        // Braked to a stop there, it stays too once the brakes are let go.
        let mut m = Motion {
            speed_mps: 6.0,
            ..Motion::default()
        };
        m.step_braking(&rider, 0.0, -0.06, 1.0, 5.0);
        assert_eq!(m.speed_mps, 0.0);
        let stopped_at = m.distance_m;
        m.step(&rider, 0.0, -0.06, 5.0);
        assert_eq!((m.speed_mps, m.distance_m), (0.0, stopped_at));
        // A push on the pedals, and the slope helps.
        m.step(&rider, 100.0, -0.06, 1.0);
        let pushed = m.speed_mps;
        assert!(pushed > 1.0, "{pushed}");
        // Rolling, the bike gains speed without pedalling.
        m.step(&rider, 0.0, -0.06, 5.0);
        assert!(m.speed_mps > pushed + 1.0, "{}", m.speed_mps);
    }

    #[test]
    fn power_starts_the_bike() {
        let mut m = Motion::default();
        for _ in 0..60 {
            m.step(&Rider::default(), 300.0, 0.0, 1.0 / 60.0);
        }
        assert!(m.speed_mps > 2.0, "{} m/s after 1 s at 300 W", m.speed_mps);
        assert!((m.elapsed_s - 1.0).abs() < 1e-6);
        assert!(m.distance_m > 0.5);
    }

    #[test]
    fn frame_rate_does_not_change_the_result() {
        let rider = Rider::default();
        let mut slow = Motion::default();
        let mut fast = Motion::default();
        for _ in 0..(30 * 20) {
            slow.step(&rider, 250.0, 0.0, 1.0 / 20.0);
        }
        for _ in 0..(30 * 144) {
            fast.step(&rider, 250.0, 0.0, 1.0 / 144.0);
        }
        assert!((slow.distance_m - fast.distance_m).abs() < 1.0);
        assert!((slow.speed_mps - fast.speed_mps).abs() < 0.05);
    }
}
