//! Which controller on a friend's PC they play on, where there are several.
//!
//! It is player 1's, as in a game of their own. But Windows can list a device
//! that is no controller in anyone's hands, and one that was alone when Omoio
//! first saw it has player 1's place for good. The controller plugged in after
//! it was then another player's, and no press on it reached the host's game
//! (Discord, ticket 83). So until player 1's has been pressed, a press on
//! another one makes that the friend's.
//!
//! The keyboard and a pad can take the game from each other at any time, since
//! both are there and only one of them was player 1's: a press on a pad takes
//! it from the keyboard, and a key takes it from a pad.

use crate::core::pad_layout::Player;
use std::collections::HashMap;

/// The bits of what is held that are buttons. The one above them is anything
/// at all, a stick pushed far among it.
const BUTTONS: u64 = 0xFFFF;
const ANYTHING: u64 = 1 << 16;

/// What is held on a pad, for `InHand::hear`.
pub fn held_on(buttons: u16, anything: bool) -> u64 {
    u64::from(buttons) | if anything { ANYTHING } else { 0 }
}

#[derive(Default)]
pub struct InHand {
    /// Player 1's pad, by its device.
    own: Option<String>,
    own_pressed: bool,
    /// The other one that was pressed.
    picked: Option<String>,
    /// What was held on each at the look before. What is held from the start
    /// may be stuck, and is no press.
    held: HashMap<String, u64>,
}

impl InHand {
    /// Told every few moments of player 1, when their pad is here, and of the
    /// `others` here, with what is `held` on one now, a bit for each button
    /// or key.
    pub fn hear(&mut self, own: Option<&Player>, others: &[Player], held: impl Fn(&Player) -> u64) {
        let device = own.map(|player| player.pad.device.clone());
        if self.own != device {
            (self.own, self.own_pressed) = (device, false);
        }
        let on_keys = self.holds(own, others).is_some_and(|player| player.pad.is_keyboard());
        let (keys, pads): (Vec<&Player>, Vec<&Player>) = own.into_iter().chain(others).partition(|player| player.pad.is_keyboard());
        // Every one is looked at each time, so none is late to be heard.
        let before = &mut self.held;
        let mut went_down = |player: &Player| {
            let now = held(player);
            before.insert(player.pad.device.clone(), now).map_or(0, |was| now & !was)
        };
        // A stick that wanders takes nothing from someone on the keyboard.
        let counts = if on_keys { BUTTONS } else { u64::MAX };
        let pressed: Vec<&Player> = pads.into_iter().filter(|pad| went_down(pad) & counts != 0).collect();
        let key = keys.into_iter().find(|keys| went_down(keys) != 0);

        let is_own = |player: &Player| self.own.as_ref() == Some(&player.pad.device);
        let own_pad_known = self.own_pressed && own.is_some_and(|player| !player.pad.is_keyboard());
        let in_hand = self.holds(own, others).filter(|player| !player.pad.is_keyboard());
        // Only a picked pad that is here keeps the others out. One that is
        // gone may be the same pad, back under another name.
        let others_may = !own_pad_known && in_hand.is_none_or(is_own);
        // Steam and others can press keys of their own for what a pad does,
        // so no key counts while something on the pad in hand is held.
        let busy = in_hand.and_then(|player| self.held.get(&player.pad.device)).is_some_and(|&held| held != 0);
        let taker = pressed.into_iter().find(|pad| is_own(pad) || others_may).or(key.filter(|_| !busy));
        if let Some(player) = taker {
            if is_own(player) {
                (self.own_pressed, self.picked) = (true, None);
            } else {
                self.picked = Some(player.pad.device.clone());
            }
        }
    }

    /// Told while the friend is in another window: what is held as they come
    /// back was pressed there.
    pub fn look_away(&mut self) {
        self.held.clear();
    }

    /// The player the friend plays as now. A pad that drops out for a moment
    /// is theirs again when it is back.
    pub fn holds<'a>(&self, own: Option<&'a Player>, others: &'a [Player]) -> Option<&'a Player> {
        others.iter().find(|other| self.picked.as_ref() == Some(&other.pad.device)).or(own)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::pad_layout::Pad;

    fn on(device: &str) -> Player {
        Player::on(Pad { device: device.to_string(), ..Pad::none() })
    }

    /// One button held on `it`, and nothing on any other.
    fn down(pad: &Player, it: &Player) -> u64 {
        if pad == it { held_on(1, true) } else { 0 }
    }

    fn holds(hand: &InHand, own: &Player, others: &[Player]) -> String {
        hand.holds(Some(own), others).unwrap().pad.device.clone()
    }

    #[test]
    fn a_press_on_the_pad_in_the_hands_takes_it_from_a_device_nobody_presses() {
        let (listed, ps4) = (on("HID-compliant game controller 0"), [on("PS4 Controller 0")]);
        let mut hand = InHand::default();
        hand.hear(Some(&listed), &ps4, |_| 0);
        assert_eq!(holds(&hand, &listed, &ps4), listed.pad.device);
        hand.hear(Some(&listed), &ps4, |pad| down(pad, &ps4[0]));
        assert_eq!(holds(&hand, &listed, &ps4), ps4[0].pad.device);
        // It drops out and comes back.
        hand.hear(Some(&listed), &[], |_| 0);
        assert_eq!(holds(&hand, &listed, &[]), listed.pad.device);
        hand.hear(Some(&listed), &ps4, |_| 0);
        assert_eq!(holds(&hand, &listed, &ps4), ps4[0].pad.device);
    }

    #[test]
    fn player_ones_own_pad_stays_theirs_and_can_be_taken_up_again() {
        let (own, other) = (on("XInput Pad #1"), [on("XInput Pad #2")]);
        let mut hand = InHand::default();
        hand.hear(Some(&own), &other, |_| 0);
        hand.hear(Some(&own), &other, |pad| down(pad, &other[0]));
        assert_eq!(holds(&hand, &own, &other), other[0].pad.device);
        hand.hear(Some(&own), &other, |pad| down(pad, &own));
        assert_eq!(holds(&hand, &own, &other), own.pad.device);
        hand.hear(Some(&own), &other, |_| 0);
        hand.hear(Some(&own), &other, |pad| down(pad, &other[0]));
        assert_eq!(holds(&hand, &own, &other), own.pad.device, "someone else's pad doesn't take it");
    }

    #[test]
    fn a_stuck_pad_changes_nothing() {
        let (own, stuck) = (on("XInput Pad #1"), [on("HID-compliant game controller 0")]);
        let mut hand = InHand::default();
        for _ in 0..3 {
            hand.hear(Some(&own), &stuck, |pad| down(pad, &stuck[0]));
        }
        assert_eq!(holds(&hand, &own, &stuck), own.pad.device);
    }

    #[test]
    fn a_pad_and_the_keyboard_take_the_game_from_each_other() {
        let (pad, keys) = (on("PS4 Controller 0"), Player::on(Pad::keyboard()));
        for (own, other) in [(&keys, &pad), (&pad, &keys)] {
            let others = [other.clone()];
            let mut hand = InHand::default();
            hand.hear(Some(own), &others, |_| 0);
            assert_eq!(holds(&hand, own, &others), own.pad.device);
            for pressed in [own, other, own, other] {
                hand.hear(Some(own), &others, |player| down(player, pressed));
                hand.hear(Some(own), &others, |_| 0);
                assert_eq!(holds(&hand, own, &others), pressed.pad.device);
            }
        }
        // Player 1's pad is out, and the keyboard is still there.
        let mut hand = InHand::default();
        hand.hear(None, std::slice::from_ref(&keys), |_| 0);
        hand.hear(None, std::slice::from_ref(&keys), |_| 1);
        assert_eq!(hand.holds(None, std::slice::from_ref(&keys)), Some(&keys));
    }

    #[test]
    fn a_pad_takes_the_game_once_the_picked_one_is_gone() {
        let (first, second) = (on("XInput Pad #1"), on("XInput Pad #2"));
        for own in [Player::on(Pad::keyboard()), on("HID-compliant game controller 0")] {
            let mut hand = InHand::default();
            let both = [first.clone(), second.clone()];
            hand.hear(Some(&own), &both, |_| 0);
            hand.hear(Some(&own), &both, |player| down(player, &first));
            hand.hear(Some(&own), &both, |player| down(player, &second));
            assert_eq!(holds(&hand, &own, &both), first.pad.device, "the picked one is here");

            let left = [second.clone()];
            hand.hear(Some(&own), &left, |_| 0);
            assert_eq!(holds(&hand, &own, &left), own.pad.device);
            hand.hear(Some(&own), &left, |player| down(player, &second));
            assert_eq!(holds(&hand, &own, &left), second.pad.device);
        }
    }

    #[test]
    fn neither_takes_the_game_by_what_nobody_pressed() {
        let (keys, pads) = (Player::on(Pad::keyboard()), [on("PS4 Controller 0")]);
        let mut hand = InHand::default();
        hand.hear(Some(&keys), &pads, |_| 0);
        hand.hear(Some(&keys), &pads, |player| if player == &pads[0] { held_on(0, true) } else { 0 });
        assert_eq!(holds(&hand, &keys, &pads), keys.pad.device, "a stick that wanders");

        // A program presses a key for the pad's button, a moment after it.
        hand.hear(Some(&keys), &pads, |player| down(player, &pads[0]));
        hand.hear(Some(&keys), &pads, |_| held_on(1, true));
        hand.hear(Some(&keys), &pads, |player| down(player, &keys));
        assert_eq!(holds(&hand, &keys, &pads), pads[0].pad.device);

        // Held since the friend was in another window.
        hand.look_away();
        hand.hear(Some(&keys), &pads, |player| down(player, &keys));
        assert_eq!(holds(&hand, &keys, &pads), pads[0].pad.device);
    }
}
