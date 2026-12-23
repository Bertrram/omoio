//! A pad's state as an Xbox 360 pad reports it, for the one Omoio plugs in
//! for a friend in a PS3 game (coop/xbox_pad.rs). It is `XUSB_REPORT` in
//! ViGEm's `Common.h`, laid out as Windows' own `XINPUT_GAMEPAD`:
//!
//! | At | What |
//! |---|---|
//! | 0 | buttons, u16 |
//! | 2 | left and right trigger, 2 x u8 |
//! | 4 | left stick across and up, right stick across and up, 4 x i16 |
//!
//! Numbers are little-endian, with right and up positive.

use crate::core::pad_state::PadState;

/// Each button by its bit in `PadState::buttons` and by its Xbox one, the
/// same place on both pads: Cross is A, Share is Back. Guide has no bit in a
/// `PadState`, so it is never sent: Windows and Steam open menus of their own
/// on it.
const BUTTONS: [(u16, u16); 14] = [
    (0, 0x0020),  // Back
    (1, 0x0040),  // left stick
    (2, 0x0080),  // right stick
    (3, 0x0010),  // Start
    (4, 0x0001),  // up
    (5, 0x0008),  // right
    (6, 0x0002),  // down
    (7, 0x0004),  // left
    (10, 0x0100), // LB
    (11, 0x0200), // RB
    (12, 0x8000), // Y
    (13, 0x2000), // B
    (14, 0x1000), // A
    (15, 0x4000), // X
];

/// The bits of L2 and R2, which on an Xbox pad are only triggers.
const TRIGGERS: [u16; 2] = [8, 9];

pub fn report(state: &PadState) -> [u8; 12] {
    let held = |bit: u16| state.buttons & 1 << bit != 0;
    let buttons = BUTTONS.iter().filter(|(bit, _)| held(*bit)).fold(0u16, |all, (_, xbox)| all | xbox);
    // A key has no way to go, only the button.
    let [left, right] = state.triggers;
    let [l2, r2] = TRIGGERS.map(held);
    let pulled = |value: u8, button: bool| if value == 0 && button { u8::MAX } else { value };
    let [b0, b1] = buttons.to_le_bytes();
    let [[lx0, lx1], [ly0, ly1], [rx0, rx1], [ry0, ry1]] = state.sticks.map(|value| stick(value).to_le_bytes());
    [b0, b1, pulled(left, l2), pulled(right, r2), lx0, lx1, ly0, ly1, rx0, rx1, ry0, ry1]
}

/// 0 to 255 as the whole of an i16, with 128 exactly in the middle.
fn stick(value: u8) -> i16 {
    let from_middle = i32::from(value) - 128;
    let reach = if from_middle < 0 { from_middle * 256 } else { from_middle * i32::from(i16::MAX) / 127 };
    reach.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::keyboard_pad::{output, Output};

    fn buttons_of(state: &PadState) -> u16 {
        let sent = report(state);
        u16::from_le_bytes([sent[0], sent[1]])
    }

    fn sticks_of(sticks: [u8; 4]) -> [i16; 4] {
        let sent = report(&PadState { sticks, ..PadState::rest() });
        std::array::from_fn(|at| i16::from_le_bytes([sent[4 + at * 2], sent[5 + at * 2]]))
    }

    #[test]
    fn a_pad_at_rest_is_all_zeros() {
        assert_eq!(report(&PadState::rest()), [0; 12]);
    }

    /// The numbers are Windows' own (`XINPUT_GAMEPAD_A` and the rest,
    /// Xinput.h).
    #[test]
    fn every_button_lands_in_its_own_place() {
        let places = [
            ("Up", 0x0001), ("Down", 0x0002), ("Left", 0x0004), ("Right", 0x0008), ("Start", 0x0010),
            ("Back", 0x0020), ("LS", 0x0040), ("RS", 0x0080), ("LB", 0x0100), ("RB", 0x0200),
            ("South", 0x1000), ("East", 0x2000), ("West", 0x4000), ("North", 0x8000), ("LT", 0), ("RT", 0),
        ];
        for (place, xbox) in places {
            let Some(Output::Button(bit)) = output(place) else { panic!("{place} is no button") };
            assert_eq!(buttons_of(&PadState { buttons: 1 << bit, ..PadState::rest() }), xbox, "{place}");
        }
    }

    #[test]
    fn guide_is_never_sent() {
        for buttons in 0..=u16::MAX {
            assert_eq!(buttons_of(&PadState { buttons, ..PadState::rest() }) & 0x0400, 0);
        }
    }

    #[test]
    fn sticks_reach_both_ends_and_rest_in_the_middle() {
        assert_eq!(sticks_of([0, 255, 128, 129]), [i16::MIN, i16::MAX, 0, 258]);
        assert!((0..255).all(|value| stick(value) < stick(value + 1)));
    }

    #[test]
    fn triggers_go_as_far_as_they_are_pulled() {
        let pulled = |buttons, triggers| report(&PadState { buttons, triggers, ..PadState::rest() })[2..4].to_vec();
        assert_eq!(pulled(0, [90, 0]), [90, 0]);
        assert_eq!(pulled(1 << 8, [90, 0]), [90, 0], "half way stays half way");
        assert_eq!(pulled(1 << 9, [0, 0]), [0, 255], "a key pulls it all the way");
    }
}
