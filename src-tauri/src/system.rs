//! What differs between the two systems in words, and telling the interface
//! which one it is on.

/// The system's name, for a sentence that names it.
pub const NAME: &str = if cfg!(windows) { "Windows" } else { "Linux" };

/// Where a deleted file goes.
pub const TRASH: &str = if cfg!(windows) { "Recycle Bin" } else { "Trash" };

/// Every page of Omoio's reads `window.__OMOIO_SYSTEM__` before its own
/// scripts run. See src/system.ts.
pub fn plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    let script = format!("window.__OMOIO_SYSTEM__ = \"{}\";", if cfg!(windows) { "windows" } else { "linux" });
    tauri::plugin::Builder::new("omoio-system").js_init_script(script).build()
}
