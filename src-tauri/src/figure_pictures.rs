//! Pictures of the Skylanders figures for the portal menu, read out of the
//! user's own copy of the game. The reading is done by a separate program,
//! omoio-portraits, kept in its own repository so that the game-format
//! readers it needs don't live in Omoio. Omoio downloads it only when the
//! user asks for the pictures, and checks it against the fingerprint below
//! every time before it runs, so nothing else can stand in for it.
//!
//! A Wii U or Wii disc image is encrypted, so for one Omoio has the emulator
//! make a copy it can read (Cemu a .wua, Dolphin's own DolphinTool the
//! game's files), reads the pictures from that, and deletes the copy at
//! once. The emulator does the decrypting, never Omoio. The copy can be about
//! the size of the game and take minutes to make (Dolphin copies only the
//! files the reader needs where they are known), so it is made only when it
//! fits with room to spare, and only for a game the reader knows. Nothing of
//! it is kept but the pictures, and a copy left by a run that never finished
//! goes the next time Omoio starts.
//!
//! The Disney Infinity base menu and the LEGO Dimensions Toy Pad menu show
//! their pieces' pictures the same way, read by the same program from the
//! player's own copy and never downloaded or shipped (Bertram, 4 November
//! 2026).

use crate::backends::EmulatorBackend;
use crate::core::console::{Console, Features};
use crate::core::figures;
use crate::core::files::free_space;
use crate::core::infinity::InfinityGame;
use crate::core::library::{is_plain_id, Game, Library};
use crate::core::settings::Settings;
use crate::core::toys::{self, Toy};
use crate::leftovers;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

const READER_URL: &str = "https://github.com/Bertrram/omoio-portraits/releases/download/v0.5.0/omoio-portraits.exe";
const READER_SHA256: &str = "421665feaca6c4455b14b47d79d4ae375f1649d90cceaaee14f3b644b30447c1";
const READER: &str = "omoio-portraits.exe";
/// Whether the reader at `READER_URL` writes each Skylander's upgrades too
/// (upgrades.rs) and takes the language for them. v0.5.0 is the first that
/// does. v0.4.0 stops at an argument it doesn't know, so this goes with the
/// address and fingerprint above.
pub const READS_UPGRADES: bool = true;

/// The games, on the consoles whose disc images need a copy, whose pictures
/// the reader at `READER_URL` knows (its README). A copy of a disc image is
/// made only for one of these, or one of `TOYS_READ`: for any other the
/// minutes and gigabytes would come to nothing.
const COPIES_FOR: [(Console, figures::Game); 9] = [
    (Console::WiiU, figures::Game::SwapForce),
    (Console::WiiU, figures::Game::TrapTeam),
    (Console::WiiU, figures::Game::SuperChargers),
    (Console::WiiU, figures::Game::Imaginators),
    (Console::Wii, figures::Game::Spyro),
    // A PS3 disc image, its few files copied out (backends/rpcs3/image_copy.rs).
    (Console::Ps3, figures::Game::Spyro),
    (Console::Ps3, figures::Game::Giants),
    (Console::Ps3, figures::Game::SwapForce),
    (Console::Ps3, figures::Game::TrapTeam),
];

/// The games played with a toy other than Skylanders whose pictures the
/// reader knows, by console, toy and, for Disney Infinity, release:
/// Disney Infinity 1.0 and LEGO Dimensions, from the PS3 game's folder, or
/// from what is copied out of its disc image as for the PS3 games above
/// (omoio-portraits v0.4.0's README, commits a581d09 and 782f0ed, read 4 November
/// 2026). The reader tells them by the PS3 title ids core/infinity.rs and
/// core/dimensions.rs know them by.
const TOYS_READ: [(Console, Toy, Option<InfinityGame>); 2] = [
    (Console::Ps3, Toy::Infinity, Some(InfinityGame::One)),
    (Console::Ps3, Toy::ToyPad, None),
];

/// Room left free on the drive on top of the copy, so it is never filled to
/// the last byte.
const SPARE: u64 = 2 << 30;

/// The folder a copy is made in: in Omoio's own data, or when that drive has
/// no room, beside the game.
const COPY_FOLDER: &str = "picture-copy";
pub(crate) const COPY_BESIDE: &str = ".omoio-picture-copy";
/// Where a copy beside a game is noted while it is made, for tidying away
/// one that a run left behind.
const COPY_NOTE: &str = "picture-copy.txt";

const NO_COPY: &str = "Omoio can't read the pictures from this copy of the game.";
const NOT_YET: &str = "Omoio can't read this game's pictures yet.";
const NONE_FOUND: &str = "Omoio found no figure pictures in this copy of the game. Any from before are kept.";

/// The reader while it runs, so it can be stopped.
static RUNNING: Mutex<Option<Child>> = Mutex::new(None);
/// Asks a copy being made to stop.
static CANCEL: AtomicBool = AtomicBool::new(false);
/// The emulator making a copy, by name, so no game starts in it meanwhile.
static COPYING: Mutex<Option<&'static str>> = Mutex::new(None);

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().data_dir().map_err(|e| e.to_string())?.join("Omoio"))
}

/// Where a game's pictures are kept: one folder per game, so each shows its
/// figures as that game draws them.
fn folder(app: &AppHandle, title_id: &str) -> Result<PathBuf, String> {
    if !is_plain_id(title_id) {
        return Err("That game isn't in the library any more.".to_string());
    }
    Ok(data_dir(app)?.join("figure-pictures").join(title_id))
}

#[derive(serde::Serialize)]
pub struct Pictures {
    folder: String,
    /// Each picture's name without `.png`: `<id>-<variant>`, the variant as
    /// four hex digits.
    names: Vec<String>,
    /// What this game has no picture of and another of the user's games had,
    /// by name, with the file: Trap Team's portal takes the bottom halves of
    /// SWAP Force's Skylanders and the Giants, and has a picture of neither,
    /// nor of the elements.
    elsewhere: BTreeMap<String, String>,
    /// Whether there are none yet and the reader can get them from this game,
    /// so the menu and the page say where to.
    to_get: bool,
}

pub(crate) fn png_names(folder: &Path) -> Vec<String> {
    std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| entry.file_name().to_str()?.strip_suffix(".png").map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// The pictures a game has so far. `game` is the one in the library.
pub fn pictures(app: &AppHandle, title_id: &str, game: Option<&Game>) -> Result<Pictures, String> {
    let folder = folder(app, title_id)?;
    let names = png_names(&folder);
    let data = data_dir(app)?;
    let library = Library::load(&data.join("library.json"));
    let (figures, others) = crate::collection::pictures(&data, library.games());
    let elsewhere = figures
        .into_iter()
        .chain(others)
        .filter(|(name, _)| !names.contains(name))
        .map(|(name, file)| (name, file.to_string_lossy().into_owned()))
        .collect();
    Ok(Pictures {
        folder: folder.to_string_lossy().into_owned(),
        to_get: names.is_empty() && game.is_some_and(|game| copies_for(game) && !locked(game)),
        names,
        elsewhere,
    })
}

fn fingerprint(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(target_os = "linux")]
#[path = "figure_pictures_linux.rs"]
mod linux;
#[cfg(target_os = "linux")]
use linux::{named, reader, run, Reader};

/// The reader on Windows is its own program.
#[cfg(windows)]
type Reader = PathBuf;

/// A file as the reader is to be given it.
#[cfg(windows)]
fn named(_reader: &Reader, path: &Path) -> std::ffi::OsString {
    path.as_os_str().to_owned()
}

/// The reader, downloaded the first time and checked every time.
#[cfg(windows)]
async fn reader(app: &AppHandle) -> Result<PathBuf, String> {
    let path = app
        .path()
        .local_data_dir()
        .map_err(|e| e.to_string())?
        .join("Omoio")
        .join("tools")
        .join(READER);
    if std::fs::read(&path).is_ok_and(|bytes| fingerprint(&bytes) == READER_SHA256) {
        return Ok(path);
    }
    let request = crate::net::client().get(READER_URL).header("User-Agent", "Omoio");
    let answered = crate::net::answer("GitHub", "the picture reader", request).await?;
    let bytes = answered.bytes().await.map_err(|why| crate::net::stopped("The picture reader", why))?;
    if fingerprint(&bytes) != READER_SHA256 {
        return Err("The picture reader that came down isn't the one Omoio expects, so it wasn't run.".to_string());
    }
    let unwritable = |_| "Couldn't keep the picture reader in Omoio's folder.".to_string();
    std::fs::create_dir_all(path.parent().ok_or("Couldn't keep the picture reader.")?).map_err(unwritable)?;
    std::fs::write(&path, &bytes).map_err(unwritable)?;
    Ok(path)
}

#[cfg(windows)]
fn run(reader: &Reader) -> Command {
    let mut command = Command::new(reader);
    // The reader writes to a console, and Windows would open a window for it.
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Which game an archive holds, as the reader finds it in the archive's own
/// meta.xml.
fn title_of(reader: &Reader, copy: &Path) -> Option<String> {
    let out = run(reader).arg("title").arg(named(reader, copy)).output().ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|line| line.strip_prefix("title ").map(str::to_string))
}

#[derive(Clone, serde::Serialize)]
struct Progress {
    title_id: String,
    /// "copy" while the emulator makes a copy to read from, "read" while
    /// the pictures are read.
    step: &'static str,
    done: usize,
    of: usize,
}

/// What asking for a game's pictures came to: how many were read, or, for
/// a game whose own files can't be read, what a temporary copy of it would
/// take in bytes, for the user to agree to first.
#[derive(serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Got {
    Pictures(usize),
    Copy { need: u64, free: u64 },
}

/// Whether the reader knows the pictures of a game played with a toy other
/// than Skylanders: its toy as `toys::toy_of` says, and for Disney Infinity
/// its release as `InfinityGame::of` says.
fn reads_toy(console: Console, title_id: &str, title: &str) -> bool {
    let Some(toy) = toys::toy_of(console, title_id, title).filter(|&toy| toy != Toy::Skylanders) else {
        return false;
    };
    let release = if toy == Toy::Infinity { InfinityGame::of(console, title_id, title) } else { None };
    TOYS_READ.contains(&(console, toy, release))
}

/// Whether the reader knows a Skylanders game's pictures.
fn reads_skylanders(console: Console, title: &str) -> bool {
    figures::game_from_title(title).is_some_and(|which| COPIES_FOR.contains(&(console, which)))
}

/// Whether a game's page offers to get its figures' pictures: where its
/// toy's menu works and the reader knows the game. The pictures are only for
/// the menu, and a reader that doesn't know the game would be fetched, and
/// the game looked through, for nothing.
pub fn offered(features: Features, console: Console, title_id: &str, title: &str) -> bool {
    match toys::toy_of(console, title_id, title) {
        Some(Toy::Skylanders) => figures::offers_portal_menu(features, console, title) && reads_skylanders(console, title),
        Some(_) => toys::offers_menu(features, console, title_id, title) && reads_toy(console, title_id, title),
        None => false,
    }
}

/// An encrypted PS3 disc image, which the pictures can't be read from.
fn locked(game: &Game) -> bool {
    game.console == Console::Ps3
        && crate::import::is_image(&game.path)
        && crate::backends::rpcs3::image_encrypted(&game.path)
}

/// Whether the reader knows this game's pictures.
fn copies_for(game: &Game) -> bool {
    reads_skylanders(game.console, &game.title)
        || reads_toy(game.console, &game.title_id, &game.title)
}

fn local_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().local_data_dir().map_err(|e| e.to_string())?.join("Omoio"))
}

/// Where a copy of the game may go, in the order tried.
fn copy_places(app: &AppHandle, game: &Game) -> Vec<PathBuf> {
    let own = local_dir(app).ok().map(|dir| dir.join(COPY_FOLDER));
    let beside = game.path.parent().map(|dir| dir.join(COPY_BESIDE));
    own.into_iter().chain(beside).collect()
}

fn gigabytes(bytes: u64) -> String {
    format!("{:.0} GB", (bytes as f64 / f64::from(1u32 << 30)).ceil())
}

/// The most room free where a copy of the game could go.
fn most_free(app: &AppHandle, game: &Game) -> u64 {
    copy_places(app, game).iter().filter_map(|place| free_space(place)).max().unwrap_or(0)
}

/// Has the emulator make a copy of the game Omoio can read, `need` bytes
/// with room to spare, in the first place with room for it, and returns the
/// folder it is in and the copy to read inside it. The folder is Omoio's
/// alone and goes again after reading.
fn make_copy(
    app: &AppHandle,
    backend: &'static dyn EmulatorBackend,
    game: &Game,
    need: u64,
) -> Result<(PathBuf, PathBuf), String> {
    let playing = app.state::<crate::session::Session>().playing();
    let running = playing.and_then(|playing| crate::backends::for_console(playing.console));
    if running.is_some_and(|running| running.name() == backend.name()) {
        return Err(format!("Close the game first. {} makes a copy of this one to read the pictures from.", backend.name()));
    }
    let places = copy_places(app, game);
    let Some(place) = places.iter().find(|place| free_space(place).is_some_and(|free| free >= need)) else {
        return Err(format!(
            "Reading the pictures needs {} free for a few minutes, and {} is free. Free some room and try again.",
            gigabytes(need),
            gigabytes(most_free(app, game))
        ));
    };
    let copying = Copying::begin(backend.name(), || {
        app.state::<crate::commands::InstallState>().is_installing(backend)
    })?;
    let _ = std::fs::remove_dir_all(place);
    std::fs::create_dir_all(place).map_err(|_| "Couldn't make room for a copy of the game.".to_string())?;
    if let Ok(dir) = data_dir(app) {
        leftovers::add(&dir.join(COPY_NOTE), place);
    }
    CANCEL.store(false, Ordering::Relaxed);
    let progress = |percent: u32| {
        let progress = Progress { title_id: game.title_id.clone(), step: "copy", done: percent as usize, of: 100 };
        let _ = app.emit("figure-pictures", progress);
    };
    let made = backend.make_copy(app, game, place, &progress, &CANCEL);
    drop(copying);
    match made {
        Ok(copy) => Ok((place.clone(), copy)),
        Err(said) => {
            remove_copy(app, place);
            Err(said)
        }
    }
}

fn remove_copy(app: &AppHandle, place: &Path) {
    if let Ok(dir) = data_dir(app) {
        leftovers::remove(&dir.join(COPY_NOTE), place);
    }
}

/// Deletes a copy a run left behind, when Omoio was closed or stopped while
/// one was being made or read.
pub fn tidy(app: &AppHandle) {
    let noted = data_dir(app).map(|dir| leftovers::noted(&dir.join(COPY_NOTE))).unwrap_or_default();
    let own = local_dir(app).map(|dir| dir.join(COPY_FOLDER)).ok().filter(|own| own.exists());
    if (noted.is_empty() && own.is_none()) || !crate::backends::processes::only_omoio() {
        return;
    }
    for place in noted.iter().filter(|place| place.ends_with(COPY_BESIDE) || place.ends_with(COPY_FOLDER)) {
        remove_copy(app, place);
    }
    if let Some(own) = own {
        let _ = std::fs::remove_dir_all(own);
    }
}

/// The emulator busy making a copy of a game, by name.
pub fn copying() -> Option<&'static str> {
    *COPYING.lock().unwrap()
}

/// An emulator marked as making a copy until this is dropped.
struct Copying;

impl Copying {
    /// Marks `emulator`, unless `installing` says it is being installed: its
    /// copier would run from files being replaced. Marked before asking, as
    /// an install marks itself before it asks about a copy
    /// (`commands::install_dolphin`), so the two never both go ahead.
    fn begin(emulator: &'static str, installing: impl FnOnce() -> bool) -> Result<Self, String> {
        *COPYING.lock().unwrap() = Some(emulator);
        if installing() {
            *COPYING.lock().unwrap() = None;
            return Err(format!("{emulator} is being updated. Try again when that is done."));
        }
        Ok(Self)
    }
}

impl Drop for Copying {
    fn drop(&mut self) {
        *COPYING.lock().unwrap() = None;
    }
}

static READING: AtomicBool = AtomicBool::new(false);

/// A game's pictures being got, until this is dropped. One at a time, since
/// `RUNNING` and `CANCEL` belong to a single read and a second one would
/// leave the first with no way to be stopped.
struct Reading;

impl Reading {
    fn begin() -> Result<Self, String> {
        if READING.swap(true, Ordering::Relaxed) {
            return Err("Omoio is already getting a game's figure pictures. Try again when that is done.".to_string());
        }
        Ok(Self)
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        READING.store(false, Ordering::Relaxed);
    }
}

/// Reads the figures' pictures out of the game and keeps them, in place of
/// any from before, and says how many there are. Progress goes out as
/// `figure-pictures` events. A game whose own files can't be read gets a
/// temporary copy first, once `copy` says the user agreed to it, and the
/// copy is deleted again whatever happens.
pub async fn get(app: AppHandle, backend: &'static dyn EmulatorBackend, game: Game, copy: bool) -> Result<Got, String> {
    let _reading = Reading::begin()?;
    CANCEL.store(false, Ordering::Relaxed);
    // The reader takes a PS3 game's folder only. A plain disc image is
    // copied from (backends/rpcs3/image_copy.rs); an encrypted one can't be
    // read without its key, so the reader isn't fetched for nothing.
    if locked(&game) {
        return Err(crate::backends::rpcs3::ENCRYPTED_IMAGE.to_string());
    }
    // Nor is it fetched for a Disney Infinity or LEGO Dimensions release it
    // doesn't know.
    let toy = toys::toy_of(game.console, &game.title_id, &game.title);
    if toy.is_some_and(|toy| toy != Toy::Skylanders) && !reads_toy(game.console, &game.title_id, &game.title) {
        return Err(NOT_YET.to_string());
    }
    let reader = reader(&app).await?;
    let folder = folder(&app, &game.title_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(found) = backend.readable_copy(&app, &game, &|path| title_of(&reader, path)) {
            return read(&app, &reader, &game, &found, &folder).map(Got::Pictures);
        }
        let need = backend.copy_size(&game).ok_or(NO_COPY)? + SPARE;
        if !copies_for(&game) {
            return Err(NOT_YET.to_string());
        }
        if !copy {
            return Ok(Got::Copy { need, free: most_free(&app, &game) });
        }
        let (place, copy) = make_copy(&app, backend, &game, need)?;
        let read = read(&app, &reader, &game, &copy, &folder);
        remove_copy(&app, &place);
        read.map(Got::Pictures)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The language to read the upgrades' texts in: the one games start in, or
/// English, as the rest of Omoio is, where the player picked none or no
/// Skylanders game has it. By the reader's names (its README, "Upgrades").
fn upgrade_language(picked: Option<&str>) -> &'static str {
    match picked {
        Some("de") => "de",
        Some("fr") => "fr",
        Some("es") => "es",
        Some("it") => "it",
        Some("nl") => "nl",
        Some("da") => "da",
        Some("sv") => "sv",
        Some("no") => "no",
        Some("fi") => "fi",
        Some("pt-pt" | "pt-br") => "pt",
        _ => "en",
    }
}

/// What to tell the player when the reader didn't finish. It ends with 1
/// when it says why, in words for them. Any other ending is a crash, and
/// what it wrote then is only for the log.
fn why_it_failed(code: Option<i32>, said: &str) -> String {
    match said.trim() {
        said if code == Some(1) && !said.is_empty() => said.to_string(),
        _ => "Couldn't read the pictures out of the game.".to_string(),
    }
}

/// What a read came to, for Omoio's log: how many pictures, and the first of
/// those the reader left out with its reason, `<name> <why>`. A player whose
/// menu showed only the element for Snap Shot had a log that said nothing of
/// it (October 2026).
fn read_said(title_id: &str, written: usize, skipped: &[String]) -> String {
    const NAMED: usize = 10;
    let mut said = format!("Read {written} pictures from {title_id}, {} left out", skipped.len());
    if !skipped.is_empty() {
        said += &format!(": {}", skipped[..skipped.len().min(NAMED)].join("; "));
    }
    said
}

fn read(app: &AppHandle, reader: &Reader, game: &Game, copy: &Path, folder: &Path) -> Result<usize, String> {
    // Written beside and swapped in at the end, so a run that fails or is
    // stopped leaves the pictures from before as they were.
    let fresh = folder.with_extension("new");
    let _ = std::fs::remove_dir_all(&fresh);
    let picked = data_dir(app).ok().and_then(|dir| Settings::load(&dir.join("settings.json")).game_language);
    if CANCEL.load(Ordering::Relaxed) {
        let _ = std::fs::remove_dir_all(&fresh);
        return Err("Stopped. The pictures from before are kept.".to_string());
    }
    let mut cmd = run(reader);
    cmd.arg("pictures")
        .arg(named(reader, copy))
        .arg(named(reader, &fresh))
        .args(READS_UPGRADES.then(|| upgrade_language(picked.as_deref())))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().map_err(|_| "Couldn't start the picture reader.".to_string())?;
    let (out, err) = (child.stdout.take(), child.stderr.take());
    // Drain stderr concurrently so a verbose reader cannot block on a full pipe.
    let stderr_thread = std::thread::spawn(move || {
        let mut said = String::new();
        if let Some(mut err) = err {
            let _ = err.read_to_string(&mut said);
        }
        said
    });
    {
        let mut running = RUNNING.lock().unwrap();
        if CANCEL.load(Ordering::Relaxed) {
            #[cfg(target_os = "linux")]
            unsafe {
                let _ = libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL);
            }
            let _ = child.kill();
            let _ = child.wait();
            drop(running);
            let _ = stderr_thread.join();
            let _ = std::fs::remove_dir_all(&fresh);
            return Err("Stopped. The pictures from before are kept.".to_string());
        }
        *running = Some(child);
    }

    let mut written = 0;
    let mut skipped = Vec::new();
    for line in out.map(BufReader::new).into_iter().flat_map(BufRead::lines).map_while(Result::ok) {
        if let Some((done, of)) = line.strip_prefix("progress ").and_then(|rest| rest.split_once(' ')) {
            let progress = Progress {
                title_id: game.title_id.clone(),
                step: "read",
                done: done.parse().unwrap_or(0),
                of: of.parse().unwrap_or(0),
            };
            let _ = app.emit("figure-pictures", progress);
        } else if let Some(count) = line.strip_prefix("done ") {
            written = count.parse().unwrap_or(0);
        } else if let Some(picture) = line.strip_prefix("skipped ") {
            skipped.push(picture.to_string());
        }
    }
    let Some(mut child) = RUNNING.lock().unwrap().take() else {
        let _ = stderr_thread.join();
        let _ = std::fs::remove_dir_all(&fresh);
        return Err("Stopped. The pictures from before are kept.".to_string());
    };
    let ended = child.wait().ok();
    let said = stderr_thread.join().unwrap_or_default();
    if !ended.is_some_and(|status| status.success()) {
        let _ = std::fs::remove_dir_all(&fresh);
        crate::omoio_log::line(&format!("The picture reader failed: {}", said.trim().replace(['\r', '\n'], " ")));
        return Err(why_it_failed(ended.and_then(|status| status.code()), &said));
    }
    if CANCEL.load(Ordering::Relaxed) {
        let _ = std::fs::remove_dir_all(&fresh);
        return Err("Stopped. The pictures from before are kept.".to_string());
    }
    crate::omoio_log::line(&read_said(&game.title_id, written, &skipped));
    if !has_figures(&fresh) {
        let _ = std::fs::remove_dir_all(&fresh);
        crate::omoio_log::line(&format!("None of them is of a figure, so {}'s pictures from before are kept", game.title_id));
        return Err(NONE_FOUND.to_string());
    }
    if READS_UPGRADES {
        crate::upgrades::note_none(game, &fresh);
    }
    let _ = std::fs::remove_dir_all(folder);
    std::fs::rename(&fresh, folder).map_err(|_| "Couldn't keep the pictures in Omoio's folder.".to_string())?;
    Ok(written)
}

/// Whether a read got a picture of any figure. The reader also ends well
/// with only the elements' symbols, or with nothing. A figure's picture is
/// named by its number, every other by a word.
fn has_figures(folder: &Path) -> bool {
    png_names(folder).iter().any(|name| name.starts_with(|first: char| first.is_ascii_digit()))
}

/// Stops the reader if it is running, or the copy it would read from.
pub fn stop() {
    CANCEL.store(true, Ordering::Relaxed);
    if let Some(mut child) = RUNNING.lock().unwrap().take() {
        #[cfg(target_os = "linux")]
        // SAFETY: sending SIGKILL to the process group we placed the child in
        // (or the child alone if it did not start its own group).
        unsafe {
            let _ = libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL);
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_ids_become_folders() {
        assert!(is_plain_id("WUD87E51FD0F7F95"));
        assert!(is_plain_id("0005000010140400"));
        assert!(!is_plain_id("..\\..\\Windows"));
        assert!(!is_plain_id(""));
    }

    #[test]
    fn a_crash_of_the_reader_is_not_shown() {
        let plain = "Couldn't read the pictures out of the game.";
        assert_eq!(why_it_failed(Some(1), "Couldn't find a game's files in this folder.\n"), "Couldn't find a game's files in this folder.");
        assert_eq!(why_it_failed(Some(1), "\n"), plain);
        assert_eq!(why_it_failed(Some(101), "thread 'main' panicked at src\\main.rs:1:1:\nindex out of bounds"), plain);
        assert_eq!(why_it_failed(None, "words"), plain);
    }

    #[test]
    fn pictures_left_out_are_named_in_the_log() {
        assert_eq!(read_said("BLES02055", 90, &[]), "Read 90 pictures from BLES02055, 0 left out");
        let skipped = vec!["462-3000 A picture in the game doesn't read.".to_string(); 30];
        let said = read_said("BLES02055", 60, &skipped);
        assert!(said.starts_with("Read 60 pictures from BLES02055, 30 left out: 462-3000 A picture"), "{said}");
        assert_eq!(said.matches("462-3000").count(), 10, "only the first few");
    }

    #[test]
    fn a_read_counts_only_with_a_figure_in_it() {
        let dir = std::env::temp_dir().join(format!("omoio-has-figures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!has_figures(&dir), "no folder");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!has_figures(&dir), "an empty folder");
        for other in ["element-fire.png", "villain-12.png", "movement-dig.png", "upgrades.json"] {
            std::fs::write(dir.join(other), b"").unwrap();
        }
        assert!(!has_figures(&dir), "symbols and villains alone");
        for figure in ["16-0000.png", "1000001.png"] {
            std::fs::write(dir.join(figure), b"").unwrap();
            assert!(has_figures(&dir), "{figure}");
            std::fs::remove_file(dir.join(figure)).unwrap();
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_first_reader_with_upgrades_switches_them_on() {
        assert_eq!(READS_UPGRADES, !READER_URL.contains("/v0.4.0/"));
    }

    #[test]
    fn upgrades_are_read_in_the_language_games_start_in() {
        // The reader's own names for them.
        let reads = ["en", "fr", "de", "es", "it", "nl", "da", "sv", "no", "fi", "pt", "es-mx"];
        for language in &crate::core::language::LANGUAGES {
            assert!(reads.contains(&upgrade_language(Some(language.id))), "{}", language.id);
        }
        assert_eq!(upgrade_language(Some("da")), "da");
        assert_eq!(upgrade_language(Some("ja")), "en", "no Skylanders game has it");
        assert_eq!(upgrade_language(None), "en");
    }

    #[test]
    fn the_fingerprint_is_sha256_in_hex() {
        assert_eq!(fingerprint(b"hello"), "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824");
    }

    #[test]
    fn one_game_s_pictures_are_read_at_a_time() {
        let first = Reading::begin().unwrap();
        assert!(Reading::begin().is_err());
        drop(first);
        assert!(Reading::begin().is_ok(), "a refused read leaves the way free too");
    }

    #[test]
    fn no_copy_is_made_while_its_emulator_is_installed() {
        assert!(Copying::begin("Dolphin", || true).is_err());
        assert_eq!(copying(), None, "a refused copy leaves no mark");
        let copy = Copying::begin("Dolphin", || {
            assert_eq!(copying(), Some("Dolphin"), "marked before the install is asked about");
            false
        })
        .unwrap();
        assert_eq!(copying(), Some("Dolphin"));
        drop(copy);
        assert_eq!(copying(), None);
    }

    use Console::*;

    fn game(console: Console, title_id: &str, title: &str) -> Game {
        Game {
            console,
            title_id: title_id.to_string(),
            title: title.to_string(),
            version: None,
            update_version: None,
            path: PathBuf::new(),
            size_bytes: 0,
        }
    }

    #[test]
    fn the_reader_knows_disney_infinity_1_0_and_lego_dimensions_on_the_ps3() {
        // The title ids the reader tells the two games by (omoio-portraits'
        // src/infinity.rs and src/dimensions.rs, `TITLE_IDS`, 4 November
        // 2026), whatever the name says.
        for id in ["BLUS30977", "BLES01842", "BLES01843", "BLES01844", "BLES02105", "BLUS31473"] {
            assert!(reads_toy(Ps3, id, ""), "{id}");
        }
        assert!(reads_toy(Ps3, "BLES01844", "Disney Infinity"));
        assert!(reads_toy(Ps3, "BLUS31473", "LEGO® DIMENSIONS™"));
        for (console, id, title) in [
            (Ps3, "BLUS31418", "Disney Infinity: Marvel Super Heroes"),
            (Ps3, "BLES02064", "Disney Infinity [2.0]"),
            (Ps3, "BLUS31522", "Disney Infinity 3.0"),
            (Ps3, "NPUB31657", "Disney Infinity 3.0"),
            (WiiU, "0005000010136F00", "Disney Infinity"),
            (WiiU, "0005000010195D00", "LEGO® DIMENSIONS™"),
            (WiiU, "WUD0123456789ABC", "LEGO Dimensions"),
            (Wii, "SQIE4Q", "Disney Infinity"),
        ] {
            assert!(!reads_toy(console, id, title), "{title} {id}");
        }
        // A Skylanders game goes by its title, as it always has, and a game
        // with no toy isn't one of these.
        assert!(!reads_toy(Ps3, "BLES01844", "Skylanders Giants"));
        assert!(!reads_toy(Ps3, "BLES02055", "LittleBigPlanet 3"));
    }

    #[test]
    fn a_toy_games_page_offers_its_pictures_where_its_menu_works_and_the_reader_knows_it() {
        let base = Features { infinity: true, ..Features::default() };
        let pad = Features { toypad: true, ..Features::default() };
        assert!(offered(base, Ps3, "BLES01844", "Disney Infinity"));
        assert!(offered(base, Ps3, "BLUS30977", ""));
        assert!(offered(pad, Ps3, "BLES02105", "LEGO® DIMENSIONS™"));
        assert!(offered(pad, Ps3, "BLUS31473", ""));
        // Not where the emulator doesn't fill the toy.
        assert!(!offered(Features::default(), Ps3, "BLES01844", "Disney Infinity"));
        assert!(!offered(pad, Ps3, "BLES01844", "Disney Infinity"));
        assert!(!offered(base, Ps3, "BLES02105", "LEGO® DIMENSIONS™"));
        // Not where the menu works and the reader doesn't know the game.
        assert!(!offered(base, Ps3, "BLUS31418", "Disney Infinity: Marvel Super Heroes"));
        assert!(!offered(base, Ps3, "BLUS31522", "Disney Infinity 3.0"));
        // Not where the menu isn't offered.
        assert!(!offered(pad, WiiU, "0005000010195D00", "LEGO® DIMENSIONS™"));
        assert!(!offered(base, WiiU, "0005000010136F00", "Disney Infinity"));
    }

    #[test]
    fn a_skylanders_page_offers_its_pictures_where_its_menu_works_and_the_reader_knows_it() {
        let titles = [
            "Skylanders: Spyro's Adventure",
            "Skylanders Giants",
            "Skylanders SWAP Force",
            "Skylanders Trap Team",
            "Skylanders SuperChargers",
            "Skylanders Imaginators",
            "Skylanders Battlecast",
            "LittleBigPlanet 3",
            "Infinity Runner",
            "LEGO Marvel Super Heroes",
            "",
        ];
        let every = Features { portal: true, infinity: true, toypad: true, ..Features::default() };
        for features in [Features::default(), Features { portal: true, ..Features::default() }, every] {
            for console in Console::ALL {
                for id in ["BLES02055", "0005000010142D00", "WUD0123456789ABC", "SX7P52", ""] {
                    for title in titles {
                        let known = figures::offers_portal_menu(features, console, title)
                            && !(console == WiiU && ["Skylanders: Spyro's Adventure", "Skylanders Giants"].contains(&title))
                            && !(console == Ps3 && ["Skylanders SuperChargers", "Skylanders Imaginators"].contains(&title))
                            && !(console == Wii && title != "Skylanders: Spyro's Adventure");
                        assert_eq!(offered(features, console, id, title), known, "{console:?} {title} {id}");
                    }
                }
            }
        }
        // A Skylanders game stays one whatever its id, a toy's among them.
        assert!(offered(every, Ps3, "BLES01844", "Skylanders Giants"));
    }

    #[test]
    fn copies_are_made_for_the_games_they_always_were() {
        let copies = |console, title| copies_for(&game(console, "WUD0123456789ABC", title));
        for title in ["Skylanders SWAP Force", "Skylanders Trap Team", "Skylanders SuperChargers", "Skylanders Imaginators"] {
            assert!(copies(WiiU, title), "{title}");
            assert!(!copies(Wii, title), "{title}");
        }
        assert!(copies(Wii, "Skylanders: Spyro's Adventure"));
        assert!(!copies(WiiU, "Skylanders Giants"));
        // A PS3 disc image of one of these four has its few files copied out.
        assert!(copies(Ps3, "Skylanders Giants"));
        assert!(!copies(Ps3, "Skylanders SuperChargers"));
        // The reader doesn't know the Wii U's and the Wii's toy games, so no
        // copy of one is made.
        assert!(!copies(WiiU, "Disney Infinity"));
        assert!(!copies(WiiU, "LEGO Dimensions"));
        assert!(!copies(Wii, "Disney Infinity"));
        assert!(!copies(Ps3, "LittleBigPlanet 3"));
    }
}
