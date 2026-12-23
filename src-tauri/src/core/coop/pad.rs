//! The friend's pad as it travels to the host, 16 bytes at a time:
//!
//! | At | What |
//! |---|---|
//! | 0 | version, 1 |
//! | 1 | flags, bit 0 for a pad at rest |
//! | 2 | the packet's number, u32 |
//! | 6 | buttons, u16, in `PadState`'s order |
//! | 8 | sticks, 4 x u8 |
//! | 12 | left and right trigger, 2 x u8 |
//! | 14 | two zero bytes |
//!
//! Numbers are little-endian. It names no player: the host alone says whose
//! pad this is. Turning isn't sent.

#![expect(unused_variables, reason = "the bodies marked todo")]

use crate::core::pad_state::PadState;
use std::time::{Duration, Instant};

/// How long without a packet before the friend's pad is at rest. The game must
/// have it at rest within 250 ms, and whoever asks finds out up to 25 later.
pub const SILENCE: Duration = Duration::from_millis(220);

pub fn write(state: &PadState, rest: bool, number: u32) -> [u8; 16] {
    todo!()
}

/// The friend's pad on the host's side, at rest until it is heard.
#[derive(Default)]
pub struct FriendPad {}

impl FriendPad {
    /// Takes a packet that came at `now`. False when it is refused: not a pad
    /// packet, or older than one already heard.
    pub fn hear(&self, packet: &[u8], now: Instant) -> bool {
        todo!()
    }

    /// Keeps the pad at rest whatever is heard, while the host is in a menu,
    /// the game is hidden or the friend was removed.
    pub fn hush(&self, on: bool) {
        todo!()
    }

    /// The pad as the game should see it at `now`, at rest after `SILENCE`.
    pub fn state(&self, now: Instant) -> PadState {
        todo!()
    }
}
