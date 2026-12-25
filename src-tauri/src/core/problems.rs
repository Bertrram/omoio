//! Problems one game is known to have on one console, each with the public
//! report it comes from.
//!
//! A game here is warned about before it is imported, whatever its
//! emulator's list rates it and whether it has been played in Omoio: a
//! rating says how far a game gets, not what goes wrong on the way. Only a
//! problem with a public report goes here, with that report beside it.

use crate::core::catalogue::same_game;
use crate::core::console::Console;
use crate::core::infinity::InfinityGame;

#[derive(Debug)]
pub struct Problem {
    pub console: Console,
    /// Matched the way names are matched across consoles, as the tested
    /// list's are.
    pub title: &'static str,
    /// What the player meets. Which version to play instead is said by
    /// `which_version`, from its own list.
    pub says: &'static str,
    /// The public report, and what was seen.
    pub source: &'static str,
}

pub const PROBLEMS: &[Problem] = &[
    Problem {
        console: Console::Ps3,
        title: "Skylanders Spyro's Adventure",
        says: "In RPCS3 the picture can freeze at random while the sound plays on.",
        source: "RPCS3 issue 13844, github.com/RPCS3/rpcs3/issues/13844, \"Freezing in Skylanders: \
                 Spyro's Adventure\", open since 12 May 2023 and still open on 27 October 2026: the \
                 game freezes at random while the music plays on, and none of the settings tried \
                 there (SPU threads, driver wake-up delay, shader quality, frame limit, RSX FIFO \
                 accuracy) stops it. A player saw it in five sessions in a row, after 1.5 to 14 \
                 minutes, on RPCS3 0.0.43-20395 with its defaults and nothing wrong in the log \
                 (reported on Discord, October 2026).",
    },
    Problem {
        console: Console::Ps3,
        title: "Skylanders Giants",
        says: "The PS3 version can get stuck while it loads or after changing figures.",
        source: "RPCS3 issue 20142, github.com/RPCS3/rpcs3/issues/20142, \"Skylanders Giants Hangs while \
                 Loading\", opened on 22 November 2026 and still open on 25 December: loading a save or \
                 swapping a figure sometimes never ends, while the music plays on. Players say the same \
                 with Omoio (its issues 14 and 38).",
    },
    Problem {
        console: Console::Ps3,
        title: "Skylanders Trap Team",
        says: "The PS3 version can lag, and dark bars can show on the ground.",
        source: "RPCS3 issue 20232, github.com/RPCS3/rpcs3/issues/20232, \"Skylanders Trap Team: black bars \
                 and fps dips\", opened on 18 December 2026 and still open on 25 December. A player had the \
                 drops on a Ryzen 7 5800X and an RTX 4060 with a clean log (reported on Discord, October \
                 2026).",
    },
    Problem {
        console: Console::Ps3,
        title: "Disney Infinity",
        says: "In RPCS3 the picture can show blocky squares.",
        source: "RPCS3 issue 14572, github.com/RPCS3/rpcs3/issues/14572, \"Disney Infinity series - \
                 Graphical issue with blocky artifacts\", opened on 28 August 2023 and still open on 25 \
                 December 2026. It names all three games; a player found 1.0 mostly fine in July 2026, \
                 with settings of their own.",
    },
];

/// The problem this game is known to have on this console, if any. The three
/// Disney Infinity games share theirs, whatever a release calls itself.
pub fn known(console: Console, title: &str) -> Option<&'static Problem> {
    let key = same_game(InfinityGame::of(console, "", title).map_or(title, |_| InfinityGame::One.name()));
    PROBLEMS
        .iter()
        .find(|problem| problem.console == console && !key.is_empty() && same_game(problem.title) == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_problem_says_where_it_was_reported() {
        for problem in PROBLEMS {
            assert!(problem.says.ends_with('.'), "{}", problem.title);
            assert!(problem.source.contains("github.com/"), "{}", problem.title);
            assert!(known(problem.console, problem.title).is_some(), "{}", problem.title);
        }
    }

    #[test]
    fn a_problem_is_found_under_the_games_other_names_on_its_console_only() {
        assert!(known(Console::Ps3, "Skylanders: Spyro's Adventure").is_some());
        assert!(known(Console::Ps3, "Skylanders Spyro's Adventure™").is_some());
        assert!(known(Console::Wii, "Skylanders Spyro's Adventure").is_none());
        assert!(known(Console::Ps3, "Skylanders SWAP Force").is_none());
        assert!(known(Console::Ps3, "").is_none());
        for title in ["Disney INFINITY", "Disney Infinity: Marvel Super Heroes", "Disney Infinity 3.0"] {
            assert!(known(Console::Ps3, title).is_some(), "{title}");
            assert!(known(Console::Wii, title).is_none(), "{title}");
        }
    }
}
