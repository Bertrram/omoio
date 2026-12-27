//! Which controller on a friend's PC they play on, where there are several.
//!
//! It is player 1's, as in a game of their own. But Windows can list a device
//! that is no controller in anyone's hands, and one that was alone when Omoio
//! first saw it has player 1's place for good. The controller plugged in after
//! it was then another player's, and no press on it reached the host's game
//! (Discord, ticket 83). So until player 1's has been pressed, a press on
//! another one makes that the friend's.

use crate::core::pad_layout::Player;

#[derive(Default)]
pub struct InHand {
    /// Player 1's pad, by its device.
    own: Option<String>,
    own_pressed: bool,
    /// The other pad that was pressed.
    picked: Option<String>,
    /// The pads seen with nothing held. One that is held from the start may
    /// be stuck, and is no press.
    rested: Vec<String>,
}

impl InHand {
    /// Told every few moments of player 1, when their pad is here, and of the
    /// `others` here, with whether anything on a pad is `pressed` now.
    pub fn hear(&mut self, own: Option<&Player>, others: &[Player], pressed: impl Fn(&Player) -> bool) {
        let device = own.map(|player| player.pad.device.clone());
        if self.own != device {
            (self.own, self.own_pressed) = (device, false);
        }
        // Someone who plays on the keyboard has chosen it.
        if (self.own_pressed && self.picked.is_none()) || own.is_some_and(|player| player.pad.is_keyboard()) {
            return;
        }
        if own.is_some_and(|player| self.is_press(player, &pressed)) {
            (self.own_pressed, self.picked) = (true, None);
        } else if self.picked.is_none() {
            for other in others {
                if self.is_press(other, &pressed) {
                    self.picked = Some(other.pad.device.clone());
                    break;
                }
            }
        }
    }

    fn is_press(&mut self, player: &Player, pressed: impl Fn(&Player) -> bool) -> bool {
        let device = &player.pad.device;
        let rested = self.rested.contains(device);
        if pressed(player) {
            return rested;
        }
        if !rested {
            self.rested.push(device.clone());
        }
        false
    }

    /// The player the friend plays as now. A pad that drops out for a moment
    /// is theirs again when it is back.
    pub fn holds<'a>(&self, own: Option<&'a Player>, others: &'a [Player]) -> Option<&'a Player> {
        if own.is_some_and(|player| player.pad.is_keyboard()) {
            return own;
        }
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

    fn holds(hand: &InHand, own: &Player, others: &[Player]) -> String {
        hand.holds(Some(own), others).unwrap().pad.device.clone()
    }

    #[test]
    fn a_press_on_the_pad_in_the_hands_takes_it_from_a_device_nobody_presses() {
        let (listed, ps4) = (on("HID-compliant game controller 0"), [on("PS4 Controller 0")]);
        let mut hand = InHand::default();
        hand.hear(Some(&listed), &ps4, |_| false);
        assert_eq!(holds(&hand, &listed, &ps4), listed.pad.device);
        hand.hear(Some(&listed), &ps4, |pad| *pad == ps4[0]);
        assert_eq!(holds(&hand, &listed, &ps4), ps4[0].pad.device);
        // It drops out and comes back.
        hand.hear(Some(&listed), &[], |_| false);
        assert_eq!(holds(&hand, &listed, &[]), listed.pad.device);
        hand.hear(Some(&listed), &ps4, |_| false);
        assert_eq!(holds(&hand, &listed, &ps4), ps4[0].pad.device);
    }

    #[test]
    fn player_ones_own_pad_stays_theirs_and_can_be_taken_up_again() {
        let (own, other) = (on("XInput Pad #1"), [on("XInput Pad #2")]);
        let mut hand = InHand::default();
        hand.hear(Some(&own), &other, |_| false);
        hand.hear(Some(&own), &other, |pad| *pad == other[0]);
        assert_eq!(holds(&hand, &own, &other), other[0].pad.device);
        hand.hear(Some(&own), &other, |pad| *pad == own);
        assert_eq!(holds(&hand, &own, &other), own.pad.device);
        hand.hear(Some(&own), &other, |_| false);
        hand.hear(Some(&own), &other, |pad| *pad == other[0]);
        assert_eq!(holds(&hand, &own, &other), own.pad.device, "someone else's pad doesn't take it");
    }

    #[test]
    fn a_stuck_pad_and_a_chosen_keyboard_change_nothing() {
        let (own, stuck) = (on("XInput Pad #1"), [on("HID-compliant game controller 0")]);
        let mut hand = InHand::default();
        for _ in 0..3 {
            hand.hear(Some(&own), &stuck, |pad| *pad == stuck[0]);
        }
        assert_eq!(holds(&hand, &own, &stuck), own.pad.device);
        let keyboard = Player::on(Pad::keyboard());
        let mut hand = InHand::default();
        hand.hear(Some(&keyboard), &stuck, |_| false);
        hand.hear(Some(&keyboard), &stuck, |_| true);
        assert_eq!(hand.holds(Some(&keyboard), &stuck), Some(&keyboard));
    }
}
