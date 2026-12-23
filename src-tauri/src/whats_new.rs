//! What a new version brought, told once after an update. The words are in
//! src/whats-new.json, which the interface shows.

use crate::commands::settings_path;
use crate::core::settings::Settings;
use crate::core::versions::is_newer_release;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::AppHandle;

pub const RUNNING: &str = env!("CARGO_PKG_VERSION");

/// Told since Omoio opened, so settings that can't be written never bring it
/// up twice.
static TOLD: AtomicBool = AtomicBool::new(false);

/// A first install has nothing to compare with: its setup notes the version
/// (`finish_setup`), so a player who is set up and has none came from a
/// version before this was kept. After going back to an older Omoio there is
/// no news, and none again on the way forward to the one already read about.
fn due(settings: &Settings, running: &str) -> bool {
    settings.set_up
        && !settings.unopened
        && settings.seen_version.as_deref().is_none_or(|seen| is_newer_release(running, seen))
}

#[tauri::command]
pub fn whats_new_due(app: AppHandle) -> Result<bool, String> {
    Ok(!TOLD.load(Ordering::Relaxed) && due(&Settings::load(&settings_path(&app)?), RUNNING))
}

#[tauri::command]
pub fn whats_new_seen(app: AppHandle) -> Result<(), String> {
    TOLD.store(true, Ordering::Relaxed);
    let file = settings_path(&app)?;
    // Read about again from Settings, after going back to an older version.
    if !due(&Settings::load(&file), RUNNING) {
        return Ok(());
    }
    Settings::edit(&file, |settings| settings.seen_version = Some(RUNNING.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_that_names_a_version_names_this_one() {
        let read = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap();
        let version = |text: &str| read(text)["version"].clone();
        assert_eq!(version(include_str!("../../src/whats-new.json")), RUNNING, "write what is new in this version");
        assert_eq!(version(include_str!("../tauri.conf.json")), RUNNING);
        assert_eq!(version(include_str!("../../package.json")), RUNNING);
        // npm writes it twice, at the top and for the project itself.
        let lock = include_str!("../../package-lock.json");
        assert_eq!(version(lock), RUNNING);
        assert_eq!(read(lock)["packages"][""]["version"], RUNNING);
    }

    #[test]
    fn news_come_once_after_an_update_and_never_to_someone_new() {
        let at = |set_up, seen: Option<&str>| Settings {
            set_up,
            seen_version: seen.map(str::to_string),
            ..Settings::default()
        };
        assert!(due(&at(true, None), "0.5.0"), "from a version that kept nothing");
        assert!(due(&at(true, Some("0.4.0")), "0.5.0"));
        assert!(!due(&at(true, Some("0.5.0")), "0.5.0"));
        assert!(!due(&at(true, Some("0.5.1")), "0.5.0"), "an older one put back");
        assert!(!due(&at(false, None), "0.5.0"), "not set up yet");
        assert!(!due(&Settings { unopened: true, ..at(true, None) }, "0.5.0"));
    }
}
