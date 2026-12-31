//! Official updates to a game, and packages installed in RPCS3.

use crate::backends::rpcs3;
use crate::core::library::Library;
use std::path::Path;
use std::sync::atomic::Ordering;
use super::{InstallState, Marked, game_and_emulator, library_path, off_the_window};
use super::saves::back_up_saves;
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
pub async fn game_updates(title_id: String) -> Result<Vec<rpcs3::updates::Update>, String> {
    rpcs3::updates::available(&title_id).await
}

#[tauri::command]
pub fn cancel_update(state: State<'_, InstallState>) {
    state.cancel_update.store(true, Ordering::Relaxed);
}

/// How far an update run has got, across every package in it.
#[derive(Clone, serde::Serialize)]
pub struct UpdateProgress {
    /// The version being downloaded or installed right now.
    pub version: String,
    /// Which package this is, counted from 1, and how many there are.
    pub step: usize,
    pub steps: usize,
    /// Bytes downloaded across the whole run, and the size of the whole run.
    pub bytes: u64,
    pub total: u64,
    /// True once this package is downloaded and RPCS3 is installing it.
    pub installing: bool,
}

/// Takes a game up to `update`, installing every update before it that is not
/// installed yet, oldest first. RPCS3 refuses a package whose previous one is
/// missing, so asking for the newest means installing them all.
///
/// The version reached is noted against the game after each one, as Omoio's
/// own record of what it installed. A run that stops part way carries on next
/// time from the version RPCS3 then runs.
#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    title_id: String,
    update: rpcs3::updates::Update,
    state: State<'_, InstallState>,
) -> Result<(), String> {
    let _updating = Marked::begin(&state.updating).ok_or("Omoio is already updating a game. Wait for it to finish.")?;
    state.cancel_update.store(false, Ordering::Relaxed);
    let cancel = state.cancel_update.clone();
    // Before anything is fetched: a package that can't be installed goes.
    state.free(&rpcs3::Rpcs3)?;
    rpcs3::refuse_while_running(&app)?;
    rpcs3::updates::clear_downloads(&app);

    let file = library_path(&app)?;
    // The chain starts from what RPCS3 runs, read from its own files, or the
    // dump's own version when it runs no update, since each package expects
    // the one before it to be the one installed. The library's note of what
    // Omoio installed can fall behind, or outlive an update RPCS3 no longer
    // has.
    let installed = game_and_emulator(&app, &title_id)
        .ok()
        .and_then(|(backend, game)| backend.running_version(&app, &game))
        .unwrap_or_default();
    // Already there, so only the library's note needs catching up.
    if installed == update.version {
        return note_update(&file, &title_id, installed);
    }
    // Stop is heard here too: Sony's server can take half a minute to be
    // given up on.
    let asking = rpcs3::updates::available(&title_id);
    let published = crate::net::or_cancelled(&cancel, asking).await.ok_or("cancelled")??;
    let steps = rpcs3::updates::steps(&published, &installed, &update.version)?;

    // Updating is the moment saves are worth keeping: a save written by the
    // newer version may not load on the older one, should the player go back
    // to it. Told to back up and given no way to, people would not.
    // A failure here is not a reason to refuse the update; the updates sheet
    // says so and the update goes ahead.
    if let Err(e) = back_up_saves(app.clone(), title_id.clone()).await {
        crate::omoio_log::line(&format!("couldn't back up the saves of {title_id} before its update: {e}"));
        let _ = app.emit("saves-backup-failed", ());
    }

    let whole: u64 = steps.iter().map(|s| s.size).sum();
    let count = steps.len();
    let mut before = 0u64;
    for (at, step) in steps.iter().enumerate() {
        rpcs3::refuse_while_running(&app)?;
        let emitter = app.clone();
        let version = step.version.clone();
        let mut last = 0u64;
        let package = rpcs3::updates::download(&app, step, &cancel, move |done, total| {
            // One event per percent of this package, not per chunk.
            let every = (total / 100).max(1);
            if done - last >= every || done >= total {
                last = done;
                let _ = emitter.emit(
                    "update-progress",
                    UpdateProgress {
                        version: version.clone(),
                        step: at + 1,
                        steps: count,
                        bytes: before + done,
                        total: whole,
                        installing: done >= total,
                    },
                );
            }
        })
        .await?;
        let with = app.clone();
        off_the_window(move || with.state::<InstallState>().in_rpcs3(|| rpcs3::launch::install_package(&with, &package.0))).await??;
        before += step.size;
        note_update(&file, &title_id, step.version.clone())?;
    }
    Ok(())
}

/// Notes in the library the update Omoio installed.
fn note_update(file: &Path, title_id: &str, version: String) -> Result<(), String> {
    Library::edit(file, |library| {
        if let Some(game) = library.get_mut(title_id) {
            game.update_version = Some(version);
        }
        Ok(())
    })
}

#[derive(serde::Serialize)]
pub struct PendingUpdate {
    pub title_id: String,
    pub title: String,
    pub installed: String,
    pub newest: String,
}

/// Which games in the library have a newer version published.
///
/// Answered from the compatibility list we already keep, which carries the
/// newest version for every title. No request is made per game, so this is
/// instant and works with the network off.
#[tauri::command]
pub async fn pending_updates(app: AppHandle) -> Result<(bool, Vec<PendingUpdate>), String> {
    off_the_window(move || updates_waiting(&app)).await?
}

fn updates_waiting(app: &AppHandle) -> Result<(bool, Vec<PendingUpdate>), String> {
    let newest = rpcs3::compat::newest_versions(app);
    let have_list = rpcs3::compat::have_list(app);
    let library = Library::load(&library_path(app)?);

    let mut waiting: Vec<PendingUpdate> = library
        .games()
        .iter()
        .filter_map(|game| {
            let published = newest.get(&game.title_id)?;
            // What the emulator runs, so an update put in through RPCS3's
            // own window isn't offered again.
            let installed = crate::backends::for_console(game.console)?.running_version(app, game)?;
            rpcs3::compat::is_newer(published, &installed).then(|| PendingUpdate {
                title_id: game.title_id.clone(),
                title: game.title.clone(),
                installed,
                newest: published.clone(),
            })
        })
        .collect();
    waiting.sort_by(|a, b| a.title.cmp(&b.title));

    Ok((have_list, waiting))
}

#[tauri::command]
pub fn installed_packages(app: AppHandle) -> Result<Vec<rpcs3::packages::Installed>, String> {
    rpcs3::packages::installed(&app)
}

/// Runs off the interface thread: RPCS3 is started to do the work and takes a
/// few seconds over it, and a frozen window during that is worse than the wait.
#[tauri::command]
pub async fn install_package(app: AppHandle, path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<InstallState>().in_rpcs3(|| rpcs3::packages::install(&app, std::path::Path::new(&path)))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn remove_package(app: AppHandle, folder: String) -> Result<(), String> {
    rpcs3::packages::remove(&app, &folder)
}
