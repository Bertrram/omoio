//! A real portal can't be used on Linux yet (real_portal.rs). No driver has to
//! be changed there, only who may use the portal: docs/linux.md, "The real
//! portal".

use serde::Serialize;
use tauri::AppHandle;

const NOT_YET: &str = "Omoio can't use a real portal on Linux yet.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    NotPluggedIn,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RealPortal {
    pub state: State,
    pub short: &'static str,
    pub text: String,
    pub more: String,
    pub can: Option<State>,
}

pub fn asked_to_change() -> Option<i32> {
    None
}

pub fn watch(_app: &AppHandle) {}

#[tauri::command(async)]
pub fn real_portal(_app: AppHandle) -> RealPortal {
    RealPortal { state: State::NotPluggedIn, short: "Not on Linux yet", text: NOT_YET.to_string(), more: String::new(), can: None }
}

pub fn is_plugged_in() -> bool {
    false
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    SetToIt,
    TakesIt,
    NeedsIt,
    LeavesIt,
}

pub fn start_warning(start: Start) -> Option<(&'static str, String)> {
    matches!(start, Start::SetToIt | Start::NeedsIt).then(|| ("Not on Linux yet", NOT_YET.to_string()))
}

pub fn is_changing() -> bool {
    false
}

#[tauri::command]
pub async fn get_portal_ready(_app: AppHandle) -> Result<RealPortal, String> {
    Err(NOT_YET.to_string())
}

#[tauri::command]
pub async fn put_portal_back(_app: AppHandle) -> Result<RealPortal, String> {
    Err(NOT_YET.to_string())
}

#[tauri::command]
pub fn ask_about_portal(app: AppHandle, ask: bool) -> Result<(), String> {
    crate::core::settings::Settings::edit(&crate::commands::settings_path(&app)?, |settings| settings.ask_about_portal = ask)
}
