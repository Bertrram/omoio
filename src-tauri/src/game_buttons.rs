//! The player's own buttons for one game's actions: kept in
//! game-buttons.json, put on top of the layout as the game starts, and shown
//! on the game's page. What they are lives in core/game_buttons.rs, and which
//! games have them with each emulator (`EmulatorBackend::game_actions`).

use crate::core::button_symbols;
use crate::core::game_buttons::{
    choices, inputs, pick, put_back, stick_symbol_name, symbol_name, with, Action, Actions, AllKept, ButtonPictures, Kept, Moved, Picked,
};
use crate::core::keys;
use crate::core::pad_layout::{self, Pad, Player};
use crate::core::settings::Settings;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use tauri::{AppHandle, Manager};
#[cfg(windows)]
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

/// What player `number` presses for the menu over the game, as whole SVG
/// files: the chosen button as it looks on their controller, or both keys for
/// a player on the keyboard. The button works on any controller, so without
/// one of their own it is drawn as on the first plugged in.
pub fn menu_signs(app: &AppHandle, title_id: &str, number: usize) -> Vec<String> {
    let connected = crate::pads::connected();
    let players = crate::controllers::about_to_play(app, title_id);
    let own = number.checked_sub(1).and_then(|at| players.into_iter().nth(at)).map(|player| player.pad);
    let pad = own
        .filter(|pad| pad.is_keyboard() || connected.iter().any(|each| each.device == pad.device))
        .or_else(|| connected.first().cloned())
        .unwrap_or_else(Pad::keyboard);
    signs_of_menu(&shown_as(app, &pad), &crate::portal_menu::button(app))
}

fn signs_of_menu(family: &str, button: &str) -> Vec<String> {
    let names = if family == "keyboard" {
        vec!["key-Tab".to_string(), "key-Insert".to_string()]
    } else {
        vec![symbol_name(family, button, &prints)]
    };
    names.iter().map(|name| button_symbols::symbol(name, false).svg()).collect()
}

/// What a key prints on the keyboard Windows has now, an accent key's accent
/// included. `MapVirtualKeyEx` marks those with its highest bit
/// (MAPVK_VK_TO_CHAR, "MapVirtualKeyExW function", Microsoft Learn).
pub fn prints(key: &str) -> Option<char> {
    printed(keys::scan_code(key)?).filter(|printed| !printed.is_control() && *printed != ' ')
}

#[cfg(windows)]
fn printed(scan: u16) -> Option<char> {
    let printed = unsafe {
        let layout = Some(GetKeyboardLayout(0));
        MapVirtualKeyExW(MapVirtualKeyExW(u32::from(scan), MAPVK_VSC_TO_VK_EX, layout), MAPVK_VK_TO_CHAR, layout)
    };
    char::from_u32(printed & 0x7FFF_FFFF)
}

/// X11 gives the small letter, where a key has the large one on it. ß has no
/// large one of a single letter and stays.
#[cfg(not(windows))]
fn printed(scan: u16) -> Option<char> {
    let typed = crate::linux::x11::typed(scan)?;
    let mut large = typed.to_uppercase();
    Some(large.next().filter(|_| large.next().is_none()).unwrap_or(typed))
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
    /// Whether this game has another button for it than the player's layout:
    /// one picked, or the one it got when its own was picked for another.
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
    /// The game is set to the player's own portal.
    Portal,
    /// Player 1's buttons are set in the emulator for this game, so the ones
    /// here don't count.
    SetThere,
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
        // First, as it is the only one where the buttons don't work either.
        ButtonPictures::SetInEmulator => (false, Some(Why::SetThere)),
        _ if !wanted => (false, Some(Why::Off)),
        _ if !has_controller => (false, Some(Why::NoController)),
        ButtonPictures::OtherEmulator => (false, Some(Why::Emulator)),
        ButtonPictures::OtherEdition => (false, Some(Why::Edition)),
        ButtonPictures::OwnPortal => (false, Some(Why::Portal)),
        ButtonPictures::FirstStart => (true, Some(Why::FirstStart)),
        ButtonPictures::Yours => (true, None),
    };
    Pictures { on: wanted, yours, why }
}

#[derive(Debug, Serialize)]
pub struct GameButtons {
    /// The player shown, from 1.
    player: usize,
    /// The numbers of everyone who would play now.
    players: Vec<usize>,
    /// The controller these buttons are for.
    pad: Pad,
    /// One of each kind there is to look at, `pad` among them.
    devices: Vec<Pad>,
    /// The controller this player would start with.
    plays_with: Pad,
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
    /// The numbers of everyone who would play now.
    players: Vec<usize>,
    /// Whether player 1, whose buttons the game shows, has a controller.
    first: bool,
    devices: Vec<Pad>,
    plays_with: Pad,
    /// The player on their layout alone, on the controller asked for.
    layout: Player,
    kept: Kept,
}

/// One of each kind of controller, since what is picked is kept by kind: the
/// keyboard, the player's own, and what else is plugged in.
fn kinds(own: &Pad, plugged_in: Vec<Pad>) -> Vec<Pad> {
    let mut kinds = vec![Pad::keyboard()];
    for pad in [own.clone()].into_iter().filter(|pad| !pad.is_none()).chain(plugged_in) {
        if !kinds.iter().any(|known| known.family == pad.family) {
            kinds.push(pad);
        }
    }
    kinds
}

/// Player `at` as they would be if they were given `pad` on the Controllers
/// page, where another player's buttons can come with it.
fn given(mut players: Vec<Player>, at: usize, pad: Pad) -> Player {
    let buttons = players[at].all_buttons();
    pad_layout::give(&mut players, at, Player::with_buttons(pad, buttons));
    players.swap_remove(at)
}

impl Found {
    /// `device` is which of the player's controllers to look at, or none for
    /// the one they would start with.
    fn of(app: &AppHandle, title_id: &str, number: usize, device: Option<&str>) -> Result<Option<Found>, String> {
        let (backend, game) = crate::commands::game_and_emulator(app, title_id)?;
        let Some(actions) = backend.game_actions(app, &game) else {
            return Ok(None);
        };
        let players = crate::controllers::without_picked(app, title_id);
        let at = number.checked_sub(1).filter(|at| *at < players.len()).ok_or(NO_CONTROLLER)?;
        let next = backend.button_pictures(app, &game).unwrap_or(ButtonPictures::OtherEmulator);
        let connected = crate::pads::connected();
        let is_in = |pad: &Pad| pad.is_keyboard() || connected.iter().any(|each| each.device == pad.device);
        let playing = |(at, player): (usize, &Player)| (at == 0 || is_in(&player.pad)).then_some(at + 1);
        let numbers = players.iter().enumerate().take(actions.players).filter_map(playing).collect();
        let first = players.first().is_some_and(|first| !first.pad.is_none());
        let plays_with = players[at].pad.clone();
        let devices = kinds(&plays_with, crate::pads::seatable(&crate::pads::awake(&connected)));
        let asked = devices.iter().find(|pad| Some(pad.device.as_str()) == device).or(devices.first().filter(|_| plays_with.is_none()));
        let layout = match asked.filter(|pad| pad.device != plays_with.device) {
            Some(pad) => given(players, at, pad.clone()),
            None => players[at].clone(),
        };
        let kept = load(app)?.of(title_id);
        Ok(Some(Found { actions, next, players: numbers, first, devices, plays_with, layout, kept }))
    }

    fn picked(&self, number: usize) -> Picked {
        self.kept.picked(number, &self.layout.pad.family).cloned().unwrap_or_default()
    }

    fn undo(&self, number: usize) -> Undo {
        Undo { player: number, family: self.layout.pad.family.clone(), picked: self.picked(number) }
    }
}

fn places(action: &Action, layout: &Player, now: &Player, picked: &Picked, family: &str) -> Vec<PlaceView> {
    let of = |place: &&'static str| {
        let inputs: Vec<String> = inputs(now, place).into_iter().map(str::to_string).collect();
        let signs = inputs.iter().map(|input| Sign::of(symbol_name(family, input, &prints))).collect();
        let changed = picked.contains_key(*place) || now.input(place) != layout.input(place);
        PlaceView { place, inputs, signs, changed }
    };
    action.places.iter().map(of).collect()
}

fn action_view(action: &'static Action, layout: &Player, picked: &Picked, family: &str) -> ActionView {
    let now = &with(layout, picked);
    let at = places(action, layout, now, picked, family);
    let firsts: Vec<&str> = at.iter().filter_map(|place| Some(place.inputs.first()?.as_str())).collect();
    let sign = match firsts[..] {
        [one] if at.len() == 1 => Some(symbol_name(family, one, &prints)),
        [up, left, down, right] => Some(stick_symbol_name(family, [up, left, down, right], &prints)),
        _ => None,
    };
    ActionView { action, sign: sign.map(Sign::of), fixed: choices(&now.pad, action.places[0]).is_empty(), at }
}

fn view(app: &AppHandle, title_id: &str, number: usize, found: Found) -> GameButtons {
    let picked = found.picked(number);
    let now = with(&found.layout, &picked);
    let family = shown_as(app, &now.pad);
    GameButtons {
        player: number,
        players: found.players,
        actions: found.actions.list.iter().map(|action| action_view(action, &found.layout, &picked, &family)).collect(),
        changed: !picked.is_empty(),
        choices: choices(&now.pad, "South")
            .into_iter()
            .map(|input| Choice { input, sign: Sign::of(symbol_name(&family, input, &prints)) })
            .collect(),
        refused: if now.pad.is_keyboard() { keys::REFUSED.to_vec() } else { Vec::new() },
        pictures: pictures(!found.kept.own_pictures, found.first, found.next),
        running: crate::commands::playing_game(app.clone()).is_some_and(|playing| playing.title_id == title_id),
        pad: now.pad,
        devices: found.devices,
        plays_with: found.plays_with,
        shown_as: family,
    }
}

fn viewed(app: &AppHandle, title_id: &str, number: usize, device: Option<&str>) -> Result<GameButtons, String> {
    let found = Found::of(app, title_id, number, device)?.ok_or(NO_ACTIONS)?;
    Ok(view(app, title_id, number, found))
}

/// Keeps what `make` makes of what this player has picked.
fn repick(
    app: &AppHandle,
    title_id: &str,
    number: usize,
    device: Option<&str>,
    make: impl FnOnce(&Found, &Picked) -> Result<(Picked, Vec<Moved>), String>,
) -> Result<Changed, String> {
    let found = Found::of(app, title_id, number, device)?.ok_or(NO_ACTIONS)?;
    let undo = found.undo(number);
    let (picked, moved) = make(&found, &undo.picked)?;
    change(app, title_id, |kept| kept.pick(number, &undo.family, picked))?;
    Ok(Changed { buttons: viewed(app, title_id, number, device)?, moved, undo })
}

/// A game's actions with the buttons player `number`, from 1, has for them,
/// or nothing for a game whose actions Omoio doesn't know. `device` is which
/// of their controllers, or none for the one they would start with.
#[tauri::command(async)]
pub fn game_buttons(app: AppHandle, title_id: String, number: usize, device: Option<String>) -> Result<Option<GameButtons>, String> {
    Ok(Found::of(&app, &title_id, number, device.as_deref())?.map(|found| view(&app, &title_id, number, found)))
}

/// Gives the action at `place` the button `input`. One already in use swaps.
#[tauri::command(async)]
pub fn set_game_button(
    app: AppHandle,
    title_id: String,
    number: usize,
    device: Option<String>,
    place: String,
    input: String,
) -> Result<Changed, String> {
    repick(&app, &title_id, number, device.as_deref(), |found, picked| pick(found.actions, &found.layout, picked, &place, &input))
}

/// Puts the action at `place` back on the player's own layout.
#[tauri::command(async)]
pub fn reset_game_button(app: AppHandle, title_id: String, number: usize, device: Option<String>, place: String) -> Result<Changed, String> {
    repick(&app, &title_id, number, device.as_deref(), |found, picked| put_back(found.actions, &found.layout, picked, &place))
}

/// Takes away everything this player picked for this game on that controller,
/// so they are back on their own layout.
#[tauri::command(async)]
pub fn reset_game_buttons(app: AppHandle, title_id: String, number: usize, device: Option<String>) -> Result<Changed, String> {
    repick(&app, &title_id, number, device.as_deref(), |_, _| Ok((Picked::new(), Vec::new())))
}

/// Puts back what a change gave as its `undo`.
#[tauri::command(async)]
pub fn undo_game_buttons(app: AppHandle, title_id: String, device: Option<String>, undo: Undo) -> Result<GameButtons, String> {
    if !(1..=pad_layout::PLAYERS).contains(&undo.player) {
        return Err(NO_CONTROLLER.to_string());
    }
    let number = undo.player;
    change(&app, &title_id, |kept| kept.pick(number, &undo.family, undo.picked))?;
    viewed(&app, &title_id, number, device.as_deref())
}

/// "Show my buttons in the game", for this game.
#[tauri::command(async)]
pub fn show_game_buttons(app: AppHandle, title_id: String, number: usize, device: Option<String>, on: bool) -> Result<GameButtons, String> {
    change(&app, &title_id, |kept| kept.own_pictures = !on)?;
    viewed(&app, &title_id, number, device.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn the_menus_button_is_drawn_as_on_the_players_controller() {
        let sign = |name| button_symbols::symbol(name, false).svg();
        assert_eq!(signs_of_menu("xbox", "North"), [sign("round-y")]);
        assert_eq!(signs_of_menu("playstation", "North"), [sign("shape-triangle")]);
        assert_eq!(signs_of_menu("generic", "Guide"), [sign("small-home")]);
        // No key is the menu's button, whatever is chosen for a controller.
        let keys = signs_of_menu("keyboard", "North");
        assert_eq!(keys, [sign("key-Tab"), sign("key-Insert")]);
        assert_ne!(keys[0], keys[1]);
    }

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
        assert_eq!(says(true, true, ButtonPictures::OwnPortal), (false, Some(Why::Portal)));
        assert_eq!(says(false, true, ButtonPictures::SetInEmulator), (false, Some(Why::SetThere)));
        assert_eq!(says(false, true, ButtonPictures::Yours), (false, Some(Why::Off)));
        assert_eq!(says(true, false, ButtonPictures::Yours), (false, Some(Why::NoController)));
    }

    #[test]
    fn a_controller_looked_at_has_the_buttons_it_would_be_given_with() {
        let xbox = crate::pads::xinput_slot(0);
        let keys = Player::with_buttons(Pad::keyboard(), BTreeMap::from([("RT".to_string(), "KeyT".to_string())]));
        let swapped = Player::with_buttons(xbox.clone(), BTreeMap::from([("South".to_string(), "East".to_string())]));
        // Player 2's pad comes with player 2's buttons, and a pad nobody has
        // comes as it is.
        assert_eq!(given(vec![keys.clone(), swapped.clone()], 0, xbox.clone()).input("South"), "East");
        assert_eq!(given(vec![keys.clone()], 0, xbox.clone()), Player::on(xbox.clone()));
        assert_eq!(given(vec![swapped, keys], 0, Pad::keyboard()).input("RT"), "KeyT");

        let other = crate::pads::xinput_slot(1);
        let listed = kinds(&Pad::keyboard(), vec![xbox.clone(), other.clone()]);
        assert_eq!(listed, [Pad::keyboard(), xbox.clone()], "two of a kind are one");
        assert_eq!(kinds(&other, vec![xbox]), [Pad::keyboard(), other], "the player's own before another of its kind");
        assert_eq!(kinds(&Pad::none(), Vec::new()), [Pad::keyboard()]);
    }

    #[test]
    fn an_actions_view_has_what_the_page_needs() {
        static MOVE: Action = Action { id: "move", name: "Move", button: "Left stick", places: &["LS Y+", "LS X-", "LS Y-", "LS X+"] };
        static USE: Action = Action { id: "interact", name: "Interact", button: "ZR", places: &["RT"] };
        let keyboard = Player::on(Pad::keyboard());
        let picked: Picked = BTreeMap::from([("RT".to_string(), "Space".to_string())]);
        let view = serde_json::to_value(action_view(&USE, &keyboard, &picked, "keyboard")).unwrap();
        assert_eq!(view["id"], "interact");
        assert_eq!(view["button"], "ZR");
        assert_eq!(view["fixed"], false);
        assert_eq!(view["at"][0]["inputs"][0], "Space");
        assert_eq!(view["at"][0]["changed"], true);
        assert_eq!(view["sign"]["name"], "key-space");
        assert!(view["sign"]["svg"].as_str().unwrap().starts_with("<svg"));

        // Attack 2 made way for interact: another button than in the settings.
        static ATTACK: Action = Action { id: "attack2", name: "Attack 2", button: "A", places: &["East"] };
        let taken: Picked = BTreeMap::from([("RT".to_string(), "KeyE".to_string())]);
        let view = serde_json::to_value(action_view(&ATTACK, &keyboard, &taken, "keyboard")).unwrap();
        assert_eq!((&view["at"][0]["inputs"][0], &view["at"][0]["changed"]), (&"KeyG".into(), &true.into()));
        let view = serde_json::to_value(action_view(&ATTACK, &keyboard, &picked, "keyboard")).unwrap();
        assert_eq!(view["at"][0]["changed"], false);

        let pad = Player::on(crate::pads::xinput_slot(0));
        let view = serde_json::to_value(action_view(&MOVE, &pad, &Picked::new(), "xbox")).unwrap();
        assert_eq!(view["fixed"], true);
        assert_eq!(view["at"].as_array().unwrap().len(), 4);
        assert_eq!(view["sign"]["name"], "stick-l");
    }
}
