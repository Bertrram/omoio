//! What Cemu says in a box as it starts is read on Windows only
//! (backends/cemu/start_errors.rs).

use std::process::Child;

pub struct Refusal {
    pub shown: String,
    pub said: String,
}

impl Refusal {
    pub fn is_vulkan(&self) -> bool {
        false
    }
}

pub fn take(_pid: u32) -> Option<Refusal> {
    None
}

pub fn notes(_pid: u32) -> Vec<String> {
    Vec::new()
}

/// The session has Cemu's end to take note of (process_watch.rs).
pub fn watch(_cemu: Child, _game: String) {}
