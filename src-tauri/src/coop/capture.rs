//! Captures the game's window, that window and nothing else on the screen.

#![expect(unused_variables, reason = "the bodies marked todo")]

use super::peer::Out;
use super::{Running, Trouble};
use crate::core::coop::rate::Setting;
use std::sync::{Arc, Mutex};

/// Sends the picture of `window` to `out` as `setting` says, which may change
/// meanwhile. The window must be process `pid`'s, the emulator's.
pub fn picture(window: isize, pid: u32, setting: Arc<Mutex<Setting>>, out: Arc<dyn Out>) -> Result<Running, Trouble> {
    todo!()
}
