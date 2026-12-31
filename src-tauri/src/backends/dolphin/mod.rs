//! Dolphin as the Wii's and the GameCube's emulator.
//!
//! One Dolphin runs both consoles, so it is listed twice in `backends::all`,
//! once for each, and everything here is shared between the two. Every name
//! here was read out of Dolphin's own source at the release Omoio installs
//! (release.rs) or measured on that release. What was found, and how, is in
//! docs/what-we-verified.md.
//!
//! A Wii disc is encrypted, and Dolphin decrypts it as it plays. Omoio reads
//! only the plain header at the front of a disc image, which names the game,
//! and never decrypts anything itself.

pub mod achievements;
pub(crate) mod card;
pub mod compat;
pub mod controllers;
pub mod copy;
pub mod disc;
mod figure_list;
mod frames;
pub mod game_config;
pub mod infinity;
pub mod ini;
pub mod install;
pub mod log;
pub mod mods;
pub(crate) mod old;
pub mod packs;
pub mod portal;
pub mod release;
pub mod saves;
pub mod settings;
mod swap_force;
mod textures;
mod wiki_codes;

pub use install::install;

use super::Seat;
use crate::core::community::{PackChange, Packs};
use crate::core::console::{Console, Features};
use crate::core::coop::turns::Way;
use crate::core::figures::{self, Character};
use crate::core::game_settings::{Chosen, GameSettings, Lighter, Setting};
use crate::core::library::{Game, Library};
use crate::core::pad_layout::{Pad, Player};
use crate::core::picture::{Picture, Screen};
use crate::core::settings::Settings;
use crate::core::toys::{self, Toy, ToyFigure};
use crate::prepared_graphics::{files_where, Prepared};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use tauri::{AppHandle, Manager};

pub struct Dolphin {
    console: Console,
}

/// What the player is told when Dolphin is stuck before the game (log.rs,
/// `held_up`). Without the controller there is only the mouse or keyboard to
/// press Play with.
const HELD_UP: &str = "Dolphin may be stuck on a controller. Close it, unplug or switch off the controller, press Play with the mouse or keyboard, and connect the controller again once the game shows. On a slow PC or drive it can also help to wait.";

pub static WII: Dolphin = Dolphin { console: Console::Wii };
pub static GAMECUBE: Dolphin = Dolphin { console: Console::GameCube };

fn console_of(platform: &disc::Platform) -> Console {
    match platform {
        disc::Platform::Wii => Console::Wii,
        disc::Platform::GameCube => Console::GameCube,
    }
}

/// A file's own name, lower case, wherever it sits.
fn file_name(name: &str) -> String {
    name.rsplit(['/', '\\']).next().unwrap_or(name).to_ascii_lowercase()
}

/// The one disc image picked, or the one inside the folder picked. Two or
/// more is not clear, so none. A file picked itself may be a .bin, which only
/// its header says is a disc (`disc::is_picked_disc_name`).
fn disc_image(picked: &Path) -> Option<PathBuf> {
    if picked.is_file() && disc::is_picked_disc_name(&picked.to_string_lossy()) {
        return Some(picked.to_path_buf());
    }
    let mut found = disc_images_in(picked);
    (found.len() == 1).then(|| found.remove(0))
}

/// The disc images in a folder, at the top or one level down, which is where
/// an archive unpacks them.
fn disc_images_in(folder: &Path) -> Vec<PathBuf> {
    let is_image =
        |path: &Path| path.is_file() && disc::is_disc_name(&path.to_string_lossy()) && !super::is_mac_leftover(path);
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if is_image(&path) {
            found.push(path);
        } else if path.is_dir() {
            if let Ok(inner) = std::fs::read_dir(&path) {
                found.extend(inner.flatten().map(|e| e.path()).filter(|p| is_image(p)));
            }
        }
    }
    found
}

/// The one folder in the one picked that is an unpacked disc, as an archive
/// of a game's folder unpacks. Two or more is not clear, so none.
fn unpacked_inside(picked: &Path) -> Option<(PathBuf, disc::Disc)> {
    let mut discs = std::fs::read_dir(picked)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter_map(|folder| Some((folder.clone(), disc::read_folder(&folder)?)));
    let only = discs.next()?;
    discs.next().is_none().then_some(only)
}

/// Where a Wii game's save keeps its banner in Dolphin's copy of the Wii's
/// storage, from the library's id, whose first four characters are the
/// title's (`disc::nand_title_folder`).
fn save_banner(user: &Path, title_id: &str) -> Option<PathBuf> {
    let title = disc::nand_title_folder(title_id)?;
    Some(user.join("Wii").join("title").join(title).join("data").join("banner.bin"))
}

/// The disc's revision, which the library keeps as the game's version.
fn revision(game: &Game) -> Option<u16> {
    game.version.as_deref()?.parse().ok()
}

/// What a dump picked is, for this console: a disc image, or a disc's files
/// unpacked into a folder, as Dolphin itself reads both.
fn find(picked: &Path) -> Option<(PathBuf, disc::Disc)> {
    if picked.is_dir() {
        if let Some(found) = disc::read_folder(picked) {
            return Some((picked.to_path_buf(), found));
        }
        if disc_images_in(picked).is_empty() {
            return unpacked_inside(picked);
        }
    }
    let image = disc_image(picked)?;
    let found = disc::read(&image).ok()?;
    Some((image, found))
}

/// The library's id for a game: the six characters the disc names itself
/// by, such as SSPP52, and its disc number after them for a second disc, so
/// both discs of a two-disc game can be in the library.
fn library_id(found: &disc::Disc) -> String {
    if found.disc_number == 0 {
        found.game_id.clone()
    } else {
        format!("{}D{}", found.game_id, found.disc_number + 1)
    }
}

/// The files with this game's id in their name, which every disc of a game
/// shares: `<api>-<kind>-<game id>-<settings>.cache` in Shaders
/// (`GetDiskShaderCacheFileName`, VideoCommon/ShaderGenCommon.cpp lines 51
/// to 96) and `<game id>.uidcache` beside it (VideoCommon/ShaderCache.cpp
/// line 800, Dolphin 2609a). Those without an id are every game's, and stay.
fn prepared_graphics(user: &Path, title_id: &str) -> Prepared {
    let Some((id, _)) = disc_of(title_id).filter(|(id, _)| crate::core::library::is_plain_id(id)) else {
        return Prepared::default();
    };
    let folder = user.join("Cache");
    let named = format!("-{id}-");
    let mut parts = files_where(&folder.join("Shaders"), |name| name.contains(&named) && name.ends_with(".cache"));
    parts.push(folder.join(format!("{id}.uidcache")));
    Prepared { folder, parts }
}

/// The six characters a disc shares with the game's other discs, and its
/// number, 1 for the first, from its library id (`library_id`).
fn disc_of(title_id: &str) -> Option<(&str, u32)> {
    let game = title_id.get(..6)?;
    match &title_id[6..] {
        "" => Some((game, 1)),
        rest => Some((game, rest.strip_prefix('D')?.parse().ok()?)),
    }
}

/// Every disc Dolphin is given for `game`: the one started, then the
/// game's other discs in the library, each the one after the disc before
/// and round to the first. Given more than one, Dolphin puts the next in
/// by itself when the game asks for another disc
/// (`DVDInterface::AutoChangeDisc`, Core/HW/DVD/DVDInterface.cpp, Dolphin
/// 2609a); its main window, which could change one by hand, isn't shown.
/// Another disc is one of the same console's with the same six characters,
/// a disc image that is there. A game unpacked into a folder is given alone.
fn discs<'a>(game: &'a Game, library: &'a [Game]) -> Vec<&'a Path> {
    let mut all = vec![game.path.as_path()];
    let Some((id, number)) = disc_of(&game.title_id).filter(|_| game.path.is_file()) else {
        return all;
    };
    let mut others: Vec<(u32, &Path)> = library
        .iter()
        .filter(|other| other.console == game.console && other.path.is_file())
        .filter_map(|other| {
            let (other_id, other_number) = disc_of(&other.title_id)?;
            (other_id == id && other_number != number).then_some((other_number, other.path.as_path()))
        })
        .collect();
    others.sort_by_key(|&(other_number, _)| (other_number < number, other_number));
    all.extend(others.into_iter().map(|(_, path)| path));
    all
}

/// Dolphin's arguments that start a game in the Game language picked in
/// Omoio's settings, none while it is on its default, so Dolphin's own Wii
/// and GameCube languages stay the user's. A Wii game reads the Wii's
/// system settings (`SYSCONF_LANGUAGE`, `IPL.LNG`,
/// Core/Config/SYSCONFSettings.cpp lines 13 and 14), a GameCube game
/// Dolphin.ini's `[Core] SelectedLanguage` (`MAIN_GC_LANGUAGE`,
/// Core/Config/MainSettings.cpp line 70), each numbered in core/language.rs.
///
/// `--config` sets a value for that run alone, in a layer whose `Save`
/// writes nothing (`CommandLineConfigLayerLoader`, UICommon/CommandLineParse.cpp
/// lines 21 to 78, `SYSCONF` and `Dolphin` being system names it knows,
/// Common/Config/Config.cpp lines 157 to 183), above the NAND's SYSCONF and
/// Dolphin.ini and below a game's own settings (`SEARCH_ORDER`,
/// Common/Config/Enums.h lines 39 to 47). Dolphin copies the run's Wii
/// values into the NAND's SYSCONF for the game (Core/BootManager.cpp lines
/// 163 to 184) and writes its own back as the game ends
/// (`TransferSYSCONFControlFromGuest`, Core/ConfigLoaders/BaseConfigLoader.cpp
/// lines 44 to 81), and after a crash, or Omoio ending it, at its next start
/// from the copy it kept (`RestoreWiiSettings`, UICommon/UICommon.cpp lines
/// 126 to 136, Core/WiiRoot.cpp lines 257 to 278). With
/// `OverrideRegionSettings` off, as it ships (MainSettings.cpp lines 71 and
/// 72) and as Omoio leaves it, Dolphin then fits the language to the disc's
/// region (`GetLanguageAdjustedForRegion`, Core/ConfigManager.cpp lines 503
/// to 549, called from BootManager.cpp lines 90 to 102): a disc from Japan
/// keeps Japanese, a US disc is in English, or in French or Spanish on the
/// Wii, and only a European disc takes German, Italian or Dutch. Dolphin
/// 2609a, read 4 November 2026.
fn language_args(console: Console, game_language: Option<&str>) -> Vec<String> {
    use crate::core::language;
    let setting = match console {
        Console::Wii => game_language.and_then(language::wii).map(|value| format!("SYSCONF.IPL.LNG={value}")),
        Console::GameCube => {
            game_language.and_then(language::gamecube).map(|value| format!("Dolphin.Core.SelectedLanguage={value}"))
        }
        Console::Ps3 | Console::WiiU | Console::N3ds => None,
    };
    setting.into_iter().flat_map(|setting| ["--config".to_string(), setting]).collect()
}

/// The real portal's USB id as Dolphin lists a device to pass through.
const REAL_PORTAL: &str = "1430:0150";

/// The devices the player lists in Dolphin to pass through.
fn passed_through(dolphin_ini: &str) -> Vec<String> {
    let listed = ini::get(dolphin_ini, "USBPassthrough", "Devices").unwrap_or_default();
    listed.split(',').map(str::trim).filter(|device| !device.is_empty()).map(str::to_string).collect()
}

/// Dolphin's arguments that let a Skylanders game have the real portal, or
/// keep it out where Omoio's is used, since Dolphin would hand it both. Any
/// other device the user passes through stays: `[USBPassthrough] Devices`,
/// vendor and product ids in hex with commas between (MAIN_USB_PASSTHROUGH_
/// DEVICES, Core/Config/MainSettings.cpp line 590; `FromString`,
/// Core/IOS/USB/USBUtils.cpp lines 76 to 97, Dolphin 2609a, read 22 December
/// 2026). For this run alone, as `controllers::gamecube_ports_off` says, so
/// the user's own list never changes.
fn own_portal_args(dolphin_ini: &str, own: bool) -> Vec<String> {
    let mut devices = passed_through(dolphin_ini);
    if devices.iter().any(|device| device == REAL_PORTAL) == own {
        return Vec::new();
    }
    if own {
        devices.push(REAL_PORTAL.to_string());
    } else {
        devices.retain(|device| device != REAL_PORTAL);
    }
    vec!["--config".to_string(), format!("Dolphin.USBPassthrough.Devices={}", devices.join(","))]
}

/// The game settings sheet's key for how the Wii Remote is held. Dolphin has
/// it in its controller layout, which Omoio writes before every game, so the
/// choice is kept in Omoio's settings.
const WII_REMOTE: &str = "Controls\nWii Remote";

fn remote_option() -> Setting {
    Setting {
        key: WII_REMOTE.to_string(),
        group: "Controls".to_string(),
        name: "Wii Remote".to_string(),
        label: "Wii Remote".to_string(),
        hint: "How the game wants the remote held. Left on default, it is the remote and Nunchuk, which most games \
               use, or the remote alone in the few Omoio knows want that. With Nunchuk shake, pressing the right stick shakes the Nunchuk. For a game played with the \
               remote alone, choose on its own, or sideways if you hold it like a gamepad: 2 is then on the \
               bottom button and 1 on the left one. The left stick is the D-pad in both."
            .to_string(),
        kind: "choice".to_string(),
        choices: &controllers::REMOTE_CHOICES,
        default: String::new(),
        min: 0,
        max: 0,
        common: true,
    }
}

fn omoio_settings(app: &AppHandle) -> Settings {
    crate::commands::settings_path(app).map(|file| Settings::load(&file)).unwrap_or_default()
}

/// How the Wii Remote is held in this game. An empty id is every game.
fn remote(app: &AppHandle, title_id: &str) -> controllers::Remote {
    controllers::Remote::chosen(omoio_settings(app).wii_remotes.get(title_id).map(String::as_str), title_id)
}

impl Dolphin {
    /// The toy a Wii game is played with, which is plugged in for it, its
    /// window ready to be filled: the Skylanders portal for a Skylanders
    /// game, as it always was, and the Infinity Base for Disney Infinity,
    /// whose first game alone came out on the Wii (core/infinity.rs), once
    /// the base menu works in it. Until then the game starts in batch mode,
    /// as in 0.3.4 (`toys::plugged_in`). Dolphin has no Toy Pad: its
    /// emulated USB devices are the portal, the base, Wii Speak and
    /// Logitech's USB microphone (Core/Config/MainSettings.cpp lines 626 to
    /// 648, Dolphin 2609a, read 4 November 2026). The GameCube has none of
    /// these games.
    fn toy(&self, game: &Game) -> Option<Toy> {
        if self.console != Console::Wii {
            return None;
        }
        toys::plugged_in(self.console, &game.title_id, &game.title).filter(|&toy| toy != Toy::ToyPad)
    }

    /// The toy Dolphin emulates as this game starts: none for a game the
    /// player has on their own portal (own_portal.rs).
    fn plugged_in(&self, app: &AppHandle, game: &Game) -> Option<Toy> {
        self.toy(game).filter(|_| !crate::own_portal::picked(app, &game.title_id))
    }

    /// The base's errands are for the Wii's Infinity Base alone.
    fn base(&self, toy: Toy) -> Result<(), String> {
        if self.console == Console::Wii && toy == Toy::Infinity {
            Ok(())
        } else {
            Err(super::NO_TOY.to_string())
        }
    }

    fn identify_here(&self, picked: &Path) -> Result<Game, String> {
        let (path, found) = match find(picked) {
            Some(found) => found,
            None => match disc_image(picked) {
                Some(image) => (image.clone(), disc::read(&image)?),
                None => return Err(NOT_A_DISC.to_string()),
            },
        };
        let console = console_of(&found.platform);
        let size_bytes = if path.is_dir() {
            crate::import::directory_size(&path)
        } else {
            std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0)
        };
        Ok(Game {
            console,
            title_id: library_id(&found),
            title: found.title.clone(),
            // The disc's revision, as Dolphin's own game list shows it.
            version: Some(found.revision.to_string()),
            update_version: None,
            size_bytes,
            path,
        })
    }
}

/// A Wii channel (.wad) is installed into the console's own storage rather
/// than played from a disc, and Omoio doesn't do that. Other games use the
/// ending for their own files, as id Software's do, so one inside a game is
/// left alone: the marks here are the PS3's and the Wii U's, and an unpacked
/// Wii or GameCube disc's.
fn channel_refusal(names: &[String]) -> Option<String> {
    let a_game = |name: &String| {
        let file = file_name(name);
        matches!(file.as_str(), "param.sfo" | "meta.xml" | "main.dol")
            || [".wua", ".wud", ".wux"].iter().any(|ending| file.ends_with(ending))
            || disc::is_disc_name(name)
    };
    if names.iter().any(a_game) {
        return None;
    }
    names.iter().any(|name| disc::is_channel_name(&file_name(name))).then(|| {
        "This is a Wii channel (.wad), which Omoio doesn't install. Omoio takes Wii and GameCube disc images.".to_string()
    })
}

const NOT_A_DISC: &str = "This doesn't look like a Wii or GameCube disc image.";

impl super::EmulatorBackend for Dolphin {
    fn console(&self) -> Console {
        self.console
    }

    fn name(&self) -> &'static str {
        "Dolphin"
    }

    fn newest_version(&self, _app: &AppHandle) -> futures_util::future::BoxFuture<'static, Result<String, String>> {
        Box::pin(async { Ok(release::VERSION.to_string()) })
    }

    /// Not its DolphinTool, which never opens a save.
    fn exe(&self, app: &AppHandle) -> Result<PathBuf, String> {
        install::exe_path(app)
    }

    fn features(&self) -> Features {
        Features {
            packs: true,
            portal: self.console == Console::Wii,
            infinity: self.console == Console::Wii,
            // Dolphin has no Toy Pad (`toy`).
            toypad: false,
            settings: true,
            saves: true,
            language: true,
            quiet_behind: true,
            // The mouse moves the Wii Remote's pointer and a GameCube stick
            // (controllers.rs).
            mouse_aims: true,
            ..Features::default()
        }
    }

    /// By name and the header's few bytes, which say which console a disc is
    /// for; nothing is measured. Every emulator is asked about every import,
    /// and only the one that says yes reads the dump.
    fn recognises(&self, path: &Path) -> bool {
        find(path).is_some_and(|(_, found)| console_of(&found.platform) == self.console)
    }

    fn identify(&self, path: &Path) -> Result<Game, String> {
        self.identify_here(path)
    }

    fn is_game_file(&self, name: &str) -> bool {
        disc::is_disc_name(name)
    }

    fn is_game_folder(&self, folder: &Path) -> bool {
        disc::read_folder(folder).is_some_and(|found| console_of(&found.platform) == self.console)
    }

    fn refuses(&self, _app: &AppHandle, names: &[String]) -> Option<String> {
        channel_refusal(names)
    }

    /// A GameCube disc's own banner, which is plain on the disc. A Wii disc's
    /// is inside its encrypted part, so a Wii game gets the banner its save
    /// carries once it has been played and saved: the game writes it into
    /// Dolphin's copy of the Wii's storage, which Dolphin keeps plain. The
    /// library asks on every load until there is one, so it is found by the
    /// game's id, without opening the dump (`save_banner`).
    fn icon(&self, app: &AppHandle, game: &Game) -> Option<Vec<u8>> {
        match self.console {
            Console::GameCube => disc::gamecube_banner_png(&game.path),
            _ => disc::save_banner_png(&save_banner(&install::user_dir(app).ok()?, &game.title_id)?),
        }
    }

    fn missing_file(&self, game: &Game) -> Option<String> {
        disc::missing_file(&game.path)
    }

    fn files(&self, game: &Game) -> Vec<PathBuf> {
        disc::files(&game.path)
    }

    fn lists_real_portal(&self, app: &AppHandle) -> bool {
        install::user_dir(app)
            .ok()
            .and_then(|user| ini::read(&user.join("Config").join("Dolphin.ini")).ok())
            .is_some_and(|text| passed_through(&text).iter().any(|device| device == REAL_PORTAL))
    }

    fn prepared_graphics(&self, app: &AppHandle, game: &Game) -> Prepared {
        install::user_dir(app).map(|user| prepared_graphics(&user, &game.title_id)).unwrap_or_default()
    }

    /// A Dolphin still running has been ended (`backends::end_left_open`): on
    /// its way out it would write its own settings over these
    /// (`MainWindow::~MainWindow`, DolphinQt/MainWindow.cpp), and it holds
    /// the log this empties. A Dolphin.ini that can't be changed stops the
    /// start, since the game would come up behind Dolphin's own questions
    /// and warnings, and a Skylanders or Disney Infinity game without its
    /// toy. A Hotkeys.ini or a log left as it was harms nothing, and is
    /// tried again next time.
    fn prepare(&self, app: &AppHandle, game: &Game, _screen_rate: Option<u32>) -> Result<(), String> {
        let Ok(exe) = install::exe_path(app) else {
            return Ok(());
        };
        if !exe.is_file() {
            return Ok(());
        }
        let (Ok(user), Ok(figures)) = (install::user_dir(app), crate::portal_menu::folder(app)) else {
            return Ok(());
        };
        let config = user.join("Config");
        settings::prepare(&config, self.plugged_in(app, game), &figures)
            .map_err(|_| "Couldn't change Dolphin's settings, so the game can't start. Try again in a moment.".to_string())?;
        let _ = settings::quiet_hotkeys(&config);
        crate::fps_counter::prepare(app, &config.join("GFX.ini"), &settings::COUNTER);
        let _ = log::prepare(&user);
        swap_force::prepare(app, &game.title_id);
        frames::prepare(app, &game.title_id, revision(game))?;
        if self.toy(game) == Some(Toy::Skylanders) {
            if let Ok(data) = app.path().data_dir() {
                let kept = figures::characters_file_for(self.console, figures::game_from_title(&game.title));
                portal::know_kept_names(&data.join("Omoio").join(kept));
            }
        }
        // Dolphin reads the keyboard and mouse itself.
        super::friend::serve_pads(app, &game.title_id, None, false)
    }

    fn portal_figures(&self, pid: u32) -> Result<Vec<String>, String> {
        portal::figures(pid)
    }

    fn portal_load(&self, pid: u32, slot: usize, figure: &Path) -> Result<Vec<String>, String> {
        portal::load(pid, slot, figure)
    }

    fn portal_clear(&self, pid: u32, slot: usize) -> Result<Vec<String>, String> {
        portal::clear(pid, slot)
    }

    fn portal_create(&self, pid: u32, slot: usize, character: &Character, file: &Path) -> Result<Vec<String>, String> {
        portal::create(pid, slot, character, file)
    }

    /// In its Customize window, as for the host's menu.
    fn portal_makes(&self, _pid: u32) -> bool {
        true
    }

    /// The figures of the game running, named as Dolphin's list names them:
    /// the whole list read at once. Where it isn't the list Omoio knows, the
    /// first two games' figures are asked about one by one in its Customize
    /// window instead (portal.rs, `characters`).
    fn portal_characters(&self, pid: u32, game: Option<crate::core::figures::Game>) -> Result<super::Listed<Character>, String> {
        portal::characters(pid, game)
    }

    /// Dolphin's figure maker makes a figure from any ID and Variant typed
    /// into it, and its list of characters shows their names alone, to which
    /// figure_list.rs adds the numbers. The later games go by that list
    /// alone. For the first two, `portal_characters` gives only their own
    /// figures, and Omoio offers the characters it has read from the other
    /// emulators' makers beside them (`portal_menu::characters`).
    fn lists_characters(&self, game: Option<figures::Game>) -> bool {
        figures::read_whole_on_wii(game)
    }

    fn ready_portal(&self, pid: u32) {
        portal::ready(pid)
    }

    /// The Infinity Base of a Disney Infinity game on the Wii, filled through
    /// Dolphin's Infinity Manager (infinity.rs). Any other toy is refused.
    fn toy_places(&self, pid: u32, toy: Toy) -> Result<Vec<String>, String> {
        self.base(toy)?;
        infinity::places(pid)
    }

    fn toy_load(&self, pid: u32, toy: Toy, place: usize, figure: &Path) -> Result<Vec<String>, String> {
        self.base(toy)?;
        infinity::load(pid, place, figure)
    }

    fn toy_remove(&self, pid: u32, toy: Toy, place: usize) -> Result<Vec<String>, String> {
        self.base(toy)?;
        infinity::remove(pid, place)
    }

    /// Dolphin's own list, read from its figure maker (infinity.rs,
    /// `figures`).
    fn toy_list(&self, _app: &AppHandle, pid: u32, toy: Toy) -> Result<super::Listed<ToyFigure>, String> {
        self.base(toy)?;
        infinity::figures(pid)
    }

    fn toy_create(
        &self,
        pid: u32,
        toy: Toy,
        place: usize,
        figure: &ToyFigure,
        file: &Path,
    ) -> Result<Vec<String>, String> {
        self.base(toy)?;
        infinity::create(pid, place, figure, file)
    }

    fn ready_toy(&self, pid: u32, toy: Toy) {
        if self.base(toy).is_ok() {
            infinity::ready(pid)
        }
    }

    /// A game unpacked into a folder is read as it is, from the folder of its
    /// game partition, which holds `files`: the same folder a copy gives the
    /// reader (copy.rs), whether the folder picked was that one or a whole
    /// disc's around it. A disc image needs a copy first (`make_copy`): a Wii
    /// disc's files are encrypted.
    fn readable_copy(&self, _app: &AppHandle, game: &Game, _title_of: &dyn Fn(&Path) -> Option<String>) -> Option<PathBuf> {
        disc::partition_root(&game.path)
    }

    /// The game's own partition, or for a game whose pictures are in a few
    /// files, just those (copy.rs).
    fn copy_size(&self, game: &Game) -> Option<u64> {
        if game.path.is_dir() || self.console != Console::Wii {
            return None;
        }
        let found = disc::read(&game.path).ok()?;
        Some(copy::room_for(figures::game_from_title(&game.title)).unwrap_or(found.data_size))
    }

    fn make_copy(
        &self,
        app: &AppHandle,
        game: &Game,
        into: &Path,
        progress: &dyn Fn(u32),
        cancel: &AtomicBool,
    ) -> Result<PathBuf, String> {
        let tool = install::tool_path(app)?;
        if !tool.is_file() {
            return Err("Install Dolphin first, in Settings, under Emulators.".to_string());
        }
        let files = copy::files_for(figures::game_from_title(&game.title));
        copy::extract(&tool, &game.path, &into.join("game"), files, progress, cancel)
    }

    fn game_settings(&self, app: &AppHandle, game: &Game) -> Result<GameSettings, String> {
        let mut options = game_config::options();
        let mut chosen = game_config::read(app, &game.title_id)?;
        let smooth = frames::smooth(app, &game.title_id, revision(game));
        if smooth.is_some() {
            game_config::beside_a_frame_rate(&mut options);
        }
        let mut reasons = std::collections::BTreeMap::new();
        let mut omoio_defaults = Vec::new();
        if self.console == Console::Wii {
            options.push(remote_option());
            let wanted = controllers::Remote::wanted(&game.title_id);
            if wanted.is_some() {
                omoio_defaults.push(WII_REMOTE.to_string());
            }
            if let Some(choice) = omoio_settings(app).wii_remotes.get(&game.title_id) {
                chosen.insert(WII_REMOTE.to_string(), choice.clone());
            } else if let Some((_, why)) = wanted {
                reasons.insert(WII_REMOTE.to_string(), why.to_string());
            }
        }
        Ok(GameSettings {
            emulator: "Dolphin".to_string(),
            options,
            chosen,
            reasons,
            omoio_defaults,
            common_groups: [game_config::GROUP, game_config::PROCESSOR, "Controls"].map(String::from).to_vec(),
            picture: None,
            smooth,
        })
    }

    fn set_smooth(&self, app: &AppHandle, game: &Game, rate: Option<u32>) -> Result<(), String> {
        frames::set(app, &game.title_id, revision(game), rate)
    }

    fn picture(&self, app: &AppHandle, game: &Game, screen: &Screen) -> Option<Picture> {
        game_config::picture(app, &game.title_id, screen)
    }

    fn own_textures(&self, app: &AppHandle, game: &Game) -> Option<(std::path::PathBuf, usize)> {
        let folder = textures::folder(&install::user_dir(app).ok()?, controllers::game_id(&game.title_id)?);
        let count = textures::count(&folder);
        Some((folder, count))
    }

    fn lighter(&self, app: &AppHandle, settings: &GameSettings) -> Vec<Lighter> {
        game_config::lighter(app, settings)
    }

    fn set_game_settings(&self, app: &AppHandle, game: &Game, chosen: &Chosen) -> Result<(), String> {
        game_config::write(app, &game.title_id, revision(game), chosen)?;
        let choice = chosen.get(WII_REMOTE).filter(|choice| controllers::REMOTE_CHOICES.contains(&choice.as_str()));
        if omoio_settings(app).wii_remotes.get(&game.title_id) == choice {
            return Ok(());
        }
        Settings::edit(&crate::commands::settings_path(app)?, |settings| match choice {
            Some(choice) => settings.wii_remotes.insert(game.title_id.clone(), choice.clone()),
            None => settings.wii_remotes.remove(&game.title_id),
        })
        .map_err(|_| "Couldn't save this game's settings.".to_string())
    }

    fn save_folders(&self, app: &AppHandle, game: &Game) -> Vec<super::SaveFolder> {
        let Ok(user) = install::user_dir(app) else {
            return Vec::new();
        };
        match self.console {
            Console::GameCube => saves::gamecube_folders(&user, &game.title_id),
            _ => saves::wii_folders(&user, &game.title_id),
        }
    }

    fn save_folder(&self, app: &AppHandle, game: &Game, kept_as: &str) -> Option<PathBuf> {
        let user = install::user_dir(app).ok()?;
        match self.console {
            Console::GameCube => saves::gamecube_folder(&user, kept_as),
            _ => saves::wii_folder(&user, &game.title_id, kept_as),
        }
    }

    fn old_copies(&self, app: &AppHandle) -> Vec<super::OldCopy> {
        if self.console == Console::Wii { old::copies(app) } else { Vec::new() }
    }

    fn old_copy(&self, app: &AppHandle, picked: &Path) -> Option<Result<super::OldCopy, String>> {
        if self.console == Console::Wii { old::picked(picked, &old::Pc::this(app)) } else { None }
    }

    fn look_through(&self, app: &AppHandle, old: &super::OldCopy, cancel: &AtomicBool) -> Result<super::Holds, String> {
        let mut holds = old::look(old, &crate::bring_over::read_out(app)?, cancel)?;
        packs::from_old(app, &old.data, &mut holds);
        Ok(holds)
    }

    /// A GameCube save is known by what it holds, and a file of the same
    /// save under another name would be loaded in place of the one put back.
    fn is_same_save(&self, kept: &Path, saved: &Path) -> bool {
        self.console == Console::GameCube && saves::same_gamecube_save(kept, saved)
    }

    /// A Wii title's folder holds its content beside its saves, which are
    /// all in `data`.
    fn is_save_of(&self, game: &Game, _kept_as: &str, save: &Path) -> bool {
        match self.console {
            Console::GameCube => saves::is_gamecube_save_of(&game.title_id, save),
            _ => save.is_dir() && save.file_name().is_some_and(|name| name == "data"),
        }
    }

    fn button_names(&self) -> &'static [(&'static str, &'static str)] {
        controllers::button_names(self.console)
    }

    fn game_button_names(&self, app: &AppHandle, title_id: &str) -> Vec<(&'static str, &'static str)> {
        match self.console {
            Console::Wii => remote(app, title_id).button_names(),
            _ => self.button_names().to_vec(),
        }
    }

    fn write_layout(&self, app: &AppHandle, title_id: &str, players: &[Player]) -> Result<(), String> {
        controllers::write(app, self.console, title_id, players, remote(app, title_id))
    }

    /// The layout for every game goes in with the remote held as this game
    /// has it: Dolphin keeps the two together, and the file is written
    /// afresh before each game.
    fn write_layout_to_start(&self, app: &AppHandle, title_id: &str, scope: &str, players: &[Player]) -> Result<(), String> {
        controllers::write(app, self.console, scope, players, remote(app, title_id))
    }

    /// Only player 1's remote is on whether or not their pad is
    /// (`controllers::write`).
    fn hears_later(&self, _app: &AppHandle, _title_id: &str, players: &[Player]) -> Vec<Pad> {
        crate::core::pad_layout::xinput_pads(players.get(..1).unwrap_or_default())
    }

    fn own_remotes(&self, app: &AppHandle) -> Option<Vec<bool>> {
        let there = self.console == Console::Wii && install::exe_path(app).is_ok_and(|exe| exe.is_file());
        there.then(|| controllers::own_remotes(app))
    }

    fn set_own_remote(&self, app: &AppHandle, at: usize, own: bool) -> Result<(), String> {
        controllers::set_own_remote(app, at, own)
    }

    fn missing_first_player(&self, app: &AppHandle, players: &[Player], connected: &[Pad]) -> Option<String> {
        if self.console == Console::Wii && controllers::own_remotes(app)[0] {
            return None;
        }
        controllers::missing_first_player(players, connected)
    }

    /// From the pads Dolphin's log says it found (log.rs, `added_devices`).
    fn unfound_pad(&self, app: &AppHandle, title_id: &str) -> Option<String> {
        controllers::unfound(app, self.console, title_id)
    }

    fn forget_layout(&self, app: &AppHandle, title_id: &str) -> Result<(), String> {
        controllers::forget(app, self.console, title_id)
    }

    fn tune_picture(
        &self,
        app: &AppHandle,
        display_width: u32,
        display_height: u32,
        graphics_memory: u64,
    ) -> Result<Option<u32>, String> {
        let config = install::user_dir(app)?.join("Config");
        settings::size_picture(&config, display_width, display_height, graphics_memory).map_err(|e| e.to_string())
    }

    /// A Skylanders or Disney Infinity game starts with Dolphin's main
    /// window, which the portal's or the base's window is opened from,
    /// hidden the moment it shows (`toy`). Every other game starts in batch
    /// mode, where Dolphin never shows its main window and closes once the
    /// game has (`--batch`, `MainWindow::OnStopComplete`,
    /// DolphinQt). `--exec` names the game, once for each of its discs
    /// (`discs`), and `--user` the folder Dolphin keeps everything in
    /// (UICommon/CommandLineParse.cpp); named outright, no setting of
    /// another Dolphin's in the registry can send it elsewhere
    /// (`UICommon::SetUserDirectory`). A Wii game starts with the GameCube
    /// ports Omoio drives empty (controllers.rs, `gamecube_ports_off`), and
    /// any game in the Game language picked in Omoio, if one is
    /// (`language_args`). With a friend it is told of Omoio's pad server
    /// (`friends_server`), which `controllers::put_back` stops when the start
    /// fails.
    fn launch(&self, app: &AppHandle, game: &Game) -> Result<crate::process_watch::Launched, String> {
        let exe = install::exe_path(app)?;
        if !exe.is_file() {
            return Err("Install Dolphin first, in Settings, under Emulators. Then you can play.".to_string());
        }
        if !game.path.exists() {
            return Err("This game isn't where it was. Reconnect the drive it's on.".to_string());
        }
        let toy = self.plugged_in(app, game);
        let user = install::user_dir(app)?;
        let mut command = install::command(&exe);
        command.arg("--user").arg(&user);
        if self.console == Console::Wii {
            // Read only to see which ports hold a standard pad, so a file
            // that can't be read counts as Dolphin's defaults.
            let dolphin_ini = ini::read(&user.join("Config").join("Dolphin.ini")).unwrap_or_default();
            command.args(controllers::gamecube_ports_off(&dolphin_ini));
            let own_remotes = controllers::own_remotes(app);
            let bluetooth = own_remotes.contains(&true) && crate::pads::has_bluetooth();
            if own_remotes.contains(&true) {
                let radio = if bluetooth { "a" } else { "no" };
                crate::omoio_log::line(&format!("Dolphin: looks for the players' own Wii Remotes; Windows has {radio} Bluetooth radio"));
            }
            command.args(controllers::look_for_remotes(&own_remotes, bluetooth));
            if crate::core::figures::is_skylanders(&game.title) {
                command.args(own_portal_args(&dolphin_ini, crate::own_portal::picked(app, &game.title_id)));
            }
        }
        // Served only with a friend in the game or an older pad (`prepare`).
        if crate::dsu::is_serving() {
            // A file that can't be read is taken as no servers of the player's.
            let own = ini::read(&user.join("Config").join("DSUClient.ini")).unwrap_or_default();
            command.args(controllers::friends_server(&own, crate::dsu::PORT));
        }
        crate::omoio_log::line(&settings::sound_line(&ini::read(&user.join("Config").join("Dolphin.ini")).unwrap_or_default()));
        if toy.is_some() {
            command.env("QT_QPA_PLATFORM", portal::QT_PLATFORM);
        } else {
            command.arg("--batch");
        }
        let library = app
            .path()
            .data_dir()
            .map(|dir| Library::load(&dir.join("Omoio").join("library.json")))
            .unwrap_or_default();
        let discs = discs(game, library.games());
        if discs.len() > 1 {
            // Dolphin changes discs by itself only when this is on, and it
            // is off as it ships (`MAIN_AUTO_DISC_CHANGE`,
            // Core/Config/MainSettings.cpp). Set here, it holds for this
            // game alone and is never saved (`CommandLineConfigLayerLoader`).
            command.arg("--config").arg("Dolphin.Core.AutoDiscChange=True");
        }
        let omoio = app.path().data_dir().map(|dir| dir.join("Omoio").join("settings.json"));
        let game_language = omoio.ok().and_then(|file| crate::core::settings::Settings::load(&file).game_language);
        command.args(language_args(self.console, game_language.as_deref()));
        for disc in discs {
            command.arg("--exec").arg(disc);
        }
        let child = command.spawn().map_err(|e| e.to_string())?;
        // Before `child` is dropped as this returns, which closes the
        // handle the spawn gave it.
        let launched = crate::process_watch::Launched::from_child(&child);
        crate::dsu::follow(launched.pid);
        match toy {
            Some(Toy::Skylanders) => portal::prepare(launched.pid),
            Some(Toy::Infinity) => infinity::prepare(launched.pid),
            _ => {}
        }
        Ok(launched)
    }

    /// Dolphin writes a figure on the portal through a buffer it never
    /// empties by itself: each of the game's writes reaches the file only
    /// with the next one, or as Dolphin quits (`SkylanderPortal::WriteBlock`
    /// in Core/IOS/USB/Emulated/Skylanders/Skylander.cpp, `SkylanderFigure::Save`,
    /// `IOFile::WriteArray` in Common/IOFile.h). A figure on the Infinity
    /// Base is written the same way, the whole file again at each of the
    /// game's writes, which reaches it with the next write, when the figure
    /// is taken off, or as Dolphin quits (`InfinityBase::WriteBlock`,
    /// `InfinityFigure::Save` and `InfinityBase::RemoveFigure`,
    /// Core/IOS/USB/Emulated/Infinity.cpp lines 513 to 539, 944 to 951 and
    /// 643 to 652, Dolphin 2609a, read 4 November 2026). A GameCube memory
    /// card is written a second after the game's last change, or as the game
    /// stops (`GCMemcardDirectory`, Core/HW/GCMemcard/GCMemcardDirectory.cpp).
    /// Ended at once, Dolphin would lose them all.
    fn ask_to_close(&self, pid: u32) -> bool {
        portal::ask_to_close(pid)
    }

    fn detect_version(&self, app: &AppHandle) -> Option<String> {
        install::detect_version(app)
    }

    fn takes_a_friend(&self, app: &AppHandle, game: &Game, way: Way) -> Result<Seat, String> {
        install::detect_version(app).ok_or("Install Dolphin first, in Settings, under Emulators.")?;
        let own = crate::controllers::current(app, &game.title_id, &crate::pads::connected()).own;
        controllers::taken_in_dolphin(app, self.console, &game.title_id, way, own)?;
        super::friend::can_pass(app, &game.title_id, way)?;
        Ok(Seat { plays_with: controllers::friend_plays_with(self.console, way, remote(app, &game.title_id)) })
    }

    fn log_file(&self, app: &AppHandle) -> Option<PathBuf> {
        install::user_dir(app).ok().map(|user| log::path(&user))
    }

    fn refused_start(&self, app: &AppHandle, since: std::time::SystemTime) -> Option<String> {
        log::refusal(&install::user_dir(app).ok()?, self.console, since).map(str::to_string)
    }

    fn held_up(&self, app: &AppHandle, since: std::time::SystemTime, waited: std::time::Duration) -> Option<String> {
        log::held_up(&install::user_dir(app).ok()?, since, waited).then(|| HELD_UP.to_string())
    }

    fn start_got_to(&self, app: &AppHandle, since: std::time::SystemTime) -> Option<String> {
        Some(log::got_to(&install::user_dir(app).ok()?, since))
    }

    fn is_game_window(&self, title: &str) -> bool {
        portal::is_game_title(title)
    }

    fn tidy_window(&self, pid: u32, _game: isize) {
        portal::tidy(pid);
    }

    fn close_after_game(&self, pid: u32) -> bool {
        portal::close_after_game(pid)
    }

    /// Omoio's menus keep the game deaf by taking the keyboard from its
    /// window, since Dolphin reads the pad only while its game's window is in
    /// front (`BackgroundInput` off, settings.rs). When it may hear again,
    /// the game gets the keyboard back if one of Dolphin's own windows has
    /// it, as the portal's file windows take it.
    fn hush(&self, pid: u32, hushed: bool) -> Result<(), String> {
        if !hushed {
            portal::give_back_to_game(pid);
        }
        Ok(())
    }

    fn catalogue(&self, app: &AppHandle) -> Option<Vec<crate::core::catalogue::Entry>> {
        compat::entries(app, self.console)
    }

    fn refresh_catalogue<'a>(
        &'a self,
        app: &'a AppHandle,
        cancel: &'a AtomicBool,
    ) -> futures_util::future::BoxFuture<'a, Result<usize, String>> {
        Box::pin(compat::refresh(app, self.console, cancel))
    }

    /// The Dolphin wiki's ratings, which Dolphin's compatibility list is made
    /// from, as a list for each console.
    fn catalogue_source(&self) -> Option<(&'static str, &'static str)> {
        Some(compat::source(self.console))
    }

    /// The patches and codes Dolphin comes with for the game, for the disc's
    /// revision as Dolphin matches them (packs.rs), and its graphics mods
    /// that change the game (mods.rs).
    fn community_packs(&self, app: &AppHandle, title_id: &str, game: Option<&Game>) -> Packs {
        packs::view(app, title_id, game.and_then(revision))
    }

    fn set_community_pack(&self, app: &AppHandle, game: &Game, change: &PackChange) -> Result<(), String> {
        packs::set(app, &game.title_id, revision(game), change)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepared_graphics_every_game_shares_stay() {
        let files = [
            "Cache/SSPP52.uidcache",
            "Cache/SXAP52.uidcache",
            "Cache/Shaders/D3D-gs-2461FF40.cache",
            "Cache/Shaders/D3D-specialized-ps-SSPP52-2461FF40.cache",
            "Cache/Shaders/D3D-specialized-vs-SSPP52-2461FF40.cache",
            "Cache/Shaders/D3D-specialized-vs-SXAP52-2461FF40.cache",
            "Wii/title/00010000/53535050/data/save.bin",
        ];
        let tree = crate::prepared_graphics::testing::Tree::new("dolphin", &files);
        for no_id in ["", "SSPP5", "......", "../../D2"] {
            assert_eq!(prepared_graphics(&tree.0, no_id).clear(), Ok(0), "{no_id:?}");
        }
        assert_eq!(tree.left(), files);
        assert_eq!(prepared_graphics(&tree.0, "SSPP52").clear(), Ok(12));
        assert_eq!(tree.left(), [files[1], files[2], files[5], files[6]]);
        // A second disc's are the first's.
        assert_eq!(prepared_graphics(&tree.0, "SXAP52D2").clear(), Ok(8));
    }

    #[test]
    fn the_real_portal_is_passed_through_only_where_it_is_played_on() {
        let args = |ini: &str, own| own_portal_args(ini, own).pop();
        let listed = "[USBPassthrough]\r\nDevices = 057e:0306, 1430:0150\r\n";
        let without = "[USBPassthrough]\r\nDevices = 057e:0306\r\n";
        assert_eq!(args("", true).as_deref(), Some("Dolphin.USBPassthrough.Devices=1430:0150"));
        assert_eq!(args(without, true).as_deref(), Some("Dolphin.USBPassthrough.Devices=057e:0306,1430:0150"));
        assert_eq!(args(listed, true), None, "it is there already");
        // Omoio's portal is played on, so the game gets that one alone.
        assert_eq!(args(listed, false).as_deref(), Some("Dolphin.USBPassthrough.Devices=057e:0306"));
        assert_eq!(args(without, false), None);
    }

    #[test]
    fn a_wad_inside_another_game_is_that_games_own_file() {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        assert!(channel_refusal(&names(&["D:\\Channel.wad"])).is_some());
        assert!(channel_refusal(&names(&["Download/Channel.wad", "Download/readme.txt"])).is_some());
        assert_eq!(channel_refusal(&names(&["Doom/PS3_GAME/PARAM.SFO", "Doom/PS3_GAME/USRDIR/doom.wad"])), None);
        assert_eq!(channel_refusal(&names(&["Game\\meta\\meta.xml", "Game\\content\\a.wad"])), None);
        assert_eq!(channel_refusal(&names(&["Game/files/a.wad", "Game/sys/main.dol"])), None);
        assert_eq!(channel_refusal(&names(&["Game.iso", "extra.wad"])), None);
    }

    #[test]
    fn a_disc_unpacked_in_a_folder_of_its_own_is_found() {
        use crate::backends::EmulatorBackend;
        let dir = std::env::temp_dir().join(format!("omoio-dolphin-inside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut boot = vec![0u8; 0x440];
        boot[..6].copy_from_slice(b"SSPP52");
        boot[0x18..0x1C].copy_from_slice(&[0x5D, 0x1C, 0x9E, 0xA3]);
        boot[0x20..0x24].copy_from_slice(b"Game");
        let unpacked = |at: &str| {
            let sys = dir.join(at).join("sys");
            std::fs::create_dir_all(&sys).unwrap();
            std::fs::write(sys.join("boot.bin"), &boot).unwrap();
            std::fs::write(sys.join("main.dol"), b"x").unwrap();
        };
        unpacked("Game/DATA");
        assert_eq!(find(&dir).unwrap().0, dir.join("Game"));
        assert!(!WII.is_game_folder(&dir), "a scan goes on into the folder it is in");
        assert!(WII.is_game_folder(&dir.join("Game")));
        unpacked("Second");
        assert!(find(&dir).is_none(), "two is not clear");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_disc_is_known_by_its_game_and_number() {
        assert_eq!(disc_of("GLMP01"), Some(("GLMP01", 1)));
        assert_eq!(disc_of("GLMP01D2"), Some(("GLMP01", 2)));
        assert_eq!(disc_of("GLMP0"), None);
        assert_eq!(disc_of("GLMP01X2"), None);
    }

    #[test]
    fn every_disc_of_a_game_goes_to_dolphin_the_one_started_first() {
        let dir = std::env::temp_dir().join(format!("omoio-dolphin-discs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let entry = |console, title_id: &str, file: &str| {
            let path = if file.is_empty() { PathBuf::new() } else { dir.join(file) };
            if !file.is_empty() {
                std::fs::write(&path, b"").unwrap();
            }
            Game {
                console,
                title_id: title_id.to_string(),
                title: String::new(),
                version: None,
                update_version: None,
                path,
                size_bytes: 0,
            }
        };
        let library = vec![
            entry(Console::GameCube, "GLMP01", "first.iso"),
            entry(Console::GameCube, "GLMP01D2", "second.iso"),
            entry(Console::GameCube, "GLMP01D3", "third.iso"),
            entry(Console::GameCube, "GALE01", "another.iso"),
            entry(Console::Wii, "GLMP01D4", "wii.iso"),
            entry(Console::GameCube, "GLMP01D5", ""),
        ];
        let names = |started: usize| -> Vec<String> {
            discs(&library[started], &library)
                .iter()
                .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(names(0), ["first.iso", "second.iso", "third.iso"]);
        assert_eq!(names(1), ["second.iso", "third.iso", "first.iso"]);
        assert_eq!(names(2), ["third.iso", "first.iso", "second.iso"]);
        assert_eq!(names(3), ["another.iso"], "a game of one disc");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_picked_language_goes_to_dolphin_for_the_run_alone() {
        let config = |setting: &str| vec!["--config".to_string(), setting.to_string()];
        assert_eq!(language_args(Console::Wii, Some("de")), config("SYSCONF.IPL.LNG=2"));
        assert_eq!(language_args(Console::GameCube, Some("de")), config("Dolphin.Core.SelectedLanguage=1"));
        assert_eq!(language_args(Console::Wii, Some("fr")), config("SYSCONF.IPL.LNG=3"));
        assert_eq!(language_args(Console::GameCube, Some("fr")), config("Dolphin.Core.SelectedLanguage=2"));
        assert_eq!(language_args(Console::Wii, Some("nl")), config("SYSCONF.IPL.LNG=6"));
        assert_eq!(language_args(Console::GameCube, Some("nl")), config("Dolphin.Core.SelectedLanguage=5"));
        assert_eq!(language_args(Console::Wii, Some("en-gb")), config("SYSCONF.IPL.LNG=1"));
        assert_eq!(language_args(Console::GameCube, Some("en-us")), config("Dolphin.Core.SelectedLanguage=0"));

        // A language the console hasn't got starts its games in English.
        assert_eq!(language_args(Console::Wii, Some("da")), config("SYSCONF.IPL.LNG=1"));
        assert_eq!(language_args(Console::GameCube, Some("ru")), config("Dolphin.Core.SelectedLanguage=0"));
        assert_eq!(language_args(Console::GameCube, Some("ja")), config("Dolphin.Core.SelectedLanguage=0"));

        // The default leaves Dolphin's own languages to it.
        assert!(language_args(Console::Wii, None).is_empty());
        assert!(language_args(Console::GameCube, None).is_empty());
        assert!(language_args(Console::Wii, Some("tlh")).is_empty(), "an id this Omoio doesn't know");

        for language in crate::core::language::LANGUAGES {
            for console in [Console::Wii, Console::GameCube] {
                let args = language_args(console, Some(language.id));
                assert_eq!(args.len(), 2, "{} on the {}", language.id, console.short());
                assert!(!args.concat().contains("OverrideRegionSettings"), "the disc's region still decides");
            }
        }
    }

    #[test]
    fn the_base_is_offered_on_the_wii_alone() {
        use crate::backends::EmulatorBackend;
        assert!(WII.features().infinity);
        assert!(!GAMECUBE.features().infinity);
        assert!(!WII.features().toypad && !GAMECUBE.features().toypad, "Dolphin has no Toy Pad");
        assert!(WII.features().portal && !GAMECUBE.features().portal, "the portal as before");
    }

    #[test]
    fn a_wii_game_gets_the_toy_it_is_played_with() {
        let game = |console, title_id: &str, title: &str| Game {
            console,
            title_id: title_id.to_string(),
            title: title.to_string(),
            version: None,
            update_version: None,
            path: PathBuf::new(),
            size_bytes: 0,
        };
        assert_eq!(WII.toy(&game(Console::Wii, "SSPE52", "Skylanders Spyro's Adventure")), Some(Toy::Skylanders));
        assert_eq!(WII.toy(&game(Console::Wii, "SKYE52", "Skylanders Giants")), Some(Toy::Skylanders));
        // The base menu is left out on the Wii in this release (Bertram, 4
        // November 2026), so Disney Infinity starts as it did in 0.3.4, with
        // no base, though it is known for the game it is.
        assert_eq!(toys::toy_of(Console::Wii, "SQIE4Q", "Disney Infinity"), Some(Toy::Infinity));
        assert_eq!(WII.toy(&game(Console::Wii, "SQIE4Q", "Disney Infinity")), None);
        assert_eq!(WII.toy(&game(Console::Wii, "RMCE01", "Mario Kart Wii")), None);
        assert_eq!(GAMECUBE.toy(&game(Console::GameCube, "GALE01", "Super Smash Bros. Melee")), None);
    }

    #[test]
    fn only_the_wiis_infinity_base_is_worked_through_the_toy_calls() {
        use crate::backends::EmulatorBackend;
        let refused = Err(crate::backends::NO_TOY.to_string());
        assert_eq!(WII.toy_places(0, Toy::ToyPad), refused);
        assert_eq!(WII.toy_places(0, Toy::Skylanders), refused, "the portal has calls of its own");
        assert_eq!(GAMECUBE.toy_places(0, Toy::Infinity), refused);
        assert_eq!(GAMECUBE.toy_remove(0, Toy::Infinity, 0), refused);
        assert!(WII.toy_load(0, Toy::Infinity, 9, Path::new("C:\\Figures\\Woody.bin")).is_err(), "no tenth place");
    }

    #[test]
    fn a_wii_games_save_banner_is_found_by_its_id_alone() {
        let user = Path::new("User");
        let banner = user.join("Wii").join("title").join("00010000/53535050").join("data").join("banner.bin");
        assert_eq!(save_banner(user, "SSPP52"), Some(banner));
        assert_eq!(save_banner(user, "SSPP52D2"), save_banner(user, "SSPP52"), "a second disc's save is the game's");
        assert_eq!(save_banner(user, "SS-P52"), None);
    }

    #[test]
    fn a_bin_is_read_only_when_picked_and_only_its_header_makes_it_a_disc() {
        use crate::backends::EmulatorBackend;
        let dir = std::env::temp_dir().join(format!("omoio-dolphin-bin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // A GameCube disc's header: its id, the GameCube's word and a title.
        let mut header = vec![0u8; 0x440];
        header[..6].copy_from_slice(b"GALE01");
        header[0x1C..0x20].copy_from_slice(&0xC233_9F3Du32.to_be_bytes());
        header[0x20..0x25].copy_from_slice(b"Melee");
        let game = dir.join("melee.bin");
        std::fs::write(&game, &header).unwrap();
        let (path, found) = find(&game).unwrap();
        assert_eq!((path, found.game_id.as_str()), (game.clone(), "GALE01"));
        assert!(GAMECUBE.recognises(&game));
        assert!(!WII.recognises(&game));
        // In a folder, where any file may be named so, it isn't looked at.
        assert!(find(&dir).is_none());
        // Nor is a .bin with no disc's header, such as a Wii save's banner.
        let banner = dir.join("banner.bin");
        std::fs::write(&banner, vec![0u8; 0x440]).unwrap();
        assert!(find(&banner).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
