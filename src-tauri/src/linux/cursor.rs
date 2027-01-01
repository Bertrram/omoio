//! The mouse isn't kept inside the game on Linux yet (cursor.rs).

use tauri::AppHandle;

pub fn watch(_app: AppHandle, _pid: u32) {}

pub fn let_go_if_omoio_fails() {}
