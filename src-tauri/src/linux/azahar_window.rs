//! Azahar's window is left alone on Linux, so it is neither paused nor asked
//! to close (backends/azahar/window.rs).

use std::time::Duration;

pub const START_WAIT: Duration = Duration::from_secs(60);

pub fn is_game_title(title: &str) -> bool {
    title.contains(" | ")
}

pub fn prepare(_pid: u32, _name: String) {}

pub fn pause(_pid: u32, _paused: bool) -> Result<(), String> {
    Err("Omoio can't pause Azahar on Linux yet.".to_string())
}

pub fn ask_to_close(_pid: u32) -> bool {
    false
}

pub fn tidy(_pid: u32, _game: isize) {}
