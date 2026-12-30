//! The pads plugged in to this PC, for telling which of them is in its
//! player's hands (`InHand`), on either side of a session.

use crate::core::coop::in_hand::InHand;
use crate::core::pad_layout::{Pad, Player, INPUTS};
use crate::pads;
use crate::raw_input;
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

/// How long after the last press on another pad it is still held to be the one
/// in the host's hands. It may be another player's here, or have been knocked.
const ANOTHER_STAYS: Duration = Duration::from_secs(15);

/// The keys that work Omoio's own screens, so a press on one doesn't say that
/// the keyboard is what they play on.
const SCREEN_KEYS: [&str; 7] = ["Enter", "NumpadEnter", "Space", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"];

/// The buttons held on a pad, a bit for each. Without the sticks, which can
/// wander on a pad nobody holds. On the keyboard the keys, while they are
/// `typed` for Omoio or the game.
fn buttons(player: &Player, typed: bool) -> u64 {
    if player.pad.is_keyboard() {
        let keys = INPUTS.iter().flat_map(|place| player.keys(place)).filter(|key| !SCREEN_KEYS.contains(key));
        return if typed { raw_input::held(keys) } else { 0 };
    }
    let held = pads::held(&player.pad.device).unwrap_or_default();
    let buttons = INPUTS.iter().filter(|place| !place.contains(' '));
    buttons.enumerate().filter(|(_, place)| held.contains(place)).map(|(at, _)| 1u64 << at).sum()
}

/// Which of the host's own pads is in their hands, or the keyboard, where that
/// is player 1's: a press on a pad takes the game from it and a key takes it
/// back.
#[derive(Default)]
pub(super) struct OwnPads {
    hand: InHand,
    own: Option<Player>,
    others: Vec<Player>,
    looked: Option<Instant>,
    /// Player 1's own has been pressed, so nothing is left to find out.
    own_pressed: bool,
    another_at: Option<Instant>,
}

impl OwnPads {
    /// Told every few moments. `players` gives those the pads are told apart
    /// by, `may` whether one can be played on, and `typed` whether the keys
    /// are pressed for Omoio or the game. Says whether anything is held on
    /// the one in their hands.
    pub fn look(&mut self, players: impl FnOnce() -> Vec<Player>, may: impl Fn(&Player) -> bool, typed: bool) -> bool {
        if self.looked.is_none_or(|looked| looked.elapsed() >= LOOK_UP_EVERY) {
            (self.own, self.others) = who_is_here(&players(), None);
            self.others.retain(may);
            self.looked = Some(Instant::now());
        }
        self.hand.hear(self.own.as_ref(), &self.others, |player| buttons(player, typed));
        self.own_pressed |= self.own.as_ref().is_some_and(|own| buttons(own, typed) != 0);
        self.in_hand().is_some_and(|player| buttons(player, typed) != 0)
    }

    pub fn in_hand(&self) -> Option<&Player> {
        self.hand.holds(self.own.as_ref(), &self.others)
    }

    /// Whether they press another pad than player 1's, and never that one.
    /// Asks Windows nothing more once they have. Not where Omoio can't hear
    /// player 1's in the game, since they may be playing on it.
    pub fn is_another(&mut self, players: impl FnOnce() -> Vec<Player>, typed: bool) -> bool {
        if self.own_pressed {
            return false;
        }
        let held = self.look(players, |_| true, typed);
        let another = held && self.in_hand().is_some_and(|player| Some(player) != self.own.as_ref());
        let lately = self.lately(another, Instant::now());
        lately && !self.own_pressed && self.own.as_ref().is_none_or(pads::can_pass)
    }

    fn lately(&mut self, another: bool, now: Instant) -> bool {
        if another {
            self.another_at = Some(now);
        }
        self.another_at.is_some_and(|at| now.saturating_duration_since(at) < ANOTHER_STAYS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_on_another_pad_is_forgotten_after_a_while() {
        let (mut pads, began) = (OwnPads::default(), Instant::now());
        let after = |secs| began + Duration::from_secs(secs);
        assert!(!pads.lately(false, began));
        assert!(pads.lately(true, began) && pads.lately(false, after(14)) && !pads.lately(false, after(15)));
        assert!(pads.lately(true, after(20)) && pads.lately(false, after(34)));
    }
}
