//! Linux needs no driver for a friend's controller: a program can make one
//! itself (uinput). Omoio doesn't yet (pad_driver.rs).

use tauri::AppHandle;

#[derive(Clone, Copy, serde::Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Driver {
    Missing,
}

#[tauri::command]
pub async fn driver_state() -> Result<Driver, String> {
    Ok(Driver::Missing)
}

#[tauri::command]
pub async fn driver_install(_app: AppHandle) -> Result<(), String> {
    Err(crate::linux::NO_FRIENDS.to_string())
}

#[tauri::command]
pub async fn driver_cancel() -> Result<(), String> {
    Ok(())
}
