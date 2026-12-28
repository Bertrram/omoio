// Prevents an additional console window on Windows in release builds, do not remove.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(target_os = "linux")]
    omoio_lib::before_start();
    // The copy Windows gave permission to change a portal's driver does that
    // and nothing else.
    #[cfg(windows)]
    if let Some(code) = omoio_lib::asked_to_change() {
        std::process::exit(code);
    }
    omoio_lib::run();
}
