//! A Skylanders game played on the player's own portal, in place of the one
//! Omoio's menu fills. Chosen for one game in its settings sheet and kept in
//! Omoio's settings, since no emulator has such a choice of its own.
//!
//! Every emulator Omoio runs can hand a game the real portal with USB id
//! 1430:0150, the PlayStation, Wii and Wii U kind, through libusb:
//!
//! - RPCS3 has it on its list of devices to pass through, and makes its own
//!   portal only when no real one was found (`device_allow_list` and
//!   `perform_scan`, rpcs3/Emu/Cell/lv2/sys_usbd.cpp, build eee3f0f7).
//! - Cemu looks for it first, and plugs its own in only when none is there
//!   (`AttachDefaultBackends`, src/Cafe/OS/libs/nsyshid/
//!   AttachDefaultBackends.cpp and Whitelist.cpp, v2.6-2).
//! - Dolphin passes through what its settings list, and its own portal is a
//!   switch (`USBScanner::AddNewDevices` and `AddEmulatedDevices`,
//!   Core/IOS/USB/USBScanner.cpp, 2609a; backends/dolphin/mod.rs,
//!   `own_portal_args`).
//!
//! All read on 22 December 2026, none tried with a real portal. So on RPCS3
//! and Cemu a real portal that is plugged in is used whatever is chosen, and
//! the hint and a question before the start say so. libusb needs the WinUSB
//! driver on the portal, which Omoio switches it to when the player asks
//! (real_portal.rs).

use crate::core::console::{Console, Features};
use crate::core::figures::{self, game_from_title, is_skylanders, one_player_note};
use crate::core::game_settings::{Chosen, GameSettings, Setting};
use crate::core::library::{Game, Library};
use crate::core::settings::Settings;
use crate::real_portal::{self, Start};
use crate::session::Session;
use serde::Serialize;
use std::sync::{Mutex, PoisonError};
use tauri::{AppHandle, Manager};

/// `OWN_PORTAL` in api.ts is the same key.
const KEY: &str = "Controls\nPortal";
const OWN: &str = "My own portal";
const CHOICES: [&str; 2] = ["Omoio's portal", OWN];

/// What the menu's key says while a game is on it, and its page (`page_note`).
pub const NOTE: &str =
    "This game uses your own portal, so the portal menu is off. Put your figures on the portal, or change Portal in this game's settings.";

/// The same for a game set to Omoio's portal that took the player's own.
const TOOK_IT: &str =
    "Your own portal was plugged in when this game started, so the game uses that one and the portal menu is off. To use the menu, quit the game, unplug the portal and start the game again.";

/// `NOTE` on the game's page, with who can play it where that isn't everyone.
pub fn page_note(console: Console, title: &str) -> String {
    one_player_note(console, title).map_or(NOTE.to_string(), |alone| format!("{NOTE} {alone}"))
}

/// What the menu's key says when the running game was started on the player's
/// own portal, and `None` when it wasn't. The choice can change while a game
/// runs, and the emulator read it as it started.
static IN_THIS_GAME: Mutex<Option<&str>> = Mutex::new(None);

fn offered(features: Features, game: &Game) -> bool {
    features.portal && is_skylanders(&game.title)
}

/// Which portals the game itself turns away. Read in shop guides and wikis,
/// 25 December 2026. They disagree about SuperChargers and Imaginators, so
/// nothing is said there.
fn takes(title: &str) -> &'static str {
    match game_from_title(title) {
        Some(figures::Game::TrapTeam) => " Trap Team only takes its own, the Traptanium Portal.",
        Some(figures::Game::SwapForce) => " SWAP Force doesn't take the portals from Spyro's Adventure and Giants.",
        _ => "",
    }
}

fn option(console: Console, title: &str) -> Setting {
    let takes = takes(title);
    let which = if console == Console::Wii {
        ""
    } else {
        " While yours is plugged in, the game always uses it. Unplug it to use Omoio's."
    };
    Setting {
        key: KEY.to_string(),
        group: "Controls".to_string(),
        name: "Portal".to_string(),
        label: "Portal".to_string(),
        hint: format!(
            "Default is Omoio's, which the portal menu fills. To use your own, make it ready below and plug it in \
             before the game starts. An Xbox portal won't work.{takes}{which}"
        ),
        kind: "choice".to_string(),
        choices: &CHOICES,
        default: String::new(),
        min: 0,
        max: 0,
        common: true,
    }
}

pub(crate) fn kept(app: &AppHandle) -> Settings {
    crate::commands::settings_path(app).map(|file| Settings::load(&file)).unwrap_or_default()
}

/// Whether this game is set to the player's own portal. Only a Skylanders
/// game can be.
pub fn picked(app: &AppHandle, title_id: &str) -> bool {
    picks(&kept(app), title_id)
}

/// The same from settings already read, for a whole list of games.
pub fn picks(settings: &Settings, title_id: &str) -> bool {
    settings.portals.get(title_id).is_some_and(|choice| choice == OWN)
}

/// Whether the portal menu opens in this game. It does in a disc image known
/// only as Skylanders too (`figures::menu_note`).
fn has_menu(features: Features, game: &Game) -> bool {
    offered(features, game) && figures::menu_note(features, game.console, &game.title).is_none()
}

/// RPCS3 and Cemu take a real portal that is plugged in, whatever is chosen.
fn takes_what_is_there(console: Console) -> bool {
    matches!(console, Console::Ps3 | Console::WiiU)
}

/// What a start has to do with the player's own portal, for the question
/// before it. `listed` is whether the emulator's own settings have it. A
/// player who chose Omoio's portal in Dolphin isn't asked again.
fn start(console: Console, own: bool, chose: bool, menu: bool, listed: bool) -> Option<Start> {
    match (own, takes_what_is_there(console), menu) {
        (true, ..) => Some(Start::SetToIt),
        (false, true, true) => Some(Start::TakesIt),
        (false, true, false) => Some(Start::NeedsIt),
        (false, false, _) => (!chose && (!menu || listed)).then_some(Start::LeavesIt),
    }
}

/// What to ask before this game starts, title and words.
pub fn start_warning(app: &AppHandle, backend: &dyn crate::backends::EmulatorBackend, game: &Game) -> Option<(&'static str, String)> {
    let features = backend.features();
    if !offered(features, game) {
        return None;
    }
    let settings = kept(app);
    let chose = settings.portals.contains_key(&game.title_id);
    let own = picks(&settings, &game.title_id);
    let start = start(game.console, own, chose, has_menu(features, game), backend.lists_real_portal(app))?;
    real_portal::start_warning(start)
}

/// Whether the emulator would give this game the player's own portal where
/// Omoio's was meant.
fn takes_over(features: Features, game: &Game) -> bool {
    takes_what_is_there(game.console) && has_menu(features, game) && real_portal::is_plugged_in()
}

/// Notes down, as a game starts, which portal it is on.
pub fn starting(app: &AppHandle, features: Features, game: &Game) {
    let note = if picked(app, &game.title_id) {
        Some(NOTE)
    } else {
        takes_over(features, game).then_some(TOOK_IT)
    };
    *IN_THIS_GAME.lock().unwrap_or_else(PoisonError::into_inner) = note;
}

/// What to say in place of the menu, in a game on the player's own portal.
pub fn note_in_this_game() -> Option<&'static str> {
    *IN_THIS_GAME.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the game runs on the player's own portal. `None` while it doesn't
/// run.
pub fn runs_on_it(app: &AppHandle, title_id: &str) -> Option<bool> {
    let runs = app.state::<Session>().playing().is_some_and(|playing| playing.title_id == title_id);
    runs.then(|| note_in_this_game().is_some())
}

/// Whether the game is on the player's own portal, or would be if it was
/// started now.
pub fn in_use(app: &AppHandle, features: Features, game: &Game) -> bool {
    runs_on_it(app, &game.title_id).unwrap_or_else(|| picked(app, &game.title_id) || takes_over(features, game))
}

/// Adds the choice to what the game's emulator offers.
pub fn add(app: &AppHandle, features: Features, game: &Game, settings: &mut GameSettings) {
    if !offered(features, game) {
        return;
    }
    settings.options.push(option(game.console, &game.title));
    if !settings.common_groups.iter().any(|group| group == "Controls") {
        settings.common_groups.push("Controls".to_string());
    }
    if let Some(choice) = kept(app).portals.get(&game.title_id) {
        settings.chosen.insert(KEY.to_string(), choice.clone());
    }
}

/// Takes the choice out of what the sheet saves, so no emulator is handed
/// it.
pub fn take(chosen: &mut Chosen) -> Option<String> {
    chosen.remove(KEY).filter(|choice| CHOICES.contains(&choice.as_str()))
}

/// Keeps the choice, or forgets it when it was put back on default.
pub fn keep(app: &AppHandle, title_id: &str, choice: Option<String>) -> Result<(), String> {
    if kept(app).portals.get(title_id) == choice.as_ref() {
        return Ok(());
    }
    Settings::edit(&crate::commands::settings_path(app)?, |settings| chose(settings, title_id, choice))
    .map_err(|_| "Couldn't save this game's settings.".to_string())
}

/// A choice made for this one game, which is what counts from then on.
fn chose(settings: &mut Settings, title_id: &str, choice: Option<String>) {
    settings.portals_before.remove(title_id);
    match choice {
        Some(choice) => settings.portals.insert(title_id.to_string(), choice),
        None => settings.portals.remove(title_id),
    };
}

/// The Skylanders games in the library, for the one press that sets them all.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Games {
    all: usize,
    /// Those set to the player's own portal.
    own: usize,
    /// Which of them turn older portals away, or empty.
    takes: String,
}

fn skylanders_games(app: &AppHandle) -> Result<Vec<Game>, String> {
    let library = Library::load(&crate::commands::library_path(app)?);
    let offers = |game: &&Game| crate::backends::for_console(game.console).is_some_and(|backend| offered(backend.features(), game));
    Ok(library.games().iter().filter(offers).cloned().collect())
}

fn count(games: &[Game], settings: &Settings) -> Games {
    let mut takes: Vec<&str> = games.iter().map(|game| takes(&game.title).trim()).filter(|says| !says.is_empty()).collect();
    takes.sort_unstable();
    takes.dedup();
    let own = games.iter().filter(|game| picks(settings, &game.title_id)).count();
    Games { all: games.len(), own, takes: takes.join(" ") }
}

fn set_all(games: &[Game], settings: &mut Settings, own: bool) {
    for game in games {
        let was = picks(settings, &game.title_id);
        if own && !was {
            // One set to Omoio's by hand is so again after.
            if let Some(before) = settings.portals.insert(game.title_id.clone(), OWN.to_string()) {
                settings.portals_before.insert(game.title_id.clone(), before);
            }
        } else if !own && was {
            let before = settings.portals_before.remove(&game.title_id);
            chose(settings, &game.title_id, before);
        }
    }
}

#[tauri::command(async)]
pub fn own_portal_games(app: AppHandle) -> Result<Games, String> {
    Ok(count(&skylanders_games(&app)?, &kept(&app)))
}

/// Sets every Skylanders game to the player's own portal, or back to what it
/// was on before.
#[tauri::command(async)]
pub fn set_own_portal_games(app: AppHandle, own: bool) -> Result<Games, String> {
    let games = skylanders_games(&app)?;
    Settings::edit(&crate::commands::settings_path(&app)?, |settings| set_all(&games, settings, own))
    .map_err(|_| "Couldn't save that setting.".to_string())?;
    Ok(count(&games, &kept(&app)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_for_one_player_says_so_on_the_players_own_portal_too() {
        assert!(page_note(Console::WiiU, "Skylanders: Giants").contains("Only player 1 can play it"));
        assert_eq!(page_note(Console::Ps3, "Skylanders: Giants"), NOTE);
        assert_eq!(page_note(Console::WiiU, "Skylanders SWAP Force"), NOTE);
    }

    #[test]
    fn only_the_game_set_to_it_is_on_the_players_own_portal() {
        let mut settings = Settings::default();
        settings.portals.insert("BLES01234".to_string(), OWN.to_string());
        settings.portals.insert("BLES05678".to_string(), CHOICES[0].to_string());
        assert!(picks(&settings, "BLES01234"));
        assert!(!picks(&settings, "BLES05678") && !picks(&settings, "BLES09999"));
    }

    #[test]
    fn one_press_sets_every_skylanders_game_and_takes_it_back() {
        let game = |id: &str, title: &str| Game::not_set_up(Console::WiiU, id.into(), title.into());
        let games = [game("A", "Skylanders: Giants"), game("B", "Skylanders: Trap Team"), game("C", "Skylanders: Trap Team")];
        let mut settings = Settings::default();
        settings.portals.insert("A".to_string(), CHOICES[0].to_string());
        settings.portals.insert("OTHER".to_string(), OWN.to_string());
        let before = count(&games, &settings);
        assert_eq!((before.all, before.own), (3, 0));
        assert_eq!(before.takes, "Trap Team only takes its own, the Traptanium Portal.", "said once");
        set_all(&games, &mut settings, true);
        assert_eq!(count(&games, &settings).own, 3);
        set_all(&games, &mut settings, false);
        assert_eq!(count(&games, &settings).own, 0);
        assert_eq!(settings.portals["A"], CHOICES[0], "Omoio's, as chosen for it by hand");
        assert_eq!(settings.portals.len(), 2, "a game that isn't in the library any more is left as it was");
        assert!(settings.portals_before.is_empty());
        // One chosen by itself in between is what counts.
        set_all(&games, &mut settings, true);
        chose(&mut settings, "A", Some(OWN.to_string()));
        set_all(&games, &mut settings, false);
        assert!(!settings.portals.contains_key("A"));
        // Switching off again takes no choice away.
        settings.portals.insert("B".to_string(), CHOICES[0].to_string());
        set_all(&games, &mut settings, false);
        assert_eq!(settings.portals["B"], CHOICES[0]);
    }

    #[test]
    fn a_start_has_to_do_with_the_players_portal_where_the_game_would_meet_it() {
        for console in [Console::Ps3, Console::WiiU, Console::Wii] {
            assert_eq!(start(console, true, true, true, false), Some(Start::SetToIt));
        }
        // Chosen or not, RPCS3 and Cemu take it.
        for chose in [true, false] {
            assert_eq!(start(Console::WiiU, false, chose, true, false), Some(Start::TakesIt));
            assert_eq!(start(Console::Ps3, false, chose, false, false), Some(Start::NeedsIt));
        }
        assert_eq!(start(Console::Wii, false, false, true, false), None, "Dolphin leaves it alone");
        assert_eq!(start(Console::Wii, false, false, true, true), Some(Start::LeavesIt), "set up in Dolphin before");
        assert_eq!(start(Console::Wii, false, false, false, false), Some(Start::LeavesIt), "no menu to play with");
        assert_eq!(start(Console::Wii, false, true, true, true), None, "Omoio's was chosen");
    }

    #[test]
    fn nobody_is_sent_elsewhere_for_a_driver() {
        for console in [Console::Ps3, Console::WiiU, Console::Wii] {
            let hint = option(console, "Skylanders: Trap Team").hint;
            assert!(!hint.contains("Zadig") && !hint.contains("driver") && !hint.contains("  "), "{hint}");
        }
    }

    #[test]
    fn a_game_that_turns_older_portals_away_says_so() {
        let hint = |title| option(Console::WiiU, title).hint;
        assert!(hint("Skylanders: Trap Team").contains("Traptanium"));
        assert!(hint("Skylanders SWAP Force").contains("doesn't take the portals from Spyro's Adventure and Giants"));
        for other in ["Skylanders: Giants", "Skylanders SuperChargers"] {
            assert!(!hint(other).contains("take"), "{other}");
        }
    }

    #[test]
    fn the_choice_never_reaches_the_emulator() {
        let mut chosen: Chosen = [(KEY.to_string(), OWN.to_string()), ("Video\nVSync".to_string(), "true".to_string())].into();
        assert_eq!(take(&mut chosen).as_deref(), Some(OWN));
        assert_eq!(chosen.len(), 1);
        chosen.insert(KEY.to_string(), "Something else".to_string());
        assert_eq!(take(&mut chosen), None);
        assert_eq!(chosen.len(), 1);
    }
}
