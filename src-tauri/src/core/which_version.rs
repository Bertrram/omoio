//! Which console's version of each toy game to play, with the reason.
//!
//! The one list behind the catalogue's badge, a game's page, Big Picture,
//! the import warning and set-up, so none of them can say something else.
//! What a version does wrong stays in `problems`, and where Omoio's menus
//! work stays in `toys::has_menu`. Read the list again before each release:
//! the tests notice a new menu, but not a game that runs better or worse.

use crate::core::catalogue::{is_demo, same_game};
use crate::core::console::Console;
use crate::core::dimensions::is_dimensions;
use crate::core::figures::menu_untried;
use crate::core::infinity::InfinityGame;
use crate::core::problems::{self, Problem};
use crate::core::toys::{has_menu, menu_elsewhere, Toy};
use serde::Serialize;

#[derive(Debug)]
pub struct Pick {
    pub toy: Toy,
    /// As set-up lists it. A Skylanders game is known by it as well.
    pub name: &'static str,
    pub console: Console,
    /// Whether it has been played in Omoio.
    pub tried: bool,
    /// Whole sentences, shown as they are after the version's name.
    pub why: &'static str,
    /// Where the choice comes from. Never shown.
    pub source: &'static str,
}

pub const PICKS: [Pick; 8] = [
    Pick {
        toy: Toy::Skylanders,
        name: "Skylanders Spyro's Adventure",
        console: Console::Wii,
        tried: true,
        why: "The portal menu works in it, and the PS3 version can freeze.",
        source: "The PS3's freeze in problems.rs. A player who had it moved to the Wii version, which ran \
                 much better (support ticket, 2026). Others don't say so, which is why the reason is the \
                 freeze and not how it runs: on Discord, one found the Wii version worse, with lag, lines \
                 in the cutscenes and bad sound (28 November 2026), one asked whether it had started \
                 lagging (13 December) and one lost the sound often (22 December). The Wii U version, sold \
                 in Japan only, is untested (figures.rs, `menu_untried`).",
    },
    Pick {
        toy: Toy::Skylanders,
        name: "Skylanders Giants",
        console: Console::Ps3,
        tried: true,
        why: "It is the only version the portal menu has been tested in.",
        source: "Played by Bertram on 6 October 2026, and with a friend on 23 December. It is no safe pick: \
                 its fault is in problems.rs, and is said wherever this is.",
    },
    Pick {
        toy: Toy::Skylanders,
        name: "Skylanders SWAP Force",
        console: Console::WiiU,
        tried: true,
        why: "It is tested with the portal menu, and you can duel a friend in it. The PS3 version is tested too.",
        source: "tested.rs has both. This game's duels, and a friend's own figures, are on the Wii U alone \
                 (coop/shown.rs, `DUELS` and `OWN_FIGURES`).",
    },
    Pick {
        toy: Toy::Skylanders,
        name: "Skylanders Trap Team",
        console: Console::WiiU,
        tried: true,
        why: "It is tested with the portal menu and its villains.",
        source: "The PS3's fault in problems.rs. tested.rs, with why the PS3 version came off that list on 27 October 2026.",
    },
    Pick {
        toy: Toy::Skylanders,
        name: "Skylanders SuperChargers",
        console: Console::WiiU,
        tried: true,
        why: "It is the only version the portal menu has been tested in.",
        source: "Played by Bertram on 7 October 2026. The PS3 version is untested (figures.rs, `MENUS`).",
    },
    Pick {
        toy: Toy::Skylanders,
        name: "Skylanders Imaginators",
        console: Console::WiiU,
        tried: true,
        why: "It is the only version the portal menu has been tested in.",
        source: "tested.rs, and figures.rs, `made_figures_note`. The PS3 version is untested (`MENUS`).",
    },
    // Each menu was tried once, in Infinity 1.0 and LEGO Dimensions, and
    // neither game was played through (toys.rs).
    Pick {
        toy: Toy::Infinity,
        name: "Disney Infinity 1.0, 2.0 and 3.0",
        console: Console::Ps3,
        tried: false,
        why: "It is the only version the base menu works in. It hasn't been tested from start to finish yet.",
        source: "toys.rs, `INFINITY_MENU`. Its fault is in problems.rs.",
    },
    Pick {
        toy: Toy::ToyPad,
        name: "LEGO Dimensions",
        console: Console::Ps3,
        tried: false,
        why: "It is the only version the Toy Pad menu works in. It hasn't been tested from start to finish yet.",
        source: "toys.rs, `TOYPAD_MENU`, with a crash in one level of the US disc that one player reported \
                 (RPCS3 issue 19156).",
    },
];

impl Pick {
    /// A console's own game with a like name is another game, such as
    /// SuperChargers Racing on the Wii and all of the 3DS's.
    fn is(&self, console: Console, title_id: &str, title: &str) -> bool {
        matches!(console, Console::Ps3 | Console::WiiU | Console::Wii)
            && !is_demo(title)
            && match self.toy {
                Toy::Skylanders => same_game(self.name) == same_game(title),
                Toy::Infinity => InfinityGame::of(console, title_id, title).is_some(),
                Toy::ToyPad => is_dimensions(console, title_id, title),
            }
    }

    fn problem(&self) -> Option<&'static Problem> {
        problems::known(self.console, self.name)
    }

    /// The reason, and what goes wrong in this version all the same.
    fn why(&self) -> String {
        match self.problem() {
            Some(problem) => format!("{} {}", self.why, problem.says),
            None => self.why.to_string(),
        }
    }
}

/// What to say of one version of a game.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Advice {
    /// The version to play.
    pub pick: bool,
    /// For the game's tile in the catalogue. Empty where only its menu has
    /// something to say.
    pub badge: String,
    /// "go", "warn" or empty, for the badge's colour.
    pub tone: &'static str,
    /// What this version is known to do wrong, or empty.
    pub problem: &'static str,
    /// Why it is the one to play, or which one is.
    pub says: String,
}

/// `None` for a game that isn't in the list.
pub fn advice(console: Console, title_id: &str, title: &str) -> Option<Advice> {
    let pick = PICKS.iter().find(|pick| pick.is(console, title_id, title))?;
    let problem = problems::known(console, title).map_or("", |known| known.says);
    if pick.console == console {
        return Some(Advice {
            pick: true,
            badge: "Recommended".to_string(),
            tone: if pick.tried && problem.is_empty() { "go" } else { "" },
            problem,
            says: pick.why.to_string(),
        });
    }
    let other = pick.console.short();
    let recommends = format!("Omoio recommends the {other} version.");
    Some(Advice {
        pick: false,
        badge: if problem.is_empty() { String::new() } else { format!("{other} recommended") },
        tone: if problem.is_empty() { "" } else { "warn" },
        problem,
        // Where the menu doesn't work, its own line already says where it does.
        says: if has_menu(pick.toy, console, title_id, title) {
            format!("{recommends} {}", pick.why())
        } else {
            recommends
        },
    })
}

/// The same for a game in the library, where somebody with a good version
/// has nothing to be told, and somebody with an untested one isn't sent to a
/// version with a known fault. Playing on a portal of your own, only the
/// fault is left: the advice is about Omoio's menu too. Where the menu works
/// in one other version, its own line right above names that one.
pub fn of_owned(console: Console, title_id: &str, title: &str, own_portal: bool) -> Option<Advice> {
    let mut advice = advice(console, title_id, title)?;
    let pick = PICKS.iter().find(|pick| pick.is(console, title_id, title))?;
    let untried = pick.toy == Toy::Skylanders && menu_untried(console, title);
    let good = has_menu(pick.toy, console, title_id, title)
        && advice.problem.is_empty()
        && (!untried || pick.problem().is_some());
    let named = menu_elsewhere(pick.toy, console, title_id, title) == [pick.console];
    if advice.pick || own_portal || good || named {
        advice.says.clear();
    }
    (!advice.says.is_empty() || !advice.problem.is_empty()).then_some(advice)
}

/// One game in set-up's list.
#[derive(Debug, Serialize)]
pub struct Suggestion {
    pub name: &'static str,
    pub console: Console,
    pub console_name: &'static str,
    pub why: String,
}

pub fn suggestions() -> Vec<Suggestion> {
    PICKS
        .iter()
        .map(|pick| Suggestion {
            name: pick.name,
            console: pick.console,
            console_name: pick.console.short(),
            why: pick.why(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use Console::{GameCube, N3ds, Ps3, Wii, WiiU};

    /// Each game a row stands for, by the name it goes by.
    fn titles(pick: &Pick) -> Vec<&'static str> {
        match pick.toy {
            Toy::Infinity => [InfinityGame::One, InfinityGame::Two, InfinityGame::Three].map(InfinityGame::name).to_vec(),
            _ => vec![pick.name],
        }
    }

    fn known(console: Console, title: &str) -> Advice {
        advice(console, "", title).unwrap_or_else(|| panic!("{title}"))
    }

    #[test]
    fn omoios_menu_works_and_is_tested_in_every_version_it_recommends() {
        for pick in &PICKS {
            for title in titles(pick) {
                assert!(has_menu(pick.toy, pick.console, "", title), "{title}");
                assert!(!menu_untried(pick.console, title), "{title}");
                assert!(known(pick.console, title).pick, "{title}");
            }
        }
    }

    /// Fails when a menu comes to another console, or is tested there: then
    /// the reason has to be written again.
    #[test]
    fn a_version_called_the_only_one_is_the_only_one() {
        for pick in PICKS.iter().filter(|pick| pick.why.contains("the only version")) {
            let tested = pick.why.contains("tested in");
            for title in titles(pick) {
                for console in Console::ALL.into_iter().filter(|&console| console != pick.console) {
                    let menu = has_menu(pick.toy, console, "", title);
                    assert!(!menu || (tested && menu_untried(console, title)), "{title} on {console:?}");
                }
            }
        }
    }

    /// A fault is told as a reason to play another version, so the game needs
    /// one, and a version recommended in spite of its fault says both.
    #[test]
    fn every_game_with_a_known_problem_has_a_version_to_play() {
        for problem in problems::PROBLEMS {
            assert_eq!(known(problem.console, problem.title).problem, problem.says);
        }
        for (at, fault) in [(1, "get stuck"), (6, "blocky squares")] {
            assert!(suggestions()[at].why.contains(fault), "{}", suggestions()[at].why);
        }
    }

    #[test]
    fn the_reasons_read_as_interface_text() {
        for made in suggestions() {
            assert!(made.why.ends_with('.'), "{}", made.name);
            for unwanted in ['\u{2014}', '\u{2013}', '!'] {
                assert!(!made.why.contains(unwanted), "{}: {unwanted}", made.name);
            }
        }
    }

    #[test]
    fn a_version_that_runs_worse_says_what_goes_wrong_and_which_one_to_play() {
        let spyro = known(Ps3, "Skylanders: Spyro's Adventure\u{2122}");
        assert_eq!((spyro.pick, spyro.badge.as_str(), spyro.tone), (false, "Wii recommended", "warn"));
        assert_eq!(spyro.problem, "In RPCS3 the picture can freeze at random while the sound plays on.");
        assert_eq!(
            spyro.says,
            "Omoio recommends the Wii version. The portal menu works in it, and the PS3 version can freeze."
        );
        assert_eq!(known(Ps3, "Skylanders Trap Team").badge, "Wii U recommended");
    }

    #[test]
    fn only_a_version_played_and_without_a_fault_is_green() {
        let badge = |console, title| {
            let advice = known(console, title);
            (advice.badge, advice.tone)
        };
        assert_eq!(badge(Wii, "Skylanders: Spyro's Adventure"), ("Recommended".into(), "go"));
        assert_eq!(badge(Ps3, "Skylanders Giants"), ("Recommended".into(), ""), "it can get stuck");
        assert_eq!(badge(Ps3, "Disney Infinity 3.0"), ("Recommended".into(), ""), "nobody has played it");
        assert_eq!(badge(Ps3, "Skylanders SWAP Force"), (String::new(), ""), "its menu says it works");
    }

    /// The menu's own line says where it works, right above.
    #[test]
    fn a_version_without_the_menu_is_only_told_which_one_to_play() {
        assert_eq!(known(WiiU, "LEGO\u{ae} DIMENSIONS\u{2122}").says, "Omoio recommends the PS3 version.");
        assert_eq!(advice(WiiU, "00050000101AC900", "").unwrap().says, "Omoio recommends the PS3 version.");
    }

    #[test]
    fn a_different_game_with_a_like_name_gets_no_advice() {
        for (console, title) in [
            (Wii, "Skylanders SuperChargers Racing"),
            (N3ds, "Skylanders Giants"),
            (N3ds, "Disney Infinity"),
            (GameCube, "LEGO Dimensions"),
            (Ps3, "Skylanders Trap Team Demo"),
            (Ps3, "Disney Infinity Demo"),
            (WiiU, "Skylanders"),
            (WiiU, "Mario Kart 8"),
            (Ps3, ""),
        ] {
            assert_eq!(advice(console, "", title), None, "{title}");
        }
    }

    #[test]
    fn a_game_you_have_says_it_only_where_there_is_something_to_tell() {
        let owned = |console, title, own_portal| of_owned(console, "", title, own_portal);
        assert_eq!(owned(Wii, "Skylanders Spyro's Adventure", false), None);
        assert_eq!(owned(Ps3, "Skylanders SWAP Force", false), None, "tested, and runs well");
        assert_eq!(owned(Ps3, "LEGO Dimensions", false), None);

        let giants = owned(Ps3, "Skylanders Giants", false).unwrap();
        assert!(giants.problem.contains("get stuck") && giants.says.is_empty());
        for console in [Wii, WiiU] {
            assert_eq!(owned(console, "Skylanders: Giants", false), None, "the PS3 version is the one that gets stuck");
        }
        let untested = owned(WiiU, "Skylanders: Spyro's Adventure", false).unwrap();
        assert!(untested.says.starts_with("Omoio recommends the Wii version."));
        let infinity = owned(Ps3, "Disney Infinity 3.0", false).unwrap();
        assert!(infinity.problem.contains("blocky squares") && infinity.says.is_empty());
        assert!(!owned(Wii, "Skylanders Trap Team", false).unwrap().says.is_empty());
        for title in ["Skylanders SuperChargers", "Skylanders Imaginators"] {
            assert_eq!(
                owned(Ps3, title, false).unwrap().says,
                "Omoio recommends the Wii U version. It is the only version the portal menu has been tested in."
            );
        }
        // Its menu's line names the one version already.
        assert_eq!(owned(WiiU, "LEGO Dimensions", false), None);

        let own_portal = owned(Ps3, "Skylanders Spyro's Adventure", true).unwrap();
        assert!(!own_portal.problem.is_empty() && own_portal.says.is_empty());
        assert_eq!(owned(Wii, "Skylanders Trap Team", true), None, "a portal of your own needs no menu");
    }

    /// Where players read it before they have Omoio.
    #[test]
    fn the_readme_and_the_site_recommend_the_same_versions() {
        let readme = include_str!("../../../README.md");
        let summary = include_str!("../../../site/llms.txt");
        let page = include_str!("../../../site/skylanders.html");
        for pick in PICKS.iter().filter(|pick| pick.toy == Toy::Skylanders) {
            let (game, console) = (pick.name.trim_start_matches("Skylanders "), pick.console.short());
            assert!(readme.contains(&format!("| {game} | **{console}.**")), "README: {game}");
            assert!(summary.contains(&format!("- {game}: {console}. ")), "llms.txt: {game}");
            let row = page.split(&format!("<th scope=\"row\">{game}</th>")).nth(1).unwrap_or_else(|| panic!("{game}"));
            assert!(row.trim_start().starts_with(&format!("<td><strong>{console}</strong>")), "skylanders.html: {game}");
        }
    }
}
