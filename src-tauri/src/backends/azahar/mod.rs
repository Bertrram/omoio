//! Azahar as the Nintendo 3DS's emulator.
//!
//! Every name here was read in Azahar's own source at the release Omoio
//! installs (release.rs) or seen on that release. What was found, and how, is
//! in docs/what-we-verified.md.
//!
//! Omoio takes 3DS games that are already decrypted, as Azahar does, and
//! refuses the rest in plain words (core/ctr.rs). It never decrypts one, and
//! never takes, supplies or asks for a key.

pub mod controllers;
pub mod install;
pub(crate) mod old;
pub mod release;
pub mod saves;
pub mod settings;
#[cfg_attr(target_os = "linux", path = "window_linux.rs")]
pub mod window;

pub use install::install;

use crate::core::console::{Console, Features};
use crate::core::ctr;
use crate::core::library::{Game, Library};
use crate::core::pad_layout::{Pad, Player};
use crate::prepared_graphics::{files_where, Prepared};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::SystemTime;
use tauri::{AppHandle, Manager};

pub struct Azahar;

/// What a .cia inside a folder or an archive is told. Picked by itself it is
/// unpacked like an archive (archive.rs), which needs its own place on disk.
pub const PACKAGE: &str = "Omoio has to unpack a .cia file first. Import the .cia file itself, not what it is in.";

/// The files a 3DS game comes as, by their names: the ones Azahar plays, then
/// the package Omoio unpacks and Azahar's compressed forms, which are told
/// what they are.
const PLAYED: [&str; 4] = ["3ds", "cci", "cxi", "3dsx"];
const OTHERS: [&str; 5] = ["cia", "zcci", "zcxi", "zcia", "z3dsx"];

fn extension(name: &str) -> String {
    Path::new(name).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

fn is_named(path: &Path) -> bool {
    let extension = extension(&path.to_string_lossy());
    PLAYED.contains(&extension.as_str()) || OTHERS.contains(&extension.as_str())
}

fn kind(path: &Path) -> Option<ctr::Kind> {
    ctr::kind(&mut std::fs::File::open(path).ok()?)
}

/// The one 3DS file picked, or the one inside the folder picked, at the top
/// or one level down, which is where an archive unpacks it. Two or more is
/// not clear, so none. One Azahar plays goes before those it doesn't, as
/// homebrew comes as a .3dsx and a .cia side by side. A file's name isn't enough: 3D Studio's models are
/// named .3ds too. A program picked by hand may be an .app, as the console
/// itself names it.
fn game_file(picked: &Path) -> Option<PathBuf> {
    if picked.is_file() {
        let named = is_named(picked) || extension(&picked.to_string_lossy()) == "app";
        return (named && kind(picked).is_some()).then(|| picked.to_path_buf());
    }
    let files = |dir: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path()).collect()
    };
    let found: Vec<PathBuf> = files(picked)
        .into_iter()
        .flat_map(|path| if path.is_dir() { files(&path) } else { vec![path] })
        .filter(|path| is_named(path) && path.is_file() && kind(path).is_some())
        .collect();
    let (mut played, mut others): (Vec<_>, Vec<_>) = found.into_iter().partition(|path| is_played(path));
    let found = if played.is_empty() { &mut others } else { &mut played };
    (found.len() == 1).then(|| found.remove(0))
}

fn is_played(path: &Path) -> bool {
    PLAYED.contains(&extension(&path.to_string_lossy()).as_str())
}

/// Whether what was picked is, or holds, one game in a form Azahar plays.
pub fn plays(picked: &Path) -> bool {
    game_file(picked).is_some_and(|file| is_played(&file))
}

/// Whether a name in an archive may belong to another console's game, which
/// the archive is then left to be unpacked for.
fn may_be_another_consoles(name: &str) -> bool {
    crate::backends::dolphin::disc::is_disc_name(name)
        || ["sfo", "xml", "bin", "wua", "wud", "wux"].contains(&extension(name).as_str())
}

/// The library's id: the title's own, or for homebrew, which has none, one
/// made from its name and its file's, so it is the same every time.
fn library_id(found: &ctr::Game, file: &str) -> String {
    match found.title_id {
        Some(id) => format!("{id:016X}"),
        None => {
            let name = format!("{}\n{}", found.title.as_deref().unwrap_or_default(), file.to_lowercase());
            let hash = Sha256::digest(name.as_bytes());
            format!("3DSX{}", hash[..6].iter().map(|b| format!("{b:02X}")).collect::<String>())
        }
    }
}

fn describe(path: PathBuf, found: ctr::Game) -> Game {
    let file = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    Game {
        console: Console::N3ds,
        title_id: library_id(&found, &file),
        title: found.title.unwrap_or(stem),
        version: None,
        update_version: None,
        size_bytes: std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
        path,
    }
}

/// The game a .cia holds, before it is unpacked, or why it can't be taken.
pub fn in_package(package: &Path) -> Result<Game, String> {
    let mut file = std::fs::File::open(package).map_err(|_| "Couldn't open that file.".to_string())?;
    Ok(describe(package.to_path_buf(), ctr::read(&mut file)?))
}

/// Why Azahar gave up on the game, from what it writes to its log as it puts
/// up a message box (`System::Load`, core/core.cpp, and
/// `AppLoader_NCCH::LoadExec`, core/loader/ncch.cpp). Each is an error, which
/// the log gets at once.
fn refusal(log: &str) -> Option<&'static str> {
    if log.contains("Encountered unsupported GBA Virtual Console code section") {
        return Some("This is a Game Boy Advance game sold for the 3DS, and Azahar can't play those.");
    }
    // `GRenderWindow::LoadOpenGL`, citra_qt/bootmanager.cpp.
    if log.contains("GPU does not support OpenGL") {
        return Some("Azahar needs OpenGL 4.3, which this graphics card or its driver doesn't have. Update the graphics driver, then try again.");
    }
    if log.contains("Failed to initialize system") {
        return Some("Azahar couldn't start. Update the graphics driver, then try again.");
    }
    ["Failed to obtain loader for", "Failed to determine system mode", "Failed to load ROM"]
        .iter()
        .any(|said| log.contains(said))
        .then_some("Azahar couldn't start this game. Its file may be damaged or incomplete.")
}

/// What is said when Azahar has neither started the game nor written why, as
/// when Windows has no OpenGL to give it: it then only puts up a message
/// (`GRenderWindow::InitializeOpenGL` and `LoadOpenGL`, bootmanager.cpp).
const NOT_STARTED: &str =
    "Azahar didn't get this game started within a minute. Update the graphics driver, then try again.";

impl super::EmulatorBackend for Azahar {
    fn console(&self) -> Console {
        Console::N3ds
    }

    fn name(&self) -> &'static str {
        "Azahar"
    }

    fn newest_version(&self, _app: &AppHandle) -> futures_util::future::BoxFuture<'static, Result<String, String>> {
        Box::pin(async { Ok(release::VERSION.to_string()) })
    }

    fn exe(&self, app: &AppHandle) -> Result<PathBuf, String> {
        install::exe_path(app)
    }

    /// Azahar has no emulated toy portal, and its list of games and how they
    /// run states no licence, so neither is offered. Omoio doesn't write the
    /// 3DS's language, which Azahar keeps in the console's own settings, a
    /// file in its copy of the 3DS's storage. The mouse moves nothing
    /// in a 3DS game: a click touches its lower screen.
    fn features(&self) -> Features {
        Features { saves: true, quiet_behind: true, ..Features::default() }
    }

    fn recognises(&self, path: &Path) -> bool {
        game_file(path).is_some()
    }

    fn identify(&self, path: &Path) -> Result<Game, String> {
        let file = game_file(path).ok_or("This doesn't look like a 3DS game.")?;
        let found = ctr::read(&mut std::fs::File::open(&file).map_err(|_| "Couldn't open that file.".to_string())?)?;
        if found.kind == ctr::Kind::Package {
            return Err(PACKAGE.to_string());
        }
        Ok(describe(file, found))
    }

    /// The build Omoio installs is made without it (release.rs).
    fn needs_vc_runtime(&self) -> bool {
        false
    }

    /// The ones Azahar doesn't play too, so a scan can say it found them.
    fn is_game_file(&self, name: &str) -> bool {
        is_named(Path::new(name))
    }

    /// Never: a 3DS game is one file, which a scan meets by itself.
    fn is_game_folder(&self, _folder: &Path) -> bool {
        false
    }

    /// Homebrew has no id to give, and is known only once it is unpacked.
    fn packed_start(
        &self,
        names: &[String],
        read: &dyn Fn(&str, usize) -> Option<Vec<u8>>,
    ) -> Result<Option<String>, String> {
        if names.iter().any(|name| may_be_another_consoles(name)) {
            return Ok(None);
        }
        let mut played = names.iter().filter(|name| is_played(Path::new(name)));
        match (played.next(), played.next()) {
            (Some(name), None) => match read(name, ctr::START) {
                Some(start) => Ok(ctr::from_start(&start)?.map(|id| format!("{id:016X}"))),
                None => Ok(None),
            },
            (None, _) if names.iter().any(|name| extension(name) == "cia") => Err(PACKAGE.to_string()),
            _ => Ok(None),
        }
    }

    fn icon(&self, _app: &AppHandle, game: &Game) -> Option<Vec<u8>> {
        ctr::icon_png(&ctr::read(&mut std::fs::File::open(&game.path).ok()?).ok()?)
    }

    /// Settings that can't be written stop the start: the game would come up
    /// behind Azahar's own questions, and couldn't be paused.
    fn prepare(&self, app: &AppHandle, _game: &Game, _screen_rate: Option<u32>) -> Result<(), String> {
        let exe = install::exe_path(app)?;
        if !exe.is_file() {
            return Ok(());
        }
        settings::prepare(&install::user_dir(app)?)
            .map_err(|_| "Couldn't change Azahar's settings, so the game can't start. Try again in a moment.".to_string())
    }

    fn save_folders(&self, app: &AppHandle, game: &Game) -> Vec<super::SaveFolder> {
        install::user_dir(app).map(|user| saves::folders(&user, &game.title_id, &game.path)).unwrap_or_default()
    }

    fn save_folder(&self, app: &AppHandle, game: &Game, kept_as: &str) -> Option<PathBuf> {
        saves::folder(&install::user_dir(app).ok()?, &game.title_id, &game.path, kept_as)
    }

    fn knows_saves_of(&self, game: &Game) -> bool {
        saves::has_title(&game.title_id)
    }

    fn is_save_of(&self, game: &Game, kept_as: &str, save: &Path) -> bool {
        saves::is_save_of(&game.path, kept_as, save)
    }

    fn shares_saves(&self, game: &Game, library: &[Game]) -> Option<&'static str> {
        saves::is_shared(game, library).then_some(saves::EXTRA_DATA)
    }

    fn old_copies(&self, app: &AppHandle) -> Vec<super::OldCopy> {
        if cfg!(target_os = "linux") {
            return Vec::new();
        }
        old::copies(app)
    }

    fn old_copy(&self, app: &AppHandle, picked: &Path) -> Option<Result<super::OldCopy, String>> {
        // Only Cemu's old folders are read on Linux so far (cemu/old.rs).
        if cfg!(target_os = "linux") {
            return None;
        }
        old::picked(picked, app.path().data_dir().ok().as_deref())
    }

    fn look_through(&self, app: &AppHandle, old: &super::OldCopy, cancel: &AtomicBool) -> Result<super::Holds, String> {
        let library = Library::load(&crate::commands::library_path(app)?);
        let games = library.games().iter().filter(|game| game.console == Console::N3ds).map(|game| game.path.clone());
        old::look(old, &games.collect::<Vec<_>>(), cancel)
    }

    fn missing_file(&self, game: &Game) -> Option<String> {
        super::empty_image(&game.path)
    }

    fn prepared_graphics(&self, app: &AppHandle, game: &Game) -> Prepared {
        install::user_dir(app).map(|user| prepared_graphics(&user, &game.title_id)).unwrap_or_default()
    }

    fn button_names(&self) -> &'static [(&'static str, &'static str)] {
        &controllers::NAMES
    }

    /// Azahar keeps one layout for every game, and Omoio writes the one that
    /// counts as each game starts, so a game's own is written then too.
    fn write_layout(&self, app: &AppHandle, _title_id: &str, players: &[Player]) -> Result<(), String> {
        if !install::exe_path(app)?.is_file() {
            return Ok(());
        }
        let layout = crate::backends::rpcs3::keyboard::layout_now();
        settings::set(&install::user_dir(app)?, &controllers::values(players, &layout))
            .map_err(|_| "Couldn't save the controller settings for Azahar.".to_string())
    }

    fn missing_first_player(&self, _app: &AppHandle, players: &[Player], _connected: &[Pad]) -> Option<String> {
        controllers::missing_first_player(players)
    }

    fn tune_picture(
        &self,
        app: &AppHandle,
        display_width: u32,
        display_height: u32,
        graphics_memory: u64,
    ) -> Result<Option<u32>, String> {
        settings::size_picture(&install::user_dir(app)?, display_width, display_height, graphics_memory)
            .map_err(|e| e.to_string())
    }

    /// `-f` starts the game with Azahar's menu and status bar hidden, and the
    /// file comes last (`GMainWindow::GMainWindow`, citra_qt.cpp). SDL names
    /// a Nintendo pad's buttons by what is printed on them unless told not
    /// to, and the layout goes by where they sit
    /// (`SDL_HINT_GAMECONTROLLER_USE_BUTTON_LABELS`, SDL_hints.h, SDL 2).
    fn launch(&self, app: &AppHandle, game: &Game) -> Result<crate::process_watch::Launched, String> {
        let exe = install::exe_path(app)?;
        if !exe.is_file() {
            return Err("Install Azahar first, in Settings, under Emulators. Then you can play.".to_string());
        }
        if !game.path.exists() {
            return Err("This game isn't where it was. Reconnect the drive it's on.".to_string());
        }
        let child = install::command(&install::install_dir(app)?)
            .env("SDL_GAMECONTROLLER_USE_BUTTON_LABELS", "0")
            .arg("-f")
            .arg(&game.path)
            .spawn()
            .map_err(|e| e.to_string())?;
        // Before `child` is dropped, which closes the handle the spawn gave.
        let launched = crate::process_watch::Launched::from_child(&child);
        window::prepare(launched.pid, game.title.clone());
        Ok(launched)
    }

    /// Azahar writes its settings and how long the game was played as it
    /// closes, and shuts the game down first (`GMainWindow::closeEvent`).
    fn ask_to_close(&self, pid: u32) -> bool {
        window::ask_to_close(pid)
    }

    fn detect_version(&self, app: &AppHandle) -> Option<String> {
        install::detect_version(app)
    }

    fn log_file(&self, app: &AppHandle) -> Option<PathBuf> {
        Some(install::user_dir(app).ok()?.join("log").join("azahar_log.txt"))
    }

    fn is_game_window(&self, title: &str) -> bool {
        window::is_game_title(title)
    }

    fn tidy_window(&self, pid: u32, game: isize) {
        window::tidy(pid, game);
    }

    fn close_after_game(&self, pid: u32) -> bool {
        window::ask_to_close(pid)
    }

    /// Azahar starts its log afresh each time, so one written since the start
    /// is this game's.
    fn refused_start(&self, app: &AppHandle, since: SystemTime) -> Option<String> {
        let said = || {
            let log = self.log_file(app)?;
            let written = std::fs::metadata(&log).ok()?.modified().ok()?;
            let text = (written >= since).then(|| std::fs::read(&log).ok()).flatten()?;
            refusal(&String::from_utf8_lossy(&text))
        };
        let too_long = || since.elapsed().is_ok_and(|waited| waited > window::START_WAIT).then_some(NOT_STARTED);
        said().or_else(too_long).map(str::to_string)
    }

    fn hush(&self, pid: u32, hushed: bool) -> Result<(), String> {
        window::pause(pid, hushed)
    }
}

/// The files Azahar's own Delete OpenGL Shader Cache and Delete Vulkan Shader
/// Cache remove for a title, by its 16 digits (`ForEachOpenGLCacheFile` and
/// `ForEachVulkanCacheFile`, citra_qt/game_list.cpp lines 670 to 710, Azahar
/// 2127.1.1, read 23 December 2026). A game without a title id has a name
/// of Omoio's own, which none of them go by.
fn prepared_graphics(user: &Path, title_id: &str) -> Prepared {
    if title_id.len() != 16 || !title_id.chars().all(|digit| digit.is_ascii_hexdigit()) {
        return Prepared::default();
    }
    let id = title_id.to_ascii_uppercase();
    let folder = user.join("shaders");
    let (opengl, vulkan) = (folder.join("opengl"), folder.join("vulkan"));
    let mut parts = vec![opengl.join("transferable").join(format!("{id}.bin"))];
    parts.extend(["separable", "conventional"].map(|kind| opengl.join("precompiled").join(kind).join(format!("{id}.bin"))));
    parts.extend(["vs", "fs", "gs", "pl"].map(|kind| vulkan.join("transferable").join(format!("{id}_{kind}.vkch"))));
    let named = format!("{id}-");
    parts.extend(files_where(&vulkan.join("pipeline"), |name| name.starts_with(&named) && name.ends_with(".bin")));
    Prepared { folder, parts }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backends::EmulatorBackend;
    use crate::core::ctr::tests::{card, package, program, TITLE};

    #[test]
    fn only_this_titles_prepared_graphics_go() {
        let tree = crate::prepared_graphics::testing::Tree::new("azahar", &[
            "shaders/opengl/transferable/00040000000FF0A0.bin",
            "shaders/opengl/precompiled/separable/00040000000FF0A0.bin",
            "shaders/opengl/precompiled/conventional/00040000000FF0A0.bin",
            "shaders/opengl/transferable/0004000000001234.bin",
            "shaders/vulkan/transferable/00040000000FF0A0_vs.vkch",
            "shaders/vulkan/transferable/00040000000FF0A0_pl.vkch",
            "shaders/vulkan/transferable/0004000000001234_vs.vkch",
            "shaders/vulkan/pipeline/00040000000FF0A0-10DE2684.bin",
            "shaders/vulkan/pipeline/0004000000001234-10DE2684.bin",
        ]);
        for no_id in ["", "..", "My game", "00040000000FF0A"] {
            assert_eq!(prepared_graphics(&tree.0, no_id).clear(), Ok(0), "{no_id:?}");
        }
        assert_eq!(prepared_graphics(&tree.0, "00040000000ff0a0").clear(), Ok(24));
        assert_eq!(tree.left(), [
            "shaders/opengl/transferable/0004000000001234.bin",
            "shaders/vulkan/pipeline/0004000000001234-10DE2684.bin",
            "shaders/vulkan/transferable/0004000000001234_vs.vkch",
        ]);
    }

    #[test]
    fn a_game_is_found_by_what_is_in_its_file() {
        let dir = std::env::temp_dir().join(format!("omoio-azahar-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let inner = dir.join("Unpacked").join("Game");
        std::fs::create_dir_all(&inner).unwrap();
        let game = inner.join("Game.3DS");
        std::fs::write(&game, card(&program(TITLE))).unwrap();
        std::fs::write(inner.join("model.3ds"), vec![0x4D; 0x400]).unwrap();
        let found = Azahar.identify(&dir.join("Unpacked")).unwrap();
        assert_eq!((found.path, found.title_id.as_str()), (game.clone(), "00040000000FF0A0"));
        assert_eq!((found.title.as_str(), found.console), ("Omoio test", Console::N3ds));
        assert!(!Azahar.recognises(&inner.join("model.3ds")));

        // An encrypted game is still known for a 3DS game, and told so.
        let mut locked = program(TITLE);
        locked[0x18F] = 0;
        locked[0x200..0x4600].reverse();
        std::fs::write(&game, card(&locked)).unwrap();
        assert_eq!(crate::backends::identify(&game).unwrap_err(), ctr::ENCRYPTED);
        assert!(!ctr::ENCRYPTED.contains("key") && !ctr::MARKED_ENCRYPTED.contains("key"));

        // A package says what it is before it is unpacked.
        let cia = dir.join("Game.cia");
        std::fs::write(&cia, package(TITLE, &program(TITLE), false)).unwrap();
        assert_eq!(in_package(&cia).unwrap().title_id, "00040000000FF0A0");
        assert_eq!(Azahar.identify(&cia).unwrap_err(), PACKAGE);

        // One in a form Azahar plays goes before the same one in a package.
        std::fs::write(&game, card(&program(TITLE))).unwrap();
        std::fs::write(inner.join("Game.cia"), package(TITLE, &program(TITLE), false)).unwrap();
        assert_eq!(crate::backends::identify(&dir.join("Unpacked")).unwrap().path, game);
        assert_eq!(crate::backends::identify(&inner).unwrap().path, game);

        // Two games in a folder aren't one.
        std::fs::write(inner.join("Other.cxi"), program(TITLE)).unwrap();
        assert!(!Azahar.recognises(&dir.join("Unpacked")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A Wii game's image, as far as its header.
    fn wii_disc() -> Vec<u8> {
        let mut disc = vec![0; 0x50000];
        disc[..6].copy_from_slice(b"RTEE01");
        disc[0x18..0x1C].copy_from_slice(&[0x5D, 0x1C, 0x9E, 0xA3]);
        disc[0x20..0x24].copy_from_slice(b"Test");
        disc
    }

    #[test]
    fn a_folder_with_another_consoles_game_is_not_taken_for_a_3ds_one() {
        let dir = std::env::temp_dir().join(format!("omoio-azahar-mixed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Game.iso"), wii_disc()).unwrap();
        std::fs::write(dir.join("Extra.cia"), package(TITLE, &program(TITLE), false)).unwrap();
        assert_eq!(crate::backends::identify(&dir).unwrap().console, Console::Wii, "a .cia beside it changes nothing");

        std::fs::write(dir.join("Handheld.3ds"), card(&program(TITLE))).unwrap();
        assert_eq!(crate::backends::identify(&dir).unwrap_err(), crate::backends::SEVERAL_GAMES);
        std::fs::write(dir.join("Second.iso"), wii_disc()).unwrap();
        assert_eq!(crate::backends::identify(&dir).unwrap_err(), crate::backends::SEVERAL_GAMES);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_archive_is_judged_before_it_is_unpacked() {
        let judge = |names: &[&str], file: Vec<u8>| {
            let names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
            Azahar.packed_start(&names, &|_, count| Some(file[..count.min(file.len())].to_vec()))
        };
        let game = || card(&program(TITLE));
        let mut locked = program(TITLE);
        locked[0x200..0xA00].reverse();
        let locked = card(&locked);
        assert_eq!(judge(&["Game/Game.3ds", "readme.txt"], game()), Ok(Some("00040000000FF0A0".to_string())));
        assert_eq!(judge(&["Game.3ds"], locked.clone()), Err(ctr::ENCRYPTED.to_string()));
        assert_eq!(judge(&["Game.cia"], Vec::new()), Err(PACKAGE.to_string()));
        assert_eq!(judge(&["App.3dsx", "App.cia"], b"3DSX".repeat(200)), Ok(None));
        assert_eq!(judge(&["One.3ds", "Two.3ds"], game()), Ok(None));
        for other in ["Game.iso", "Game/PS3_GAME/PARAM.SFO", "Game/meta/meta.xml", "Game.wua"] {
            assert_eq!(judge(&[other, "Extra.cia"], Vec::new()), Ok(None), "{other}");
            assert_eq!(judge(&[other, "Extra.3ds"], locked.clone()), Ok(None), "{other}");
        }
    }

    /// Writes what Omoio writes before a game into the Azahar settings folder
    /// `AZAHAR_USER` names, a copy made for trying it out, for the keyboard.
    #[test]
    #[ignore = "needs a copy of Azahar"]
    fn a_real_azahar_gets_its_settings() {
        let user = PathBuf::from(std::env::var("AZAHAR_USER").expect("AZAHAR_USER names Azahar's user folder"));
        settings::prepare(&user).unwrap();
        settings::size_picture(&user, 1920, 1080, 16 << 30).unwrap();
        let player = Player::on(Pad::keyboard());
        settings::set(&user, &controllers::values(&[player], &crate::backends::rpcs3::keyboard::layout_now())).unwrap();
    }

    #[test]
    fn homebrew_keeps_its_id_and_two_of_one_file_name_differ() {
        let named = |title: Option<&str>| ctr::Game {
            kind: ctr::Kind::Homebrew,
            title_id: None,
            title: title.map(str::to_string),
            icon: None,
            extra_data: None,
            program: ctr::Part { at: 0, size: 1 },
        };
        let id = library_id(&named(Some("Snake")), "boot.3dsx");
        assert_eq!(id.len(), 16);
        assert!(id.starts_with("3DSX"));
        assert_eq!(id, library_id(&named(Some("Snake")), "BOOT.3dsx"));
        assert_ne!(id, library_id(&named(Some("Tetra")), "boot.3dsx"));
        assert_ne!(id, library_id(&named(None), "boot.3dsx"));
    }

    #[test]
    fn a_game_azahar_gives_up_on_is_explained() {
        assert!(refusal("Loader <Error> core/loader/ncch.cpp:LoadExec:135: Encountered unsupported GBA Virtual Console code section.")
            .is_some_and(|why| why.contains("Game Boy Advance")));
        assert!(refusal("Core <Critical> core/core.cpp:Load:501: Failed to load ROM (Error 6)!").is_some());
        assert!(refusal("Frontend <Error> citra_qt/bootmanager.cpp:LoadOpenGL:838: GPU does not support OpenGL 4.3: GDI Generic")
            .is_some_and(|why| why.contains("OpenGL 4.3")));
        assert!(refusal("Core <Critical> core/core.cpp:Load:464: Failed to initialize system (Error 1)!").is_some());
        assert_eq!(refusal("Kernel <Error> process.cpp:HeapAllocate:325: Not enough space"), None);
    }
}
