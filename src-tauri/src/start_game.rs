//! `omoio.exe --play <title id or path>`, what a game's desktop shortcut and
//! other launchers run, and a second start of Omoio, which is handed to the one
//! already open.
//!
//! And the order in which any game is started (`in_order`).
//!
//! What the command line asks for is only ever looked up in the library: the
//! interface takes it from here (`asked`) and starts the game the way Play
//! does, with the same questions first.

use crate::core::library::{Game, Library};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

const PLAY: &str = "--play";

/// What has to be ready before an emulator starts, each step for the next:
/// the size of the picture, then the fixes, some of which a game needs only
/// above its own size, then the friend's place, the game's settings, and
/// every player's pad and buttons, the friend's with them. An emulator looks
/// for all of it only as it starts.
pub trait Steps {
    type Started;
    fn size(&mut self);
    fn fix(&mut self);
    fn welcome(&mut self) -> Result<(), String>;
    fn prepare(&mut self) -> Result<(), String>;
    fn seat(&mut self) -> Result<(), String>;
    fn launch(&mut self) -> Result<Self::Started, String>;
    /// Takes back what a friend was given for a game that didn't start.
    fn undo(&mut self);
}

pub fn in_order<S: Steps>(steps: &mut S) -> Result<S::Started, String> {
    steps.size();
    steps.fix();
    // A friend who isn't given a place has nothing to take back.
    steps.welcome()?;
    let started = steps.prepare().and_then(|()| steps.seat()).and_then(|()| steps.launch());
    if started.is_err() {
        steps.undo();
    }
    started
}

/// Given to Omoio by the installer as it starts it again after an update.
/// The updater hands this run's own arguments on to the next one, so without
/// it an Omoio opened by a shortcut would start that game again. The
/// installer passes on everything after its /ARGS, where the updater puts
/// its extra installer arguments last (tauri-plugin-updater 2.12.0,
/// updater.rs, `install_inner`; installer.nsi, `.onInstSuccess`,
/// tauri-cli-v2.11.4).
pub const UPDATED: &str = "--updated";

/// What the command line named, and the folder a path in it is read from: a
/// second start hands both to the Omoio already open, in a folder of its own.
static ASKED: Mutex<Option<(String, PathBuf)>> = Mutex::new(None);

/// Set while Omoio's window has been closed and it waits for a game to end
/// before it goes: whether Omoio was started again meanwhile.
static CLOSING: Mutex<Option<bool>> = Mutex::new(None);

fn asked_in(args: &[String]) -> Option<String> {
    if args.iter().any(|arg| arg == UPDATED) {
        return None;
    }
    let at = args.iter().position(|arg| arg == PLAY)?;
    // `"D:\Games\A game\"` comes with the quote in it: Windows takes the
    // backslash before it for an escape. No name has one.
    args.get(at + 1).map(|asked| asked.trim_end_matches('"').to_string()).filter(|asked| !asked.is_empty())
}

/// Reads this run's own command line. The interface asks for the game once
/// the library is there.
pub fn first() {
    let args: Vec<String> = std::env::args_os().map(|arg| arg.to_string_lossy().into_owned()).collect();
    let from = std::env::current_dir().unwrap_or_default();
    *ASKED.lock().unwrap() = asked_in(&args).map(|asked| (asked, from));
}

/// Omoio was started a second time: this window comes to the front, and the
/// game asked for is passed on. While a closed Omoio waits for its game to
/// end, both are left for `back`: asked now, the interface would find that
/// game still running and refuse.
pub fn again(app: &AppHandle, args: &[String], from: &str) {
    if let Some(asked) = asked_in(args) {
        *ASKED.lock().unwrap() = Some((asked, from.into()));
    }
    if kept_for_later() {
        return;
    }
    let _ = app.emit("start-asked", ());
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.unminimize();
        let _ = main.set_focus();
    }
}

fn kept_for_later() -> bool {
    let mut closing = CLOSING.lock().unwrap();
    if let Some(wanted_back) = closing.as_mut() {
        *wanted_back = true;
    }
    closing.is_some()
}

pub fn closing() {
    *CLOSING.lock().unwrap() = Some(false);
}

/// Whether to open the window again rather than let it go.
pub fn wanted_back() -> bool {
    *CLOSING.lock().unwrap() == Some(true)
}

/// The window is open again and the game it waited for is over, so a game
/// asked for meanwhile can start.
pub fn back(app: &AppHandle) {
    *CLOSING.lock().unwrap() = None;
    let _ = app.emit("start-asked", ());
}

/// The game the command line asked for, once, or `None` when it asked for
/// none. Only a game in the library is ever named.
pub fn asked(library: &Library) -> Result<Option<String>, String> {
    let Some((asked, from)) = ASKED.lock().unwrap().take() else {
        return Ok(None);
    };
    known(library, &asked, &from).map(|game| Some(game.title_id.clone())).ok_or_else(|| {
        "The game Omoio was asked to start isn't in your library. Import it, then try again.".into()
    })
}

/// The game with that title id, or the one at that path. A path to a file in
/// a game's folder is that game too, since that file is what other launchers
/// give an emulator.
fn known<'a>(library: &'a Library, asked: &str, from: &Path) -> Option<&'a Game> {
    let games = library.games();
    games.iter().find(|game| game.title_id == asked).or_else(|| {
        let asked = place(&from.join(asked))?;
        let holds = |game: &&Game| place(&game.path).is_some_and(|game| asked.starts_with(game));
        // The closest, when one game's folder lies in another's.
        games.iter().filter(holds).max_by_key(|game| game.path.components().count())
    })
}

/// A path as two are told apart: whole, and on Windows in one case. Nothing
/// is looked up, so a drive that is away or asleep holds nothing up.
fn place(path: &Path) -> Option<PathBuf> {
    let whole = std::path::absolute(path).ok()?;
    #[cfg(windows)]
    let whole: PathBuf = whole.to_string_lossy().to_lowercase().into();
    // Linux's `absolute` leaves ".." where it is; Windows' takes it out.
    #[cfg(target_os = "linux")]
    let whole = whole.components().fold(PathBuf::new(), |mut made, part| {
        match part {
            std::path::Component::ParentDir => drop(made.pop()),
            other => made.push(other),
        }
        made
    });
    Some(whole)
}

/// Puts a shortcut to a game on the desktop and, on Linux, in the
/// applications menu, with the game's picture where there is one.
#[cfg(target_os = "linux")]
pub fn make_shortcut(desktop: &Path, applications: &Path, game: &Game, icon: Option<&Path>, language: &str) -> Result<(), String> {
    let this = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = shortcut::program(std::env::var_os("APPIMAGE"), this);
    let arguments = [PLAY, game.title_id.as_str()];
    let held = (exe.clone(), arguments.join("\n"));
    let link = free_link(desktop, game, &|path| shortcut::read(path).is_some_and(|read| read == held));
    let about = crate::own_language::say(language, "Play {title}", &[("title", &game.title)]);
    let listed: String = game.title_id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let written = shortcut::entry(&exe, &arguments, &game.title, &about, icon).and_then(|entry| {
        shortcut::write(&link, &entry)?;
        shortcut::write(&applications.join(format!("omoio-play-{listed}.desktop")), &entry)
    });
    written.map_err(|e| {
        crate::omoio_log::line(&format!("couldn't make a desktop shortcut: {e}"));
        "Couldn't put a shortcut on the desktop.".to_string()
    })
}

/// Puts a shortcut to a game on the desktop. Windows shows what it is for in
/// `language`.
#[cfg(windows)]
pub fn make_shortcut(desktop: &Path, game: &Game, language: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let arguments = format!("{PLAY} \"{}\"", game.title_id);
    let link = free_link(desktop, game, &|path| shortcut::read(path).is_some_and(|held| held == (exe.clone(), arguments.clone())));
    let about = crate::own_language::say(language, "Play {title}", &[("title", &game.title)]);
    shortcut::write(&link, &exe, &arguments, &about).map_err(|e| {
        crate::omoio_log::line(&format!("couldn't make a desktop shortcut: {e}"));
        "Couldn't put a shortcut on the desktop.".to_string()
    })
}

/// Where the shortcut goes: the game's name, or its name and id when a
/// shortcut of that name is there already and `ours` says it isn't this
/// one, such as the one an emulator of the user's own made.
fn free_link(desktop: &Path, game: &Game, ours: &dyn Fn(&Path) -> bool) -> PathBuf {
    let name = file_name(&game.title);
    let kind = if cfg!(windows) { "lnk" } else { "desktop" };
    let named = desktop.join(format!("{name}.{kind}"));
    if !name.is_empty() && (!named.exists() || ours(&named)) {
        return named;
    }
    desktop.join(format!("{name} ({}).{kind}", game.title_id).trim_start())
}

/// A game's name without what Windows doesn't allow in a file's.
pub fn file_name(title: &str) -> String {
    let allowed: String =
        title.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    allowed.split_whitespace().collect::<Vec<_>>().join(" ").trim_end_matches('.').to_string()
}

#[cfg(target_os = "linux")]
#[path = "start_game_linux.rs"]
mod shortcut;

/// Windows' own shortcut files, through the shell's IShellLink.
#[cfg(windows)]
pub(crate) mod shortcut {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};
    use windows::core::{Interface, Result, PCWSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
        STGM_READ,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

    fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
        text.as_ref().encode_wide().chain([0]).collect()
    }

    /// COM on a thread of its own, so whatever state the caller's thread has
    /// it in doesn't matter.
    fn with_link<T: Send>(run: impl FnOnce(IShellLinkW) -> Result<T> + Send) -> Result<T> {
        std::thread::scope(|scope| {
            scope
                .spawn(|| unsafe {
                    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
                    let done = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).and_then(run);
                    CoUninitialize();
                    done
                })
                .join()
                .unwrap_or_else(|_| Err(windows::core::Error::empty()))
        })
    }

    pub fn write(at: &Path, target: &Path, arguments: &str, about: &str) -> Result<()> {
        with_link(|link| unsafe {
            let (target_w, arguments, about) = (wide(target), wide(arguments), wide(about));
            link.SetPath(PCWSTR(target_w.as_ptr()))?;
            link.SetArguments(PCWSTR(arguments.as_ptr()))?;
            link.SetDescription(PCWSTR(about.as_ptr()))?;
            if let Some(folder) = target.parent() {
                link.SetWorkingDirectory(PCWSTR(wide(folder).as_ptr()))?;
            }
            link.cast::<IPersistFile>()?.Save(PCWSTR(wide(at).as_ptr()), true)
        })
    }

    /// What a shortcut runs and with which arguments.
    pub fn read(at: &Path) -> Option<(PathBuf, String)> {
        with_link(|link| unsafe {
            link.cast::<IPersistFile>()?.Load(PCWSTR(wide(at).as_ptr()), STGM_READ)?;
            let (mut target, mut arguments) = ([0u16; 1024], [0u16; 1024]);
            link.GetPath(&mut target, std::ptr::null_mut(), 0)?;
            link.GetArguments(&mut arguments)?;
            let text = |held: &[u16]| OsString::from_wide(&held[..held.iter().position(|&c| c == 0).unwrap_or(held.len())]);
            Ok((PathBuf::from(text(&target)), text(&arguments).to_string_lossy().into_owned()))
        })
        .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        fails: &'static str,
        done: Vec<&'static str>,
    }

    impl Fake {
        fn step(&mut self, name: &'static str) -> Result<(), String> {
            self.done.push(name);
            if self.fails == name { Err(name.to_string()) } else { Ok(()) }
        }
    }

    impl Steps for Fake {
        type Started = u32;
        fn size(&mut self) {
            self.done.push("size");
        }
        fn fix(&mut self) {
            self.done.push("fix");
        }
        fn welcome(&mut self) -> Result<(), String> {
            self.step("welcome")
        }
        fn prepare(&mut self) -> Result<(), String> {
            self.step("prepare")
        }
        fn seat(&mut self) -> Result<(), String> {
            self.step("seat")
        }
        fn launch(&mut self) -> Result<u32, String> {
            self.step("launch").map(|()| 7)
        }
        fn undo(&mut self) {
            self.done.push("undo");
        }
    }

    #[test]
    fn a_start_that_fails_at_any_step_gives_everything_back() {
        for (fails, done) in [
            ("nothing", vec!["prepare", "seat", "launch"]),
            ("welcome", vec![]),
            ("prepare", vec!["prepare", "undo"]),
            ("seat", vec!["prepare", "seat", "undo"]),
            ("launch", vec!["prepare", "seat", "launch", "undo"]),
        ] {
            let mut steps = Fake { fails, done: Vec::new() };
            assert_eq!(in_order(&mut steps), if fails == "nothing" { Ok(7) } else { Err(fails.to_string()) });
            // The picture first: which fixes are due depends on its size.
            assert_eq!(steps.done[..3], ["size", "fix", "welcome"]);
            assert_eq!(steps.done[3..], done);
        }
    }

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| arg.to_string()).collect()
    }

    fn game(title_id: &str, title: &str) -> Game {
        serde_json::from_value(serde_json::json!({ "title_id": title_id, "title": title, "path": "D:\\game", "size_bytes": 1 })).unwrap()
    }

    #[test]
    fn the_command_line_names_a_game_after_play() {
        assert_eq!(asked_in(&args(&["omoio.exe", "--play", "BLES01234"])).as_deref(), Some("BLES01234"));
        assert_eq!(asked_in(&args(&["omoio.exe", "--play", "D:\\Games\\One\""])).as_deref(), Some("D:\\Games\\One"));
        assert_eq!(asked_in(&args(&["omoio.exe"])), None);
        assert_eq!(asked_in(&args(&["omoio.exe", "--play"])), None);
        assert_eq!(asked_in(&args(&["omoio.exe", "--play", ""])), None);
    }

    #[test]
    fn a_restart_after_an_update_doesnt_play_the_game_again() {
        assert_eq!(asked_in(&args(&["omoio.exe", "--play", "BLES01234", UPDATED])), None);
    }

    #[test]
    fn a_start_while_closing_waits_until_the_window_is_back() {
        assert!(!kept_for_later());
        closing();
        assert!(!wanted_back());
        assert!(kept_for_later());
        assert!(wanted_back());
        assert!(kept_for_later(), "the old game's end hasn't been told yet");
        // Closed once more, with nobody asking for it back.
        closing();
        assert!(!wanted_back());
        *CLOSING.lock().unwrap() = None;
        assert!(!kept_for_later());
    }

    #[cfg(windows)]
    #[test]
    fn only_a_game_in_the_library_is_started_and_only_once() {
        let dir = std::env::temp_dir().join(format!("omoio-start-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("library.json");
        Library::edit(&file, |library| {
            library.upsert(game("BLES01234", "A game"));
            for (title_id, path) in [("RMCP01", "E:\\Wii\\Kart.rvz"), ("BLES00002", "D:\\game\\Inside"), ("BLES00003", "")] {
                library.upsert(Game { path: path.into(), ..game(title_id, title_id) });
            }
            Ok(())
        })
        .unwrap();
        let library = Library::load(&file);

        let ask = |asked: &str| *ASKED.lock().unwrap() = Some((asked.into(), "E:\\Wii".into()));
        ask("BLES01234");
        assert_eq!(asked(&library), Ok(Some("BLES01234".into())));
        assert_eq!(asked(&library), Ok(None));
        for (path, title_id) in [
            ("D:\\game", "BLES01234"),
            ("d:/GAME/", "BLES01234"),
            ("D:\\game\\PS3_GAME\\USRDIR\\EBOOT.BIN", "BLES01234"),
            ("D:\\game\\Inside\\PS3_GAME", "BLES00002"),
            ("E:\\Wii\\Kart.rvz", "RMCP01"),
            ("Kart.rvz", "RMCP01"),
            ("..\\Wii\\Kart.rvz", "RMCP01"),
        ] {
            ask(path);
            assert_eq!(asked(&library), Ok(Some(title_id.into())), "{path}");
        }
        for unknown in
            ["BLES99999", "..\\..\\evil.exe", "bles01234", "BLES01234 --no-gui", "D:\\", "D:\\games", "E:\\Wii", "E:\\Wii\\Kart.rvz2"]
        {
            ask(unknown);
            assert!(asked(&library).is_err(), "{unknown}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn on_linux_a_path_finds_its_game_case_and_all() {
        let dir = std::env::temp_dir().join(format!("omoio-start-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("library.json");
        Library::edit(&file, |library| {
            library.upsert(Game { path: "/d/game".into(), ..game("BLES01234", "A game") });
            for (title_id, path) in [("RMCP01", "/e/Wii/Kart.rvz"), ("BLES00002", "/d/game/Inside"), ("BLES00003", "")] {
                library.upsert(Game { path: path.into(), ..game(title_id, title_id) });
            }
            Ok(())
        })
        .unwrap();
        let library = Library::load(&file);

        let ask = |asked: &str| *ASKED.lock().unwrap() = Some((asked.into(), "/e/Wii".into()));
        ask("BLES01234");
        assert_eq!(asked(&library), Ok(Some("BLES01234".into())));
        assert_eq!(asked(&library), Ok(None));
        for (path, title_id) in [
            ("/d/game", "BLES01234"),
            ("/d/game/", "BLES01234"),
            ("/d/game/PS3_GAME/USRDIR/EBOOT.BIN", "BLES01234"),
            ("/d/game/Inside/PS3_GAME", "BLES00002"),
            ("/e/Wii/Kart.rvz", "RMCP01"),
            ("Kart.rvz", "RMCP01"),
            ("../Wii/Kart.rvz", "RMCP01"),
        ] {
            ask(path);
            assert_eq!(asked(&library), Ok(Some(title_id.into())), "{path}");
        }
        for unknown in
            ["BLES99999", "../../evil.exe", "bles01234", "BLES01234 --no-gui", "/d", "/d/games", "/d/GAME", "/e/Wii", "/e/Wii/Kart.rvz2"]
        {
            ask(unknown);
            assert!(asked(&library).is_err(), "{unknown}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_shortcut_is_written_to_the_desktop_and_the_menu_and_never_replaces_another() {
        let dir = std::env::temp_dir().join(format!("omoio-shortcuts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (desktop, menu) = (dir.join("Desktop"), dir.join("applications"));
        std::fs::create_dir_all(&desktop).unwrap();
        let one = game("BLES01234", "Spyro: The Game?");
        let cover = dir.join("cover.jpg");

        make_shortcut(&desktop, &menu, &one, Some(&cover), "en").unwrap();
        make_shortcut(&desktop, &menu, &one, Some(&cover), "en").unwrap();
        let made = desktop.join("Spyro The Game.desktop");
        assert_eq!(shortcut::read(&made).unwrap().1, "--play\nBLES01234");
        let text = std::fs::read_to_string(&made).unwrap();
        assert!(text.contains(&format!("Icon={}\n", cover.display())), "{text}");
        assert_eq!(std::fs::read_dir(&desktop).unwrap().count(), 1, "made again, it is the same one");
        assert_eq!(std::fs::read_to_string(menu.join("omoio-play-BLES01234.desktop")).unwrap(), text);

        // The same name on another console.
        make_shortcut(&desktop, &menu, &game("a game.wux", "Spyro: The Game?"), None, "en").unwrap();
        let other = desktop.join("Spyro The Game (a game.wux).desktop");
        assert_eq!(shortcut::read(&other).unwrap().1, "--play\na game.wux");
        assert_eq!(shortcut::read(&made).unwrap().1, "--play\nBLES01234");
        assert!(menu.join("omoio-play-a-game-wux.desktop").is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_shortcut_is_written_and_never_replaces_another() {
        let desktop = std::env::temp_dir().join(format!("omoio-desktop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&desktop);
        std::fs::create_dir_all(&desktop).unwrap();
        let exe = std::env::current_exe().unwrap();
        let one = game("BLES01234", "Spyro: The Game?");

        make_shortcut(&desktop, &one, "en").unwrap();
        make_shortcut(&desktop, &one, "de").unwrap();
        let made = desktop.join("Spyro The Game.lnk");
        assert_eq!(shortcut::read(&made), Some((exe.clone(), "--play \"BLES01234\"".into())));
        assert_eq!(std::fs::read_dir(&desktop).unwrap().count(), 1, "made again, it is the same one");

        // The same name on another console, and a shortcut of the user's own.
        make_shortcut(&desktop, &game("a game.wux", "Spyro: The Game?"), "en").unwrap();
        let other = desktop.join("Spyro The Game (a game.wux).lnk");
        assert_eq!(shortcut::read(&other), Some((exe, "--play \"a game.wux\"".into())));
        assert_eq!(shortcut::read(&made).unwrap().1, "--play \"BLES01234\"");
        let _ = std::fs::remove_dir_all(&desktop);
    }
}
