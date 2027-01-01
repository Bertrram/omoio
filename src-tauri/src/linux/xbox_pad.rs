//! A friend's controller can't be plugged into a PC with Linux yet
//! (coop/xbox_pad.rs).

use super::Seating;
use tauri::AppHandle;

pub enum XboxPad {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    NotBack,
    Gone,
}

impl XboxPad {
    pub fn for_game(_app: &AppHandle, _title_id: &str, _seating: &Seating) -> Result<XboxPad, String> {
        Err(crate::linux::NO_FRIENDS.to_string())
    }

    pub fn for_running(_seating: &Seating, _slot: usize, _pid: u32) -> Result<XboxPad, String> {
        Err(crate::linux::NO_FRIENDS.to_string())
    }

    pub fn would_land_in(_slot: usize) -> bool {
        false
    }

    pub fn out(&self) -> Option<Out> {
        match *self {}
    }
}
