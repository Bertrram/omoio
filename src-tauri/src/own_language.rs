//! The language Omoio itself is in: the player's pick in Settings, or
//! Windows' own. `core/language.rs` is the one games start in.
//!
//! Rust keeps making its sentences in English and the page translates them as
//! it shows them (src/language.ts), so logs, reports and what Omoio compares
//! stay English. Only what Windows shows without a page goes through `say`.

use crate::core::settings::Settings;
use std::path::Path;
use tauri::AppHandle;

/// English, and each language with a file in src/languages. The same as
/// LANGUAGES in src/language.ts.
const IDS: [&str; 2] = ["en", "de"];

fn file(id: &str) -> Option<&'static str> {
    match id {
        "de" => Some(include_str!("../../src/languages/de.json")),
        _ => None,
    }
}

fn known(id: &str) -> Option<&'static str> {
    IDS.into_iter().find(|known| *known == id)
}

/// The pick, or the first of Windows' languages Omoio has, or English. A pick
/// this version doesn't know counts as none.
fn chosen(pick: Option<&str>, windows: &[String]) -> &'static str {
    pick.and_then(known)
        .or_else(|| windows.iter().find_map(|tag| known(&tag.split('-').next()?.to_lowercase())))
        .unwrap_or("en")
}

/// The languages Windows shows its own menus in, the one wanted most first,
/// such as "da-DK". Not the region, which says only how dates are written.
fn of_windows() -> Vec<String> {
    use windows::core::PWSTR;
    use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut count, mut length) = (0, 0);
    // Asked twice, as Windows has it: first for how long the answer is.
    unsafe {
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut length).is_err() {
            return Vec::new();
        }
        let mut names = vec![0u16; length as usize];
        let into = Some(PWSTR(names.as_mut_ptr()));
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, into, &mut length).is_err() {
            return Vec::new();
        }
        names.split(|unit| *unit == 0).filter(|name| !name.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

/// The language with the settings in `file`. Read past `Settings::load`,
/// which takes a lock: this is asked while Omoio is failing too, and what
/// failed may hold it.
pub fn current(file: &Path) -> &'static str {
    let settings: Option<serde_json::Value> = std::fs::read(file).ok().and_then(|text| serde_json::from_slice(&text).ok());
    chosen(settings.as_ref().and_then(|settings| settings["omoio_language"].as_str()), &of_windows())
}

/// A text for what Windows shows without a page. The text as it is when the
/// language hasn't got it.
pub fn say(language: &str, english: &str) -> String {
    let words: Option<serde_json::Value> = file(language).and_then(|text| serde_json::from_str(text).ok());
    words.and_then(|words| words.get(english)?.as_str().map(str::to_string)).unwrap_or_else(|| english.to_string())
}

/// Every window asks for this before it shows anything.
#[tauri::command]
pub fn language(app: AppHandle) -> &'static str {
    crate::commands::settings_path(&app).map_or("en", |file| current(&file))
}

/// The page loads again after this, and with it would go what it is in the
/// middle of.
#[tauri::command]
pub fn set_language(
    app: AppHandle,
    state: tauri::State<'_, crate::commands::InstallState>,
    session: tauri::State<'_, crate::session::Session>,
    id: Option<String>,
) -> Result<(), String> {
    if id.as_deref().is_some_and(|id| known(id).is_none()) {
        return Err("That isn't a language Omoio knows.".to_string());
    }
    if session.playing().is_some() || state.is_busy() || crate::coop::is_on(&app) {
        return Err("Close the game and let Omoio finish what it is doing, then change the language.".to_string());
    }
    Settings::edit(&crate::commands::settings_path(&app)?, |settings| settings.omoio_language = id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn windows(tags: &[&str]) -> Vec<String> {
        tags.iter().map(|tag| tag.to_string()).collect()
    }

    #[test]
    fn a_pick_wins_over_windows() {
        assert_eq!(chosen(Some("en"), &windows(&["de-DE"])), "en");
        assert_eq!(chosen(Some("de"), &[]), "de");
        assert_eq!(chosen(Some("tlh"), &windows(&["de-AT"])), "de", "a pick from a newer Omoio");
    }

    #[test]
    fn windows_gives_the_first_language_omoio_has() {
        assert_eq!(chosen(None, &windows(&["de"])), "de");
        assert_eq!(chosen(None, &windows(&["ja-JP", "de-CH", "en-US"])), "de");
        assert_eq!(chosen(None, &windows(&["ja-JP"])), "en");
        assert_eq!(chosen(None, &[]), "en");
        assert!(!of_windows().is_empty(), "Windows says which it is in");
    }

    #[test]
    fn a_file_that_cant_be_read_goes_by_windows() {
        let dir = std::env::temp_dir().join(format!("omoio-own-language-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        assert_eq!(current(&file), chosen(None, &of_windows()));
        std::fs::write(&file, r#"{"omoio_language": "de"}"#).unwrap();
        assert_eq!(current(&file), "de");
        std::fs::write(&file, r#"{"omoio_language": "#).unwrap();
        assert_eq!(current(&file), chosen(None, &of_windows()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn every_language_but_english_has_a_file() {
        for id in IDS {
            assert_eq!(file(id).is_some(), id != "en", "{id}");
        }
    }
}
