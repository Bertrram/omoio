//! Omoio's own update, as far as Omoio can follow it: its steps in the log,
//! and at the next start whether the new version went in. The installer ends
//! Omoio before it does anything, so an Omoio it stopped short of can only
//! say so once it is open again. The interface runs the update itself
//! (src/components/omoioUpdate.ts).

use crate::commands::settings_path;
use crate::core::settings::Settings;
use crate::core::versions::is_newer_release;
use crate::omoio_log::line;
use crate::whats_new::RUNNING;
use tauri::AppHandle;

/// One line of a page's words, and not a long one: an error can bring a whole
/// answer from the internet with it.
fn short(words: &str) -> String {
    words.chars().take(300).map(|c| if c.is_control() { ' ' } else { c }).collect()
}

#[tauri::command]
pub fn note_update(what: String) {
    line(&format!("Omoio's update: {}", short(&what)));
}

/// Remembers the version whose installer is about to start, or forgets it
/// when the installer didn't. Settings that can't be written stop no update.
#[tauri::command]
pub fn update_starts(app: AppHandle, version: Option<String>) {
    let kept = settings_path(&app)
        .and_then(|file| Settings::edit(&file, |settings| settings.updating_to = version.map(|version| short(&version))));
    if let Err(why) = kept {
        line(&format!("Omoio's update: couldn't note its version: {why}"));
    }
}

/// The version an installer was started for that isn't here, told once.
#[tauri::command]
pub fn update_missed(app: AppHandle) -> Result<Option<String>, String> {
    let file = settings_path(&app)?;
    let Some(version) = Settings::load(&file).updating_to else {
        return Ok(None);
    };
    Settings::edit(&file, |settings| settings.updating_to = None)?;
    let missed = missed(&version, RUNNING);
    let came_to = if missed { "didn't go in" } else { "went in" };
    line(&format!("Omoio's update: {version} {came_to}, this is {RUNNING}"));
    Ok(missed.then_some(version))
}

fn missed(version: &str, running: &str) -> bool {
    is_newer_release(version, running)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_was_missed_only_while_an_older_omoio_runs() {
        assert!(missed("0.6.1", "0.6.0"));
        assert!(!missed("0.6.1", "0.6.1"));
        assert!(!missed("0.6.1", "0.7.0"), "a newer one was put in by hand");
        assert!(!missed("", "0.6.0"));
    }

    #[test]
    fn what_a_page_says_is_one_short_line_in_the_log() {
        assert_eq!(short("no\r\n2026 forged"), "no  2026 forged");
        assert_eq!(short(&"é".repeat(1000)).chars().count(), 300);
    }
}
