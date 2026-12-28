//! Telling RPCS3 about a game and starting it.

use crate::core::console::Console;
use crate::core::library::Game;
use crate::core::toys::{self, Toy};
use crate::process_watch::Launched;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use tauri::AppHandle;

/// Where a dump keeps the binary RPCS3 boots. A disc dump puts it under
/// PS3_GAME; an installed PSN title keeps USRDIR at the top.
fn eboot_path(root: &Path) -> Option<PathBuf> {
    let candidates = [
        crate::core::files::any_case(root, "PS3_GAME/USRDIR/EBOOT.BIN"),
        crate::core::files::any_case(root, "USRDIR/EBOOT.BIN"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

/// Why the game most likely won't start: the program RPCS3 boots, where
/// `eboot_path` looks for it, is gone or empty, or the disc image is.
pub fn missing_file(path: &Path) -> Option<String> {
    if !path.is_dir() {
        return crate::backends::empty_image(path);
    }
    let disc = crate::core::files::any_case(path, "PS3_GAME");
    let program = if disc.is_dir() { disc } else { path.to_path_buf() };
    let program = crate::core::files::any_case(&program, "USRDIR/EBOOT.BIN");
    (crate::backends::holds_bytes(&program) == Some(false)).then(|| crate::backends::no_program("EBOOT.BIN"))
}

/// RPCS3 keeps its own list of games as `TITLE_ID: path/`, one per line, with
/// forward slashes and a trailing slash. Read off a working install rather than
/// guessed at, and written back the same way so RPCS3 recognises its own file.
/// A disc image is listed as the file itself, with no slash, as RPCS3 lists
/// one it booted (Emu/System.cpp, the games list after `Load`, and
/// Emu/games_config.cpp, `add_game`; RPCS3/rpcs3 c365ea7, read 27 October
/// 2026), since it reads the line back as a file to mount the disc for an
/// installed update.
fn games_list_line(title_id: &str, root: &Path) -> String {
    let mut path = root.to_string_lossy().replace('\\', "/");
    if !path.ends_with('/') && !crate::import::is_image(root) {
        path.push('/');
    }
    // Windows forbids quotes and backslashes in names, so the quoted form needs
    // no escaping, and it survives a folder called something like "Game #1"
    // which unquoted YAML would read as a comment.
    format!("{title_id}: \"{path}\"")
}

/// Replaces this game's line and leaves every other one untouched. The file
/// belongs to RPCS3 and may list games Omoio knows nothing about, so it is
/// edited rather than rewritten.
fn merged_list(existing: &str, title_id: &str, root: &Path) -> String {
    let prefix = format!("{title_id}:");
    let mut lines: Vec<&str> = existing
        .lines()
        .filter(|line| !line.trim_start().starts_with(&prefix))
        .filter(|line| !line.trim().is_empty())
        .collect();
    let ours = games_list_line(title_id, root);
    lines.push(&ours);

    let mut out = lines.join("\n");
    out.push('\n');
    out
}

pub fn register(app: &AppHandle, game: &Game) -> Result<(), String> {
    let config_dir = super::config_dir(&super::install_dir(app)?);
    let list = config_dir.join("games.yml");

    let existing = crate::core::files::read_text(&list).map_err(|_| "Couldn't read RPCS3's list of games.".to_string())?;
    let merged = merged_list(&existing, &game.title_id, &game.path);
    crate::core::files::replace(&list, merged).map_err(|e| e.to_string())
}

/// RPCS3 greets a fresh install with a window about itself, its funding and
/// its piracy policy. The user asked for their game, so the greeting is turned
/// off the same way clicking its checkbox would, before the emulator ever runs.
fn with_welcome_disabled(existing: &str) -> String {
    with_setting(existing, "[main_window]", "infoBoxEnabledWelcome", "false")
}

/// RPCS3 closing in order writes down how its game window was, and starts the
/// next one that way: after a game stopped in fullscreen the next opened in
/// fullscreen, whatever Omoio was set to. Omoio places the window itself.
#[cfg(any(target_os = "linux", test))]
fn with_window_forgotten(existing: &str) -> String {
    without_setting(&with_setting(existing, "[GSFrame]", "visibility", "Windowed"), "[GSFrame]", "geometry")
}

/// RPCS3 asks "Do you really want to exit the game?" as one of its windows is
/// closed over a game, which is how Omoio stops it (portal.rs,
/// `ask_to_close`). Turned off as its "Don't show again" would
/// (`ib_confirm_exit`, rpcs3qt/gui_settings.h line 169, v0.0.44).
fn with_exit_unasked(existing: &str) -> String {
    with_setting(existing, "[main_window]", "confirmationBoxExitGame", "false")
}

/// The game window's own keys that Omoio uses or takes care of itself
/// (`rpcs3qt/shortcut_settings.cpp`). F11 started a recording of the game
/// as Omoio filled the screen with it, and Alt+Enter put the game in RPCS3's
/// own fullscreen, from which it left Omoio's window. A shortcut saved empty
/// is none at all (`shortcut_handler.cpp`).
const TAKEN_KEYS: [&str; 2] = ["game_window_toggle_recording", "game_window_toggle_fullscreen"];

fn with_keys_freed(existing: &str) -> String {
    TAKEN_KEYS.iter().fold(existing.to_string(), |text, key| with_setting(&text, "[Shortcuts]", key, ""))
}

/// RPCS3's windows are in English, whatever was picked in its own menu, as
/// Cemu's and Dolphin's are: Omoio finds "Manage", "Load" and the rest there
/// by name (portal.rs, infinity.rs, dimensions.rs), and RPCS3's German says
/// "Verwalten" and "Laden". It never goes by Windows' language: "en" is its
/// default (`loc_language`, rpcs3qt/gui_settings.h line 338, read in v0.0.43
/// and v0.0.44; `LoadLanguage`, gui_application.cpp).
fn with_english(existing: &str) -> String {
    with_setting(existing, "[Localization]", "language", "en")
}

/// One line of RPCS3's GUI settings file set, in its section, and the rest
/// of the file left as it was.
fn with_setting(existing: &str, section: &str, key: &str, value: &str) -> String {
    let setting = format!("{key}={value}");
    let mut lines: Vec<String> = Vec::new();
    let mut in_section = false;
    let mut written = false;

    for line in existing.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            // Leaving the section without having seen the key: add it here.
            if in_section && !written {
                lines.push(setting.clone());
                written = true;
            }
            in_section = trimmed == section;
        } else if in_section && trimmed.split('=').next() == Some(key) {
            if !written {
                lines.push(setting.clone());
                written = true;
            }
            continue;
        }
        lines.push(line.to_string());
    }

    if !written {
        if !in_section {
            lines.push(String::new());
            lines.push(section.to_string());
        }
        lines.push(setting);
    }

    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// One line of RPCS3's GUI settings file taken out of its section, and the
/// rest of the file left as it was.
fn without_setting(existing: &str, section: &str, key: &str) -> String {
    let mut lines: Vec<&str> = Vec::new();
    let mut in_section = false;
    for line in existing.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_section = trimmed == section;
        } else if in_section && trimmed.split('=').next() == Some(key) {
            continue;
        }
        lines.push(line);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// The value of one line of RPCS3's GUI settings file, in its section.
fn setting<'a>(existing: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let mut in_section = false;
    for line in existing.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_section = trimmed == section;
        } else if in_section {
            if let Some((name, value)) = trimmed.split_once('=') {
                if name == key {
                    return Some(value);
                }
            }
        }
    }
    None
}

/// RPCS3's game window settings Omoio sets while a keyboard-and-mouse
/// player plays, by section, key and value.
///
/// The cursor over the game hides once the mouse has been still a second.
/// RPCS3 hides it only when asked: `hideMouseOnIdle`, off by default, with
/// `hideMouseOnIdleTime`, 2000 ms by default (`gui_settings.h` lines 296 and
/// 297), read each time the game window comes to the front or goes
/// (`gs_frame::handle_cursor`, gs_frame.cpp lines 1168 to 1195). It hides
/// the cursor only while the game window is in front and shows it again as
/// the mouse moves (`update_cursor`, lines 612 to 642, and `gs_frame::event`,
/// lines 1255 to 1259). A second rather than RPCS3's two, as the mouse rests
/// only between moves.
///
/// The mouse lock moves from Ctrl+L to Ctrl+F9 (`MOUSE_LOCK`). Relative
/// mouse movement turns the stick by how far the cursor moved inside the
/// game window (`keyboard_pad_handler::mouseMoveEvent`, lines 650 to 661),
/// so it stops at the window's edge unless RPCS3's lock puts the cursor back
/// in the middle after every move (lines 612 to 648). In a window the lock
/// comes on only by its shortcut, a toggle (gs_frame.cpp lines 292 to 295
/// and 603 to 610; `game_window_mouse_lock`, shortcut_settings.cpp line
/// 75), and goes off at every change of the window's visibility (lines 1175
/// to 1180), so Omoio presses it (`lock_mouse`). Ctrl+L would also reach the
/// game as L, a key a player may have; F9 is no key a player can be given
/// (core/keys.rs), and RPCS3 gives Ctrl+F9 no other job.
///
/// All from RPCS3 build 0.0.43-20344, read 20 October 2026. With no keyboard
/// player the lines are taken out again, and only when they are Omoio's own,
/// so a pad player's settings are what they were, and a choice made in
/// RPCS3's own settings stays.
const KEYBOARD_SETTINGS: [(&str, &str, &str); 3] = [
    ("[GSFrame]", "hideMouseOnIdle", "true"),
    ("[GSFrame]", "hideMouseOnIdleTime", "1000"),
    ("[Shortcuts]", "game_window_mouse_lock", MOUSE_LOCK),
];

/// The shortcut for RPCS3's mouse lock while a keyboard player plays.
const MOUSE_LOCK: &str = "Ctrl+F9";

fn with_cursor_for(existing: &str, keyboard: bool) -> String {
    let ours = KEYBOARD_SETTINGS
        .iter()
        .all(|(section, key, value)| setting(existing, section, key) == Some(value));
    if keyboard {
        KEYBOARD_SETTINGS
            .iter()
            .fold(existing.to_string(), |text, (section, key, value)| with_setting(&text, section, key, value))
    } else if ours {
        KEYBOARD_SETTINGS
            .iter()
            .fold(existing.to_string(), |text, (section, key, _)| without_setting(&text, section, key))
    } else {
        existing.to_string()
    }
}

#[cfg(windows)]
/// Presses RPCS3's mouse lock (`MOUSE_LOCK`) in the game's window, and says
/// whether it did. SendInput types into whatever window is in front ("SendInput
/// function", Microsoft Learn, read 20 October 2026), so it is pressed only
/// with the game's window in front at that very moment, never into another
/// program the player has just gone to. Nor while the player holds Shift,
/// Ctrl, Alt or a Windows key: RPCS3 would read Ctrl+Shift+F9, which is no
/// shortcut, and the lock would stay off. Asked again at the next look.
pub fn lock_mouse(game: isize) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
        KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_F9, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let held = |vk: VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(vk.0)) } as u16 & 0x8000 != 0;
    if [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(held) {
        return false;
    }
    if unsafe { GetForegroundWindow() }.0 as isize != game {
        return false;
    }
    let key = |vk: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                ..Default::default()
            },
        },
    };
    let presses = [key(VK_CONTROL, false), key(VK_F9, false), key(VK_F9, true), key(VK_CONTROL, true)];
    unsafe { SendInput(&presses, std::mem::size_of::<INPUT>() as i32) == presses.len() as u32 }
}

/// The same on Linux, pressed with XTEST for the window that has the
/// keyboard: only the game's, and with no Shift, Ctrl, Alt or Super held.
#[cfg(target_os = "linux")]
pub fn lock_mouse(game: isize) -> bool {
    use crate::keys::{keysym, VK_F9, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN};
    let held = |key| keysym(key).is_some_and(crate::x11::key_down);
    if [VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN].into_iter().any(held) {
        return false;
    }
    if crate::x11::active_window() != game {
        return false;
    }
    let (Some(control), Some(f9)) = (keysym(VK_LCONTROL), keysym(VK_F9)) else {
        return false;
    };
    [(control, true), (f9, true), (f9, false), (control, false)]
        .into_iter()
        .all(|(key, down)| crate::x11::fake_key(key, down))
}

fn prepare_gui_settings(app: &AppHandle, keyboard: bool) -> Result<(), String> {
    let dir = super::install_dir(app)?.join("GuiConfigs");
    let file = dir.join("CurrentSettings.ini");
    let existing =
        crate::core::files::read_text(&file).map_err(|_| "Couldn't read RPCS3's window settings.".to_string())?;
    let updated = with_cursor_for(&with_english(&with_keys_freed(&with_exit_unasked(&with_welcome_disabled(&existing)))), keyboard);
    #[cfg(target_os = "linux")]
    let updated = with_window_forgotten(&updated);
    if updated == existing {
        return Ok(());
    }
    crate::core::files::replace(&file, updated).map_err(|e| e.to_string())
}

/// RPCS3 reads the pad even while its window is not the one in front:
/// `IO / Background input enabled` ships on (`Emu/system_config.h`), and the
/// pad thread only asks `is_input_allowed()`, which is that setting or the
/// game window having focus (`Emu/RSX/GSFrameBase.cpp`). Switched off, a game
/// waiting behind Big Picture doesn't take the presses meant for Omoio. A
/// value chosen for one game in its own settings still wins over this one.
fn keep_pad_to_the_game(app: &AppHandle) {
    switch_off(app, "Background input enabled");
}

/// Omoio sizes and places the game window itself. Started in RPCS3's own
/// fullscreen, the window left it at a press of Esc in the game and came back
/// with its frame, out of Omoio's window.
///
/// Left on Automatic, the graphics driver takes the screen for itself once
/// the game covers it, and Windows then has no new picture of the window: a
/// friend's picture stood still from the moment the host went full screen
/// (seen with Giants, RPCS3 0.0.44-20783, 23 December 2026). "Disable" is
/// RPCS3's word for never (`vk_exclusive_fs_mode`, Emu/system_config_types.cpp;
/// used in Emu/RSX/VK/vkutils/swapchain.cpp).
fn leave_fullscreen_to_omoio(app: &AppHandle) {
    switch_off(app, "Start games in fullscreen mode");
    set(app, "Exclusive Fullscreen Mode", "Disable");
}

/// RPCS3 ships with "Async Recompiler with Shader Interpreter", which draws
/// with its interpreter while a new shader is built. On Linux that held the
/// game still for one frame of about 0.4 s at each new Skylander and new
/// attack (Giants, RX 6650 XT, RADV, 28 December 2026: worst frames 444, 418
/// and 381 ms in that mode, 34 and 27 ms without the interpreter). Without it
/// the new thing shows a moment late instead. Only the shipped value is
/// changed, so a mode chosen for one game, or set by hand, stays.
#[cfg(target_os = "linux")]
fn build_shaders_aside(app: &AppHandle) {
    let Ok(dir) = super::install_dir(app) else {
        return;
    };
    let path = super::config_dir(&dir).join("config.yml");
    let Ok(config) = std::fs::read_to_string(&path) else {
        return;
    };
    let updated = without_interpreter(&config);
    if updated != config {
        let _ = crate::core::files::replace(&path, updated);
    }
}

#[cfg(any(target_os = "linux", test))]
fn without_interpreter(config: &str) -> String {
    let shipped = "Shader Mode: Async Recompiler with Shader Interpreter";
    config.replace(shipped, "Shader Mode: Async Recompiler (multi-threaded)")
}

fn switch_off(app: &AppHandle, key: &str) {
    set(app, key, "false");
}

/// One of RPCS3's settings in its config.yml, set before a game starts.
fn set(app: &AppHandle, key: &str, value: &str) {
    let Ok(dir) = super::install_dir(app) else {
        return;
    };
    let path = super::config_dir(&dir).join("config.yml");
    let Ok(config) = std::fs::read_to_string(&path) else {
        return;
    };
    let updated = super::account::replace_setting(&config, key, value);
    if updated != config {
        let _ = crate::core::files::replace(&path, updated);
    }
}

/// Whether a game starts with RPCS3's main window. --no-gui keeps it out of
/// the way: the user asked to play a game, not to meet the emulator. But
/// RPCS3 fills its Skylanders portal, its Infinity Base and its Toy Pad only
/// from their managers, which open from that window's Manage menu
/// (portal.rs, infinity.rs and dimensions.rs), so a game played with any of
/// them starts with it, and Omoio hides it. The toy is the one plugged in
/// (`toys::plugged_in`), as for Cemu and Dolphin: every PS3 release has its
/// toy's menu, so every toy game on the PS3 starts with the window.
fn with_main_window(toy: Option<Toy>) -> bool {
    matches!(toy, Some(Toy::Skylanders | Toy::Infinity | Toy::ToyPad))
}

/// What to say of a game RPCS3 has never drawn, since it first translates
/// the whole game for this PC. Players took the wait for a hang and stopped it
/// (Discord, October to December 2026).
///
/// Left out for a game whose settings leave no sign that it has drawn, since
/// it would then be said at every start, for as long as the game is played.
pub fn first_start(app: &AppHandle, title_id: &str) -> Option<&'static str> {
    let cache = super::install_dir(app).ok()?.join("cache").join(title_id);
    (!has_drawn(&cache) && stores_shaders(&super::game_config::in_use(app, title_id))).then_some(
        "RPCS3 is preparing this game for its first start. It can take many minutes and happens once, so leave it running.",
    )
}

/// Whether RPCS3 stores a shader as a game with these settings draws. It
/// stores one as it builds it, which "Shader Interpreter only" never does, on
/// Vulkan or OpenGL (VKGSRender.cpp lines 610 and 1974, GLGSRender.cpp lines
/// 438 and 852), nor with the cache on disk switched off (rsx_cache.h line
/// 239) or nothing drawn at all (RPCS3/rpcs3 7172747, read 22 December 2026).
fn stores_shaders(settings: &super::game_config::Chosen) -> bool {
    let is = |key: &str, value: &str| settings.get(key).is_some_and(|set| set == value);
    !is("Video\nShader Mode", "Shader Interpreter only")
        && !is("Video\nDisable On-Disk Shader Cache", "true")
        && !is("Video\nRenderer", "Null")
}

/// Whether a game's cache holds a shader, which RPCS3 writes as the game
/// draws, after the game's code is ready: `ppu-<hash>-<program>/shaders_cache/
/// pipelines/<renderer>/<version>/<shader>.bin` (Emu/RSX/rsx_cache.h lines 243
/// and 257, RPCS3/rpcs3 7172747, and Giants' own cache, read 22 December
/// 2026). A first start stopped half way leaves code and no shaders.
fn has_drawn(cache: &Path) -> bool {
    let inside = |dir: PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path());
    inside(cache.to_path_buf())
        .flat_map(|program| inside(program.join("shaders_cache").join("pipelines")))
        .flat_map(inside)
        .flat_map(inside)
        .next()
        .is_some()
}

pub fn launch(app: &AppHandle, game: &Game) -> Result<Launched, String> {
    let exe = super::exe_path(app)?;
    if !exe.exists() {
        return Err("Install RPCS3 first, then you can play.".to_string());
    }
    if super::firmware::detect_version(app).is_none() {
        return Err("Add PS3 firmware first, then you can play.".to_string());
    }
    // RPCS3 boots a disc image itself: it mounts it as the disc and starts
    // PS3_GAME's EBOOT.BIN from it (Emu/System.cpp, `Emulator::Load`,
    // RPCS3/rpcs3 c365ea7, read 27 October 2026).
    let boot = if crate::import::is_image(&game.path) {
        if !game.path.is_file() {
            return Err("This game isn't where it was. Reconnect the drive it's on.".to_string());
        }
        game.path.clone()
    } else {
        if !game.path.is_dir() {
            return Err("This game's folder isn't there. Reconnect the drive it's on.".to_string());
        }
        eboot_path(&game.path).ok_or("Couldn't find the game's program file. This folder may be incomplete.")?
    };

    // Again, since a screen may have asked RPCS3 for its version meanwhile
    // (`detect_version`), and it runs one copy at a time.
    crate::backends::end_left_open(app, &super::Rpcs3)?;
    register(app, game)?;
    if let Err(why) = super::game_config::refresh(app, &game.title_id) {
        crate::omoio_log::line(&format!("RPCS3: couldn't bring {}'s settings up to date: {why}", game.title_id));
    }
    prepare_gui_settings(app, super::controllers::keyboard_plays(app, &game.title_id))?;
    keep_pad_to_the_game(app);
    leave_fullscreen_to_omoio(app);
    #[cfg(target_os = "linux")]
    build_shaders_aside(app);
    super::account::start_in_game_language(app);
    super::trophies::remember(app, game);

    // Spawned rather than waited on, so Omoio stays usable while the game runs.
    let toy = toys::plugged_in(Console::Ps3, &game.title_id, &game.title);
    // On the player's own portal too, where the button opens Omoio's note.
    // With a friend in the game no button is RPCS3's in any game: Guide opens
    // the card about the session, and a press of theirs may never stop the
    // host's game under RPCS3's own menu.
    let wholly = crate::coop::seating(app).is_some() || toy.is_some() && crate::portal_menu::button(app) == "Guide";
    super::controllers::leave_ps_button_to_omoio(app, &game.title_id, wholly);
    // On the player's own portal RPCS3 has no window or server of its own to
    // be filled: it finds the real one by itself (own_portal.rs).
    let toy = toy.filter(|_| !crate::own_portal::picked(app, &game.title_id));
    let mut command = super::command(&exe);
    if with_main_window(toy) {
        command.env("QT_QPA_PLATFORM", super::portal::QT_PLATFORM);
    } else {
        command.arg("--no-gui");
    }
    let child = command.arg(&boot).spawn().map_err(|e| e.to_string())?;
    // The friend's pad plays only while this process has the front.
    #[cfg(windows)]
    let friend_pad = crate::pads::apart().is_some();
    #[cfg(target_os = "linux")]
    let friend_pad = crate::coop::xbox_pad::friend().is_some();
    if friend_pad {
        crate::dsu::follow(child.id());
    }
    match toy {
        Some(Toy::Skylanders) => super::portal::prepare(child.id()),
        Some(Toy::Infinity) => super::infinity::prepare(child.id()),
        Some(Toy::ToyPad) => super::dimensions::prepare(child.id()),
        None => {}
    }
    // Before `child` is dropped as this returns, which closes the handle
    // the spawn gave it.
    Ok(Launched::from_child(&child))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn rpcs3_gets_a_second_try_only_when_it_crashed_without_a_word() {
        use std::os::windows::process::ExitStatusExt;
        let runs = |answers: &[(u32, &str)]| {
            let mut left = answers.iter();
            let last = once_more_if_silent("Test", || {
                let (code, log) = left.next().expect("no run more than these");
                Ok((ExitStatus::from_raw(*code), log.to_string()))
            });
            (last.unwrap().1, left.len())
        };
        let crash = 0xC000_0409;
        assert_eq!(runs(&[(crash, ""), (crash, "installed")]), ("installed".to_string(), 0));
        assert_eq!(runs(&[(crash, ""), (crash, ""), (0, "never")]), (String::new(), 1), "twice is enough");
        assert_eq!(runs(&[(crash, "installed"), (0, "never")]), ("installed".to_string(), 1));
        assert_eq!(runs(&[(0, ""), (0, "never")]), (String::new(), 1));
        assert!(once_more_if_silent("Test", || Err(std::io::ErrorKind::NotFound.into())).is_err());
    }

    /// RPCS3 reports a crash on the way out of a headless run even when the
    /// package went in, so success is read from the log. RPCS3 starts the log
    /// afresh on every run, so all of it counts, but only when it was written
    /// after the run began: an older log is a previous run's.
    #[test]
    fn reads_success_only_from_a_log_this_run_wrote() {
        let log = std::env::temp_dir().join(format!("omoio-pkg-log-{}.txt", std::process::id()));
        let success = "\u{b7}S GUI: Successfully installed D:/updates/GAME-A0133.pkg (version=01.33).\n";

        // A log left by an earlier run says nothing about this one.
        std::fs::write(&log, format!("{success}{}", "\u{b7}! an earlier, longer run\n".repeat(50))).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let started = std::time::SystemTime::now();
        assert_eq!(this_run(&log, started), "", "a previous run's log must not count");

        // The new run rewrites the log from the start, shorter than the last
        // one, which is what the old offset-based reading missed.
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&log, success).unwrap();
        assert!(this_run(&log, started).contains("Successfully installed"));

        let _ = std::fs::remove_file(&log);
    }

    /// Updates follow on from each other, and RPCS3 names the one it wanted.
    /// Passing that on turns a dead end into an instruction.
    #[test]
    fn says_which_version_an_update_follows_on_from() {
        // Both wordings RPCS3 uses, taken from real refusals.
        let mismatch = "\u{b7}E {PKG Installer} PKG: The installed app version (01.33) does not match the target app version (01.32)\n";
        assert_eq!(target_version(mismatch).as_deref(), Some("01.32"));

        let nothing_installed = "\u{b7}E {PKG Installer} PKG: A target app version is required (01.32), but no PARAM.SFO was found for BCES00850.\n";
        assert_eq!(target_version(nothing_installed).as_deref(), Some("01.32"));

        assert_eq!(target_version("\u{b7}! nothing of the sort\n"), None);
    }

    #[test]
    fn a_game_is_on_its_first_start_until_it_has_drawn() {
        let cache = std::env::temp_dir().join(format!("omoio-first-start-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&cache);
        assert!(!has_drawn(&cache));
        let program = cache.join("ppu-2LKRfJ51PMCLf-EBOOT.BIN");
        let shaders = program.join("shaders_cache").join("pipelines").join("vulkan").join("v1.95");
        std::fs::create_dir_all(&shaders).unwrap();
        std::fs::write(program.join("v8-kusa-8KoQcdp-znver3.obj.gz"), b"code").unwrap();
        assert!(!has_drawn(&cache), "stopped while its code was being translated");
        std::fs::write(shaders.join("1941A3676017517.bin"), b"shader").unwrap();
        assert!(has_drawn(&cache));
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn only_the_shipped_shader_mode_loses_its_interpreter() {
        let shipped = "Video:\n  Shader Mode: Async Recompiler with Shader Interpreter\n  Aspect ratio: 16:9\n";
        assert_eq!(
            without_interpreter(shipped),
            "Video:\n  Shader Mode: Async Recompiler (multi-threaded)\n  Aspect ratio: 16:9\n"
        );
        let chosen = "Video:\n  Shader Mode: Shader Interpreter only\n";
        assert_eq!(without_interpreter(chosen), chosen);
    }

    #[test]
    fn the_game_window_rpcs3_wrote_down_is_forgotten() {
        let kept = "[GSFrame]\ngeometry=@Rect(0 52 1920 1080)\nscreen=0\nvisibility=FullScreen\n\n[Meta]\nattachCommandLine=false\n";
        let out = with_window_forgotten(kept);
        assert!(out.contains("visibility=Windowed") && !out.contains("FullScreen") && !out.contains("geometry="), "{out}");
        assert!(out.contains("screen=0") && out.contains("attachCommandLine=false"));
    }

    #[test]
    fn a_first_start_is_only_told_where_rpcs3_stores_what_it_draws() {
        let with = |key: &str, value: &str| {
            stores_shaders(&[(format!("Video\n{key}"), value.to_string())].into_iter().collect())
        };
        assert!(with("Shader Mode", "Async Recompiler with Shader Interpreter"));
        assert!(!with("Shader Mode", "Shader Interpreter only"));
        assert!(!with("Disable On-Disk Shader Cache", "true"));
        assert!(!with("Renderer", "Null"));
    }

    #[test]
    fn writes_the_line_the_way_rpcs3_does() {
        let line = games_list_line(
            "BCES00850",
            Path::new("C:\\Games\\PS3\\LittleBigPlanet 2"),
        );
        assert_eq!(
            line,
            "BCES00850: \"C:/Games/PS3/LittleBigPlanet 2/\""
        );
    }

    #[test]
    fn does_not_double_the_trailing_slash() {
        let line = games_list_line("BCES00141", Path::new("D:/games/LBP/"));
        assert_eq!(line, "BCES00141: \"D:/games/LBP/\"");
    }

    #[test]
    fn a_disc_image_rpcs3_cant_read_is_said_in_plain_words() {
        // The two lines Emu/System.cpp's `check_disc_key` logs, with the
        // paths it puts in.
        let wrong = "\u{b7}E 0:00:01.802354 SYS: The key file found for the disc image 'E:/PS3/Spyro.iso' does not decrypt it: it belongs to another disc";
        assert_eq!(
            key_refusal(wrong),
            Some("RPCS3 couldn't read this disc image. The key file beside it is for another disc.")
        );
        let missing = "\u{b7}E 0:00:01.802354 SYS: The disc image 'E:/PS3/Spyro.iso' is encrypted and no matching decryption key was found in 'C:/rpcs3/data/redump/'";
        assert!(key_refusal(missing).is_some_and(|words| words.starts_with("This disc image is encrypted.")));
        assert_eq!(key_refusal("S SYS: Boot successful."), None);

        // A key file is there, but RPCS3 couldn't read it.
        let folder = std::env::temp_dir().join(format!("omoio-dkey-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let image = folder.join("Spyro.iso");
        std::fs::write(&image, b"").unwrap();
        std::fs::write(folder.join("Spyro.dkey"), b"").unwrap();
        let unreadable = format!(
            "\u{b7}E 0:00:01.802354 SYS: The disc image '{}' is encrypted and no matching decryption key was found in 'C:/rpcs3/data/redump/'",
            image.display()
        );
        assert_eq!(
            key_refusal(&unreadable),
            Some("RPCS3 couldn't read the key file beside this disc image. Use the one that came with the dump.")
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_boot_rpcs3_logged_as_failed_is_said_in_plain_words() {
        let reason = "\u{b7}E 0:00:00.9 SYS: Invalid disc directory for the disc game BLES01272. (x)";
        let failed = format!("{reason}\n\u{b7}E 0:00:01.0 SYS: Booting 'E:/PS3/Spyro/' with cli argument failed: reason: Invalid file or folder");
        assert!(boot_refusal(&failed).is_some_and(|line| line.contains("missing or damaged")));
        let unknown = "\u{b7}E SYS: Booting 'x' with cli argument failed: reason: Unknown";
        assert!(boot_refusal(unknown).is_some_and(|line| line.contains("Logs page")));
        assert_eq!(boot_refusal(reason), None, "until RPCS3 says the boot failed");
    }

    #[test]
    fn a_disc_image_is_listed_as_the_file_itself() {
        let line = games_list_line("BLUS30779", Path::new("E:\\PS3\\Skylanders Spyro's Adventure.ISO"));
        assert_eq!(line, "BLUS30779: \"E:/PS3/Skylanders Spyro's Adventure.ISO\"");
    }

    #[test]
    fn turns_off_the_welcome_screen_in_an_existing_config() {
        let existing = "[GSFrame]\nvisibility=Windowed\n\n[main_window]\ninfoBoxEnabledWelcome=true\n\n[Meta]\nattachCommandLine=false\n";
        let out = with_welcome_disabled(existing);

        assert!(out.contains("infoBoxEnabledWelcome=false"));
        assert!(!out.contains("infoBoxEnabledWelcome=true"));
        // Everything else RPCS3 keeps in there survives.
        assert!(out.contains("[GSFrame]"));
        assert!(out.contains("visibility=Windowed"));
        assert!(out.contains("attachCommandLine=false"));
    }

    #[test]
    fn adds_the_setting_when_the_section_has_no_such_key() {
        let out = with_welcome_disabled("[main_window]\nsomethingElse=1\n\n[Meta]\nx=2\n");
        assert!(out.contains("infoBoxEnabledWelcome=false"));
        assert!(out.contains("somethingElse=1"));
        assert!(out.contains("[Meta]"));
        // It has to land inside main_window, not after Meta.
        let welcome = out.find("infoBoxEnabledWelcome").unwrap();
        assert!(welcome < out.find("[Meta]").unwrap());
    }

    #[test]
    fn writes_a_whole_config_when_there_is_none() {
        let out = with_welcome_disabled("");
        assert!(out.contains("[main_window]"));
        assert!(out.contains("infoBoxEnabledWelcome=false"));
    }

    #[test]
    fn stopping_a_game_is_never_asked_about() {
        let out = with_exit_unasked("[main_window]\nconfirmationBoxExitGame=true\nconfirmationBoxBootGame=true\n\n[Meta]\nx=2\n");
        assert_eq!(out.trim_end(), "[main_window]\nconfirmationBoxExitGame=false\nconfirmationBoxBootGame=true\n\n[Meta]\nx=2");
    }

    #[test]
    fn frees_the_keys_omoio_uses_from_the_game_window() {
        let existing = "[Shortcuts]\ngame_window_toggle_recording=F11\ngame_window_screenshot=F12\n\n[Meta]\nx=2\n";
        let out = with_keys_freed(existing);
        assert!(out.contains("game_window_toggle_recording=\n"));
        assert!(!out.contains("=F11"));
        assert!(out.contains("game_window_screenshot=F12"));
        // Added inside Shortcuts, not after Meta.
        assert!(out.find("game_window_toggle_fullscreen=").unwrap() < out.find("[Meta]").unwrap());
        assert_eq!(with_keys_freed(&out), out, "already free");

        let fresh = with_keys_freed("[GSFrame]\nscreen=0\n");
        assert!(fresh.contains("[Shortcuts]\ngame_window_toggle_recording=\ngame_window_toggle_fullscreen=\n"));
    }

    #[test]
    fn puts_rpcs3s_windows_in_english() {
        let out = with_english("[Localization]\nlanguage=de_DE\n\n[Meta]\nx=2\n");
        assert_eq!(out, "[Localization]\nlanguage=en\n\n[Meta]\nx=2\n");
        assert_eq!(with_english(&out), out);
        assert!(with_english("[Meta]\nx=2\n").ends_with("[Localization]\nlanguage=en\n"));
    }

    #[test]
    fn hides_the_cursor_only_while_a_keyboard_player_plays() {
        // As Omoio leaves the file before every game, with its shortcuts
        // freed (`with_keys_freed`).
        let existing = "[GSFrame]\nscreen=0\n\n[Meta]\nx=2\n[Shortcuts]\ngame_window_toggle_recording=\n";
        let keyboard = with_cursor_for(existing, true);
        assert!(keyboard.contains("hideMouseOnIdle=true\nhideMouseOnIdleTime=1000\n[Meta]"), "{keyboard}");
        assert!(keyboard.find("[GSFrame]").unwrap() < keyboard.find("hideMouseOnIdle").unwrap());
        assert!(keyboard.contains("[Shortcuts]\ngame_window_toggle_recording=\ngame_window_mouse_lock=Ctrl+F9\n"), "{keyboard}");
        assert_eq!(with_cursor_for(&keyboard, true), keyboard, "already hidden");
        assert_eq!(with_cursor_for(&keyboard, false), existing, "back as it was for a pad player");
        assert_eq!(with_cursor_for(existing, false), existing, "a pad player's file is left alone");
        let own = "[GSFrame]\nhideMouseOnIdle=true\nhideMouseOnIdleTime=2000\n";
        assert_eq!(with_cursor_for(own, false), own, "a choice made in RPCS3 stays");
        let fresh = with_cursor_for("", true);
        assert!(fresh.contains("hideMouseOnIdle=true\nhideMouseOnIdleTime=1000\n"), "{fresh}");
        assert!(fresh.contains("game_window_mouse_lock=Ctrl+F9"), "{fresh}");
    }

    #[test]
    fn a_key_is_matched_whole() {
        let out = with_setting("[Shortcuts]\ngame_window_toggle_recording_extra=X\n", "[Shortcuts]", "game_window_toggle_recording", "");
        assert!(out.contains("game_window_toggle_recording_extra=X"));
        assert!(out.contains("game_window_toggle_recording=\n"));
    }

    #[test]
    fn keeps_games_it_did_not_put_there() {
        let existing = "BCES00141: C:/games/LBP/\nNPEA00243: C:/games/Sackboy/\n";
        let merged = merged_list(&existing, "BCES00850", Path::new("D:/games/LBP2"));

        assert!(merged.contains("BCES00141: C:/games/LBP/"));
        assert!(merged.contains("NPEA00243: C:/games/Sackboy/"));
        assert!(merged.contains("BCES00850: \"D:/games/LBP2/\""));
        assert_eq!(merged.lines().count(), 3);
    }

    #[test]
    fn replaces_a_game_instead_of_listing_it_twice() {
        let existing = "BCES00850: C:/old/place/\nBCES00141: C:/games/LBP/\n";
        let merged = merged_list(&existing, "BCES00850", Path::new("D:/new/place"));

        assert!(!merged.contains("C:/old/place"));
        assert!(merged.contains("BCES00850: \"D:/new/place/\""));
        assert_eq!(merged.lines().count(), 2);
    }

    #[test]
    fn writes_a_usable_list_from_nothing() {
        let merged = merged_list("", "BCES00850", Path::new("D:/games/LBP2"));
        assert_eq!(merged, "BCES00850: \"D:/games/LBP2/\"\n");
    }

    #[test]
    fn a_game_played_with_a_toy_starts_with_rpcs3s_window() {
        let toy = |title_id: &str, title: &str| toys::plugged_in(Console::Ps3, title_id, title);
        assert!(with_main_window(toy("BLUS30968", "Skylanders Giants")));
        assert!(with_main_window(toy("BLUS30977", "Disney Infinity")));
        assert!(with_main_window(toy("BLES02064", "Disney Infinity [2.0]")));
        assert!(with_main_window(toy("BLJS10323", "Disney Infinity 3.0")));
        assert!(with_main_window(toy("BLES02105", "LEGO® DIMENSIONS™")));
        assert!(with_main_window(toy("BLUS31473", "LEGO® DIMENSIONS™")));
        assert!(!with_main_window(toy("BCES00850", "LittleBigPlanet 2")));
        // Another LEGO game is played without a toy.
        assert!(!with_main_window(toy("", "LEGO Marvel Super Heroes")));
        // "Infinity" alone is no Disney Infinity game.
        assert!(!with_main_window(toy("", "Ace Combat Infinity")));
        assert!(!with_main_window(None));
    }

    #[test]
    fn finds_the_binary_in_both_dump_shapes() {
        let root = std::env::temp_dir().join(format!("omoio-eboot-{}", std::process::id()));
        let disc = root.join("disc");
        let hdd = root.join("hdd");
        std::fs::create_dir_all(disc.join("PS3_GAME").join("USRDIR")).unwrap();
        std::fs::create_dir_all(hdd.join("USRDIR")).unwrap();
        std::fs::write(disc.join("PS3_GAME").join("USRDIR").join("EBOOT.BIN"), b"x").unwrap();
        std::fs::write(hdd.join("USRDIR").join("EBOOT.BIN"), b"x").unwrap();

        assert_eq!(
            eboot_path(&disc),
            Some(disc.join("PS3_GAME").join("USRDIR").join("EBOOT.BIN"))
        );
        assert_eq!(eboot_path(&hdd), Some(hdd.join("USRDIR").join("EBOOT.BIN")));
        assert_eq!(eboot_path(&root.join("nothing")), None);

        let _ = std::fs::remove_dir_all(&root);
    }
}

/// Why RPCS3 won't boot the disc image it was given, from its log this run,
/// when it is the image's key. Whether a key file fits only RPCS3 can tell,
/// by decrypting with it, which Omoio never does. RPCS3 then never opens the
/// game's window: it logs why (Emu/System.cpp, `check_disc_key`) and, with
/// --no-gui, shows its own error, while a game started with its main window
/// hidden, as a game played with a toy is, shows nothing at all
/// (rpcs3.cpp, the boot from the command line; RPCS3/rpcs3 c365ea7, read 27
/// October 2026).
pub fn refused_image(app: &AppHandle, since: std::time::SystemTime) -> Option<&'static str> {
    let log = super::log_path(&super::install_dir(app).ok()?);
    let log = this_run(&log, since);
    key_refusal(&log).or_else(|| boot_refusal(&log))
}

/// Why RPCS3 didn't boot a game, once it has logged that it didn't:
/// "Booting '...' with cli argument failed" (rpcs3.cpp, the boot from the
/// command line, RPCS3/rpcs3 master, read 9 December 2026), with the reason
/// it logged before it in plain words (`ending::early_end`). RPCS3 then
/// stayed up with no game, and players saw only "the ps3 emulator is
/// running in the background and doesn't open my game" (Discord,
/// Denxss_rub, December 2026).
fn boot_refusal(log: &str) -> Option<&'static str> {
    if !log.contains("with cli argument failed") {
        return None;
    }
    Some(
        crate::core::ending::early_end(crate::core::console::Console::Ps3, log, false, None)
            .unwrap_or("RPCS3 couldn't start the game. The Logs page has its reason."),
    )
}

/// The plain words for the two lines `check_disc_key` logs (Emu/System.cpp
/// lines 1192 and 1197, RPCS3/rpcs3 c365ea7, read 27 October 2026). With a
/// key file beside the image, the second means RPCS3 couldn't read that
/// file: it takes only 16 bytes, or 32 hex digits (Loader/ISO.cpp,
/// `iso_file_decryption::get_key`, lines 306 to 357).
fn key_refusal(log: &str) -> Option<&'static str> {
    const MISSING: &str = "' is encrypted and no matching decryption key was found";
    if log.contains("does not decrypt it: it belongs to another disc") {
        Some("RPCS3 couldn't read this disc image. The key file beside it is for another disc.")
    } else if let Some(at) = log.find(MISSING) {
        let image = log[..at].rfind("The disc image '").map(|start| &log[start + "The disc image '".len()..at]);
        if image.is_some_and(|image| crate::import::has_key_file(Path::new(image))) {
            Some("RPCS3 couldn't read the key file beside this disc image. Use the one that came with the dump.")
        } else {
            Some(
                "This disc image is encrypted. RPCS3 needs the key file that came with the dump, \
                 named like the image and ending .dkey, in the same folder.",
            )
        }
    } else {
        None
    }
}

/// Runs RPCS3 without a window to install `file`, and gives how it ended and
/// what it logged. `what` is what Omoio's own log calls it.
pub(super) fn headless(app: &AppHandle, what: &str, flag: &str, file: &Path) -> std::io::Result<(ExitStatus, String)> {
    let dir = super::install_dir(app).map_err(std::io::Error::other)?;
    let exe = super::exe_path(app).map_err(std::io::Error::other)?;
    let log = super::log_path(&dir);
    once_more_if_silent(what, || {
        let started = std::time::SystemTime::now();
        let ended = super::command(&exe).arg("--headless").arg(flag).arg(file).status()?;
        Ok((ended, this_run(&log, started)))
    })
}

/// The first start ever of a fresh RPCS3 crashes on its way out and leaves no
/// log, whether or not what it was given went in (0.0.44-20783, tried with
/// the firmware 25 December 2026). The next one writes it, so that one can be
/// believed.
fn once_more_if_silent(
    what: &str,
    mut run: impl FnMut() -> std::io::Result<(ExitStatus, String)>,
) -> std::io::Result<(ExitStatus, String)> {
    let (ended, said) = run()?;
    if !says_nothing(&said, ended.success()) {
        return Ok((ended, said));
    }
    crate::omoio_log::line(&format!("{what}: RPCS3 wrote no log ({ended}), so once more"));
    run()
}

pub(super) fn says_nothing(log: &str, ended_well: bool) -> bool {
    log.is_empty() && !ended_well
}

/// Hands a downloaded update to RPCS3 to install.
///
/// `--installpkg` is RPCS3's own flag, confirmed against the installed build's
/// help output. It is paired with `--headless` rather than `--no-gui`, which
/// was tried first and never returns: without a window there is still an event
/// loop, and it sits there once the work is done. Headless installs and exits
/// in a few seconds.
///
/// The exit code is not the answer, though. RPCS3 falls over on the way out of
/// a headless run and reports a crash even when the package went in perfectly,
/// so success is read from what it wrote in its own log instead.
pub fn install_package(app: &AppHandle, package: &std::path::Path) -> Result<(), String> {
    let exe = super::exe_path(app)?;
    if !exe.exists() {
        return Err("Install RPCS3 first, then packages can be installed.".to_string());
    }
    super::refuse_while_running(app)?;

    let (ended, written) = headless(app, "Package", "--installpkg", package).map_err(|e| {
        crate::omoio_log::line(&format!("Package: couldn't run RPCS3: {e}"));
        "RPCS3 couldn't install that package.".to_string()
    })?;
    let name = package.file_name().unwrap_or_default().to_string_lossy();
    if written
        .lines()
        .any(|line| line.contains("Successfully installed") && line.contains(name.as_ref()))
    {
        return Ok(());
    }

    // Updates are sequential: each package expects the one before it. RPCS3
    // says exactly which version it wanted, and passing that on saves the user
    // guessing why a perfectly good download was refused.
    if let Some(wanted) = target_version(&written) {
        return Err(format!(
            "This update follows on from version {wanted}. Install that one first."
        ));
    }
    crate::omoio_log::line(&format!("Package: not installed ({ended})"));
    Err("RPCS3 couldn't install that package.".to_string())
}

/// The version a refused package was expecting.
///
/// RPCS3 says it two ways, depending on whether the game has an update
/// installed already:
///
/// - "The installed app version (01.33) does not match the target app version
///   (01.32)"
/// - "A target app version is required (01.32), but no PARAM.SFO was found"
///
/// Both name the wanted version in brackets right after "target app version",
/// which is what this reads.
fn target_version(log: &str) -> Option<String> {
    let line = log
        .lines()
        .find(|line| line.contains("target app version"))?;
    let after = line.rsplit_once("target app version")?.1;
    let start = after.find('(')? + 1;
    let end = after[start..].find(')')? + start;
    let version = &after[start..end];
    // Only a version, never a stray sentence from some other message.
    if version.is_empty() || !version.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    Some(version.to_string())
}

/// What RPCS3 wrote during the run that began at `started`.
///
/// RPCS3 starts its log afresh on every run, so the whole file is this run's.
/// Reading on from where the previous log ended, as this once did, skipped
/// straight past a shorter new log and reported a package that went in
/// perfectly as refused. A log older than `started` is from before: RPCS3
/// never got as far as writing one, and it says nothing about this run.
pub(super) fn this_run(log: &std::path::Path, started: std::time::SystemTime) -> String {
    let fresh = std::fs::metadata(log)
        .and_then(|meta| meta.modified())
        .is_ok_and(|modified| modified >= started);
    if !fresh {
        return String::new();
    }
    String::from_utf8_lossy(&std::fs::read(log).unwrap_or_default()).into_owned()
}
