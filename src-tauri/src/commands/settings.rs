//! Omoio's own settings, the folders it keeps things in, and the first start.

use crate::backends::rpcs3;
use crate::core::library::Library;
use crate::core::settings::Settings;
use std::path::{Path, PathBuf};
use super::{library_path, off_the_window, omoio_data_dir, settings_path};
use super::sessions::list_sessions;
use tauri::{AppHandle, Manager};

#[tauri::command]
pub fn get_games_folder(app: AppHandle) -> Result<Option<String>, String> {
    Ok(Settings::load(&settings_path(&app)?)
        .games_folder
        .map(|p| p.to_string_lossy().into_owned()))
}

/// Not a folder inside Omoio's own, which go with it when it is uninstalled.
#[tauri::command]
pub fn set_games_folder(app: AppHandle, path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    let local = app.path().local_data_dir().map_err(|e| e.to_string())?;
    if is_inside(&path, &local.join("Omoio")) || is_inside(&path, &omoio_data_dir(&app)?) {
        return Err("That's one of Omoio's own folders, which go when it's uninstalled. Choose another one.".to_string());
    }
    Settings::edit(&settings_path(&app)?, |settings| settings.games_folder = Some(path))
}

pub(crate) fn is_inside(folder: &Path, own: &Path) -> bool {
    // As Windows has them: capitals don't matter, and a folder may be a link
    // to another.
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let lower = |path: PathBuf| PathBuf::from(path.to_string_lossy().to_lowercase());
    // One that isn't there can't be followed, so its path is compared too.
    lower(real(folder)).starts_with(lower(real(own))) || lower(folder.into()).starts_with(lower(own.into()))
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> Result<Settings, String> {
    Ok(Settings::load(&settings_path(&app)?))
}

#[tauri::command]
pub fn set_start_fullscreen(app: AppHandle, on: bool) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.start_fullscreen = on)
}

/// Whether Omoio copies a game's saves each time it was played.
#[tauri::command]
pub fn set_copy_saves_after_play(app: AppHandle, on: bool) -> Result<(), String> {
    Settings::edit(&settings_path(&app)?, |settings| settings.copy_saves_after_play = on)
}

/// Whether games show their frames a second, from their next start.
#[tauri::command]
pub fn set_show_fps(app: AppHandle, on: bool) -> Result<(), String> {
    Settings::edit(&settings_path(&app)?, |settings| settings.show_fps = on)
}

#[tauri::command]
pub fn set_big_picture_text(app: AppHandle, size: String) -> Result<(), String> {
    Settings::edit(&settings_path(&app)?, |settings| settings.big_picture_text = size)
}

#[tauri::command]
pub fn set_start_in_big_picture(app: AppHandle, on: bool) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.start_in_big_picture = on)
}

#[tauri::command]
pub fn set_auto_update(app: AppHandle, on: bool) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.auto_update = on)
}

#[tauri::command]
pub fn set_auto_update_emulators(app: AppHandle, on: bool) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.auto_update_emulators = on)
}

/// Which kind of pad every pad's buttons are named as. Empty goes by the pad.
#[tauri::command]
pub fn set_buttons_shown_as(app: AppHandle, kind: String) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.buttons_shown_as = Some(kind).filter(|kind| !kind.is_empty()))
}

#[tauri::command]
pub fn set_hide_menu_from_capture(app: AppHandle, on: bool) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.hide_menu_from_capture = on)
}

#[tauri::command]
pub fn set_own_figures_only(app: AppHandle, on: bool) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.own_figures_only = on)?;
    crate::portal_menu::note_own_figures(&app, on);
    Ok(())
}

#[tauri::command]
pub fn set_hide_special_editions(app: AppHandle, on: bool) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.hide_special_editions = on)?;
    crate::portal_menu::note_special_editions(&app, on);
    Ok(())
}

/// How long somebody has played in Omoio before they are asked to support it.
const PLAYED_BEFORE_ASKING: u64 = 5 * 60 * 60;

/// Whether to ask the player to support Omoio now. True once, so it is asked
/// for when there is room to show it.
#[tauri::command]
pub fn support_offer(app: AppHandle) -> Result<bool, String> {
    let file = settings_path(&app)?;
    if Settings::load(&file).support_asked {
        return Ok(false);
    }
    let totals = crate::core::playtime::read(&omoio_data_dir(&app)?)?;
    if crate::core::playtime::in_omoio(&totals) < PLAYED_BEFORE_ASKING {
        return Ok(false);
    }
    Settings::edit(&file, |settings| settings.support_asked = true)?;
    Ok(true)
}

/// Keeps that `toy`'s first-time guide has been shown.
#[tauri::command]
pub fn set_toy_guide_seen(app: AppHandle, toy: String) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| {
        if !settings.toy_guides_seen.contains(&toy) {
            settings.toy_guides_seen.push(toy);
        }
    })
}

#[tauri::command]
pub fn set_show_skylanders(app: AppHandle, on: bool) -> Result<(), String> {
    Settings::edit(&settings_path(&app)?, |settings| settings.show_skylanders = on)
}

/// Whether Skylanders is among the places at the top and in Big Picture.
#[tauri::command]
pub fn shows_skylanders(app: AppHandle) -> Result<bool, String> {
    let library = Library::load(&library_path(&app)?);
    let games: Vec<(&str, &str)> =
        library.games().iter().map(|game| (game.title_id.as_str(), game.title.as_str())).collect();
    Ok(crate::core::toys::shows_skylanders(
        Settings::load(&settings_path(&app)?).show_skylanders,
        &games,
        &crate::core::playtime::read(&omoio_data_dir(&app)?)?,
        &list_sessions(app, None)?,
    ))
}

#[tauri::command]
pub fn set_keep_sessions(app: AppHandle, keep: usize) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.keep_sessions = keep.clamp(1, 200))
}

/// Where Omoio keeps things, so the Settings screen can point at them and open
/// them. Every one of these is somewhere a person might need to go digging
/// when something has gone wrong.
#[derive(serde::Serialize)]
pub struct Places {
    data: String,
    library: String,
    settings: String,
    logs: String,
    covers: String,
    figures: String,
    rpcs3: String,
    games_folder: Option<String>,
}

#[tauri::command]
pub fn get_places(app: AppHandle) -> Result<Places, String> {
    let data = omoio_data_dir(&app)?;
    let text = |p: PathBuf| p.to_string_lossy().into_owned();
    Ok(Places {
        library: text(data.join("library.json")),
        settings: text(data.join("settings.json")),
        logs: text(data.join("logs")),
        covers: text(data.join("covers")),
        figures: text(crate::portal_menu::folder(&app)?),
        rpcs3: text(rpcs3::install_dir(&app)?),
        games_folder: Settings::load(&settings_path(&app)?)
            .games_folder
            .map(|p| p.to_string_lossy().into_owned()),
        data: text(data),
    })
}

/// Opens a folder in Explorer. Creates it first if it isn't there yet, so the
/// button never just does nothing.
#[tauri::command]
pub async fn reveal_folder(path: String) -> Result<(), String> {
    off_the_window(move || {
        let path = PathBuf::from(path);
        let folder = if path.is_dir() {
            path
        } else {
            path.parent().map(Path::to_path_buf).ok_or("No such folder.")?
        };
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        rpcs3::open_in_explorer(&folder)
    })
    .await?
}

#[tauri::command]
pub fn get_account(app: AppHandle) -> rpcs3::account::Account {
    rpcs3::account::read(&app)
}

#[tauri::command]
pub fn list_regions() -> Vec<rpcs3::account::RegionChoice> {
    rpcs3::account::regions()
}

#[tauri::command]
pub fn set_username(app: AppHandle, name: String) -> Result<String, String> {
    rpcs3::account::set_username(&app, &name)
}

/// Remembered as well as written to RPCS3, since a game language changes
/// RPCS3's Language at every start and the pair no longer names the region
/// (account.rs, `read`). Only once RPCS3 took it, so a region it refused is
/// never shown as picked.
#[tauri::command]
pub fn set_region(app: AppHandle, id: String) -> Result<(), String> {
    rpcs3::account::set_region(&app, &id)?;
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| {
        if let Some(spoken) = rpcs3::account::language_of_region(&id) {
            crate::core::language::follow_region(settings, spoken);
        }
        settings.region = Some(id);
    })
}

#[tauri::command]
pub fn list_languages() -> Vec<crate::core::language::Choice> {
    crate::core::language::choices()
}

/// The language games start in, or `None` for each emulator's own. Each
/// backend reads it as a game starts, so it applies from the next game.
#[tauri::command]
pub fn set_game_language(app: AppHandle, id: Option<String>) -> Result<(), String> {
    if id.as_deref().is_some_and(|id| crate::core::language::find(id).is_none()) {
        return Err("That isn't a language Omoio knows.".to_string());
    }
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.game_language = id)
}

/// Whether the first-run questions still need asking.
#[tauri::command]
pub fn needs_setup(app: AppHandle) -> Result<bool, String> {
    let settings = Settings::load(&settings_path(&app)?);
    Ok(!settings.set_up && !settings.unopened)
}

#[tauri::command]
pub fn finish_setup(app: AppHandle) -> Result<(), String> {
    let file = settings_path(&app)?;
    // What is new in the version someone starts with is all of it.
    Settings::edit(&file, |settings| {
        crate::own_language::first_set_up(settings);
        settings.set_up = true;
        settings.seen_version = Some(crate::whats_new::RUNNING.to_string());
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_games_folder_is_never_one_that_goes_with_omoio() {
        let dir = std::env::temp_dir().join(format!("omoio-own-folder-{}", std::process::id()));
        let own = dir.join("Omoio");
        std::fs::create_dir_all(own.join("Games")).unwrap();
        std::fs::create_dir_all(dir.join("Omoio games")).unwrap();
        assert!(is_inside(&own, &own));
        assert!(is_inside(&own.join("Games"), &own));
        assert!(is_inside(&dir.join("OMOIO").join("games"), &own));
        assert!(!is_inside(&dir.join("Omoio games"), &own));
        assert!(!is_inside(&dir, &own));
        assert!(is_inside(&own.join("cemu").join("Not made yet"), &own));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
