//! A pad's state as the emulators that read it over DSU see it (dsu.rs), and
//! as a friend's pad travels between two PCs (coop/pad.rs).

use crate::core::tilt;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PadState {
    /// Sixteen buttons, numbered as `keyboard_pad::Output::Button`: the
    /// first packet byte from bit 0, then the second from bit 8.
    pub buttons: u16,
    /// Left stick across and up, right stick across and up, 128 at rest.
    pub sticks: [u8; 4],
    /// Left and right trigger, 0 at rest to 255 all the way down.
    pub triggers: [u8; 2],
    /// Where down is, in g (core/tilt.rs).
    pub accel: [f32; 3],
    /// Turning, pitch, yaw and roll, in degrees a second.
    pub gyro: [f32; 3],
}

impl PadState {
    pub fn rest() -> Self {
        PadState {
            buttons: 0,
            sticks: [128; 4],
            triggers: [0; 2],
            accel: tilt::LEVEL,
            gyro: [0.0; 3],
        }
    }

    /// Whether a player is pressing something, for a light that says so. A
    /// worn stick or trigger that doesn't rest where it should is no press.
    pub fn is_pressed(&self) -> bool {
        self.buttons != 0
            || self.triggers.iter().any(|&pull| pull > 40)
            || self.sticks.iter().any(|&at| at.abs_diff(128) > 48)
    }
}

/// How far a pad's sticks and triggers are pushed, as the pad itself says.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pushed {
    /// Left stick across and up, right stick across and up, from -1 to 1
    /// with right and up positive.
    pub sticks: [f32; 4],
    /// Left and right trigger, from 0 to 1.
    pub triggers: [f32; 2],
}

/// A stick this far from the middle, or a trigger this far down, counts as
/// held for `LetGo`. A little more than a worn pad gives at rest: Windows
/// takes a stick as at rest up to about 31 of 128 and a trigger up to 30
/// (`XINPUT_GAMEPAD_RIGHT_THUMB_DEADZONE` and
/// `XINPUT_GAMEPAD_TRIGGER_THRESHOLD`, Xinput.h).
const STICK_HELD: u8 = 40;
const TRIGGER_HELD: u8 = 30;

/// Keeps what is held as a pad comes to a game from counting there: each
/// button, trigger and stick waits until it has been let go once. Otherwise
/// the press that closed a menu or passed the controller on would land in
/// the game. Everything else counts at once.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LetGo {
    shut: bool,
    buttons: u16,
    sticks: [bool; 2],
    triggers: [bool; 2],
}

impl LetGo {
    /// The pad is at rest until `play` is next asked for it, and what is held
    /// then has to be let go.
    pub fn shut(&mut self) {
        self.shut = true;
    }

    /// `state` as the game should see it.
    pub fn play(&mut self, state: &PadState) -> PadState {
        let [lx, ly, rx, ry] = state.sticks;
        let pushed = |x: u8, y: u8| x.abs_diff(128) > STICK_HELD || y.abs_diff(128) > STICK_HELD;
        let sticks = [pushed(lx, ly), pushed(rx, ry)];
        let triggers = state.triggers.map(|value| value > TRIGGER_HELD);
        if std::mem::take(&mut self.shut) {
            (self.buttons, self.sticks, self.triggers) = (u16::MAX, [true; 2], [true; 2]);
        }
        self.buttons &= state.buttons;
        for (waits, held) in self.sticks.iter_mut().zip(sticks).chain(self.triggers.iter_mut().zip(triggers)) {
            *waits &= held;
        }
        let mut seen = *state;
        seen.buttons &= !self.buttons;
        for (stick, waits) in seen.sticks.chunks_mut(2).zip(self.sticks) {
            if waits {
                stick.fill(128);
            }
        }
        for (trigger, waits) in seen.triggers.iter_mut().zip(self.triggers) {
            if waits {
                *trigger = 0;
            }
        }
        seen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worn_pad_at_rest_is_no_press() {
        assert!(!PadState::rest().is_pressed());
        assert!(!PadState { sticks: [100, 150, 128, 170], triggers: [12, 0], ..PadState::rest() }.is_pressed());
        for pressed in [
            PadState { buttons: 1 << 15, ..PadState::rest() },
            PadState { sticks: [128, 128, 128, 0], ..PadState::rest() },
            PadState { triggers: [0, 255], ..PadState::rest() },
        ] {
            assert!(pressed.is_pressed());
        }
    }

    #[test]
    fn what_is_held_as_a_pad_comes_in_waits_to_be_let_go() {
        let mut gate = LetGo::default();
        let held = PadState { buttons: 0b101, sticks: [255, 128, 128, 0], triggers: [200, 0], ..PadState::rest() };
        assert_eq!(gate.play(&held), held, "nothing waits until it is shut");
        gate.shut();
        assert_eq!(gate.play(&held), PadState::rest());
        // One button let go, another pressed, the right stick back.
        let next = PadState { buttons: 0b110, sticks: [255, 128, 128, 140], triggers: [200, 90], ..PadState::rest() };
        let seen = gate.play(&next);
        assert_eq!((seen.buttons, seen.sticks, seen.triggers), (0b010, [128, 128, 128, 140], [0, 90]));
        assert_eq!(gate.play(&held).buttons, 0b001, "pressed again it counts, the one still held doesn't");
        gate.play(&PadState::rest());
        assert_eq!(gate.play(&held), held);
    }

    #[test]
    fn a_stick_resting_off_centre_still_counts() {
        let mut gate = LetGo::default();
        gate.shut();
        let worn = PadState { sticks: [150, 110, 128, 128], triggers: [12, 0], ..PadState::rest() };
        assert_eq!(gate.play(&worn), worn);
    }
}
