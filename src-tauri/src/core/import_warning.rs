//! Whether a game about to be imported is worth a warning, and whether
//! another console Omoio runs has a version of it that plays well.
//!
//! Only what the compatibility lists already say is used, from the copies
//! Omoio keeps, so nothing here waits on the network, along with Omoio's own
//! short list of games it has been played with (`tested`). A game nobody has
//! rated gets no warning: there is nothing true to say about it.
//!
//! A Skylanders game the portal menu doesn't work in is warned about
//! whatever its rating: without figures on the portal it can't really be
//! played. So is a game with a known problem on its console (`problems`),
//! which a rating doesn't name.

use crate::core::catalogue::{fold, same_game, tone_rank, Entry, Status};
use crate::core::console::Console;
use crate::core::figures::{self, has_portal_menu, portal_menu_elsewhere, portal_menu_note, versions};
use crate::core::library::Game;
use crate::core::problems;
use crate::core::tested::tested;
use crate::core::which_version;
use serde::Serialize;

/// A game as far as the check needs to know it. An archive's game is known
/// this far before it is unpacked.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub console: Console,
    /// Empty when the game has no id its console's list could know it by.
    pub title_id: String,
    pub title: String,
}

impl Imported {
    pub fn of(game: &Game) -> Self {
        Self {
            console: game.console,
            title_id: game.title_id.clone(),
            title: game.title.clone(),
        }
    }
}

/// One console's emulator and every title its list rates, with each name
/// folded once rather than once per game checked, since a scan checks
/// hundreds against a list of thousands.
pub struct List {
    console: Console,
    emulator: &'static str,
    titles: Vec<(Entry, String, String)>,
}

impl List {
    pub fn new(console: Console, emulator: &'static str, entries: Vec<Entry>) -> Self {
        let titles = entries
            .into_iter()
            .filter(|entry| entry.named && !entry.status.tone.is_empty())
            .map(|entry| {
                let (folded, key) = (fold(&entry.name), same_game(&entry.name));
                (entry, folded, key)
            })
            .collect();
        Self { console, emulator, titles }
    }

    /// The best rated of the titles that pass `pick`, which is given each
    /// title with its folded name and its name as matched across consoles.
    fn best(&self, pick: impl Fn(&Entry, &str, &str) -> bool) -> Option<&Entry> {
        self.titles
            .iter()
            .filter(|(entry, folded, key)| pick(entry, folded, key))
            .map(|(entry, _, _)| entry)
            .min_by_key(|entry| tone_rank(entry.status.tone))
    }

    /// Where the list says the game came out. Only a list of games, one
    /// without title ids like the Cemu wiki's, says that. A list of releases
    /// like RPCS3's holds the ones somebody has tested, so a region missing
    /// from it says nothing about where the game was sold.
    fn sold_in(&self, key: &str) -> Vec<&'static str> {
        let mut regions: Vec<&'static str> = Vec::new();
        for (entry, _, other) in &self.titles {
            if other == key && entry.title_id.is_empty() {
                for region in &entry.regions {
                    if !regions.contains(region) {
                        regions.push(region);
                    }
                }
            }
        }
        regions
    }

    /// The game's own release, when the list knows its id.
    fn release(&self, game: &Imported) -> Option<&Entry> {
        if game.title_id.is_empty() {
            return None;
        }
        self.titles
            .iter()
            .map(|(entry, _, _)| entry)
            .find(|entry| entry.title_id == game.title_id)
    }

    /// How this list rates the game: its own release when the list has it,
    /// then the game by its name, then by the looser name used across
    /// consoles. Releases of one game are rated apart, and the catalogue
    /// shows the best of them, so this does too.
    fn result(&self, game: &Imported) -> Option<Status> {
        let folded = fold(&game.title);
        let key = same_game(&game.title);
        self.release(game)
            .or_else(|| self.best(|_, name, _| !folded.is_empty() && name == folded))
            .or_else(|| self.best(|_, _, other| !key.is_empty() && other == key))
            .map(|entry| entry.status)
    }
}

/// Whether a version sold in `sold` can be offered to someone whose copy was
/// sold in `regions`. One the list says came out in a single region, such as
/// Spyro's Adventure on the Wii U, sold in Japan only, is offered only to a
/// copy from there. A version the list gives no regions for is offered.
fn sold_alike(sold: &[&str], regions: &[&str]) -> bool {
    match sold {
        [only] => regions.contains(only),
        _ => true,
    }
}

/// Left out for a version whose own page says nobody has tested the menu.
fn portal_note(console: Console, title: &str) -> &'static str {
    if has_portal_menu(console, title) && portal_menu_note(console, title).is_none() {
        ", and the portal menu works in it"
    } else {
        ""
    }
}

/// What to tell someone about to import a game that may not run well, or a
/// Skylanders game the portal menu doesn't work in.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Warning {
    pub title: String,
    pub console: Console,
    pub console_name: &'static str,
    /// "Omoio's portal menu doesn't work in Skylanders SuperChargers on the
    /// 3DS, so you can't put figures on the portal." Said first. Empty for a game
    /// the menu is offered in, or one with no portal.
    pub portal: String,
    /// "RPCS3 rates it Ingame: it starts, but you may hit problems before the
    /// end." Empty when it plays well, has been played in Omoio, or nobody
    /// has rated it, which only a portal warning leaves.
    pub rating: String,
    /// A problem the game is known to have on this console, from its public
    /// report: "In RPCS3 the picture can freeze at random while the sound
    /// plays on." Said after the rating. Empty for a game with none.
    pub problem: String,
    /// "The Wii U version is rated Playable in Cemu.", or "The Wii U version
    /// runs well in Omoio." for one on the tested list. With a portal
    /// warning, where the menu works instead: "The portal menu works in the
    /// Wii U version." For a game Omoio recommends a version of
    /// (`which_version`), that version alone, or that this is the one. Empty
    /// when there is no such version.
    pub better: String,
    /// For Imaginators: "Senseis and Creation Crystals made in an emulator
    /// don't work in the PS3 version. ..." (`figures::made_figures_note`),
    /// said even where nothing else is. Empty for any other game.
    pub figures: String,
    /// Why this copy most likely won't play, whatever its rating: part of it
    /// isn't there (`EmulatorBackend::missing_file`). Empty when nothing is
    /// known to be missing.
    pub files: String,
}

/// `warning` with why this copy of `game` most likely won't play, or a
/// warning of its own when there is nothing else to say about the game.
pub fn with_files(warning: Option<Warning>, game: &Imported, files: Option<String>) -> Option<Warning> {
    let Some(files) = files else { return warning };
    Some(match warning {
        Some(warning) => Warning { files, ..warning },
        None => Warning {
            title: game.title.clone(),
            console: game.console,
            console_name: game.console.short(),
            portal: String::new(),
            rating: String::new(),
            problem: String::new(),
            better: String::new(),
            figures: String::new(),
            files,
        },
    })
}

/// The warning for a Skylanders game the portal menu doesn't work in, for
/// Imaginators, whose made figures need saying, for a game with a known
/// problem on its console, or for a game whose own emulator rates it below
/// playing well. `None` when none of these: it plays well, has been played
/// in Omoio, or nobody has rated it.
pub fn warning(game: &Imported, lists: &[List]) -> Option<Warning> {
    // Without a word for the version to play, its warning reads as having
    // brought the wrong one.
    let recommended = which_version::advice(game.console, &game.title_id, &game.title).map(|advice| {
        if advice.pick { "This is still the version Omoio recommends.".to_string() } else { advice.says }
    });
    let portal = portal_warning(game);
    let rated = rated(game, lists);
    let figures = figures::made_figures_note(game.console, &game.title).unwrap_or_default();
    let problem = problems::known(game.console, &game.title).map_or("", |known| known.says);
    if portal.is_none() && rated.is_none() && figures.is_empty() && problem.is_empty() {
        return None;
    }
    let (rating, better) = rated.unwrap_or_default();
    // One version is named, Omoio's own pick where it has one: the lists'
    // line named a second one, or the same one again (Bertram, 27 October
    // 2026), or one no figure can be used in, as the Wii's Disney Infinity.
    let better = match recommended {
        Some(_) if rating.is_empty() && problem.is_empty() => String::new(),
        Some(recommended) => recommended,
        None => better,
    };
    // Where the menu works is the version to point to. One the lists rate
    // well may have no menu at all.
    let (portal, better) = match portal {
        Some(found) => found,
        None => (String::new(), better),
    };
    Some(Warning {
        title: game.title.clone(),
        console: game.console,
        console_name: game.console.short(),
        portal,
        rating,
        problem: problem.to_string(),
        better,
        figures: figures.to_string(),
        files: String::new(),
    })
}

/// The version of a game to try where this one runs slowly: Omoio's own pick
/// where it has one, as everywhere else, or what the lists and the tested
/// games say. `None` when none of them names a version.
///
/// Not where the known problem is another one than lag: Spyro's Adventure on
/// the PS3 is there for freezing, and three players found its Wii version
/// slow (Discord, November and December 2026). Never the PS3 version either:
/// its rating says how far the game gets, and nothing says it is the lighter
/// one.
pub fn better_version(game: &Imported, lists: &[List]) -> Option<(String, Console)> {
    if problems::known(game.console, &game.title).is_some_and(|known| !known.says.contains("can lag")) {
        return None;
    }
    let (_, listed) = rated(game, lists)?;
    let says = match which_version::advice(game.console, &game.title_id, &game.title) {
        Some(advice) if advice.pick => return None,
        Some(advice) => advice.says,
        None => listed,
    };
    let lower = says.to_lowercase();
    let named = |console: &Console| {
        ![game.console, Console::Ps3].contains(console)
            && lower.contains(&format!("the {} version", console.short().to_lowercase()))
    };
    let console = Console::ALL.into_iter().find(named)?;
    Some((says, console))
}

/// Why a Skylanders game can't be played in Omoio on this console, and
/// where it can.
fn portal_warning(game: &Imported) -> Option<(String, String)> {
    let elsewhere = portal_menu_elsewhere(game.console, &game.title)?;
    let name = figures::game_from_title(&game.title).map_or("this game", figures::Game::name);
    // The emulators of these three can hand it a real one (own_portal.rs).
    let without = if matches!(game.console, Console::Ps3 | Console::WiiU | Console::Wii) {
        "so you can only play it with a portal of your own, which hasn't been tried yet"
    } else {
        "so you can't put figures on the portal"
    };
    Some(if elsewhere.is_empty() {
        (
            format!("Omoio's portal menu doesn't work in {name} on any console yet, {without}."),
            String::new(),
        )
    } else {
        (
            format!(
                "Omoio's portal menu doesn't work in {name} on the {}, {without}.",
                game.console.short()
            ),
            format!("The portal menu works in {}.", versions(&elsewhere)),
        )
    })
}

/// What the game's own list says, when it rates the game below playing
/// well, and the version elsewhere that plays well.
fn rated(game: &Imported, lists: &[List]) -> Option<(String, String)> {
    if tested(game.console, &game.title).is_some() {
        return None;
    }
    let own = lists.iter().find(|list| list.console == game.console)?;
    let status = own.result(game)?;
    if !matches!(status.tone, "warn" | "bad") {
        return None;
    }

    let rating = if status.caution.is_empty() {
        format!("{} rates it {}.", own.emulator, status.label)
    } else {
        format!("{} rates it {}: {}", own.emulator, status.label, status.caution)
    };

    // A list's own rating is named first, since anyone can look it up. The
    // tested list speaks for a version its list rates lower.
    let key = same_game(&game.title);
    let regions = own.release(game).map_or(&[][..], |entry| entry.regions.as_slice());
    let better = lists
        .iter()
        .filter(|list| list.console != game.console && !key.is_empty())
        .find_map(|list| {
            let rated = sold_alike(&list.sold_in(&key), regions)
                .then(|| list.best(|entry, _, other| other == key && entry.status.tone == "go"))
                .flatten()
                .map(|entry| {
                    format!(
                        "The {} version is rated {} in {}{}.",
                        list.console.short(),
                        entry.status.label,
                        list.emulator,
                        portal_note(list.console, &entry.name)
                    )
                });
            rated.or_else(|| {
                tested(list.console, &game.title).map(|played| {
                    format!(
                        "The {} version runs well in Omoio{}.",
                        list.console.short(),
                        portal_note(list.console, played.title)
                    )
                })
            })
        })
        .unwrap_or_default();

    Some((rating, better))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rated(label: &'static str) -> Status {
        let (tone, caution) = match label {
            "Playable" | "Perfect" => ("go", ""),
            "Ingame" => ("warn", "it starts, but you may hit problems before the end."),
            "Runs" => ("warn", "it gets into the game, but major glitches make it hard to finish."),
            "Nothing" => ("bad", "it doesn't start."),
            _ => ("", ""),
        };
        Status { label, tone, explanation: "", caution }
    }

    fn entry(console: Console, title_id: &str, name: &str, label: &'static str) -> Entry {
        Entry {
            console,
            key: if title_id.is_empty() { name.to_string() } else { title_id.to_string() },
            name: name.to_string(),
            named: true,
            title_id: title_id.to_string(),
            regions: Vec::new(),
            status: rated(label),
            kind: "",
        }
    }

    /// A PS3 release, sold where the third letter of its id says.
    fn ps3(title_id: &str, name: &str, label: &'static str) -> Entry {
        let region = match title_id.as_bytes()[2] {
            b'E' => "EU",
            b'U' => "US",
            _ => "JP",
        };
        Entry { regions: vec![region], ..entry(Console::Ps3, title_id, name, label) }
    }

    fn wii_u(name: &str, label: &'static str, regions: &[&'static str]) -> Entry {
        Entry { regions: regions.to_vec(), ..entry(Console::WiiU, "", name, label) }
    }

    /// What RPCS3's list and the Cemu wiki said about the Skylanders games,
    /// and one game the other way round, on 6 October 2026.
    fn lists() -> Vec<List> {
        let both = &["US", "EU"];
        vec![
            List::new(
                Console::Ps3,
                "RPCS3",
                vec![
                    ps3("BLES01272", "Skylanders Spyro's Adventure", "Ingame"),
                    ps3("BLJM61044", "Skylanders Spyro's Adventure", "Ingame"),
                    ps3("BLES01689", "Skylanders Giants", "Playable"),
                    ps3("BLES01860", "Skylanders SWAP Force", "Ingame"),
                    ps3("BLES02055", "Skylanders Trap Team", "Ingame"),
                    ps3("BLUS31545", "Skylanders SuperChargers", "Ingame"),
                    ps3("BLES02240", "Skylanders Imaginators", "Ingame"),
                    ps3("BLES01784", "Batman: Arkham Origins", "Playable"),
                    ps3("BLES00001", "Unrated Game", ""),
                ],
            ),
            List::new(
                Console::WiiU,
                "Cemu",
                vec![
                    wii_u("Skylanders: Spyro's Adventure", "Perfect", &["JP"]),
                    wii_u("Skylanders: Giants", "Playable", both),
                    wii_u("Skylanders: Swap Force", "Runs", both),
                    wii_u("Skylanders: Trap Team", "Playable", both),
                    wii_u("Skylanders: SuperChargers", "Perfect", both),
                    wii_u("Skylanders: Imaginators", "Perfect", both),
                    wii_u("Batman: Arkham Origins", "Runs", &["US", "EU", "JP"]),
                ],
            ),
        ]
    }

    fn wii_u_game(title: &str) -> Imported {
        Imported { console: Console::WiiU, title_id: "WUD87E51FD0F7F95".into(), title: title.into() }
    }

    fn ps3_game(title_id: &str, title: &str) -> Imported {
        Imported { console: Console::Ps3, title_id: title_id.into(), title: title.into() }
    }

    fn n3ds_game(title: &str) -> Imported {
        Imported { console: Console::N3ds, title_id: String::new(), title: title.into() }
    }

    #[test]
    fn a_copy_with_part_of_it_missing_is_said_so_with_or_without_another_warning() {
        let missing = || Some("Part of it is gone.".to_string());
        let good = wii_u_game("Skylanders - Trap Team");
        assert_eq!(with_files(warning(&good, &lists()), &good, None), None);
        let alone = with_files(warning(&good, &lists()), &good, missing()).unwrap();
        assert_eq!((alone.title.as_str(), alone.console_name), ("Skylanders - Trap Team", "Wii U"));
        assert_eq!((alone.files.as_str(), alone.rating.as_str()), ("Part of it is gone.", ""));

        let game = n3ds_game("Skylanders SuperChargers");
        let both = with_files(warning(&game, &lists()), &game, missing()).unwrap();
        assert_eq!(both.files, "Part of it is gone.");
        assert_eq!(both.portal, warning(&game, &lists()).unwrap().portal);
    }

    #[test]
    fn a_skylanders_game_without_the_portal_menu_says_so_first() {
        let superchargers = warning(&n3ds_game("Skylanders SuperChargers"), &lists()).unwrap();
        assert_eq!(superchargers.title, "Skylanders SuperChargers");
        assert_eq!(superchargers.console_name, "3DS");
        assert_eq!(
            superchargers.portal,
            "Omoio's portal menu doesn't work in Skylanders SuperChargers on the 3DS, so you can't put figures on the portal."
        );
        assert_eq!(superchargers.rating, "", "no list has it");
        assert_eq!(superchargers.better, "The portal menu works in the Wii U version.");
        let swap = warning(&n3ds_game("Skylanders SWAP Force"), &[]).unwrap();
        assert_eq!(swap.better, "The portal menu works in the PS3 and Wii U versions.");
    }

    /// The menu is offered there though nobody has tried it, so only the
    /// rating is warned of, with the version that was tried.
    #[test]
    fn an_untried_version_is_warned_as_its_emulator_rates_it() {
        let superchargers = warning(&ps3_game("BLUS31545", "Skylanders SuperChargers™"), &lists()).unwrap();
        assert_eq!(superchargers.portal, "");
        assert_eq!(superchargers.rating, "RPCS3 rates it Ingame: it starts, but you may hit problems before the end.");
        assert_eq!(
            superchargers.better,
            "Omoio recommends the Wii U version. It is the only version the portal menu has been tested in."
        );
        // Imaginators' made figures are said with no list kept, too.
        let imaginators = warning(&ps3_game("BLES02240", "Skylanders Imaginators"), &[]).unwrap();
        assert_eq!((imaginators.portal.as_str(), imaginators.rating.as_str()), ("", ""));
        assert!(!imaginators.figures.is_empty());
        for title in ["Skylanders SWAP Force", "Skylanders Trap Team", "Skylanders SuperChargers Racing"] {
            let wii = Imported { console: Console::Wii, title_id: "SVXP52".into(), title: title.into() };
            assert_eq!(warning(&wii, &lists()), None, "{title}");
        }
    }

    #[test]
    fn a_better_version_is_named_with_its_console() {
        let better = |id, title| better_version(&ps3_game(id, title), &lists());
        let (says, console) = better("BLES02055", "Skylanders Trap Team").unwrap();
        assert_eq!(says, "Omoio recommends the Wii U version. It is tested with the portal menu and its villains.");
        assert_eq!(console, Console::WiiU);
        // Known for freezing, which says nothing of speed.
        assert_eq!(better("BLES01272", "Skylanders Spyro's Adventure"), None);
        // The PS3 version is rated Playable, which doesn't make it lighter.
        let batman = wii_u_game("Batman: Arkham Origins");
        assert!(warning(&batman, &lists()).unwrap().better.starts_with("The PS3 version"));
        assert_eq!(better_version(&batman, &lists()), None);
        // Rated well, played in Omoio, and rated by nobody.
        assert_eq!(better("BLES01784", "Batman: Arkham Origins"), None);
        assert_eq!(better("BLES01860", "Skylanders SWAP Force"), None);
        assert_eq!(better("BLES00001", "Unrated Game"), None);
    }

    #[test]
    fn imaginators_says_what_its_made_figures_need() {
        let ps3 = warning(&ps3_game("BLES02240", "Skylanders Imaginators"), &lists()).unwrap();
        assert!(ps3.figures.starts_with("Senseis and Creation Crystals made in an emulator don't work in the PS3 version."));
        // The Wii U's has the menu and plays Perfect, and is warned of its
        // made figures alone.
        let wii_u = warning(&wii_u_game("Skylanders Imaginators"), &lists()).unwrap();
        assert_eq!((wii_u.portal.as_str(), wii_u.rating.as_str(), wii_u.better.as_str()), ("", "", ""));
        assert!(wii_u.figures.contains("only while the Signature Patch is on"));
        assert_eq!(warning(&wii_u_game("Skylanders Trap Team"), &lists()), None, "no other game");
    }

    #[test]
    fn a_skylanders_game_omoio_cant_tell_has_the_menu_nowhere_yet() {
        let other = warning(&ps3_game("BLUS99998", "Skylanders Battlecast"), &[]).unwrap();
        assert_eq!(
            other.portal,
            "Omoio's portal menu doesn't work in this game on any console yet, so you can only play it with a portal of your own, which hasn't been tried yet."
        );
        assert_eq!(other.better, "");
    }

    #[test]
    fn a_skylanders_game_with_the_portal_menu_gets_no_portal_warning() {
        assert_eq!(warning(&ps3_game("BLES02055", "Skylanders Trap Team"), &lists()).unwrap().portal, "");
        assert_eq!(warning(&wii_u_game("Skylanders SuperChargers"), &lists()), None);
        // Offered untested, and Cemu rates it Perfect.
        assert_eq!(warning(&wii_u_game("Skylanders: Spyro's Adventure"), &lists()), None);
        assert_eq!(warning(&ps3_game("BLES01860", "Skylanders SWAP Force"), &[]), None);
        // Spyro's Adventure on the PS3 has the menu, and is warned of its
        // rating alone.
        let spyro = warning(&ps3_game("BLES01272", "Skylanders Spyro's Adventure"), &lists()).unwrap();
        assert_eq!(spyro.portal, "");
        assert!(spyro.rating.starts_with("RPCS3 rates it Ingame"));
    }

    /// Trap Team on the PS3 came off the tested list on 27 October 2026,
    /// since it runs with drops and lag in RPCS3. Its portal menu stays.
    #[test]
    fn trap_team_on_the_ps3_is_warned_as_rpcs3_rates_it_and_names_the_wii_u_version() {
        let trap_team = warning(&ps3_game("BLES02055", "Skylanders Trap Team"), &lists()).unwrap();
        assert_eq!(trap_team.rating, "RPCS3 rates it Ingame: it starts, but you may hit problems before the end.");
        assert_eq!(trap_team.problem, "The PS3 version can lag, and dark bars can show on the ground.");
        assert!(trap_team.better.starts_with("Omoio recommends the Wii U version."), "{}", trap_team.better);
        let game = ps3_game("BLES02055", "Skylanders Trap Team");
        assert_eq!(
            lists_line(&game, &lists()),
            "The Wii U version is rated Playable in Cemu, and the portal menu works in it."
        );
        assert!(has_portal_menu(Console::Ps3, "Skylanders Trap Team"));

        // With the Wii U's list not rating it, the tested list speaks for it.
        let lists = vec![
            List::new(Console::Ps3, "RPCS3", vec![ps3("BLES02055", "Skylanders Trap Team", "Ingame")]),
            List::new(Console::WiiU, "Cemu", vec![wii_u("Skylanders: Trap Team", "", &[])]),
        ];
        assert_eq!(lists_line(&game, &lists), "The Wii U version runs well in Omoio, and the portal menu works in it.");
    }

    /// RPCS3 issue 13844: Spyro's Adventure freezes at random on the PS3.
    #[test]
    fn a_known_problem_is_said_with_the_rest_of_the_warning() {
        let freezes = "In RPCS3 the picture can freeze at random while the sound plays on.";
        let spyro = warning(&ps3_game("BLUS30779", "Skylanders Spyro's Adventure"), &lists()).unwrap();
        assert!(spyro.rating.starts_with("RPCS3 rates it Ingame"));
        assert_eq!(spyro.problem, freezes);
        // Said with no list kept as well, where there is nothing else to say.
        let unrated = warning(&ps3_game("BLUS30779", "Skylanders Spyro's Adventure"), &[]).unwrap();
        assert_eq!((unrated.portal.as_str(), unrated.rating.as_str(), unrated.problem.as_str()), ("", "", freezes));
        // The Wii's has none, and neither has any other game.
        let wii = Imported { console: Console::Wii, title_id: "SSPP52".into(), title: "Skylanders Spyro's Adventure".into() };
        assert_eq!(warning(&wii, &lists()), None);
        assert_eq!(warning(&ps3_game("BLES02240", "Skylanders Imaginators"), &lists()).unwrap().problem, "");
    }

    /// Rated Playable, but players get stuck in it, and it is still the one
    /// set-up told them to play.
    #[test]
    fn giants_on_the_ps3_says_it_can_get_stuck() {
        let giants = warning(&ps3_game("BLES01689", "Skylanders Giants"), &lists()).unwrap();
        assert!(giants.problem.contains("get stuck"));
        assert_eq!((giants.portal.as_str(), giants.rating.as_str()), ("", ""));
        assert_eq!(giants.better, "This is still the version Omoio recommends.");
    }

    /// The ratings of both lists on 25 December 2026. The Wii's is rated
    /// better, but the base menu doesn't work there.
    #[test]
    fn disney_infinity_on_the_ps3_never_points_to_a_version_without_the_menu() {
        let lists = vec![
            List::new(Console::Ps3, "RPCS3", vec![ps3("BLES01842", "Disney Infinity", "Ingame")]),
            List::new(Console::Wii, "Dolphin", vec![entry(Console::Wii, "SQIP4Q", "Disney Infinity", "Playable")]),
        ];
        let game = ps3_game("BLES01842", "Disney Infinity");
        assert_eq!(lists_line(&game, &lists), "The Wii version is rated Playable in Dolphin.");
        let infinity = warning(&game, &lists).unwrap();
        assert!(infinity.rating.starts_with("RPCS3 rates it Ingame"));
        assert!(infinity.problem.contains("blocky squares"));
        assert_eq!(infinity.better, "This is still the version Omoio recommends.");

        // Rated poorly itself, the Wii U's names the PS3's alone.
        let lists = vec![
            List::new(Console::WiiU, "Cemu", vec![wii_u("Disney Infinity", "Runs", &[])]),
            List::new(Console::Wii, "Dolphin", vec![entry(Console::Wii, "SQIP4Q", "Disney Infinity", "Playable")]),
        ];
        assert_eq!(warning(&wii_u_game("Disney Infinity"), &lists).unwrap().better, "Omoio recommends the PS3 version.");
    }

    /// The version the lists point to, before the warning weighs it.
    fn lists_line(game: &Imported, lists: &[List]) -> String {
        super::rated(game, lists).map(|(_, better)| better).unwrap_or_default()
    }

    /// The lists' line beside the freeze named the Wii U's, or the Wii's
    /// again.
    #[test]
    fn a_known_problem_names_the_better_version_alone() {
        let mut lists = lists();
        let spyro = "Skylanders: Spyro's Adventure";
        lists.push(List::new(
            Console::Wii,
            "Dolphin",
            vec![Entry { regions: vec!["EU"], ..entry(Console::Wii, "SSPP52", spyro, "Perfect") }],
        ));
        for title_id in ["BLES01272", "BLJM61044"] {
            let game = ps3_game(title_id, "Skylanders Spyro's Adventure");
            assert_ne!(lists_line(&game, &lists), "", "{title_id}: the lists name a version");
            let warning = warning(&game, &lists).unwrap();
            assert!(warning.better.starts_with("Omoio recommends the Wii version."), "{title_id}");
            assert!(!warning.better.contains("Dolphin"), "{title_id}: {}", warning.better);
        }
    }

    #[test]
    fn no_better_version_is_offered_when_the_other_one_has_problems_too() {
        let lists = vec![
            List::new(Console::Ps3, "RPCS3", vec![ps3("BLES00002", "Some Game", "Ingame")]),
            List::new(Console::WiiU, "Cemu", vec![wii_u("Some Game", "Runs", &[])]),
        ];
        let warning = warning(&ps3_game("BLES00002", "Some Game"), &lists).unwrap();
        assert_eq!(warning.better, "", "Cemu rates the Wii U version Runs");
    }

    #[test]
    fn a_game_that_plays_well_or_has_no_rating_gets_no_warning() {
        assert_eq!(warning(&ps3_game("BLES01784", "Batman: Arkham Origins"), &lists()), None);
        assert_eq!(warning(&ps3_game("BLES00001", "Unrated Game"), &lists()), None);
        assert_eq!(warning(&ps3_game("BLES99999", "A Game Nobody Listed"), &lists()), None);
        assert_eq!(warning(&wii_u_game("Batman: Arkham Origins"), &[]), None, "no lists yet");
    }

    #[test]
    fn a_wii_u_game_is_found_by_its_name() {
        let warning = warning(&wii_u_game("Batman Arkham Origins"), &lists()).unwrap();
        assert_eq!(warning.console_name, "Wii U");
        assert_eq!(warning.portal, "", "not a Skylanders game");
        assert_eq!(
            warning.rating,
            "Cemu rates it Runs: it gets into the game, but major glitches make it hard to finish."
        );
        assert_eq!(warning.better, "The PS3 version is rated Playable in RPCS3.");
    }

    /// The Cemu wiki rates SWAP Force Runs, from before Cemu's Portal
    /// Stability Fix pack. It has been played in Omoio since.
    #[test]
    fn a_tested_game_gets_no_warning_on_either_console() {
        assert_eq!(warning(&wii_u_game("Skylanders - Swap Force"), &lists()), None);
        assert_eq!(warning(&wii_u_game("Skylanders - Trap Team"), &lists()), None);
        assert_eq!(warning(&ps3_game("BLES01860", "Skylanders SWAP Force"), &lists()), None);
    }

    #[test]
    fn a_version_sold_in_one_region_is_offered_only_to_a_copy_from_there() {
        // Spyro's Adventure came out on the Wii U in Japan only. Its PS3
        // warning leaves the lists' line out for its known problem, so the
        // line is asked for itself.
        let european = lists_line(&ps3_game("BLES01272", "Skylanders Spyro's Adventure"), &lists());
        assert_eq!(european, "");
        let japanese = lists_line(&ps3_game("BLJM61044", "Skylanders Spyro's Adventure"), &lists());
        assert_eq!(japanese, "The Wii U version is rated Perfect in Cemu.");

        // A PS3 release found in one region doesn't mean the game came out
        // only there: RPCS3's list holds the releases somebody tested.
        let lists_one_release = vec![
            List::new(Console::Ps3, "RPCS3", vec![ps3("BLUS31147", "Batman: Arkham Origins", "Playable")]),
            List::new(Console::WiiU, "Cemu", vec![wii_u("Batman: Arkham Origins", "Runs", &["US", "EU"])]),
        ];
        let from_wii_u = warning(&wii_u_game("Batman: Arkham Origins"), &lists_one_release).unwrap();
        assert_eq!(from_wii_u.better, "The PS3 version is rated Playable in RPCS3.");

        // Where the list gives no regions, the version is offered.
        let lists = vec![
            List::new(Console::Ps3, "RPCS3", vec![ps3("BLES01272", "Skylanders Spyro's Adventure", "Ingame")]),
            List::new(Console::WiiU, "Cemu", vec![wii_u("Skylanders: Spyro's Adventure", "Perfect", &[])]),
        ];
        let unknown = lists_line(&ps3_game("BLES01272", "Skylanders Spyro's Adventure"), &lists);
        assert_eq!(unknown, "The Wii U version is rated Perfect in Cemu.");
    }

    /// The Dolphin wiki lists a release per id, as RPCS3's list does. It
    /// rated Spyro's Adventure on the Wii five stars on 8 October 2026.
    #[test]
    fn a_wii_version_that_plays_well_in_dolphin_is_offered() {
        let mut lists = lists();
        let spyro = "Skylanders: Spyro's Adventure";
        lists.push(List::new(
            Console::Wii,
            "Dolphin",
            vec![
                Entry { regions: vec!["EU"], ..entry(Console::Wii, "SSPP52", spyro, "Perfect") },
                Entry { regions: vec!["US"], ..entry(Console::Wii, "SSPE52", spyro, "Perfect") },
            ],
        ));
        // The Wii U version came out in Japan only, so the Wii's is offered.
        let european = lists_line(&ps3_game("BLES01272", "Skylanders Spyro's Adventure"), &lists);
        assert_eq!(european, "The Wii version is rated Perfect in Dolphin, and the portal menu works in it.");
    }

    #[test]
    fn a_release_the_list_lacks_is_rated_like_the_rest_of_its_game() {
        let warning = warning(&ps3_game("BLUS31600", "Skylanders Imaginators"), &lists()).unwrap();
        assert!(warning.rating.starts_with("RPCS3 rates it Ingame"));
        assert!(warning.better.starts_with("Omoio recommends the Wii U version."), "{}", warning.better);
    }

    #[test]
    fn the_portal_menu_is_only_mentioned_where_it_works() {
        // The menu is offered untested in the Wii U's Giants and the Wii's
        // SWAP Force, and not at all on the 3DS.
        let lists = vec![
            List::new(Console::Ps3, "RPCS3", vec![entry(Console::Ps3, "BLES01689", "Skylanders Giants", "Nothing")]),
            List::new(Console::WiiU, "Cemu", vec![entry(Console::WiiU, "", "Skylanders: Giants", "Playable")]),
        ];
        let giants = ps3_game("BLES01689", "Skylanders Giants");
        assert_eq!(warning(&giants, &lists).unwrap().rating, "RPCS3 rates it Nothing: it doesn't start.");
        assert_eq!(lists_line(&giants, &lists), "The Wii U version is rated Playable in Cemu.");
        assert_eq!(portal_note(Console::Wii, "Skylanders SWAP Force"), "");
        assert_eq!(portal_note(Console::N3ds, "Skylanders SWAP Force"), "");
    }
}
