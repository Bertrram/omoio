//! Installing, updating and going back with each emulator, and the PS3's firmware.

use crate::backends::{EmulatorBackend, rpcs3};
use crate::core::console::Console;
use crate::core::settings::Settings;
use std::path::Path;
use std::sync::atomic::Ordering;
use super::{InstallState, off_the_window, refuse_while_playing, settings_path};
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub async fn get_rpcs3_version(app: AppHandle) -> Result<Option<String>, String> {
    off_the_window(move || rpcs3::detect_version(&app)).await
}

#[tauri::command]
pub async fn install_rpcs3(app: AppHandle, state: State<'_, InstallState>) -> Result<String, String> {
    refuse_while_playing(&app, &rpcs3::Rpcs3)?;
    let _installing = state.begin_install(&rpcs3::Rpcs3)?;
    state.cancel.store(false, Ordering::Relaxed);
    let cancel = state.cancel.clone();
    let version = rpcs3::install(app.clone(), cancel).await?;
    hold_rpcs3(&app, false)?;
    Ok(version)
}

/// Whether RPCS3 stays as it is when the emulators are updated by themselves.
fn hold_rpcs3(app: &AppHandle, hold: bool) -> Result<(), String> {
    let file = settings_path(app)?;
    if Settings::load(&file).hold_rpcs3 == hold {
        return Ok(());
    }
    Settings::edit(&file, |settings| settings.hold_rpcs3 = hold)
}

/// The RPCS3 builds Omoio can go back to, the newest first.
#[tauri::command]
pub async fn previous_rpcs3(app: AppHandle) -> Result<Vec<String>, String> {
    off_the_window(move || rpcs3::previous_versions(&app)).await
}

/// Goes back to one of them, and leaves RPCS3 there until the player asks for
/// the newest one. Held first, so an update never undoes a way back that
/// worked, and let go again when it didn't.
#[tauri::command]
pub async fn go_back_rpcs3(app: AppHandle, state: State<'_, InstallState>, version: String) -> Result<String, String> {
    refuse_while_playing(&app, &rpcs3::Rpcs3)?;
    let _installing = state.begin_install(&rpcs3::Rpcs3)?;
    let held = Settings::load(&settings_path(&app)?).hold_rpcs3;
    hold_rpcs3(&app, true)?;
    let going = app.clone();
    let back = tauri::async_runtime::spawn_blocking(move || rpcs3::go_back(&going, &version))
        .await
        .map_err(|e| e.to_string())
        .and_then(|back| back);
    if back.is_err() {
        hold_rpcs3(&app, held)?;
    }
    back
}

#[tauri::command]
pub fn cancel_rpcs3_install(state: State<'_, InstallState>) {
    state.cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
pub fn get_firmware_version(app: AppHandle) -> Option<String> {
    rpcs3::firmware::detect_version(&app)
}

/// Looks once for the firmware the player downloads from Sony's page. Asked
/// again and again while a page waits for it, and never otherwise. The wait
/// is here since the browser's window covers Omoio's, and WebView2
/// can slow the timers of a page nobody sees down to one a minute.
#[tauri::command]
pub async fn look_for_firmware(app: AppHandle, begin: bool) -> Result<rpcs3::firmware_downloads::Found, String> {
    use rpcs3::firmware_downloads::{look, LOOK_EVERY};
    if !begin {
        tokio::time::sleep(LOOK_EVERY).await;
    }
    // The folder can be on a drive that takes a while to answer.
    tauri::async_runtime::spawn_blocking(move || look(&app, begin)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn install_firmware(app: AppHandle, path: String, state: State<'_, InstallState>) -> Result<String, String> {
    // RPCS3 unpacks it, and can't start without the runtime.
    if !crate::vc_runtime::present() {
        // Its progress and its Stop are those of an RPCS3 install.
        let _installing = state
            .begin_install(&rpcs3::Rpcs3)
            .map_err(|_| "RPCS3 is being installed. Add the firmware when that is done.")?;
        state.cancel.store(false, Ordering::Relaxed);
        rpcs3::emit(&app, "runtime", 0, 0);
        crate::vc_runtime::ensure(&state.cancel, |done, total| rpcs3::emit(&app, "runtime", done, total)).await?;
        rpcs3::emit(&app, "extracting", 0, 0);
    }
    // Unpacking firmware takes long enough to block the UI thread, so it runs
    // on the blocking pool.
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<InstallState>().in_rpcs3(|| rpcs3::firmware::install(&app, std::path::Path::new(&path)))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(serde::Serialize)]
pub struct EmulatorVersion {
    pub console: crate::core::console::Console,
    /// `None` when it is not installed.
    pub version: Option<String>,
    /// The player chose this release, and updates leave it alone.
    pub chosen: bool,
    /// It is the emulator's own release, where Omoio has its own build too.
    pub official: bool,
    /// Whether it is a faster build of Omoio's own that is still being tested.
    /// `None` where it isn't and there is none to switch to.
    pub faster: Option<bool>,
    /// Whether the player went back to Omoio's earlier build. `None` where
    /// there is none to go back to.
    pub earlier: Option<bool>,
}

/// What each emulator Omoio runs has installed, for the Emulators screen.
#[tauri::command]
pub async fn emulator_versions(app: AppHandle) -> Result<Vec<EmulatorVersion>, String> {
    off_the_window(move || {
        crate::backends::all()
            .iter()
            .map(|backend| EmulatorVersion {
                console: backend.console(),
                version: backend.detect_version(&app),
                chosen: backend.stays_as_it_is(&app),
                official: backend.on_official(&app),
                faster: backend.on_faster(&app),
                earlier: backend.on_earlier(&app),
            })
            .collect()
    })
    .await
}

#[derive(serde::Serialize)]
pub struct EmulatorUpdate {
    pub console: Console,
    pub name: &'static str,
    pub installed: String,
    pub newest: String,
}

/// Every installed emulator that has a newer official release. Looked for at
/// start, when an RPCS3 the player went back to is left out, and when `asked`
/// for. One whose release page could not be read is left out rather than
/// holding up the rest.
#[tauri::command]
pub async fn emulator_updates(app: AppHandle, asked: bool) -> Vec<EmulatorUpdate> {
    let mut behind: Vec<EmulatorUpdate> = Vec::new();
    let settings = settings_path(&app).map(|file| Settings::load(&file)).unwrap_or_default();
    // Nothing is replaced unasked while the player's word on it can't be read.
    if !asked && settings.unopened {
        return behind;
    }
    let held = !asked && settings.hold_rpcs3;
    for backend in crate::backends::all() {
        // Dolphin is listed once for each of its consoles.
        if behind.iter().any(|update| update.name == backend.name()) || (held && backend.console() == Console::Ps3) {
            continue;
        }
        if backend.stays_as_it_is(&app) {
            continue;
        }
        let Some(installed) = backend.detect_version(&app) else {
            continue;
        };
        // It may be the newest, only slow to say so.
        if !asked && installed == rpcs3::UNKNOWN_VERSION {
            continue;
        }
        let Ok(newest) = backend.newest_version(&app).await else {
            continue;
        };
        if crate::core::versions::is_newer_release(&newest, &installed) {
            behind.push(EmulatorUpdate {
                console: backend.console(),
                name: backend.name(),
                installed,
                newest,
            });
        }
    }
    behind
}

/// Installs Cemu: the one `build` names, and otherwise whichever was chosen
/// last.
#[tauri::command]
pub async fn install_cemu(app: AppHandle, state: State<'_, InstallState>, build: Option<crate::backends::cemu::release::Build>) -> Result<String, String> {
    refuse_while_playing(&app, &crate::backends::cemu::Cemu)?;
    let _installing = state.begin_install(&crate::backends::cemu::Cemu)?;
    // Asked once marked as installing, as for Dolphin below.
    if crate::figure_pictures::copying() == Some(crate::backends::cemu::Cemu.name()) {
        return Err("Cemu is busy getting figure pictures. Try again when that is done, or stop it.".to_string());
    }
    state.cancel_cemu.store(false, Ordering::Relaxed);
    let cancel = state.cancel_cemu.clone();
    crate::backends::cemu::install(app, build, cancel).await
}

/// How many of the user's own keys Cemu has for disc images.
#[tauri::command]
pub fn cemu_keys(app: AppHandle) -> usize {
    crate::backends::cemu::keys::count(&app)
}

/// Adds the keys in a file the user picked to Cemu's. Resolves to how many
/// were new.
#[tauri::command]
pub fn add_cemu_keys(app: AppHandle, path: String) -> Result<usize, String> {
    crate::backends::cemu::keys::add(&app, Path::new(&path))
}

#[tauri::command]
pub fn cancel_cemu_install(state: State<'_, InstallState>) {
    state.cancel_cemu.store(true, Ordering::Relaxed);
}

#[tauri::command]
pub async fn install_dolphin(app: AppHandle, state: State<'_, InstallState>) -> Result<String, String> {
    refuse_while_playing(&app, &crate::backends::dolphin::WII)?;
    let _installing = state.begin_install(&crate::backends::dolphin::WII)?;
    // Asked only once marked as installing, as a copy is marked before it
    // asks about an install, so the two never both go ahead.
    if crate::figure_pictures::copying() == Some(crate::backends::dolphin::WII.name()) {
        return Err("Dolphin is busy getting figure pictures. Try again when that is done, or stop it.".to_string());
    }
    state.cancel_dolphin.store(false, Ordering::Relaxed);
    let cancel = state.cancel_dolphin.clone();
    crate::backends::dolphin::install(app, cancel).await
}

#[tauri::command]
pub fn retro_achievements(app: AppHandle) -> Result<crate::backends::dolphin::achievements::State, String> {
    crate::backends::dolphin::achievements::state(&app)
}

#[tauri::command]
pub fn set_retro_achievements(app: AppHandle, on: bool) -> Result<(), String> {
    crate::backends::dolphin::achievements::set(&app, on)
}

/// Off the window's thread, since it lasts until Dolphin is closed.
#[tauri::command]
pub async fn open_retro_achievements(app: AppHandle) -> Result<(), String> {
    if app.state::<InstallState>().is_moving_saves() {
        return Err("Omoio is copying saves. Open Dolphin when that is done.".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || crate::backends::dolphin::achievements::open(&app))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn cancel_dolphin_install(state: State<'_, InstallState>) {
    state.cancel_dolphin.store(true, Ordering::Relaxed);
}

#[tauri::command]
pub async fn install_azahar(app: AppHandle, state: State<'_, InstallState>) -> Result<String, String> {
    refuse_while_playing(&app, &crate::backends::azahar::Azahar)?;
    let _installing = state.begin_install(&crate::backends::azahar::Azahar)?;
    state.cancel_azahar.store(false, Ordering::Relaxed);
    let cancel = state.cancel_azahar.clone();
    crate::backends::azahar::install(app, cancel).await
}

#[tauri::command]
pub fn cancel_azahar_install(state: State<'_, InstallState>) {
    state.cancel_azahar.store(true, Ordering::Relaxed);
}
