//! Controllers, and what each button does.

use crate::core::console::Console;
use crate::core::library::Library;
use super::{library_path, off_the_window};
use tauri::AppHandle;

/// The pads plugged in, so Big Picture names buttons as printed on them.
#[tauri::command]
pub async fn pads_connected() -> Result<Vec<crate::core::pad_layout::Pad>, String> {
    off_the_window(crate::pads::connected).await
}

/// The pads the controller step listens to. Asking also keeps Big Picture's
/// two buttons from opening it over the step.
#[tauri::command]
pub fn pads_to_press() -> Vec<crate::core::pad_layout::Pad> {
    crate::big_picture::any_button_asked_for();
    crate::pads::to_press()
}

#[derive(serde::Serialize)]
pub struct PlayerView {
    pub pad: crate::core::pad_layout::Pad,
    /// Whether that pad is plugged in right now.
    pub connected: bool,
    /// Every place on a pad and the input standing for it. On the keyboard,
    /// the keys and mouse inputs, separated by spaces.
    pub buttons: std::collections::BTreeMap<String, String>,
    /// How fast the mouse turns a stick, in percent.
    pub mouse: u32,
}

/// What a keyboard-and-mouse player can be given, from core/keys.rs.
#[derive(serde::Serialize)]
pub struct KeyboardView {
    /// The pad a player is given to play on the keyboard and mouse.
    pub pad: crate::core::pad_layout::Pad,
    /// Every key, by its `KeyboardEvent.code` name.
    pub keys: Vec<&'static str>,
    pub mouse_buttons: Vec<&'static str>,
    pub mouse_moves: Vec<&'static str>,
    /// Keys that can't be given, with why.
    pub refused: Vec<(&'static str, &'static str)>,
    /// The slowest and fastest the mouse can go, in percent.
    pub mouse_range: (u32, u32),
    /// What each place starts with on the keyboard, for showing Reset only
    /// when it would change something.
    pub defaults: std::collections::BTreeMap<&'static str, &'static str>,
}

/// What one console calls each place on a pad.
#[derive(serde::Serialize)]
pub struct ConsoleButtons {
    pub console: Console,
    pub name: &'static str,
    pub buttons: std::collections::BTreeMap<&'static str, &'static str>,
}

#[derive(serde::Serialize)]
pub struct ControllerView {
    /// Pads plugged in right now.
    pub connected: Vec<crate::core::pad_layout::Pad>,
    /// Players one to four, in order.
    pub players: Vec<PlayerView>,
    /// Every pad a player can be given.
    pub pads: Vec<crate::core::pad_layout::Pad>,
    /// Whether the layout has been kept. Until then the players shown are the
    /// ones pressing Play will set up.
    pub saved: bool,
    /// Whether this game has a layout of its own. For a game, false means it
    /// is using the layout for every game.
    pub own: bool,
    /// Every game with a layout of its own, by title id.
    pub own_layouts: Vec<String>,
    /// The emulator this game plays on a layout made in, in place of the
    /// players here.
    pub made_in: Option<&'static str>,
    /// Every place a layout covers.
    pub inputs: Vec<&'static str>,
    pub consoles: Vec<ConsoleButtons>,
    pub keyboard: KeyboardView,
    /// How many game controllers Windows lists while Omoio shows none, so
    /// the screen can say one is there that Omoio can't read rather than
    /// that nothing is plugged in.
    pub unread: usize,
    /// Whether a Switch 2 controller is plugged in, which Omoio can't read.
    pub switch_2: bool,
    /// The pads plugged in whose buttons Omoio may read as others.
    pub in_doubt: Vec<crate::pads::Doubt>,
    /// Whether a controller keeps leaving Windows and coming back.
    pub dropping: bool,
    /// Which players use their own Wii Remote in Wii games. Nothing while
    /// there is no emulator to use one in.
    pub own_remotes: Option<Vec<bool>>,
    /// Whether Windows has a Bluetooth radio for those remotes.
    pub bluetooth: bool,
}

/// The game controllers Windows lists that Omoio can't read, noted in
/// Omoio's log when that changes so a report says which they are.
fn unread_controllers() -> usize {
    static LOGGED: std::sync::Mutex<Option<Vec<(u16, u16)>>> = std::sync::Mutex::new(None);
    let listed = crate::pads::windows_lists();
    let mut logged = LOGGED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if logged.as_ref() != Some(&listed) {
        let ids: Vec<String> = listed.iter().map(|(vendor, product)| format!("{vendor:04x}:{product:04x}")).collect();
        crate::omoio_log::line(&format!(
            "Pads: Omoio shows none; Windows' joystick list has [{}]",
            ids.join(", ")
        ));
        *logged = Some(listed.clone());
    }
    listed.len()
}

/// `title_id` empty is the layout for every game.
#[tauri::command]
pub fn controller_view(app: AppHandle, title_id: String) -> ControllerView {
    let connected = crate::pads::connected();
    let current = crate::controllers::current(&app, &title_id, &connected);
    // Every pad a player can be given: the four XInput slots, which can be
    // chosen before anything is in them, whatever else is plugged in, and any
    // pad a player already has that is not plugged in right now.
    let unread = if connected.is_empty() { unread_controllers() } else { 0 };
    // The slot a friend's own pad has in a PS3 game is nobody else's.
    let mut pads = crate::pads::xinput_slots();
    if let Some(friends) = crate::pads::apart() {
        pads.retain(|pad| *pad != crate::pads::xinput_slot(friends));
    }
    for pad in connected.iter().chain(current.players.iter().map(|p| &p.pad)) {
        if !pads.iter().any(|known| known.device == pad.device) {
            pads.push(pad.clone());
        }
    }
    let made_in = library_path(&app).ok().and_then(|path| {
        let console = Library::load(&path).games().iter().find(|game| game.title_id == title_id)?.console;
        let backend = crate::backends::for_console(console)?;
        backend.made_layout_types(&app, &title_id).map(|_| backend.name())
    });
    ControllerView {
        players: current
            .players
            .iter()
            .map(|player| PlayerView {
                // The keyboard is always there.
                connected: player.pad.is_keyboard() || connected.iter().any(|pad| pad.device == player.pad.device),
                pad: player.pad.clone(),
                buttons: player.all_buttons(),
                mouse: player.mouse,
            })
            .collect(),
        pads,
        saved: current.saved,
        own: current.own,
        own_layouts: current.own_layouts,
        made_in,
        connected,
        unread,
        switch_2: crate::pads::has_switch_2(),
        in_doubt: crate::pads::in_doubt(),
        dropping: crate::sony_pad::keeps_going(),
        own_remotes: crate::backends::for_console(Console::Wii).and_then(|backend| backend.own_remotes(&app)),
        bluetooth: crate::pads::has_bluetooth(),
        inputs: crate::core::pad_layout::INPUTS.to_vec(),
        consoles: crate::backends::all()
            .iter()
            .map(|backend| ConsoleButtons {
                console: backend.console(),
                name: backend.console().short(),
                buttons: backend.game_button_names(&app, &title_id).into_iter().collect(),
            })
            .collect(),
        keyboard: {
            use crate::core::keys;
            KeyboardView {
                pad: crate::core::pad_layout::Pad::keyboard(),
                keys: keys::KEYS.iter().map(|(name, _)| *name).collect(),
                mouse_buttons: keys::MOUSE_BUTTONS.to_vec(),
                mouse_moves: keys::MOUSE_MOVES.to_vec(),
                refused: keys::REFUSED.to_vec(),
                mouse_range: keys::MOUSE_RANGE,
                defaults: crate::core::pad_layout::INPUTS.iter().map(|place| (*place, keys::default_input(place))).collect(),
            }
        },
    }
}

#[tauri::command]
pub fn set_up_controller(app: AppHandle, title_id: String) -> Result<(), String> {
    crate::controllers::restore_defaults(&app, &title_id)
}

/// `number` is the player, counted from 1. Not while the emulator is open,
/// which writes its own file over this as it closes.
#[tauri::command]
pub fn set_own_remote(app: AppHandle, number: usize, own: bool) -> Result<(), String> {
    const FAILED: &str = "Couldn't save the controller settings.";
    let backend = crate::backends::for_console(Console::Wii).ok_or(FAILED)?;
    let at = number.checked_sub(1).filter(|at| *at < crate::core::pad_layout::PLAYERS).ok_or(FAILED)?;
    if backend.is_running(&app) {
        return Err(format!("Close {} first. It would write over this as it closes.", backend.name()));
    }
    backend.set_own_remote(&app, at, own)
}

/// `number` is the player, counted from 1.
#[tauri::command]
pub fn save_controller(
    app: AppHandle,
    title_id: String,
    number: usize,
    pad: crate::core::pad_layout::Pad,
    buttons: std::collections::BTreeMap<String, String>,
    mouse: Option<u32>,
) -> Result<(), String> {
    crate::controllers::save_player(
        &app,
        &title_id,
        number,
        crate::core::pad_layout::Player::with_buttons(pad, buttons),
        mouse,
    )
}

/// Every game's four players, back as `controller_view` showed them.
#[tauri::command]
pub fn undo_controllers(app: AppHandle, players: Vec<crate::core::pad_layout::Player>) -> Result<(), String> {
    crate::controllers::undo(&app, players)
}

#[tauri::command]
pub fn forget_controller(app: AppHandle, title_id: String) -> Result<(), String> {
    crate::controllers::forget(&app, &title_id)
}

/// Whether Steam is open. It can take a pad for its own use, or some of its
/// buttons, so the Controller screen names it. Async, since looking through
/// every process takes a moment and a plain command would hold the window up.
#[tauri::command]
pub async fn steam_running() -> bool {
    crate::pads::has_steam(&crate::pads::processes())
}

/// What is held on a pad right now, for lighting the drawing and recording a
/// button. `None` when the pad does not answer, which is how it being
/// switched on or off shows.
#[tauri::command]
pub fn pad_input(device: String) -> Option<Vec<&'static str>> {
    crate::pads::held(&device)
}
