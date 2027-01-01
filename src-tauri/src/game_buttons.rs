//! The player's own buttons for one game's actions: kept in
//! game-buttons.json, put on top of the layout as the game starts, and shown
//! on the game's page. What they are lives in core/game_buttons.rs, and which
//! games have them with each emulator (`EmulatorBackend::game_actions`).

use crate::core::button_symbols;
use crate::core::game_buttons::{
    choices, inputs, pick, stick_symbol_name, symbol_name, with, Action, Actions, AllKept, ButtonPictures, Kept, Moved, Picked,
};
use crate::core::keys;
use crate::core::pad_layout::{Pad, Player};
use crate::core::settings::Settings;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use tauri::{AppHandle, Manager};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, MapVirtualKeyExW, MAPVK_VK_TO_CHAR, MAPVK_VSC_TO_VK_EX,
};

const COULDNT_READ: &str = "Omoio couldn't open your buttons for this game. Try again.";
const COULDNT_SAVE: &str = "Couldn't save your buttons for this game.";
const NO_ACTIONS: &str = "Omoio doesn't know this game's buttons.";
const NO_CONTROLLER: &str = "This player has no controller. Choose one in Settings, under Controllers.";

fn path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().data_dir().map_err(|e| e.to_string())?.join("Omoio").join("game-buttons.json"))
}

fn load(app: &AppHandle) -> Result<AllKept, String> {
    AllKept::load(&path(app)?).map_err(|_| COULDNT_READ.to_string())
}

/// Held from reading the file to writing it, so two changes at once are both
/// kept.
static CHANGING: Mutex<()> = Mutex::new(());

fn change(app: &AppHandle, title_id: &str, change: impl FnOnce(&mut Kept)) -> Result<(), String> {
    let _turn = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut all = load(app)?;
    let mut kept = all.of(title_id);
    change(&mut kept);
    all.set(title_id, kept);
    all.save(&path(app)?).map_err(|_| COULDNT_SAVE.to_string())
}

/// The players of the game about to start with what they picked for it on top
/// of their layout. Never kept with the layout. When the file can't be read
/// they play on their layout, and the log says so.
pub fn on_top(app: &AppHandle, title_id: &str, players: Vec<Player>) -> Vec<Player> {
    if title_id.is_empty() {
        return players;
    }
    match load(app) {
        Ok(all) => all.of(title_id).on_top(players),
        Err(why) => {
            crate::omoio_log::line(&format!("The buttons picked for {title_id} aren't used: {why}"));
            players
        }
    }
}

/// Player 1 as the game is played, and the kind of controller their buttons
/// are shown as.
pub struct Shown {
    pub player: Player,
    pub family: String,
}

/// Whose buttons the running game is to show, or `None` when it keeps its own
/// pictures.
pub fn shown_in_game(app: &AppHandle, title_id: &str) -> Option<Shown> {
    if load(app).ok()?.of(title_id).own_pictures {
        return None;
    }
    let player = crate::controllers::about_to_play(app, title_id).into_iter().next().filter(|first| !first.pad.is_none())?;
    let family = shown_as(app, &player.pad);
    Some(Shown { player, family })
}

/// The kind of controller a pad's buttons are drawn as: the one chosen under
/// "Buttons shown as", else its own. A keyboard is always one.
fn shown_as(app: &AppHandle, pad: &Pad) -> String {
    let chosen = crate::commands::settings_path(app).ok().and_then(|file| Settings::load(&file).buttons_shown_as);
    chosen.filter(|_| !pad.is_keyboard()).unwrap_or_else(|| pad.family.clone())
}

/// What a key prints on the keyboard Windows has now, an accent key's accent
/// included. `MapVirtualKeyEx` marks those with its highest bit
/// (MAPVK_VK_TO_CHAR, "MapVirtualKeyExW function", Microsoft Learn).
pub fn prints(key: &str) -> Option<char> {
    let scan = keys::scan_code(key)?;
    let printed = unsafe {
        let layout = Some(GetKeyboardLayout(0));
        MapVirtualKeyExW(MapVirtualKeyExW(u32::from(scan), MAPVK_VSC_TO_VK_EX, layout), MAPVK_VK_TO_CHAR, layout)
    };
    char::from_u32(printed & 0x7FFF_FFFF).filter(|printed| !printed.is_control() && *printed != ' ')
}

/// A symbol as the page shows it: the same drawing as in the game.
#[derive(Debug, Serialize)]
pub struct Sign {
    name: String,
    /// A whole SVG file, 64 high.
    svg: String,
}

impl Sign {
    fn of(name: String) -> Sign {
        Sign { svg: button_symbols::symbol(&name, false).svg(), name }
    }
}

#[derive(Debug, Serialize)]
pub struct PlaceView {
    place: &'static str,
    /// What the player presses for it, the first being what the game shows.
    inputs: Vec<String>,
    signs: Vec<Sign>,
    /// Whether it was picked for this game.
    changed: bool,
}

#[derive(Debug, Serialize)]
pub struct ActionView {
    #[serde(flatten)]
    action: &'static Action,
    at: Vec<PlaceView>,
    /// The one sign the game shows for it. None while nothing is on it.
    sign: Option<Sign>,
    /// Whether it can be changed here.
    fixed: bool,
}

#[derive(Debug, Serialize)]
pub struct Choice {
    input: &'static str,
    sign: Sign,
}

/// Why the game will show its own pictures of the buttons, or what there is
/// to say when it shows the player's.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// The player switched them off.
    Off,
    /// The emulator installed can't show others.
    Emulator,
    /// This edition has other pictures than the ones Omoio knows.
    Edition,
    /// Player 1 has no controller.
    NoController,
    /// Not seen yet: the game's own are there until they have been saved.
    FirstStart,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Pictures {
    /// Whether the player wants their buttons in the game.
    on: bool,
    /// Whether the game shows them the next time it starts.
    yours: bool,
    why: Option<Why>,
}

fn pictures(wanted: bool, has_controller: bool, next: ButtonPictures) -> Pictures {
    let (yours, why) = match next {
        _ if !wanted => (false, Some(Why::Off)),
        _ if !has_controller => (false, Some(Why::NoController)),
        ButtonPictures::OtherEmulator => (false, Some(Why::Emulator)),
        ButtonPictures::OtherEdition => (false, Some(Why::Edition)),
        ButtonPictures::FirstStart => (true, Some(Why::FirstStart)),
        ButtonPictures::Yours => (true, None),
    };
    Pictures { on: wanted, yours, why }
}

#[derive(Debug, Serialize)]
pub struct GameButtons {
    /// The player shown, from 1.
    player: usize,
    pad: Pad,
    /// The kind of controller the signs are drawn as.
    shown_as: String,
    actions: Vec<ActionView>,
    /// Whether anything was picked for this game by this player on this kind
    /// of controller.
    changed: bool,
    /// Everything a button can be changed to on this controller.
    choices: Vec<Choice>,
    /// Keys that can't be picked, each with why.
    refused: Vec<(&'static str, &'static str)>,
    pictures: Pictures,
    /// Whether the game runs, and so goes on with the buttons it started with.
    running: bool,
}

/// What puts a change back, handed out with it and given back whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Undo {
    player: usize,
    family: String,
    picked: Picked,
}

#[derive(Debug, Serialize)]
pub struct Changed {
    buttons: GameButtons,
    /// The buttons that made way.
    moved: Vec<Moved>,
    undo: Undo,
}

struct Found {
    actions: &'static Actions,
    next: ButtonPictures,
    /// The player on their layout alone.
    layout: Player,
    kept: Kept,
}

impl Found {
    fn of(app: &AppHandle, title_id: &str, number: usize) -> Result<Option<Found>, String> {
        let (backend, game) = crate::commands::game_and_emulator(app, title_id)?;
        let Some(actions) = backend.game_actions(app, &game) else {
            return Ok(None);
        };
        let players = crate::controllers::without_picked(app, title_id);
        let layout = number.checked_sub(1).and_then(|at| players.into_iter().nth(at)).ok_or(NO_CONTROLLER)?;
        let next = backend.button_pictures(app, &game).unwrap_or(ButtonPictures::OtherEmulator);
        Ok(Some(Found { actions, next, layout, kept: load(app)?.of(title_id) }))
    }

    fn picked(&self, number: usize) -> Picked {
        self.kept.picked(number, &self.layout.pad.family).cloned().unwrap_or_default()
    }

    fn undo(&self, number: usize) -> Undo {
        Undo { player: number, family: self.layout.pad.family.clone(), picked: self.picked(number) }
    }
}

fn places(action: &Action, now: &Player, picked: &Picked, family: &str) -> Vec<PlaceView> {
    let of = |place: &&'static str| {
        let inputs: Vec<String> = inputs(now, place).into_iter().map(str::to_string).collect();
        let signs = inputs.iter().map(|input| Sign::of(symbol_name(family, input, &prints))).collect();
        PlaceView { place, inputs, signs, changed: picked.contains_key(*place) }
    };
    action.places.iter().map(of).collect()
}

fn action_view(action: &'static Action, now: &Player, picked: &Picked, family: &str) -> ActionView {
    let at = places(action, now, picked, family);
    let firsts: Vec<&str> = at.iter().filter_map(|place| Some(place.inputs.first()?.as_str())).collect();
    let sign = match firsts[..] {
        [one] if at.len() == 1 => Some(symbol_name(family, one, &prints)),
        [up, left, down, right] => Some(stick_symbol_name(family, [up, left, down, right], &prints)),
        _ => None,
    };
    ActionView { action, sign: sign.map(Sign::of), fixed: choices(&now.pad, action.places[0]).is_empty(), at }
}

fn view(app: &AppHandle, title_id: &str, number: usize, found: &Found) -> GameButtons {
    let picked = found.picked(number);
    let now = with(&found.layout, &picked);
    let family = shown_as(app, &now.pad);
    let first = match number {
        1 => Some(now.pad.clone()),
        _ => crate::controllers::without_picked(app, title_id).into_iter().next().map(|first| first.pad),
    };
    let none = now.pad.is_none();
    GameButtons {
        player: number,
        actions: found.actions.list.iter().map(|action| action_view(action, &now, &picked, &family)).collect(),
        changed: !picked.is_empty(),
        choices: if none { Vec::new() } else { choices(&now.pad, "South") }
            .into_iter()
            .map(|input| Choice { input, sign: Sign::of(symbol_name(&family, input, &prints)) })
            .collect(),
        refused: if now.pad.is_keyboard() { keys::REFUSED.to_vec() } else { Vec::new() },
        pictures: pictures(!found.kept.own_pictures, first.is_some_and(|pad| !pad.is_none()), found.next),
        running: crate::commands::playing_game(app.clone()).is_some_and(|playing| playing.title_id == title_id),
        pad: now.pad,
        shown_as: family,
    }
}

fn viewed(app: &AppHandle, title_id: &str, number: usize) -> Result<GameButtons, String> {
    let found = Found::of(app, title_id, number)?.ok_or(NO_ACTIONS)?;
    Ok(view(app, title_id, number, &found))
}

/// A game's actions with the buttons player `number`, from 1, has for them,
/// or nothing for a game whose actions Omoio doesn't know.
#[tauri::command(async)]
pub fn game_buttons(app: AppHandle, title_id: String, number: usize) -> Result<Option<GameButtons>, String> {
    Ok(Found::of(&app, &title_id, number)?.map(|found| view(&app, &title_id, number, &found)))
}

/// Gives the action at `place` the button `input`. One already in use swaps.
#[tauri::command(async)]
pub fn set_game_button(app: AppHandle, title_id: String, number: usize, place: String, input: String) -> Result<Changed, String> {
    let found = Found::of(&app, &title_id, number)?.ok_or(NO_ACTIONS)?;
    if found.layout.pad.is_none() {
        return Err(NO_CONTROLLER.to_string());
    }
    let undo = found.undo(number);
    let (picked, moved) = pick(found.actions, &found.layout, &undo.picked, &place, &input)?;
    change(&app, &title_id, |kept| kept.pick(number, &undo.family, picked))?;
    Ok(Changed { buttons: viewed(&app, &title_id, number)?, moved, undo })
}

/// Takes away everything this player picked for this game on the controller
/// they have now, so they are back on their own layout.
#[tauri::command(async)]
pub fn reset_game_buttons(app: AppHandle, title_id: String, number: usize) -> Result<Changed, String> {
    let undo = Found::of(&app, &title_id, number)?.ok_or(NO_ACTIONS)?.undo(number);
    change(&app, &title_id, |kept| kept.pick(number, &undo.family, Picked::new()))?;
    Ok(Changed { buttons: viewed(&app, &title_id, number)?, moved: Vec::new(), undo })
}

/// Puts back what a change gave as its `undo`.
#[tauri::command(async)]
pub fn undo_game_buttons(app: AppHandle, title_id: String, undo: Undo) -> Result<GameButtons, String> {
    if !(1..=crate::core::pad_layout::PLAYERS).contains(&undo.player) {
        return Err(NO_CONTROLLER.to_string());
    }
    let number = undo.player;
    change(&app, &title_id, |kept| kept.pick(number, &undo.family, undo.picked))?;
    viewed(&app, &title_id, number)
}

/// "Show my buttons in the game", for this game.
#[tauri::command(async)]
pub fn show_game_buttons(app: AppHandle, title_id: String, number: usize, on: bool) -> Result<GameButtons, String> {
    change(&app, &title_id, |kept| kept.own_pictures = !on)?;
    viewed(&app, &title_id, number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn the_page_says_what_the_game_will_show() {
        let says = |wanted, controller, next| {
            let pictures = pictures(wanted, controller, next);
            (pictures.yours, pictures.why)
        };
        assert_eq!(says(true, true, ButtonPictures::Yours), (true, None));
        assert_eq!(says(true, true, ButtonPictures::FirstStart), (true, Some(Why::FirstStart)));
        assert_eq!(says(true, true, ButtonPictures::OtherEmulator), (false, Some(Why::Emulator)));
        assert_eq!(says(true, true, ButtonPictures::OtherEdition), (false, Some(Why::Edition)));
        assert_eq!(says(false, true, ButtonPictures::Yours), (false, Some(Why::Off)));
        assert_eq!(says(true, false, ButtonPictures::Yours), (false, Some(Why::NoController)));
    }

    #[test]
    fn an_actions_view_has_what_the_page_needs() {
        static MOVE: Action = Action { id: "move", name: "Move", button: "Left stick", places: &["LS Y+", "LS X-", "LS Y-", "LS X+"] };
        static USE: Action = Action { id: "interact", name: "Interact", button: "ZR", places: &["RT"] };
        let keyboard = Player::on(Pad::keyboard());
        let picked: Picked = BTreeMap::from([("RT".to_string(), "Space".to_string())]);
        let view = serde_json::to_value(action_view(&USE, &with(&keyboard, &picked), &picked, "keyboard")).unwrap();
        assert_eq!(view["id"], "interact");
        assert_eq!(view["button"], "ZR");
        assert_eq!(view["fixed"], false);
        assert_eq!(view["at"][0]["inputs"][0], "Space");
        assert_eq!(view["at"][0]["changed"], true);
        assert_eq!(view["sign"]["name"], "key-space");
        assert!(view["sign"]["svg"].as_str().unwrap().starts_with("<svg"));

        let pad = Player::on(crate::pads::xinput_slot(0));
        let view = serde_json::to_value(action_view(&MOVE, &pad, &Picked::new(), "xbox")).unwrap();
        assert_eq!(view["fixed"], true);
        assert_eq!(view["at"].as_array().unwrap().len(), 4);
        assert_eq!(view["sign"]["name"], "stick-l");
    }
}
