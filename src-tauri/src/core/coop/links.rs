//! Whether what the two of them press gets to the game, looked at by itself
//! from the moment it is on.
//!
//! Players wrote that neither of them could press anything, or that the
//! friend saw the game and nothing more (Discord, 29 December 2026). Each part
//! of the way there works alone, and the players see only that nothing
//! happens. So the first part that doesn't work is said to the host, who can
//! put it right.

use std::time::{Duration, Instant};

/// What last came of the friend's pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comes {
    Nothing,
    /// Their Omoio says it is at rest: a menu or another window is in front.
    AtRest,
    Idle,
    Pressed,
}

/// What is so on the host's PC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Here {
    /// The game takes presses now, for which most need to be in front.
    pub in_front: bool,
    /// The emulator asks for the friend's pad, or Windows has it.
    pub asked: bool,
    /// The host presses a pad that isn't player 1's, and never pressed that one.
    pub another: bool,
}

/// The part of the way that doesn't work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Broken {
    Behind,
    AnotherPad,
    NothingComes,
    NotAsked,
    AtRest,
}

impl Broken {
    /// How long it has to be so before it is said. A window of the emulator's
    /// takes the front for a moment as the portal is used, and an emulator
    /// asks for the pads only once it is up.
    fn after(self) -> Duration {
        Duration::from_secs(match self {
            Broken::AnotherPad => 1,
            Broken::Behind => 4,
            Broken::NothingComes => 5,
            Broken::NotAsked | Broken::AtRest => 10,
        })
    }

    /// What the host is told.
    pub fn words(self, name: &str) -> String {
        match self {
            Broken::Behind => "Another window is in front of the game, so it hears no controller. Click the game.".to_string(),
            Broken::AnotherPad => {
                "The controller you are pressing isn't player 1's in this game. Stop the game, press a button on it under Try both controllers, then start again."
                    .to_string()
            }
            Broken::NothingComes => format!("Nothing comes from {name}'s controller. Ask them to leave and join again."),
            Broken::NotAsked => format!("The game isn't listening to {name}'s controller. Stop it and start it again."),
            Broken::AtRest => {
                format!("{name} has a menu or another window in front, so their buttons don't reach the game. Ask them to close it and click the picture of the game.")
            }
        }
    }
}

#[derive(Default)]
pub struct Links {
    broken: Option<(Broken, Instant)>,
    /// A press of the friend's has gone all the way, so they know how. What
    /// they have in front after that is their own business.
    through: bool,
}

impl Links {
    /// Told every few moments while the game is on with no menu over it.
    /// Gives what has been wrong for long enough to say, for as long as it is.
    pub fn look(&mut self, friend: Comes, here: Here, now: Instant) -> Option<Broken> {
        self.through |= friend == Comes::Pressed && here.in_front && here.asked;
        let broken = match (here, friend) {
            (Here { in_front: false, .. }, _) => Some(Broken::Behind),
            (Here { another: true, .. }, _) => Some(Broken::AnotherPad),
            (_, Comes::Nothing) => Some(Broken::NothingComes),
            (Here { asked: false, .. }, _) => Some(Broken::NotAsked),
            (_, Comes::AtRest) if !self.through => Some(Broken::AtRest),
            _ => None,
        };
        if self.broken.map(|(broken, _)| broken) != broken {
            self.broken = broken.map(|broken| (broken, now));
        }
        self.broken.filter(|(broken, since)| now.saturating_duration_since(*since) >= broken.after()).map(|(broken, _)| broken)
    }

    /// A menu is over the game, or nobody plays along. What was wrong counts
    /// from anew after it.
    pub fn look_away(&mut self) {
        self.broken = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WELL: Here = Here { in_front: true, asked: true, another: false };

    /// What is said of a way that stays so for `secs`.
    fn after(links: &mut Links, friend: Comes, here: Here, secs: u64) -> Option<Broken> {
        let began = Instant::now();
        (0..=secs * 20).map(|look| links.look(friend, here, began + Duration::from_millis(look * 50))).last().flatten()
    }

    #[test]
    fn the_first_part_that_doesnt_work_is_the_one_that_is_said() {
        let nothing = Here { in_front: false, asked: false, another: true };
        for (here, friend, broken) in [
            (nothing, Comes::Nothing, Broken::Behind),
            (Here { in_front: true, ..nothing }, Comes::Nothing, Broken::AnotherPad),
            (Here { asked: false, ..WELL }, Comes::Nothing, Broken::NothingComes),
            (Here { asked: false, ..WELL }, Comes::AtRest, Broken::NotAsked),
            (WELL, Comes::AtRest, Broken::AtRest),
        ] {
            assert_eq!(after(&mut Links::default(), friend, here, 11), Some(broken));
        }
    }

    #[test]
    fn a_friend_who_hasnt_pressed_anything_is_no_trouble() {
        for friend in [Comes::Idle, Comes::Pressed] {
            assert_eq!(after(&mut Links::default(), friend, WELL, 60), None);
        }
    }

    #[test]
    fn a_moment_of_it_isnt_said() {
        let mut links = Links::default();
        let behind = Here { in_front: false, ..WELL };
        assert_eq!(after(&mut links, Comes::Idle, behind, 3), None);
        assert_eq!(after(&mut links, Comes::Idle, WELL, 1), None);
        assert_eq!(after(&mut links, Comes::Idle, behind, 3), None, "it counts from anew");
        links.look_away();
        assert_eq!(after(&mut links, Comes::Idle, behind, 3), None);
        assert_eq!(after(&mut links, Comes::Idle, behind, 5), Some(Broken::Behind));
        assert_eq!(after(&mut links, Comes::Idle, WELL, 0), None, "and is over at once");
    }

    #[test]
    fn what_a_friend_has_in_front_is_theirs_once_a_press_got_through() {
        let mut links = Links::default();
        after(&mut links, Comes::Pressed, Here { in_front: false, ..WELL }, 1);
        assert_eq!(after(&mut links, Comes::AtRest, WELL, 11), Some(Broken::AtRest), "that press went nowhere");
        after(&mut links, Comes::Pressed, WELL, 1);
        assert_eq!(after(&mut links, Comes::AtRest, WELL, 60), None);
        assert_eq!(after(&mut links, Comes::Nothing, WELL, 6), Some(Broken::NothingComes));
    }
}
