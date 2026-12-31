//! What an emulator's community makes for a game.

use crate::backends::rpcs3;
use crate::core::console::Console;
use crate::core::library::{Game, Library};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use super::{InstallState, Marked, game_and_emulator, library_path, off_the_window};
use tauri::{AppHandle, State};

/// What the community publishes for a game, from the emulator its console
/// uses. A game from the catalogue isn't in the library, so it names its
/// console.
#[tauri::command]
pub async fn community_packs(
    app: AppHandle,
    title_id: String,
    console: Option<Console>,
) -> Result<crate::core::community::Packs, String> {
    off_the_window(move || {
        let game = library_path(&app)
            .ok()
            .and_then(|file| Library::load(&file).games().iter().find(|g| g.title_id == title_id).cloned());
        let Some(backend) = game.as_ref().map(|g| g.console).or(console).and_then(crate::backends::for_console) else {
            return crate::core::community::Packs::default();
        };
        backend.community_packs(&app, &title_id, game.as_ref())
    })
    .await
}

#[tauri::command]
pub async fn set_community_pack(
    app: AppHandle,
    title_id: String,
    change: crate::core::community::PackChange,
) -> Result<(), String> {
    // One at a time: each reads the emulator's list, changes it and writes it
    // back, so two at once would lose one of them.
    static CHANGING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    off_the_window(move || {
        let _turn = CHANGING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let (backend, game) = game_and_emulator(&app, &title_id)?;
        backend.set_community_pack(&app, &game, &change)?;
        crate::slow::changed_elsewhere(&app, backend, &game);
        Ok(())
    })
    .await?
}

/// Downloads the newest packs for one console's emulator, with progress, and
/// can be stopped.
#[tauri::command]
pub async fn refresh_community(app: AppHandle, state: State<'_, InstallState>, console: Console) -> Result<usize, String> {
    let _downloading = Marked::begin(&state.downloading_packs)
        .ok_or("Omoio is already busy with community packs. Wait for it to finish.")?;
    state.cancel_community.store(false, Ordering::Relaxed);
    let cancel = state.cancel_community.clone();
    let backend = crate::backends::for_console(console).ok_or("There are no community packs for this console.")?;
    backend.refresh_community(&app, &cancel).await
}

/// The library's games one emulator runs.
fn games_of(app: &AppHandle, backend: &dyn crate::backends::EmulatorBackend) -> Result<Vec<Game>, String> {
    let library = Library::load(&library_path(app)?);
    Ok(library.games().iter().filter(|game| game.console == backend.console()).cloned().collect())
}

/// Whether what was dropped on the window is a community pack rather than a
/// game, and for which game.
#[tauri::command]
pub async fn dropped_pack(app: AppHandle, path: PathBuf) -> Result<Option<crate::core::community::DroppedPack>, String> {
    off_the_window(move || {
        for backend in crate::backends::all() {
            if let Some(pack) = backend.dropped_pack(&app, &path, &games_of(&app, *backend)?) {
                return Ok(Some(pack));
            }
        }
        Ok(None)
    })
    .await?
}

/// Adds a pack of the player's own to a game, or, without one, to whichever
/// game in the library it is for. Its progress and its Cancel are the
/// download's.
#[tauri::command]
pub async fn add_community_pack(
    app: AppHandle,
    state: State<'_, InstallState>,
    path: PathBuf,
    title_id: Option<String>,
) -> Result<crate::core::community::AddedPack, String> {
    let _adding = Marked::begin(&state.downloading_packs)
        .ok_or("Omoio is already busy with community packs. Wait for it to finish.")?;
    state.cancel_community.store(false, Ordering::Relaxed);
    let cancel = state.cancel_community.clone();
    off_the_window(move || {
        if let Some(title_id) = title_id {
            let (backend, game) = game_and_emulator(&app, &title_id)?;
            return backend.add_pack(&app, &path, &[game], true, &cancel);
        }
        for backend in crate::backends::all() {
            let games = games_of(&app, *backend)?;
            if backend.dropped_pack(&app, &path, &games).is_some() {
                return backend.add_pack(&app, &path, &games, false, &cancel);
            }
        }
        Err("There is no pack in this that Omoio can add.".to_string())
    })
    .await?
}

/// Opens the folder an update kept the player's old packs in.
#[tauri::command]
pub async fn open_kept_packs(app: AppHandle, console: Console) -> Result<(), String> {
    off_the_window(move || {
        let kept = crate::backends::for_console(console).and_then(|backend| backend.kept_packs(&app));
        rpcs3::open_in_explorer(&kept.ok_or("That folder isn't there any more.")?)
    })
    .await?
}

#[tauri::command]
pub async fn kept_packs_told(app: AppHandle, console: Console) -> Result<(), String> {
    off_the_window(move || {
        if let Some(backend) = crate::backends::for_console(console) {
            backend.kept_packs_told(&app);
        }
    })
    .await
}

#[tauri::command]
pub async fn remove_community_pack(app: AppHandle, state: State<'_, InstallState>, title_id: String, id: String) -> Result<(), String> {
    let _removing = Marked::begin(&state.downloading_packs)
        .ok_or("Omoio is already busy with community packs. Wait for it to finish.")?;
    off_the_window(move || {
        let (backend, _) = game_and_emulator(&app, &title_id)?;
        backend.remove_pack(&app, &id)
    })
    .await?
}

#[tauri::command]
pub fn cancel_community(state: State<'_, InstallState>) {
    state.cancel_community.store(true, Ordering::Relaxed);
}
