//! What Omoio's pages ask of a session. The `visit_` commands are for the
//! window with the host's picture in it and are all it can call
//! (permissions/visit.toml), so nothing else goes by such a name.

use super::host::{Kind, Told as ToHost};
use super::friend::Told as ToFriend;
use super::{end, hold, invite, join, leave, page_opened, settings, state, Coop, NONE_ON};
use crate::backends::Seat;
use crate::core::coop::code::{Fingerprint, Name, Place};
use crate::core::coop::state::{CoopState, Step, ToPage, Who};
use crate::core::coop::turns::{Turn, Way};
use crate::core::coop::words::Why;
use crate::core::duel_table::Press as DuelPress;
use crate::core::settings::Settings;
use std::sync::mpsc::channel;
use std::time::Duration;
use tauri::async_runtime::spawn_blocking;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager};

/// The session's thread answers in a moment, unless it is ending.
const ANSWERS_IN: Duration = Duration::from_secs(3);

/// Off the window's thread, since a session can take a few seconds to begin
/// or end.
async fn aside<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    spawn_blocking(work).await.map_err(|err| err.to_string())?
}

fn to_host(app: &AppHandle, told: ToHost) -> Result<(), String> {
    hold(&app.state::<Coop>().on).tell_host(told)
}

fn to_friend(app: &AppHandle, told: ToFriend) -> Result<(), String> {
    hold(&app.state::<Coop>().on).tell_friend(told)
}

/// The session now. Every change after it comes as a `coop` event with the
/// whole of it.
#[tauri::command]
pub fn coop_state(app: AppHandle) -> CoopState {
    state(&app)
}

/// What is still on its way home from an earlier session, in words. It may
/// have changed with each `coop` and each `coop-waits` event.
#[tauri::command]
pub async fn coop_waits(app: AppHandle) -> Result<Option<String>, String> {
    aside(move || Ok(super::waits(&app))).await
}

/// The system Omoio runs on, for the words the page says about it.
#[tauri::command]
pub fn coop_system() -> &'static str {
    std::env::consts::OS
}

/// Whether joining a friend is offered in the library and in Big Picture.
#[tauri::command]
pub fn coop_joining() -> bool {
    crate::core::coop::shown::joining()
}

/// What the friend would play this game with, or why they can't.
#[tauri::command]
pub async fn coop_check(app: AppHandle, title_id: String, way: Way) -> Result<Seat, String> {
    aside(move || {
        let (backend, game) = crate::commands::game_and_emulator(&app, &title_id)?;
        backend.takes_a_friend(&app, &game, way)
    })
    .await
}

/// Whether the running game has to start again before a friend can join it.
/// False for a game that doesn't run.
#[tauri::command]
pub async fn coop_restarts(app: AppHandle, title_id: String, way: Way) -> Result<bool, String> {
    aside(move || super::has_to_restart(&app, &title_id, way)).await
}

/// Whether a friend can play in the running game, for the menus over it.
#[tauri::command]
pub async fn coop_for_friends(app: AppHandle) -> Result<bool, String> {
    aside(move || Ok(super::is_for_friends(&app))).await
}

/// Keeps a place for a friend in the next start of this game.
#[tauri::command]
pub async fn coop_make_room(app: AppHandle, title_id: String, way: Way) -> Result<(), String> {
    aside(move || super::make_room(&app, &title_id, way)).await
}

/// From a menu over the game: closes it, and has Omoio's window open what
/// invites a friend to the running game.
#[tauri::command]
pub async fn coop_open_invite(app: AppHandle) -> Result<(), String> {
    aside(move || {
        // On Linux Big Picture closes the menu once the game is hidden.
        // Closing it here gives the game the button still held to invite.
        #[cfg(windows)]
        crate::portal_menu::close_any(&app);
        app.emit_to("main", "coop-open-invite", ()).map_err(|err| err.to_string())
    })
    .await
}

/// The running game a friend can be invited back into, by its id.
#[tauri::command]
pub fn coop_seated(app: AppHandle) -> Option<String> {
    super::seated_in(&app)
}

/// What this player plays a friend's game with: a kind of pad, "keyboard", or
/// `None` when nothing is there.
#[tauri::command]
pub async fn coop_hands(app: AppHandle) -> Result<Option<String>, String> {
    aside(move || Ok(super::friend::player(&app).map(|player| player.pad.family))).await
}

/// What friends see this player called, or `None` before they have said.
#[tauri::command]
pub async fn coop_name(app: AppHandle) -> Result<Option<String>, String> {
    Ok(Settings::load(&settings(&app)?).friends_see)
}

/// Keeps the name, and gives it back as it was kept.
#[tauri::command]
pub async fn coop_set_name(app: AppHandle, name: String) -> Result<String, String> {
    if name.trim().is_empty() {
        return Err("Type a name first.".into());
    }
    let name = Name::clean(&name).as_str().to_string();
    Settings::edit(&settings(&app)?, |settings| settings.friends_see = Some(name.clone()))?;
    Ok(name)
}

/// Invites a friend with a short code, which comes in `CoopState::code`.
#[tauri::command]
pub async fn coop_code(app: AppHandle, title_id: String, way: Way, place: Place) -> Result<(), String> {
    aside(move || invite(&app, &title_id, way, place, Kind::Short)).await
}

/// Invites a friend with a long code, which comes the same way.
#[tauri::command]
pub async fn coop_invite(app: AppHandle, title_id: String, way: Way, place: Place) -> Result<(), String> {
    aside(move || invite(&app, &title_id, way, place, Kind::Long)).await
}

/// Takes the friend's long code from the clipboard.
#[tauri::command]
pub async fn coop_paste_reply(app: AppHandle) -> Result<(), String> {
    aside(move || {
        let text = clipboard::text().ok_or("There is no text on the clipboard. Copy the code your friend sent back first.")?;
        let (answer, answered) = channel();
        to_host(&app, ToHost::Pasted(text, answer))?;
        answered.recv_timeout(ANSWERS_IN).map_err(|_| NONE_ON)?
    })
    .await
}

#[tauri::command]
pub async fn coop_let_in(app: AppHandle) -> Result<(), String> {
    to_host(&app, ToHost::LetIn)
}

#[tauri::command]
pub async fn coop_dont(app: AppHandle) -> Result<(), String> {
    to_host(&app, ToHost::DontLetIn)
}

/// Gives up an invite or a code being joined, on either side.
#[tauri::command]
pub async fn coop_cancel(app: AppHandle) -> Result<(), String> {
    aside(move || {
        match state(&app).side {
            Some(Who::Friend) => leave(&app),
            _ => end(&app, Why::Removed),
        }
        Ok(())
    })
    .await
}

/// Starts the game with the friend in it.
#[tauri::command]
pub async fn coop_start_game(app: AppHandle) -> Result<(), String> {
    let title_id = hold(&app.state::<Coop>().on).host.as_ref().map(|host| host.title_id.clone());
    // Pressed twice, it is starting already, and a second start would end the
    // first.
    if super::is_seated(&app) {
        return Ok(());
    }
    let step = state(&app).step;
    let title_id = title_id.filter(|title_id| super::sits_in(step, title_id, title_id)).ok_or("Your friend isn't ready yet.")?;
    crate::commands::launch_game(app, title_id).await
}

/// Joins a friend with either kind of code. After a long one, the code to
/// send back comes in `CoopState::code`.
#[tauri::command]
pub async fn coop_join(app: AppHandle, code: String) -> Result<(), String> {
    aside(move || join(&app, &code)).await
}

/// Asks the host to come back into the game this player left, without a code.
/// `coop_not_now` stops asking.
#[tauri::command]
pub async fn coop_again(app: AppHandle) -> Result<(), String> {
    if let Some(playing) = app.state::<crate::session::Session>().playing() {
        return Err(format!("Stop {} first.", playing.title));
    }
    to_friend(&app, ToFriend::Again)
}

#[tauri::command]
pub async fn coop_not_now(app: AppHandle) -> Result<(), String> {
    to_friend(&app, ToFriend::NotNow)
}

/// The friend leaves. Once they have, it ends the session for good.
#[tauri::command]
pub async fn coop_leave(app: AppHandle) -> Result<(), String> {
    aside(move || {
        leave(&app);
        Ok(())
    })
    .await
}

/// The host gives the controller to `to`. The card's own press is let go
/// first, or the friend's game would begin with it.
#[tauri::command]
pub async fn coop_turn(app: AppHandle, to: Turn) -> Result<(), String> {
    aside(move || {
        let now = state(&app);
        if now.way != Some(Way::Turns) || now.side != Some(Who::Host) || now.step != Step::Playing {
            return Err(NONE_ON.into());
        }
        crate::pads::until_let_go(&["South"]);
        let (done, passed) = channel();
        to_host(&app, ToHost::Pass(to, done))?;
        passed.recv_timeout(ANSWERS_IN).map_err(|_| NONE_ON)?;
        crate::portal_menu::close_card(&app);
        Ok(())
    })
    .await
}

/// Opens or closes the host's card over the game.
#[tauri::command]
pub async fn coop_card(app: AppHandle, open: bool) -> Result<(), String> {
    aside(move || {
        if open {
            return crate::portal_menu::open_card(&app);
        }
        crate::portal_menu::close_card(&app);
        Ok(())
    })
    .await
}

/// What the host pressed in a duel, or the offer of one. Every change of the
/// duel comes in `CoopState::duel`.
#[tauri::command]
pub async fn coop_duel(app: AppHandle, press: DuelPress) -> Result<(), String> {
    aside(move || {
        let (answer, answered) = channel();
        to_host(&app, ToHost::Duel(press, answer))?;
        answered.recv_timeout(ANSWERS_IN).map_err(|_| NONE_ON)?
    })
    .await
}

/// Puts the figures Omoio lends for the next match on the portal. Whether
/// that went well comes in `CoopState::duel` too, since it takes seconds.
#[tauri::command]
pub async fn coop_duel_put_on(app: AppHandle) -> Result<(), String> {
    aside(move || {
        let (answer, answered) = channel();
        to_host(&app, ToHost::Lend(answer))?;
        answered.recv_timeout(ANSWERS_IN).map_err(|_| NONE_ON)?
    })
    .await
}

/// The host sends the friend away.
#[tauri::command]
pub async fn coop_remove(app: AppHandle) -> Result<(), String> {
    aside(move || {
        end(&app, Why::Removed);
        Ok(())
    })
    .await
}

/// The page is up and hears from Omoio through `to_page` from now on.
#[tauri::command]
pub async fn visit_open(app: AppHandle, to_page: Channel<ToPage>) -> Result<(), String> {
    aside(move || {
        page_opened(&app, to_page);
        Ok(())
    })
    .await
}

/// The fingerprint of the certificate the page made.
#[tauri::command]
pub async fn visit_key(app: AppHandle, fingerprint: String) -> Result<(), String> {
    let print = read_print(&fingerprint).ok_or("That is no fingerprint.")?;
    let key = hold(&app.state::<Coop>().key).take();
    // Said once for each window, and nobody waits for it when the player has
    // given up meanwhile.
    if let Some(key) = key {
        let _ = key.send(print);
    }
    Ok(())
}

/// "A1:B2:…", 32 bytes, as WebRTC writes a SHA-256.
fn read_print(text: &str) -> Option<Fingerprint> {
    let bytes: Option<Vec<u8>> =
        text.split(':').map(|byte| (byte.len() == 2).then(|| u8::from_str_radix(byte, 16).ok()).flatten()).collect();
    bytes?.try_into().ok().map(Fingerprint)
}

/// The page's answer to `ToPage::Open`.
#[tauri::command]
pub async fn visit_answer(app: AppHandle, epoch: u16, ufrag: String, pass: String) -> Result<(), String> {
    to_friend(&app, ToFriend::Answer { epoch, ufrag, pass })
}

/// Something the host said on the ordered channel.
#[tauri::command]
pub async fn visit_heard(app: AppHandle, text: String) -> Result<(), String> {
    to_friend(&app, ToFriend::Word(text))
}

/// How long a press takes to show in the picture, as the page measures it.
#[tauri::command]
pub async fn visit_line(app: AppHandle, delay_ms: u32) -> Result<(), String> {
    to_friend(&app, ToFriend::Delay(delay_ms))
}

#[tauri::command]
pub async fn visit_ask_turn(app: AppHandle) -> Result<(), String> {
    to_friend(&app, ToFriend::AskTurn)
}

#[tauri::command]
pub async fn visit_give_back(app: AppHandle) -> Result<(), String> {
    to_friend(&app, ToFriend::GiveBack)
}

/// What this player has saved that the host's game takes.
#[tauri::command]
pub async fn visit_figures(app: AppHandle) -> Result<Vec<super::away::Own>, String> {
    aside(move || Ok(super::away::own(&app))).await
}

/// Puts one of those in the game, and takes one back. What came of it is said
/// over the page's channel (`ToPage::Figures`).
#[tauri::command]
pub async fn visit_put(app: AppHandle, path: String) -> Result<(), String> {
    to_friend(&app, ToFriend::Put(path.into()))
}

#[tauri::command]
pub async fn visit_off(app: AppHandle, path: String) -> Result<(), String> {
    to_friend(&app, ToFriend::Off(path.into()))
}

/// What the friend pressed in a duel. Every change of it is said over the
/// page's channel (`ToPage::Duel`).
#[tauri::command]
pub async fn visit_duel(app: AppHandle, press: DuelPress) -> Result<(), String> {
    aside(move || {
        let (answer, answered) = channel();
        to_friend(&app, ToFriend::Duel(press, answer))?;
        answered.recv_timeout(ANSWERS_IN).map_err(|_| NONE_ON)?
    })
    .await
}

/// This player's own pictures of these Skylanders, by id, where there are
/// any.
#[tauri::command]
pub async fn visit_pictures(app: AppHandle, ids: Vec<u16>) -> Result<Vec<Option<std::path::PathBuf>>, String> {
    aside(move || super::away::pictures(&app, &ids)).await
}

/// The friend leaves, or closes the window once it is over.
#[tauri::command]
pub async fn visit_leave(app: AppHandle) -> Result<(), String> {
    coop_leave(app).await
}

// The friend's side where the webview has no WebRTC (receiver_linux.rs). The
// page is src/coop/nativeLink.ts.

/// Starts it for this page, and gives its session and certificate fingerprint.
#[cfg(target_os = "linux")]
#[tauri::command]
pub async fn visit_native_start(to_page: Channel<super::receiver::Native>) -> Result<super::receiver::Started, String> {
    super::receiver::start(std::sync::Arc::new(move |said| drop(to_page.send(said))))
}

/// The same as the browser does with `ToPage::Open`.
#[cfg(target_os = "linux")]
#[tauri::command]
pub async fn visit_native_open(
    session: u64,
    port: u16,
    ufrag: String,
    pass: String,
    fingerprint: String,
    attempt: u64,
) -> Result<super::receiver::Own, String> {
    aside(move || {
        let opened = super::receiver::with(session, |friend| {
            friend.open_attempt(attempt, port, &ufrag, &pass, &fingerprint)
        });
        opened.ok_or("The window for the picture didn't start.")?
    })
    .await
}

/// Says something to the host, and whether it could.
#[cfg(target_os = "linux")]
#[tauri::command]
pub async fn visit_native_say(session: u64, text: String) -> bool {
    super::receiver::with(session, |friend| friend.say(text)).unwrap_or(false)
}

#[cfg(target_os = "linux")]
#[tauri::command]
pub async fn visit_native_pad(session: u64, pad: Vec<u8>) {
    super::receiver::with(session, |friend| friend.pad(pad));
}

/// The newest picture after number `after`, or nothing when none comes in a
/// moment (`receiver::Screen::next`).
#[cfg(target_os = "linux")]
#[tauri::command]
pub async fn visit_native_picture(session: u64, after: u32) -> Result<tauri::ipc::Response, String> {
    let screen = super::receiver::with(session, |friend| friend.screen.clone());
    aside(move || {
        let picture = screen.and_then(|screen| screen.next(after, Duration::from_millis(100)));
        Ok(tauri::ipc::Response::new(picture.map(|picture| picture.to_vec()).unwrap_or_default()))
    })
    .await
}

/// How many packets of sound have come.
#[cfg(target_os = "linux")]
#[tauri::command]
pub async fn visit_native_sound(session: u64) -> u64 {
    super::receiver::with(session, |friend| friend.counts.sound.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0)
}

#[cfg(target_os = "linux")]
#[tauri::command]
pub async fn visit_native_close(session: u64, attempt: u64) {
    super::receiver::with(session, |friend| friend.close_attempt(attempt));
}

/// The same on Linux: the X server's CLIPBOARD selection, which a Wayland
/// session's XWayland keeps in step with its own.
#[cfg(target_os = "linux")]
#[path = "clipboard_linux.rs"]
mod clipboard;

/// The text on Windows' clipboard. Read here and not by the page, which
/// WebView2 would ask the player about.
#[cfg(windows)]
mod clipboard {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    /// `CF_UNICODETEXT` ("Standard Clipboard Formats", Microsoft Learn).
    const TEXT: u32 = 13;

    /// Longer than any code with a message around it.
    const LONGEST: usize = 64 * 1024;

    pub fn text() -> Option<String> {
        // Another program may have it open for a moment.
        for _ in 0..10 {
            if unsafe { OpenClipboard(None) }.is_ok() {
                let text = unsafe { read() };
                let _ = unsafe { CloseClipboard() };
                return text;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        None
    }

    /// With the clipboard open, which keeps what it holds in place.
    unsafe fn read() -> Option<String> {
        let held = HGLOBAL(unsafe { GetClipboardData(TEXT) }.ok()?.0);
        let at = unsafe { GlobalLock(held) } as *const u16;
        if at.is_null() {
            return None;
        }
        // SAFETY: Windows keeps the block there while it is locked, and says
        // how long it is.
        let wide = unsafe { std::slice::from_raw_parts(at, (GlobalSize(held) / 2).min(LONGEST)) };
        let text = String::from_utf16_lossy(wide.split(|&unit| unit == 0).next().unwrap_or_default());
        let _ = unsafe { GlobalUnlock(held) };
        Some(text)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn a_fingerprint_is_read_as_the_page_writes_it() {
        let text = (0..32).map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(":");
        assert_eq!(read_print(&text).unwrap().0[31], 31);
        assert!(read_print(&text[3..]).is_none(), "31 bytes");
        assert!(read_print(&text.replacen("00", "+0", 1).replacen("+0", "0", 1)).is_none());
        assert!(read_print("").is_none() && read_print(&text.replace("1F", "GG")).is_none());
    }
}
