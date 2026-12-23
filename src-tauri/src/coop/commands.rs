//! What Omoio's pages ask of a session. The `visit_` commands are for the
//! window with the host's picture in it and are all it can call
//! (permissions/visit.toml), so nothing else goes by such a name.
//!
//! Until a session can be made, `coop_state` says there is none and the rest
//! say so in words.

use super::NOT_YET;
use crate::backends::Seat;
use crate::core::coop::code::Place;
use crate::core::coop::state::{CoopState, ToPage};
use crate::core::coop::turns::{Turn, Way};
use tauri::ipc::Channel;
use tauri::AppHandle;

fn not_yet<T>() -> Result<T, String> {
    Err(NOT_YET.to_string())
}

/// The session now. Every change after it comes as a `coop` event with the
/// whole of it.
#[tauri::command]
pub fn coop_state() -> CoopState {
    CoopState::default()
}

/// What the friend would play this game with, or why they can't.
#[tauri::command]
pub async fn coop_check(app: AppHandle, title_id: String, way: Way) -> Result<Seat, String> {
    let (backend, game) = crate::commands::game_and_emulator(&app, &title_id)?;
    backend.takes_a_friend(&app, &game, way)
}

/// What friends see this player called, or `None` before they have said.
#[tauri::command]
pub async fn coop_name(_app: AppHandle) -> Result<Option<String>, String> {
    not_yet()
}

/// Keeps the name, and gives it back as it was kept.
#[tauri::command]
pub async fn coop_set_name(_app: AppHandle, _name: String) -> Result<String, String> {
    not_yet()
}

/// Invites a friend with a short code, which comes in `CoopState::code`.
#[tauri::command]
pub async fn coop_code(_app: AppHandle, _title_id: String, _way: Way, _place: Place) -> Result<(), String> {
    not_yet()
}

/// Invites a friend with a long code, which comes the same way.
#[tauri::command]
pub async fn coop_invite(_app: AppHandle, _title_id: String, _way: Way, _place: Place) -> Result<(), String> {
    not_yet()
}

/// Takes the friend's long code from the clipboard.
#[tauri::command]
pub async fn coop_paste_reply(_app: AppHandle) -> Result<(), String> {
    not_yet()
}

#[tauri::command]
pub async fn coop_let_in(_app: AppHandle) -> Result<(), String> {
    not_yet()
}

#[tauri::command]
pub async fn coop_dont(_app: AppHandle) -> Result<(), String> {
    not_yet()
}

/// Gives up an invite or a code being joined, on either side.
#[tauri::command]
pub async fn coop_cancel(_app: AppHandle) -> Result<(), String> {
    not_yet()
}

/// Starts the game with the friend in it.
#[tauri::command]
pub async fn coop_start_game(_app: AppHandle) -> Result<(), String> {
    not_yet()
}

/// Joins a friend with either kind of code. After a long one, the code to
/// send back comes in `CoopState::code`.
#[tauri::command]
pub async fn coop_join(_app: AppHandle, _code: String) -> Result<(), String> {
    not_yet()
}

/// The friend leaves.
#[tauri::command]
pub async fn coop_leave(_app: AppHandle) -> Result<(), String> {
    not_yet()
}

/// The host gives the controller to `to`.
#[tauri::command]
pub async fn coop_turn(_app: AppHandle, _to: Turn) -> Result<(), String> {
    not_yet()
}

/// Opens or closes the host's card over the game.
#[tauri::command]
pub async fn coop_card(_app: AppHandle, _open: bool) -> Result<(), String> {
    not_yet()
}

/// The host sends the friend away.
#[tauri::command]
pub async fn coop_remove(_app: AppHandle) -> Result<(), String> {
    not_yet()
}

/// The page is up and hears from Omoio through `to_page` from now on.
#[tauri::command]
pub async fn visit_open(_app: AppHandle, _to_page: Channel<ToPage>) -> Result<(), String> {
    not_yet()
}

/// The fingerprint of the certificate the page made.
#[tauri::command]
pub async fn visit_key(_app: AppHandle, _fingerprint: String) -> Result<(), String> {
    not_yet()
}

/// The page's answer to `ToPage::Open`.
#[tauri::command]
pub async fn visit_answer(_app: AppHandle, _epoch: u16, _ufrag: String, _pass: String) -> Result<(), String> {
    not_yet()
}

/// Something the host said on the ordered channel.
#[tauri::command]
pub async fn visit_heard(_app: AppHandle, _text: String) -> Result<(), String> {
    not_yet()
}

/// How long a press takes to show in the picture, as the page measures it.
#[tauri::command]
pub async fn visit_line(_app: AppHandle, _delay_ms: u32) -> Result<(), String> {
    not_yet()
}

#[tauri::command]
pub async fn visit_ask_turn(_app: AppHandle) -> Result<(), String> {
    not_yet()
}

#[tauri::command]
pub async fn visit_give_back(_app: AppHandle) -> Result<(), String> {
    not_yet()
}

#[tauri::command]
pub async fn visit_leave(_app: AppHandle) -> Result<(), String> {
    not_yet()
}
