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
use crate::core::library::Game;
use crate::core::settings::Settings;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::AppHandle;

/// `OWN_PORTAL` in api.ts is the same key.
const KEY: &str = "Controls\nPortal";
const OWN: &str = "My own portal";
const CHOICES: [&str; 2] = ["Omoio's portal", OWN];

/// What the menu's key says while a game is on it, and its page (`page_note`).
pub const NOTE: &str =
    "This game uses your own portal, so the portal menu is off. Put your figures on the portal, or change Portal in this game's settings.";

/// `NOTE` on the game's page, with who can play it where that isn't everyone.
pub fn page_note(console: Console, title: &str) -> String {
    one_player_note(console, title).map_or(NOTE.to_string(), |alone| format!("{NOTE} {alone}"))
}

/// Whether the running game was started on the player's own portal. The
/// choice can change while a game runs, and the emulator read it as it
/// started.
static IN_THIS_GAME: AtomicBool = AtomicBool::new(false);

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
        " While your own is plugged in, the game uses it whatever is chosen here, so unplug it to use Omoio's."
    };
    Setting {
        key: KEY.to_string(),
        group: "Controls".to_string(),
        name: "Portal".to_string(),
        label: "Portal".to_string(),
        hint: format!(
            "Left on default, it is Omoio's, which the portal menu fills. Your own has to be a portal for \
             PlayStation, Wii or Wii U, made ready below and plugged in before the game starts. An Xbox portal won't \
             work.{takes}{which} This hasn't been tried with a real portal yet."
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

/// Notes down, as a game starts, which portal it is on.
pub fn starting(app: &AppHandle, title_id: &str) {
    IN_THIS_GAME.store(picked(app, title_id), Ordering::Relaxed);
}

pub fn in_this_game() -> bool {
    IN_THIS_GAME.load(Ordering::Relaxed)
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
    Settings::edit(&crate::commands::settings_path(app)?, |settings| match choice {
        Some(choice) => settings.portals.insert(title_id.to_string(), choice),
        None => settings.portals.remove(title_id),
    })
    .map_err(|_| "Couldn't save this game's settings.".to_string())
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
    fn nobody_is_sent_elsewhere_for_a_driver() {
        for console in [Console::Ps3, Console::WiiU, Console::Wii] {
            let hint = option(console, "Skylanders: Trap Team").hint;
            assert!(!hint.contains("Zadig") && !hint.contains("driver") && !hint.contains("  "), "{hint}");
            assert!(hint.contains("hasn't been tried with a real portal yet"));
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
