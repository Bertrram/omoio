//! What every emulator that takes a friend on Omoio's pad server (dsu.rs)
//! does alike: serving the pads for the game about to start, and saying why
//! two players can't take turns.

use crate::core::coop::turns::Way;
use crate::core::pad_layout::{Pad, Player};
use crate::keyboard_pad::Aim;
use crate::{controllers, coop, dsu, pads};
use tauri::AppHandle;

/// How a friend's pad gets in to a game that runs already and was started
/// without a place for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WayIn {
    /// Plugged in, in the XInput slot the emulator has player 2 waiting on.
    PluggedIn(usize),
    /// Served (dsu.rs), once the emulator is told to connect player 2.
    Served,
}

const NOT_SERVED: &str = "Omoio couldn't put your friend's controller in the game. Start the game again.";

/// Serves the pads Omoio plays for the game about to start, before its
/// emulator does: a friend's, one passed between two, an older pad on this PC
/// (`dsu::add_own`), and the keyboard and mouse for an emulator that doesn't read them itself, turning what `aim`
/// says (`dsu::seats`). With `tilts` player 1's right stick also leans the
/// GamePad (`dsu::add_tilt`). `controllers::before_launch` runs after this and
/// writes the players' files, which name the pads being served. Any served
/// for the game before stop.
///
/// Only a friend's pad is worth stopping a start for: a keyboard player whose
/// pad can't be served plays on the emulator's own keyboard controller.
pub fn serve_pads(app: &AppHandle, title_id: &str, aim: Option<Aim>, tilts: bool) -> Result<(), String> {
    dsu::stop();
    let seating = coop::seating(app);
    if seating.is_some() {
        // As `before_launch` does, so the pad the host passes over is the one
        // they are about to be seated on.
        pads::rescan();
    }
    let players = controllers::about_to_play(app, title_id);
    let mut seats = dsu::seats(&players, seating.as_ref(), aim);
    let connected = pads::connected();
    dsu::add_own(&mut seats, &players, seating.as_ref(), |pad| pads::plays_older(pad, &connected));
    if tilts && seating.is_none() {
        dsu::add_tilt(&mut seats, &players);
    }
    if seats.is_empty() {
        return Ok(());
    }
    match dsu::start(seats) {
        Err(why) if seating.is_some() => {
            crate::omoio_log::line(&format!("A friend's pad isn't served: {why}"));
            Err(NOT_SERVED.to_string())
        }
        Err(why) => {
            crate::omoio_log::line(&format!("The pads Omoio plays aren't served: {why}"));
            Ok(())
        }
        Ok(()) => Ok(()),
    }
}

/// The slot each player's pad is served in now, and the port, for the players
/// one start is given. The keyboard has the slot two players taking turns
/// share, so while they do, another player on the keyboard has none.
pub fn served(players: &[Player]) -> impl Fn(&Pad) -> Option<(u8, u16)> {
    slots(players, dsu::port)
}

fn slots(players: &[Player], port: impl Fn(u8) -> Option<u16>) -> impl Fn(&Pad) -> Option<(u8, u16)> {
    let passed = players.iter().any(|player| player.pad.omoio_slot() == Some(dsu::SLOT));
    move |pad| {
        let slot = match pad.omoio_slot() {
            Some(slot) => slot,
            None if pad.is_keyboard() && !passed => dsu::SLOT,
            None => return None,
        };
        Some((slot, port(slot)?))
    }
}

/// The players as an emulator is told of them: whoever has a pad on this PC
/// that Omoio serves (`dsu::add_own`) is on Omoio's, which plays by their
/// layout already.
pub fn as_served(players: &[Player]) -> Vec<Player> {
    let on_omoios = |player: &Player| dsu::own_slot(&player.pad.device).map(|slot| Player::on(Pad::omoio(slot)));
    players.iter().map(|player| on_omoios(player).unwrap_or_else(|| player.clone())).collect()
}

/// An error when a friend is among `players` and their pad isn't served, so
/// the emulator would hear nobody there.
pub fn is_served(players: &[Player]) -> Result<(), String> {
    let served = served(players);
    let deaf = players.iter().any(|player| player.pad.omoio_slot().is_some() && served(&player.pad).is_none());
    if deaf {
        Err(NOT_SERVED.to_string())
    } else {
        Ok(())
    }
}

/// Whether the host's own controller can be passed to a friend in this game
/// (`pads::can_pass`), or what to do about it. Nothing is passed when the
/// friend is a player of their own.
pub fn can_pass(app: &AppHandle, title_id: &str, way: Way) -> Result<(), String> {
    if way == Way::Two {
        return Ok(());
    }
    pads::rescan();
    match controllers::about_to_play(app, title_id).first() {
        Some(first) if !pads::can_pass(first) => Err(format!(
            "Omoio can't read player 1's controller, {}, while a game is in front, so you can't take turns with it. \
             Use another controller, or choose Two players.",
            first.pad.name
        )),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keyboard_player_is_never_given_the_pad_two_others_pass() {
        let port = |slot: u8| (slot < 2).then_some(26762);
        let two = [Player::on(Pad::keyboard()), Player::on(Pad::omoio(1))];
        let served = slots(&two, port);
        assert_eq!(served(&two[0].pad), Some((0, 26762)));
        assert_eq!(served(&two[1].pad), Some((1, 26762)));
        assert_eq!(served(&crate::pads::xinput_slot(0)), None);

        let turns = [Player::on(Pad::omoio(0)), Player::on(Pad::keyboard())];
        let served = slots(&turns, port);
        assert_eq!(served(&turns[0].pad), Some((0, 26762)));
        assert_eq!(served(&turns[1].pad), None);
    }

    #[test]
    fn a_friend_nobody_serves_is_an_error_and_everyone_else_is_not() {
        assert!(is_served(&[Player::on(Pad::keyboard()), Player::on(Pad::none())]).is_ok());
        // Slot 3 is never served.
        assert!(is_served(&[Player::on(Pad::omoio(3))]).is_err());
    }
}
