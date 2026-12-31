//! What the player sets for one game: its picture, frame rate and textures.

use crate::hardware;
use crate::backends::rpcs3;
use super::{game_and_emulator, is_playing_on, off_the_window};
use super::saves::STARTING_OR_MOVING_SAVES;
use tauri::AppHandle;

/// The settings Omoio offers per game, what this game is currently set to, and
/// the reason for any Omoio sets itself.
#[tauri::command]
pub async fn game_settings(app: AppHandle, title_id: String) -> Result<crate::core::game_settings::GameSettings, String> {
    off_the_window(move || {
        let (backend, game) = game_and_emulator(&app, &title_id)?;
        let mut settings = backend.game_settings(&app, &game)?;
        let picture = hardware::screen(&app).and_then(|screen| backend.picture(&app, &game, &screen));
        settings.picture = picture.filter(|picture| picture.choices.len() > 1);
        if let Some(smooth) = &mut settings.smooth {
            smooth.screen = hardware::refresh_rate(&app);
        }
        crate::own_portal::add(&app, backend.features(), &game, &mut settings);
        Ok(settings)
    })
    .await?
}

/// Saves only what was chosen. Clearing everything puts the game back on its
/// emulator's own settings.
#[tauri::command(async)]
pub fn set_game_settings(
    app: AppHandle,
    title_id: String,
    mut chosen: crate::core::game_settings::Chosen,
) -> Result<(), String> {
    let (backend, game) = game_and_emulator(&app, &title_id)?;
    let portal = crate::own_portal::take(&mut chosen);
    backend.set_game_settings(&app, &game, &chosen)?;
    crate::slow::changed_elsewhere(&app, backend, &game);
    crate::own_portal::keep(&app, &title_id, portal)
}

/// Draws a game at one of the sizes offered, where that isn't one of its
/// settings.
#[tauri::command(async)]
pub fn set_picture(app: AppHandle, title_id: String, value: String) -> Result<(), String> {
    let (backend, game) = game_and_emulator(&app, &title_id)?;
    backend.set_picture(&app, &game, &value)?;
    crate::slow::changed_elsewhere(&app, backend, &game);
    Ok(())
}

/// Runs a game at one of the rates offered, or at its own.
#[tauri::command(async)]
pub fn set_smooth(app: AppHandle, title_id: String, rate: Option<u32>) -> Result<(), String> {
    let (backend, game) = game_and_emulator(&app, &title_id)?;
    backend.set_smooth(&app, &game, rate)?;
    crate::slow::changed_elsewhere(&app, backend, &game);
    Ok(())
}

/// How many texture files of the player's own a game has.
#[tauri::command]
pub async fn own_textures(app: AppHandle, title_id: String) -> Result<usize, String> {
    off_the_window(move || {
        let (backend, game) = game_and_emulator(&app, &title_id)?;
        Ok(backend.own_textures(&app, &game).map_or(0, |(_, count)| count))
    })
    .await?
}

/// Opens the folder they go in, made first if it isn't there yet.
#[tauri::command]
pub async fn open_own_textures(app: AppHandle, title_id: String) -> Result<(), String> {
    off_the_window(move || {
        let (backend, game) = game_and_emulator(&app, &title_id)?;
        let (folder, _) = backend.own_textures(&app, &game).ok_or("This game takes no textures of your own.")?;
        std::fs::create_dir_all(&folder).map_err(|_| "Couldn't make the folder for your textures.")?;
        rpcs3::open_in_explorer(&folder)
    })
    .await?
}

/// How much of the graphics a game's emulator prepared for it can be
/// cleared, 0 for none.
#[tauri::command(async)]
pub fn prepared_graphics(app: AppHandle, title_id: String) -> u64 {
    game_and_emulator(&app, &title_id).map(|(backend, game)| backend.prepared_graphics(&app, &game).size()).unwrap_or(0)
}

/// Clears them, and says how much that was. No game starts meanwhile.
#[tauri::command(async)]
pub fn clear_prepared_graphics(app: AppHandle, title_id: String) -> Result<u64, String> {
    let _turn = STARTING_OR_MOVING_SAVES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (backend, game) = game_and_emulator(&app, &title_id)?;
    let name = backend.name();
    if is_playing_on(&app, backend) || backend.is_running(&app) {
        return Err(format!("Close {name} first. It is using these files."));
    }
    backend.prepared_graphics(&app, &game).clear().map_err(|in_use| match in_use {
        true => format!("Some files are in use. Close {name} and try again."),
        false => "Couldn't clear all of them. Restart the PC, then try again.".to_string(),
    })
}

/// Puts a Wii U game on OpenGL, offered after Vulkan failed for it.
#[tauri::command]
pub fn use_opengl(app: AppHandle, title_id: String) -> Result<(), String> {
    crate::backends::cemu::use_opengl(&app, &title_id)
}
