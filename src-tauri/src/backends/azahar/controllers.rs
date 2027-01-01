//! Omoio's button layout as Azahar's `[Controls]`, for the one player a 3DS
//! has.
//!
//! Azahar keeps each button and stick as a line of `name:value` pairs
//! (`ParamPackage`, src/common/param_package.cpp, Azahar 2127.1.1, read 22
//! December 2026), in a list of profiles of which the first is used. A place
//! left out or empty gets Azahar's own key for it, so one that is meant to do
//! nothing is written `[empty]`.
//!
//! A pad is read through SDL's game controllers, which give every pad the
//! same buttons, and `maptype:all` has any pad plugged in play
//! (`GetSDLGameControllerByGUID`, input_common/sdl/sdl_impl.cpp). So no pad
//! has to be named, and one plugged in during the game plays too.
//!
//! The keyboard is read by Qt's key codes, which for a key that types
//! something is the character it types on the keyboard layout Windows has
//! now (backends/rpcs3/keyboard.rs, which explains it, and
//! `GRenderWindow::keyPressEvent`, bootmanager.cpp).

use crate::backends::rpcs3::keyboard::{self, Layout};
use crate::core::keys;
use crate::core::pad_layout::{Pad, Player};
use crate::switch_pro::JOY_CON_PAIR_NAME;

/// Each of the console's buttons, as Azahar names it (`NativeButton::mapping`,
/// common/settings.h), with the place that plays it. The 3DS's face buttons
/// sit as on every Nintendo pad, A to the right. HOME and the power button
/// have none: Azahar has no menu of its own to open with them.
const BUTTONS: [(&str, Option<&str>); 18] = [
    ("button_a", Some("East")),
    ("button_b", Some("South")),
    ("button_x", Some("North")),
    ("button_y", Some("West")),
    ("button_up", Some("Up")),
    ("button_down", Some("Down")),
    ("button_left", Some("Left")),
    ("button_right", Some("Right")),
    ("button_l", Some("LB")),
    ("button_r", Some("RB")),
    ("button_start", Some("Start")),
    ("button_select", Some("Back")),
    ("button_debug", None),
    ("button_gpio14", None),
    ("button_zl", Some("LT")),
    ("button_zr", Some("RT")),
    ("button_home", None),
    ("button_power", None),
];

/// The two sticks, with the places of each way they go: up, down, left and
/// right.
const STICKS: [(&str, [&str; 4]); 2] =
    [("circle_pad", ["LS Y+", "LS Y-", "LS X-", "LS X+"]), ("c_stick", ["RS Y+", "RS Y-", "RS X-", "RS X+"])];

const EMPTY: &str = "[empty]";

/// What the 3DS calls each place, for the Controller screen.
pub const NAMES: [(&str, &str); 22] = [
    ("East", "A"),
    ("South", "B"),
    ("North", "X"),
    ("West", "Y"),
    ("LB", "L"),
    ("RB", "R"),
    ("LT", "ZL"),
    ("RT", "ZR"),
    ("Up", "D-pad up"),
    ("Down", "D-pad down"),
    ("Left", "D-pad left"),
    ("Right", "D-pad right"),
    ("Start", "Start"),
    ("Back", "Select"),
    ("LS Y+", "Circle Pad up"),
    ("LS Y-", "Circle Pad down"),
    ("LS X-", "Circle Pad left"),
    ("LS X+", "Circle Pad right"),
    ("RS Y+", "C Stick up"),
    ("RS Y-", "C Stick down"),
    ("RS X-", "C Stick left"),
    ("RS X+", "C Stick right"),
];

/// SDL's number for a pad's button (`SDL_GameControllerButton`,
/// SDL_gamecontroller.h, SDL 2), by where it sits.
///
/// Two Joy-Cons' face buttons go by their letters instead (`by_label`), A on
/// the right being SDL's A: SDL 2.32.10, which Azahar builds, does so unless
/// told otherwise (`RemapButton`, SDL_hidapi_switch.c), and Azahar doesn't
/// (`nintendo_to_3ds_mapping`, sdl_impl.cpp, read 1 January 2027).
fn sdl_button(input: &str, by_label: bool) -> Option<u8> {
    const ORDER: [&str; 15] = [
        "South", "East", "West", "North", "Back", "Guide", "Start", "LS", "RS", "LB", "RB", "Up", "Down", "Left", "Right",
    ];
    let input = match input {
        "South" if by_label => "East",
        "East" if by_label => "South",
        "West" if by_label => "North",
        "North" if by_label => "West",
        _ => input,
    };
    ORDER.iter().position(|name| *name == input).map(|at| at as u8)
}

/// SDL's number for the axis an input moves, and whether it moves it up from
/// the middle (`SDL_GameControllerAxis`). A stick pushed up goes down.
fn sdl_axis(input: &str) -> Option<(u8, bool)> {
    Some(match input {
        "LS X-" => (0, false),
        "LS X+" => (0, true),
        "LS Y+" => (1, false),
        "LS Y-" => (1, true),
        "RS X-" => (2, false),
        "RS X+" => (2, true),
        "RS Y+" => (3, false),
        "RS Y-" => (3, true),
        "LT" => (4, true),
        "RT" => (5, true),
        _ => return None,
    })
}

fn pad_button(input: &str, by_label: bool) -> Option<String> {
    if let Some(button) = sdl_button(input, by_label) {
        return Some(format!("engine:sdl,api:controller,maptype:all,button:{button}"));
    }
    let (axis, up) = sdl_axis(input)?;
    let (direction, threshold) = if up { ("+", "0.5") } else { ("-", "-0.5") };
    Some(format!("engine:sdl,api:controller,maptype:all,axis:{axis},direction:{direction},threshold:{threshold}"))
}

/// Qt's codes for the keys that type no character of their own, the numeric
/// keypad's as they are with Num Lock on (`Qt::Key`, qnamespace.h, Qt 6).
const KEY_CODES: [(&str, u32); 31] = [
    ("Space", 0x20),
    ("Backspace", 0x0100_0003),
    ("Enter", 0x0100_0004),
    ("NumpadEnter", 0x0100_0005),
    ("Delete", 0x0100_0007),
    ("Home", 0x0100_0010),
    ("End", 0x0100_0011),
    ("ArrowLeft", 0x0100_0012),
    ("ArrowUp", 0x0100_0013),
    ("ArrowRight", 0x0100_0014),
    ("ArrowDown", 0x0100_0015),
    ("PageUp", 0x0100_0016),
    ("PageDown", 0x0100_0017),
    ("ShiftLeft", 0x0100_0020),
    ("ShiftRight", 0x0100_0020),
    ("CapsLock", 0x0100_0024),
    ("Numpad0", 0x30),
    ("Numpad1", 0x31),
    ("Numpad2", 0x32),
    ("Numpad3", 0x33),
    ("Numpad4", 0x34),
    ("Numpad5", 0x35),
    ("Numpad6", 0x36),
    ("Numpad7", 0x37),
    ("Numpad8", 0x38),
    ("Numpad9", 0x39),
    ("NumpadMultiply", 0x2A),
    ("NumpadAdd", 0x2B),
    ("NumpadSubtract", 0x2D),
    ("NumpadDecimal", 0x2E),
    ("NumpadDivide", 0x2F),
];

fn key_code(key: &str, layout: &Layout) -> Option<u32> {
    if let Some((_, code)) = KEY_CODES.iter().find(|(name, _)| *name == key) {
        return Some(*code);
    }
    let (_, typed) = layout(keys::scan_code(key)?)?;
    (typed > ' ' && typed != '\u{7f}').then(|| u32::from(keyboard::upper(typed)))
}

/// What plays one place. Azahar takes one key for a button, so the first of
/// the player's that it can read is the one, and it reads no mouse button or
/// movement: a click on the game is a touch of the lower screen.
fn button(player: &Player, place: &str, layout: &Layout) -> Option<String> {
    if player.pad.is_none() {
        None
    } else if player.pad.is_keyboard() {
        player.keys(place).find_map(|key| key_code(key, layout)).map(|code| format!("engine:keyboard,code:{code}"))
    } else {
        pad_button(player.input(place), player.pad.name == JOY_CON_PAIR_NAME)
    }
}

/// One line inside another, as `ParamPackage` keeps the marks between its
/// pairs apart.
fn nested(line: &str) -> String {
    line.replace('$', "$2").replace(':', "$0").replace(',', "$1")
}

fn stick(player: &Player, places: [&str; 4], layout: &Layout) -> Option<String> {
    if !player.pad.is_none() && !player.pad.is_keyboard() {
        // A whole stick, which goes as far as it is pushed.
        for (_, own) in STICKS {
            if places.map(|place| player.input(place)) == own {
                let (x, _) = sdl_axis(own[2])?;
                return Some(format!(
                    "engine:sdl,api:controller,maptype:all,axis_x:{x},axis_y:{},deadzone:0.1",
                    x + 1
                ));
            }
        }
    }
    let ways: Vec<String> = ["up", "down", "left", "right"]
        .iter()
        .zip(places)
        .filter_map(|(way, place)| Some(format!("{way}:{}", nested(&button(player, place, layout)?))))
        .collect();
    (!ways.is_empty()).then(|| format!("engine:analog_from_button,{}", ways.join(",")))
}

/// Azahar's `[Controls]` for the first of `players`.
pub fn values(players: &[Player], layout: &Layout) -> Vec<(&'static str, String, String)> {
    let nobody = Player::on(Pad::none());
    let player = players.first().unwrap_or(&nobody);
    let line = |played: Option<String>| format!("\"{}\"", played.as_deref().unwrap_or(EMPTY));
    let mut values = vec![
        ("Controls", "profile".to_string(), "0".to_string()),
        // Without it Azahar takes the list for empty and plays its own keys.
        ("Controls", "profiles\\size".to_string(), "1".to_string()),
        // When a game asks for text, a keyboard on the screen that the pad
        // moves over. A keyboard player types into Azahar's plain box, where
        // Enter says OK (`QtKeyboard::Execute`, applets/swkbd.cpp).
        ("UI", "useOnScreenSoftwareKeyboard".to_string(), (!player.pad.is_none() && !player.pad.is_keyboard()).to_string()),
    ];
    let mut add = |name: &str, value: String| values.push(("Controls", format!("profiles\\1\\{name}"), value));
    add("name", "Omoio".to_string());
    for (name, place) in BUTTONS {
        add(name, line(place.and_then(|place| button(player, place, layout))));
    }
    for (name, places) in STICKS {
        add(name, line(stick(player, places, layout)));
    }
    values
}

/// Why nobody could play, worded for the person about to press Play.
pub fn missing_first_player(players: &[Player]) -> Option<String> {
    players.first().is_some_and(|first| first.pad.is_none()).then(|| {
        "Player 1 has no controller, so the game won't answer anyone. Choose one for player 1 in Settings, under Controllers."
            .to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::pad_layout::INPUTS;
    use std::collections::BTreeMap;

    fn xbox() -> Pad {
        Pad {
            device: "XInput Pad #1".to_string(),
            name: "Xbox".to_string(),
            handler: "XInput".to_string(),
            family: "xbox".to_string(),
        }
    }

    fn written(player: Player, name: &str) -> String {
        let key = format!("profiles\\1\\{name}");
        let values = values(&[player], &keyboard::us);
        values.into_iter().find(|(_, found, _)| *found == key).unwrap().2
    }

    fn with(pad: Pad, buttons: &[(&str, &str)]) -> Player {
        Player::with_buttons(
            pad,
            buttons.iter().map(|(place, input)| (place.to_string(), input.to_string())).collect::<BTreeMap<_, _>>(),
        )
    }

    #[test]
    fn a_pad_plays_by_where_its_buttons_sit() {
        let pad = |rest: &str| format!("\"engine:sdl,api:controller,maptype:all,{rest}\"");
        for (name, rest) in [
            ("button_a", "button:1"),
            ("button_b", "button:0"),
            ("button_x", "button:3"),
            ("button_y", "button:2"),
            ("button_select", "button:4"),
            ("button_zl", "axis:4,direction:+,threshold:0.5"),
            ("circle_pad", "axis_x:0,axis_y:1,deadzone:0.1"),
            ("c_stick", "axis_x:2,axis_y:3,deadzone:0.1"),
        ] {
            assert_eq!(written(Player::on(xbox()), name), pad(rest), "{name}");
        }
        assert_eq!(written(Player::on(xbox()), "button_home"), "\"[empty]\"");
    }

    #[test]
    fn two_joy_cons_play_by_their_letters() {
        let pair = || Pad { name: JOY_CON_PAIR_NAME.to_string(), handler: "SDL".to_string(), ..xbox() };
        for (name, button) in [("button_a", 0), ("button_b", 1), ("button_x", 2), ("button_y", 3), ("button_select", 4)] {
            assert!(written(Player::on(pair()), name).ends_with(&format!(",button:{button}\"")), "{name}");
        }
    }

    #[test]
    fn a_players_own_buttons_are_followed() {
        let player = || {
            with(xbox(), &[("East", "RB"), ("LB", "LS Y+"), ("LS Y+", "RS Y+"), ("LS Y-", "RS Y-"), ("LS X-", "RS X-"), ("LS X+", "RS X+"), ("RS Y+", "Up")])
        };
        assert!(written(player(), "button_a").contains("button:10"));
        assert!(written(player(), "button_l").contains("axis:1,direction:-,threshold:-0.5"));
        assert!(written(player(), "circle_pad").contains("axis_x:2,axis_y:3"), "one stick for the other");
        let mixed = written(player(), "c_stick");
        assert!(mixed.starts_with("\"engine:analog_from_button,up:engine$0sdl$1api$0controller$1maptype$0all$1button$011,down:"), "{mixed}");
    }

    #[test]
    fn the_keyboard_plays_by_the_first_key_azahar_can_read() {
        let key = |name: &str| written(Player::on(Pad::keyboard()), name);
        assert_eq!(key("button_b"), "\"engine:keyboard,code:32\"");
        assert_eq!(key("button_y"), "\"engine:keyboard,code:74\"", "J, after the mouse button it can't read");
        assert_eq!(key("button_start"), format!("\"engine:keyboard,code:{}\"", 0x0100_0004));
        assert_eq!(
            key("circle_pad"),
            "\"engine:analog_from_button,up:engine$0keyboard$1code$087,down:engine$0keyboard$1code$083,\
             left:engine$0keyboard$1code$065,right:engine$0keyboard$1code$068\""
        );
        assert_eq!(key("c_stick"), "\"[empty]\"", "the mouse moves nothing in Azahar");
        // A Danish keyboard has Æ where a US one has a semicolon.
        let danish = |scan: u16| if scan == 0x27 { Some((0xC0, 'æ')) } else { None };
        assert_eq!(key_code("Semicolon", &danish), Some(0xC6));
    }

    #[test]
    fn every_key_a_player_can_be_given_has_a_code() {
        for (name, _) in keys::KEYS {
            assert!(key_code(name, &keyboard::us).is_some(), "{name}");
        }
    }

    #[test]
    fn every_input_a_pad_has_can_play_a_button() {
        for input in INPUTS {
            assert!(pad_button(input, false).is_some(), "{input}");
        }
    }

    #[test]
    fn azahar_is_told_there_is_a_layout_to_read() {
        let all = values(&[Player::on(xbox())], &keyboard::us);
        assert!(all.iter().any(|(_, key, value)| key == "profiles\\size" && value == "1"));
    }

    #[test]
    fn a_pad_player_gets_a_keyboard_on_the_screen() {
        for (pad, wanted) in [(xbox(), "true"), (Pad::keyboard(), "false")] {
            let all = values(&[Player::on(pad)], &keyboard::us);
            let found = all.iter().find(|(section, key, _)| (*section, key.as_str()) == ("UI", "useOnScreenSoftwareKeyboard"));
            assert_eq!(found.unwrap().2, wanted);
        }
    }

    #[test]
    fn nobody_playing_leaves_every_place_empty() {
        let all = values(&[Player::on(Pad::none())], &keyboard::us);
        assert!(all.iter().skip(4).all(|(_, _, value)| value == "\"[empty]\""));
        assert!(missing_first_player(&[Player::on(Pad::none())]).is_some());
        assert_eq!(missing_first_player(&[Player::on(xbox())]), None);
        assert_eq!(missing_first_player(&[Player::on(Pad::keyboard())]), None);
    }
}
