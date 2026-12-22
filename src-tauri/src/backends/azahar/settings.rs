//! What Omoio sets in Azahar's settings, `user/config/qt-config.ini`.
//!
//! Azahar keeps them as Qt writes an INI file: `[Section]` lines, then
//! `key=value` lines, with a space in a key written `%20`. Beside each value
//! it keeps `key\default`, and a value is read only when that says false
//! (`QtConfig::ReadSetting`, src/citra_qt/configuration/config.cpp, Azahar
//! 2127.1.1, read 22 December 2026). Qt takes the spaces Dolphin's files have
//! around the `=`, so the two share one reader and writer (dolphin/ini.rs).
//! Azahar writes the whole file as a game starts and as it closes, so it is
//! changed only while Azahar isn't running.

use crate::backends::dolphin::ini;
use std::path::{Path, PathBuf};

/// The key that pauses Azahar, pressed only by Omoio (window.rs). F24 is on
/// no ordinary keyboard.
const PAUSE: &str = "Continue\\Pause%20Emulation";

/// Azahar's own keys that would get in the way of a game in Omoio's window:
/// each closes the game, leaves the full screen, opens one of Azahar's
/// windows or changes how the game runs, and some are keys a player may have
/// chosen as buttons. F9, which swaps the two screens, and F10, which changes
/// how they are laid out, stay (`default_hotkeys`, config.cpp).
const OFF: [&str; 29] = [
    "Audio%20Mute\\Unmute",
    "Capture%20Screenshot",
    "Configure",
    "Configure%20Current%20Application",
    "Decrease%203D%20Factor",
    "Decrease%20Speed%20Limit",
    "Exit%20Azahar",
    "Exit%20Fullscreen",
    "Fullscreen",
    "Increase%203D%20Factor",
    "Increase%20Speed%20Limit",
    "Load%20Amiibo",
    "Load%20File",
    "Load%20from%20Newest%20Non-Quicksave%20Slot",
    "Multiplayer%20Browse%20Public%20Rooms",
    "Multiplayer%20Create%20Room",
    "Multiplayer%20Direct%20Connect%20to%20Room",
    "Multiplayer%20Leave%20Room",
    "Multiplayer%20Show%20Current%20Room",
    "Remove%20Amiibo",
    "Restart%20Emulation",
    "Rotate%20Screens%20Upright",
    "Save%20to%20Oldest%20Non-Quicksave%20Slot",
    "Stop%20Emulation",
    "Toggle%203D",
    "Toggle%20Custom%20Textures",
    "Toggle%20Filter%20Bar",
    "Toggle%20Per-Application%20Speed",
    "Toggle%20Status%20Bar",
];

/// What every game starts with.
///
/// Azahar can pause by itself while another window is in front, but in this
/// release it never carries on again: `OnAppFocusStateChanged` waits for the
/// emulation thread to have stopped, which `OnPauseGame` doesn't do
/// (citra_qt.cpp lines 1067 to 1084 and 2786; seen on 22 December 2026). So
/// that is off, and Omoio pauses the game itself.
///
/// F10 goes through Azahar's layouts without the one that puts the lower
/// screen in a window of its own, 4, which has no place in Omoio's.
const EVERY_START: [(&str, &str, &str); 7] = [
    ("Miscellaneous", "check_for_update_on_start", "false"),
    ("UI", "enable_discord_presence", "false"),
    ("UI", "confirmClose", "false"),
    ("UI", "pauseWhenInBackground", "false"),
    ("UI", "singleWindowMode", "true"),
    ("UI", "firstStart", "false"),
    ("Layout", "layouts_to_cycle", "0, 1, 2, 3, 5, 6"),
];

pub fn path(user: &Path) -> PathBuf {
    user.join("config").join("qt-config.ini")
}

/// Sets each value in `values` as (section, key, value), with the mark that
/// has Azahar read it.
pub fn set(user: &Path, values: &[(&str, String, String)]) -> std::io::Result<()> {
    let marks: Vec<String> = values.iter().map(|(_, key, _)| format!("{key}\\default")).collect();
    let lines: Vec<(&str, &str, &str)> = values
        .iter()
        .zip(&marks)
        .flat_map(|((section, key, value), mark)| {
            [(*section, mark.as_str(), "false"), (*section, key.as_str(), value.as_str())]
        })
        .collect();
    ini::update(&path(user), &lines)
}

pub fn prepare(user: &Path) -> std::io::Result<()> {
    let shortcut = |name: &str| format!("Shortcuts\\Main%20Window\\{name}\\KeySeq");
    let mut values: Vec<(&str, String, String)> =
        EVERY_START.iter().map(|(section, key, value)| (*section, key.to_string(), value.to_string())).collect();
    values.push(("UI", shortcut(PAUSE), "F24".to_string()));
    values.extend(OFF.iter().map(|name| ("UI", shortcut(name), String::new())));
    if ini::get(&ini::read(&path(user))?, "Layout", "layout_option").as_deref() == Some("4") {
        values.push(("Layout", "layout_option".to_string(), "2".to_string()));
    }
    set(user, &values)
}

/// The 3DS's upper screen is 400 by 240 and its lower one 320 by 240.
const UPPER: (u32, u32) = (400, 240);
const LOWER_WIDTH: u32 = 320;

/// How many times larger than the lower screen the upper one is drawn, in
/// tenths. Side by side at 2.5 they are 1320 by 600, which fills a wide
/// screen from edge to edge with the lower one still large enough to read.
const LARGER: u32 = 25;

/// The scale that draws the upper screen at the size it has on this display,
/// and whether the graphics card has the memory for it, by the steps Omoio
/// uses for Dolphin's picture.
fn scale_for(width: u32, height: u32, graphics_memory: u64) -> (u32, bool) {
    const GB: u64 = 1 << 30;
    // Both ways of fitting the layout in the display, the smaller of which
    // is the one drawn.
    let by_width = (width * LARGER).div_ceil(UPPER.0 * LARGER + LOWER_WIDTH * 10);
    let fits = by_width.min(height.div_ceil(UPPER.1)).max(1);
    let cap = match graphics_memory {
        m if m < 3 * GB => 2,
        m if m < 6 * GB => 3,
        m if m < 10 * GB => 4,
        _ => u32::MAX,
    };
    (fits.min(cap), fits <= cap)
}

/// Lays the two screens out for a wide display and sizes the picture, once.
/// `resolution_factor` 0 has Azahar follow its window's size, so the picture
/// is sharp in Omoio's window and on the full screen alike; a card with too
/// little memory for that gets a fixed scale. A scale the user chose stays,
/// and so does a layout.
pub fn size_picture(user: &Path, width: u32, height: u32, graphics_memory: u64) -> std::io::Result<Option<u32>> {
    let text = ini::read(&path(user))?;
    let chosen = |section: &str, key: &str| {
        ini::get(&text, section, &format!("{key}\\default")).is_some_and(|mark| mark == "false")
    };
    let mut values = Vec::new();
    if !chosen("Layout", "layout_option") {
        values.extend([
            // The upper screen large, the lower one beside it, at the bottom.
            ("Layout", "layout_option".to_string(), "2".to_string()),
            ("Layout", "large_screen_proportion".to_string(), format!("{}.{}", LARGER / 10, LARGER % 10)),
            ("Layout", "small_screen_position".to_string(), "2".to_string()),
        ]);
    }
    let mut scale = None;
    if !chosen("Renderer", "resolution_factor") {
        let (best, whole) = scale_for(width, height, graphics_memory);
        values.push(("Renderer", "resolution_factor".to_string(), if whole { 0 } else { best }.to_string()));
        scale = Some(best);
    }
    set(user, &values)?;
    Ok(scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1 << 30;

    struct User(PathBuf);

    impl User {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("omoio-azahar-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("config")).unwrap();
            Self(dir)
        }

        fn get(&self, section: &str, key: &str) -> Option<String> {
            ini::get(&std::fs::read_to_string(path(&self.0)).unwrap(), section, key)
        }
    }

    impl Drop for User {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_value_is_marked_so_azahar_reads_it_and_the_rest_stays() {
        let user = User::new("prepare");
        std::fs::write(
            path(&user.0),
            "[UI]\r\nconfirmClose\\default=true\r\nconfirmClose=true\r\ntheme=dark\r\n[Audio]\r\nvolume=0.5\r\n",
        )
        .unwrap();
        prepare(&user.0).unwrap();
        assert_eq!(user.get("UI", "confirmClose").as_deref(), Some("false"));
        assert_eq!(user.get("UI", "confirmClose\\default").as_deref(), Some("false"));
        assert_eq!(user.get("UI", "theme").as_deref(), Some("dark"));
        assert_eq!(user.get("Audio", "volume").as_deref(), Some("0.5"));
        let key = |name: &str| user.get("UI", &format!("Shortcuts\\Main%20Window\\{name}\\KeySeq"));
        assert_eq!(key("Continue\\Pause%20Emulation").as_deref(), Some("F24"));
        assert_eq!(key("Exit%20Fullscreen").as_deref(), Some(""));
        assert_eq!(key("Swap%20Screens"), None, "Azahar's own key stays");
        assert_eq!(user.get("Layout", "layout_option"), None, "sized by the display, or the user's own");
        let before = std::fs::read(path(&user.0)).unwrap();
        prepare(&user.0).unwrap();
        assert_eq!(std::fs::read(path(&user.0)).unwrap(), before, "nothing piles up");
        set(&user.0, &[("Layout", "layout_option".to_string(), "4".to_string())]).unwrap();
        prepare(&user.0).unwrap();
        assert_eq!(user.get("Layout", "layout_option").as_deref(), Some("2"), "no window for the lower screen alone");
    }

    #[test]
    fn the_picture_follows_the_window_unless_the_card_is_small() {
        assert_eq!(scale_for(1920, 1080, 16 * GB), (4, true));
        assert_eq!(scale_for(3840, 2160, 16 * GB), (8, true));
        assert_eq!(scale_for(3840, 2160, 4 * GB), (3, false));
        assert_eq!(scale_for(1280, 720, 2 * GB), (2, false));
        assert_eq!(scale_for(640, 480, 2 * GB), (2, true));
        assert_eq!(scale_for(3440, 720, 16 * GB), (3, true), "a very wide display, held by its height");
        let user = User::new("picture");
        assert_eq!(size_picture(&user.0, 1920, 1080, 16 * GB).unwrap(), Some(4));
        assert_eq!(user.get("Renderer", "resolution_factor").as_deref(), Some("0"));
        assert_eq!(user.get("Layout", "large_screen_proportion").as_deref(), Some("2.5"));
        std::fs::write(path(&user.0), "[Renderer]\nresolution_factor\\default=false\nresolution_factor=6\n").unwrap();
        assert_eq!(size_picture(&user.0, 1920, 1080, 2 * GB).unwrap(), None);
        assert_eq!(user.get("Renderer", "resolution_factor").as_deref(), Some("6"), "the user's own");
        assert_eq!(user.get("Layout", "layout_option").as_deref(), Some("2"));
    }
}
