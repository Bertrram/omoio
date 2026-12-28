//! The language Omoio itself is in. `core/language.rs` is the one games
//! start in.
//!
//! The rule is `chosen`: a new install follows Windows, and set-up keeps it
//! that way (`first_set_up`). Somebody who used Omoio before it had languages
//! keeps English and is asked once about their own (`language_offer`). A pick
//! in Settings goes before both.
//!
//! Rust keeps making its sentences in English and the page translates them as
//! it shows them (src/language.ts), so logs, reports and what Omoio compares
//! stay English. Only what Windows shows without a page goes through `say`.

use crate::core::settings::Settings;
use std::path::Path;
use tauri::AppHandle;

/// English, and each language with a file in src/languages. The same as
/// LANGUAGES in src/language.ts.
const IDS: [&str; 6] = ["en", "de", "es", "fr", "it", "da"];

/// What the settings hold for "Same as Windows".
const WINDOWS: &str = "windows";

const OFFER: &str = "Omoio can be in your language now.";

fn file(id: &str) -> Option<&'static str> {
    match id {
        "de" => Some(include_str!("../../src/languages/de.json")),
        "es" => Some(include_str!("../../src/languages/es.json")),
        "fr" => Some(include_str!("../../src/languages/fr.json")),
        "it" => Some(include_str!("../../src/languages/it.json")),
        "da" => Some(include_str!("../../src/languages/da.json")),
        _ => None,
    }
}

fn known(id: &str) -> Option<&'static str> {
    IDS.into_iter().find(|known| *known == id)
}

/// The first of Windows' languages Omoio has, or English.
fn as_windows(windows: &[String]) -> &'static str {
    windows.iter().find_map(|tag| known(&tag.split('-').next()?.to_lowercase())).unwrap_or("en")
}

/// `in_use` is whether Omoio has been set up. A pick only a newer Omoio knows
/// goes by Windows.
fn chosen(pick: Option<&str>, in_use: bool, windows: &[String]) -> &'static str {
    match pick {
        Some(id) => known(id).unwrap_or_else(|| as_windows(windows)),
        None if in_use => "en",
        None => as_windows(windows),
    }
}

/// Windows' language, for somebody who has English only because Omoio had
/// nothing else when they set it up.
fn offered(pick: Option<&str>, in_use: bool, windows: &[String]) -> Option<&'static str> {
    (pick.is_none() && in_use).then(|| as_windows(windows)).filter(|id| *id != "en")
}

/// A new install goes on following Windows once it is set up.
pub fn first_set_up(settings: &mut Settings) {
    if !settings.set_up {
        settings.omoio_language.get_or_insert_with(|| WINDOWS.to_string());
    }
}

/// The languages of this desktop's messages, the one wanted most first, such
/// as "da-DK", as gettext reads the environment: LANGUAGE's list, then the
/// first of LC_ALL, LC_MESSAGES and LANG that says anything.
#[cfg(target_os = "linux")]
fn of_windows() -> Vec<String> {
    from_locale(&|name| std::env::var(name).ok())
}

#[cfg(target_os = "linux")]
fn from_locale(var: &dyn Fn(&str) -> Option<String>) -> Vec<String> {
    let said = |name: &str| var(name).filter(|value| !value.is_empty());
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(said).unwrap_or_default();
    // gettext leaves LANGUAGE unread in the C locale.
    let listed = said("LANGUAGE").filter(|_| !matches!(locale.split('.').next(), Some("C" | "POSIX" | "")));
    let tag = |one: &str| one.split(['.', '@']).next().unwrap_or_default().replace('_', "-");
    let mut found: Vec<String> = listed.iter().flat_map(|list| list.split(':')).map(tag).collect();
    found.push(tag(&locale));
    found.retain(|tag| !tag.is_empty() && tag != "C" && tag != "POSIX");
    found
}

/// The languages Windows shows its own menus in, the one wanted most first,
/// such as "da-DK". Not the region, which says only how dates are written.
#[cfg(windows)]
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
/// failed may hold it. A file that is there but can't be read isn't a new
/// install's.
pub fn current(file: &Path) -> &'static str {
    let settings: Option<serde_json::Value> = std::fs::read(file).ok().and_then(|text| serde_json::from_slice(&text).ok());
    let in_use = settings.as_ref().map_or_else(|| file.exists(), |settings| settings["set_up"] == true);
    chosen(settings.as_ref().and_then(|settings| settings["omoio_language"].as_str()), in_use, &of_windows())
}

/// A text for what Windows shows without a page, with its slots filled. In
/// English when the language hasn't got it.
pub fn say(language: &str, english: &str, slots: &[(&str, &str)]) -> String {
    let words: Option<serde_json::Value> = file(language).and_then(|text| serde_json::from_str(text).ok());
    fill(words.as_ref().and_then(|words| words.get(english)?.as_str()).unwrap_or(english), slots)
}

/// In one go, so a game called "{title}" stays that.
fn fill(text: &str, slots: &[(&str, &str)]) -> String {
    let (mut filled, mut rest) = (String::new(), text);
    while let Some((before, after)) = rest.split_once('{') {
        filled.push_str(before);
        let slot = after.split_once('}').and_then(|(name, left)| Some((slots.iter().find(|slot| slot.0 == name)?.1, left)));
        rest = match slot {
            Some((value, left)) => {
                filled.push_str(value);
                left
            }
            None => {
                filled.push('{');
                after
            }
        };
    }
    filled + rest
}

/// Every window asks for this before it shows anything. Off the main thread,
/// which may be busy as Omoio starts: the page doesn't wait long for it.
#[tauri::command(async)]
pub fn language(app: AppHandle) -> &'static str {
    crate::commands::settings_path(&app).map_or("en", |file| current(&file))
}

/// The offer in the language it is about.
#[derive(serde::Serialize)]
pub struct Offer {
    id: &'static str,
    words: String,
}

/// Whether to offer Windows' language. Handing the offer out settles on
/// English, so it is made once, answered or not.
#[tauri::command]
pub fn language_offer(app: AppHandle) -> Result<Option<Offer>, String> {
    let file = crate::commands::settings_path(&app)?;
    let settings = Settings::load(&file);
    let Some(id) = offered(settings.omoio_language.as_deref(), settings.set_up, &of_windows()) else {
        return Ok(None);
    };
    Settings::edit(&file, |settings| settings.omoio_language = Some("en".to_string()))?;
    Ok(Some(Offer { id, words: say(id, OFFER, &[]) }))
}

/// The page loads again after this, and with it would go what it is in the
/// middle of.
#[tauri::command]
pub fn set_language(
    app: AppHandle,
    state: tauri::State<'_, crate::commands::InstallState>,
    session: tauri::State<'_, crate::session::Session>,
    id: String,
) -> Result<(), String> {
    if id != WINDOWS && known(&id).is_none() {
        return Err("That isn't a language Omoio knows.".to_string());
    }
    if session.playing().is_some() || state.is_busy() || crate::coop::is_on(&app) {
        return Err("Close the game and let Omoio finish what it is doing, then change the language.".to_string());
    }
    Settings::edit(&crate::commands::settings_path(&app)?, |settings| settings.omoio_language = Some(id))
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    #[test]
    fn a_linux_desktops_language_is_read_as_gettext_reads_it() {
        let read = |held: &[(&str, &str)]| {
            super::from_locale(&|name| held.iter().find(|(key, _)| *key == name).map(|(_, value)| value.to_string()))
        };
        assert_eq!(read(&[("LANG", "de_DE.UTF-8")]), ["de-DE"]);
        assert_eq!(read(&[("LANG", "en_US.UTF-8"), ("LANGUAGE", "da:en")]), ["da", "en", "en-US"]);
        assert_eq!(read(&[("LANG", "en_US.UTF-8"), ("LC_MESSAGES", "fr_FR@euro")]), ["fr-FR"]);
        assert_eq!(read(&[("LANG", "C.UTF-8"), ("LANGUAGE", "de")]), Vec::<String>::new());
    }

    use super::*;

    fn windows(tags: &[&str]) -> Vec<String> {
        tags.iter().map(|tag| tag.to_string()).collect()
    }

    #[test]
    fn a_pick_wins_over_windows() {
        for in_use in [false, true] {
            assert_eq!(chosen(Some("en"), in_use, &windows(&["de-DE"])), "en");
            assert_eq!(chosen(Some("de"), in_use, &[]), "de");
            assert_eq!(chosen(Some(WINDOWS), in_use, &windows(&["de-DE"])), "de");
            assert_eq!(chosen(Some("tlh"), in_use, &windows(&["de-AT"])), "de", "a pick from a newer Omoio");
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_gives_the_first_language_omoio_has() {
        assert_eq!(as_windows(&windows(&["de"])), "de");
        assert_eq!(as_windows(&windows(&["ja-JP", "de-CH", "en-US"])), "de");
        assert_eq!(as_windows(&windows(&["ja-JP"])), "en");
        for (tag, id) in [("es-MX", "es"), ("fr-CA", "fr"), ("it-IT", "it"), ("da-DK", "da")] {
            assert_eq!(as_windows(&windows(&[tag])), id);
        }
        assert_eq!(as_windows(&[]), "en");
        assert!(!of_windows().is_empty(), "Windows says which it is in");
    }

    #[test]
    fn only_a_new_install_follows_windows_unasked() {
        let german = windows(&["de-DE"]);
        let mut new = Settings::default();
        assert_eq!(chosen(None, false, &german), "de");
        assert_eq!(offered(None, false, &german), None);
        first_set_up(&mut new);
        assert_eq!(chosen(new.omoio_language.as_deref(), true, &german), "de", "and goes on after set-up");
        assert_eq!(offered(new.omoio_language.as_deref(), true, &german), None);

        assert_eq!(chosen(None, true, &german), "en", "Omoio was there before its languages");
        assert_eq!(offered(None, true, &german), Some("de"));
        assert_eq!(offered(Some("en"), true, &german), None, "asked before");
        assert_eq!(offered(None, true, &windows(&["en-GB", "de-DE"])), None);
        assert_eq!(offered(None, true, &windows(&["ja-JP"])), None, "until Omoio has it");
        let mut old = Settings { set_up: true, ..Settings::default() };
        first_set_up(&mut old);
        assert_eq!(old.omoio_language, None, "set-up done again changes nothing");
    }

    #[test]
    fn a_slot_is_filled_once_and_an_unknown_one_stays() {
        assert_eq!(say("en", "Play {title}", &[("title", "{title} {")]), "Play {title} {");
        assert_eq!(say("de", "Play {title}", &[("title", "Spyro")]), "Spyro spielen");
        assert_eq!(say("en", "{a} and {b", &[("b", "x")]), "{a} and {b");
    }

    #[test]
    fn the_file_says_whether_omoio_is_new() {
        let dir = std::env::temp_dir().join(format!("omoio-own-language-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        assert_eq!(current(&file), as_windows(&of_windows()));
        for (text, language) in [
            (r#"{"set_up": false}"#, as_windows(&of_windows())),
            (r#"{"set_up": true}"#, "en"),
            (r#"{"set_up": true, "omoio_language": "de"}"#, "de"),
            (r#"{"omoio_language": "#, "en"),
        ] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(current(&file), language, "{text}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn every_language_but_english_has_a_file() {
        for id in IDS {
            assert_eq!(file(id).is_some(), id != "en", "{id}");
        }
    }
}
