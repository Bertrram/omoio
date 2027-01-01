//! Copies of saved games, and the turn that starting a game and moving saves share.

use crate::core::library::Library;
use std::path::Path;
use std::sync::atomic::Ordering;
use super::{InstallState, Marked, game_and_emulator, library_path, off_the_window, refuse_while_open};
use tauri::{AppHandle, Manager};

/// Held while a game is started and while saves are moved. Two starts at once
/// would each start a game, and only one would be known to stop, and a game
/// started while its saves are put back would read half of them.
pub(super) static STARTING_OR_MOVING_SAVES: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// No game starts until this is dropped.
pub(crate) fn nothing_starts() -> std::sync::MutexGuard<'static, ()> {
    STARTING_OR_MOVING_SAVES.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Off the window's thread: saves can be large, and moving one waits for a
/// program that has it open.
pub(crate) async fn move_saves<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _turn = STARTING_OR_MOVING_SAVES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let state = app.state::<InstallState>();
        let _moving = Marked::begin(&state.moving_saves);
        crate::saves::finish(&app)?;
        work()
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Takes the copies games that ended are owed, in the same turn as anything
/// else that moves saves. Asked from auto_saves.rs's own thread.
pub fn take_owed_saves(app: &AppHandle) {
    let _turn = STARTING_OR_MOVING_SAVES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // Taken as the next game started, most likely.
    if !crate::auto_saves::owed() {
        return;
    }
    let state = app.state::<InstallState>();
    let _moving = Marked::begin(&state.moving_saves);
    // A backup half put back is not a save to copy.
    if crate::saves::finish(app).is_ok() {
        crate::auto_saves::take_owed(app, true);
    }
}

/// Finishes a backup's way back that Omoio ended in the middle of, on a
/// thread of its own, since what it replaces can be large.
pub fn finish_moving_saves(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Why not is in Omoio's log, and it is tried again before a game
        // starts.
        let saves = app.clone();
        let _ = move_saves(app.clone(), move || {
            crate::saves::tidy(&saves);
            Ok(())
        })
        .await;
        crate::auto_saves::take_missed(&app);
    });
}

/// Waits until no saves are being moved, for closing Omoio. Bringing many
/// over stops after the game it is on.
pub fn wait_for_saves(app: &AppHandle) {
    app.state::<InstallState>().cancel_import.store(true, Ordering::Relaxed);
    while app.state::<InstallState>().is_moving_saves() {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Whether the game has saved anything, the copies kept of its saves, and
/// why Omoio didn't take one after it was last played, if it couldn't. Fails
/// rather than say there is nothing when that couldn't be found out.
#[tauri::command]
pub async fn game_saves(
    app: AppHandle,
    title_id: String,
) -> Result<crate::saves::Told, String> {
    off_the_window(move || {
        let copies = crate::saves::list(&app, &title_id)?;
        let has_saves = game_and_emulator(&app, &title_id)
            .map(|(backend, game)| crate::saves::has_saves(&app, backend, &game));
        crate::saves::told(has_saves, copies, crate::auto_saves::why_not(&title_id))
    })
    .await?
}

#[tauri::command]
pub async fn back_up_saves(app: AppHandle, title_id: String) -> Result<Option<crate::saves::Backup>, String> {
    move_saves(app.clone(), move || {
        let (backend, game) = game_and_emulator(&app, &title_id)?;
        refuse_while_open(&app, backend)?;
        crate::saves::back_up(&app, backend, &game)
    })
    .await
}

/// Copies a backup into a folder the user picked, and says what the folder
/// made there is called.
#[tauri::command]
pub async fn take_out_backup(app: AppHandle, title_id: String, made: u64, folder: String) -> Result<String, String> {
    let (backend, game) = game_and_emulator(&app, &title_id)?;
    crate::saves::take_out(&app, backend, &game, made, Path::new(&folder))
}

/// Brings in a folder `take_out_backup` made, as one more backup.
#[tauri::command]
pub async fn bring_in_backup(app: AppHandle, title_id: String, folder: String) -> Result<crate::saves::Backup, String> {
    let (backend, game) = game_and_emulator(&app, &title_id)?;
    crate::saves::bring_in(&app, backend, &game, Path::new(&folder))
}

#[tauri::command]
pub async fn restore_saves(app: AppHandle, title_id: String, made: u64) -> Result<(), String> {
    move_saves(app.clone(), move || {
        let (backend, game) = game_and_emulator(&app, &title_id)?;
        refuse_while_open(&app, backend)?;
        crate::saves::restore(&app, backend, &game, made)
    })
    .await
}

/// Clears what the game has saved, once it is copied, so it begins as new.
#[tauri::command]
pub async fn start_saves_over(app: AppHandle, title_id: String) -> Result<Option<crate::saves::Backup>, String> {
    move_saves(app.clone(), move || {
        let (backend, game) = game_and_emulator(&app, &title_id)?;
        refuse_while_open(&app, backend)?;
        crate::saves::start_over(&app, backend, &game, Library::load(&library_path(&app)?).games())
    })
    .await
}

/// Makes a copy Omoio took after playing the player's own. In the same turn
/// as the copies are taken, since that is when Omoio removes its oldest.
#[tauri::command]
pub async fn keep_backup(app: AppHandle, title_id: String, made: u64) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _turn = STARTING_OR_MOVING_SAVES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        crate::saves::keep(&app, &title_id, made)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn forget_backup(app: AppHandle, title_id: String, made: u64) -> Result<(), String> {
    crate::saves::forget(&app, &title_id, made)
}
