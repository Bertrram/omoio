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

use super::links::Comes;
use crate::core::pad_state::{LetGo, PadState};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How long without a packet before the friend's pad is at rest. The game must
/// have it at rest within 250 ms, and whoever asks finds out up to 25 later.
pub const SILENCE: Duration = Duration::from_millis(220);

/// After this long without a packet the count may start over, as it does when
/// the friend's Omoio was started again and came back to the same seat.
const COUNT_AGAIN: Duration = Duration::from_secs(1);

const VERSION: u8 = 1;
const AT_REST: u8 = 1;

/// A packet with `state` in it, or with `rest` a pad to be taken as at rest
/// whatever `state` says. A menu of the friend's own is hers to keep out of
/// this, with a `LetGo` before it: the host can't tell it from an idle pad.
pub fn write(state: &PadState, rest: bool, number: u32) -> [u8; 16] {
    let [n0, n1, n2, n3] = number.to_le_bytes();
    let [b0, b1] = state.buttons.to_le_bytes();
    let [lx, ly, rx, ry] = state.sticks;
    let [left, right] = state.triggers;
    [VERSION, u8::from(rest), n0, n1, n2, n3, b0, b1, lx, ly, rx, ry, left, right, 0, 0]
}

/// A packet's number, whether the pad is at rest, and its state. `None` for
/// anything that isn't a pad packet.
fn read(packet: &[u8]) -> Option<(u32, bool, PadState)> {
    let &[VERSION, flags @ (0 | AT_REST), n0, n1, n2, n3, b0, b1, lx, ly, rx, ry, left, right, 0, 0] = packet else {
        return None;
    };
    let state = PadState {
        buttons: u16::from_le_bytes([b0, b1]),
        sticks: [lx, ly, rx, ry],
        triggers: [left, right],
        ..PadState::rest()
    };
    Some((u32::from_le_bytes([n0, n1, n2, n3]), flags == AT_REST, state))
}

struct Heard {
    number: u32,
    at: Instant,
    rest: bool,
    state: PadState,
}

#[derive(Default)]
struct Kept {
    last: Option<Heard>,
    hushed: bool,
    gate: LetGo,
}

/// The friend's pad on the host's side, at rest until it is heard.
#[derive(Default)]
pub struct FriendPad {
    kept: Mutex<Kept>,
}

impl FriendPad {
    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes a packet that came at `now`. False when it is refused: not a pad
    /// packet, or older than one already heard.
    pub fn hear(&self, packet: &[u8], now: Instant) -> bool {
        let Some((number, rest, state)) = read(packet) else {
            return false;
        };
        let mut kept = self.kept();
        // Newer by the shorter way round, so the count may pass its end.
        let old = kept.last.as_ref().is_some_and(|last| {
            (number.wrapping_sub(last.number) as i32) <= 0 && now.saturating_duration_since(last.at) < COUNT_AGAIN
        });
        if old {
            return false;
        }
        let state = if rest { PadState::rest() } else { state };
        kept.last = Some(Heard { number, at: now, rest, state });
        true
    }

    /// Keeps the pad at rest whatever is heard, while the host is in a menu,
    /// the game is hidden or the friend was removed.
    pub fn hush(&self, on: bool) {
        let mut kept = self.kept();
        kept.hushed = on;
        if on {
            kept.gate.shut();
        }
    }

    /// The pad as the game should see it at `now`, at rest after `SILENCE`.
    /// What is held as a hush ends waits to be let go. What is held through
    /// a silence goes on, since she never let go of it.
    pub fn state(&self, now: Instant) -> PadState {
        let mut kept = self.kept();
        if kept.hushed {
            kept.gate.shut();
            return PadState::rest();
        }
        match kept.last.as_ref().filter(|last| now.saturating_duration_since(last.at) < SILENCE).map(|last| last.state) {
            Some(state) => kept.gate.play(&state),
            None => PadState::rest(),
        }
    }

    /// What comes of the pad at `now`, whether or not the game gets it.
    pub fn comes(&self, now: Instant) -> Comes {
        match self.kept().last.as_ref().filter(|last| now.saturating_duration_since(last.at) < SILENCE) {
            None => Comes::Nothing,
            Some(last) if last.rest => Comes::AtRest,
            Some(last) if last.state.is_pressed() => Comes::Pressed,
            Some(_) => Comes::Idle,
        }
    }

    /// How long it has been since the pad was last heard, `None` when it
    /// never was.
    pub fn quiet_for(&self, now: Instant) -> Option<Duration> {
        self.kept().last.as_ref().map(|last| now.saturating_duration_since(last.at))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn holding(buttons: u16) -> PadState {
        PadState { buttons, ..PadState::rest() }
    }

    #[test]
    fn older_packets_are_refused_until_a_second_of_silence() {
        let pad = FriendPad::default();
        let now = Instant::now();
        assert_eq!(pad.quiet_for(now), None);
        assert!(pad.hear(&write(&holding(1), false, 7), now));
        assert!(!pad.hear(&write(&holding(2), false, 7), now), "the same again");
        assert!(!pad.hear(&write(&holding(2), false, 6), now));
        assert_eq!(pad.state(now), holding(1));
        assert!(pad.hear(&write(&holding(2), false, 9), now), "one lost on the way");
        assert!(!pad.hear(&write(&holding(4), false, 0), now + Duration::from_millis(900)));
        let back = now + Duration::from_secs(1);
        assert_eq!(pad.quiet_for(back), Some(Duration::from_secs(1)));
        assert!(pad.hear(&write(&holding(4), false, 0), back), "her Omoio was started again");
        assert_eq!(pad.state(back), holding(4));
    }

    #[test]
    fn the_count_passes_its_end() {
        let pad = FriendPad::default();
        let now = Instant::now();
        assert!(pad.hear(&write(&holding(1), false, u32::MAX), now));
        assert!(pad.hear(&write(&holding(2), false, 0), now));
        assert!(!pad.hear(&write(&holding(1), false, u32::MAX), now));
    }

    #[test]
    fn a_silence_rests_the_pad_and_what_was_held_goes_on_after_it() {
        let pad = FriendPad::default();
        let now = Instant::now();
        pad.hear(&write(&holding(1), false, 1), now);
        assert_eq!(pad.state(now + SILENCE - Duration::from_millis(1)), holding(1));
        assert_eq!(pad.state(now + SILENCE), PadState::rest());
        let back = now + Duration::from_millis(400);
        pad.hear(&write(&holding(1), false, 2), back);
        assert_eq!(pad.state(back), holding(1));
    }

    #[test]
    fn what_comes_is_told_apart_though_the_game_gets_none_of_it() {
        let pad = FriendPad::default();
        let now = Instant::now();
        assert_eq!(pad.comes(now), Comes::Nothing);
        pad.hush(true);
        for (number, state, rest, comes) in [
            (1, holding(1), false, Comes::Pressed),
            (2, PadState::rest(), false, Comes::Idle),
            (3, holding(1), true, Comes::AtRest),
        ] {
            pad.hear(&write(&state, rest, number), now);
            assert_eq!(pad.comes(now), comes);
            assert_eq!(pad.state(now), PadState::rest());
        }
        assert_eq!(pad.comes(now + SILENCE), Comes::Nothing);
    }

    #[test]
    fn what_is_held_as_a_menu_closes_waits_to_be_let_go() {
        let pad = FriendPad::default();
        let now = Instant::now();
        pad.hear(&write(&holding(1), false, 1), now);
        pad.hush(true);
        assert_eq!(pad.state(now), PadState::rest());
        pad.hush(false);
        assert_eq!(pad.state(now), PadState::rest(), "held through it");
        pad.hear(&write(&holding(3), false, 2), now);
        assert_eq!(pad.state(now), holding(2));
        pad.hear(&write(&PadState::rest(), false, 3), now);
        pad.state(now);
        pad.hear(&write(&holding(1), false, 4), now);
        assert_eq!(pad.state(now), holding(1));
        pad.hear(&write(&holding(1), true, 5), now);
        assert_eq!(pad.state(now), PadState::rest(), "said to be at rest");
    }
}
