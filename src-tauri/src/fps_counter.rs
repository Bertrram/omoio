//! The frames a second in the corner of a game, drawn by the emulator that
//! runs it. One switch for every emulator that has a counter, written into
//! its own settings as a game starts, which is when it reads them.
//!
//! What the emulator had before is kept in a file of its own, and put back
//! once the switch is off again. Omoio's settings aren't the place for it: an
//! earlier Omoio drops what it doesn't know from them, and then nothing
//! would turn the counter off. A counter the player had already turned on
//! in the emulator is theirs: it is neither changed nor switched off.

use crate::core::files::{change_list, read_list};
use crate::core::settings::Settings;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tauri::AppHandle;

/// An emulator's counter, in the text of its settings file.
pub struct Counter {
    /// The emulator, as `kept_file` knows it.
    pub name: &'static str,
    pub is_on: fn(&str) -> bool,
    /// What turning it on replaces, in words `put_back` understands.
    pub had: fn(&str) -> String,
    /// The text with it on, or unchanged where the file has no place for it
    /// or already has it just so.
    pub turn_on: fn(&str) -> String,
    pub put_back: fn(&str, &str) -> String,
}

/// What is to be done to an emulator's file, and to what is kept of it.
#[derive(Debug, PartialEq)]
enum Change {
    Nothing,
    /// The new text, and what it replaced, unless that is kept already.
    TurnOn(String, String),
    /// The new text, or `None` where what is there is the player's now.
    /// What was kept is forgotten.
    PutBack(Option<String>),
}

fn change(counter: &Counter, text: &str, wanted: bool, kept: Option<&str>) -> Change {
    if wanted {
        if (counter.is_on)(text) {
            return Change::Nothing;
        }
        let on = (counter.turn_on)(text);
        return if on == text { Change::Nothing } else { Change::TurnOn(on, (counter.had)(text)) };
    }
    let Some(kept) = kept else {
        return Change::Nothing;
    };
    // As Omoio left it, or changed in the emulator since.
    let is_omoios = (counter.is_on)(text) && (counter.turn_on)(text) == text;
    Change::PutBack(is_omoios.then(|| (counter.put_back)(text, kept)))
}

/// Has the counter in the emulator's settings file as the player wants it.
/// Nothing here stops a game from starting: a file that isn't there yet or
/// can't be written is tried again at the next start.
pub fn prepare(app: &AppHandle, file: &Path, counter: &Counter) {
    let Ok(omoio) = crate::commands::settings_path(app) else {
        return;
    };
    if let Err(why) = prepare_in(&omoio, file, counter) {
        crate::omoio_log::line(&format!("couldn't set the frame counter of {}: {why}", counter.name));
    }
}

/// What each emulator's counter was set to before Omoio turned it on, by
/// emulator, beside Omoio's settings.
fn kept_file(omoio: &Path) -> PathBuf {
    omoio.with_file_name("fps-kept.json")
}

type Kept = BTreeMap<String, String>;

fn prepare_in(omoio: &Path, file: &Path, counter: &Counter) -> Result<(), String> {
    let settings = Settings::load(omoio);
    if settings.unopened {
        return Ok(());
    }
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.to_string()),
    };
    let kept_file = kept_file(omoio);
    let all: Kept = read_list(&kept_file).map_err(|error| error.to_string())?;
    let write = |text: String| crate::core::files::replace(file, text).map_err(|error| error.to_string());
    let name = counter.name.to_string();
    let kept = all.get(counter.name).map(String::as_str);
    // Kept before it is replaced and forgotten after it is put back, so
    // stopping in between never loses what the emulator had.
    match change(counter, &text, settings.show_fps, kept) {
        Change::Nothing => Ok(()),
        Change::TurnOn(on, had) => {
            change_list(&kept_file, |kept: &mut Kept| {
                kept.entry(name).or_insert(had);
                true
            })
            .map_err(|error| error.to_string())?;
            write(on)
        }
        Change::PutBack(back) => {
            if let Some(back) = back {
                write(back)?;
            }
            change_list(&kept_file, |kept: &mut Kept| kept.remove(&name).is_some()).map_err(|error| error.to_string())
        }
    }
}

/// What every emulator's counter must do, for its own tests: `off` is its
/// file as it ships, and `own` one where the player turned a counter on.
#[cfg(test)]
pub fn check(counter: &Counter, off: &str, own: &str) {
    let dir = std::env::temp_dir().join(format!("omoio-fps-{}-{}", std::process::id(), counter.name));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (omoio, file) = (dir.join("settings.json"), dir.join("emulator"));
    let set = |on: bool| Settings::edit(&omoio, |settings| settings.show_fps = on).unwrap();
    let start = || {
        prepare_in(&omoio, &file, counter).unwrap();
        std::fs::read_to_string(&file).unwrap()
    };
    let kept = || read_list::<Kept>(&kept_file(&omoio)).unwrap().get(counter.name).cloned();

    // No file yet: left for the next start.
    set(true);
    prepare_in(&omoio, &file, counter).unwrap();
    assert!(!file.exists() && kept().is_none());

    // On, twice, and off again: the same bytes.
    std::fs::write(&file, off).unwrap();
    let on = start();
    assert!((counter.is_on)(&on), "{on}");
    assert_ne!(on, off);
    let had = kept();
    assert!(had.is_some());
    assert_eq!(start(), on, "a second start changes nothing");
    assert_eq!(kept(), had, "Omoio's own value is never what was before");
    set(false);
    assert_eq!(start(), off);
    assert_eq!(kept(), None);
    assert_eq!(start(), off, "and stays off");

    // An earlier Omoio saved the settings, without the switch it doesn't know.
    set(true);
    start();
    std::fs::write(&omoio, "{}").unwrap();
    assert_eq!(start(), off);
    assert_eq!(kept(), None);

    // The player's own.
    assert!((counter.is_on)(own));
    std::fs::write(&file, own).unwrap();
    set(true);
    assert_eq!(start(), own);
    assert_eq!(kept(), None);
    set(false);
    assert_eq!(start(), own);

    // Changed in the emulator while Omoio had it on. The player's own is told
    // apart only where it isn't what Omoio writes.
    std::fs::write(&file, off).unwrap();
    set(true);
    let on = start();
    std::fs::write(&file, own).unwrap();
    set(false);
    let after = start();
    assert_eq!(after == own, on != own, "{after}");
    assert_eq!(kept(), None);
    let _ = std::fs::remove_dir_all(&dir);
}
