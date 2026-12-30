//! The pads plugged in to this PC, for telling which of them is in its
//! player's hands (`InHand`), on either side of a session.

use crate::core::coop::in_hand::InHand;
use crate::core::pad_layout::{Pad, Player, INPUTS};
use crate::pads;
use std::time::{Duration, Instant};

/// How often it is looked up which pads are here.
pub(super) const LOOK_UP_EVERY: Duration = Duration::from_secs(1);

/// Player 1 of `players`, when they are here, and every other pad here and
/// what is in `also`, each in its player's layout.
pub(super) fn who_is_here(players: &[Player], also: Option<Pad>) -> (Option<Player>, Vec<Player>) {
    let connected = pads::connected();
    let here = |pad: &Pad| pad.is_keyboard() || connected.iter().any(|other| other.device == pad.device);
    let own = players.first().filter(|player| here(&player.pad)).cloned();
    let is_own = |pad: &Pad| own.as_ref().is_some_and(|own| own.pad.device == pad.device);
    let laid_out = |pad: Pad| players.iter().find(|player| player.pad.device == pad.device).cloned().unwrap_or_else(|| Player::on(pad));
    let others = pads::to_press().into_iter().chain(also).filter(|pad| !is_own(pad)).map(laid_out).collect();
    (own, others)
}

/// The buttons held on a pad, a bit for each. Without the sticks, which can
/// wander on a pad nobody holds.
pub(super) fn buttons(player: &Player) -> u64 {
    let held = pads::held(&player.pad.device).unwrap_or_default();
    let buttons = INPUTS.iter().filter(|place| !place.contains(' '));
    buttons.enumerate().filter(|(_, place)| held.contains(place)).map(|(at, _)| 1u64 << at).sum()
}

/// Which of the host's own pads is in their hands. The keyboard isn't
/// listened to: a host on it is only taken off it by a press on a pad.
#[derive(Default)]
pub(super) struct OwnPads {
    hand: InHand,
    own: Option<Player>,
    others: Vec<Player>,
    looked: Option<Instant>,
    /// Player 1's own has been pressed, so nothing is left to find out.
    own_pressed: bool,
}

impl OwnPads {
    /// Told every few moments. `players` gives those the pads are told apart
    /// by, and `may` whether one can be played on.
    pub fn look(&mut self, players: impl FnOnce() -> Vec<Player>, may: impl Fn(&Player) -> bool) {
        if self.looked.is_none_or(|looked| looked.elapsed() >= LOOK_UP_EVERY) {
            (self.own, self.others) = who_is_here(&players(), None);
            self.others.retain(may);
            self.looked = Some(Instant::now());
        }
        self.hand.hear(self.own.as_ref(), &self.others, buttons);
        self.own_pressed |= self.own.as_ref().is_some_and(|own| buttons(own) != 0);
    }

    pub fn in_hand(&self) -> Option<&Player> {
        self.hand.holds(self.own.as_ref(), &self.others)
    }

    /// Whether they have pressed another pad than player 1's, and never that
    /// one. Asks Windows nothing more once they have.
    pub fn is_another(&mut self, players: impl FnOnce() -> Vec<Player>) -> bool {
        if !self.own_pressed {
            self.look(players, |_| true);
        }
        !self.own_pressed && self.in_hand().is_some_and(|player| Some(player) != self.own.as_ref())
    }
}
