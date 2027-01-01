//! A friend can't be shown the game from a PC with Linux yet (coop/capture.rs).

use super::peer::Out;
use super::{Running, Trouble};
use crate::core::coop::rate::Setting;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Sent,
    Slow,
    Hidden,
    Ended(Trouble),
}

/// A thread may be put before others only with rights a player's program
/// hasn't got (sched(7)).
pub(super) fn go_first() {}

pub fn picture(_window: isize, _pid: u32, _setting: Arc<Mutex<Setting>>, _out: Arc<dyn Out>) -> Result<Running, Trouble> {
    Err(Trouble::NoCapture)
}
