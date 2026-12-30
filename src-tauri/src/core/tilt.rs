//! How a pad that Omoio plays lies in the hands, as the motion it reports.
//!
//! A real pad says two things: where down is, and how fast it is being
//! turned. Cemu puts the two together, and lets the first pull the second
//! right over time (`MahonySensorFusion`, src/input/motion/Mahony.h, v2.6), so
//! a pad that turns while down stays put is level again soon after, and one
//! turned about its upright axis was never tilted at all. So what is worked
//! out here always agrees: the turning is the one that takes down from where
//! it was to where it is.
//!
//! The axes are the DSU protocol's, as DS4Windows sends them and Cemu's own
//! SDL reader makes them (`SDLControllerProvider::event_thread`,
//! SDLControllerProvider.cpp, v2.6): down is (0, -1, 0) for a pad lying flat,
//! and its first part grows as the right side goes down.

/// Where down is for a pad lying flat.
pub const LEVEL: [f32; 3] = [0.0, -1.0, 0.0];

/// As far as a pad leans, in degrees. Past this nobody sees the GamePad's
/// screen, and the mouse would have a long way back.
const FURTHEST: f32 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// Down, in g.
    pub accel: [f32; 3],
    /// Turning, pitch, yaw and roll, in degrees a second.
    pub gyro: [f32; 3],
}

/// How a pad leans, in degrees, from lying flat.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    /// The right side down.
    pub roll: f32,
    /// The far edge up.
    pub pitch: f32,
}

impl Pose {
    /// Down as Cemu's fusion has it: the protocol's, with the second and
    /// third parts the other way round (`integrate_motion`,
    /// DSUControllerProvider.cpp lines 435 to 441).
    fn down(self) -> [f32; 3] {
        let ((sin_roll, cos_roll), (sin_pitch, cos_pitch)) =
            (self.roll.to_radians().sin_cos(), self.pitch.to_radians().sin_cos());
        [sin_roll, cos_roll * cos_pitch, -cos_roll * sin_pitch]
    }

    /// Leans the pad to `to` over `dt` seconds, turning it to the right about
    /// the upright axis by `yaw` degrees a second meanwhile, and says what
    /// the pad reports of it.
    pub fn move_to(&mut self, to: Pose, yaw: f32, dt: f32) -> Motion {
        let before = self.down();
        *self = Pose { roll: to.roll.clamp(-FURTHEST, FURTHEST), pitch: to.pitch.clamp(-FURTHEST, FURTHEST) };
        let down = self.down();
        let [x, y, z] = down;
        let [bx, by, bz] = before;
        // Down moves by its cross product with the turning, so the turning is
        // the cross product of where it is and where it was.
        let turned = [y * bz - z * by, z * bx - x * bz, x * by - y * bx];
        let mut gyro = down.map(|part| part * yaw);
        if dt > 0.0 {
            for (rate, part) in gyro.iter_mut().zip(turned) {
                *rate += (part / dt).to_degrees();
            }
        }
        Motion { accel: [x, -y, -z], gyro }
    }
}

/// A pad leaned with its right stick: the way the stick is pushed, and level
/// again once it is let go.
#[derive(Clone, Copy, Debug, Default)]
pub struct StickTilt(Pose);

/// How far the stick leans the pad all the way over, how fast it gets there,
/// in degrees and degrees a second, and how far off centre a worn stick may
/// rest. A quick turn of the wrists, by Omoio's own guess.
const BY_STICK: f32 = 45.0;
const AS_FAST: f32 = 240.0;
const DEAD: f32 = 0.15;

impl StickTilt {
    /// The pad `dt` seconds on, with the stick across and up as the protocol
    /// has them, 128 at rest.
    pub fn step(&mut self, across: u8, up: u8, dt: f32) -> Motion {
        let part = |at: u8| (f32::from(at) - 128.0) / 127.0;
        let (across, up) = (part(across), part(up));
        let (across, up) = if across.hypot(up) < DEAD { (0.0, 0.0) } else { (across, up) };
        let most = AS_FAST * dt;
        let toward = |from: f32, to: f32| from + (to - from).clamp(-most, most);
        // Pushed up, the far edge goes down, so whatever rolls on the pad
        // rolls where the stick points.
        let to = Pose { roll: toward(self.0.roll, across * BY_STICK), pitch: toward(self.0.pitch, -up * BY_STICK) };
        self.0.move_to(to, 0.0, dt)
    }

    pub fn level(&mut self) {
        self.0 = Pose::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: f32 = 0.004;

    /// Down as a reader works it out from the turning alone, with `motion`
    /// lasting `dt`: it moves by its cross product with the turning.
    fn carried(down: [f32; 3], motion: &Motion, dt: f32) -> [f32; 3] {
        let [x, y, z] = down;
        let [p, w, r] = motion.gyro.map(f32::to_radians);
        [x + (y * r - z * w) * dt, y + (z * p - x * r) * dt, z + (x * w - y * p) * dt]
    }

    #[test]
    fn a_pad_nobody_leans_lies_flat() {
        assert_eq!(Pose::default().move_to(Pose::default(), 0.0, TICK), Motion { accel: LEVEL, gyro: [0.0; 3] });
        assert_eq!(StickTilt::default().step(128, 128, TICK), Motion { accel: LEVEL, gyro: [0.0; 3] });
    }

    #[test]
    fn the_turning_always_agrees_with_where_down_is() {
        let mut pose = Pose::default();
        let mut told = [0.0, 1.0, 0.0];
        let mut last = pose.move_to(pose, 0.0, TICK);
        for step in 1..=200 {
            let far = step as f32 / 200.0;
            last = pose.move_to(Pose { roll: 40.0 * far, pitch: -25.0 * far }, 90.0, TICK);
            told = carried(told, &last, TICK);
        }
        let [x, y, z] = last.accel;
        for (told, down) in told.iter().zip([x, -y, -z]) {
            assert!((told - down).abs() < 0.03, "{told} for {down}");
        }
    }

    #[test]
    fn right_side_down_and_far_edge_up_are_the_ways_a_real_pad_says_them() {
        let right = Pose::default().move_to(Pose { roll: 30.0, pitch: 0.0 }, 0.0, TICK);
        assert!((right.accel[0] - 0.5).abs() < 0.001 && right.accel[1] < 0.0, "{right:?}");
        let up = Pose::default().move_to(Pose { roll: 0.0, pitch: 30.0 }, 0.0, TICK);
        assert!((up.accel[2] - 0.5).abs() < 0.001 && up.gyro[0] > 0.0, "{up:?}");
        let far = Pose::default().move_to(Pose { roll: 500.0, pitch: 0.0 }, 0.0, TICK);
        assert!((far.accel[0] - FURTHEST.to_radians().sin()).abs() < 0.001, "{far:?}");
    }

    #[test]
    fn the_stick_leans_the_pad_and_letting_go_levels_it() {
        let mut tilt = StickTilt::default();
        let step = |tilt: &mut StickTilt, across, up| (0..100).map(|_| tilt.step(across, up, TICK)).last().unwrap();
        let right = step(&mut tilt, 255, 128);
        assert!((right.accel[0] - 0.707).abs() < 0.01, "{right:?}");
        assert_eq!(right.gyro, [0.0; 3], "held there, it is still");
        let level = step(&mut tilt, 135, 122);
        assert!(level.accel[0].abs() < 0.001, "a worn stick at rest: {level:?}");
        let away = step(&mut tilt, 128, 255);
        assert!(away.accel[2] < -0.7, "far edge down: {away:?}");
    }
}
