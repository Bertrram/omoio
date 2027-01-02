//! Everything specific to one emulator lives behind `EmulatorBackend`.
//!
//! Each game records its console, and the console picks the backend. Import,
//! launch and cover art go through here, so adding an emulator means adding an
//! implementation and a line in `all`, not touching the library or a screen.

pub mod azahar;
pub mod cemu;
pub mod dolphin;
pub mod friend;
pub mod old_places;
pub mod portal_ipc;
pub mod processes;
#[cfg_attr(not(windows), path = "../linux/qt.rs")]
pub mod qt;
pub mod rpcs3;

use crate::core::community::{is_more_frames, AddedPack, DroppedPack, MadeFigures, Pack, PackChange, Packs};
use crate::core::console::{Console, Features};
use crate::core::coop::turns::Way;
use crate::core::dimensions::PadLight;
use crate::core::game_settings::{Chosen, GameSettings, Lighter};
use crate::core::import_warning::Imported;
use crate::core::library::Game;
use crate::core::figures::Character;
use crate::core::pad_layout::{Pad, Player};
use crate::core::picture::{Picture, Screen};
use crate::core::toys::{Toy, ToyFigure};
use crate::core::trophies::Trophies;
use crate::prepared_graphics::Prepared;
use crate::process_watch::Launched;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::AppHandle;
#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
#[cfg(windows)]
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{IsHungAppWindow, PostMessageW, WM_CLOSE};
#[cfg(not(windows))]
use crate::linux::HWND;

/// A file an install needs only while it runs, deleted however it ends, so a
/// failed one doesn't go on filling the drive. Made before the file is
/// opened, so the file is closed again by then.
pub struct Temporary(pub PathBuf);

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// What an install says when a file of the emulator's couldn't be written.
/// Windows' own words go to Omoio's log.
pub fn not_written(emulator: &str, why: &std::io::Error) -> String {
    crate::omoio_log::line(&format!("{emulator}: couldn't write its files: {why}"));
    if why.kind() == std::io::ErrorKind::StorageFull {
        "The drive Omoio is on is full. Free some room and try again.".to_string()
    } else {
        "Couldn't write the files. Another program, such as a virus scanner, may be in the way. Try again.".to_string()
    }
}

/// The same for unpacking, which can also find the archive damaged. Only
/// Windows gives an error a number: the zip and 7z readers' own have none.
pub fn not_unpacked(emulator: &str, why: &std::io::Error) -> String {
    if why.raw_os_error().is_some() {
        return not_written(emulator, why);
    }
    crate::omoio_log::line(&format!("{emulator}: couldn't unpack the download: {why}"));
    format!("The {emulator} download is damaged. Try again.")
}

/// The same for a .7z, whose reader wraps what Windows said.
pub fn not_unpacked_7z(emulator: &str, why: sevenz_rust2::Error) -> String {
    match why {
        sevenz_rust2::Error::Io(why, _) | sevenz_rust2::Error::FileOpen(why, _) => not_unpacked(emulator, &why),
        other => not_unpacked(emulator, &std::io::Error::other(other.to_string())),
    }
}

/// What a console says that a friend can't play along on.
pub const NO_FRIENDS_YET: &str = "Playing with a friend doesn't work on this console yet.";

/// The place in a game a friend plays in.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Seat {
    /// The controller it has, as the host has it set up, in words for the
    /// host: "Player 2 has a Wii U Pro Controller."
    pub plays_with: String,
}

/// An update or add-ons for a game, which the player has themselves and
/// which go in the emulator's storage beside the game (game_extras.rs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extra {
    /// Its folder, empty for one still in an archive.
    pub root: PathBuf,
    pub kind: ExtraKind,
    /// The id its game goes by in the emulator, and the name it gives it.
    pub game_id: String,
    pub title: String,
    /// `None` when part of it is missing, so the emulator can't use it, or
    /// when it can't be read before it is unpacked.
    pub version: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtraKind {
    Update,
    AddOns,
}

/// Whom a running game asks for a figure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asking {
    /// The emulator hasn't answered yet.
    NotYet,
    Nobody,
    /// Counted from 1.
    Player(usize),
}

pub trait EmulatorBackend: Sync {
    fn console(&self) -> Console;

    /// The emulator's own name, for the Emulators screen and for messages
    /// about updating it.
    fn name(&self) -> &'static str;

    /// The newest official release, in the form `detect_version` reports, so
    /// the two can be compared. Boxed for the same reason as
    /// `refresh_catalogue`; `'static` because it borrows nothing.
    fn newest_version(&self, app: &AppHandle) -> futures_util::future::BoxFuture<'static, Result<String, String>>;

    /// Whether the player chose the release installed over the one Omoio
    /// would update to, so no update replaces it.
    fn stays_as_it_is(&self, _app: &AppHandle) -> bool {
        false
    }

    /// Whether the emulator's own release is the one installed. `None` where
    /// Omoio has no build of its own to put there instead.
    fn on_official(&self, _app: &AppHandle) -> Option<bool> {
        None
    }

    /// Whether a faster build of Omoio's own that is still being tested is the
    /// one installed. `None` where it isn't and there is none to switch to.
    fn on_faster(&self, _app: &AppHandle) -> Option<bool> {
        None
    }

    /// Whether the player went back to Omoio's earlier build. `None` where
    /// there is none to go back to.
    fn on_earlier(&self, _app: &AppHandle) -> Option<bool> {
        None
    }

    /// The program of Omoio's own copy of the emulator, there or not.
    fn exe(&self, app: &AppHandle) -> Result<PathBuf, String>;

    /// Whether Omoio's own copy of the emulator is running, in a game or
    /// opened by itself, as Dolphin is for RetroAchievements.
    fn is_running(&self, app: &AppHandle) -> bool {
        self.exe(app).is_ok_and(|exe| processes::running(&exe))
    }

    fn features(&self) -> Features;

    /// Whether this looks like one of this console's dumps. It must not
    /// measure the dump, or read more of it than the few bytes that say what
    /// it is: every backend is asked about every import.
    fn recognises(&self, path: &Path) -> bool;

    fn identify(&self, path: &Path) -> Result<Game, String>;

    /// Whether the emulator runs on Microsoft's Visual C++ runtime, which
    /// takes administrator rights to put in.
    fn needs_vc_runtime(&self) -> bool {
        true
    }

    /// Whether a file, by its name alone, is a whole game of this console's
    /// that a scan of a drive should take, such as a Wii U .wua. A scan meets
    /// thousands of files, so this must not open them.
    fn is_game_file(&self, _name: &str) -> bool {
        false
    }

    /// The id Omoio gave this game up to 0.4.0, where that was another one.
    /// A game in the library keeps the id it came in with.
    fn older_id(&self, _game: &Game) -> Option<String> {
        None
    }

    /// Whether this very folder is one of this console's games, unpacked, and
    /// not a folder one lies in. A scan asks it of every folder it meets.
    fn is_game_folder(&self, folder: &Path) -> bool;

    /// Whether `found`, which the player picked, is the library's game `had`,
    /// to play from its new place.
    fn is_same_game(&self, had: &Game, found: &Game) -> bool {
        had.title_id == found.title_id
    }

    /// Which of this console's games an archive holds, from the one small
    /// file in it that says, so it is known before anything is unpacked.
    /// `read` gives a file by its name in `names`, or `None` when getting it
    /// out would mean unpacking much of the archive.
    fn identify_packed(&self, _names: &[String], _read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<Imported> {
        None
    }

    /// The update or add-ons in this folder, for an emulator Omoio can put
    /// them in.
    fn extra(&self, _path: &Path) -> Option<Extra> {
        None
    }

    /// The same for an archive, read as `identify_packed` reads one.
    fn extra_packed(&self, _names: &[String], _read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<Extra> {
        None
    }

    /// Whether an archive holds an update or add-ons beside a game, or several
    /// titles, where `identify` would answer `SEVERAL_GAMES` once it is out.
    fn several_packed(&self, _names: &[String], _read: &dyn Fn(&str) -> Option<Vec<u8>>) -> bool {
        false
    }

    /// Which game in the library an extra is for and the folder it goes in,
    /// or why it can't go in.
    fn extra_target(&self, _app: &AppHandle, _extra: &Extra, _library: &[Game]) -> Result<(Game, PathBuf), String> {
        Err("This emulator takes no updates from Omoio.".to_string())
    }

    /// What is in the emulator's storage for a game now.
    fn extras(&self, _app: &AppHandle, _game: &Game) -> Vec<Extra> {
        Vec::new()
    }

    /// Why Omoio doesn't take them out itself, when the storage isn't only its
    /// own emulator's.
    fn extras_elsewhere(&self, _app: &AppHandle) -> Option<&'static str> {
        None
    }

    /// Clears what the emulator remembers of an extra Omoio took out.
    fn extra_removed(&self, _app: &AppHandle, _extra: &Extra) {}

    /// The id of the one game of this console's an archive holds, or why it
    /// can't be taken, from the start of its one large file. `read` gives
    /// that much of a file by its name in `names`, or `None` when it can't be
    /// had without unpacking. `None` when the archive has to be unpacked to
    /// tell.
    fn packed_start(
        &self,
        _names: &[String],
        _read: &dyn Fn(&str, usize) -> Option<Vec<u8>>,
    ) -> Result<Option<String>, String> {
        Ok(None)
    }

    /// Why a dump with these file names cannot be taken, when it is one of
    /// this console's in a form that needs something the user has not given.
    /// Asked with only the names, so an archive is answered before anything
    /// is unpacked.
    fn refuses(&self, _app: &AppHandle, _names: &[String]) -> Option<String> {
        None
    }

    /// The game's own picture, as the bytes of a PNG file: the one its dump
    /// ships, or, when the dump can't be read, one the emulator keeps for it.
    /// Bytes rather than a path, because the picture may be in a form the
    /// webview can't show and is turned into a PNG first, as a Wii U game's
    /// is.
    fn icon(&self, app: &AppHandle, game: &Game) -> Option<Vec<u8>>;

    /// Why the game most likely won't play from the files it has now: a file
    /// that is gone, or one shorter than it says itself that it is. Worded for
    /// the player. Asked at every Play, so it looks at names, lengths and the
    /// tables an image keeps of what is in it, and never goes through the
    /// dump. `None` when nothing is known to be missing, which doesn't make a
    /// copy a good one, and for a file that can't be read just now.
    fn missing_file(&self, _game: &Game) -> Option<String> {
        None
    }

    /// The files this game is kept in, for reading every one of them: the one
    /// file or the folder, and the other parts of an image split into several.
    fn files(&self, game: &Game) -> Vec<PathBuf> {
        vec![game.path.clone()]
    }

    /// Whether the player told the emulator itself to hand games a real
    /// Skylanders portal. False where it needs no telling.
    fn lists_real_portal(&self, _app: &AppHandle) -> bool {
        false
    }

    /// The graphics it prepared for `game`, which it makes again when they
    /// are gone. Never what it takes minutes to make again, what every game
    /// shares, or a save.
    fn prepared_graphics(&self, _app: &AppHandle, _game: &Game) -> Prepared {
        Prepared::default()
    }

    /// Gets anything the emulator needs ready before `game` starts, apart
    /// from the controller layout, which `write_layout` hands over. An error
    /// is why the game can't start as it should, worded for the person
    /// about to play. `screen_rate` is the most the screen Omoio is on shows
    /// a second, where Windows says.
    fn prepare(&self, _app: &AppHandle, _game: &Game, _screen_rate: Option<u32>) -> Result<(), String> {
        Ok(())
    }

    /// The figures on the running game's toy portal, by slot, empty where
    /// there is none. `pid` is the emulator's process.
    fn portal_figures(&self, _pid: u32) -> Result<Vec<String>, String> {
        Err(NO_PORTAL.to_string())
    }

    /// Puts the figure in `figure` on the portal in `slot`, counted from 0,
    /// and returns what the portal holds afterwards.
    fn portal_load(&self, _pid: u32, _slot: usize, _figure: &Path) -> Result<Vec<String>, String> {
        Err(NO_PORTAL.to_string())
    }

    /// Takes the figure in `slot` off the portal, and returns what is left.
    fn portal_clear(&self, _pid: u32, _slot: usize) -> Result<Vec<String>, String> {
        Err(NO_PORTAL.to_string())
    }

    /// Every character the emulator's own figure maker can make.
    fn portal_characters(&self, _pid: u32, _game: Option<crate::core::figures::Game>) -> Result<Listed<Character>, String> {
        Err(NO_PORTAL.to_string())
    }

    /// The version the figure maker's list last changed in, for `version` of
    /// the emulator, so a list kept from any since is not read again.
    fn figures_as_of(&self, version: &str) -> String {
        version.to_string()
    }

    /// Whether the emulator's figure maker lists its characters with their
    /// numbers, for `portal_characters` to read. One that makes a figure
    /// from any numbers but names them alone gives `portal_characters` only
    /// the figures Omoio could learn from it, and is offered the characters
    /// Omoio read from the other emulators' makers beside them.
    fn lists_characters(&self, _game: Option<crate::core::figures::Game>) -> bool {
        true
    }

    /// Has the emulator's figure maker make a figure of `character` into
    /// `file` and put it on the portal in `slot`. Returns what the portal
    /// holds afterwards.
    fn portal_create(&self, _pid: u32, _slot: usize, _character: &Character, _file: &Path) -> Result<Vec<String>, String> {
        Err(NO_PORTAL.to_string())
    }

    /// Whether a figure can go on and come off with none of the emulator's
    /// windows, so it may happen while the game is played (runs.rs).
    fn portal_is_quiet(&self, _pid: u32) -> bool {
        false
    }

    /// Makes a figure of `character` into `file` without putting it on the
    /// portal. `false` for an emulator that can't, whose figures are made by
    /// `portal_create` alone.
    fn portal_make(&self, _pid: u32, _character: &Character, _file: &Path) -> Result<bool, String> {
        Ok(false)
    }

    /// Whether the emulator running as `pid` can make a figure for a friend
    /// (coop/visitors.rs): with `portal_make`, or with `portal_create` and
    /// taking it off again.
    fn portal_makes(&self, _pid: u32) -> bool {
        false
    }

    /// Gets the emulator's own portal window open as the portal menu opens,
    /// before the game is hushed. An emulator that needs nothing leaves this.
    fn ready_portal(&self, _pid: u32) {}

    /// What each place of the running game's toy holds, the name the
    /// emulator shows, in place order, empty where nothing is: nine for
    /// Disney Infinity's base, seven for LEGO Dimensions' Toy Pad. `toy` is
    /// never Skylanders, whose portal has `portal_figures`.
    fn toy_places(&self, _pid: u32, _toy: Toy) -> Result<Vec<String>, String> {
        Err(NO_TOY.to_string())
    }

    /// Puts the figure in `figure` in `place` of the toy, counted from 0,
    /// and returns what the places hold afterwards.
    fn toy_load(&self, _pid: u32, _toy: Toy, _place: usize, _figure: &Path) -> Result<Vec<String>, String> {
        Err(NO_TOY.to_string())
    }

    /// Takes the figure in `place` off the toy, and returns what is left.
    fn toy_remove(&self, _pid: u32, _toy: Toy, _place: usize) -> Result<Vec<String>, String> {
        Err(NO_TOY.to_string())
    }

    /// Every figure the emulator's own figure maker makes for the toy, with
    /// its number and, for Disney Infinity, its series. For the Toy Pad, the
    /// vehicles and gadgets too, which name a tag the game wrote one to; the
    /// menu makes none of them.
    fn toy_list(&self, _app: &AppHandle, _pid: u32, _toy: Toy) -> Result<Listed<ToyFigure>, String> {
        Err(NO_TOY.to_string())
    }

    /// Has the emulator's figure maker make `figure` into `file` and put it
    /// in `place` of the toy. Returns what the places hold afterwards.
    fn toy_create(&self, _pid: u32, _toy: Toy, _place: usize, _figure: &ToyFigure, _file: &Path) -> Result<Vec<String>, String> {
        Err(NO_TOY.to_string())
    }

    /// Gets the emulator's own window for the toy open as the toy's menu
    /// opens, out of sight, as `ready_portal` does for the portal. An
    /// emulator that needs nothing leaves this.
    fn ready_toy(&self, _pid: u32, _toy: Toy) {}

    /// Moves the figure in `from` of the running game's Toy Pad to `to`,
    /// both counted from 0, as a player lifts a figure and puts it down on
    /// another place, and returns what the places hold afterwards. `to` is
    /// empty, or is `from` itself to lift the figure and put it back.
    fn toypad_move(&self, _pid: u32, _from: usize, _to: usize) -> Result<Vec<String>, String> {
        Err(NO_TOYPAD.to_string())
    }

    /// The light the game last asked of each of the Toy Pad's three pads,
    /// centre, left and right. `None` where the emulator can't say. Asked
    /// over and over while the menu is open, so it opens no window.
    fn toypad_lights(&self, _pid: u32) -> Option<[PadLight; 3]> {
        None
    }

    /// Whether the game titled `title` takes the figures this emulator's
    /// figure maker makes for it, and the pack that lets it when it checks
    /// them. An emulator whose games take them as they are leaves this.
    fn made_figures(&self, _app: &AppHandle, _title: &str) -> MadeFigures {
        MadeFigures::default()
    }

    /// A copy of the game whose files Omoio can read, for the figures'
    /// pictures: decrypted, as an archive or an unpacked folder. `title_of`
    /// says which game such an archive holds, so another game's is never
    /// taken. `None` when there is no such copy.
    fn readable_copy(&self, _app: &AppHandle, _game: &Game, _title_of: &dyn Fn(&Path) -> Option<String>) -> Option<PathBuf> {
        None
    }

    /// The room a readable copy of the game would take, when there may be
    /// none and the emulator can make one: about the size of the game, or
    /// of the few files the picture reader needs where the emulator copies
    /// only those. `None` when the game's own files are read as they are,
    /// or the emulator can't make a copy.
    fn copy_size(&self, _game: &Game) -> Option<u64> {
        None
    }

    /// Has the emulator make a readable copy of the game inside the empty
    /// folder `into`, for the figures' pictures, and returns the copy for the
    /// picture reader: an archive or a folder in there. `progress` hears how
    /// far it is, out of 100, and `cancel` stops it.
    fn make_copy(
        &self,
        _app: &AppHandle,
        _game: &Game,
        _into: &Path,
        _progress: &dyn Fn(u32),
        _cancel: &AtomicBool,
    ) -> Result<PathBuf, String> {
        Err("This emulator can't make a copy of the game.".to_string())
    }

    /// What this console calls each place on a pad, for the Controller
    /// screen. A place the emulator cannot use is left out.
    fn button_names(&self) -> &'static [(&'static str, &'static str)];

    /// `button_names` in one game, for an emulator that plays some games
    /// with another controller. An empty `title_id` is every game.
    fn game_button_names(&self, _app: &AppHandle, _title_id: &str) -> Vec<(&'static str, &'static str)> {
        self.button_names().to_vec()
    }

    /// What a player does in this game and on which button, for a page that
    /// lets them pick their own. Nothing for a game Omoio doesn't know.
    fn game_actions(&self, _app: &AppHandle, _game: &Game) -> Option<&'static crate::core::game_buttons::Actions> {
        None
    }

    /// What the game's own pictures of those buttons show the next time it
    /// starts. Nothing where they are always its own.
    fn button_pictures(&self, _app: &AppHandle, _game: &Game) -> Option<crate::core::game_buttons::ButtonPictures> {
        None
    }

    /// Whether the running game asks a player for a figure right now. `None`
    /// for an emulator or a game that can't tell, which isn't asked again.
    fn asks_for_figure(&self, _pid: u32, _title: &str) -> Option<Asking> {
        None
    }

    /// Writes the players' layout into the emulator's own files. An empty
    /// `title_id` is the layout for every game.
    fn write_layout(&self, app: &AppHandle, title_id: &str, players: &[Player]) -> Result<(), String>;

    /// `write_layout` as the game `title_id` is about to start, with `scope`
    /// the id of its own layout, or empty when it is on the one for every
    /// game.
    fn write_layout_to_start(&self, app: &AppHandle, _title_id: &str, scope: &str, players: &[Player]) -> Result<(), String> {
        self.write_layout(app, scope, players)
    }

    /// Which players use the console's own controller, connected to the PC, in
    /// place of their pad in every game. `None` for an emulator that has no
    /// such choice, or isn't installed.
    fn own_remotes(&self, _app: &AppHandle) -> Option<Vec<bool>> {
        None
    }

    /// Sets that for the player `at`, counted from 0.
    fn set_own_remote(&self, _app: &AppHandle, _at: usize, _own: bool) -> Result<(), String> {
        Err("This emulator can't do that.".to_string())
    }

    /// Why player 1 would have no pad in the emulator if a game started with
    /// these `players`, with `connected` the pads plugged in, worded for the
    /// person about to play. `None` when they have one.
    fn missing_first_player(&self, _app: &AppHandle, _players: &[Player], _connected: &[Pad]) -> Option<String> {
        None
    }

    /// The pads of these `players`, given to the game `title_id` as it
    /// starts, that play in it as soon as they are switched on, though they
    /// weren't then. A pad left out only has the player told to start the
    /// game again (`pads::plugged_since_start`).
    fn hears_later(&self, _app: &AppHandle, _title_id: &str, _players: &[Player]) -> Vec<Pad> {
        Vec::new()
    }

    /// Why a player's pad, plugged in, isn't reaching the game started for
    /// `title_id`, from what the emulator logged as it set its pads up,
    /// worded for the person playing. Asked once, a few seconds after the
    /// game's window appears. `None` when every pad was found, or the
    /// emulator can't say.
    fn unfound_pad(&self, _app: &AppHandle, _title_id: &str) -> Option<String> {
        None
    }

    /// Whether someone plays on the keyboard and mouse in a layout made in
    /// the emulator that a game plays on in place of Omoio's. `None` when it
    /// plays on Omoio's.
    fn made_layout_types(&self, _app: &AppHandle, _title_id: &str) -> Option<bool> {
        None
    }

    /// Takes a game's own layout out of the emulator's files.
    fn forget_layout(&self, _app: &AppHandle, _title_id: &str) -> Result<(), String> {
        Ok(())
    }

    /// Keeps a copy of a layout made in the emulator for one game, before
    /// Omoio's first for that game is written in its place.
    fn keep_layout(&self, _app: &AppHandle, _title_id: &str) -> Result<(), String> {
        Ok(())
    }

    /// Puts layouts made in the emulator back as they were, where Omoio
    /// changed one for a game. Asked when a game has ended and as Omoio
    /// starts.
    fn give_back_layouts(&self, _app: &AppHandle) {}

    /// Layouts the emulator had before Omoio kept its own, by title id, empty
    /// for every game.
    fn existing_layouts(&self, _app: &AppHandle) -> Vec<(String, Vec<Player>)> {
        Vec::new()
    }

    /// Whether Omoio sizes the emulator's picture for the machine
    /// (`tune_picture`). One whose picture is left as the emulator sets it
    /// says no, so its games start without the machine being looked over
    /// first.
    fn sizes_picture(&self) -> bool {
        true
    }

    /// Sizes the picture for this machine if it has not been. Returns the
    /// scale that applies, or `None` when the user already chose their own.
    /// The display is the one Omoio's window is on, in pixels.
    fn tune_picture(
        &self,
        app: &AppHandle,
        display_width: u32,
        display_height: u32,
        graphics_memory: u64,
    ) -> Result<Option<u32>, String>;

    /// Starts the game and returns the emulator's process: its id, and a
    /// handle to it opened while the spawned child still held its own
    /// (`Launched::from_child`), so the session reads how it ended.
    fn launch(&self, app: &AppHandle, game: &Game) -> Result<Launched, String>;

    /// Asks the emulator running as `pid` to stop its game and close, the
    /// way its own Stop does, and says whether it was asked. One that wasn't
    /// is ended at once.
    fn ask_to_close(&self, _pid: u32) -> bool {
        false
    }

    /// How long the emulator gets to close once asked.
    fn patience(&self) -> Patience {
        Patience { ask_again: Some(ASK_AGAIN), give_up: GIVE_UP }
    }

    /// Whether the emulator, asked to close, has put a question or a message
    /// up instead. Nobody is there to answer it, so it is ended.
    fn asks_back(&self, _pid: u32) -> bool {
        false
    }

    /// The installed version, or `None` when it is not installed.
    fn detect_version(&self, app: &AppHandle) -> Option<String>;

    /// How a friend could be player 2 of `game` while it runs as `pid`, when
    /// it was started without a place for them. `None` when it has to start
    /// again first.
    fn way_in(&self, _app: &AppHandle, _game: &Game, _pid: u32) -> Option<friend::WayIn> {
        None
    }

    /// Connects player 2 in the emulator running as `pid`, on the friend's pad
    /// Omoio already serves (`WayIn::Served`).
    fn connect_player_two(&self, _app: &AppHandle, _pid: u32) -> Result<(), String> {
        Err(NO_FRIENDS_YET.to_string())
    }

    /// What a friend's place in this game plays with, as the host has it set
    /// up, or why no friend can play along in it. Refused unless an emulator
    /// says it is ready for what comes from another PC.
    fn takes_a_friend(&self, _app: &AppHandle, _game: &Game, _way: Way) -> Result<Seat, String> {
        Err(NO_FRIENDS_YET.to_string())
    }

    /// Where the emulator writes the log of the session that just ran.
    fn log_file(&self, app: &AppHandle) -> Option<PathBuf>;

    /// The game's version as the emulator's log of a session gives it, for a
    /// game whose own files Omoio can't read.
    fn version_from_log(&self, _log: &str) -> Option<String> {
        None
    }

    /// Whether a window of the running emulator that has no owner, by its
    /// title, is the game's, for Omoio to take into its own window. Most
    /// emulators show no other window like it.
    fn is_game_window(&self, _title: &str) -> bool {
        true
    }

    /// Called again and again while a game runs, with the game's window, for
    /// anything the emulator puts on the screen that doesn't belong over the
    /// game.
    fn tidy_window(&self, _pid: u32, _game: isize) {}

    /// Called once the game's window has been gone for a while with no other
    /// in its place, so the game is over, for an emulator that would carry on
    /// out of sight after it. Says whether it was asked to close.
    fn close_after_game(&self, _pid: u32) -> bool {
        false
    }

    /// What to say while the emulator prepares a game it has never drawn
    /// anything of, when that takes minutes. `None` once it has drawn, so it
    /// is asked again to know when to stop saying it.
    fn first_start(&self, _app: &AppHandle, _title_id: &str) -> Option<String> {
        None
    }

    /// Why the emulator won't start the game it was started with `since`,
    /// worded for the person playing, when it has said so somewhere Omoio can
    /// read and will never open the game's window. Asked while waiting for
    /// that window.
    fn refused_start(&self, _app: &AppHandle, _since: std::time::SystemTime) -> Option<String> {
        None
    }

    /// What to say and suggest when the game's window hasn't come `waited`
    /// after the start `since`, or after the player last chose to wait, and
    /// the emulator is stuck before the game. The player then chooses to wait
    /// or to close it.
    fn held_up(&self, _app: &AppHandle, _since: std::time::SystemTime, _waited: std::time::Duration) -> Option<String> {
        None
    }

    /// How far a start whose game's window never came got, for the log kept
    /// of it.
    fn start_got_to(&self, _app: &AppHandle, _since: std::time::SystemTime) -> Option<String> {
        None
    }

    /// The name a game's own image gives it, for one imported under a name
    /// that doesn't say which game it is, before Omoio read that from the
    /// image: a Wii U disc's product code. Asked as the game starts. `None`
    /// keeps the name it has.
    fn title_from_image(&self, _game: &Game) -> Option<String> {
        None
    }

    /// Has the emulator hold the mouse in `game`'s window itself, for one
    /// whose mouse aiming needs more than the cursor kept inside the window
    /// (cursor.rs), and says whether that was done or isn't needed. Called
    /// with the game's window in front, until it says yes, once each time the
    /// window has been shown.
    fn hold_mouse(&self, _game: isize) -> bool {
        true
    }

    /// Lines about what Omoio did in the emulator while the game started as
    /// `pid` ran, added to the log kept of it once it has ended.
    fn session_notes(&self, _pid: u32) -> Vec<String> {
        Vec::new()
    }

    /// Keeps what a game's session, just over, says of where the game saves:
    /// its `log`, and what was written after it `began`. Done before its
    /// saves are copied.
    fn learn_saves(&self, _app: &AppHandle, _title_id: &str, _log: &str, _began: std::time::SystemTime) {}

    /// Stops the running game hearing the pad while one of Omoio's menus is
    /// over it, or lets it hear again. An emulator that needs nothing done,
    /// or can't be told, leaves this alone.
    fn hush(&self, _pid: u32, _hushed: bool) -> Result<(), String> {
        Ok(())
    }

    /// How large it draws this game, and the sizes to choose from on this
    /// screen. `None` where there is no choice to make.
    fn picture(&self, _app: &AppHandle, _game: &Game, _screen: &Screen) -> Option<Picture> {
        None
    }

    /// The folder for texture files of the player's own for this game, there
    /// yet or not, and how many of them the emulator would use. `None` where
    /// it takes none.
    fn own_textures(&self, _app: &AppHandle, _game: &Game) -> Option<(PathBuf, usize)> {
        None
    }

    /// Draws a game at one of the sizes `picture` offers, by its value,
    /// where the picture isn't one of the game's settings.
    fn set_picture(&self, _app: &AppHandle, _game: &Game, _value: &str) -> Result<(), String> {
        Err("This emulator's picture is one of the game's settings.".to_string())
    }

    /// Runs a game at one of the rates `game_settings` offers, `None` for the
    /// game's own.
    fn set_smooth(&self, _app: &AppHandle, _game: &Game, _rate: Option<u32>) -> Result<(), String> {
        Err("This game has no pack for more frames a second.".to_string())
    }

    /// The emulator's own settings for one game, for the settings sheet.
    fn game_settings(&self, _app: &AppHandle, _game: &Game) -> Result<GameSettings, String> {
        Err("This emulator has no settings of its own for a game.".to_string())
    }

    /// Saves only what was chosen. Choosing nothing puts the game back on
    /// the emulator's own settings.
    fn set_game_settings(&self, _app: &AppHandle, _game: &Game, _chosen: &Chosen) -> Result<(), String> {
        Err("This emulator has no settings of its own for a game.".to_string())
    }

    /// Settings of its own that can make this game lighter, as it is set
    /// now, for "Runs slowly?" (crate::slow). Only what its makers say costs
    /// speed or stops stutter, and only where it would change something.
    fn lighter(&self, _app: &AppHandle, _settings: &GameSettings) -> Vec<Lighter> {
        Vec::new()
    }

    /// A pack that is on and runs this game at more frames a second than it
    /// was made for: its name, and the pack as it is now. Never one that is
    /// on without the player asking.
    fn faster_pack(&self, app: &AppHandle, game: &Game) -> Option<(String, PackChange)> {
        let packs = self.community_packs(app, &game.title_id, Some(game)).packs;
        let faster = |pack: &Pack| pack.on && pack.applies && pack.on_because.is_none() && is_more_frames(&pack.name);
        packs.into_iter().find(faster).map(|pack| {
            let choices = pack.choices.into_iter().map(|choice| (choice.name, choice.chosen)).collect();
            (pack.name, PackChange { id: pack.id, on: true, choices })
        })
    }

    /// The folders in the emulator's storage that hold this game's saves
    /// now, each with the saves in it, for backing them up (crate::saves).
    /// Only folders with at least one save; none when the game has saved
    /// nothing yet, or when the emulator offers no backups
    /// (`Features::saves`).
    fn save_folders(&self, _app: &AppHandle, _game: &Game) -> Vec<SaveFolder> {
        Vec::new()
    }

    /// Whether Omoio knows where this game would save, so one that has saved
    /// is never told it hasn't.
    fn knows_saves_of(&self, _game: &Game) -> bool {
        true
    }

    /// The folder a backup's part kept under `kept_as` goes back into.
    /// Asked even when the game has nothing there now, so a backup can be
    /// put back after the emulator's storage was cleared. `None` for a name
    /// this emulator never keeps a part under.
    fn save_folder(&self, _app: &AppHandle, _game: &Game, _kept_as: &str) -> Option<PathBuf> {
        None
    }

    /// The id this game's saves are filed under, the same on every PC, which
    /// a copy taken out of Omoio is marked with. `None` while the emulator
    /// hasn't told it yet.
    fn save_id(&self, _app: &AppHandle, game: &Game) -> Option<String> {
        Some(game.title_id.clone())
    }

    /// Whether `save`, in the part `kept_as` of a copy brought into Omoio,
    /// can be one of this game's. An emulator that keeps every game's saves
    /// in one folder tells by the save itself, so no copy ever writes over
    /// another game's.
    fn is_save_of(&self, _game: &Game, _kept_as: &str, _save: &Path) -> bool {
        true
    }

    /// Whether `saved`, one of the game's saves in the emulator's storage
    /// now, is the save `kept`, from a backup, under another name, so that
    /// putting the backup back takes it out. A save of the same name is
    /// always replaced; most emulators know a save by its name alone.
    fn is_same_save(&self, _kept: &Path, _saved: &Path) -> bool {
        false
    }

    /// The part of this game's saves (`SaveFolder::kept_as`) that another game
    /// in `library` uses too, so starting this one over leaves it.
    fn shares_saves(&self, _game: &Game, _library: &[Game]) -> Option<&'static str> {
        None
    }

    /// The copies of this emulator the player had before Omoio, where it is
    /// known to be put. Looks only whether they are there. Dolphin's Wii half
    /// answers for both of its consoles.
    fn old_copies(&self, _app: &AppHandle) -> Vec<OldCopy> {
        Vec::new()
    }

    /// The copy in a folder the player picked, or why it can't be used.
    /// `None` when it isn't this emulator's.
    fn old_copy(&self, _app: &AppHandle, _picked: &Path) -> Option<Result<OldCopy, String>> {
        None
    }

    /// Everything in it that can come over to Omoio's (bring_over.rs).
    fn look_through(&self, _app: &AppHandle, _old: &OldCopy, _cancel: &AtomicBool) -> Result<Holds, String> {
        Err("Omoio can't bring anything over from this emulator yet.".to_string())
    }

    /// The game's trophies and which are unlocked. None at all for an
    /// emulator whose games have none.
    fn trophies(&self, _app: &AppHandle, _game: &Game) -> Trophies {
        Trophies::default()
    }

    /// The picture of one trophy, as the bytes of a PNG file, by its set's
    /// id and its own.
    fn trophy_picture(&self, _app: &AppHandle, _game: &Game, _set: &str, _trophy: u32) -> Option<Vec<u8>> {
        None
    }

    /// Every title this console's compatibility list knows, or `None` until
    /// the list has been downloaded.
    fn catalogue(&self, _app: &AppHandle) -> Option<Vec<crate::core::catalogue::Entry>> {
        None
    }

    /// Downloads the list again and returns how many titles it holds. Boxed
    /// because a trait used through `dyn` cannot declare an `async fn`; the
    /// box is where the download's state lives while it runs.
    fn refresh_catalogue<'a>(
        &'a self,
        _app: &'a AppHandle,
        _cancel: &'a std::sync::atomic::AtomicBool,
    ) -> futures_util::future::BoxFuture<'a, Result<usize, String>> {
        Box::pin(async { Err(NO_LIST.to_string()) })
    }

    /// Who publishes the list and where, for the credit under the catalogue.
    /// `None` for an emulator with no list Omoio may use, which is then left
    /// out of the catalogue and its warnings rather than shown as waiting
    /// for one.
    fn catalogue_source(&self) -> Option<(&'static str, &'static str)> {
        None
    }

    /// The version of the game the emulator runs, which its fixes, its
    /// community packs and the Updates page are matched against. An emulator
    /// that keeps updates of its own where Omoio can read them says what it
    /// will run; for any other it is the update Omoio installed, or else the
    /// dump's own version.
    fn running_version(&self, _app: &AppHandle, game: &Game) -> Option<String> {
        game.running_version().map(str::to_string)
    }

    /// Switches on the known fixes for this game that have not been applied
    /// before, and returns their ids so none is ever applied twice. Most
    /// emulators have none, so this does nothing unless one overrides it.
    fn apply_fixes(&self, _app: &AppHandle, _game: &Game, _applied: &[String]) -> Vec<&'static str> {
        Vec::new()
    }

    /// What the emulator's community publishes for a game, such as patches
    /// or graphic packs, and which are on. `game` is the library's copy when
    /// the game is in the library; one from the catalogue has only its id.
    fn community_packs(&self, _app: &AppHandle, _title_id: &str, _game: Option<&Game>) -> Packs {
        Packs::default()
    }

    /// Switches one pack on or off, with the choices made in it.
    fn set_community_pack(&self, _app: &AppHandle, _game: &Game, _change: &PackChange) -> Result<(), String> {
        Err(NO_PACKS.to_string())
    }

    /// What a file or folder is, when it is a pack for this emulator, and
    /// which of `games`, the library's own for it, it is for.
    fn dropped_pack(&self, _app: &AppHandle, _from: &Path, _games: &[Game]) -> Option<DroppedPack> {
        None
    }

    /// Adds a pack of the player's own, switched off, when it is for one of
    /// `games`. `chosen` says that they picked the one game there is in it.
    /// Reports progress as `refresh_community` does.
    fn add_pack(
        &self,
        _app: &AppHandle,
        _from: &Path,
        _games: &[Game],
        _chosen: bool,
        _cancel: &Arc<AtomicBool>,
    ) -> Result<AddedPack, String> {
        Err(NO_PACKS.to_string())
    }

    /// The folder an update kept the player's old packs in, if one did.
    fn kept_packs(&self, _app: &AppHandle) -> Option<PathBuf> {
        None
    }

    /// The player has been told of it.
    fn kept_packs_told(&self, _app: &AppHandle) {}

    /// Deletes a pack that `add_pack` added.
    fn remove_pack(&self, _app: &AppHandle, _id: &str) -> Result<(), String> {
        Err(NO_PACKS.to_string())
    }

    /// Downloads the newest packs and returns how many there are. Boxed for
    /// the same reason as `refresh_catalogue`.
    fn refresh_community<'a>(
        &'a self,
        _app: &'a AppHandle,
        _cancel: &'a AtomicBool,
    ) -> futures_util::future::BoxFuture<'a, Result<usize, String>> {
        Box::pin(async { Err(NO_PACKS.to_string()) })
    }
}

/// A figure maker's list as read, and whether the read reached both ends
/// of it (qt.rs, `step_through`). A maker read some other way is whole once
/// read.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed<T> {
    pub items: Vec<T>,
    pub whole: bool,
}

impl<T> Listed<T> {
    pub fn whole(items: Vec<T>) -> Self {
        Self { items, whole: true }
    }
}

/// What a menu offers of a maker's list, and what it keeps of it for next
/// time, if that changed. `kept` is the list kept before, with the version
/// of the emulator it came from. A whole list kept for this `version` is
/// offered without asking the emulator. Otherwise the list is read: a whole
/// read is offered and kept. A read cut short is offered joined with what
/// was kept, which names the same figures if maybe not the newest, and kept
/// as not whole, so the next time the menu opens reads it again. A read
/// that fails leaves the kept list to offer: Cemu's maker took a minute to
/// show while a game ran (28 October 2026), and the menu showed none.
pub fn kept_or_read<T: Clone>(
    kept: Option<(String, Listed<T>)>,
    version: &str,
    read: impl FnOnce() -> Result<Listed<T>, String>,
    same: impl Fn(&T, &T) -> bool,
) -> (Result<Vec<T>, String>, Option<Listed<T>>) {
    let kept = kept.filter(|(_, kept)| !kept.items.is_empty());
    if let Some((from, kept)) = &kept {
        if from == version && kept.whole {
            return (Ok(kept.items.clone()), None);
        }
    }
    match read() {
        Ok(read) if read.whole => (Ok(read.items.clone()), Some(read)),
        Ok(read) => {
            let mut items = read.items;
            for item in kept.into_iter().flat_map(|(_, kept)| kept.items) {
                if !items.iter().any(|known| same(known, &item)) {
                    items.push(item);
                }
            }
            (Ok(items.clone()), Some(Listed { items, whole: false }))
        }
        Err(why) => (kept.map(|(_, kept)| kept.items).ok_or(why), None),
    }
}

/// One folder in an emulator's storage that holds a game's saves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveFolder {
    /// The name this folder's part of a backup is kept under, which
    /// `save_folder` turns back into the folder: the RPCS3 user it belongs
    /// to, for instance, or the GameCube region.
    pub kept_as: String,
    pub path: PathBuf,
    /// The game's saves in it, files or folders, each copied whole.
    pub saves: Vec<PathBuf>,
}

/// A copy of an emulator the player had before Omoio. It is only ever read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OldCopy {
    /// Whose backend answers for it.
    pub console: Console,
    /// What it is called, which isn't always Omoio's: Citra became Azahar.
    pub name: &'static str,
    pub data: PathBuf,
    /// Its program. Not known when only its data was found.
    pub program: Option<PathBuf>,
    /// What the program can be called, such as "rpcs3.exe".
    pub exes: &'static [&'static str],
    /// Whose saves and trophies to bring, for one with several users.
    pub user: Option<String>,
}

/// What an old copy has, and where in Omoio's each thing goes.
#[derive(Default)]
pub struct Holds {
    /// Everyone in it with saves or trophies, by id and name, and whose the
    /// rest of this is. Empty for an emulator without users.
    pub users: Vec<(String, String)>,
    pub user: Option<String>,
    /// Each is asked of `identify`, as in a scan.
    pub games: Vec<PathBuf>,
    /// Games and folders of them on a drive that isn't connected.
    pub away: Vec<PathBuf>,
    pub saves: Vec<OldSaves>,
    pub trophies: Vec<OldSet>,
    /// `None` when the emulator doesn't remember where its figures are.
    pub figures: Option<PathBuf>,
    pub keys: Option<OldKeys>,
    /// How long each game was played, by its id, in seconds.
    pub time: Vec<(String, u64)>,
    /// Community packs that were switched on.
    pub packs: Vec<OldPack>,
    /// Saves and games of the player's that stay behind, each with why. Gone
    /// with the old copy, should it be deleted.
    pub left: Vec<String>,
    /// What else stays, each with why. Omoio has its own of these.
    pub stays: Vec<String>,
    /// What couldn't be read.
    pub problems: Vec<String>,
}

/// One game's saves in an old copy.
#[derive(Default)]
pub struct OldSaves {
    pub console: Console,
    /// What `save_id` starts with for the game.
    pub id: String,
    /// The game's name, when its saves say it.
    pub name: Option<String>,
    /// `kept_as` is what Omoio's own emulator keeps them under.
    pub theirs: Vec<SaveFolder>,
    /// What a part that other games can have too is kept as. Omoio having
    /// that alone doesn't mean it has a save of this game.
    pub shared: Option<&'static str>,
    /// The game's own file, for an emulator that has to read there which
    /// saves are its.
    pub game: Option<PathBuf>,
    /// Where in the old copy they are, when a game can have saves in two
    /// places of it.
    pub place: Option<&'static str>,
    /// The files `theirs` were read out of, as they were then. Empty when
    /// they are the old copy's own.
    pub read_from: Vec<Stamp>,
    /// Changes a copy of them, laid out as a backup in the folder given, so
    /// Omoio's emulator finds them.
    pub adapt: Option<Adapt>,
}

/// A file as it was when it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    pub path: PathBuf,
    pub bytes: u64,
    pub changed: Option<std::time::SystemTime>,
}

impl Stamp {
    pub fn of(path: &Path) -> std::io::Result<Self> {
        let about = path.metadata()?;
        Ok(Self { path: path.to_path_buf(), bytes: about.len(), changed: about.modified().ok() })
    }
}

pub type Adapt = Box<dyn Fn(&Path) -> Result<(), String> + Send + Sync>;

/// One trophy set in an old copy, with something unlocked in it.
pub struct OldSet {
    pub id: String,
    pub name: Option<String>,
    pub folder: PathBuf,
    /// Its place in Omoio's.
    pub into: PathBuf,
}

/// Handed the app rather than holding one: a test that can let go of an app
/// needs more of Windows than it has, and wouldn't start.
pub type SwitchOn = Box<dyn Fn(&AppHandle) -> Result<(), String> + Send + Sync>;

/// A community pack that was on in an old copy and isn't in Omoio's.
pub struct OldPack {
    pub id: String,
    pub name: String,
    /// The ids of the games it is for.
    pub games: Vec<String>,
    /// Omoio's emulator keeps no trace of a pack that was switched off, so
    /// for a game Omoio has the player may have done that.
    pub unsure: bool,
    pub switch_on: SwitchOn,
}

/// The disc keys an old copy has that Omoio's lacks.
pub struct OldKeys {
    pub new: usize,
    pub problem: Option<String>,
    pub add: Box<dyn Fn() -> Result<usize, String> + Send + Sync>,
}

/// Whether a file is there with something in it. `None` when Windows won't
/// say, as for one the player may not read.
pub(crate) fn holds_bytes(file: &Path) -> Option<bool> {
    match std::fs::metadata(file) {
        Ok(held) => Some(held.len() > 0),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(false),
        Err(_) => None,
    }
}

/// What a game that is one file is told when that file has nothing in it.
pub(crate) fn empty_image(file: &Path) -> Option<String> {
    (file.is_file() && holds_bytes(file) == Some(false))
        .then(|| "This game's file is empty. Copy it from your dump again.".to_string())
}

/// What a game that is one file is told when that file ends before the game
/// does.
pub(crate) const CUT_SHORT: &str = "This game's file is cut short, so part of the game is missing. It may stay on a black \
                                    screen or stop later on. Copy it from your dump again.";

/// What a game whose own program ends too soon is told.
pub(crate) fn cut_program(name: &str) -> String {
    format!("This game's {name} is cut short, so it most likely won't start. Copy the game from your dump again.")
}

/// What a game whose own program is gone is told. It may start all the same:
/// an update can bring a program of its own.
pub(crate) fn no_program(name: &str) -> String {
    format!("This game's {name} is missing or empty, so it most likely won't start. Copy the game from your dump again.")
}

const NO_PORTAL: &str = "Omoio can't reach this emulator's portal yet.";
const NO_TOY: &str = "Omoio can't reach this emulator's base yet.";
const NO_TOYPAD: &str = "Omoio can't reach this emulator's Toy Pad yet.";
const NO_PACKS: &str = "There are no community packs for this emulator.";
const NO_LIST: &str = "There is no compatibility list for this emulator.";

/// Every emulator Omoio can run, one per console. Dolphin runs two consoles
/// and is listed once for each, so every list kept per console (the
/// catalogue, the Controller screen's names, the layouts) has it in both.
pub fn all() -> &'static [&'static dyn EmulatorBackend] {
    static ALL: [&dyn EmulatorBackend; 5] =
        [&rpcs3::Rpcs3, &cemu::Cemu, &dolphin::WII, &dolphin::GAMECUBE, &azahar::Azahar];
    &ALL
}

pub fn for_console(console: Console) -> Option<&'static dyn EmulatorBackend> {
    all().iter().copied().find(|backend| backend.console() == console)
}

/// How long an emulator asked to close has before it is asked again, and
/// before it is ended anyway. Dolphin takes the first ask, for a Wii game,
/// as a press of the console's power button, and the game shuts down by
/// itself; asked again, Dolphin stops it outright (`MainWindow::RequestStop`
/// in DolphinQt/MainWindow.cpp, Dolphin 2609a). Either way it then writes
/// everything out and quits.
const ASK_AGAIN: Duration = Duration::from_secs(3);
const GIVE_UP: Duration = Duration::from_secs(8);

/// How long an emulator gets to close: when it is asked a second time, if a
/// second ask means anything to it, and when it is ended.
#[derive(Clone, Copy)]
pub struct Patience {
    pub ask_again: Option<Duration>,
    pub give_up: Duration,
}

/// Asks the emulator running as `pid` to close and waits for it to, for no
/// longer than `limit`. Says whether it closed; one that didn't is left for
/// the caller to end. Takes seconds, so it is never done on the window's
/// thread while Omoio runs on.
pub fn close(backend: &dyn EmulatorBackend, pid: u32, limit: Duration) -> bool {
    let patience = backend.patience();
    let patience = Patience { give_up: patience.give_up.min(limit), ..patience };
    close_within(pid, &|| backend.ask_to_close(pid), &|| backend.asks_back(pid), patience)
}

/// Asks a window to close, as its own button does, and says whether it was
/// asked. One a dialog is open over is waited for, as Omoio's own errands in
/// an emulator open one for a moment. One still held up then, or that has
/// hung, wouldn't take it.
#[cfg(windows)]
fn ask_window(window: HWND) -> bool {
    const FREE_WITHIN: Duration = Duration::from_secs(1);
    let free = || rpcs3::overlay::enabled(window.0 as isize);
    let until = Instant::now() + FREE_WITHIN;
    while !free() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    free()
        && !unsafe { IsHungAppWindow(window) }.as_bool()
        && unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok()
}

#[cfg(not(windows))]
fn ask_window(window: HWND) -> bool {
    const FREE_WITHIN: Duration = Duration::from_secs(1);
    let asked = || (crate::linux::x11::enabled(window.0) && crate::linux::x11::ask_to_close(window.0)).then_some(());
    qt::soon(FREE_WITHIN, asked).is_some()
}

/// Ends every copy of the emulator still open before a game starts: the game
/// before, still on its way out, or one an Omoio that crashed left behind,
/// whose window may be hidden with nothing to close it by. Two at once would
/// write over each other's saves, one on its way out writes its settings over
/// those of the next game, and RPCS3 and its "Fatal Error" window let no
/// second one start. The player has said yes to one left behind
/// (`commands::launch_warning`).
pub fn end_left_open(app: &AppHandle, backend: &dyn EmulatorBackend) -> Result<(), String> {
    if end_copies(backend, &backend.exe(app)?) {
        return Ok(());
    }
    let name = backend.name();
    #[cfg(windows)]
    let left = format!("{name} is still open and couldn't be closed. End it in Windows' Task Manager, then press Play again.");
    #[cfg(not(windows))]
    let left = format!("{name} is still open and couldn't be closed. Close it yourself, then press Play again.");
    Err(left)
}

/// Each copy is asked to close first, where it can be (`ask_to_close`), so it
/// writes out what it holds, and ended if it doesn't. Says whether all are
/// gone.
fn end_copies(backend: &dyn EmulatorBackend, exe: &Path) -> bool {
    processes::end_all(exe, &|pid| close(backend, pid, Duration::MAX))
}

/// Another console's emulator with a game in it that isn't `known`: one an
/// Omoio that crashed left running, which would play on with its sound
/// beside the game about to start. Without a game in it the player may have
/// opened it for something else, and one busy making a copy for the figures'
/// pictures is at work for Omoio.
pub fn game_left_open(app: &AppHandle, starting: &dyn EmulatorBackend, known: Option<u32>) -> Option<&'static dyn EmulatorBackend> {
    let copying = crate::figure_pictures::copying();
    all().iter().copied().find(|backend| {
        backend.name() != starting.name()
            && copying != Some(backend.name())
            && backend.exe(app).is_ok_and(|exe| {
                processes::copies(&exe).1.iter().map(|pid| pid.as_u32()).any(|pid| {
                    Some(pid) != known && rpcs3::overlay::has_game_window(pid, &|title| backend.is_game_window(title))
                })
            })
    })
}

fn close_within(pid: u32, ask: &dyn Fn() -> bool, asks_back: &dyn Fn() -> bool, patience: Patience) -> bool {
    const LOOK: Duration = Duration::from_millis(100);
    // Held from before the ask, so the wait is for this process even if its
    // id passes to another once it has gone.
    let Some(process) = Process::open(pid) else {
        return false;
    };
    if !ask() {
        return false;
    }
    let asked = Instant::now();
    let mut ask_again = patience.ask_again;
    loop {
        if process.ends_within(LOOK) {
            return true;
        }
        if asked.elapsed() >= patience.give_up || asks_back() {
            return false;
        }
        if ask_again.is_some_and(|after| asked.elapsed() >= after) {
            ask_again = None;
            ask();
        }
    }
}

/// A process held by its handle, for waiting on its end.
#[cfg(windows)]
struct Process(HANDLE);

#[cfg(not(windows))]
struct Process(u32);

#[cfg(not(windows))]
impl Process {
    fn open(pid: u32) -> Option<Self> {
        crate::linux::runs(pid).then_some(Self(pid))
    }

    fn ends_within(&self, limit: Duration) -> bool {
        qt::soon(limit, || (!crate::linux::runs(self.0)).then_some(())).is_some()
    }
}

#[cfg(windows)]
impl Process {
    fn open(pid: u32) -> Option<Self> {
        unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }.ok().map(Self)
    }

    fn ends_within(&self, limit: Duration) -> bool {
        let millis = u32::try_from(limit.as_millis()).unwrap_or(u32::MAX);
        let ended = unsafe { WaitForSingleObject(self.0, millis) };
        ended == WAIT_OBJECT_0
    }
}

#[cfg(windows)]
impl Drop for Process {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Works out which console a dump is for and reads it with that emulator.
/// When none takes it, says what Omoio saw where it can be sure (players got
/// only "doesn't look like a game" with no idea why, October 2026).
pub fn identify(path: &Path) -> Result<Game, String> {
    let path = &unwrapped(path);
    if several_consoles(path) {
        return Err(SEVERAL_GAMES.to_string());
    }
    match all().iter().find(|backend| backend.recognises(path)) {
        Some(backend) => backend.identify(path),
        None if games_inside(path) > 1 => Err(SEVERAL_GAMES.to_string()),
        // Players picked a folder inside a PS3 game and got only "doesn't
        // look like a game" (Discord, December 2026).
        None if is_usrdir(path) => Err(INSIDE_A_PS3_GAME.to_string()),
        None => match (seen(path), game_around(path)) {
            (Some(why), _) => Err(why),
            (None, Some(folder)) => identify(&folder),
            (None, None) => Err(unknown_dump(all().iter().map(|backend| backend.console().short()))),
        },
    }
}

fn is_usrdir(path: &Path) -> bool {
    path.is_dir()
        && path.file_name().is_some_and(|name| name.eq_ignore_ascii_case("USRDIR"))
        && path.parent().and_then(Path::file_name).is_some_and(|name| name.eq_ignore_ascii_case("PS3_GAME"))
}

/// The console something that was refused is for, so the help beside the
/// reason is that console's. `None` when nothing says.
pub fn console_of(app: &AppHandle, path: &Path) -> Option<Console> {
    let kind = crate::archive::detect_kind(path);
    let names = match kind {
        Some(kind) => crate::archive::names(path, kind).unwrap_or_default(),
        None => names_in(path),
    };
    if let Some(backend) = all().iter().find(|backend| backend.refuses(app, &names).is_some()) {
        return Some(backend.console());
    }
    match kind {
        Some(kind) => console_packed(&names, &|name| crate::archive::read_small(path, kind, name)),
        None => console_here(path),
    }
}

fn console_packed(names: &[String], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<Console> {
    let several = || all().iter().find(|backend| backend.several_packed(names, read)).map(|backend| backend.console());
    identify_packed(names, read)
        .map(|game| game.console)
        .or_else(|| extra_packed(names, read).map(|(backend, _)| backend.console()))
        .or_else(several)
}

fn console_here(path: &Path) -> Option<Console> {
    let path = &unwrapped(path);
    if several_consoles(path) {
        return None;
    }
    if let Some(backend) = all().iter().find(|backend| backend.recognises(path)) {
        return Some(backend.console());
    }
    let image = path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("iso"));
    let ps3_image = || std::fs::File::open(path).is_ok_and(|mut file| crate::core::ps3_image::has_ps3_files(&mut file));
    if is_usrdir(path) || image && ps3_image() {
        return Some(Console::Ps3);
    }
    console_here(&game_around(path)?)
}

/// `archive::is_mac_leftover`, by a path's own name alone.
fn is_mac_leftover(path: &Path) -> bool {
    path.file_name().is_some_and(|name| crate::archive::is_mac_leftover(&name.to_string_lossy()))
}

/// The game's folder inside folders that each hold one folder and no game, as
/// an archive made of a folder that was already packed once unpacks to. The
/// folder itself when that leads to no game.
fn unwrapped(path: &Path) -> std::path::PathBuf {
    let mut at = path.to_path_buf();
    while !all().iter().any(|backend| backend.recognises(&at)) {
        let mut folders = std::fs::read_dir(&at)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|inside| inside.is_dir() && !is_mac_leftover(inside));
        match (folders.next(), folders.next()) {
            (Some(only), None) => at = only,
            _ => return path.to_path_buf(),
        }
    }
    at
}

/// The unpacked game a file is part of, for a player who picked a file inside
/// it in a window that takes only files: the outermost game folder up to
/// three above it, as PS3_GAME\USRDIR\EBOOT.BIN is in a PS3 game.
fn game_around(file: &Path) -> Option<PathBuf> {
    if !file.is_file() || all().iter().any(|backend| backend.recognises(file)) {
        return None;
    }
    file.ancestors().skip(1).take(3).filter(|folder| is_game_folder(folder)).last().map(Path::to_path_buf)
}

/// The update or add-ons picked, by whichever emulator takes them, found the
/// way a game is.
pub fn extra(path: &Path) -> Option<(&'static dyn EmulatorBackend, Extra)> {
    let path = &game_around(path).unwrap_or_else(|| unwrapped(path));
    if several_consoles(path) {
        return None;
    }
    all().iter().find_map(|backend| Some((*backend, backend.extra(path)?)))
}

pub fn extra_packed(
    names: &[String],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Option<(&'static dyn EmulatorBackend, Extra)> {
    all().iter().find_map(|backend| Some((*backend, backend.extra_packed(names, read)?)))
}

pub fn several_packed(names: &[String], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> bool {
    all().iter().any(|backend| backend.several_packed(names, read))
}

pub fn older_id(game: &Game) -> Option<String> {
    for_console(game.console)?.older_id(game)
}

/// Gives a game being imported, or found again, the id it has in the library
/// already, when it is there under its older one
/// (`EmulatorBackend::older_id`), so everything kept for it stays its own.
/// The older id may be another game's, so `EmulatorBackend::is_same_game`
/// says whether it is this one, moved or not.
pub fn keep_known_id(game: &mut Game, library: &[Game]) {
    let (Some(older), Some(backend)) = (older_id(game), for_console(game.console)) else {
        return;
    };
    if library.iter().any(|had| had.title_id == game.title_id) {
        return;
    }
    if library.iter().any(|had| had.title_id == older && had.console == game.console && backend.is_same_game(had, game)) {
        game.title_id = older;
    }
}

const INSIDE_A_PS3_GAME: &str =
    "This is the USRDIR folder inside a PS3 game. Import the folder that holds PS3_GAME.";

/// What an archive Omoio doesn't open is told.
pub const OTHER_ARCHIVE: &str = "Omoio opens .zip and .7z only. Unpack it first.";

/// What a file no emulator takes is, when its own bytes or its name make it
/// certain (core/picked.rs): an archive Omoio doesn't open, or a game for a
/// console Omoio doesn't run. A folder's own files are looked at the same
/// way. `None` when nothing is certain.
fn seen(path: &Path) -> Option<String> {
    let folder = path.is_dir();
    let files: Vec<std::path::PathBuf> = if folder {
        std::fs::read_dir(path).ok()?.flatten().map(|entry| entry.path()).filter(|file| file.is_file()).collect()
    } else {
        vec![path.to_path_buf()]
    };
    let takes = consoles(all().iter().map(|backend| backend.console().short()));
    let what = if folder { "This folder holds" } else { "This is" };
    files.iter().find_map(|file| {
        let name = file.file_name()?.to_string_lossy().into_owned();
        let extension = file.extension().map(|extension| extension.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        // A key or licence file is never opened: Omoio reads no key. A disc
        // image's own key picked or dropped alone is told what it is for.
        if KEY_FILES.contains(&extension.as_str()) {
            return (!folder && matches!(extension.as_str(), "dkey" | "key")).then(|| KEY_FILE.to_string());
        }
        let head = first_bytes(file, crate::core::picked::HEAD)?;
        if crate::core::picked::other_archive(&name, &head) {
            return Some(if folder {
                format!("{what} an archive Omoio can't open. {OTHER_ARCHIVE}")
            } else {
                OTHER_ARCHIVE.to_string()
            });
        }
        if extension == "iso" && crate::core::ps3_image::has_ps3_files(&mut std::fs::File::open(file).ok()?) {
            return Some(NO_DISC_HEADER.to_string());
        }
        if crate::core::picked::is_ps3_package(&head) {
            return Some(format!("{what} a PS3 package. Install it in Settings, under Homebrew."));
        }
        // A Wii U disc image is told by its name (`cemu::is_disc_image`), and
        // some are named .iso.
        let named = if head.starts_with(&cemu::WUX) {
            Some("wux")
        } else {
            head.starts_with(WUD).then_some("wud")
        };
        if let Some(named) = named.filter(|_| !matches!(extension.as_str(), "wud" | "wux")) {
            return Some(format!(
                "{what} a Wii U disc image under another name. Rename the image so it ends in .{named}, then \
                 import it again. Cemu also needs your own keys for it, which you add in Settings, under Emulators."
            ));
        }
        let console = crate::core::picked::other_console(&name, &head).or_else(|| {
            if extension != "iso" {
                return None;
            }
            crate::core::picked::console_in_image(&mut std::fs::File::open(file).ok()?)
        })?;
        Some(format!("{what} a game for the {console}. Omoio plays {takes} games."))
    })
}

/// What a plain Wii U disc image starts with, the disc's product code
/// (`wudMagic1`, src/Cafe/TitleList/TitleInfo.cpp, cemu-project/Cemu main,
/// read 24 December 2026).
const WUD: &[u8] = b"WUP-";

/// Files that hold a key or a licence, which Omoio never opens.
const KEY_FILES: [&str; 5] = ["dkey", "key", "rap", "ird", "edat"];

const KEY_FILE: &str = "This is a disc image's key file, not a game. Keep it beside its image, named like it, \
                        and import the image.";

/// A PS3 disc image with the game's files and no PS3 disc header, as an ISO
/// a PC tool makes of the game's folder has: RPCS3 starts a PS3 image only
/// with that header (core/ps3_image.rs).
const NO_DISC_HEADER: &str = "This PS3 disc image is missing the disc header RPCS3 needs, so RPCS3 can't start \
                              it. Import the game's folder instead.";

/// Up to `count` bytes from the start of a file.
pub(crate) fn first_bytes(file: &Path, count: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::with_capacity(count);
    std::fs::File::open(file).ok()?.take(count as u64).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// What a folder of several games is told, for it to be imported game by game.
/// An update's or add-ons' folder counts as one too, since which game it is
/// for is known only once that game is in the library.
pub const SEVERAL_GAMES: &str = "This folder holds more than one game, or a game with its update or add-ons. \
                                 Import the game by itself first, then the folder with its update or add-ons. \
                                 For several games, use Scan a folder for games.";

/// How many games a folder holds at its top, each a folder or a file some
/// emulator takes, as a drive's folder of games does. A file isn't a folder
/// of games.
pub fn games_inside(folder: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|inside| all().iter().any(|backend| backend.recognises(inside)))
        .count()
}

/// Whether a folder holds games for more than one console at its top. Each
/// emulator counts only its own, so the one with a single game there would
/// otherwise be taken and the others left without a word. A 3DS file Azahar
/// can't play isn't a game beside another.
fn several_consoles(folder: &Path) -> bool {
    let mut consoles = std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|entry| {
        let inside = entry.path();
        let console = all().iter().find(|backend| backend.recognises(&inside))?.console();
        (console != Console::N3ds || azahar::plays(&inside)).then_some(console)
    });
    consoles.next().is_some_and(|first| consoles.any(|other| other != first))
}

/// Whether any emulator takes this one file as a whole game.
pub fn is_game_file(name: &str) -> bool {
    all().iter().any(|backend| backend.is_game_file(name))
}

/// Whether any emulator takes this very folder as a game.
pub fn is_game_folder(folder: &Path) -> bool {
    all().iter().any(|backend| backend.is_game_folder(folder))
}

/// Which game an archive holds, by whichever emulator can tell, before it is
/// unpacked.
pub fn identify_packed(names: &[String], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<Imported> {
    all().iter().find_map(|backend| backend.identify_packed(names, read))
}

/// Which game an archive holds, or why it can't be taken, from the start of
/// its one large file.
pub fn packed_start(
    names: &[String],
    read: &dyn Fn(&str, usize) -> Option<Vec<u8>>,
) -> Result<Option<String>, String> {
    for backend in all() {
        if let Some(id) = backend.packed_start(names, read)? {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// Why no emulator can take a dump with these file names, if one knows why.
pub fn refuses(app: &AppHandle, names: &[String]) -> Option<String> {
    all().iter().find_map(|backend| backend.refuses(app, names))
}

/// The names of what was picked: the file itself, or what a folder holds
/// and one level below, which is where a dump sits inside the folder an
/// archive unpacked into.
pub fn names_in(path: &Path) -> Vec<String> {
    let path = &unwrapped(path);
    let list = |dir: &Path| -> Vec<std::path::PathBuf> {
        std::fs::read_dir(dir)
            .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
            .unwrap_or_default()
    };
    let mut found = vec![path.to_path_buf()];
    if path.is_dir() {
        for inside in list(path) {
            if inside.is_dir() {
                found.extend(list(&inside));
            }
            found.push(inside);
        }
    }
    found
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

/// Says which consoles Omoio takes, so an unknown folder gets an answer that
/// helps rather than one that only says no.
fn unknown_dump<'a>(names: impl Iterator<Item = &'a str>) -> String {
    format!("This doesn't look like a game Omoio can play. It takes {} games.", consoles(names))
}

/// "PS3, Wii U, Wii, GameCube and 3DS".
fn consoles<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let names: Vec<&str> = names.collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{programs, ps3_image};

    #[test]
    fn a_full_drive_and_a_blocked_file_are_not_the_connections_fault() {
        let windows = std::io::Error::from_raw_os_error;
        let full = if cfg!(windows) { 112 } else { 28 };
        assert!(not_written("Cemu", &windows(full)).contains("is full"));
        assert!(not_unpacked_7z("RPCS3", sevenz_rust2::Error::Io(windows(full), "".into())).contains("is full"));
        assert!(not_unpacked_7z("RPCS3", sevenz_rust2::Error::FileOpen(windows(32), String::new())).contains("virus scanner"));
        let short = std::io::Error::from(std::io::ErrorKind::UnexpectedEof);
        assert_eq!(not_unpacked("Azahar", &short), "The Azahar download is damaged. Try again.");
        assert!(not_unpacked_7z("Dolphin", sevenz_rust2::Error::ChecksumVerificationFailed).contains("damaged"));
        // Only a whole sentence is shown as it is (emulatorInstall.ts).
        for said in [not_written("Cemu", &windows(5)), not_unpacked("Cemu", &windows(225))] {
            assert!(said.ends_with('.') && !said.contains("os error"), "{said}");
        }
    }

    #[test]
    fn a_file_inside_an_unpacked_game_stands_for_the_game() {
        let root = std::env::temp_dir().join(format!("omoio-around-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let write = |name: &str, bytes: &[u8]| {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let (wiiu, ps3) = (root.join("Wii U game"), root.join("PS3 game"));
        let rpx = write("Wii U game/code/game.rpx", b"\x7fELF");
        write("Wii U game/content/data.bin", b"x");
        let meta = write("Wii U game/meta/meta.xml", b"<menu><title_id>0005000010abcd00</title_id></menu>");
        write("PS3 game/PS3_GAME/PARAM.SFO", b"x");
        let disc = write("PS3 game/PS3_DISC.SFB", b".SFB");
        let program = write("PS3 game/PS3_GAME/USRDIR/EBOOT.BIN", b"SCE\0");
        let beside = write("notes.txt", b"x");
        assert_eq!(game_around(&rpx), Some(wiiu.clone()));
        assert_eq!(game_around(&disc), Some(ps3.clone()));
        assert_eq!(game_around(&program), Some(ps3), "not the PS3_GAME folder in it");
        assert_eq!(game_around(&beside), None);
        assert_eq!(game_around(&wiiu), None, "a folder is itself");
        assert_eq!(identify(&rpx).unwrap().path, wiiu);

        // In an update it stands for the update.
        assert!(extra(&rpx).is_none());
        std::fs::write(&meta, b"<menu><title_id>0005000e10abcd00</title_id></menu>").unwrap();
        assert_eq!(extra(&rpx).unwrap().1.root, wiiu);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_usrdir_folder_of_a_ps3_game_is_told_what_to_import() {
        let root = std::env::temp_dir().join(format!("omoio-usrdir-{}", std::process::id()));
        let usrdir = root.join("PS3_GAME").join("USRDIR");
        std::fs::create_dir_all(&usrdir).unwrap();
        std::fs::write(usrdir.join("EBOOT.BIN"), b"SCE").unwrap();
        assert_eq!(identify(&usrdir).unwrap_err(), INSIDE_A_PS3_GAME);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_game_missing_its_program_or_empty_is_said_so_before_it_starts() {
        let root = std::env::temp_dir().join(format!("omoio-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let write = |name: &str, bytes: &[u8]| {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let says = |console: Console, path: &str| {
            let game = Game { path: root.join(path), ..Game::not_set_up(console, "A".into(), "A".into()) };
            for_console(console).unwrap().missing_file(&game)
        };

        // PS3: a disc's folder, an installed game's and a disc image.
        write("disc/PS3_GAME/PARAM.SFO", b"sfo");
        assert!(says(Console::Ps3, "disc").unwrap().contains("EBOOT.BIN"));
        write("disc/PS3_GAME/USRDIR/EBOOT.BIN", b"");
        assert!(says(Console::Ps3, "disc").is_some());
        write("disc/PS3_GAME/USRDIR/EBOOT.BIN", b"SCE");
        write("disc/PS3_GAME/USRDIR/empty.txt", b"");
        assert_eq!(says(Console::Ps3, "disc"), None, "another empty file says nothing");
        let program = programs::tests::ps3(&[(0x900, 0x1000)]);
        write("disc/PS3_GAME/USRDIR/EBOOT.BIN", &program);
        assert_eq!(says(Console::Ps3, "disc"), None);
        write("disc/PS3_GAME/USRDIR/EBOOT.BIN", &program[..0x1000]);
        assert!(says(Console::Ps3, "disc").unwrap().contains("EBOOT.BIN is cut short"));
        write("installed/USRDIR/EBOOT.BIN", b"");
        assert!(says(Console::Ps3, "installed").is_some());
        write("installed/USRDIR/EBOOT.BIN", b"SCE");
        assert_eq!(says(Console::Ps3, "installed"), None);
        write("empty.iso", b"");
        write("whole.iso", b"disc");
        assert!(says(Console::Ps3, "empty.iso").unwrap().contains("empty"));
        assert_eq!(says(Console::Ps3, "whole.iso"), None);
        let image = ps3_image::tests::disc(&[("PS3_GAME/PARAM.SFO", b"sfo"), ("PS3_GAME/USRDIR/EBOOT.BIN", &[1; 5000])]);
        write("game.iso", &image);
        assert_eq!(says(Console::Ps3, "game.iso"), None);
        write("cut.iso", &image[..image.len() - 2048]);
        assert_eq!(says(Console::Ps3, "cut.iso").as_deref(), Some(CUT_SHORT));

        // Wii U: a folder's program under any name, and an image.
        write("wiiu/code/cos.xml", b"<app/>");
        assert!(says(Console::WiiU, "wiiu").is_some());
        write("wiiu/code/red-pro2.RPX", b"");
        assert!(says(Console::WiiU, "wiiu").is_some());
        write("wiiu/code/other.rpx", b"\x7fELF");
        assert_eq!(says(Console::WiiU, "wiiu"), None);
        let program = programs::tests::wii_u(&[(1, 0x400, 0x1000)]);
        write("cut/code/game.rpx", &program[..0x800]);
        assert!(says(Console::WiiU, "cut").unwrap().contains("cut short"));
        write("cut/code/game.rpx", &program);
        assert_eq!(says(Console::WiiU, "cut"), None);
        write("empty.wua", b"");
        assert!(says(Console::WiiU, "empty.wua").is_some());

        // The rest are one file each.
        for console in [Console::Wii, Console::GameCube, Console::N3ds] {
            assert!(says(console, "empty.iso").is_some());
            assert_eq!(says(console, "whole.iso"), None);
        }

        // One on a drive that isn't there has a message of its own.
        for console in all().iter().map(|backend| backend.console()) {
            assert_eq!(says(console, "not here"), None);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Asks after every real game in the folder OMOIO_GAMES, changing none:
    /// a whole one must never be said to be cut short.
    #[test]
    #[ignore]
    fn no_real_game_is_said_to_be_cut_short() {
        let folder = PathBuf::from(std::env::var("OMOIO_GAMES").unwrap());
        let nobody = std::sync::atomic::AtomicBool::new(false);
        let (games, _) = crate::import::find_dumps(&folder, crate::import::SCAN_DEPTH, &nobody, &mut |_| {});
        assert!(!games.is_empty());
        for path in games {
            let began = std::time::Instant::now();
            match identify(&path) {
                Ok(game) => {
                    let says = for_console(game.console).unwrap().missing_file(&game);
                    println!("{:?} {}: {says:?} in {:?}", game.console, game.title, began.elapsed());
                    assert_eq!(says, None);
                }
                Err(why) => println!("{}: {why}", path.display()),
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_dolphin_image_that_was_cut_short_is_said_so() {
        let root = std::env::temp_dir().join(format!("omoio-cut-short-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("Game.rvz");
        let says = || {
            let game = Game { path: path.clone(), ..Game::not_set_up(Console::Wii, "A".into(), "A".into()) };
            dolphin::WII.missing_file(&game)
        };
        let mut image = vec![0u8; 0x100];
        image[..4].copy_from_slice(b"RVZ\x01");
        image[0x2C..0x34].copy_from_slice(&0x100u64.to_be_bytes());
        std::fs::write(&path, &image).unwrap();
        assert_eq!(says(), None);
        std::fs::write(&path, &image[..0xF0]).unwrap();
        assert!(says().unwrap().contains("cut short"));
        // Too short to say how long it should be.
        std::fs::write(&path, &image[..0x20]).unwrap();
        assert!(says().unwrap().contains("cut short"));
        image[..4].copy_from_slice(b"WIA\x01");
        std::fs::write(&path, &image[..0xF0]).unwrap();
        assert!(says().is_some());
        // A plain image may be trimmed, so its length says nothing.
        image[..4].copy_from_slice(b"SUKE");
        std::fs::write(&path, &image[..0xF0]).unwrap();
        assert_eq!(says(), None);
        // One that something holds is no reason to say anything.
        image[..4].copy_from_slice(b"RVZ\x01");
        std::fs::write(&path, &image[..0xF0]).unwrap();
        let held = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 0).open(&path).unwrap();
        assert_eq!(says(), None);
        drop(held);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_friend_plays_only_on_a_cemu_that_checks_what_a_pad_sends() {
        for refused in [None, Some("2.6"), Some("2.6-1"), Some("2.6-2"), Some("2.7"), Some("nightly")] {
            assert!(cemu::checks_pads(refused).is_err(), "{refused:?}");
        }
        for taken in ["2.6-3", "2.6-4", "2.6-6"] {
            assert_eq!(cemu::checks_pads(Some(taken)), Ok(()), "{taken}");
        }
        // The way out differs: another Cemu, or a newer one.
        assert!(cemu::checks_pads(Some("2.6")).unwrap_err().contains("Omoio's own Cemu"));
        assert!(cemu::checks_pads(Some("2.6-2")).unwrap_err().contains("Update"));
    }

    #[test]
    fn only_a_whole_list_is_kept_without_reading_again() {
        let same = |a: &&str, b: &&str| a == b;
        let whole = |items: &[&'static str]| Listed::whole(items.to_vec());
        let cut = |items: &[&'static str]| Listed { items: items.to_vec(), whole: false };
        let unread = || -> Result<Listed<&str>, String> { panic!("read again") };
        // A whole list kept for this version is offered as it is.
        let kept = Some(("20564".to_string(), whole(&["Bash", "Zook"])));
        assert_eq!(kept_or_read(kept, "20564", unread, same), (Ok(vec!["Bash", "Zook"]), None));
        // One cut short, or kept before Omoio said whether it was whole, is
        // read again, and a whole read takes its place.
        let kept = Some(("20564".to_string(), cut(&["Series 2 Bash", "Zook"])));
        let read = || Ok(whole(&["Bash", "Series 2 Bash", "Zook"]));
        let fresh = whole(&["Bash", "Series 2 Bash", "Zook"]);
        assert_eq!(kept_or_read(kept, "20564", read, same), (Ok(fresh.items.clone()), Some(fresh)));
        // A read cut short is offered with what was kept, and kept as not
        // whole, so it is read once more next time.
        let kept = Some(("20500".to_string(), whole(&["Bash", "Zook"])));
        let read = || Ok(cut(&["Whirlwind", "Zook"]));
        let joined = cut(&["Whirlwind", "Zook", "Bash"]);
        assert_eq!(kept_or_read(kept, "20564", read, same), (Ok(joined.items.clone()), Some(joined)));
        // A read that fails leaves the kept list, from any version.
        let kept = Some(("20500".to_string(), cut(&["Zook"])));
        assert_eq!(kept_or_read(kept, "20564", || Err("busy".to_string()), same), (Ok(vec!["Zook"]), None));
        assert_eq!(kept_or_read(None, "20564", || Err("busy".to_string()), same), (Err("busy".to_string()), None));
    }

    #[test]
    fn a_folder_of_several_games_is_told_so() {
        let root = std::env::temp_dir().join(format!("omoio-several-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for game in ["Spyro", "Giants"] {
            std::fs::create_dir_all(root.join(game).join("PS3_GAME")).unwrap();
            std::fs::write(root.join(game).join("PS3_GAME").join("PARAM.SFO"), b"\0PSF").unwrap();
        }
        std::fs::write(root.join("notes.txt"), b"mine").unwrap();
        assert_eq!(games_inside(&root), 2);
        assert_eq!(identify(&root).unwrap_err(), SEVERAL_GAMES);
        // One game in a folder is that game, and a folder of none is unknown.
        std::fs::remove_dir_all(root.join("Giants")).unwrap();
        assert_eq!(games_inside(&root), 1);
        assert!(identify(&root).is_err_and(|why| why != SEVERAL_GAMES), "the one dump's own PARAM.SFO is fake");
        std::fs::remove_dir_all(root.join("Spyro")).unwrap();
        assert!(identify(&root).unwrap_err().starts_with("This doesn't look like a game Omoio can play."));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn what_was_refused_says_its_console() {
        let root = std::env::temp_dir().join(format!("omoio-console-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let write = |name: &str, bytes: &[u8]| {
            let at = root.join(name);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(&at, bytes).unwrap();
            at
        };
        let program = write("Spyro/PS3_GAME/USRDIR/EBOOT.BIN", b"");
        assert_eq!(console_here(program.parent().unwrap()), Some(Console::Ps3), "inside the game");
        write("Spyro/PS3_GAME/PARAM.SFO", b"\0PSF");
        assert_eq!(console_here(&root.join("Spyro")), Some(Console::Ps3));
        for part in ["code/app.xml", "content/a", "meta/meta.xml"] {
            write(&format!("Update/{part}"), b"");
        }
        assert_eq!(console_here(&root.join("Update")), Some(Console::WiiU));
        assert_eq!(console_here(&root.join("Update/code/app.xml")), Some(Console::WiiU), "a file in it");
        assert_eq!(console_here(&root), None, "two consoles");
        assert_eq!(console_here(&write("Other/notes.iso", b"mine")), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_game_is_found_inside_folders_that_hold_only_it() {
        let root = std::env::temp_dir().join(format!("omoio-wrapped-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let game = root.join("Giants").join("Giants").join("BLES01689");
        std::fs::create_dir_all(game.join("PS3_GAME")).unwrap();
        std::fs::write(game.join("PS3_GAME").join("PARAM.SFO"), b"\0PSF").unwrap();
        // The folder the game is in is enough: each emulator looks one down.
        assert_eq!(unwrapped(&root), root.join("Giants").join("Giants"));
        assert_eq!(unwrapped(&game), game);
        assert!(names_in(&root).iter().any(|name| name.ends_with("PS3_GAME")));
        // Two folders at a level is a choice Omoio doesn't make.
        std::fs::create_dir_all(root.join("Other")).unwrap();
        assert_eq!(unwrapped(&root), root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_image_zipped_on_a_mac_is_the_one_game_there() {
        let root = std::env::temp_dir().join(format!("omoio-mac-image-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("__MACOSX")).unwrap();
        std::fs::write(root.join("Game.wud"), b"WUP-P-AS7J-00-000JPN-0\0\0\0\0\0\0\0\0\0\0").unwrap();
        std::fs::write(root.join("__MACOSX").join("._Game.wud"), b"\0\x05\x16\x07").unwrap();
        // Beside it, as a Mac leaves it on a drive.
        std::fs::write(root.join("._Game.wud"), b"\0\x05\x16\x07").unwrap();
        assert_eq!(identify(&root).map(|game| game.path), Ok(root.join("Game.wud")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn what_omoio_saw_is_said_where_it_is_certain() {
        let root = std::env::temp_dir().join(format!("omoio-seen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Download")).unwrap();
        let write = |name: &str, bytes: &[u8]| {
            std::fs::write(root.join(name), bytes).unwrap();
            root.join(name)
        };
        let rar = write("Spyro.rar", b"Rar!\x1A\x07\x01\x00and the rest");
        assert_eq!(identify(&rar).unwrap_err(), OTHER_ARCHIVE);
        let nes = write("Game.nes", b"NES\x1A\x02\x01\x01\x00");
        assert_eq!(
            identify(&nes).unwrap_err(),
            "This is a game for the NES. Omoio plays PS3, Wii U, Wii, GameCube and 3DS games."
        );
        write("Download/Spyro.rar", b"Rar!\x1A\x07\x00and the rest");
        assert_eq!(
            identify(&root.join("Download")).unwrap_err(),
            format!("This folder holds an archive Omoio can't open. {OTHER_ARCHIVE}")
        );
        // Anything else keeps the answer that names what Omoio takes.
        let notes = write("notes.txt", b"hello");
        assert!(identify(&notes).unwrap_err().starts_with("This doesn't look like a game Omoio can play."));
        // A disc image's key file alone is told what it is for, and never read.
        let key = write("Spyro.dkey", b"never read");
        assert_eq!(identify(&key).unwrap_err(), KEY_FILE);
        // A PS3 package is installed elsewhere, and a PSP's or Vita's isn't
        // for Omoio.
        let package = write("Addon.pkg", b"\x7FPKG\x80\x00\x00\x01");
        assert_eq!(identify(&package).unwrap_err(), "This is a PS3 package. Install it in Settings, under Homebrew.");
        let package = write("Vita.pkg", b"\x7FPKG\x80\x00\x00\x02");
        assert!(identify(&package).unwrap_err().starts_with("This is a game for the PSP or PS Vita."));
        // A Wii U disc image named as another kind.
        for (name, start, ending) in [
            ("Giants.iso", b"WUP-P-AXXP".as_slice(), "ends in .wud,"),
            ("Trap Team.bin", b"WUX0\x2E\xD0\x99\x10".as_slice(), "ends in .wux,"),
        ] {
            let said = identify(&write(name, start)).unwrap_err();
            assert!(said.starts_with("This is a Wii U disc image") && said.contains(ending), "{said}");
        }
        // A PS3 game's ISO without the disc's header, as a PC tool makes one.
        let pc = crate::core::iso9660::tests::image(&[("PS3_DISC.SFB", b".SFB"), ("PS3_GAME/PARAM.SFO", b"\0PSF")]);
        let pc = write("Spyro.iso", &pc);
        assert_eq!(identify(&pc).unwrap_err(), NO_DISC_HEADER);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_unknown_dump_is_told_which_consoles_are_taken() {
        assert_eq!(
            unknown_dump(["PS3"].into_iter()),
            "This doesn't look like a game Omoio can play. It takes PS3 games."
        );
        assert_eq!(
            unknown_dump(["PS3", "Wii U"].into_iter()),
            "This doesn't look like a game Omoio can play. It takes PS3 and Wii U games."
        );
        assert_eq!(
            unknown_dump(["PS3", "Wii U", "PS2"].into_iter()),
            "This doesn't look like a game Omoio can play. It takes PS3, Wii U and PS2 games."
        );
    }

    /// A process that would run for half a minute, standing in for an
    /// emulator.
    #[cfg(not(windows))]
    fn long_process() -> std::process::Child {
        std::process::Command::new("sleep").arg("30").spawn().unwrap()
    }

    #[cfg(windows)]
    fn long_process() -> std::process::Child {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap()
    }

    fn patience(ask_again: Option<u64>, give_up: u64) -> Patience {
        Patience { ask_again: ask_again.map(Duration::from_millis), give_up: Duration::from_millis(give_up) }
    }

    #[test]
    fn an_emulator_that_closes_when_asked_is_waited_for() {
        let child = std::sync::Mutex::new(long_process());
        let pid = child.lock().unwrap().id();
        let asked = std::cell::Cell::new(0);
        let ask = || {
            asked.set(asked.get() + 1);
            child.lock().unwrap().kill().is_ok()
        };
        assert!(close_within(pid, &ask, &|| false, patience(Some(5000), 10_000)));
        assert_eq!(asked.get(), 1);
    }

    #[test]
    fn one_still_running_is_asked_again_then_left_to_be_ended() {
        let mut child = long_process();
        let asked = std::cell::Cell::new(0);
        let ask = || {
            asked.set(asked.get() + 1);
            true
        };
        assert!(!close_within(child.id(), &ask, &|| false, patience(Some(50), 400)));
        assert_eq!(asked.get(), 2);
        assert!(!close_within(child.id(), &ask, &|| false, patience(None, 400)));
        assert_eq!(asked.get(), 3, "one that takes a second ask for another is asked once");
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn one_that_couldnt_be_asked_is_left_at_once() {
        let mut child = long_process();
        let started = std::time::Instant::now();
        assert!(!close_within(child.id(), &|| false, &|| false, patience(Some(5000), 10_000)));
        assert!(!close_within(child.id(), &|| true, &|| true, patience(None, 10_000)), "one with a question of its own up");
        assert!(started.elapsed() < Duration::from_secs(2));
        child.kill().unwrap();
        child.wait().unwrap();
    }

    /// Ping under a name of its own, as the Cemu of an Omoio that crashed.
    #[cfg(windows)]
    #[test]
    fn a_cemu_left_running_is_ended() {
        let dir = std::env::temp_dir().join(format!("omoio-left-running-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("Cemu.exe");
        std::fs::copy(Path::new(&std::env::var("SystemRoot").unwrap()).join("System32").join("PING.EXE"), &exe).unwrap();
        let mut left = std::process::Command::new(&exe)
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        assert!(processes::running(&exe));
        let ended = end_copies(&cemu::Cemu, &exe) && !processes::running(&exe);
        let _ = left.kill();
        left.wait().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(ended);
    }

    #[test]
    fn only_cemus_picture_is_left_as_it_is() {
        assert!(!cemu::Cemu.sizes_picture());
        assert!(rpcs3::Rpcs3.sizes_picture());
        assert!(dolphin::WII.sizes_picture());
        assert!(dolphin::GAMECUBE.sizes_picture());
        assert!(azahar::Azahar.sizes_picture());
    }

    #[test]
    fn rpcs3_is_ended_before_it_asks_whether_to_wait() {
        // "PS3 Game/Application Is Unresponsive" comes ten seconds into a stop.
        assert!(rpcs3::Rpcs3.patience().give_up < Duration::from_secs(10));
        for once in [rpcs3::Rpcs3.patience(), cemu::Cemu.patience()] {
            assert!(once.ask_again.is_none());
        }
    }

    /// A window with a message over it, as an emulator's is, takes no close.
    #[cfg(windows)]
    #[test]
    fn a_window_is_asked_only_while_it_can_be_used() {
        use windows::core::w;
        use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, PeekMessageW, MSG, PM_REMOVE, WINDOW_EX_STYLE, WS_POPUP,
        };
        let window = unsafe {
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), w!("Omoio test"), WS_POPUP, 0, 0, 10, 10, None, None, None, None)
        }
        .unwrap();
        let told = || {
            let mut message = MSG::default();
            unsafe { PeekMessageW(&mut message, Some(window), WM_CLOSE, WM_CLOSE, PM_REMOVE) }.as_bool()
        };
        let _ = unsafe { EnableWindow(window, false) };
        assert!(!ask_window(window) && !told());
        let _ = unsafe { EnableWindow(window, true) };
        assert!(ask_window(window) && told());
        unsafe { DestroyWindow(window) }.unwrap();
    }

    #[test]
    fn every_console_has_at_most_one_emulator() {
        let mut seen = std::collections::HashSet::new();
        for backend in all() {
            assert!(seen.insert(backend.console()), "{:?} twice", backend.console());
        }
        assert!(for_console(Console::Ps3).is_some());
        assert!(for_console(Console::WiiU).is_some());
        assert_eq!(for_console(Console::Wii).map(|b| b.name()), Some("Dolphin"));
        assert_eq!(for_console(Console::GameCube).map(|b| b.name()), Some("Dolphin"));
        assert_eq!(for_console(Console::N3ds).map(|b| b.name()), Some("Azahar"));
    }
}
