//! Which games offer playing with a friend. A console gets it one way at a
//! time, each once a real game has been played that way with the friend's
//! controller, so nothing is offered that nobody has seen work.

use super::turns::Way;
use crate::core::catalogue::same_game;
use crate::core::console::Console;
use crate::core::duel_draw::{Format, Terms};
use crate::core::figures;
use serde::Serialize;

/// What is offered: one line here switches it on in the game's page and in
/// Big Picture.
pub const SHOWN: &[(Console, Way)] = &[
    (Console::Ps3, Way::Two),
    (Console::Ps3, Way::Turns),
    (Console::WiiU, Way::Two),
    (Console::WiiU, Way::Turns),
    (Console::Wii, Way::Two),
    (Console::Wii, Way::Turns),
];

/// Every game really played with a friend that worked, the way it was
/// played, and the date as the interface shows it, "23 December 2026".
pub const TRIED: &[(Console, &str, Way, &str)] = &[
    (Console::Ps3, "Skylanders Giants", Way::Two, "23 December 2026"),
    (Console::Ps3, "Skylanders Giants", Way::Turns, "23 December 2026"),
    (Console::WiiU, "Skylanders Swap Force", Way::Two, "24 December 2026"),
    (Console::WiiU, "Skylanders Swap Force", Way::Turns, "23 December 2026"),
    (Console::WiiU, "Skylanders Imaginators", Way::Two, "26 December 2026"),
    (Console::Wii, "Skylanders Spyro's Adventure", Way::Two, "23 December 2026"),
    (Console::Wii, "Skylanders Spyro's Adventure", Way::Turns, "23 December 2026"),
];

/// The consoles whose games a friend can bring their own figures to, in
/// `Way::Two`. On the Wii U a figure has gone to the host and come home with
/// what it earned in SWAP Force and Imaginators, and a new one was made and
/// went on in Trap Team (30 December 2026). On the PS3 and the Wii they go on
/// and off as the figures lent for a duel do, which was tried in Giants and in
/// Spyro's Adventure, and no friend's own had been tried there by 30 December
/// 2026. Taking a console out here takes it out of every game on it.
const OWN_FIGURES: &[Console] = &[Console::WiiU, Console::Ps3, Console::Wii];

/// The games two friends can duel in, by console, in `Way::Two`. Each once a
/// duel has been fought in it: the game took the figures Omoio lends, gave
/// each player their own, and they were off and gone after it. One line here
/// switches a game on; what it needs is made for every game `Terms` takes.
///
/// SuperChargers isn't here: its Racing stays shut until some way into the
/// story, so no race has been seen in it. In the story it gave both players'
/// Skylanders to player 1 when they came 1.5 s apart (25 December 2026).
const DUELS: &[(Console, figures::Game)] = &[
    (Console::Ps3, figures::Game::Giants),
    (Console::WiiU, figures::Game::SwapForce),
    (Console::WiiU, figures::Game::Imaginators),
    (Console::Wii, figures::Game::Spyro),
];

/// Shows every console and both ways in a debug build, to try one that isn't
/// in `SHOWN` yet.
const SHOW_ALL: &str = "OMOIO_FRIEND_EVERYWHERE";

fn is_shown(console: Console, way: Way) -> bool {
    shows_all() || SHOWN.contains(&(console, way))
}

fn shows_all() -> bool {
    cfg!(debug_assertions) && std::env::var_os(SHOW_ALL).is_some()
}

/// Whether joining a friend is offered: once any console is, whichever games
/// this player has, since the game is the friend's. What the code is for isn't
/// asked, so a friend whose newer Omoio offers more consoles can be joined.
pub fn joining() -> bool {
    shows_all() || !SHOWN.is_empty()
}

/// What a game's page says about playing it with a friend.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WithFriend {
    pub ways: Vec<Way>,
    pub tried: Vec<(Way, String)>,
    /// The friend can bring figures of their own, in `Way::Two`.
    pub figures: bool,
}

/// `None` while the game's console offers no way. `portal` is whether the
/// game has Omoio's menu for a Skylanders portal.
pub fn with_friend(console: Console, title: &str, portal: bool) -> Option<WithFriend> {
    let alone = figures::one_player_note(console, title).is_some();
    let ways: Vec<Way> =
        [Way::Two, Way::Turns].into_iter().filter(|&way| is_shown(console, way) && !(alone && way == Way::Two)).collect();
    offered(ways, TRIED, console, title, (shows_all() || OWN_FIGURES.contains(&console)) && portal)
}

/// The game a duel is played in here, or `None` where there is no duel.
/// `portal` as in `with_friend`.
pub fn duels(console: Console, title: &str, way: Way, portal: bool) -> Option<figures::Game> {
    can_duel(console, title, way, portal).filter(|&game| shows_all() || DUELS.contains(&(console, game)))
}

/// The game, where two can meet in it and Omoio can lend them figures there,
/// played or not.
fn can_duel(console: Console, title: &str, way: Way, portal: bool) -> Option<figures::Game> {
    let two = way == Way::Two && figures::one_player_note(console, title).is_none();
    figures::game_from_title(title).filter(|&game| portal && two && Terms::new(game, Format::TwoRandom).is_some())
}

fn offered(
    ways: Vec<Way>,
    tried: &[(Console, &str, Way, &str)],
    console: Console,
    title: &str,
    figures: bool,
) -> Option<WithFriend> {
    if ways.is_empty() {
        return None;
    }
    let tried = tried
        .iter()
        .filter(|(on, name, way, _)| *on == console && ways.contains(way) && same_game(name) == same_game(title))
        .map(|&(_, _, way, date)| (way, date.to_string()))
        .collect();
    Some(WithFriend { figures: figures && ways.contains(&Way::Two), ways, tried })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_console_nobody_has_proven_offers_nothing() {
        assert_eq!(offered(Vec::new(), TRIED, Console::WiiU, "Any game", true), None);
    }

    /// The names the games' own pages have.
    #[test]
    fn a_tried_game_says_so_on_its_own_page() {
        for (console, title, two) in [
            (Console::Ps3, "Skylanders Giants", "23 December 2026"),
            (Console::WiiU, "Skylanders - Swap Force (Europe) (En,Fr,De,Es,It,Nl,Sv,No,Da,Fi)", "24 December 2026"),
            (Console::Wii, "Skylanders - Spyro\u{2019}s Adventure", "23 December 2026"),
        ] {
            let tried = with_friend(console, title, true).unwrap().tried;
            assert_eq!(tried, [(Way::Two, two.to_string()), (Way::Turns, "23 December 2026".to_string())], "{title}");
        }
        assert!(with_friend(Console::Ps3, "Skylanders - Swap Force", true).unwrap().tried.is_empty());
    }

    #[test]
    fn a_game_only_player_one_can_play_is_for_taking_turns() {
        let ways = |console, title| with_friend(console, title, true).unwrap().ways;
        assert_eq!(ways(Console::WiiU, "Skylanders: Giants"), [Way::Turns]);
        assert_eq!(ways(Console::Ps3, "Skylanders: Giants"), [Way::Two, Way::Turns]);
        assert_eq!(ways(Console::WiiU, "Skylanders SWAP Force"), [Way::Two, Way::Turns]);
    }

    #[test]
    fn a_friend_brings_figures_on_every_console_with_a_portal_menu() {
        let figures = |console, title, portal| with_friend(console, title, portal).unwrap().figures;
        assert!(figures(Console::Ps3, "Skylanders Trap Team", true));
        assert!(figures(Console::Wii, "Skylanders Spyro's Adventure", true));
        assert!(figures(Console::WiiU, "Skylanders - Swap Force", true));
        assert!(!figures(Console::WiiU, "Skylanders Giants", true), "for one player");
        assert!(!figures(Console::Ps3, "Tekken 6", false), "no portal");
    }

    #[test]
    fn a_duel_is_offered_only_where_one_was_fought() {
        if shows_all() {
            return;
        }
        for (console, title, game) in [
            (Console::Ps3, "Skylanders Giants", figures::Game::Giants),
            (Console::WiiU, "Skylanders - Swap Force", figures::Game::SwapForce),
            (Console::WiiU, "Skylanders - Imaginators", figures::Game::Imaginators),
            (Console::Wii, "Skylanders Spyro's Adventure", figures::Game::Spyro),
        ] {
            assert_eq!(duels(console, title, Way::Two, true), Some(game));
        }
        assert_eq!(duels(Console::WiiU, "Skylanders - Swap Force", Way::Turns, true), None);
        assert_eq!(duels(Console::Ps3, "Skylanders - Swap Force", Way::Two, true), None);
        assert_eq!(duels(Console::Wii, "Skylanders Giants", Way::Two, true), None);
        assert_eq!(duels(Console::WiiU, "Skylanders - SuperChargers", Way::Two, true), None);
        for (console, title) in [
            (Console::Ps3, "Skylanders SuperChargers"),
            (Console::Ps3, "Skylanders Imaginators"),
            (Console::Wii, "Skylanders SWAP Force"),
            (Console::Wii, "Skylanders Trap Team"),
            (Console::Wii, "Skylanders SuperChargers Racing"),
        ] {
            assert_eq!(duels(console, title, Way::Two, true), None, "nobody has played {title} there");
        }
    }

    /// By what each game itself has and where its portal menu works.
    #[test]
    fn a_duel_can_be_had_wherever_two_can_meet_in_the_game() {
        use figures::Game::*;
        let games = [Spyro, Giants, SwapForce, TrapTeam, SuperChargers, Imaginators];
        for (console, there) in [
            (Console::Ps3, vec![Spyro, Giants, SwapForce, SuperChargers, Imaginators]),
            // Two can't play Giants there.
            (Console::WiiU, vec![Spyro, SwapForce, SuperChargers, Imaginators]),
            (Console::Wii, vec![Spyro, Giants, SwapForce, SuperChargers]),
        ] {
            let can: Vec<_> = games.into_iter().filter_map(|game| can_duel(console, game.name(), Way::Two, figures::has_portal_menu(console, game.name()))).collect();
            assert_eq!(can, there, "{console:?}");
        }
        assert!(DUELS.iter().all(|&(console, game)| can_duel(console, game.name(), Way::Two, figures::has_portal_menu(console, game.name())).is_some()));
    }

    #[test]
    fn joining_is_offered_exactly_when_some_console_is() {
        let some = SHOWN.iter().any(|(console, _)| with_friend(*console, "Any game", false).is_some());
        assert_eq!(joining(), some || shows_all());
    }

    #[test]
    fn a_game_says_only_what_was_tried_in_it() {
        let tried = [
            (Console::WiiU, "One game", Way::Two, "23 December 2026"),
            (Console::WiiU, "One game", Way::Turns, "24 December 2026"),
            (Console::Wii, "Other game", Way::Two, "24 December 2026"),
        ];
        let of = |console, title| offered(vec![Way::Two], &tried, console, title, false).unwrap().tried;
        assert_eq!(of(Console::WiiU, "One game"), [(Way::Two, "23 December 2026".to_string())]);
        assert!(of(Console::WiiU, "Other game").is_empty());
        assert!(of(Console::Wii, "One game").is_empty());
    }

    #[test]
    fn figures_are_for_two_players_only() {
        let figures = |ways| offered(ways, &[], Console::WiiU, "One game", true).unwrap().figures;
        assert!(figures(vec![Way::Two, Way::Turns]));
        assert!(!figures(vec![Way::Turns]));
    }

    /// The interface reads these names (`WithFriend` in src/coop/types.ts).
    #[test]
    fn the_page_reads_it_as_it_is_written() {
        let one = WithFriend { ways: vec![Way::Two, Way::Turns], tried: vec![(Way::Two, "23 December 2026".into())], figures: false };
        assert_eq!(
            serde_json::to_string(&one).unwrap(),
            r#"{"ways":["two","turns"],"tried":[["two","23 December 2026"]],"figures":false}"#
        );
    }

    /// What a file says to the player: its quoted text, without comments.
    fn quoted(text: &str) -> String {
        let code: Vec<&str> = text.lines().filter(|line| !line.trim_start().starts_with("//")).collect();
        let code = code.join("\n");
        let parts: Vec<&str> = code.split(['"', '`']).collect();
        parts.into_iter().skip(1).step_by(2).collect::<Vec<_>>().join("\n")
    }

    /// Playing with a friend is for any game, so only the files about a toy
    /// speak of one.
    #[test]
    fn the_screens_speak_of_any_game() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("src");
        let about_a_toy = |name: &str| name == "types.ts" || name.contains("toy") || name.contains("figure");
        let mut files = vec![src.join("bigpicture").join("friend.ts")];
        files.extend(std::fs::read_dir(src.join("coop")).unwrap().map(|entry| entry.unwrap().path()));
        files.retain(|file| !about_a_toy(&file.file_name().unwrap().to_string_lossy()));
        assert!(files.len() > 5, "{files:?}");
        for file in files {
            let said = quoted(&std::fs::read_to_string(&file).unwrap()).to_lowercase();
            // Whole words: the menu window's own class names have one in them.
            for word in said.split(|c: char| !c.is_alphanumeric() && c != '-') {
                let toys = ["skylander", "skylanders", "figure", "figures"].contains(&word);
                assert!(!toys && !said.contains("the portal"), "{} says {word:?}", file.display());
            }
        }
        assert!(quoted(r#"let a = "On the portal"; // "not this"#).contains("On the portal"));
    }
}
