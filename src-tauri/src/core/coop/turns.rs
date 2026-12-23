//! The two ways to play with a friend, and whose turn it is when the two pass
//! one controller between them.

use crate::core::pad_state::{LetGo, PadState};
use serde::{Deserialize, Serialize};

/// How the host and the friend play. The host picks it before the game
/// starts, since player 1 is wired differently in each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Way {
    /// The friend is player 2.
    Two,
    /// One controller, player 1's, passed between the two.
    Turns,
}

/// Who has the controller in `Way::Turns`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Turn {
    #[default]
    Host,
    Friend,
}

/// How long the friend may be silent on their turn before the host gets the
/// controller back, which is then the host's until it is given again
/// (`FriendPad::quiet_for`).
pub const TAKEN_BACK_AFTER: std::time::Duration = std::time::Duration::from_secs(3);

/// One controller between two players. It starts with the host.
#[derive(Debug, Default)]
pub struct Turns {
    now: Turn,
    /// Passed since the last state the game saw.
    passed: bool,
    gate: LetGo,
}

impl Turns {
    pub fn pass(&mut self, to: Turn) {
        self.passed |= self.now != to;
        self.now = to;
    }

    pub fn now(&self) -> Turn {
        self.now
    }

    /// The pad as the game should see it. Between two players there is one
    /// state at rest, and a button held through the change counts for nobody
    /// until it is let go.
    pub fn play(&mut self, host: &PadState, friend: &PadState) -> PadState {
        if std::mem::take(&mut self.passed) {
            self.gate.shut();
            return PadState::rest();
        }
        self.gate.play(match self.now {
            Turn::Host => host,
            Turn::Friend => friend,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holding(buttons: u16) -> PadState {
        PadState { buttons, ..PadState::rest() }
    }

    #[test]
    fn the_host_has_the_controller_first() {
        let mut turns = Turns::default();
        assert_eq!(turns.now(), Turn::Host);
        assert_eq!(turns.play(&holding(1), &holding(2)), holding(1));
        turns.pass(Turn::Friend);
        assert_eq!(turns.now(), Turn::Friend);
    }

    #[test]
    fn no_press_crosses_a_hundred_changes_with_buttons_held_at_both_ends() {
        let mut turns = Turns::default();
        let (host, friend) = (holding(0b01), holding(0b10));
        assert_eq!(turns.play(&host, &friend), host);
        for change in 0..100 {
            let (to, theirs) = if change % 2 == 0 { (Turn::Friend, friend) } else { (Turn::Host, host) };
            turns.pass(to);
            for _ in 0..3 {
                assert_eq!(turns.play(&host, &friend), PadState::rest(), "change {change}");
            }
            // Let go and pressed again, it is theirs.
            assert_eq!(turns.play(&PadState::rest(), &PadState::rest()), PadState::rest());
            assert_eq!(turns.play(&host, &friend), theirs, "change {change}");
        }
    }

    #[test]
    fn given_and_taken_back_at_once_still_rests() {
        let mut turns = Turns::default();
        turns.play(&holding(1), &PadState::rest());
        turns.pass(Turn::Friend);
        turns.pass(Turn::Host);
        assert_eq!(turns.play(&holding(1), &PadState::rest()), PadState::rest());
        assert_eq!(turns.play(&holding(1), &PadState::rest()), PadState::rest(), "held through it");
        turns.pass(Turn::Host);
        assert_eq!(turns.play(&holding(3), &PadState::rest()), holding(2), "theirs already, nothing changes");
    }
}
