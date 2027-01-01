//! The keyboard and mouse aren't read for a game on Linux yet (raw_input.rs).

use crate::keyboard_pad::Snapshot;
use crate::linux::POINT;

pub fn take() -> Snapshot {
    Snapshot::default()
}

pub fn buttons() -> u8 {
    0
}

pub enum Reader {}

impl Reader {
    pub fn stop(self) {
        match self {}
    }
}

pub fn start() -> Result<Reader, String> {
    Err("Omoio can't play a game on the keyboard and mouse on Linux yet. Choose a controller.".to_string())
}

pub fn rest_at(_at: Option<POINT>) -> bool {
    false
}

pub fn held<'a>(_keys: impl Iterator<Item = &'a str>) -> u64 {
    0
}
