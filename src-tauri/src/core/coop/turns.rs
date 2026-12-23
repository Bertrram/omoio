//! The two ways to play with a friend, and whose turn it is when the two pass
//! one controller between them.

#![allow(unused_variables, reason = "`play` has no body yet")]

use crate::core::pad_state::PadState;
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

/// One controller between two players. It starts with the host.
#[derive(Debug, Default)]
pub struct Turns {
    now: Turn,
}

impl Turns {
    pub fn pass(&mut self, to: Turn) {
        self.now = to;
    }

    pub fn now(&self) -> Turn {
        self.now
    }

    /// The pad as the game should see it. Between two players there is at
    /// least one state at rest, and a button held through the change counts
    /// for nobody until it is let go. Always at rest until that is built.
    pub fn play(&mut self, host: &PadState, friend: &PadState) -> PadState {
        PadState::rest()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_has_the_controller_first() {
        let mut turns = Turns::default();
        assert_eq!(turns.now(), Turn::Host);
        turns.pass(Turn::Friend);
        assert_eq!(turns.now(), Turn::Friend);
    }
}
