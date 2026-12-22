//! A pad's state as the emulators that read it over DSU see it (dsu.rs), and
//! as a friend's pad travels between two PCs (coop/pad.rs).

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PadState {
    /// Sixteen buttons, numbered as `keyboard_pad::Output::Button`: the
    /// first packet byte from bit 0, then the second from bit 8.
    pub buttons: u16,
    /// Left stick across and up, right stick across and up, 128 at rest.
    pub sticks: [u8; 4],
    /// Left and right trigger, 0 at rest to 255 all the way down.
    pub triggers: [u8; 2],
    /// Turning, pitch, yaw and roll, in degrees a second.
    pub gyro: [f32; 3],
}

impl PadState {
    pub fn rest() -> Self {
        PadState {
            buttons: 0,
            sticks: [128; 4],
            triggers: [0; 2],
            gyro: [0.0; 3],
        }
    }
}
