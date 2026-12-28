//! RetroAchievements, which Dolphin keeps for Wii and GameCube games on its
//! own: Omoio switches them on and opens the window where the player logs in.
//!
//! The player types their name and password into Dolphin and nowhere else.
//! Dolphin sends the password to RetroAchievements once, never saves it, and
//! keeps the token it gets back (`AchievementSettingsWidget::Login` in
//! DolphinQt/Achievements/AchievementSettingsWidget.cpp and `LoginCallback`
//! in Core/AchievementManager.cpp). All of it is in `[Achievements]` of
//! RetroAchievements.ini (Core/Config/AchievementSettings.cpp), of which
//! Omoio writes `Enabled` alone and asks only whether there is a token. All
//! in Dolphin 2609a, read 22 December 2026.
//!
//! The achievements themselves aren't listed. RetroAchievements hands them
//! out for a web API key of the player's own (api-docs.retroachievements.org),
//! which its site says to treat like a password, and Dolphin's token isn't
//! one. Dolphin's window lists a game's while it runs.

use super::{ini, install, portal, settings};
use crate::backends::qt::{self, Automation};
use std::path::Path;
use tauri::AppHandle;

const FILE: &str = "RetroAchievements.ini";
const SECTION: &str = "Achievements";

/// The window's way through the main window's menus (`MenuBar::AddToolsMenu`,
/// DolphinQt/MenuBar.cpp).
const MENU: [&str; 2] = ["Tools", "Achievements"];

const CLOSE_FIRST: &str = "Close Dolphin first.";

#[derive(serde::Serialize)]
pub struct State {
    pub on: bool,
    pub logged_in: bool,
}

/// `config` is Dolphin's folder of settings files.
fn state_in(config: &Path) -> State {
    let text = ini::read(&config.join(FILE)).unwrap_or_default();
    State {
        on: ini::get(&text, SECTION, "Enabled").is_some_and(|value| value.trim().eq_ignore_ascii_case("true")),
        logged_in: ini::get(&text, SECTION, "ApiToken").is_some_and(|token| !token.trim().is_empty()),
    }
}

/// Whether they are on, for what a game needs set (settings.rs).
pub(super) fn on(config: &Path) -> bool {
    state_in(config).on
}

pub fn state(app: &AppHandle) -> Result<State, String> {
    Ok(state_in(&install::user_dir(app)?.join("Config")))
}

/// Refused while Dolphin runs, which writes the file over as it closes.
pub fn set(app: &AppHandle, on: bool) -> Result<(), String> {
    if install::running(app) {
        return Err(CLOSE_FIRST.to_string());
    }
    let file = install::user_dir(app)?.join("Config").join(FILE);
    ini::update(&file, &[(SECTION, "Enabled", if on { "True" } else { "False" })])
        .map_err(|_| "Couldn't change Dolphin's settings. Try again in a moment.".to_string())
}

/// Opens Dolphin with its Achievements window, leaves both to the player,
/// and returns once Dolphin is closed again.
pub fn open(app: &AppHandle) -> Result<(), String> {
    if install::running(app) {
        return Err(CLOSE_FIRST.to_string());
    }
    open_in(&install::exe_path(app)?, &install::user_dir(app)?, &crate::portal_menu::folder(app)?)?
        .wait()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn open_in(exe: &Path, user: &Path, figures: &Path) -> Result<std::process::Child, String> {
    // Without these Dolphin may ask its first questions in front, or speak
    // the language of Windows, whose menus Omoio doesn't know.
    settings::prepare(&user.join("Config"), None, figures)
        .map_err(|_| "Couldn't change Dolphin's settings. Try again in a moment.".to_string())?;
    let mut child = install::command(exe).arg("--user").arg(user).spawn().map_err(|_| "Couldn't start Dolphin.".to_string())?;
    let pid = child.id();
    let Some(main) = qt::soon(portal::START_WAIT, || portal::main_window(pid).filter(|&window| qt::visible(window))) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Dolphin didn't open. Try again.".to_string());
    };
    let opened = Automation::new()
        .is_some_and(|automation| automation.window(main).is_some_and(|menus| qt::choose_from_menus(&automation, pid, &menus, &MENU)));
    if opened {
        Ok(child)
    } else {
        // Leave Dolphin open for the player, and reap it once it closes.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Err("Log in from the Tools menu in Dolphin, under Achievements.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    use crate::backends::qt::UIA_ButtonControlTypeId;
    #[cfg(windows)]
    use windows::Win32::UI::Accessibility::UIA_ButtonControlTypeId;

    #[test]
    fn dolphins_file_says_whether_they_are_on_and_logged_in() {
        let config = std::env::temp_dir().join(format!("omoio-retro-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&config);
        std::fs::create_dir_all(&config).unwrap();
        let state = |text: &str| {
            std::fs::write(config.join(FILE), text).unwrap();
            let State { on, logged_in } = state_in(&config);
            (on, logged_in)
        };
        assert!(!on(&config));
        assert_eq!(state(""), (false, false));
        assert_eq!(state("[Achievements]\nEnabled = True\nUsername = someone\nApiToken = \n"), (true, false));
        assert_eq!(state("[Achievements]\nEnabled = False\nApiToken = abc\n"), (false, true));
        // Switching keeps the rest of Dolphin's file.
        ini::update(&config.join(FILE), &[(SECTION, "Enabled", "True")]).unwrap();
        let text = std::fs::read_to_string(config.join(FILE)).unwrap();
        assert!(text.contains("ApiToken = abc") && state_in(&config).on);
        let _ = std::fs::remove_dir_all(&config);
    }

    /// Opens the Achievements window of a copy of Dolphin, in the folder
    /// OMOIO_DOLPHIN_COPY names, and closes that copy again.
    #[test]
    #[ignore = "starts a copy of Dolphin"]
    fn a_copy_of_dolphin_opens_its_achievements_window() {
        let dolphin = std::path::PathBuf::from(std::env::var("OMOIO_DOLPHIN_COPY").unwrap());
        let user = dolphin.join("User");
        ini::update(&user.join("Config").join(FILE), &[(SECTION, "Enabled", "True")]).unwrap();
        let mut child = open_in(&dolphin.join("Dolphin.exe"), &user, &dolphin.join("figures")).unwrap();
        let buttons: Option<Vec<String>> = qt::arrives(child.id(), "Achievements").and_then(|window| {
            let automation = Automation::new()?;
            let buttons = automation.of_kind(&automation.window(window)?, UIA_ButtonControlTypeId);
            Some(buttons.iter().map(qt::name).collect())
        });
        let _ = child.kill();
        let _ = child.wait();
        assert!(buttons.as_ref().is_some_and(|found| found.iter().any(|name| name == "Log In")), "{buttons:?}");
    }
}
