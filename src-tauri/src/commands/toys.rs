//! The Infinity Base and the Toy Pad: their menus and figures.

use std::path::{Path, PathBuf};
use super::portal::{FIGURE_NOT_SAVED, SWAP_NOT_SAVED, came_off};
use tauri::AppHandle;

/// The running game's toy, and for Disney Infinity which game it is, so the
/// toy's menu lays itself out for it. `None` while nothing runs and for a
/// game played without a toy.
#[tauri::command]
pub fn toy_game(app: AppHandle) -> Option<crate::toy_menu::ToyGame> {
    crate::toy_menu::game(&app)
}

/// What each place of the running game's toy holds, by place, empty where
/// nothing is. Like the portal's errands, each of these takes a moment, as
/// the emulator's own window may do the work, so they run off the interface
/// thread, and the menu takes the front back after.
#[tauri::command]
pub async fn toy_places(app: AppHandle) -> Result<Vec<String>, String> {
    let crate::toy_menu::Running { backend, pid, game } = crate::toy_menu::running(&app)?;
    let toy = game.toy;
    let places = tauri::async_runtime::spawn_blocking(move || backend.toy_places(pid, toy)).await;
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    let places = places.map_err(|e| e.to_string())??;
    crate::toy_menu::after_read(&app, &game, pid, &places);
    Ok(places)
}

/// Puts one of the player's figures in `place`, counted from 0. A copy of
/// it is kept first, before the emulator opens it. A figure that went on is
/// remembered as used, so the menu lists it first next time.
#[tauri::command]
pub async fn toy_load(app: AppHandle, place: usize, path: String) -> Result<crate::toy_menu::ToyMade, String> {
    let running = crate::toy_menu::running(&app)?;
    let (backend, pid, game) = (running.backend, running.pid, running.game.clone());
    crate::toy_menu::before_load(&app, &game, place, Path::new(&path))?;
    let (toy, file, handle) = (game.toy, PathBuf::from(&path), app.clone());
    let loaded = tauri::async_runtime::spawn_blocking(move || {
        crate::backends::portal_ipc::noting_saved(|| {
            crate::toy_menu::put_on(&handle, &running, place, || backend.toy_load(pid, toy, place, &file))
        })
    })
    .await;
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    let (places, saved) = loaded.map_err(|e| e.to_string())?;
    let places = put_over(places, saved)?;
    crate::toy_menu::after_load(&app, &game, pid, Path::new(&path), place, &places);
    Ok(crate::toy_menu::ToyMade { path, places, saved })
}

/// What went wrong as a figure was put on its toy, which is more than its
/// own trouble when the figure it was put over came off unsaved.
fn put_over(places: Result<Vec<String>, String>, saved: bool) -> Result<Vec<String>, String> {
    places.map_err(|why| if saved { why } else { SWAP_NOT_SAVED.to_string() })
}

/// Takes the figure in `place` off the running game's toy.
#[tauri::command]
pub async fn toy_remove(app: AppHandle, place: usize) -> Result<Vec<String>, String> {
    let crate::toy_menu::Running { backend, pid, game } = crate::toy_menu::running(&app)?;
    let toy = game.toy;
    let removed = tauri::async_runtime::spawn_blocking(move || {
        let removed = crate::backends::portal_ipc::noting_saved(|| backend.toy_remove(pid, toy, place));
        came_off();
        removed
    })
    .await;
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    let (places, saved) = removed.map_err(|e| e.to_string())?;
    if let Ok(places) = &places {
        crate::toy_menu::after_remove(&app, &game, pid, place, places);
    }
    if !saved {
        // The figure is off all the same, and the menu reads the places
        // again after this.
        return Err(FIGURE_NOT_SAVED.to_string());
    }
    places
}

/// Every figure the running game's emulator can make that the game takes,
/// each with the places it may go in.
#[tauri::command]
pub async fn toy_offers(app: AppHandle) -> Result<Vec<crate::toy_menu::ToyOffer>, String> {
    let crate::toy_menu::Running { backend, pid, game } = crate::toy_menu::running(&app)?;
    let handle = app.clone();
    let offers =
        tauri::async_runtime::spawn_blocking(move || crate::toy_menu::offers(&handle, backend, pid, &game)).await;
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    offers.map_err(|e| e.to_string())?
}

/// Has the emulator make a new figure, kept in its toy's folder, and put it
/// in `place`, counted from 0. `number` and `series` are one of the figures
/// `toy_offers` gave.
#[tauri::command]
pub async fn toy_create(
    app: AppHandle,
    place: usize,
    number: u32,
    series: Option<u8>,
) -> Result<crate::toy_menu::ToyMade, String> {
    let running = crate::toy_menu::running(&app)?;
    let (backend, pid, game) = (running.backend, running.pid, running.game.clone());
    let (figure, file) = crate::toy_menu::before_create(&app, &game, place, number, series)?;
    let (toy, made, path, handle) = (game.toy, figure.clone(), file.clone(), app.clone());
    let created = tauri::async_runtime::spawn_blocking(move || {
        crate::backends::portal_ipc::noting_saved(|| {
            crate::toy_menu::put_on(&handle, &running, place, || backend.toy_create(pid, toy, place, &made, &path))
        })
    })
    .await;
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    let (places, saved) = created.map_err(|e| e.to_string())?;
    // The emulator can write the figure and only then run into a problem, so
    // a file it wrote is recorded as its figure either way.
    if file.is_file() {
        crate::toy_menu::made(&app, toy, &file, &figure);
    }
    let places = put_over(places, saved)?;
    crate::toy_menu::after_create(&app, &game, pid, &file, place, &places);
    Ok(crate::toy_menu::ToyMade { path: file.to_string_lossy().into_owned(), places, saved })
}

/// Moves the figure in `from` of the running game's Toy Pad to `to`, both
/// counted from 0, as a player lifts a figure and puts it down on another
/// place when the game asks. `to` may be `from`: the figure is lifted and
/// put back.
#[tauri::command]
pub async fn toypad_move(app: AppHandle, from: usize, to: usize) -> Result<Vec<String>, String> {
    let crate::toy_menu::Running { backend, pid, game } = crate::toy_menu::running(&app)?;
    crate::toy_menu::before_move(&game, from, to)?;
    let places = tauri::async_runtime::spawn_blocking(move || backend.toypad_move(pid, from, to)).await;
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    let places = places.map_err(|e| e.to_string())??;
    crate::toy_menu::after_move(&app, &game, pid, from, to, &places);
    Ok(places)
}

/// The light the game last asked of each of the running game's Toy Pad's
/// three pads, centre, left and right, so the menu lights its pads as the
/// game lit them. `None` where the emulator can't say. The menu asks this
/// over and over while it is open, so it leaves the front where it is,
/// unlike the errands above. Off the interface thread all the same, since
/// an emulator that doesn't answer is waited for.
#[tauri::command]
pub async fn toypad_lights(app: AppHandle) -> Option<Vec<crate::core::dimensions::PadLight>> {
    let crate::toy_menu::Running { backend, pid, game } = crate::toy_menu::running(&app).ok()?;
    if game.toy != crate::core::toys::Toy::ToyPad {
        return None;
    }
    let lights = tauri::async_runtime::spawn_blocking(move || backend.toypad_lights(pid)).await.ok()??;
    Some(lights.into())
}

/// The player's figure files for the running game's toy that the game
/// takes, the ones used lately first.
#[tauri::command]
pub fn toy_files(app: AppHandle) -> Vec<crate::toy_menu::ToyFile> {
    crate::toy_menu::files(&app)
}

/// Gives one of the player's toy figures the name they typed, and resolves
/// to its new path.
#[tauri::command]
pub fn rename_toy_figure(app: AppHandle, path: String, name: String) -> Result<String, String> {
    crate::toy_menu::rename(&app, &path, &name)
}

/// Moves one of the player's toy figures to the Recycle Bin.
#[tauri::command]
pub fn delete_toy_figure(app: AppHandle, path: String) -> Result<(), String> {
    crate::toy_menu::delete(&app, &path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swap_that_fails_also_says_the_figure_that_came_off_wasnt_saved() {
        let failed = || Err("Cemu couldn't put that figure on the Toy Pad.".to_string());
        assert_eq!(put_over(failed(), true), failed());
        assert_eq!(put_over(failed(), false), Err(SWAP_NOT_SAVED.to_string()));
        // One that went on is on, whatever became of the other.
        assert_eq!(put_over(Ok(vec!["Batman".into()]), false), Ok(vec!["Batman".to_string()]));
    }
}
