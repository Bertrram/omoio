//! How much picture the line can carry, from what the friend's side reports
//! ten times a second.

#![expect(unused_variables, reason = "the bodies marked todo")]

use super::code::Place;

/// How the line did since the last report.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    /// The share of packets that never came and couldn't be mended, 0 to 1.
    pub lost: f32,
    /// The share that never came and could.
    pub mended: f32,
    /// How much longer packets took than at the last report, in microseconds.
    pub delay_up_us: i32,
}

/// What to send now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting {
    pub video_kbps: u32,
    /// How many packets one repair packet covers (`repair::Guard::frame`).
    pub k: usize,
    /// 720, or 540 on a slow line.
    pub height: u16,
}

pub struct Rate {}

impl Rate {
    pub fn new(place: Place) -> Self {
        todo!()
    }

    /// What to send after hearing `line` at `at_ms`, by any clock that only
    /// goes forward.
    pub fn hear(&mut self, line: Line, at_ms: u64) -> Setting {
        todo!()
    }
}
