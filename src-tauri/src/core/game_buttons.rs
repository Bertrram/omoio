//! The buttons a player picks for one game's own actions, such as Interact
//! in Skylanders Trap Team, as shooters let them.
//!
//! A game's actions each sit on one button of its console, and a button has
//! its place on a pad (pad_layout.rs). What a player picks here is kept by
//! that place and lies on top of the layout the game would play with
//! otherwise, so the layout for every game, and one made for this game, stay
//! as they are. Each player has a choice of their own for each kind of
//! controller: a key means nothing on a pad, and an Xbox pad isn't held as a
//! PlayStation one is.
//!
//! Only what the player picked is kept. An action whose button was picked for
//! another gets that one's in return, worked out each time (`with`), so
//! everything not picked follows the settings when those change later.
//!
//! What a button looks like is named here too, for the page and for the
//! pictures painted into a game (button_symbols.rs draws them). No I/O but
//! the one file.

use super::button_symbols;
use super::keys;
use super::pad_layout::{Pad, Player, INPUTS};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// One thing a player does in a game.
#[derive(Debug, PartialEq, Serialize)]
pub struct Action {
    pub id: &'static str,
    pub name: &'static str,
    /// What the game's console calls the button.
    pub button: &'static str,
    /// Where it sits: one place, or the four ways of a stick, in the order
    /// up, left, down, right.
    pub places: &'static [&'static str],
}

/// A game whose actions Omoio knows.
#[derive(Debug, PartialEq)]
pub struct Actions {
    /// How many can play it at once.
    pub players: usize,
    pub list: &'static [Action],
    /// Buttons the game listens to that do the same as an action above, by
    /// place and by what the console calls them. They go on working, and one
    /// makes way when its button is picked for an action.
    pub beside: &'static [(&'static str, &'static str)],
}

impl Actions {
    pub fn on(&self, place: &str) -> Option<&'static Action> {
        self.list.iter().find(|action| action.places.contains(&place))
    }

    fn is_live(&self, place: &str) -> bool {
        self.on(place).is_some() || self.beside.iter().any(|(beside, _)| *beside == place)
    }

    /// That `place` has `inputs` now, or nothing when the game doesn't listen
    /// to it.
    fn moved(&self, place: &str, inputs: Vec<String>) -> Option<Moved> {
        let action = self.on(place);
        let beside = self.beside.iter().find(|(beside, _)| *beside == place).map(|(_, button)| *button);
        let button = action.map(|action| action.button).or(beside)?;
        Some(Moved { place: place.to_string(), action: action.map(|action| action.id), button, inputs })
    }
}

/// What a game's own pictures of its buttons show the next time it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonPictures {
    /// The player's buttons.
    Yours,
    /// The player's, once the emulator has come by the game's own pictures.
    FirstStart,
    /// The game's own: the emulator installed can't show others.
    OtherEmulator,
    /// The game's own: this edition has other pictures than the known ones.
    OtherEdition,
    /// The game's own: on the player's own portal the emulator has nothing
    /// that could be asked for others.
    OwnPortal,
    /// The game's own: player 1 has buttons set in the emulator for this
    /// game, and those win over Omoio's.
    SetInEmulator,
}

/// What a player picked, by place. What made way for it isn't in here.
pub type Picked = BTreeMap<String, String>;

fn is_false(value: &bool) -> bool {
    !value
}

/// What is kept for one game.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    /// Whether the game is to keep its own pictures of the buttons.
    #[serde(default, skip_serializing_if = "is_false")]
    pub own_pictures: bool,
    /// By the player's number, from 1, and the kind of controller (`Pad::family`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub players: BTreeMap<usize, BTreeMap<String, Picked>>,
}

impl Kept {
    pub fn picked(&self, number: usize, family: &str) -> Option<&Picked> {
        self.players.get(&number)?.get(family)
    }

    pub fn pick(&mut self, number: usize, family: &str, picked: Picked) {
        let player = self.players.entry(number).or_default();
        if picked.is_empty() {
            player.remove(family);
        } else {
            player.insert(family.to_string(), picked);
        }
        self.players.retain(|_, kinds| !kinds.is_empty());
    }

    /// The players with what they picked on top of their layout. A friend's
    /// pad brings the friend's own buttons, and has none here.
    pub fn on_top(&self, players: Vec<Player>) -> Vec<Player> {
        players
            .into_iter()
            .enumerate()
            .map(|(at, player)| match self.picked(at + 1, &player.pad.family) {
                Some(picked) if player.pad.omoio_slot().is_none() => with(&player, picked),
                _ => player,
            })
            .collect()
    }
}

/// Every game with something kept, by its id in the library.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AllKept(BTreeMap<String, Kept>);

impl AllKept {
    /// Empty when there is no file, and an error when it can't be opened now.
    pub fn load(path: &Path) -> std::io::Result<Self> {
        super::files::read_list(path)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        super::files::replace(path, text).map_err(|e| e.to_string())
    }

    pub fn of(&self, title_id: &str) -> Kept {
        self.0.get(title_id).cloned().unwrap_or_default()
    }

    pub fn set(&mut self, title_id: &str, kept: Kept) {
        if kept == Kept::default() {
            self.0.remove(title_id);
        } else {
            self.0.insert(title_id.to_string(), kept);
        }
    }
}

/// What is on a place, one by one. Only a keyboard has more than one: a
/// stick's way on a pad has a space in its name.
fn each(keyboard: bool, inputs: &str) -> Vec<&str> {
    match keyboard {
        true => inputs.split_whitespace().collect(),
        false => Some(inputs).filter(|input| !input.is_empty()).into_iter().collect(),
    }
}

/// The picks that mean something on this kind of controller.
fn understood(pad: &Pad, picked: &Picked) -> Picked {
    let input = |input: &str| match pad.is_keyboard() {
        true => keys::normalise(input),
        false => INPUTS.contains(&input).then(|| input.to_string()),
    };
    let known = picked.iter().filter(|(place, _)| INPUTS.contains(&place.as_str()));
    known.filter_map(|(place, picked)| Some((place.clone(), input(picked)?))).collect()
}

/// `player` with what they `picked` on top. A pick that means nothing on this
/// kind of controller leaves its place as it was.
///
/// A place whose button was picked for another gets the one that other place
/// had, so nothing is lost and no button does two things. One that would be
/// left with none, as when a place takes two keys and had one, keeps its own.
pub fn with(player: &Player, picked: &Picked) -> Player {
    let keyboard = player.pad.is_keyboard();
    let picked = understood(&player.pad, picked);
    let taken = |input: &str| picked.values().any(|picked| each(keyboard, picked).contains(&input));
    // What is there to have in the place of each button taken.
    let mut instead: BTreeMap<&str, &str> = BTreeMap::new();
    for (place, wanted) in &picked {
        let (wanted, had) = (each(keyboard, wanted), inputs(player, place));
        let given = had.iter().filter(|input| !wanted.contains(input));
        for (wanted, given) in wanted.iter().filter(|input| !had.contains(input)).zip(given) {
            instead.entry(wanted).or_insert(given);
        }
    }
    // That one may be taken too, and then it is the next in the round.
    let free = |input: &str| {
        let next = |input: &&str| instead.get(input).copied();
        std::iter::successors(next(&input), next).take(instead.len()).find(|input| !taken(input))
    };
    let mut buttons = player.buttons.clone();
    for place in INPUTS.into_iter().filter(|place| !picked.contains_key(*place)) {
        let has = inputs(player, place);
        if !has.iter().any(|input| taken(input)) {
            continue;
        }
        let mut left: Vec<&str> = Vec::new();
        for input in has {
            let input = if taken(input) { free(input) } else { Some(input) };
            left.extend(input.filter(|input| !left.contains(input)));
        }
        if !left.is_empty() {
            buttons.insert(place.to_string(), left.join(" "));
        }
    }
    buttons.extend(picked.iter().map(|(place, input)| (place.clone(), input.clone())));
    Player { mouse: player.mouse, ..Player::with_buttons(player.pad.clone(), buttons) }
}

/// What the player presses for `place`, the first being the one shown.
pub fn inputs<'a>(player: &'a Player, place: &'a str) -> Vec<&'a str> {
    each(player.pad.is_keyboard(), player.input(place))
}

/// A button that is another one after a change, besides the one changed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Moved {
    pub place: String,
    /// The action on it, or none for one of `Actions::beside`.
    pub action: Option<&'static str>,
    /// What the console calls it.
    pub button: &'static str,
    /// What the player presses for it now.
    pub inputs: Vec<String>,
}

const NOT_A_BUTTON: &str = "That can't be a button in the game. Choose another.";
const MOVES_BY_STICK: &str = "On a controller you move with the stick. You can swap the sticks in Settings, under Controllers.";

fn is_stick(place: &str) -> bool {
    place.starts_with("LS ") || place.starts_with("RS ")
}

/// What `player` can be given for `place`, for the page's list and for
/// turning down the rest.
pub fn choices(pad: &Pad, place: &str) -> Vec<&'static str> {
    if pad.is_keyboard() {
        let moves = keys::MOUSE_MOVES.iter().filter(|_| is_stick(place));
        return keys::KEYS.iter().map(|(key, _)| key).chain(&keys::MOUSE_BUTTONS).chain(moves).copied().collect();
    }
    if is_stick(place) {
        return Vec::new();
    }
    // The home button opens Omoio's own menu, or Windows'.
    INPUTS.into_iter().filter(|input| !is_stick(input) && *input != "Guide").collect()
}

/// The buttons the game listens to that differ between two layouts, but for
/// those at `places`.
fn moved(actions: &Actions, before: &Player, after: &Player, places: &[&str]) -> Vec<Moved> {
    let others = INPUTS.into_iter().filter(|other| !places.contains(other) && inputs(before, other) != inputs(after, other));
    others.filter_map(|other| actions.moved(other, inputs(after, other).into_iter().map(str::to_string).collect())).collect()
}

/// Gives `place` the button `input`, on the keyboard one key or more of which
/// the first is the one the game shows. Whatever had a button picked gets the
/// one `place` had, so nothing the player can do is lost.
///
/// `layout` is the player without what they picked for this game and
/// `picked` what they have so far. Gives back what they have now and what
/// made way.
pub fn pick(
    actions: &Actions,
    layout: &Player,
    picked: &Picked,
    place: &str,
    input: &str,
) -> Result<(Picked, Vec<Moved>), String> {
    const ONLY_THAT: &str = "Something else in the game has only that button. Give it another one first.";
    if actions.on(place).is_none() {
        return Err(NOT_A_BUTTON.to_string());
    }
    let keyboard = layout.pad.is_keyboard();
    let wanted: Vec<&str> = input.split_whitespace().collect();
    let allowed = choices(&layout.pad, place);
    if allowed.is_empty() {
        return Err(MOVES_BY_STICK.to_string());
    }
    if let Some((_, why)) = keys::REFUSED.iter().find(|(key, _)| keyboard && wanted.contains(key)) {
        return Err(why.to_string());
    }
    if wanted.is_empty() || wanted.iter().any(|input| !allowed.contains(input)) || (wanted.len() > 1 && !keyboard) {
        return Err(NOT_A_BUTTON.to_string());
    }
    let now = with(layout, picked);
    let mut next = understood(&layout.pad, picked);
    // Another one picked for this game swaps. Those that weren't are worked
    // out from the layout.
    let mut spare = inputs(&now, place).into_iter().filter(|had| !wanted.contains(had));
    for (_, other) in next.iter_mut().filter(|(other, _)| *other != place) {
        let has = each(keyboard, other).into_iter();
        let left: Vec<&str> = has.filter_map(|input| if wanted.contains(&input) { spare.next() } else { Some(input) }).collect();
        if left.is_empty() {
            return Err(ONLY_THAT.to_string());
        }
        *other = left.join(" ");
    }
    next.insert(place.to_string(), wanted.join(" "));
    next.retain(|place, input| layout.input(place) != input);
    let after = with(layout, &next);
    let has_it_too = |other: &&str| *other != place && inputs(&after, other).iter().any(|input| wanted.contains(input));
    if INPUTS.into_iter().filter(has_it_too).any(|other| actions.is_live(other)) {
        return Err(ONLY_THAT.to_string());
    }
    Ok((next, moved(actions, &now, &after, &[place])))
}

/// Puts the action at `place` back on what the player's layout has for it.
/// Whatever was given one of those buttons goes back with it, so no button
/// does two things.
pub fn put_back(actions: &Actions, layout: &Player, picked: &Picked, place: &str) -> Result<(Picked, Vec<Moved>), String> {
    let action = actions.on(place).ok_or(NOT_A_BUTTON)?;
    let keyboard = layout.pad.is_keyboard();
    let mut left = understood(&layout.pad, picked);
    let mut back: Vec<String> = action.places.iter().map(|place| place.to_string()).collect();
    while let Some(place) = back.pop() {
        left.remove(&place);
        let needed = inputs(layout, &place);
        let holds = left.iter().filter(|(_, input)| each(keyboard, input).iter().any(|input| needed.contains(input)));
        back.extend(holds.map(|(other, _)| other.clone()));
    }
    let moved = moved(actions, &with(layout, picked), &with(layout, &left), action.places);
    Ok((left, moved))
}

/// The name of the symbol (button_symbols.rs) for `input` on a controller of
/// `family`, with `prints` saying what a key prints on the keyboard in use.
pub fn symbol_name(family: &str, input: &str, prints: &dyn Fn(&str) -> Option<char>) -> String {
    if family == "keyboard" {
        return key_name(input, prints);
    }
    let way = input.split_once(' ').map(|(stick, way)| {
        let way = match way {
            "Y+" => "up",
            "Y-" => "down",
            "X-" => "left",
            _ => "right",
        };
        format!("stick-{}-{way}", if stick == "LS" { "l" } else { "r" })
    });
    if let Some(way) = way {
        return way;
    }
    let names = match (input, family) {
        ("Up" | "Down" | "Left" | "Right", _) => return format!("dpad-{}", input.to_lowercase()),
        ("Guide", _) => "small-home",
        // Xbox, PlayStation, Switch, and any other.
        ("South", _) => one_of(family, ["round-a", "shape-cross", "round-b", "dots-south"]),
        ("East", _) => one_of(family, ["round-b", "shape-circle", "round-a", "dots-east"]),
        ("West", _) => one_of(family, ["round-x", "shape-square", "round-y", "dots-west"]),
        ("North", _) => one_of(family, ["round-y", "shape-triangle", "round-x", "dots-north"]),
        ("LB", _) => one_of(family, ["bumper-lb", "bumper-l1", "bumper-l", "bumper-l1"]),
        ("RB", _) => one_of(family, ["bumper-rb", "bumper-r1", "bumper-r", "bumper-r1"]),
        ("LT", _) => one_of(family, ["trigger-lt", "trigger-l2", "trigger-zl", "trigger-l2"]),
        ("RT", _) => one_of(family, ["trigger-rt", "trigger-r2", "trigger-zr", "trigger-r2"]),
        ("LS", _) => one_of(family, ["stick-ls", "stick-l3", "stick-ls", "stick-l3"]),
        ("RS", _) => one_of(family, ["stick-rs", "stick-r3", "stick-rs", "stick-r3"]),
        ("Back", _) => one_of(family, ["small-view", "small-share", "small-minus", "small-view"]),
        ("Start", _) => one_of(family, ["small-menu", "small-options", "small-plus", "small-menu"]),
        _ => return format!("key-{input}"),
    };
    names.to_string()
}

fn one_of(family: &str, [xbox, playstation, nintendo, other]: [&'static str; 4]) -> &'static str {
    match family {
        "xbox" => xbox,
        "playstation" => playstation,
        "nintendo" => nintendo,
        _ => other,
    }
}

fn key_name(input: &str, prints: &dyn Fn(&str) -> Option<char>) -> String {
    let named = match input {
        "Space" => "key-space",
        "Enter" => "key-enter",
        "Backspace" => "key-bksp",
        "ShiftLeft" => "key-l-shift",
        "ShiftRight" => "key-r-shift",
        "CapsLock" => "key-caps",
        "Home" => "key-home",
        "End" => "key-end",
        "PageUp" => "key-pgup",
        "PageDown" => "key-pgdn",
        "Delete" => "key-del",
        "ArrowUp" => "key-arrow-up",
        "ArrowDown" => "key-arrow-down",
        "ArrowLeft" => "key-arrow-left",
        "ArrowRight" => "key-arrow-right",
        "NumpadEnter" => "key-num-enter",
        "NumpadMultiply" => "key-num-*",
        "NumpadSubtract" => "key-num--",
        "NumpadAdd" => "key-num-+",
        "NumpadDecimal" => "key-num-.",
        "NumpadDivide" => "key-num-/",
        "MouseLeft" => "mouse-left",
        "MouseRight" => "mouse-right",
        "MouseMiddle" => "mouse-middle",
        "MouseBack" => "mouse-side-1",
        "MouseForward" => "mouse-side-2",
        "WheelUp" => "mouse-wheel-up",
        "WheelDown" => "mouse-wheel-down",
        "MouseMoveLeft" => "mouse-move-left",
        "MouseMoveRight" => "mouse-move-right",
        "MouseMoveUp" => "mouse-move-up",
        "MouseMoveDown" => "mouse-move-down",
        _ => "",
    };
    if !named.is_empty() {
        return named.to_string();
    }
    if let Some(digit) = input.strip_prefix("Numpad") {
        return format!("key-num-{digit}");
    }
    let upper = |letter: char| letter.to_uppercase().next().unwrap_or(letter);
    match prints(input).map(upper).filter(|letter| button_symbols::draws(*letter)).or_else(|| us_prints(input)) {
        Some(letter) => format!("key-{letter}"),
        None => format!("key-{input}"),
    }
}

/// What a key prints on a US keyboard, for one whose own sign Omoio has no
/// drawing of, as on a Greek or Russian keyboard, where the Latin letter
/// stands beside it.
fn us_prints(input: &str) -> Option<char> {
    let letter = input.strip_prefix("Key").or_else(|| input.strip_prefix("Digit")).and_then(|rest| rest.chars().next());
    letter.or_else(|| Some(match input {
        "Minus" => '-',
        "Equal" => '=',
        "BracketLeft" => '[',
        "BracketRight" => ']',
        "Semicolon" => ';',
        "Quote" => '\'',
        "Backquote" => '`',
        "Backslash" | "IntlBackslash" => '\\',
        "Comma" => ',',
        "Period" => '.',
        "Slash" => '/',
        _ => return None,
    }))
}

/// The one symbol for a whole stick, whose four ways are on `inputs`, in the
/// order of `Action::places`: the stick itself, or four keys.
pub fn stick_symbol_name(family: &str, inputs: [&str; 4], prints: &dyn Fn(&str) -> Option<char>) -> String {
    let names = inputs.map(|input| symbol_name(family, input, prints));
    let begins = |with: &str| names.iter().all(|name| name.starts_with(with));
    match family {
        "keyboard" if begins("mouse-move-") => "mouse-move".to_string(),
        "keyboard" => {
            let caps = names.each_ref().map(|name| {
                let name = name.trim_start_matches("key-");
                name.strip_prefix("arrow-").or(Some(name).filter(|name| name.chars().count() == 1)).unwrap_or("")
            });
            button_symbols::keys_name(caps)
        }
        _ if begins("stick-l-") => "stick-l".to_string(),
        _ if begins("stick-r-") => "stick-r".to_string(),
        _ if begins("dpad-") => "dpad-all".to_string(),
        _ => names.into_iter().next().unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTIONS: Actions = Actions {
        players: 2,
        list: &[
            Action { id: "attack1", name: "Attack 1", button: "Y", places: &["West"] },
            Action { id: "attack2", name: "Attack 2 and confirm", button: "A", places: &["East"] },
            Action { id: "interact", name: "Interact", button: "ZR", places: &["RT"] },
            Action { id: "move", name: "Move", button: "Left stick", places: &["LS Y+", "LS X-", "LS Y-", "LS X+"] },
        ],
        beside: &[("LB", "L"), ("RB", "R")],
    };

    fn pad(family: &str) -> Pad {
        Pad { device: "XInput Pad #1".into(), name: "Pad".into(), handler: "XInput".into(), family: family.into() }
    }

    fn keyboard() -> Player {
        Player::on(Pad::keyboard())
    }

    fn picks(pairs: &[(&str, &str)]) -> Picked {
        pairs.iter().map(|(place, input)| (place.to_string(), input.to_string())).collect()
    }

    fn us(_: &str) -> Option<char> {
        None
    }

    #[test]
    fn a_free_button_moves_nobody() {
        let (picked, moved) = pick(&ACTIONS, &keyboard(), &Picked::new(), "RT", "KeyT").unwrap();
        assert_eq!(picked, picks(&[("RT", "KeyT")]));
        assert!(moved.is_empty());
    }

    #[test]
    fn a_button_in_use_swaps_and_keeps_the_others_beside_it() {
        // E is attack 2's, which has the middle click as well.
        let (picked, moved) = pick(&ACTIONS, &keyboard(), &Picked::new(), "RT", "KeyE").unwrap();
        assert_eq!(picked, picks(&[("RT", "KeyE")]), "only what the player picked is kept");
        assert_eq!(with(&keyboard(), &picked).input("East"), "KeyG MouseMiddle");
        assert_eq!(moved.len(), 1);
        assert_eq!((moved[0].action, moved[0].button), (Some("attack2"), "A"));
        assert_eq!(moved[0].inputs, ["KeyG", "MouseMiddle"]);
        // And back again leaves nothing kept.
        let (picked, _) = pick(&ACTIONS, &keyboard(), &picked, "RT", "KeyG").unwrap();
        assert!(picked.is_empty(), "{picked:?}");
    }

    #[test]
    fn on_a_pad_the_buttons_beside_the_actions_make_way_too() {
        let player = Player::on(pad("xbox"));
        let (picked, moved) = pick(&ACTIONS, &player, &Picked::new(), "RT", "RB").unwrap();
        assert_eq!(picked, picks(&[("RT", "RB")]));
        assert_eq!(with(&player, &picked).input("RB"), "RT");
        assert_eq!((moved[0].action, moved[0].button), (None, "R"));
        // The real d-pad has no job here, so nothing is said of it.
        let (_, moved) = pick(&ACTIONS, &player, &Picked::new(), "RT", "Up").unwrap();
        assert!(moved.is_empty());
    }

    #[test]
    fn what_cannot_be_a_button_is_turned_down() {
        for (player, place, input) in [
            (keyboard(), "RT", "Tab"),
            (keyboard(), "RT", ""),
            (keyboard(), "RT", "MouseMoveUp"),
            (keyboard(), "RT", "South"),
            (keyboard(), "Guide", "KeyT"),
            (Player::on(pad("xbox")), "RT", "KeyT"),
            (Player::on(pad("xbox")), "RT", "Guide"),
            (Player::on(pad("xbox")), "RT", "South East"),
            (Player::on(pad("xbox")), "LS Y+", "Up"),
        ] {
            assert!(pick(&ACTIONS, &player, &Picked::new(), place, input).is_err(), "{place} {input}");
        }
        assert!(pick(&ACTIONS, &keyboard(), &Picked::new(), "RT", "Tab").unwrap_err().contains("portal menu"));
        // A second key would leave attack 2 with none.
        let one = Player::with_buttons(Pad::keyboard(), picks(&[("East", "KeyE")]));
        assert!(pick(&ACTIONS, &one, &Picked::new(), "RT", "KeyG KeyE").is_err());
    }

    #[test]
    fn a_layout_from_before_stays_under_what_is_picked() {
        let before = Player::with_buttons(pad("xbox"), picks(&[("South", "East"), ("East", "South")])).with_mouse(140);
        let (picked, _) = pick(&ACTIONS, &before, &Picked::new(), "East", "North").unwrap();
        // Attack 2 was on South here.
        assert_eq!(picked, picks(&[("East", "North")]));
        let now = with(&before, &picked);
        assert_eq!(now.input("South"), "East", "jump stays where the player had put it");
        assert_eq!((now.input("East"), now.input("North")), ("North", "South"));
        assert_eq!(now.mouse, 140);
        assert_eq!(with(&before, &Picked::new()), before);
    }

    #[test]
    fn a_pick_that_undoes_the_layout_counts() {
        let before = Player::with_buttons(pad("xbox"), picks(&[("RT", "RB"), ("RB", "RT")]));
        let (picked, _) = pick(&ACTIONS, &before, &Picked::new(), "RT", "RT").unwrap();
        assert_eq!(with(&before, &picked), Player::on(pad("xbox")));
    }

    #[test]
    fn one_action_goes_back_and_takes_with_it_what_has_its_button() {
        // Three that went round: interact on E, attack 2 on F, attack 1 on G.
        let layout = Player::with_buttons(Pad::keyboard(), picks(&[("RT", "KeyG"), ("East", "KeyE"), ("West", "KeyF"), ("North", "KeyR")]));
        let round = picks(&[("RT", "KeyE"), ("East", "KeyF"), ("West", "KeyG"), ("LS Y+", "KeyT")]);
        let (left, moved) = put_back(&ACTIONS, &layout, &round, "RT").unwrap();
        assert_eq!(left, picks(&[("LS Y+", "KeyT")]));
        let back: Vec<_> = moved.iter().map(|moved| (moved.action, moved.inputs[0].as_str())).collect();
        assert_eq!(back.len(), 2);
        assert!(back.contains(&(Some("attack1"), "KeyF")) && back.contains(&(Some("attack2"), "KeyE")), "{back:?}");

        // One nobody needs goes back alone, and a stick goes back whole.
        let (left, moved) = put_back(&ACTIONS, &layout, &picks(&[("RT", "KeyT"), ("East", "KeyY")]), "RT").unwrap();
        assert_eq!((left, moved.len()), (picks(&[("East", "KeyY")]), 0));
        let arrows = picks(&[("LS Y+", "ArrowUp"), ("LS X-", "ArrowLeft"), ("RT", "KeyW")]);
        let (left, moved) = put_back(&ACTIONS, &layout, &arrows, "LS Y+").unwrap();
        assert!(left.is_empty(), "{left:?}");
        assert_eq!(moved.len(), 1, "interact had W");
        assert!(put_back(&ACTIONS, &layout, &arrows, "LB").is_err());

        // What made way goes back by taking its button from what has it.
        let (left, moved) = put_back(&ACTIONS, &keyboard(), &picks(&[("RT", "KeyE")]), "East").unwrap();
        assert!(left.is_empty());
        assert_eq!((moved.len(), moved[0].action), (1, Some("interact")));
    }

    #[test]
    fn what_made_way_follows_the_settings_when_those_change_later() {
        let xbox = |pairs: &[(&str, &str)]| Player::with_buttons(pad("xbox"), picks(pairs));
        let (picked, _) = pick(&ACTIONS, &xbox(&[]), &Picked::new(), "RT", "South").unwrap();
        assert_eq!(with(&xbox(&[]), &picked).input("South"), "RT");
        // A and B swapped under Settings, Controllers.
        let now = with(&xbox(&[("South", "East"), ("East", "South")]), &picked);
        assert_eq!((now.input("RT"), now.input("South"), now.input("East")), ("South", "East", "RT"));

        let (picked, _) = pick(&ACTIONS, &keyboard(), &Picked::new(), "RT", "KeyE").unwrap();
        let later = Player::with_buttons(Pad::keyboard(), picks(&[("East", "KeyC"), ("South", "KeyG"), ("RT", "Space")]));
        let now = with(&later, &picked);
        assert_eq!((now.input("RT"), now.input("East"), now.input("South")), ("KeyE", "KeyC", "KeyG"));
    }

    #[test]
    fn picks_that_go_round_swap_and_a_free_button_lets_the_settings_back_in() {
        let (picked, _) = pick(&ACTIONS, &keyboard(), &Picked::new(), "RT", "KeyE").unwrap();
        // Attack 1 takes it from interact, which was picked too.
        let (round, moved) = pick(&ACTIONS, &keyboard(), &picked, "West", "KeyE").unwrap();
        assert_eq!(round, picks(&[("West", "KeyE"), ("RT", "MouseLeft")]));
        assert_eq!(moved.iter().map(|moved| moved.action).collect::<Vec<_>>(), [Some("interact")], "attack 2 stays where it was");
        let (free, moved) = pick(&ACTIONS, &keyboard(), &picked, "RT", "KeyT").unwrap();
        assert_eq!(free, picks(&[("RT", "KeyT")]));
        assert_eq!((moved[0].action, moved[0].inputs[0].as_str()), (Some("attack2"), "KeyE"));
    }

    /// Whatever is picked, and however the settings change between, every
    /// action has a button of its own and a pick stays where it was put.
    #[test]
    fn no_button_ever_does_two_things() {
        let mut seed = 7u64;
        let mut roll = |below: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % below
        };
        let live = ["West", "East", "RT", "LB", "RB"];
        for family in ["xbox", "keyboard"] {
            let on = if family == "keyboard" { Pad::keyboard() } else { pad(family) };
            let own = Player::on(on.clone());
            let buttons = ["South", "East", "West", "North", "LB", "RB", "LT", "RT", "LS", "RS"];
            let keys: Vec<String> = buttons.iter().map(|place| inputs(&own, place)[0].to_string()).collect();
            let mut settings = keys.clone();
            let mut picked = Picked::new();
            for turn in 0..4000 {
                let layout = Player::with_buttons(on.clone(), buttons.iter().map(|place| place.to_string()).zip(settings.clone()).collect());
                let (place, input) = (live[roll(3)], &keys[roll(keys.len())]);
                match roll(4) {
                    0 => settings.swap(roll(keys.len()), roll(keys.len())),
                    1 => picked = put_back(&ACTIONS, &layout, &picked, place).unwrap().0,
                    _ => {
                        picked = pick(&ACTIONS, &layout, &picked, place, input).unwrap().0;
                        assert_eq!(with(&layout, &picked).input(place), input, "{family} {turn}");
                    }
                }
                let now = with(&layout, &picked);
                let mut all: Vec<&str> = buttons.iter().map(|place| now.input(place)).collect();
                all.sort_unstable();
                all.dedup();
                assert_eq!(all.len(), buttons.len(), "{family} {turn}: {picked:?} on {:?}", layout.buttons);
                assert!(picked.iter().all(|(place, input)| now.input(place) == input), "{family} {turn}");
            }
        }
    }

    #[test]
    fn what_was_not_picked_follows_the_layout_when_that_changes_later() {
        let (picked, _) = pick(&ACTIONS, &Player::on(pad("xbox")), &Picked::new(), "RT", "LS").unwrap();
        let later = Player::with_buttons(pad("xbox"), picks(&[("West", "North"), ("North", "West")]));
        let now = with(&later, &picked);
        assert_eq!((now.input("RT"), now.input("West"), now.input("North")), ("LS", "North", "West"));
    }

    #[test]
    fn each_player_and_kind_of_controller_has_its_own() {
        let dir = std::env::temp_dir().join(format!("omoio-game-buttons-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("game-buttons.json");
        assert_eq!(AllKept::load(&file).unwrap(), AllKept::default());
        let mut all = AllKept::default();
        let mut kept = all.of("GAME");
        kept.pick(1, "keyboard", picks(&[("RT", "KeyT")]));
        kept.pick(1, "xbox", picks(&[("RT", "RB")]));
        kept.pick(2, "xbox", picks(&[("RT", "North")]));
        all.set("GAME", kept.clone());
        all.save(&file).unwrap();
        let read = AllKept::load(&file).unwrap();
        assert_eq!(read.of("GAME"), kept);
        assert_eq!(read.of("OTHER"), Kept::default());

        let players = kept.on_top(vec![keyboard(), Player::on(pad("xbox")), Player::on(pad("xbox")), Player::on(Pad::omoio(1))]);
        assert_eq!(players[0].input("RT"), "KeyT");
        assert_eq!(players[1].input("RT"), "North");
        assert_eq!(players[2], Player::on(pad("xbox")));

        // Nothing is left behind once the last of it is taken back.
        kept.pick(1, "keyboard", Picked::new());
        kept.pick(1, "xbox", Picked::new());
        kept.pick(2, "xbox", Picked::new());
        all.set("GAME", kept);
        all.save(&file).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_changed_by_hand_never_binds_nonsense() {
        let odd = picks(&[("RT", "Nonsense"), ("Nonsense", "KeyT"), ("East", "KeyT Insert")]);
        assert_eq!(with(&keyboard(), &odd), keyboard());
        assert_eq!(with(&Player::on(pad("xbox")), &odd), Player::on(pad("xbox")));
    }

    #[test]
    fn every_input_has_a_sign_of_its_own() {
        let on_keys = choices(&Pad::keyboard(), "LS Y+");
        assert_eq!(on_keys.len(), keys::KEYS.len() + keys::MOUSE_BUTTONS.len() + keys::MOUSE_MOVES.len());
        for family in ["keyboard", "xbox", "playstation", "nintendo", "generic"] {
            let inputs = if family == "keyboard" { on_keys.clone() } else { INPUTS.to_vec() };
            let mut seen: Vec<(Vec<u8>, &str)> = Vec::new();
            for input in inputs {
                let name = symbol_name(family, input, &us);
                // Two keys print a backslash on a US keyboard.
                if input == "IntlBackslash" {
                    continue;
                }
                let drawn = button_symbols::symbol(&name, true).raster(48, 48);
                let pixels: Vec<u8> = drawn.colour.into_iter().flatten().chain(drawn.covered).collect();
                assert!(seen.iter().all(|(other, _)| *other != pixels), "{family} {input} looks like another");
                seen.push((pixels, input));
            }
        }
    }

    #[test]
    fn a_key_is_called_what_it_prints() {
        let danish = |key: &str| (key == "Semicolon").then_some('æ');
        assert_eq!(symbol_name("keyboard", "Semicolon", &danish), "key-Æ");
        assert_eq!(symbol_name("keyboard", "KeyZ", &danish), "key-Z");
        let russian = |_: &str| Some('я');
        assert_eq!(symbol_name("keyboard", "KeyZ", &russian), "key-Z", "the Latin letter beside it");
        assert_eq!(symbol_name("keyboard", "Numpad5", &us), "key-num-5");
    }

    #[test]
    fn a_stick_is_one_sign() {
        let wasd = ["KeyW", "KeyA", "KeyS", "KeyD"];
        assert_eq!(stick_symbol_name("keyboard", wasd, &us), button_symbols::keys_name(["W", "A", "S", "D"]));
        let arrows = ["ArrowUp", "ArrowLeft", "ArrowDown", "ArrowRight"];
        assert_eq!(stick_symbol_name("keyboard", arrows, &us), button_symbols::keys_name(["up", "left", "down", "right"]));
        let left = ["LS Y+", "LS X-", "LS Y-", "LS X+"];
        assert_eq!(stick_symbol_name("xbox", left, &us), "stick-l");
        assert_eq!(stick_symbol_name("xbox", ["Up", "Left", "Down", "Right"], &us), "dpad-all");
        let moves = ["MouseMoveUp", "MouseMoveLeft", "MouseMoveDown", "MouseMoveRight"];
        assert_eq!(stick_symbol_name("keyboard", moves, &us), "mouse-move");
    }
}
