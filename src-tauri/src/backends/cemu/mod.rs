//! Cemu as the Wii U's emulator.
//!
//! Every name here was read out of Cemu's own source at tag v2.6 or measured
//! on its release. What was found, and how, is in docs/what-we-verified.md.

pub mod added_packs;
pub mod button_signs;
pub mod compat;
pub mod controllers;
#[cfg_attr(not(windows), path = "../../linux/convert.rs")]
pub mod convert;
pub mod extras;
pub mod game_profile;
pub mod gx2;
pub mod infinity;
pub mod keys;
pub(crate) mod old;
pub mod pack_folders;
pub mod packs;
pub mod portal;
pub mod release;
pub mod sdl;
#[cfg_attr(not(windows), path = "../../linux/start_errors.rs")]
pub mod start_errors;
pub mod toypad;
mod waiting;
pub mod wua;

use super::{not_unpacked, not_written, Seat, Temporary};
use crate::core::console::{Console, Features};
use crate::core::coop::turns::Way;
use crate::core::files::{change_list, read_list};
use crate::core::ending::OtherCemu;
use crate::core::game_buttons::ButtonPictures;
use crate::core::import_warning::Imported;
use crate::core::library::Game;
use crate::core::picture::{Picture, Screen};
use crate::core::settings::Settings;
use crate::core::toys::{Toy, ToyFigure};
use crate::core::types::Progress;
use crate::net::{answer, or_cancelled, stopped};
use crate::prepared_graphics::Prepared;
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;

const USER_AGENT: &str = "Omoio";

/// Cemu prints nothing for `--version` when started without a console, which
/// is how Omoio starts it (tested), so the release tag is kept here instead.
const VERSION_FILE: &str = "omoio-version.txt";

pub fn install_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let local_data = app.path().local_data_dir().map_err(|e| e.to_string())?;
    Ok(local_data.join("Omoio").join("cemu"))
}

/// Where Cemu's program is in Omoio's folder for it.
#[cfg(windows)]
const PROGRAM: &str = "Cemu.exe";
#[cfg(not(windows))]
const PROGRAM: &str = "app/usr/bin/Cemu";

fn exe_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(install_dir(app)?.join(PROGRAM))
}

/// Whether player 1 has to be on a Pro Controller here
/// (`controllers::PRO_FIRST`). Known by name as well as by id: a disc image's
/// id is known only once Cemu has run it, and a game's first start is when it
/// needs this.
fn needs_pro_first(app: &AppHandle, game: &Game) -> bool {
    use crate::core::figures::{game_from_title, Game::{Spyro, TrapTeam}};
    matches!(game_from_title(&game.title), Some(Spyro | TrapTeam))
        || title_id_for(app, game).is_some_and(|id| controllers::PRO_FIRST.contains(&id.as_str()))
}

/// Whether only player 1's GamePad may be connected here
/// (`controllers::GAMEPAD_ONLY`).
fn gamepad_only(app: &AppHandle, game: &Game) -> bool {
    controllers::gamepad_only(&game.title, title_id_for(app, game).as_deref())
}

/// The player with the GamePad in this game, counted from 0, or none. A choice
/// made before a game was known to take only the GamePad no longer counts.
fn gamepad_in(app: &AppHandle, game: &Game) -> Option<usize> {
    if gamepad_only(app, game) {
        return Some(0);
    }
    controllers::gamepad_player(gamepad_choice(app, game).as_deref(), needs_pro_first(app, game))
}

fn start(app: &AppHandle, game: &Game) -> Result<crate::process_watch::Launched, String> {
    let exe = exe_path(app)?;
    if !exe.is_file() {
        return Err("Install Cemu first, in Settings, under Emulators. Then you can play.".to_string());
    }
    if !game.path.exists() {
        return Err("This game isn't where it was. Reconnect the drive it's on.".to_string());
    }
    let pro = needs_pro_first(app, game);
    let chosen = gamepad_choice(app, game);
    let alone = gamepad_only(app, game);
    let gamepad = gamepad_in(app, game);
    let seated = match controllers::seat(app, gamepad, pro, alone) {
        Ok(connected) => controllers::seats_told(gamepad, connected),
        Err(why) => format!("the players as Cemu had them, since they couldn't be seated: {why}"),
    };
    let in_cemu = install_dir(app).ok().zip(title_id_for(app, game)).map(|(install, id)| controllers::named_in_cemu(&install, &id));
    crate::omoio_log::line(&format!(
        "Cemu: {} starts with {seated}{}{}",
        game.title,
        if chosen.is_some() && !alone { ", as chosen for this game" } else { "" },
        in_cemu.unwrap_or_default()
    ));
    // The game's own folder or .wua, so Cemu reads its meta and starts it
    // as a proper title rather than in the standalone mode it keeps for
    // loose programs. Given a .wua, Cemu starts the title `game_in_wua`
    // picks (checked with Trap Team, 6 October 2026). Not `-f`: Omoio places the picture itself, in its window
    // or across the screen, the same as it does for RPCS3.
    let mut command = command(&exe);
    // On Linux it is Cemu that fills the screen: its menu bar stays otherwise.
    #[cfg(not(windows))]
    command.arg("-f");
    let child = command
        .arg("-g")
        .arg(&game.path)
        .spawn()
        .map_err(|e| e.to_string())?;
    // Taken before the child goes to start_errors, whose thread lets it go,
    // and with it the handle the spawn gave it, a minute in at most
    // (`start_errors::WATCH`).
    let launched = crate::process_watch::Launched::from_child(&child);
    let pid = launched.pid;
    crate::dsu::follow(pid);
    let process = crate::process_watch::Watched::from_child(&child);
    start_errors::watch(child, game.path.to_string_lossy().into_owned());
    let keeps_own = keeps_own_buttons(app, game);
    if let (Some(why), Some(_)) = (keeps_own, button_signs::actions(&game.title, title_id_for(app, game).as_deref())) {
        crate::omoio_log::line(&format!("{} shows its own buttons: {why:?}", game.title));
    }
    // Any toy's figures go through the server, and so does keeping the game
    // deaf behind a menu (portal.rs, `hush`).
    if plugged_in(app, game).is_some() {
        portal::prepare(pid, release::lacks_toys(detect_version(app).as_deref()));
        if let Some(process) = process.filter(|_| keeps_own.is_none()) {
            button_signs::show(
                app,
                button_signs::Started {
                    title: game.title.clone(),
                    library_id: game.title_id.clone(),
                    title_id: title_id_for(app, game),
                    process,
                    stick_dpad: pro && gamepad != Some(0),
                },
            );
        }
    }
    Ok(launched)
}

pub fn detect_version(app: &AppHandle) -> Option<String> {
    version_in(&install_dir(app).ok()?)
}

fn version_in(dir: &Path) -> Option<String> {
    if !dir.join(PROGRAM).is_file() {
        return None;
    }
    let tag = std::fs::read_to_string(dir.join(VERSION_FILE)).ok()?;
    let tag = tag.trim();
    Some(tag.strip_prefix('v').unwrap_or(tag).to_string())
}

fn emit(app: &AppHandle, stage: &str, bytes: u64, total: u64) {
    let _ = app.emit(
        "cemu-install-progress",
        Progress {
            stage: stage.to_string(),
            bytes,
            total,
        },
    );
}

/// The release the Cemu installed is updated to, as `detect_version` reports
/// it: the newest one checked (release.rs), never Cemu's latest.
fn newest_version(app: &AppHandle) -> String {
    release::builds().newest(chosen(app), detect_version(app).as_deref()).to_string()
}

/// The Cemu the player chose last.
fn chosen(app: &AppHandle) -> release::Build {
    release::Build::chosen(&settings_file(app).map(|file| Settings::load(&file)).unwrap_or_default())
}

/// The Cemu to try instead when games crash in the one installed.
pub fn other_cemu(app: &AppHandle) -> Option<OtherCemu> {
    release::builds().other(chosen(app), detect_version(app).as_deref())
}

/// Downloads a release Omoio was checked against (release.rs), checks it is
/// the file that was published, and unpacks it into Omoio's folder. Returns
/// the version installed. `build` switches to another of them, and `None`
/// keeps to whichever was chosen last. Each goes over the one before: the
/// saves, keys and settings are all in `portable`, which no release holds, so
/// they stay.
pub async fn install(app: AppHandle, build: Option<release::Build>, cancel: Arc<AtomicBool>) -> Result<String, String> {
    let settings_file = settings_file(&app)?;
    let build = build.unwrap_or_else(|| release::Build::chosen(&Settings::load(&settings_file)));
    let (build, release) = release::builds().to_install(build);
    let client = crate::net::client();

    emit(&app, "checking", 0, 0);
    if !crate::vc_runtime::present() {
        emit(&app, "runtime", 0, 0);
        crate::vc_runtime::ensure(&cancel, |done, total| emit(&app, "runtime", done, total)).await?;
        // What goes wrong from here on isn't the runtime's.
        emit(&app, "downloading", 0, 0);
    }
    let dir = install_dir(&app)?;
    let not_written = |why: std::io::Error| not_written("Cemu", &why);
    std::fs::create_dir_all(&dir).map_err(not_written)?;
    let zip_path = dir.join(release.file);
    let _zip_path = Temporary(zip_path.clone());

    let request = client.get(release.download).header("User-Agent", USER_AGENT);
    let download = or_cancelled(&cancel, answer("GitHub", "Cemu", request)).await.ok_or("cancelled")??;
    let total = download.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(&zip_path).await.map_err(not_written)?;
    let mut stream = download.bytes_stream();
    let mut done: u64 = 0;
    let mut hasher = Sha256::new();
    loop {
        let Some(next) = or_cancelled(&cancel, stream.next()).await else {
            return Err("cancelled".to_string());
        };
        let Some(chunk) = next else {
            break;
        };
        let chunk = chunk.map_err(|why| stopped("Cemu", why))?;
        file.write_all(&chunk).await.map_err(not_written)?;
        hasher.update(&chunk);
        done += chunk.len() as u64;
        emit(&app, "downloading", done, total);
    }
    file.flush().await.map_err(not_written)?;
    drop(file);
    let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != release.sha256 {
        return Err("The Cemu download wasn't the file Omoio expects. Try again in a while.".to_string());
    }

    // Its files are held open while it runs, one opened on its own or left
    // making a copy included, and an update that met one part way through
    // would leave Cemu half old, half new.
    if super::processes::running(&exe_path(&app)?) {
        return Err("Close Cemu first. It can't be replaced while it runs.".to_string());
    }
    emit(&app, "extracting", 0, 1);
    let (from, into) = (zip_path.clone(), dir.clone());
    tauri::async_runtime::spawn_blocking(move || unpack(&from, &into))
        .await
        .map_err(|e| e.to_string())??;

    // A folder named portable beside Cemu.exe keeps its settings, saves and
    // cache inside Omoio's folder instead of %APPDATA%\Cemu, where the user
    // may already have a Cemu of their own.
    std::fs::create_dir_all(dir.join("portable")).map_err(not_written)?;
    // The choice is kept first, so the version written is never one the next
    // update check would replace.
    if release::Build::chosen(&Settings::load(&settings_file)) != build {
        Settings::edit(&settings_file, |settings| build.keep(settings))?;
    }
    std::fs::write(dir.join(VERSION_FILE), release.tag).map_err(not_written)?;

    emit(&app, "done", 1, 1);
    detect_version(&app).ok_or_else(|| "Cemu unpacked, but its program isn't where it should be.".to_string())
}

/// Cemu takes the folder its AppImage is in for the one its program is in
/// (`DeterminePaths`, gui/CemuApp.cpp, v2.6), so it looks there for these.
#[cfg(not(windows))]
fn unpack(file: &Path, dest: &Path) -> Result<(), String> {
    use crate::linux::appimage;
    appimage::unpack("Cemu", file, dest, PROGRAM)?;
    ["resources", "gameProfiles"]
        .iter()
        .try_for_each(|name| appimage::link(dest, name, &format!("usr/share/Cemu/{name}")))
        .map_err(|why| not_written("Cemu", &why))
}

/// The release zip holds one folder, such as `Cemu_2.6/`, around everything.
/// It is dropped, so Cemu.exe sits in Omoio's folder whatever the version.
/// Nothing is ever unpacked into `portable`, where the saves, settings and
/// keys are, so installing again can't touch them.
#[cfg(windows)]
fn unpack(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let failed = |why: std::io::Error| not_unpacked("Cemu", &why);
    let file = std::fs::File::open(zip_path).map_err(failed)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|why| failed(why.into()))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|why| failed(why.into()))?;
        // enclosed_name already refuses anything that climbs out of the folder.
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        let Some(inner) = without_top_folder(&name) else {
            continue;
        };
        if inner.components().next().is_some_and(|first| first.as_os_str().eq_ignore_ascii_case("portable")) {
            continue;
        }
        let target = dest.join(inner);
        if entry.is_dir() {
            std::fs::create_dir_all(&target).map_err(failed)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(failed)?;
        }
        let mut out = std::fs::File::create(&target).map_err(failed)?;
        std::io::copy(&mut entry, &mut out).map_err(failed)?;
    }
    Ok(())
}

#[cfg(windows)]
fn without_top_folder(path: &Path) -> Option<PathBuf> {
    let mut parts = path.components();
    parts.next()?;
    let rest: PathBuf = parts.collect();
    (!rest.as_os_str().is_empty()).then_some(rest)
}

/// A file's own name, lower case, wherever it sits.
fn file_name(name: &str) -> String {
    name.rsplit(['/', '\\']).next().unwrap_or(name).to_ascii_lowercase()
}

/// A Wii U disc image, which Cemu reads with the user's own keys.
fn is_disc_image(name: &str) -> bool {
    let file = file_name(name);
    file.ends_with(".wud") || file.ends_with(".wux")
}

/// A download in NUS form, which carries a `title.tmd` beside its encrypted
/// content and needs its ticket as well as a key (what-we-verified.md,
/// "Formats"). Omoio does not take those.
fn is_download(name: &str) -> bool {
    file_name(name) == "title.tmd"
}

/// Why a dump with these file names cannot be taken, if it cannot. A
/// readable game in there wins, so a `title.tmd` or an image left beside an
/// unpacked copy or a .wua never turns the copy away.
fn refusal(names: &[String], have_keys: bool) -> Option<String> {
    if names.iter().any(|name| readable_meta(name) || is_archive(name)) {
        return None;
    }
    if names.iter().any(|name| is_download(name)) {
        return Some(
            "This Wii U download is encrypted and needs its ticket, which Omoio doesn't take. \
             Omoio takes Wii U games unpacked into code, content and meta folders, or disc images."
                .to_string(),
        );
    }
    if names.iter().any(|name| is_split_part(name)) {
        return Some(SPLIT.to_string());
    }
    if !have_keys && names.iter().any(|name| is_disc_image(name)) {
        return Some(NEEDS_KEYS.to_string());
    }
    None
}

pub const NEEDS_KEYS: &str =
    "This Wii U disc image needs your keys to read. Add them in Settings, under Emulators, then import it again.";

const SPLIT: &str = "This Wii U disc image is split into parts, which Cemu can't play. Join the parts into one \
                     .wud file, then import that.";

/// One part of a disc dumped to a card that holds no file over 4 GB, named
/// game_part1.wud, game_part2.wud and on. Cemu opens one file and knows no
/// parts (`wud_open`, src/Cafe/Filesystem/WUD/wud.cpp, v2.6).
fn is_split_part(name: &str) -> bool {
    let file = file_name(name);
    let part = file.strip_suffix(".wud").and_then(|stem| stem.rsplit_once("_part"));
    part.is_some_and(|(_, number)| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

/// The one disc image picked, or the one inside the folder picked, at the top
/// or one level down, which is where an archive unpacks it. Two or more is
/// not clear, so none.
fn disc_image(picked: &Path) -> Option<PathBuf> {
    one_file(picked, is_disc_image)
}

/// The one .wua picked, or found where `disc_image` looks.
fn wua_file(picked: &Path) -> Option<PathBuf> {
    one_file(picked, is_archive)
}

fn one_file(picked: &Path, kind: fn(&str) -> bool) -> Option<PathBuf> {
    let is_image = |path: &Path| path.is_file() && kind(&path.to_string_lossy()) && !super::is_mac_leftover(path);
    if is_image(picked) {
        return Some(picked.to_path_buf());
    }
    if !picked.is_dir() {
        return None;
    }
    let mut found = Vec::new();
    for entry in std::fs::read_dir(picked).ok()?.flatten() {
        let path = entry.path();
        if is_image(&path) {
            found.push(path);
        } else if path.is_dir() {
            if let Ok(inner) = std::fs::read_dir(&path) {
                found.extend(inner.flatten().map(|e| e.path()).filter(|p| is_image(p)));
            }
        }
    }
    (found.len() == 1).then(|| found.remove(0))
}

/// A game's name from its image's file name, without the region and language
/// notes such names carry: "Game (Europe) (En,Fr)" is "Game".
fn title_from_file(stem: &str) -> String {
    let mut title = String::new();
    let mut depth = 0;
    for c in stem.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth as i32 - 1).max(0) as usize,
            _ if depth == 0 => title.push(c),
            _ => {}
        }
    }
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        stem.to_string()
    } else {
        title
    }
}

/// An id for a disc image, which cannot be read for its real one without
/// decrypting it. Made from the product code on the disc (`product_code`),
/// so two games in files of the same name, as disc dumpers call every one
/// game.wud, are two games. Up to 0.4.0 it was made from the file's name, as
/// it still is for an image with no code (`older_id`).
fn disc_id(name: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in name.to_lowercase().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("WUD{:013X}", hash >> 12)
}

fn code_id(code: &str) -> String {
    disc_id(&format!("WUP-P-{code}"))
}

/// The product code at the start of a Wii U disc, "WUP-P-AS7J-00-...", as
/// the four letters after "WUP-P-". It is in the clear: Cemu reads it as it
/// lies, with no key (`DiscHeaderA`, src/Cafe/Filesystem/FST/FST.cpp lines
/// 121 to 125 and 249 to 252), and decrypts only from the partition table at
/// 0x18000 on (lines 137 to 140, 196 to 209 and 260 to 265). It tells a .wud
/// by its "WUP-" (Cafe/TitleList/TitleInfo.cpp lines 38 to 56; Bertrram/Cemu
/// v2.6-1). A .wux keeps the disc's sectors behind an index table: a 32
/// byte header of "WUX0" and 0x1099D02E, the sector size and the disc's
/// size, one little-endian sector number for each of the disc's sectors,
/// then the sectors from the next whole sector on (Cafe/Filesystem/WUD/wud.h
/// lines 3 to 26, wud.cpp lines 19 to 54 and 99 to 109). Read off Bertram's
/// four .wux files on 28 October 2026: "WUP-P-ASFP-00-301EUR-0" for SWAP
/// Force. Nothing a key is needed for is read.
fn product_code(image: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(image).ok()?;
    let mut header = [0u8; 32];
    file.read_exact(&mut header).ok()?;
    let mut code = [0u8; 10];
    if header[..8] == WUX {
        let sector = u64::from(u32::from_le_bytes(header[8..12].try_into().ok()?));
        let size = u64::from_le_bytes(header[16..24].try_into().ok()?);
        // Cemu's own bounds for a sector (wud.cpp line 33).
        if !(0x100..0x1000_0000).contains(&sector) {
            return None;
        }
        let mut first = [0u8; 4];
        file.read_exact(&mut first).ok()?;
        let sectors = (32 + size.div_ceil(sector) * 4).div_ceil(sector) * sector;
        file.seek(SeekFrom::Start(sectors + u64::from(u32::from_le_bytes(first)) * sector)).ok()?;
        file.read_exact(&mut code).ok()?;
    } else {
        code.copy_from_slice(&header[..10]);
    }
    let game = std::str::from_utf8(&code).ok()?.strip_prefix("WUP-P-")?;
    game.bytes().all(|b| b.is_ascii_alphanumeric()).then(|| game.to_ascii_uppercase())
}

const NOT_WHOLE: &str = "This isn't a whole Wii U disc image. The file may be damaged or cut short.";

/// Whether a file is a disc image Cemu can play as far as its plain parts
/// tell: a .wud begins with "WUP-", and a .wux has its header and every
/// sector its index table names (`product_code` says where both are from).
/// One cut short would otherwise fail only once it is played.
fn is_whole(image: &Path) -> bool {
    use std::io::Read;
    let read = || -> Option<bool> {
        let mut file = std::fs::File::open(image).ok()?;
        let length = file.metadata().ok()?.len();
        let mut header = [0u8; 32];
        file.read_exact(&mut header).ok()?;
        if header[..8] != WUX {
            return Some(header.starts_with(b"WUP-"));
        }
        let sector = u64::from(u32::from_le_bytes(header[8..12].try_into().ok()?));
        let size = u64::from_le_bytes(header[16..24].try_into().ok()?);
        if !(0x100..0x1000_0000).contains(&sector) {
            return Some(false);
        }
        let table = size.div_ceil(sector).checked_mul(4)?;
        if table == 0 || table >= length {
            return Some(false);
        }
        let mut index = Vec::new();
        file.take(table).read_to_end(&mut index).ok()?;
        let highest = index.chunks_exact(4).map(|at| u32::from_le_bytes([at[0], at[1], at[2], at[3]])).max()?;
        let sectors = (32 + table).div_ceil(sector) * sector;
        // The last sector isn't held to its full length: nothing read says a
        // .wux always has it.
        Some(length > sectors + u64::from(highest) * sector)
    };
    read().unwrap_or(false)
}

/// How a .wux begins.
pub(crate) const WUX: [u8; 8] = [b'W', b'U', b'X', b'0', 0x2E, 0xD0, 0x99, 0x10];

/// The game's English name, where the disc's product code says which
/// Skylanders, Disney Infinity or LEGO Dimensions game it is and the name
/// it was given doesn't (`figures::disc_english_name`,
/// `infinity::disc_english_name`, `dimensions::disc_english_name`).
fn named_by_disc(image: &Path, title: &str) -> Option<&'static str> {
    let code = product_code(image)?;
    crate::core::figures::disc_english_name(&code, title)
        .or_else(|| crate::core::infinity::disc_english_name(&code, title))
        .or_else(|| crate::core::dimensions::disc_english_name(&code, title))
}

fn identify_disc(image: &Path) -> Game {
    let stem = image.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let file = image.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let title = title_from_file(&stem);
    Game {
        console: Console::WiiU,
        title_id: product_code(image).map_or_else(|| disc_id(&file), |code| code_id(&code)),
        title: named_by_disc(image, &title).map_or(title, str::to_string),
        version: None,
        update_version: None,
        size_bytes: std::fs::metadata(image).map(|m| m.len()).unwrap_or(0),
        path: image.to_path_buf(),
    }
}

/// The title id Cemu writes to its log as a game loads, "TitleId:
/// 00050000-10140400", as the sixteen lower-case digits its game profiles
/// are named by.
fn title_id_in_log(log: &str) -> Option<String> {
    log.lines()
        .find_map(|line| line.split_once("TitleId: ").map(|(_, id)| id.trim().replace('-', "").to_ascii_lowercase()))
        .filter(|id| is_cemus_id(id))
}

const NOT_PLAYED_YET: &str = "Play this game once, and its settings can be changed here.";

/// The game settings sheet's key for what the mouse turns. The choice is
/// Omoio's, not Cemu's, and is kept in Omoio's settings; it sits in this
/// sheet because it is made for one game.
const MOUSE_AIM: &str = "Controls\nMouse turns";

fn mouse_aim_option() -> crate::core::game_settings::Setting {
    crate::core::game_settings::Setting {
        key: MOUSE_AIM.to_string(),
        group: "Controls".to_string(),
        name: "Mouse turns".to_string(),
        label: "Mouse turns".to_string(),
        hint: "What moving the mouse turns when you play on the keyboard and mouse. Left on default, it is \
               the left stick in Skylanders, whose right stick has nothing to do, and the stick your layout \
               gives it in other games. If the mouse doesn't aim something, such as a cannon, try the other \
               stick. GamePad tilt leans the GamePad the way the mouse goes and leaves it so until the mouse \
               goes back, for puzzles you tilt. GamePad turn points it, for aiming. Both work only in games \
               played on the GamePad."
            .to_string(),
        kind: "choice".to_string(),
        choices: &crate::keyboard_pad::AIM_CHOICES,
        default: String::new(),
        min: 0,
        max: 0,
        common: true,
    }
}

/// The game settings sheet's key for who has the GamePad, kept in Omoio's
/// settings as what the mouse turns is.
const GAMEPAD: &str = "Controls\nGamePad";

fn gamepad_option() -> crate::core::game_settings::Setting {
    crate::core::game_settings::Setting {
        key: GAMEPAD.to_string(),
        group: "Controls".to_string(),
        name: "GamePad".to_string(),
        label: "Who has the GamePad".to_string(),
        hint: "The other players have a Wii U Pro Controller. Left on default, player 1 has the GamePad, \
               except in Skylanders Trap Team and Spyro's Adventure, where nobody does because they don't \
               always answer the GamePad's buttons. Leave it so there: when the game shows Join Game, player 2 \
               presses B on an Xbox controller, Circle on a PlayStation one or E on the keyboard. \
               If another game doesn't answer a player, try another."
            .to_string(),
        kind: "choice".to_string(),
        choices: &controllers::GAMEPAD_CHOICES,
        default: String::new(),
        min: 0,
        max: 0,
        common: true,
    }
}

/// Who was chosen to have the GamePad in this game, if anyone was.
fn gamepad_choice(app: &AppHandle, game: &Game) -> Option<String> {
    let file = settings_file(app).ok()?;
    Settings::load(&file).gamepads.remove(&game.title_id)
}

fn settings_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().data_dir().map_err(|e| e.to_string())?.join("Omoio").join("settings.json"))
}

/// What was chosen for the mouse to turn in this game, if anything was.
fn mouse_aim(app: &AppHandle, game: &Game) -> Option<String> {
    let file = settings_file(app).ok()?;
    Settings::load(&file).mouse_aims.remove(&game.title_id)
}

/// The title id Cemu files a game's settings under. An unpacked title is
/// imported under it already. A disc image is encrypted, so its id is known
/// only once Cemu has run it: it is read from the log Omoio keeps of that
/// play, and remembered, since old logs are cleared away.
fn title_id_for(app: &AppHandle, game: &Game) -> Option<String> {
    if is_cemus_id(&game.title_id) {
        return Some(game.title_id.to_ascii_lowercase());
    }
    let data = app.path().data_dir().ok()?.join("Omoio");
    let known_file = data.join(TITLE_IDS);
    let known: TitleIds = read_list(&known_file).unwrap_or_default();
    if let Some(id) = known.get(&game.title_id) {
        return Some(id.clone());
    }
    let prefix = format!("{}-", game.title_id);
    let mut logs: Vec<PathBuf> = std::fs::read_dir(data.join("logs"))
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&prefix) && name.ends_with(".log"))
        })
        .collect();
    logs.sort();
    logs.iter()
        .rev()
        .find_map(|log| std::fs::read_to_string(log).ok().and_then(|text| learn_title_id(&known_file, &game.title_id, &text)))
}

/// The games with the title ids Cemu has for them, without those it isn't
/// known for yet.
fn with_titles(app: &AppHandle, games: &[Game]) -> Vec<(Game, String)> {
    games.iter().filter_map(|game| Some((game.clone(), title_id_for(app, game)?))).collect()
}

/// Cemu's ids for the disc images it has run, by the ids they have in Omoio.
const TITLE_IDS: &str = "cemu-title-ids.json";
type TitleIds = std::collections::BTreeMap<String, String>;

fn is_cemus_id(title_id: &str) -> bool {
    title_id.len() == 16 && title_id.chars().all(|c| c.is_ascii_hexdigit())
}

/// Remembers the title id a disc image's log names.
fn learn_title_id(known_file: &Path, title_id: &str, log: &str) -> Option<String> {
    let id = title_id_in_log(log)?;
    let _ = change_list(known_file, |known: &mut TitleIds| {
        known.insert(title_id.to_string(), id.clone()).as_ref() != Some(&id)
    });
    Some(id)
}

fn library_game(app: &AppHandle, title_id: &str) -> Option<Game> {
    let file = app.path().data_dir().ok()?.join("Omoio").join("library.json");
    let library = crate::core::library::Library::load(&file);
    let game = library.games().iter().find(|game| game.title_id == title_id).cloned();
    game
}

/// Whether `use_opengl` can set this game: Cemu's own id for it has to be
/// known, which for a disc image it is not before a first run that got as
/// far as Cemu's log.
pub fn can_use_opengl(app: &AppHandle, title_id: &str) -> bool {
    library_game(app, title_id).is_some_and(|game| title_id_for(app, &game).is_some())
}

/// Puts one game on OpenGL, as its settings sheet does, and leaves what else
/// was chosen for it.
pub fn use_opengl(app: &AppHandle, title_id: &str) -> Result<(), String> {
    let game = library_game(app, title_id).ok_or("That game isn't in your library.")?;
    let id = title_id_for(app, &game).ok_or(NOT_PLAYED_YET)?;
    let install = install_dir(app)?;
    let mut chosen = game_profile::read(&install, &id);
    chosen.insert(game_profile::GRAPHICS_API.to_string(), "OpenGL".to_string());
    game_profile::write(&install, &id, &game.title, &chosen)?;
    crate::omoio_log::line(&format!("Cemu: {} put on OpenGL after Vulkan failed", game.title));
    Ok(())
}

/// The title id Cemu knows a game by: the library game's, or a catalogue
/// entry's own id, which is already Cemu's.
fn cemu_title(app: &AppHandle, title_id: &str, game: Option<&Game>) -> Option<String> {
    match game {
        Some(game) => title_id_for(app, game),
        None => {
            let id = title_id.to_ascii_lowercase();
            (id.len() == 16 && id.chars().all(|c| c.is_ascii_hexdigit())).then_some(id)
        }
    }
}

/// Cemu's own compressed archive of a title (.wua), which Cemu writes with
/// the files decrypted.
fn is_archive(name: &str) -> bool {
    file_name(name).ends_with(".wua")
}

/// A decrypted copy of the game whose files Omoio can read: the game itself
/// when it is unpacked or a .wua, or else a .wua Cemu made of it, looked for
/// beside the game and one folder up and known by its title id. A disc
/// image's own files stay out of reach: they are encrypted, and Omoio never
/// decrypts.
fn readable_copy(app: &AppHandle, game: &Game, title_of: &dyn Fn(&Path) -> Option<String>) -> Option<PathBuf> {
    if game.path.is_dir() || is_wua(&game.path) {
        return Some(game.path.clone());
    }
    let wanted = title_id_for(app, game)?;
    let beside = game.path.parent()?;
    [Some(beside), beside.parent()]
        .into_iter()
        .flatten()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flat_map(|entries| entries.flatten().map(|entry| entry.path()))
        .filter(|path| is_archive(&path.to_string_lossy()))
        .find(|path| title_of(path).as_deref() == Some(wanted.as_str()))
}

/// The title version Cemu writes to its log as a game loads, "TitleVersion:
/// v16", in the same numbers meta.xml uses. A disc image's meta.xml is
/// encrypted, so this is where Omoio learns its version: after the first play.
fn title_version(log: &str) -> Option<String> {
    log.lines()
        .find_map(|line| line.split_once("TitleVersion: v").map(|(_, version)| version.trim()))
        .filter(|version| !version.is_empty() && version.chars().all(|c| c.is_ascii_digit()))
        .map(str::to_string)
}

/// The meta.xml of an unpacked Wii U title, which Omoio can read.
fn readable_meta(name: &str) -> bool {
    name.replace('\\', "/").to_ascii_lowercase().ends_with("meta/meta.xml")
}

/// An unpacked Wii U title: the three folders Cemu itself looks for.
fn is_game_folder(dir: &Path) -> bool {
    ["code", "content", "meta"].iter().all(|part| dir.join(part).is_dir())
}

/// Archives usually unpack into a folder of their own name, so the game may
/// sit one level below what was picked. Only when there is exactly one.
fn find_root(picked: &Path) -> Option<PathBuf> {
    if is_game_folder(picked) {
        return Some(picked.to_path_buf());
    }
    let mut found = None;
    for entry in std::fs::read_dir(picked).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() && is_game_folder(&path) {
            if found.is_some() {
                return None;
            }
            found = Some(path);
        }
    }
    found
}

#[derive(Debug, Default, PartialEq)]
struct Meta {
    title_id: String,
    version: String,
    long_name: String,
    short_name: String,
}

/// One element's text out of meta.xml. The file is a flat list of elements
/// written by Nintendo's tools, the same shape Cemu's ParsedMetaXml.h reads,
/// so each value is found by its element name rather than walked as a tree.
fn element(xml: &str, name: &str) -> Option<String> {
    let open = format!("<{name}");
    let mut from = 0;
    while let Some(at) = xml[from..].find(&open) {
        let after = from + at + open.len();
        // "<title_id" must not match "<title_idx".
        if xml[after..].starts_with(|c: char| c == '>' || c.is_whitespace()) {
            let start = after + xml[after..].find('>')? + 1;
            let end = start + xml[start..].find(&format!("</{name}>"))?;
            let raw = &xml[start..end];
            return Some(
                quick_xml::escape::unescape(raw)
                    .map(|text| text.into_owned())
                    .unwrap_or_else(|_| raw.to_string()),
            );
        }
        from = after;
    }
    None
}

fn parse_meta(xml: &str) -> Meta {
    let get = |name: &str| element(xml, name).unwrap_or_default();
    Meta {
        title_id: get("title_id").trim().to_string(),
        version: get("title_version").trim().to_string(),
        long_name: get("longname_en"),
        short_name: get("shortname_en"),
    }
}

fn tga_as_png(file: &Path) -> Option<Vec<u8>> {
    let data = std::fs::read(file).ok()?;
    crate::core::tga::to_png(&crate::core::tga::decode(&data)?)
}

/// The game's own picture as a PNG: the one the Wii U shows on the TV as the
/// game starts, which is wide like the library's tiles, or else its menu
/// icon. An unpacked game's and a .wua's can be read. A disc image's are
/// encrypted.
fn own_picture(root: &Path) -> Option<Vec<u8>> {
    if is_wua(root) {
        return wua_picture(root);
    }
    if !root.is_dir() {
        return None;
    }
    PICTURES
        .into_iter()
        .find_map(|name| tga_as_png(&root.join("meta").join(name)))
}

const PICTURES: [&str; 2] = ["bootTvTex.tga", "iconTex.tga"];

fn wua_picture(file: &Path) -> Option<Vec<u8>> {
    let mut archive = wua::Archive::open(file).ok()?;
    let game = game_in_wua(&archive.folders()).ok()?.to_string();
    PICTURES.into_iter().find_map(|name| {
        let data = archive.read(&format!("{game}/meta/{name}"))?;
        crate::core::tga::to_png(&crate::core::tga::decode(&data)?)
    })
}

/// Where Cemu keeps the Wii U's own storage, saves included: the folder
/// named in its settings, or `mlc01` in its portable folder when none is
/// (`ActiveSettings.cpp`, v2.6). Omoio never starts Cemu with `--mlc`.
fn mlc_folder(portable: &Path) -> PathBuf {
    std::fs::read_to_string(portable.join("settings.xml"))
        .ok()
        .and_then(|text| setting(&text, &[], "mlc_path"))
        .map(|raw| {
            quick_xml::escape::unescape(&raw)
                .map(|text| text.into_owned())
                .unwrap_or_else(|_| raw.clone())
        })
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| portable.join("mlc01"))
}

/// A game's folder in the Wii U's storage, as the Wii U lays it out: usr/save,
/// then the title id's two halves.
fn title_save(mlc: &Path, title_id: &str) -> Option<PathBuf> {
    let id = title_id.to_ascii_lowercase();
    if id.len() != 16 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(mlc.join("usr").join("save").join(&id[..8]).join(&id[8..]))
}

/// The icon a game keeps beside its save, in its folder's `meta`.
fn save_icon(mlc: &Path, title_id: &str) -> Option<PathBuf> {
    Some(title_save(mlc, title_id)?.join("meta").join("iconTex.tga"))
}

/// What a backup keeps a Wii U game's saves under: the accounts' folders,
/// and what sits beside them in the game's own folder.
const ACCOUNTS: &str = "user";
const BESIDE: &str = "title";

/// A game's saves, in its folder (see `title_save`): a folder for each Wii U
/// account in `user`, 80000001 and on, with `common` beside them for every
/// account's, and the game's `meta`. Each account's folder is a save of its
/// own, so putting a backup back replaces only the accounts the backup
/// holds, and an account that saved since keeps that save. `meta` and
/// anything else beside `user` are kept as saves of their own too.
fn save_folders_in(mlc: &Path, title_id: &str) -> Vec<super::SaveFolder> {
    let Some(save) = title_save(mlc, title_id) else {
        return Vec::new();
    };
    if !old::has_files(&save) {
        return Vec::new();
    }
    let inside = |dir: &Path| -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
            .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
            .unwrap_or_default();
        found.sort();
        found
    };
    let is_accounts = |path: &PathBuf| path.file_name().is_some_and(|name| name.eq_ignore_ascii_case(ACCOUNTS));
    let accounts = save.join(ACCOUNTS);
    let beside: Vec<PathBuf> = inside(&save).into_iter().filter(|path| !is_accounts(path)).collect();
    [(ACCOUNTS, inside(&accounts), accounts), (BESIDE, beside, save)]
        .into_iter()
        .filter(|(_, saves, _)| !saves.is_empty())
        .map(|(kept_as, saves, path)| super::SaveFolder { kept_as: kept_as.to_string(), path, saves })
        .collect()
}

/// The folder a backup's part kept under `kept_as` goes back into.
fn save_folder_in(mlc: &Path, title_id: &str, kept_as: &str) -> Option<PathBuf> {
    let save = title_save(mlc, title_id)?;
    match kept_as {
        ACCOUNTS => Some(save.join(ACCOUNTS)),
        BESIDE => Some(save),
        _ => None,
    }
}

/// A game whose dump can't be read, such as a disc image, still gets its
/// icon once it has been played and saved: Cemu writes it beside the save,
/// decrypted, as the console does. Omoio only reads what Cemu wrote.
fn played_picture(app: &AppHandle, game: &Game) -> Option<Vec<u8>> {
    let title_id = title_id_for(app, game)?;
    let mlc = mlc_folder(&install_dir(app).ok()?.join("portable"));
    tga_as_png(&save_icon(&mlc, &title_id)?)
}

/// A title's type is the low byte of the high half of its id, per Cemu's
/// TitleId.h: 00 a game, 02 a demo, 0C add-on content, 0E an update.
fn title_type(title_id: &str) -> Option<u8> {
    u8::from_str_radix(title_id.get(6..8)?, 16).ok()
}

fn identify(picked: &Path) -> Result<Game, String> {
    let root = find_root(picked).ok_or("This doesn't look like an unpacked Wii U game.")?;
    let xml = std::fs::read_to_string(root.join("meta").join("meta.xml"))
        .map_err(|_| "Couldn't read meta.xml. This folder doesn't look like a Wii U game.".to_string())?;
    let (title_id, title, version) = read_meta(&xml)?;

    Ok(Game {
        console: Console::WiiU,
        title_id,
        title,
        version,
        update_version: None,
        size_bytes: crate::import::directory_size(&root),
        path: root,
    })
}

/// Which game an archive holds, before anything is unpacked: from its
/// meta.xml, or only by name from a disc image's file name, with no id, since
/// the product code that makes it is read once the image is out. The places `find_root` and
/// `disc_image` look, the top or one folder down, and only when there is one.
/// A .wua in there is told only once it is out: its meta.xml is inside it.
fn identify_packed(names: &[String], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<Imported> {
    let depth = |name: &str| name.split(['/', '\\']).filter(|part| !part.is_empty()).count();
    let metas: Vec<&String> = names.iter().filter(|name| readable_meta(name) && depth(name) <= 3).collect();
    if let [meta] = metas.as_slice() {
        let (title_id, title, _) = read_meta(&String::from_utf8_lossy(&read(meta)?)).ok()?;
        return Some(Imported { console: Console::WiiU, title_id, title });
    }
    if !metas.is_empty() || names.iter().any(|name| is_archive(name) && depth(name) <= 2) {
        return None;
    }
    let images: Vec<&String> = names.iter().filter(|name| is_disc_image(name) && depth(name) <= 2).collect();
    let [image] = images.as_slice() else {
        return None;
    };
    let file = image.rsplit(['/', '\\']).next().unwrap_or(image.as_str());
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    Some(Imported {
        console: Console::WiiU,
        title_id: String::new(),
        title: title_from_file(stem),
    })
}

fn is_wua(path: &Path) -> bool {
    path.is_file() && is_archive(&path.to_string_lossy())
}

/// A title's folder in a .wua, which Cemu names `<title id>_v<version>`
/// (`TitleInfo::ParseWuaTitleFolderName`, v2.6), as the title id.
fn wua_title(folder: &str) -> Option<&str> {
    let (id, version) = folder.split_once("_v")?;
    let id_ok = id.len() == 16 && id.chars().all(|c| c.is_ascii_hexdigit());
    let version_ok = version.parse::<u16>().is_ok() && (version == "0" || !version.starts_with('0'));
    (id_ok && version_ok).then_some(id)
}

/// Which of a .wua's titles is the game: the first game or demo, the one
/// Cemu starts when it is given the file (`TitleInfo::DetectFormat`, v2.6).
/// An update or add-on beside it belongs to the game and is not a game.
fn game_in_wua(folders: &[String]) -> Result<&str, String> {
    let titles: Vec<(&str, u8)> = folders
        .iter()
        .filter_map(|folder| Some((folder.as_str(), title_type(wua_title(folder)?)?)))
        .collect();
    if let Some((folder, _)) = titles.iter().find(|(_, kind)| matches!(kind, 0x00 | 0x02)) {
        return Ok(folder);
    }
    Err(match titles.first().map(|(_, kind)| kind) {
        Some(0x0E) => "This .wua holds a game update, not the game. Omoio can add an update that is a folder with code, content and meta in it.",
        Some(0x0C) => "This .wua holds add-on content, not the game. Omoio can add add-ons that are a folder with code, content and meta in it.",
        _ => "Couldn't find a Wii U game inside this .wua file.",
    }
    .to_string())
}

fn identify_wua(file: &Path) -> Result<Game, String> {
    let mut archive = wua::Archive::open(file)?;
    let game = game_in_wua(&archive.folders())?.to_string();
    let xml = archive
        .read(&format!("{game}/meta/meta.xml"))
        .ok_or("Couldn't read meta.xml inside this .wua file. Have Cemu make it again.")?;
    let (title_id, title, version) = read_meta(&String::from_utf8_lossy(&xml))?;
    Ok(Game {
        console: Console::WiiU,
        title_id,
        title,
        version,
        update_version: None,
        size_bytes: std::fs::metadata(file).map(|m| m.len()).unwrap_or(0),
        path: file.to_path_buf(),
    })
}

/// The title id, name and version meta.xml gives, or why it can't be taken.
fn read_meta(xml: &str) -> Result<(String, String, Option<String>), String> {
    let meta = parse_meta(xml);

    let title_id = meta.title_id.to_ascii_uppercase();
    if title_id.len() != 16 || !title_id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("This game's meta.xml has no title ID, so it can't be identified.".to_string());
    }
    // An update or add-on has the same three folders as a game. Letting one
    // into the library would put a second copy of the name beside the game.
    match title_type(&title_id) {
        Some(0x0E) => return Err("This is a game update, not a game. Import the game itself first.".to_string()),
        Some(0x0C) => return Err("This is add-on content, not a game. Import the game itself first.".to_string()),
        _ => {}
    }

    let title = title_in(&meta, &title_id);
    Ok((title_id, title, (!meta.version.is_empty()).then_some(meta.version)))
}

/// A title's name from its meta.xml, as `title_id`'s game.
fn title_in(meta: &Meta, title_id: &str) -> String {
    // Nintendo breaks long names over lines for the console's menu.
    let title = [&meta.long_name, &meta.short_name]
        .into_iter()
        .map(|name| name.split_whitespace().collect::<Vec<_>>().join(" "))
        .find(|name| !name.is_empty())
        .unwrap_or_else(|| title_id.to_string());
    // A Skylanders game whose English name doesn't say so, as the Japanese
    // Spyro's Adventure's needn't, goes by its English name, so its portal is
    // on and the portal menu knows it.
    crate::core::figures::english_name(Console::WiiU, title_id, &title).map_or(title, str::to_string)
}

/// Cemu shows its Getting started window whenever `settings.xml` is missing
/// (`CemuApp.cpp`), and it would stand in front of the first game. This is
/// the file Omoio writes instead. The graphics API is in it because a file
/// that leaves it out is read as OpenGL (`CemuConfig.cpp`), while a Cemu that
/// went through its own first start uses Vulkan. Cemu's own update check is
/// off because Omoio keeps it up to date, and a prompt from Cemu would land
/// on top of the game. Its language is English (`ENGLISH`), since a Cemu
/// starting with no settings.xml takes Windows' language whatever the file
/// written later says (`CemuApp::OnInit`, CemuApp.cpp lines 264 to 275,
/// v2.6). Everything else is Cemu's default.
const FIRST_SETTINGS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<content>\n\
\x20   <language>175</language>\n\
\x20   <check_update>false</check_update>\n\
\x20   <Graphic>\n\
\x20       <api>1</api>\n\
\x20   </Graphic>\n\
</content>\n";

/// The toy a game is played with, which Cemu emulates for it and for no
/// other game: a Skylanders game is one by name, as it always was, and a
/// Disney Infinity or LEGO Dimensions game by its title id or its name, once
/// its menu works in it. Until then the game starts as in 0.3.4, with no toy
/// and no portal server (`toys::plugged_in`).
fn toy(game: &Game) -> Option<Toy> {
    crate::core::toys::plugged_in(Console::WiiU, &game.title_id, &game.title)
}

/// The toy Cemu emulates as this game starts: none for a game the player
/// has on their own portal, which Cemu finds by itself (own_portal.rs).
fn plugged_in(app: &AppHandle, game: &Game) -> Option<Toy> {
    toy(game).filter(|_| !crate::own_portal::picked(app, &game.title_id))
}

/// Why Omoio's buttons can't be shown in this game however it goes: player 1
/// plays on a profile of Cemu's own, so they aren't the ones that work, or
/// Cemu runs no server to ask. It starts one only for a toy it emulates
/// (`SkylanderPortalIPC::Start`, SkylanderPortalIPC.cpp, v2.6-7).
fn keeps_own_buttons(app: &AppHandle, game: &Game) -> Option<ButtonPictures> {
    let in_cemu = || Some(controllers::names_a_controller(&install_dir(app).ok()?, &title_id_for(app, game)?, 0));
    if in_cemu() == Some(true) {
        return Some(ButtonPictures::SetInEmulator);
    }
    plugged_in(app, game).is_none().then_some(ButtonPictures::OwnPortal)
}

/// Where the inside of the element nested as `parents` sits in settings.xml,
/// found one level at a time from the top. `Err` gives where the first
/// missing parent would go and how many of the parents were found.
fn section(text: &str, parents: &[&str]) -> Result<(usize, usize), (usize, usize)> {
    let (Some(top), Some(bottom)) = (text.find("<content>"), text.rfind("</content>")) else {
        return Err((text.len(), usize::MAX));
    };
    let (mut start, mut end) = (top + "<content>".len(), bottom);
    for (depth, parent) in parents.iter().enumerate() {
        let (open, close) = (format!("<{parent}>"), format!("</{parent}>"));
        let Some(at) = text[start..end].find(&open) else {
            return Err((end, depth));
        };
        let from = start + at + open.len();
        let Some(length) = text[from..end].find(&close) else {
            return Err((text.len(), usize::MAX));
        };
        (start, end) = (from, from + length);
    }
    Ok((start, end))
}

/// The text of one setting, `None` when it isn't there.
fn setting(text: &str, parents: &[&str], name: &str) -> Option<String> {
    let (start, end) = section(text, parents).ok()?;
    let (open, close) = (format!("<{name}>"), format!("</{name}>"));
    let from = start + text[start..end].find(&open)? + open.len();
    let length = text[from..end].find(&close)?;
    Some(text[from..from + length].to_string())
}

/// Sets one setting, adding it and any missing parents. Everything else in
/// the file is left as it is.
fn set_setting(text: &str, parents: &[&str], name: &str, value: &str) -> String {
    let (open, close) = (format!("<{name}>"), format!("</{name}>"));
    match section(text, parents) {
        Ok((start, end)) => {
            if let Some(at) = text[start..end].find(&open) {
                let from = start + at + open.len();
                if let Some(length) = text[from..end].find(&close) {
                    return format!("{}{value}{}", &text[..from], &text[from + length..]);
                }
            }
            let empty = format!("<{name}/>");
            if let Some(at) = text[start..end].find(&empty) {
                let from = start + at;
                return format!("{}{open}{value}{close}{}", &text[..from], &text[from + empty.len()..]);
            }
            format!("{}{open}{value}{close}\n{}", &text[..end], &text[end..])
        }
        Err((_, usize::MAX)) => text.to_string(),
        Err((at, found)) => {
            let missing = &parents[found..];
            let opening: String = missing.iter().map(|p| format!("<{p}>")).collect();
            let closing: String = missing.iter().rev().map(|p| format!("</{p}>")).collect();
            format!("{}{opening}{open}{value}{close}{closing}\n{}", &text[..at], &text[at..])
        }
    }
}

/// Where Cemu's window starts: off every screen, and short of -32000, which
/// Windows uses for a minimised window.
const OFF_SCREEN: &str = "-30000";

/// Cemu's number for its sound system on Linux.
const CUBEB: &str = "3";

/// Cemu's language setting for English: `wxLANGUAGE_ENGLISH`, 175 in the
/// wxWidgets Cemu v2.6 is built with, 3.2.5 (vcpkg.json's builtin-baseline
/// a4275b7, whose ports/wxwidgets is 3.2.5; include/wx/language.h at
/// v3.2.5, counted and checked against misc/languages/genlang.py; read 20
/// October 2026). In a Cemu from the main branch it is `ENGLISH_FROM_MAIN`.
///
/// Omoio finds Cemu's windows, menu items and buttons by their English names
/// (portal.rs, convert.rs), and Cemu shows its interface in Windows' own
/// language when its setting is the default, 0 (`CemuApp::OnInit`, lines
/// 264 to 275). Its release ships 18 translations (bin/resources/<lang>/
/// cemu.mo), so on a Spanish or German Windows the portal menu found
/// nothing it knew (Discord, perecisas, 16 October 2026). English has no
/// catalogue, and `CemuApp::LocalizeUI` (lines 417 to 436) loads none for a
/// language without one, so the interface stays in the English it is
/// written in. 175 is also what Cemu's own settings window saves for
/// English (GeneralSettings2.cpp lines 960 to 973), so the setting survives
/// a save from there; `wxLANGUAGE_ENGLISH_US` would read as English too but
/// matches no entry in that list and is saved back as 0.
const ENGLISH: &str = "175";

/// The same in wxWidgets 3.3.3, which Cemu's main branch is built with
/// (vcpkg.json at 0d97888b; include/wx/language.h at v3.3.3, counted 27
/// December 2026). 175 is Embu there.
const ENGLISH_FROM_MAIN: &str = "177";

fn english(installed: Option<&str>) -> &'static str {
    if release::from_main(installed) { ENGLISH_FROM_MAIN } else { ENGLISH }
}

/// What Omoio sets in Cemu's settings.xml before each game. Cemu v2.6 reads
/// all of these at start (`CemuConfig.cpp`), and a user's own sound device is
/// never replaced.
///
/// - Cemu's interface is in English (`ENGLISH`), which Omoio finds its
///   windows and buttons by.
/// - The Skylanders portal is plugged in for a Skylanders game only. Cemu
///   leaves it out, and a game finds only a portal that is there.
/// - So are the Infinity Base, for a Disney Infinity game only, and the
///   Toy Pad, for a LEGO Dimensions game only. Cemu attaches each of the
///   three by its own setting alone as the game starts (`AttachVisibleDevices`,
///   BackendEmulated.cpp lines 22 to 45), and reads and saves the three side
///   by side in `<EmulatedUsbDevices>` (CemuConfig.cpp lines 347 to 350 and
///   553 to 556; each off unless set, CemuConfig.h lines 523 to 525;
///   Bertrram/Cemu v2.6-2, read 4 November 2026). All three are written for
///   every game, so a toy plugged in for one game is out for the next.
/// - Cemu starts windowed. Omoio places the picture itself, and Cemu keeps
///   its own fullscreen from the last time F11 was pressed in it.
/// - Cemu opens its window far off the screen. It puts the window where
///   `window_position` says without checking (`MainWindow.cpp`), so nothing
///   of Cemu shows before Omoio has taken the picture into its own window.
/// - Cemu's notices over the picture are off: the controller profile of
///   every player, shaders being compiled, and the friend service.
/// - An empty TV sound device is Cemu's "no sound", and it starts empty.
///   With DirectSound, its first sound system, "default" is the system's
///   own device (`DirectSoundAPI.cpp`).
/// - On Linux it has no DirectSound, yet starts set to it all the same, and a
///   game stands still at its first sound, as Cemu gives up in the middle of
///   looking for a device (`AXOut_init`, ax_out.cpp, `IAudioAPI.h` lines 33
///   to 41, v2.6, seen 1 January 2027). Cubeb is the one it has there, and
///   names the system's own device "default" too.
/// - Cemu starts the game's volume at 20 of 100, which through a TV, or a
///   cloud PC's stream, is next to silent: Swap Force measured 0.010 of full
///   level at 20 and 0.353 at 100. Only that starting value is raised, so a
///   volume someone set in Cemu stays.
/// - The portal server of the build of Cemu made for Omoio (portal.rs) is
///   on for a game played with any of the three, listening on `port`, and
///   off for any other, so no port is held for a game that has no toy. It
///   fills the Infinity Base and the Toy Pad as well as the portal
///   (infinity.rs, toypad.rs). Off is
///   the build's default, so a file that never had the element is left
///   without it for a game with no toy. The build reads `<SkylandersIPC>`
///   as it starts and saves it with its other settings (its CemuConfig.cpp
///   lines 352 to 355 and 558 to 561, commit 4607241, read 22 October
///   2026). Cemu 2.6 reads only the settings it knows (`CemuConfig::Load`,
///   CemuConfig.cpp lines 20 to 351) and makes the file afresh from them
///   whenever it saves (`XMLConfig::Save`, XMLConfig.h lines 389 to 438, as
///   from its settings window, GeneralSettings2.cpp line 1075), so there the
///   element does nothing and is gone after Cemu's next save, until it is
///   written again before the next game.
/// - The language games start in is the Game language picked in Omoio's
///   settings (`omoio`), and Cemu's own until one is. It is
///   `<console_language>`, not the interface's `<language>` above, and Cemu
///   reads it once as it starts and writes it back with every save
///   (CemuConfig.cpp lines 50 and 383). A game asking for `cafe.language`
///   is given it as it is, whatever the game's region (`UCReadSysConfig`,
///   coreinit_MCP.cpp lines 496 to 505; Bertrram/Cemu v2.6-2, read 4
///   November 2026). So the value Cemu had before Omoio first changed it is
///   kept in Omoio's settings, and put back once the setting is back on its
///   default, after which every game is as it was. A file Cemu hasn't
///   written it in yet is on Cemu's default, English, which is 1
///   (`console_language{ CafeConsoleLanguage::EN }`, CemuConfig.h lines
///   160 to 174 and 401, read 4 November 2026).
fn tune_settings(settings: &Path, toy: Option<Toy>, port: u16, omoio: &mut Settings) -> std::io::Result<()> {
    let on = |wanted: bool| if wanted { "true" } else { "false" };
    let before = std::fs::read_to_string(settings)?;
    let mut text = set_setting(&before, &[], "language", ENGLISH);
    let had = setting(&text, &[], "console_language");
    match omoio.game_language.as_deref().and_then(crate::core::language::cemu) {
        Some(picked) => {
            let picked = picked.to_string();
            if had.as_deref().map(str::trim) != Some(picked.as_str()) {
                omoio
                    .language_kept
                    .entry("cemu".to_string())
                    .or_insert_with(|| had.unwrap_or_else(|| "1".to_string()));
                text = set_setting(&text, &[], "console_language", &picked);
            }
        }
        None => {
            if let Some(kept) = omoio.language_kept.remove("cemu") {
                text = set_setting(&text, &[], "console_language", &kept);
            }
        }
    }
    for (device, plugged) in [
        ("EmulateSkylanderPortal", Toy::Skylanders),
        ("EmulateInfinityBase", Toy::Infinity),
        ("EmulateDimensionsToypad", Toy::ToyPad),
    ] {
        text = set_setting(&text, &["EmulatedUsbDevices"], device, on(toy == Some(plugged)));
    }
    if toy.is_some() || setting(&text, &["SkylandersIPC"], "enabled").is_some() {
        text = set_setting(&text, &["SkylandersIPC"], "enabled", on(toy.is_some()));
        text = set_setting(&text, &["SkylandersIPC"], "port", &port.to_string());
    }
    text = set_setting(&text, &[], "fullscreen", "false");
    text = set_setting(&text, &[], "window_maximized", "false");
    text = set_setting(&text, &["window_position"], "x", OFF_SCREEN);
    text = set_setting(&text, &["window_position"], "y", OFF_SCREEN);
    for notice in ["ControllerProfiles", "ShaderCompiling", "FriendService"] {
        text = set_setting(&text, &["Graphic", "Notification"], notice, "false");
    }
    let direct_sound = matches!(setting(&text, &["Audio"], "api").as_deref().map(str::trim), None | Some("0"));
    let no_device = setting(&text, &["Audio"], "TVDevice").is_none_or(|device| device.trim().is_empty());
    if direct_sound && no_device {
        text = set_setting(&text, &["Audio"], "TVDevice", "default");
    }
    if cfg!(not(windows)) && direct_sound {
        text = set_setting(&text, &["Audio"], "api", CUBEB);
    }
    if setting(&text, &["Audio"], "TVVolume").is_none_or(|volume| matches!(volume.trim(), "" | "20")) {
        text = set_setting(&text, &["Audio"], "TVVolume", "100");
    }
    if text != before {
        crate::core::files::replace(settings, text)?;
    }
    Ok(())
}

/// What a Cemu from the main branch needs in settings.xml besides
/// `tune_settings`, or otherwise than there. v2.6 has no use for the second,
/// and gets its own number for the first again before its next game.
///
/// - Its number for English.
/// - The volume of the portal's own speaker, `PortalVolume`, which it starts
///   at 20 of 100 as it does the TV's (CemuConfig.cpp line 207, 0d97888b). It
///   goes for a sound device picked for the portal in Cemu; with none the
///   speaker is in the TV's sound (`FeedPortalDevice`, Skylander.cpp). So it
///   follows the TV's volume, silence included, until such a device is picked,
///   and a volume someone set for that device stays.
fn fit_to_main(settings: &Path) -> std::io::Result<()> {
    let before = std::fs::read_to_string(settings)?;
    let mut text = set_setting(&before, &[], "language", ENGLISH_FROM_MAIN);
    let audio = |name: &str| setting(&before, &["Audio"], name).map(|value| value.trim().to_string()).unwrap_or_default();
    let untouched = audio("PortalDevice").is_empty() || matches!(audio("PortalVolume").as_str(), "" | "20");
    let tv = audio("TVVolume");
    if untouched && !tv.is_empty() {
        text = set_setting(&text, &["Audio"], "PortalVolume", &tv);
    }
    if text != before {
        crate::core::files::replace(settings, text)?;
    }
    Ok(())
}

/// The game settings sheet's VSync for a Wii U game, and Cemu's value for
/// each choice: `<Graphic><VSync>`, 0 off and 1 on, on Vulkan double
/// buffering (src/config/CemuConfig.cpp line 217, CemuConfig.h line 443,
/// src/gui/wxgui/GeneralSettings2.cpp `HandleGraphicsApiSelection`, v2.6-2,
/// read 9 December 2026). Cemu has more values for Vulkan, but OpenGL
/// takes the number as its swap interval (OpenGLCanvas.cpp line 67), where
/// 2 would halve the frame rate, so only the two that mean the same on both
/// are offered. Players asked for it three times, SWAP Force tearing
/// (Discord, Lyss, December 2026).
const VSYNC: &str = "Graphics\nVSync";
const VSYNC_CHOICES: [&str; 2] = ["Off", "On"];

fn vsync_option() -> crate::core::game_settings::Setting {
    crate::core::game_settings::Setting {
        key: VSYNC.to_string(),
        group: "Graphics".to_string(),
        name: "VSync".to_string(),
        label: "VSync".to_string(),
        hint: "Waits for the screen before showing each picture, which stops the picture tearing. On, it can \
               keep the game from running faster than the screen. Left on default, it is Cemu's own setting, or \
               off for a frame rate that needs it off."
            .to_string(),
        kind: "choice".to_string(),
        choices: &VSYNC_CHOICES,
        default: String::new(),
        min: 0,
        max: 0,
        common: true,
    }
}

/// Writes the VSync chosen for the game about to start into Cemu's
/// settings.xml, keeping Cemu's own value from before, and puts that back
/// for a game with none chosen. Cemu's VSync is one setting for every game.
fn tune_vsync(settings: &Path, chosen: Option<&str>, omoio: &mut Settings) -> std::io::Result<()> {
    let before = std::fs::read_to_string(settings)?;
    let text = vsync_in(&before, chosen, &mut omoio.vsync_kept);
    omoio.vsync_put = omoio.vsync_kept.as_ref().and(vsync_number(chosen));
    if text != before {
        crate::core::files::replace(settings, text)?;
    }
    Ok(())
}

/// Whether Cemu's own VSync would hold a game below the frame rate picked for
/// it, on a screen that shows `screen` a second. On OpenGL the number is how
/// many of the screen's pictures each of the game's takes (OpenGLCanvas.cpp,
/// `UpdateVSyncState`). On Vulkan 1 waits for the screen and 2, mailbox,
/// doesn't. 3 has the screen drive the console's own signal, which these
/// packs ask up to twice the rate of (`vsyncFrequency` in their rules.txt), and a
/// screen gives at most its own (SwapchainInfoVk.cpp `ChoosePresentMode`,
/// LatteTiming.cpp `LatteTiming_NotifyHostVSync`, read 25 December 2026).
/// A game held at the screen's rate by `past_screen`'s little is slower by
/// less than anyone sees, and doesn't tear.
fn vsync_holds(vsync: &str, vulkan: bool, rate: u32, screen: u32) -> bool {
    match (vsync.trim().parse::<u32>().unwrap_or(0), vulkan) {
        (2, true) => false,
        (3, true) => true,
        (each, _) => past_screen(rate * each, screen),
    }
}

/// Whether a rate is more than the screen shows, by more than 2 in 100: the
/// packs' 244 is meant for a screen of 240 (packs.rs, `STEPS`). `pastScreen`
/// in gameSettingsSheet.ts says the same.
fn past_screen(rate: u32, screen: u32) -> bool {
    rate * 50 > screen * 51
}

/// The VSync a game starts with: the player's choice for it, else off where
/// the frame rate picked for it needs that, else Cemu's own.
fn vsync_for(app: &AppHandle, game: &Game, settings: &Path, omoio: &Settings, screen: u32) -> Option<String> {
    if let Some(chosen) = omoio.vsyncs.get(&game.title_id) {
        return Some(chosen.clone());
    }
    let title_id = title_id_for(app, game)?;
    let rate = packs::smooth(app, &title_id)?.now?;
    let text = std::fs::read_to_string(settings).ok()?;
    // Off for the last game, Cemu's own is the one kept.
    let own = omoio.vsync_kept.clone().or_else(|| setting(&text, &["Graphic"], "VSync"))?;
    let vulkan = match game_profile::read(&install_dir(app).ok()?, &title_id).get(game_profile::GRAPHICS_API) {
        Some(api) => api == "Vulkan",
        None => setting(&text, &["Graphic"], "api").is_some_and(|api| api.trim() == "1"),
    };
    vsync_holds(&own, vulkan, rate, screen).then(|| "Off".to_string())
}

/// Forgets the value kept from before Omoio changed it where the player has
/// picked another in Cemu since, which is Cemu's own from then on. Omoio
/// before 0.6.0 didn't keep what it wrote, which was always 0 or 1.
fn forget_replaced_vsync(text: &str, omoio: &mut Settings) {
    let Some(now) = setting(text, &["Graphic"], "VSync") else {
        return;
    };
    let ours = match &omoio.vsync_put {
        Some(put) => now.trim() == put,
        None => matches!(now.trim(), "0" | "1"),
    };
    if !ours {
        omoio.vsync_kept = None;
        omoio.vsync_put = None;
    }
}

fn vsync_number(chosen: Option<&str>) -> Option<String> {
    let chosen = chosen?;
    VSYNC_CHOICES.iter().position(|&choice| choice == chosen).map(|value| value.to_string())
}

fn vsync_in(text: &str, chosen: Option<&str>, kept: &mut Option<String>) -> String {
    let had = setting(text, &["Graphic"], "VSync").map(|value| value.trim().to_string());
    match vsync_number(chosen) {
        Some(value) => {
            if had.as_deref() == Some(value.as_str()) {
                return text.to_string();
            }
            kept.get_or_insert_with(|| had.unwrap_or_else(|| "0".to_string()));
            set_setting(text, &["Graphic"], "VSync", &value)
        }
        None => match kept.take() {
            Some(own) => set_setting(text, &["Graphic"], "VSync", &own),
            None => text.to_string(),
        },
    }
}

fn write_first_settings(portable: &Path) -> std::io::Result<()> {
    let path = portable.join("settings.xml");
    if path.exists() {
        return Ok(());
    }
    crate::core::files::replace(&path, FIRST_SETTINGS)
}

/// Every Wii U disc's size, and how it is laid out: in sectors of 0x8000
/// bytes (`WUDImage.WUD_FILESIZE`, Maschell/JNUSLib, and `DISC_SECTOR_SIZE`,
/// Cafe/Filesystem/FST/FST.cpp, cemu-project/Cemu).
const WUD_SIZE: u64 = 0x5_D3A0_0000;
const WUD_SECTOR: u64 = 0x8000;

/// Why a game that is one file most likely won't play. A .wux says which
/// sectors it holds and a .wua how long it is. A .wud says neither, so one is
/// known to be cut short only when it ends in the middle of a sector: one
/// with the disc's empty end left out would still end after a whole one.
fn cut_image(image: &Path) -> Option<String> {
    if is_wua(image) {
        // One that can't be opened just now may be a whole one.
        std::fs::File::open(image).ok()?;
        return wua::Archive::open(image).err();
    }
    let length = std::fs::metadata(image).ok()?.len();
    let cut = if super::first_bytes(image, 8)? == WUX { !is_whole(image) } else { length < WUD_SIZE && length % WUD_SECTOR != 0 };
    cut.then(|| super::CUT_SHORT.to_string())
}

/// Why the game most likely won't start: a folder without a whole program.
/// Cemu takes the .rpx its cos.xml names, or else the first one in `code`
/// (`CafeSystem::LoadMainExecutable`, Cafe/CafeSystem.cpp, Omoio's Cemu v2.6,
/// read 23 December 2026). Another form is one file.
fn missing_file(path: &Path) -> Option<String> {
    if !path.is_dir() {
        return super::empty_image(path).or_else(|| cut_image(path));
    }
    let programs = match std::fs::read_dir(path.join("code")) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Some(super::no_program("program")),
        Err(_) => return None,
    };
    // One Windows won't tell of may be a whole one.
    let programs: Vec<PathBuf> = programs
        .flatten()
        .map(|entry| entry.path())
        .filter(|file| file.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("rpx")))
        .filter(|file| super::holds_bytes(file) != Some(false))
        .collect();
    if programs.is_empty() {
        return Some(super::no_program("program"));
    }
    let cut = |file: &PathBuf| {
        let mut program = std::fs::File::open(file).ok()?;
        let length = program.metadata().ok()?.len();
        Some(crate::core::programs::wii_u_cut_short(&mut program, length))
    };
    programs.iter().all(|file| cut(file) == Some(true)).then(|| super::cut_program("program"))
}

/// The files Cemu's own Remove shader caches removes for a title
/// (`_getCachesPaths`, gui/wxgui/components/wxGameList.cpp lines 66 to 83,
/// Omoio's Cemu v2.6), for a title id as `title_id_for` gives it.
fn prepared_graphics(portable: &Path, title_id: &str) -> Prepared {
    if !crate::core::library::is_plain_id(title_id) {
        return Prepared::default();
    }
    let folder = portable.join("shaderCache");
    let parts = [
        ("driver/vk", ""),
        ("precompiled", "_spirv"),
        ("precompiled", "_gl"),
        ("transferable", "_shaders"),
        ("transferable", "_vkpipeline"),
    ];
    let parts = parts.map(|(kind, what)| folder.join(kind).join(format!("{title_id}{what}.bin")));
    Prepared { folder, parts: parts.to_vec() }
}

/// Cemu is a GUI program; without this every start of it from Omoio would
/// flash a console window over whatever the user is looking at.
#[cfg(windows)]
fn command(exe: &Path) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = std::process::Command::new(exe);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

#[cfg(not(windows))]
use crate::linux::appimage::command;

/// Cemu's overlay as a counter of frames a second: where on the screen it is,
/// 0 for nowhere and 1 for the top left, and whether it has the frames in it
/// (`XMLConfigParser` for `Overlay`, config/CemuConfig.cpp lines 225 to 237
/// and 488 to 498, Omoio's Cemu v2.6). An overlay that is somewhere is one
/// the player set up, whatever it shows.
const COUNTER: crate::fps_counter::Counter = crate::fps_counter::Counter {
    name: "cemu",
    is_on: |text| setting(text, &OVERLAY, "Position").is_some_and(|place| place.trim() != "0"),
    had: |text| setting(text, &OVERLAY, "FPS").unwrap_or_else(|| "true".to_string()),
    turn_on: |text| set_setting(&set_setting(text, &OVERLAY, "Position", "1"), &OVERLAY, "FPS", "true"),
    put_back: |text, had| set_setting(&set_setting(text, &OVERLAY, "Position", "0"), &OVERLAY, "FPS", had),
};

const OVERLAY: [&str; 2] = ["Graphic", "Overlay"];

pub struct Cemu;

/// Whether the Cemu installed checks what a pad server sends it, which one
/// that plays a friend's pad has to, or what to do about it.
pub fn checks_pads(installed: Option<&str>) -> Result<(), String> {
    let installed = installed.ok_or("Install Cemu first, in Settings, under Emulators.")?;
    match release::omoios_build(installed) {
        Some(build) if build >= release::CHECKS_PADS => Ok(()),
        Some(_) => Err("Playing with a friend needs a newer Cemu. Update it in Settings, under Emulators.".to_string()),
        None => Err("Playing with a friend needs Omoio's own Cemu. Switch to it in Settings, under Emulators.".to_string()),
    }
}

impl super::EmulatorBackend for Cemu {
    fn console(&self) -> Console {
        Console::WiiU
    }

    fn name(&self) -> &'static str {
        "Cemu"
    }

    fn newest_version(&self, app: &AppHandle) -> futures_util::future::BoxFuture<'static, Result<String, String>> {
        Box::pin(std::future::ready(Ok(newest_version(app))))
    }

    fn stays_as_it_is(&self, app: &AppHandle) -> bool {
        release::builds().stays(chosen(app), detect_version(app).as_deref())
    }

    fn on_official(&self, app: &AppHandle) -> Option<bool> {
        release::builds().on_official(detect_version(app).as_deref())
    }

    fn on_faster(&self, app: &AppHandle) -> Option<bool> {
        release::builds().on_faster(detect_version(app).as_deref())
    }

    fn on_earlier(&self, app: &AppHandle) -> Option<bool> {
        release::builds().on_earlier(chosen(app), detect_version(app).as_deref())
    }

    fn exe(&self, app: &AppHandle) -> Result<PathBuf, String> {
        exe_path(app)
    }

    /// Cemu asks nothing as its window is closed. It shuts the game down and
    /// quits (`MainWindow::OnClose`, src/gui/MainWindow.cpp, and
    /// `CafeSystem::Shutdown`, src/Cafe/CafeSystem.cpp, v2.6-4, read 26
    /// December 2026), and waits for the game's threads on the way
    /// (`OSSchedulerEnd`, coreinit_Thread.cpp), so a write to a save or a
    /// figure's file under way is finished. The game isn't told, so a save
    /// made of several writes can still end between two of them. Cemu also
    /// writes its settings.xml then, from what it read as it started; what
    /// Omoio has in there is written before every start (`tune_settings`,
    /// packs.rs), so nothing picked meanwhile is lost.
    fn ask_to_close(&self, pid: u32) -> bool {
        portal::ask_to_close(pid)
    }

    /// Asked once, since it is busy closing from then on. The wait is
    /// Omoio's own choice: nothing in Cemu says how long closing may take.
    fn patience(&self) -> super::Patience {
        super::Patience { ask_again: None, give_up: std::time::Duration::from_secs(6) }
    }

    fn asks_back(&self, pid: u32) -> bool {
        portal::asks_back(pid)
    }

    fn features(&self) -> Features {
        // Starting games, the Skylanders portal through Cemu's own window
        // or the portal server of the build made for Omoio (portal.rs),
        // Cemu's settings for a game, its community's graphic packs and
        // backups of a game's save, which sits where bringing saves over
        // from the user's own Cemu found them. Nothing else is offered until
        // it has been checked against Cemu the way RPCS3's was. Cemu reads the
        // pad whatever is in front, so Omoio keeps its input settings window
        // open while a menu is over the game, which stops that (`hush`).
        Features {
            portal: true,
            settings: true,
            packs: true,
            saves: true,
            language: true,
            quiet_behind: true,
            // Cemu reads no mouse, but the pad Omoio serves it for a keyboard
            // player turns a stick with the mouse (controllers.rs,
            // `Reader::Dsu`).
            mouse_aims: true,
            // Cemu emulates the Infinity Base and the Toy Pad beside the
            // portal (`tune_settings`), and Omoio fills them through the
            // portal server alone (infinity.rs, toypad.rs). A Cemu without
            // their commands is found out once the game runs, and the menu
            // says so.
            infinity: true,
            toypad: true,
            ..Features::default()
        }
    }

    fn recognises(&self, path: &Path) -> bool {
        find_root(path).is_some() || wua_file(path).is_some() || disc_image(path).is_some()
    }

    fn is_game_file(&self, name: &str) -> bool {
        is_archive(name) || is_disc_image(name)
    }

    fn is_game_folder(&self, folder: &Path) -> bool {
        is_game_folder(folder)
    }

    fn old_copies(&self, app: &AppHandle) -> Vec<super::OldCopy> {
        old::copies(app)
    }

    fn old_copy(&self, app: &AppHandle, picked: &Path) -> Option<Result<super::OldCopy, String>> {
        old::picked(picked, old::appdata(app).as_deref())
    }

    fn look_through(&self, app: &AppHandle, old: &super::OldCopy, cancel: &AtomicBool) -> Result<super::Holds, String> {
        let mut holds = old::look(old, &install_dir(app)?.join("portable"), cancel)?;
        packs::from_old(app, &old.data, &mut holds);
        Ok(holds)
    }

    /// A disc image goes by its file's name, which may have been changed as
    /// it was moved, and which another disc can have too. So the id says
    /// nothing: another product code is another game, or another of the
    /// Skylanders games Omoio knows by name. Where the library's name says
    /// nothing either, a file of the same name is the same game when it is
    /// the same size too, since an image that moved has the size it had. A
    /// .wud is as long as any other, and dumpers call each one game.wud, so
    /// there the folder it is in has to have kept its name as well.
    fn is_same_game(&self, had: &Game, found: &Game) -> bool {
        let image = |game: &Game| is_disc_image(&game.path.to_string_lossy());
        if !image(had) || !image(found) {
            return had.title_id == found.title_id;
        }
        match (product_code(&had.path), product_code(&found.path)) {
            (Some(had), Some(found)) => had == found,
            // The old file is gone from where it was. Its id was made from
            // its code, or, up to 0.4.0, from its name, and then its name is
            // all that is left.
            (_, Some(code)) if had.title_id == code_id(&code) => true,
            _ => {
                let known = |game: &Game| crate::core::figures::game_from_title(&game.title);
                match known(had) {
                    None if had.title_id == found.title_id || self.older_id(found).as_ref() == Some(&had.title_id) => {
                        let file = found.path.file_name().unwrap_or_default();
                        let folder = |game: &Game| Some(game.path.parent()?.file_name()?.to_ascii_lowercase());
                        had.size_bytes == found.size_bytes
                            && (!file.eq_ignore_ascii_case("game.wud") || folder(had) == folder(found))
                    }
                    known_had => known_had == known(found),
                }
            }
        }
    }

    /// A readable copy first: an unpacked folder, then a .wua, and a disc
    /// image only when there is neither.
    fn identify(&self, path: &Path) -> Result<Game, String> {
        if extras::beside_a_game(path) {
            return Err(super::SEVERAL_GAMES.to_string());
        }
        if find_root(path).is_some() {
            return identify(path);
        }
        if let Some(file) = wua_file(path) {
            return identify_wua(&file);
        }
        match disc_image(path) {
            Some(image) => is_whole(&image).then(|| identify_disc(&image)).ok_or_else(|| NOT_WHOLE.to_string()),
            None => identify(path),
        }
    }

    fn identify_packed(&self, names: &[String], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<Imported> {
        identify_packed(names, read)
    }

    fn extra(&self, path: &Path) -> Option<super::Extra> {
        extras::find(path)
    }

    fn extra_packed(&self, names: &[String], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<super::Extra> {
        extras::find_packed(names, read)
    }

    fn several_packed(&self, names: &[String], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> bool {
        extras::several_packed(names, read)
    }

    fn extra_target(&self, app: &AppHandle, extra: &super::Extra, library: &[Game]) -> Result<(Game, PathBuf), String> {
        extras::target(app, extra, library)
    }

    fn extras(&self, app: &AppHandle, game: &Game) -> Vec<super::Extra> {
        extras::added(app, game)
    }

    fn extras_elsewhere(&self, app: &AppHandle) -> Option<&'static str> {
        extras::elsewhere(app)
    }

    fn extra_removed(&self, app: &AppHandle, extra: &super::Extra) {
        extras::forget(app, extra)
    }

    fn running_version(&self, app: &AppHandle, game: &Game) -> Option<String> {
        extras::running_version(app, game)
    }

    fn older_id(&self, game: &Game) -> Option<String> {
        let file = game.path.file_name()?.to_string_lossy();
        is_disc_image(&file).then(|| disc_id(&file))
    }

    fn title_from_image(&self, game: &Game) -> Option<String> {
        if !is_disc_image(&game.path.to_string_lossy()) {
            return None;
        }
        named_by_disc(&game.path, &game.title).map(str::to_string)
    }

    fn refuses(&self, app: &AppHandle, names: &[String]) -> Option<String> {
        refusal(names, keys::count(app) > 0)
    }

    fn icon(&self, app: &AppHandle, game: &Game) -> Option<Vec<u8>> {
        own_picture(&game.path).or_else(|| played_picture(app, game))
    }

    fn missing_file(&self, game: &Game) -> Option<String> {
        missing_file(&game.path)
    }

    fn prepared_graphics(&self, app: &AppHandle, game: &Game) -> Prepared {
        match (title_id_for(app, game), install_dir(app)) {
            (Some(title_id), Ok(dir)) => prepared_graphics(&dir.join("portable"), &title_id),
            _ => Prepared::default(),
        }
    }

    fn prepare(&self, app: &AppHandle, game: &Game, screen_rate: Option<u32>) -> Result<(), String> {
        let Ok(dir) = install_dir(app) else {
            return Ok(());
        };
        if !dir.join(PROGRAM).is_file() {
            return Ok(());
        }
        let portable = dir.join("portable");
        let _ = write_first_settings(&portable);
        let toy = plugged_in(app, game);
        let omoio_file = settings_file(app);
        let mut omoio = omoio_file.as_deref().map(Settings::load).unwrap_or_default();
        let kept = |omoio: &Settings| (omoio.language_kept.clone(), omoio.vsync_kept.clone(), omoio.vsync_put.clone());
        let before = kept(&omoio);
        let from_main = release::from_main(detect_version(app).as_deref());
        let tuned = tune_settings(&portable.join("settings.xml"), toy, portal::server_port(toy.is_some()), &mut omoio)
            .and_then(|()| if from_main { fit_to_main(&portable.join("settings.xml")) } else { Ok(()) })
            .and_then(|()| {
                forget_replaced_vsync(&std::fs::read_to_string(portable.join("settings.xml"))?, &mut omoio);
                let chosen = vsync_for(app, game, &portable.join("settings.xml"), &omoio, screen_rate.unwrap_or(60));
                tune_vsync(&portable.join("settings.xml"), chosen.as_deref(), &mut omoio)
            });
        // Only once Cemu's file holds the change, so a value is never
        // forgotten that wasn't put back.
        if let (Ok(()), Ok(file)) = (tuned, &omoio_file) {
            if kept(&omoio) != before {
                let _ = Settings::edit(file, |settings| {
                    settings.language_kept = omoio.language_kept;
                    settings.vsync_kept = omoio.vsync_kept;
                    settings.vsync_put = omoio.vsync_put;
                });
            }
        }
        if toy == Some(Toy::Skylanders) {
            if let Ok(data) = app.path().data_dir() {
                let own = release::has_own_list(detect_version(app).as_deref());
                portal::know_names_of(own, &data.join("Omoio").join(crate::core::figures::characters_file(Console::WiiU)));
            }
        }
        crate::fps_counter::prepare(app, &portable.join("settings.xml"), &COUNTER);
        packs::apply(app);
        // Cemu asks for a served pad only as it starts.
        let aim = crate::keyboard_pad::Aim::for_game(mouse_aim(app, game).as_deref(), &game.title);
        super::friend::serve_pads(app, &game.title_id, Some(aim), gamepad_only(app, game))
    }

    /// Cemu's main window, once its title says a game is loading or running.
    /// Cemu builds the game's canvas, starts its renderer and makes its menu
    /// again in one go on its main thread (`MainWindow::FileLoad`), and only
    /// then handles the title the game start queued, " - loading..." and
    /// later " - FPS: " (src/gui/guiWrapper.cpp, `gui_updateWindowTitles`,
    /// v2.6). Up to 0.3.6 Omoio took the window as soon as it showed, which
    /// was in the middle of that, and changed its style, owner, place and
    /// menu from outside. On one player's PC Cemu then crashed in its window
    /// code two seconds after its renderer started, every game, and never
    /// on its own (Discord, Koveo, 8 December 2026). Waiting for the title is
    /// what Cemu's own windows expect, but it didn't end the crash: 0.4.0
    /// waits, and issue 43 is one with it. The four places in that report are
    /// all in `MainWindow::RecreateMenu` (MainWindow.cpp line 2054, v2.6-2,
    /// found by disassembling the release, 22 December 2026), called as the
    /// game starts and before the title says so. Each uses the menu item
    /// wxWidgets' `Append` gave back, which was null, as it is when Windows
    /// won't add the item. Why Windows won't is not known.
    /// `RecreateMenu` is the same in the official 2.6.
    fn is_game_window(&self, title: &str) -> bool {
        // With a capital in Cemu's main branch (wxWindowSystem.cpp line 87,
        // `UpdateWindowTitles`, 0d97888b).
        [" - loading...", " - Loading...", " - FPS: "].iter().any(|said| title.contains(said))
    }

    fn tidy_window(&self, pid: u32, _game: isize) {
        portal::tidy(pid);
    }

    fn session_notes(&self, pid: u32) -> Vec<String> {
        let mut notes = start_errors::notes(pid);
        notes.extend(portal::way_used(pid).map(str::to_string));
        notes
    }

    /// The first session of a disc image is what says where it saves.
    fn learn_saves(&self, app: &AppHandle, title_id: &str, log: &str, _began: std::time::SystemTime) {
        let Ok(data) = app.path().data_dir() else { return };
        if !is_cemus_id(title_id) && learn_title_id(&data.join("Omoio").join(TITLE_IDS), title_id, log).is_none() {
            crate::omoio_log::line(&format!("Cemu: its log didn't say which game {title_id} is"));
        }
    }

    fn hush(&self, pid: u32, hushed: bool) -> Result<(), String> {
        portal::hush(pid, hushed)
    }

    fn readable_copy(&self, app: &AppHandle, game: &Game, title_of: &dyn Fn(&Path) -> Option<String>) -> Option<PathBuf> {
        readable_copy(app, game, title_of)
    }

    fn copy_size(&self, game: &Game) -> Option<u64> {
        is_disc_image(&game.path.to_string_lossy())
            .then(|| std::fs::metadata(&game.path).ok())
            .flatten()
            .map(|file| file.len())
    }

    fn make_copy(
        &self,
        app: &AppHandle,
        game: &Game,
        into: &Path,
        progress: &dyn Fn(u32),
        cancel: &AtomicBool,
    ) -> Result<PathBuf, String> {
        let exe = exe_path(app)?;
        if !exe.is_file() {
            return Err("Install Cemu first, in Settings, under Emulators.".to_string());
        }
        let portable = install_dir(app)?.join("portable");
        let _ = write_first_settings(&portable);
        let wua = into.join("game.wua");
        convert::make_wua(&exe, &portable.join("settings.xml"), english(detect_version(app).as_deref()), &game.path, &game.title, &wua, progress, cancel)?;
        Ok(wua)
    }

    fn game_settings(&self, app: &AppHandle, game: &Game) -> Result<crate::core::game_settings::GameSettings, String> {
        let Some(title_id) = title_id_for(app, game) else {
            // None yet, as RPCS3 before its first start. Omoio's own choice
            // of portal goes in beside them all the same.
            return Ok(crate::core::game_settings::GameSettings { emulator: "Cemu".to_string(), ..Default::default() });
        };
        let mut options = game_profile::options();
        // Nobody else can have the GamePad where it is the only controller.
        let one_player = gamepad_only(app, game);
        if !one_player {
            options.push(gamepad_option());
        }
        options.push(mouse_aim_option());
        options.push(vsync_option());
        let mut chosen = game_profile::read(&install_dir(app)?, &title_id);
        if let Some(aim) = mouse_aim(app, game) {
            chosen.insert(MOUSE_AIM.to_string(), aim);
        }
        let own = settings_file(app).map(|file| Settings::load(&file)).unwrap_or_default();
        if let Some(vsync) = own.vsyncs.get(&game.title_id) {
            chosen.insert(VSYNC.to_string(), vsync.clone());
        }
        if let Some(player) = own.gamepads.get(&game.title_id).filter(|_| !one_player) {
            chosen.insert(GAMEPAD.to_string(), player.clone());
        }
        Ok(crate::core::game_settings::GameSettings {
            emulator: "Cemu".to_string(),
            options,
            chosen,
            reasons: std::collections::BTreeMap::new(),
            omoio_defaults: Vec::new(),
            common_groups: ["Graphics", "CPU", "General", "Controls"].map(String::from).to_vec(),
            // Cemu draws at the Wii U's own size unless a pack is switched on.
            picture: None,
            smooth: packs::smooth(app, &title_id),
        })
    }

    fn set_game_settings(
        &self,
        app: &AppHandle,
        game: &Game,
        chosen: &crate::core::game_settings::Chosen,
    ) -> Result<(), String> {
        let Some(title_id) = title_id_for(app, game) else {
            return if chosen.is_empty() { Ok(()) } else { Err(NOT_PLAYED_YET.to_string()) };
        };
        let mut chosen = chosen.clone();
        let aim = chosen
            .remove(MOUSE_AIM)
            .filter(|aim| crate::keyboard_pad::AIM_CHOICES.contains(&aim.as_str()));
        let vsync = chosen.remove(VSYNC).filter(|vsync| VSYNC_CHOICES.contains(&vsync.as_str()));
        let gamepad = chosen
            .remove(GAMEPAD)
            .filter(|player| controllers::GAMEPAD_CHOICES.contains(&player.as_str()));
        let file = settings_file(app)?;
        Settings::edit(&file, |settings| {
            match aim {
                Some(aim) => settings.mouse_aims.insert(game.title_id.clone(), aim),
                None => settings.mouse_aims.remove(&game.title_id),
            };
            match vsync {
                Some(vsync) => settings.vsyncs.insert(game.title_id.clone(), vsync),
                None => settings.vsyncs.remove(&game.title_id),
            };
            match gamepad {
                Some(player) => settings.gamepads.insert(game.title_id.clone(), player),
                None => settings.gamepads.remove(&game.title_id),
            };
        })
        .map_err(|_| "Couldn't save this game's settings.".to_string())?;
        game_profile::write(&install_dir(app)?, &title_id, &game.title, &chosen)
    }

    /// A disc image's title id is known only once Cemu has run it, and a
    /// game never run has saved nothing.
    fn save_folders(&self, app: &AppHandle, game: &Game) -> Vec<super::SaveFolder> {
        let (Some(title_id), Ok(install)) = (title_id_for(app, game), install_dir(app)) else {
            return Vec::new();
        };
        save_folders_in(&mlc_folder(&install.join("portable")), &title_id)
    }

    fn save_folder(&self, app: &AppHandle, game: &Game, kept_as: &str) -> Option<PathBuf> {
        let title_id = title_id_for(app, game)?;
        save_folder_in(&mlc_folder(&install_dir(app).ok()?.join("portable")), &title_id, kept_as)
    }

    fn save_id(&self, app: &AppHandle, game: &Game) -> Option<String> {
        title_id_for(app, game)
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

    fn portal_characters(&self, pid: u32, _game: Option<crate::core::figures::Game>) -> Result<super::Listed<crate::core::figures::Character>, String> {
        portal::characters(pid).map(super::Listed::whole)
    }

    fn figures_as_of(&self, version: &str) -> String {
        release::figures_as_of(version)
    }

    fn portal_create(
        &self,
        pid: u32,
        slot: usize,
        character: &crate::core::figures::Character,
        file: &Path,
    ) -> Result<Vec<String>, String> {
        portal::create(pid, slot, character, file)
    }

    fn portal_is_quiet(&self, pid: u32) -> bool {
        portal::is_quiet(pid)
    }

    fn portal_makes(&self, pid: u32) -> bool {
        portal::is_quiet(pid)
    }

    fn portal_make(&self, pid: u32, character: &crate::core::figures::Character, file: &Path) -> Result<bool, String> {
        portal::make(pid, character, file)
    }

    fn ready_portal(&self, pid: u32) {
        portal::ready(pid)
    }

    // The Infinity Base and the Toy Pad each go through the portal server's
    // commands of their own (infinity.rs, toypad.rs). The portal has calls
    // of its own.
    fn toy_places(&self, pid: u32, toy: Toy) -> Result<Vec<String>, String> {
        match toy {
            Toy::Infinity => infinity::places(pid),
            Toy::ToyPad => toypad::places(pid),
            Toy::Skylanders => Err(super::NO_TOY.to_string()),
        }
    }

    fn toy_load(&self, pid: u32, toy: Toy, place: usize, figure: &Path) -> Result<Vec<String>, String> {
        match toy {
            Toy::Infinity => infinity::load(pid, place, figure),
            Toy::ToyPad => toypad::load(pid, place, figure),
            Toy::Skylanders => Err(super::NO_TOY.to_string()),
        }
    }

    fn toy_remove(&self, pid: u32, toy: Toy, place: usize) -> Result<Vec<String>, String> {
        match toy {
            Toy::Infinity => infinity::remove(pid, place),
            Toy::ToyPad => toypad::remove(pid, place),
            Toy::Skylanders => Err(super::NO_TOY.to_string()),
        }
    }

    fn toy_list(&self, _app: &AppHandle, pid: u32, toy: Toy) -> Result<super::Listed<ToyFigure>, String> {
        match toy {
            Toy::Infinity => infinity::list(pid).map(super::Listed::whole),
            Toy::ToyPad => toypad::list(pid).map(super::Listed::whole),
            Toy::Skylanders => Err(super::NO_TOY.to_string()),
        }
    }

    fn toy_create(
        &self,
        pid: u32,
        toy: Toy,
        place: usize,
        figure: &ToyFigure,
        file: &Path,
    ) -> Result<Vec<String>, String> {
        match toy {
            Toy::Infinity => infinity::create(pid, place, figure, file),
            Toy::ToyPad => toypad::create(pid, place, figure, file),
            Toy::Skylanders => Err(super::NO_TOY.to_string()),
        }
    }

    fn toypad_move(&self, pid: u32, from: usize, to: usize) -> Result<Vec<String>, String> {
        toypad::move_figure(pid, from, to)
    }

    fn toypad_lights(&self, pid: u32) -> Option<[crate::core::dimensions::PadLight; 3]> {
        toypad::lights(pid)
    }

    /// Imaginators turns away the Senseis and Creation Crystals Cemu makes
    /// unless the Signature Patch pack is on. The figures of every other game
    /// carry no signature.
    fn made_figures(&self, app: &AppHandle, title: &str) -> crate::core::community::MadeFigures {
        use crate::core::figures::{game_from_title, Game};
        if game_from_title(title) == Some(Game::Imaginators) {
            packs::signature_patch(app)
        } else {
            crate::core::community::MadeFigures::default()
        }
    }

    fn button_names(&self) -> &'static [(&'static str, &'static str)] {
        &controllers::WII_U
    }

    fn game_actions(&self, app: &AppHandle, game: &Game) -> Option<&'static crate::core::game_buttons::Actions> {
        button_signs::actions(&game.title, title_id_for(app, game).as_deref())
    }

    fn button_pictures(&self, app: &AppHandle, game: &Game) -> Option<ButtonPictures> {
        let next = button_signs::next_time(app, &game.title, &game.title_id, title_id_for(app, game).as_deref())?;
        Some(keeps_own_buttons(app, game).unwrap_or(next))
    }

    fn asks_for_figure(&self, pid: u32, title: &str) -> Option<super::Asking> {
        waiting::asking(pid, title)
    }

    fn missing_first_player(
        &self,
        app: &AppHandle,
        players: &[crate::core::pad_layout::Player],
        connected: &[crate::core::pad_layout::Pad],
    ) -> Option<String> {
        controllers::missing_first_player(app, players, connected)
    }

    fn write_layout(
        &self,
        app: &AppHandle,
        title_id: &str,
        players: &[crate::core::pad_layout::Player],
    ) -> Result<(), String> {
        controllers::write(app, title_id, players)
    }

    /// Cemu is told of an XInput slot whether or not a pad is in it
    /// (`controllers::seat_in`), but only of player 1's in a game only they
    /// can play.
    fn hears_later(
        &self,
        app: &AppHandle,
        title_id: &str,
        players: &[crate::core::pad_layout::Player],
    ) -> Vec<crate::core::pad_layout::Pad> {
        let alone = crate::commands::game_and_emulator(app, title_id).is_ok_and(|(_, game)| gamepad_only(app, &game));
        crate::core::pad_layout::xinput_pads(if alone { players.get(..1).unwrap_or_default() } else { players })
    }

    fn write_layout_to_start(
        &self,
        app: &AppHandle,
        title_id: &str,
        scope: &str,
        players: &[crate::core::pad_layout::Player],
    ) -> Result<(), String> {
        let alone = crate::commands::game_and_emulator(app, title_id).is_ok_and(|(_, game)| gamepad_only(app, &game));
        if alone {
            return controllers::write(app, scope, &controllers::only_player_one(players, &crate::pads::connected()));
        }
        controllers::write(app, scope, players)
    }

    /// Cemu's picture is left as Cemu sets it.
    fn sizes_picture(&self) -> bool {
        false
    }

    fn tune_picture(
        &self,
        _app: &AppHandle,
        _display_width: u32,
        _display_height: u32,
        _graphics_memory: u64,
    ) -> Result<Option<u32>, String> {
        // Never asked (`sizes_picture`). An error rather than "nothing to
        // do", so Cemu would never be noted as sized if it were.
        Err("Omoio does not size Cemu's picture.".to_string())
    }

    fn launch(&self, app: &AppHandle, game: &Game) -> Result<crate::process_watch::Launched, String> {
        let started = start(app, game);
        if started.is_err() {
            // The pad `prepare` served was for this start. Left alone, it
            // would wait a minute for a Cemu that never comes (dsu.rs,
            // `START_WITHIN`).
            crate::dsu::stop();
        }
        started
    }

    fn detect_version(&self, app: &AppHandle) -> Option<String> {
        detect_version(app)
    }

    /// Only a Cemu that can connect a controller while it runs, and only as a
    /// Pro Controller: the GamePad is there from the start or not at all. A
    /// pad served already plays for the host, and would stop for a moment.
    fn way_in(&self, app: &AppHandle, game: &Game, pid: u32) -> Option<super::friend::WayIn> {
        let two = crate::core::pad_layout::friends_place(Way::Two);
        let free = !gamepad_only(app, game) && gamepad_in(app, game) != Some(two) && !crate::dsu::is_serving();
        let nobodys = || controllers::is_nobodys(app, two, &crate::pads::xinput_in_use());
        (free && portal::has_place_for(pid, two, nobodys)).then_some(super::friend::WayIn::Served)
    }

    fn connect_player_two(&self, app: &AppHandle, pid: u32) -> Result<(), String> {
        let two = crate::core::pad_layout::friends_place(Way::Two);
        // Cemu deletes the file of a controller it takes away, so this comes
        // before the friend's is written.
        portal::free_place(pid, two)?;
        let file = controllers::write_friend(app, two)?;
        let connected = portal::connect_controller(pid, two);
        // Cemu has read it. Left there, it would be an idle player 2 for
        // someone who starts Cemu without Omoio.
        let _ = std::fs::remove_file(file);
        connected
    }

    fn takes_a_friend(&self, app: &AppHandle, game: &Game, way: Way) -> Result<Seat, String> {
        checks_pads(detect_version(app).as_deref())?;
        if way == Way::Two && gamepad_only(app, game) {
            return Err("Only player 1 can play Skylanders Giants on the Wii U for now. \
                        Choose Take turns, or play the PS3 version together."
                .to_string());
        }
        // A disc image Cemu has never run has no id Omoio knows yet, and so
        // nothing to look for in Cemu.
        if let Some(id) = title_id_for(app, game) {
            controllers::taken_in_cemu(app, &id, way)?;
        }
        super::friend::can_pass(app, &game.title_id, way)?;
        Ok(Seat { plays_with: controllers::friend_plays_with(way, gamepad_in(app, game)) })
    }

    fn log_file(&self, app: &AppHandle) -> Option<PathBuf> {
        install_dir(app).ok().map(|dir| dir.join("portable").join("log.txt"))
    }

    fn version_from_log(&self, log: &str) -> Option<String> {
        title_version(log)
    }

    fn catalogue(&self, app: &AppHandle) -> Option<Vec<crate::core::catalogue::Entry>> {
        compat::entries(app)
    }

    fn refresh_catalogue<'a>(
        &'a self,
        app: &'a AppHandle,
        cancel: &'a AtomicBool,
    ) -> futures_util::future::BoxFuture<'a, Result<usize, String>> {
        Box::pin(compat::refresh(app, cancel))
    }

    fn community_packs(&self, app: &AppHandle, title_id: &str, game: Option<&Game>) -> crate::core::community::Packs {
        packs::view(app, cemu_title(app, title_id, game).as_deref())
    }

    fn set_community_pack(
        &self,
        app: &AppHandle,
        game: &Game,
        change: &crate::core::community::PackChange,
    ) -> Result<(), String> {
        packs::set(app, title_id_for(app, game).as_deref(), change)
    }

    fn dropped_pack(&self, app: &AppHandle, from: &Path, games: &[Game]) -> Option<crate::core::community::DroppedPack> {
        // First, since every game dropped is asked of here, and finding out
        // Cemu's ids can mean reading its old logs.
        if !added_packs::looks_like_one(from) {
            return None;
        }
        let known = with_titles(app, games);
        packs::dropped(app, from, &known, known.len() < games.len())
    }

    fn add_pack(
        &self,
        app: &AppHandle,
        from: &Path,
        games: &[Game],
        chosen: bool,
        cancel: &Arc<AtomicBool>,
    ) -> Result<crate::core::community::AddedPack, String> {
        let known = with_titles(app, games);
        if chosen && known.is_empty() {
            return Err(packs::NOT_PLAYED.to_string());
        }
        let titles: Vec<String> = known.iter().map(|(_, title)| title.clone()).collect();
        let unknown = known.len() < games.len();
        let refusal = |rules: &packs::Rules| match chosen {
            true => added_packs::OTHER_GAME.to_string(),
            false => packs::no_game(rules, unknown),
        };
        let (name, is_for) = packs::add(app, &titles, &refusal, from, cancel)?;
        let (game, _) = known.into_iter().find(|(_, title)| is_for.contains(title)).ok_or(added_packs::OTHER_GAME)?;
        Ok(crate::core::community::AddedPack { name, title_id: game.title_id, title: game.title, console: game.console })
    }

    fn kept_packs(&self, app: &AppHandle) -> Option<PathBuf> {
        pack_folders::last_kept(&packs::data_dir(app).ok()?)
    }

    fn kept_packs_told(&self, app: &AppHandle) {
        if let Ok(data) = packs::data_dir(app) {
            pack_folders::told(&data);
        }
    }

    fn remove_pack(&self, app: &AppHandle, id: &str) -> Result<(), String> {
        packs::remove(app, id)
    }

    fn picture(&self, app: &AppHandle, game: &Game, screen: &Screen) -> Option<Picture> {
        packs::picture(app, &title_id_for(app, game)?, screen)
    }

    fn set_picture(&self, app: &AppHandle, game: &Game, value: &str) -> Result<(), String> {
        let title_id = title_id_for(app, game).ok_or(NOT_PLAYED_YET)?;
        packs::set_picture(app, &title_id, value)
    }

    fn set_smooth(&self, app: &AppHandle, game: &Game, rate: Option<u32>) -> Result<(), String> {
        packs::set_smooth(app, &title_id_for(app, game).ok_or(NOT_PLAYED_YET)?, rate)
    }

    fn faster_pack(&self, app: &AppHandle, game: &Game) -> Option<(String, crate::core::community::PackChange)> {
        packs::faster(app, &title_id_for(app, game)?)
    }

    fn refresh_community<'a>(
        &'a self,
        app: &'a AppHandle,
        cancel: &'a AtomicBool,
    ) -> futures_util::future::BoxFuture<'a, Result<usize, String>> {
        Box::pin(packs::download(app, cancel))
    }

    fn catalogue_source(&self) -> Option<(&'static str, &'static str)> {
        Some(("Wii U results from the Cemu wiki", "https://wiki.cemu.info/"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_counter_leaves_the_rest_of_cemus_settings() {
        let file = |place: &str, fps: &str| {
            format!(
                "<content>\n<Graphic>\n<VSync>0</VSync>\n<Overlay>\n<Position>{place}</Position>\n<TextColor>4294967295</TextColor>\n\
                 <FPS>{fps}</FPS>\n<DrawCalls>false</DrawCalls>\n</Overlay>\n<Notification>\n<Position>1</Position>\n</Notification>\n</Graphic>\n</content>\n"
            )
        };
        crate::fps_counter::check(&COUNTER, &file("0", "true"), &file("3", "true"));
        crate::fps_counter::check(&COUNTER, &file("0", "false"), &file("6", "false"));
    }

    #[test]
    fn only_this_titles_prepared_graphics_go() {
        let tree = crate::prepared_graphics::testing::Tree::new("cemu", &[
            "shaderCache/driver/vk/0005000010140400.bin",
            "shaderCache/precompiled/0005000010140400_spirv.bin",
            "shaderCache/precompiled/0005000010140400_gl.bin",
            "shaderCache/transferable/0005000010140400_shaders.bin",
            "shaderCache/transferable/0005000010140400_vkpipeline.bin",
            "shaderCache/transferable/0005000010181f00_shaders.bin",
            "shaderCache/driver/nvidia/GLCache/a/b/c.bin",
            "mlc01/usr/save/00050000/10140400/user/80000001/a.dat",
        ]);
        for no_id in ["", "..", "../../mlc01"] {
            assert_eq!(prepared_graphics(&tree.0, no_id).clear(), Ok(0), "{no_id:?}");
        }
        assert_eq!(prepared_graphics(&tree.0, "0005000010140400").clear(), Ok(20));
        assert_eq!(tree.left(), [
            "mlc01/usr/save/00050000/10140400/user/80000001/a.dat",
            "shaderCache/driver/nvidia/GLCache/a/b/c.bin",
            "shaderCache/transferable/0005000010181f00_shaders.bin",
        ]);
    }

    #[test]
    fn cemus_vsync_goes_off_only_for_a_rate_it_would_hold_down() {
        for vulkan in [true, false] {
            assert!(!vsync_holds("0", vulkan, 244, 60), "off already");
            assert!(!vsync_holds("1", vulkan, 60, 60));
            assert!(!vsync_holds("1", vulkan, 144, 144));
            assert!(vsync_holds("1", vulkan, 120, 100));
            assert!(!vsync_holds("1", vulkan, 244, 240), "the packs' rate for that screen");
            assert!(vsync_holds("1", vulkan, 244, 165));
        }
        assert!(!vsync_holds("2", true, 244, 60), "mailbox waits for nothing");
        assert!(vsync_holds("2", false, 60, 60), "every second picture");
        assert!(vsync_holds("3", true, 60, 60), "the packs ask for 120 signals");
    }

    #[test]
    fn a_vsync_switched_off_for_a_rate_is_put_back_for_the_next_game() {
        let cemu = "<content><Graphic><VSync>3</VSync></Graphic></content>";
        let mut kept = None;
        let off = vsync_in(cemu, Some("Off"), &mut kept);
        assert_eq!(setting(&off, &["Graphic"], "VSync").as_deref(), Some("0"));
        assert_eq!(vsync_in(&off, None, &mut kept), cemu);
    }

    #[test]
    fn a_vsync_the_player_picks_in_cemu_since_is_cemus_own_from_then_on() {
        let file = std::env::temp_dir().join(format!("omoio-vsync-{}.xml", std::process::id()));
        let is_at = |value: &str| std::fs::write(&file, format!("<content><Graphic><VSync>{value}</VSync></Graphic></content>")).unwrap();
        let now = || setting(&std::fs::read_to_string(&file).unwrap(), &["Graphic"], "VSync").unwrap();
        let play = |chosen: Option<&str>, omoio: &mut Settings| {
            forget_replaced_vsync(&std::fs::read_to_string(&file).unwrap(), omoio);
            tune_vsync(&file, chosen, omoio).unwrap();
        };
        let mut omoio = Settings::default();
        is_at("1");
        play(Some("Off"), &mut omoio);
        assert_eq!((now().as_str(), omoio.vsync_kept.as_deref(), omoio.vsync_put.as_deref()), ("0", Some("1"), Some("0")));
        is_at("2");
        play(None, &mut omoio);
        assert_eq!((now().as_str(), &omoio.vsync_kept, &omoio.vsync_put), ("2", &None, &None));
        // Also when the next game changes it again, and one that both have.
        play(Some("On"), &mut omoio);
        is_at("0");
        play(Some("On"), &mut omoio);
        play(None, &mut omoio);
        assert_eq!(now(), "0");
        // Left as Omoio wrote it, it is put back, from an older Omoio too.
        for put in [Some("0".to_string()), None] {
            is_at("0");
            let mut omoio = Settings { vsync_kept: Some("3".to_string()), vsync_put: put, ..Settings::default() };
            play(None, &mut omoio);
            assert_eq!(now(), "3");
        }
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn a_games_vsync_is_written_and_cemus_own_put_back_after() {
        let cemu = "<content><Graphic><VSync>0</VSync></Graphic></content>";
        let mut kept = None;
        let on = vsync_in(cemu, Some("On"), &mut kept);
        assert_eq!(setting(&on, &["Graphic"], "VSync").as_deref(), Some("1"));
        assert_eq!(kept.as_deref(), Some("0"));
        // Another game with it on keeps the first value kept.
        assert_eq!(vsync_in(&on, Some("On"), &mut kept), on);
        assert_eq!(kept.as_deref(), Some("0"));
        // A game with none chosen gets Cemu's own back.
        let back = vsync_in(&on, None, &mut kept);
        assert_eq!(setting(&back, &["Graphic"], "VSync").as_deref(), Some("0"));
        assert_eq!(kept, None);
        // Never chosen, nothing changes.
        assert_eq!(vsync_in(cemu, None, &mut kept), cemu);
    }

    #[test]
    fn cemus_window_is_taken_only_once_its_title_says_a_game_runs() {
        use crate::backends::EmulatorBackend;
        let cemu = Cemu;
        assert!(!cemu.is_game_window("Cemu 2.6-2"));
        assert!(cemu.is_game_window("Cemu 2.6-2 - loading..."));
        assert!(cemu.is_game_window("Cemu 0d97888 - Loading..."), "a Cemu from the main branch");
        assert!(cemu.is_game_window("Cemu 2.6-2 - FPS: 60.00 [Vulkan] [NVIDIA GPU] [TitleId: 00050000-1017c600] Skylanders Trap Team [EU v1]"));
    }

    /// Made up, in the shape Cemu's parser reads: a menu element holding each
    /// value as text, with the escaping and line breaks real names carry.
    #[test]
    fn a_disc_images_version_comes_from_cemus_log() {
        let log = "[10:41:02.118] ------- Loaded title -------\n\
                   [10:41:02.118] TitleId: 00050000-10101e00\n\
                   [10:41:02.118] TitleVersion: v16\n\
                   [10:41:02.118] TitleRegion: EU\n";
        assert_eq!(title_version(log).as_deref(), Some("16"));
        assert_eq!(title_id_in_log(log).as_deref(), Some("0005000010101e00"));
        assert_eq!(title_version("[10:41:02.118] Mounting title 0005000010101e00"), None);

        // A disc image's first session, remembered before its log is kept.
        let known = std::env::temp_dir().join(format!("omoio-title-ids-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&known);
        assert_eq!(learn_title_id(&known, "WUD0000000000001", "no game was loaded"), None);
        learn_title_id(&known, "WUD0000000000001", log).unwrap();
        assert_eq!(read_list::<TitleIds>(&known).unwrap()["WUD0000000000001"], "0005000010101e00");
        let _ = std::fs::remove_file(&known);
    }

    const META: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<menu type="complex" access="777">
  <version type="unsignedInt" length="4">33</version>
  <product_code type="string" length="32">WUP-P-ABCD</product_code>
  <title_version type="unsignedInt" length="4">16</title_version>
  <title_id type="hexBinary" length="8">0005000010abcd00</title_id>
  <longname_en type="string" length="512">Example Game &amp; Friends
Deluxe</longname_en>
  <shortname_en type="string" length="256">Example Game</shortname_en>
</menu>"#;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("omoio-cemu-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn game_folder(at: &Path, meta: &str) {
        for part in ["code", "content", "meta"] {
            std::fs::create_dir_all(at.join(part)).unwrap();
        }
        std::fs::write(at.join("meta").join("meta.xml"), meta).unwrap();
    }

    #[test]
    fn reads_the_fields_omoio_shows() {
        let meta = parse_meta(META);
        assert_eq!(meta.title_id, "0005000010abcd00");
        assert_eq!(meta.version, "16");
        assert_eq!(meta.long_name, "Example Game & Friends
Deluxe");
        assert_eq!(meta.short_name, "Example Game");
    }

    #[test]
    fn an_element_is_not_matched_by_a_longer_one_starting_the_same_way() {
        let xml = "<menu><title_idx>no</title_idx><title_id>yes</title_id></menu>";
        assert_eq!(element(xml, "title_id").as_deref(), Some("yes"));
        assert_eq!(element(xml, "version"), None);
    }

    #[test]
    fn a_game_is_identified_by_its_meta() {
        let dir = scratch("identify");
        game_folder(&dir, META);
        let game = identify(&dir).unwrap();
        assert_eq!(game.console, Console::WiiU);
        assert_eq!(game.title_id, "0005000010ABCD00");
        assert_eq!(game.title, "Example Game & Friends Deluxe");
        assert_eq!(game.version.as_deref(), Some("16"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Spyro's Adventure came out on the Wii U in Japan only, and its English
    /// name in meta.xml needn't be English.
    #[test]
    fn a_skylanders_game_is_known_by_its_title_id_whatever_its_meta_calls_it() {
        let japanese = META
            .replace("0005000010abcd00", "0005000010142d00")
            .replace("Example Game &amp; Friends\nDeluxe", "スカイランダーズ スパイロの大冒険")
            .replace("Example Game", "スカイランダーズ");
        let (title_id, title, _) = read_meta(&japanese).unwrap();
        assert_eq!(title_id, "0005000010142D00");
        assert_eq!(title, "Skylanders Spyro's Adventure");
        assert_eq!(crate::core::toys::toy_of(Console::WiiU, &title_id, &title), SKYLANDERS);
        // Any other game keeps the name its meta.xml gives.
        assert_eq!(read_meta(META).unwrap().1, "Example Game & Friends Deluxe");
    }

    /// An uncompressed 24 bit TGA of one grey.
    fn tga_file(width: u16, height: u16) -> Vec<u8> {
        let mut file = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        file.extend_from_slice(&width.to_le_bytes());
        file.extend_from_slice(&height.to_le_bytes());
        file.extend_from_slice(&[24, 0]);
        file.resize(file.len() + usize::from(width) * usize::from(height) * 3, 0x40);
        file
    }

    fn png_size(file: &[u8]) -> (u32, u32) {
        let reader = png::Decoder::new(file).read_info().unwrap();
        (reader.info().width, reader.info().height)
    }

    #[test]
    fn the_games_picture_is_its_boot_picture_or_else_its_icon() {
        let dir = scratch("picture");
        game_folder(&dir, META);
        let meta = dir.join("meta");
        assert_eq!(own_picture(&dir), None, "no picture, so the drawn tile");

        std::fs::write(meta.join("iconTex.tga"), tga_file(4, 4)).unwrap();
        assert_eq!(png_size(&own_picture(&dir).unwrap()), (4, 4));
        std::fs::write(meta.join("bootTvTex.tga"), tga_file(16, 9)).unwrap();
        assert_eq!(png_size(&own_picture(&dir).unwrap()), (16, 9));
        std::fs::write(meta.join("bootTvTex.tga"), b"not a picture").unwrap();
        assert_eq!(png_size(&own_picture(&dir).unwrap()), (4, 4), "a broken one is passed over");

        let image = dir.join("Game (Europe).wux");
        std::fs::write(&image, b"x").unwrap();
        assert_eq!(own_picture(&image), None, "a disc image's pictures are encrypted");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_saves_are_where_cemus_settings_say_or_in_its_portable_folder() {
        let portable = scratch("mlc");
        assert_eq!(mlc_folder(&portable), portable.join("mlc01"), "no settings yet");

        write_first_settings(&portable).unwrap();
        assert_eq!(mlc_folder(&portable), portable.join("mlc01"), "no mlc_path in them");

        let settings = portable.join("settings.xml");
        std::fs::write(&settings, CEMU_SETTINGS.replace("<content>", "<content><mlc_path></mlc_path>")).unwrap();
        assert_eq!(mlc_folder(&portable), portable.join("mlc01"), "an empty mlc_path is Cemu's default");

        std::fs::write(
            &settings,
            CEMU_SETTINGS.replace("<content>", "<content><mlc_path>D:\\Wii U &amp; more\\mlc</mlc_path>"),
        )
        .unwrap();
        assert_eq!(mlc_folder(&portable), PathBuf::from("D:\\Wii U & more\\mlc"));
        let _ = std::fs::remove_dir_all(&portable);
    }

    #[test]
    fn a_save_icon_is_found_under_the_title_ids_two_halves() {
        let mlc = Path::new("mlc01");
        assert_eq!(
            save_icon(mlc, "0005000010101E00"),
            Some(mlc.join("usr").join("save").join("00050000").join("10101e00").join("meta").join("iconTex.tga"))
        );
        assert_eq!(save_icon(mlc, "WUD87E51FD0F7F95"), None, "a disc image's own id is no title id");
        assert_eq!(save_icon(mlc, "00050000"), None);

        let portable = scratch("save-icon");
        let meta = portable.join("mlc01/usr/save/00050000/10140400/meta");
        std::fs::create_dir_all(&meta).unwrap();
        let found = || tga_as_png(&save_icon(&mlc_folder(&portable), "0005000010140400")?);
        assert_eq!(found(), None, "played, but not saved yet");
        std::fs::write(meta.join("iconTex.tga"), tga_file(8, 8)).unwrap();
        assert_eq!(png_size(&found().unwrap()), (8, 8));
        let _ = std::fs::remove_dir_all(&portable);
    }

    #[test]
    fn a_games_saves_are_its_accounts_folders_under_the_title_ids_two_halves() {
        let mlc = scratch("save-folder");
        let high = mlc.join("usr/save/00050000");
        let save = high.join("10140400");
        std::fs::create_dir_all(save.join("user/80000001")).unwrap();
        assert!(save_folders_in(&mlc, "0005000010140400").is_empty(), "no file in it yet");

        std::fs::write(save.join("user/80000001/slot0.dat"), b"save").unwrap();
        std::fs::create_dir_all(save.join("user/common")).unwrap();
        std::fs::create_dir_all(save.join("meta")).unwrap();
        std::fs::write(save.join("meta/iconTex.tga"), b"icon").unwrap();
        std::fs::create_dir_all(high.join("10101e00/user")).unwrap();
        std::fs::write(high.join("10101e00/user/other.dat"), b"another game's").unwrap();

        let user = save.join("user");
        assert_eq!(
            save_folders_in(&mlc, "0005000010140400"),
            [
                super::super::SaveFolder {
                    kept_as: "user".to_string(),
                    path: user.clone(),
                    saves: vec![user.join("80000001"), user.join("common")],
                },
                super::super::SaveFolder { kept_as: "title".to_string(), path: save.clone(), saves: vec![save.join("meta")] },
            ]
        );
        assert!(save_folders_in(&mlc, "WUD87E51FD0F7F95").is_empty(), "a disc image's own id is no title id");
        assert_eq!(save_folder_in(&mlc, "0005000010140400", "user"), Some(user));
        assert_eq!(save_folder_in(&mlc, "0005000010140400", "title"), Some(save));
        assert_eq!(save_folder_in(&mlc, "0005000010140400", "00050000"), None);
        assert_eq!(save_folder_in(&mlc, "WUD87E51FD0F7F95", "user"), None);
        let _ = std::fs::remove_dir_all(&mlc);
    }

    #[test]
    fn an_archives_game_is_told_before_it_is_unpacked() {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        let meta = |name: &str| (name == "Game (EU)/meta/meta.xml").then(|| META.as_bytes().to_vec());
        let game = identify_packed(&names(&["Game (EU)/code/app.xml", "Game (EU)/meta/meta.xml"]), &meta).unwrap();
        assert_eq!((game.console, game.title_id.as_str()), (Console::WiiU, "0005000010ABCD00"));
        assert_eq!(game.title, "Example Game & Friends Deluxe");

        let nothing = |_: &str| -> Option<Vec<u8>> { None };
        let image = identify_packed(&names(&["Skylanders - Trap Team (Europe) (En,Fr)\\Skylanders - Trap Team (Europe) (En,Fr).wux"]), &nothing).unwrap();
        assert_eq!(image.title, "Skylanders - Trap Team");

        let update = META.replace("0005000010abcd00", "0005000e10abcd00");
        let update = |_: &str| Some(update.as_bytes().to_vec());
        assert_eq!(identify_packed(&names(&["meta/meta.xml"]), &update), None, "an update");
        assert_eq!(identify_packed(&names(&["a/meta/meta.xml", "b/meta/meta.xml"]), &meta), None, "two games");
        assert_eq!(identify_packed(&names(&["a.wud", "b.wux"]), &nothing), None, "two images");
    }

    #[test]
    fn updates_and_add_ons_are_not_games() {
        assert_eq!(title_type("0005000010ABCD00"), Some(0x00));
        assert_eq!(title_type("0005000E10ABCD00"), Some(0x0E));
        assert_eq!(title_type("0005000C10ABCD00"), Some(0x0C));

        let dir = scratch("update");
        game_folder(&dir, &META.replace("0005000010abcd00", "0005000e10abcd00"));
        assert!(identify(&dir).unwrap_err().contains("update"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_game_can_sit_one_level_down_but_not_among_several() {
        let dir = scratch("nested");
        game_folder(&dir.join("Example Game"), META);
        assert_eq!(find_root(&dir), Some(dir.join("Example Game")));

        game_folder(&dir.join("Another Game"), META);
        assert_eq!(find_root(&dir), None, "two games inside is not clear");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_without_all_three_parts_is_not_a_game() {
        let dir = scratch("partial");
        std::fs::create_dir_all(dir.join("code")).unwrap();
        std::fs::create_dir_all(dir.join("meta")).unwrap();
        assert!(find_root(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn disc_images_and_downloads_are_told_apart() {
        assert!(is_disc_image("Swap Force/game.wux"));
        assert!(is_disc_image("C:\\Games\\GAME.WUD"));
        assert!(is_download("0005000010abcd00/title.tmd"));
        assert!(!is_disc_image("Example Game/meta/meta.xml"));
        assert!(!is_download("notes about title.tmd.txt"));
    }

    #[test]
    fn what_is_refused_depends_on_the_form_and_the_keys() {
        let names = |list: &[&str]| list.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let unpacked = names(&["Game/code/app.xml", "Game\\meta\\meta.xml", "Game/title.tmd"]);
        assert!(refusal(&unpacked, false).is_none(), "a readable copy always gets through");
        let disc = names(&["Game/game.wux"]);
        assert!(refusal(&disc, false).unwrap().contains("Add them in Settings, under Emulators"));
        assert!(refusal(&disc, true).is_none(), "with keys, Cemu reads it");
        let download = names(&["Game/title.tmd", "Game/00000000.app"]);
        assert!(refusal(&download, true).is_some(), "a download needs its ticket too");
        let split = names(&["Game/game_part1.wud", "Game/game_part2.wud"]);
        assert_eq!(refusal(&split, true).as_deref(), Some(SPLIT));
        assert!(refusal(&names(&["Game/apart2.wud"]), true).is_none());
    }

    #[test]
    fn a_disc_image_is_named_after_its_file() {
        assert_eq!(title_from_file("Skylanders SWAP Force (Europe) (En,Fr,De)"), "Skylanders SWAP Force");
        assert_eq!(title_from_file("Mario Kart 8 [USA]"), "Mario Kart 8");
        assert_eq!(title_from_file("(only notes)"), "(only notes)");
        assert_eq!(disc_id("Game.wux"), disc_id("GAME.WUX"), "the same file, the same id");
        assert_ne!(disc_id("Game.wux"), disc_id("Other.wux"));
        assert_eq!(disc_id("Game.wux").len(), 16);
    }

    #[test]
    fn a_wii_u_game_in_one_file_is_cut_short_by_what_its_own_form_says() {
        let dir = scratch("cut-image");
        let says = |name: &str, bytes: &[u8]| {
            std::fs::write(dir.join(name), bytes).unwrap();
            missing_file(&dir.join(name))
        };
        // Ten sectors' index with six kept, since alike ones are kept once.
        let mut wux = WUX.to_vec();
        wux.extend_from_slice(&0x8000u32.to_le_bytes());
        wux.extend_from_slice(&[0; 4]);
        wux.extend_from_slice(&0x5_0000u64.to_le_bytes());
        wux.extend_from_slice(&[0; 8]);
        for kept in [0u32, 1, 2, 2, 2, 5, 3, 4, 2, 2] {
            wux.extend_from_slice(&kept.to_le_bytes());
        }
        wux.resize(7 * 0x8000, 0);
        assert_eq!(says("whole.wux", &wux), None);
        assert_eq!(says("cut.wux", &wux[..6 * 0x8000]).as_deref(), Some(super::super::CUT_SHORT));
        assert_eq!(says("table.wux", &wux[..50]).as_deref(), Some(super::super::CUT_SHORT));

        let wud = [b"WUP-P-BK7P".as_slice(), &[0; 0x8000 - 10], &[1; 0x8000]].concat();
        assert_eq!(says("trimmed.wud", &wud), None);
        assert_eq!(says("cut.wud", &wud[..0x9000]).as_deref(), Some(super::super::CUT_SHORT));

        let wua = wua::build::archive(&[("0005000010101e00_v0/content/a.bin", &[5; 3000])]);
        assert_eq!(says("whole.wua", &wua), None);
        assert!(says("cut.wua", &wua[..wua.len() - 7]).unwrap().contains("cut short"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A .wud as it begins, and a .wux whose disc's first sector isn't the
    /// first one it keeps.
    #[test]
    fn a_disc_image_says_which_skylanders_game_it_is_by_its_product_code() {
        use crate::backends::EmulatorBackend;
        let dir = scratch("product-code");
        let japanese = dir.join("スカイランダーズ　スパイロの大冒険.wud");
        std::fs::write(&japanese, b"WUP-P-AS7J-00-000JPN-0\0\0\0\0\0\0\0\0\0\0").unwrap();
        assert_eq!(product_code(&japanese).as_deref(), Some("AS7J"));
        assert_eq!(identify_disc(&japanese).title, "Skylanders Spyro's Adventure");

        // Four sectors of 0x100 bytes, the disc's first kept second.
        let mut wux = Vec::new();
        wux.extend_from_slice(b"WUX0");
        wux.extend_from_slice(&[0x2E, 0xD0, 0x99, 0x10]);
        wux.extend_from_slice(&0x100u32.to_le_bytes());
        wux.extend_from_slice(&[0; 4]);
        wux.extend_from_slice(&0x400u64.to_le_bytes());
        wux.extend_from_slice(&[0; 8]);
        for kept in [1u32, 0, 2, 3] {
            wux.extend_from_slice(&kept.to_le_bytes());
        }
        wux.resize(0x100, 0);
        wux.extend_from_slice(b"WUP-P-ZZZZ");
        wux.resize(0x200, 0);
        wux.extend_from_slice(b"WUP-P-BK7P-00-410EUR-0");
        wux.resize(0x500, 0);
        let unnamed = dir.join("Skylanders_Trap_Team.wux");
        std::fs::write(&unnamed, &wux).unwrap();
        assert_eq!(product_code(&unnamed).as_deref(), Some("BK7P"));
        assert_eq!(identify_disc(&unnamed).title, "Skylanders Trap Team");
        assert!(is_whole(&unnamed) && is_whole(&japanese));

        // A name that says the game is kept, and a file that isn't a disc
        // keeps its file's name.
        let named = dir.join("Skylanders - Trap Team (Europe).wux");
        std::fs::write(&named, &wux).unwrap();
        assert_eq!(identify_disc(&named).title, "Skylanders - Trap Team");
        let other = dir.join("Other Game.wud");
        std::fs::write(&other, b"x").unwrap();
        assert_eq!(product_code(&other), None);
        assert_eq!(Cemu.identify(&other), Err(NOT_WHOLE.to_string()));
        // The table names a fourth sector, which a cut-off download lacks.
        let cut = dir.join("Cut.wux");
        std::fs::write(&cut, &wux[..0x300]).unwrap();
        assert_eq!(Cemu.identify(&cut), Err(NOT_WHOLE.to_string()));
        assert_eq!(identify_disc(&other).title, "Other Game");

        // Moved and renamed, it is the same game. Another disc isn't.
        let had = identify_disc(&dir.join("Skylanders Trap Team (Europe).wux"));
        assert!(Cemu.is_same_game(&had, &identify_disc(&unnamed)), "the old file is gone");
        assert!(!Cemu.is_same_game(&had, &identify_disc(&japanese)));
        assert!(Cemu.is_same_game(&identify_disc(&named), &identify_disc(&unnamed)));
        assert!(!Cemu.is_same_game(&had, &Game { path: dir.clone(), ..identify_disc(&unnamed) }), "a folder");

        // Imported before Omoio read product codes, it goes by its file's
        // name, and a scan or Find game reads its real one off the disc.
        let short = dir.join("TT.wux");
        std::fs::write(&short, &wux).unwrap();
        let found = identify_disc(&short);
        let gone = dir.join("gone").join("TT.wux");
        let had = Game { title: "TT".into(), title_id: disc_id("TT.wux"), path: gone, ..found.clone() };
        assert_eq!(found.title, "Skylanders Trap Team");
        assert!(Cemu.is_same_game(&had, &found));
        assert!(!Cemu.is_same_game(&Game { size_bytes: 1, ..had }, &found), "another file of that name");

        // One imported before keeps its id and takes the name as it starts.
        let before = Game { title: "Skylanders_Trap_Team".into(), ..identify_disc(&dir.join("missing.wux")) };
        let renamed = Cemu.title_from_image(&Game { path: unnamed.clone(), ..before.clone() });
        assert_eq!(renamed.as_deref(), Some("Skylanders Trap Team"));
        let named = Game { path: named.clone(), title: "Skylanders - Trap Team".into(), ..before.clone() };
        assert_eq!(Cemu.title_from_image(&named), None);
        assert_eq!(Cemu.title_from_image(&Game { path: dir.clone(), ..before }), None, "a folder");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_disc_images_of_the_same_name_are_two_games() {
        use crate::backends::{keep_known_id, older_id};
        let dir = scratch("same-name");
        let image = |folder: &str, code: &str| {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
            let image = dir.join(folder).join("game.wud");
            std::fs::write(&image, format!("WUP-P-{code}-00-000EUR-0{}", "\0".repeat(16))).unwrap();
            identify_disc(&image)
        };
        let trap_team = image("Trap Team", "BK7P");
        let swap_force = image("SWAP Force", "ASFP");
        assert_ne!(trap_team.title_id, swap_force.title_id);
        assert!(crate::core::library::is_plain_id(&trap_team.title_id));
        assert_eq!(image("Moved", "BK7P").title_id, trap_team.title_id, "the same disc, wherever it is");

        // Trap Team as an Omoio up to 0.4.0 imported it.
        let kept = Game { title_id: older_id(&trap_team).unwrap(), ..trap_team.clone() };
        let library = [kept.clone()];
        let mut again = trap_team.clone();
        keep_known_id(&mut again, &library);
        assert_eq!(again.title_id, kept.title_id, "imported again, it stays the same game");
        let mut other = swap_force.clone();
        keep_known_id(&mut other, &library);
        assert_eq!(other.title_id, swap_force.title_id, "another game never takes its place");
        // Its drive has another letter now, and the file was given a name of
        // its own: still the game it was, known by its title.
        std::fs::remove_file(&trap_team.path).unwrap();
        let moved = image("Moved", "BK7P");
        let mut found = moved.clone();
        keep_known_id(&mut found, &library);
        assert_eq!(found.title_id, kept.title_id, "a moved image isn't added a second time");
        // Another game in a file of that name isn't it.
        let mut unsure = swap_force.clone();
        keep_known_id(&mut unsure, &library);
        assert_eq!(unsure.title_id, swap_force.title_id);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_image_is_found_on_its_own_or_one_level_down() {
        let dir = scratch("disc");
        std::fs::create_dir_all(dir.join("Unpacked")).unwrap();
        std::fs::write(dir.join("Unpacked").join("Game (Europe).wux"), b"x").unwrap();
        let image = disc_image(&dir).unwrap();
        assert!(image.ends_with("Game (Europe).wux"));
        assert_eq!(disc_image(&image), Some(image.clone()));
        let game = identify_disc(&image);
        assert_eq!(game.title, "Game");
        assert_eq!(game.console, Console::WiiU);

        std::fs::write(dir.join("Second.wud"), b"x").unwrap();
        assert!(disc_image(&dir).is_none(), "two images is not clear");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn folders(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn a_wua_titles_folder_is_named_by_its_id_and_version() {
        assert_eq!(wua_title("0005000010181f00_v1"), Some("0005000010181f00"));
        assert_eq!(wua_title("0005000E10181F00_v80"), Some("0005000E10181F00"));
        assert_eq!(wua_title("0005000010181f00_v0"), Some("0005000010181f00"));
        assert_eq!(wua_title("0005000010181f00_v01"), None, "Cemu allows no leading zero");
        assert_eq!(wua_title("0005000010181f00_v70000"), None, "past a 16-bit version");
        assert_eq!(wua_title("0005000010181f00"), None);
        assert_eq!(wua_title("code"), None);
    }

    #[test]
    fn the_game_in_a_wua_is_its_first_game_whatever_comes_with_it() {
        let game = "0005000010abcd00_v16";
        let with = folders(&["0005000e10abcd00_v80", "0005000c10abcd00_v0", game]);
        assert_eq!(game_in_wua(&with), Ok(game));
        assert_eq!(game_in_wua(&folders(&["notes", "0005000210abcd00_v0"])), Ok("0005000210abcd00_v0"), "a demo");
        assert!(game_in_wua(&folders(&["0005000e10abcd00_v80"])).unwrap_err().contains("update"));
        assert!(game_in_wua(&folders(&["0005000c10abcd00_v0"])).unwrap_err().contains("add-on"));
        assert!(game_in_wua(&folders(&[])).is_err());
    }

    /// A .wua the way Cemu makes one of a game with its update and DLC.
    fn wua_of(at: &Path, with_picture: bool) {
        let update = META.replace("0005000010abcd00", "0005000e10abcd00").replace(">16<", ">80<");
        let picture = tga_file(16, 9);
        let mut files: Vec<(&str, &[u8])> = vec![
            ("0005000e10abcd00_v80/meta/meta.xml", update.as_bytes()),
            ("0005000010abcd00_v16/code/app.xml", b"<app/>"),
            ("0005000010abcd00_v16/meta/meta.xml", META.as_bytes()),
            ("0005000c10abcd00_v0/meta/meta.xml", b"dlc"),
        ];
        if with_picture {
            files.push(("0005000010abcd00_v16/meta/bootTvTex.tga", &picture));
        }
        std::fs::write(at, wua::build::archive(&files)).unwrap();
    }

    #[test]
    fn a_wua_is_imported_as_its_game_picked_or_in_a_folder() {
        use crate::backends::EmulatorBackend;
        let dir = scratch("wua");
        let file = dir.join("Example (EU).wua");
        wua_of(&file, true);

        for picked in [file.clone(), dir.clone()] {
            assert!(Cemu.recognises(&picked));
            let game = Cemu.identify(&picked).unwrap();
            assert_eq!(game.console, Console::WiiU);
            assert_eq!(game.title_id, "0005000010ABCD00", "the game, not its update");
            assert_eq!(game.title, "Example Game & Friends Deluxe");
            assert_eq!(game.version.as_deref(), Some("16"));
            assert_eq!(game.path, file);
            assert_eq!(game.size_bytes, std::fs::metadata(&file).unwrap().len());
        }
        assert_eq!(png_size(&own_picture(&file).unwrap()), (16, 9), "the tile from inside the .wua");

        let nested = scratch("wua-nested");
        std::fs::create_dir_all(nested.join("Unpacked")).unwrap();
        wua_of(&nested.join("Unpacked").join("Example.wua"), false);
        assert!(Cemu.identify(&nested).unwrap().path.ends_with("Example.wua"));
        assert_eq!(own_picture(&nested.join("Unpacked").join("Example.wua")), None, "no picture, so the drawn tile");

        std::fs::write(dir.join("Example (EU).wux"), b"x").unwrap();
        assert!(Cemu.identify(&dir).unwrap().path.ends_with("Example (EU).wua"), "the readable copy wins");
        assert!(refusal(&crate::backends::names_in(&dir), false).is_none(), "and needs no keys");

        std::fs::write(dir.join("broken.wua"), b"not an archive").unwrap();
        assert!(Cemu.identify(&dir.join("broken.wua")).unwrap_err().contains(".wua"));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&nested);
    }

    #[test]
    fn a_wua_inside_an_archive_is_told_once_it_is_out() {
        let names = folders(&["Game/Game.wua", "Game/Game.wux"]);
        let nothing = |_: &str| -> Option<Vec<u8>> { None };
        assert_eq!(identify_packed(&names, &nothing), None, "not by the image's name");
        assert!(refusal(&names, false).is_none());
    }

    /// Checks a real .wua, which is the only thing that proves the reader.
    /// Game files are not committed, so point this at one to run it:
    ///   set OMOIO_WUA=D:\games\some-game.wua
    ///   cargo test real_wua -- --ignored --nocapture
    #[test]
    #[ignore = "needs OMOIO_WUA pointing at a real .wua"]
    fn identifies_a_real_wua() {
        use crate::backends::EmulatorBackend;
        let picked = PathBuf::from(std::env::var("OMOIO_WUA").expect("set OMOIO_WUA"));
        let archive = wua::Archive::open(&picked).unwrap();
        println!("titles: {:?}", archive.folders());
        let game = Cemu.identify(&picked).expect("should identify the .wua");
        println!("game:   {} {} v{}", game.title_id, game.title, game.version.as_deref().unwrap_or("-"));
        let picture = own_picture(&picked).expect("its own picture");
        println!("tile:   {:?}", png_size(&picture));
        assert_eq!(game.title_id.len(), 16);
    }

    #[test]
    fn cemu_is_set_to_english_over_windows_language() {
        assert!(FIRST_SETTINGS.contains(&format!("<language>{ENGLISH}</language>")));
        let system = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<content>\n    <language>0</language>\n</content>\n";
        let text = set_setting(system, &[], "language", ENGLISH);
        assert_eq!(text.matches("<language>").count(), 1, "{text}");
        assert!(text.contains("<language>175</language>"), "{text}");
    }

    #[test]
    fn settings_are_switched_in_place_or_added() {
        let dir = scratch("portal");
        let file = dir.join("settings.xml");

        write_first_settings(&dir).unwrap();
        tune_settings(&file, SKYLANDERS, 28014, &mut Settings::default()).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("<EmulateSkylanderPortal>true</EmulateSkylanderPortal>"), "{text}");
        assert!(text.contains("<api>1</api>"), "the rest is left alone");
        assert!(text.contains("<fullscreen>false</fullscreen>"), "{text}");
        assert!(text.contains("<ShaderCompiling>false</ShaderCompiling>"), "{text}");
        assert!(text.contains("<TVDevice>default</TVDevice>"), "{text}");
        assert!(text.contains("<window_position><x>-30000</x>"), "{text}");
        assert!(text.contains("<TVVolume>100</TVVolume>"), "{text}");
        assert!(text.contains("<y>-30000</y>"), "{text}");
        assert_eq!(text.matches("<language>175</language>").count(), 1, "{text}");

        tune_settings(&file, None, 28014, &mut Settings::default()).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("<EmulateSkylanderPortal>false</EmulateSkylanderPortal>"));
        assert_eq!(text.matches("<EmulatedUsbDevices>").count(), 1, "switched, not added twice");
        assert_eq!(text.matches("<Notification>").count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What Omoio wrote for a Skylanders game before the other toys came,
    /// made by that code from `CEMU_SETTINGS` (4 November 2026).
    const SKYLANDERS_BEFORE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<content>
    <fullscreen_menubar>false</fullscreen_menubar>
    <fullscreen>false</fullscreen>
    <Graphic>
        <api>1</api>
        <Notification>
            <ControllerProfiles>false</ControllerProfiles>
            <ControllerBattery>true</ControllerBattery>
        <ShaderCompiling>false</ShaderCompiling>
<FriendService>false</FriendService>
</Notification>
    </Graphic>
    <Audio>
        <api>0</api>
        <TVDevice>default</TVDevice>
    <TVVolume>100</TVVolume>
</Audio>
<language>175</language>
<EmulatedUsbDevices><EmulateSkylanderPortal>true</EmulateSkylanderPortal></EmulatedUsbDevices>
<SkylandersIPC><enabled>true</enabled><port>28014</port>
</SkylandersIPC>
<window_maximized>false</window_maximized>
<window_position><x>-30000</x><y>-30000</y>
</window_position>
</content>
"#;

    fn devices(text: &str) -> [Option<String>; 3] {
        ["EmulateSkylanderPortal", "EmulateInfinityBase", "EmulateDimensionsToypad"]
            .map(|device| setting(text, &["EmulatedUsbDevices"], device))
    }

    fn tuned(dir: &Path, before: &str, toy: Option<Toy>) -> String {
        let file = dir.join("settings.xml");
        std::fs::write(&file, before).unwrap();
        tune_settings(&file, toy, 28014, &mut Settings::default()).unwrap();
        std::fs::read_to_string(&file).unwrap()
    }

    #[test]
    fn a_skylanders_game_gets_what_it_got_before_and_the_other_toys_left_out() {
        let dir = scratch("skylanders-before");
        let text = tuned(&dir, CEMU_SETTINGS, SKYLANDERS);
        let sound = if cfg!(windows) { "0" } else { CUBEB };
        let before = SKYLANDERS_BEFORE.replace("<api>0</api>", &format!("<api>{sound}</api>"));
        let others = "<EmulateInfinityBase>false</EmulateInfinityBase>\n\
                      <EmulateDimensionsToypad>false</EmulateDimensionsToypad>\n";
        let with_others = format!("</EmulateSkylanderPortal>{others}");
        assert_eq!(text, before.replace("</EmulateSkylanderPortal>", &with_others));
        // Once Cemu has saved its own, with all three in, nothing changes
        // at all.
        let saved = before.replace(
            "<EmulateSkylanderPortal>true</EmulateSkylanderPortal>",
            "<EmulateSkylanderPortal>true</EmulateSkylanderPortal>\
             <EmulateInfinityBase>false</EmulateInfinityBase>\
             <EmulateDimensionsToypad>false</EmulateDimensionsToypad>",
        );
        assert_eq!(tuned(&dir, &saved, SKYLANDERS), saved);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn each_toy_is_plugged_in_for_its_own_games_only() {
        let dir = scratch("toys");
        let server = |text: &str| setting(text, &["SkylandersIPC"], "enabled");
        let (yes, no) = (Some("true".to_string()), Some("false".to_string()));

        let text = tuned(&dir, FIRST_SETTINGS, SKYLANDERS);
        assert_eq!(devices(&text), [yes.clone(), no.clone(), no.clone()], "{text}");
        assert_eq!(server(&text), yes);

        let text = tuned(&dir, FIRST_SETTINGS, Some(Toy::Infinity));
        assert_eq!(devices(&text), [no.clone(), yes.clone(), no.clone()], "{text}");
        assert_eq!(server(&text), yes, "the base's figures go through the server too");
        assert_eq!(setting(&text, &["SkylandersIPC"], "port").as_deref(), Some("28014"));

        let text = tuned(&dir, FIRST_SETTINGS, Some(Toy::ToyPad));
        assert_eq!(devices(&text), [no.clone(), no.clone(), yes.clone()], "{text}");
        assert_eq!(server(&text), yes);

        let text = tuned(&dir, FIRST_SETTINGS, None);
        assert_eq!(devices(&text), [no.clone(), no.clone(), no.clone()], "{text}");
        assert!(!text.contains("SkylandersIPC"), "no server for a game with no toy: {text}");

        // The base left in from a Disney Infinity game, as Cemu saves it,
        // is taken out for the next game, a Skylanders one.
        let saved = CEMU_SETTINGS.replace(
            "</content>",
            "    <EmulatedUsbDevices>\n        <EmulateSkylanderPortal>false</EmulateSkylanderPortal>\n\
             \x20       <EmulateInfinityBase>true</EmulateInfinityBase>\n\
             \x20       <EmulateDimensionsToypad>false</EmulateDimensionsToypad>\n    </EmulatedUsbDevices>\n</content>",
        );
        let text = tuned(&dir, &saved, SKYLANDERS);
        assert_eq!(devices(&text), [yes.clone(), no.clone(), no.clone()], "{text}");
        assert_eq!(text.matches("EmulateInfinityBase>").count(), 2, "switched, not added twice: {text}");
        assert!(text.contains("\n        <EmulateInfinityBase>false</EmulateInfinityBase>\n"), "{text}");
        let text = tuned(&dir, &saved, None);
        assert_eq!(devices(&text), [no.clone(), no.clone(), no], "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_portal_server_is_on_for_a_game_with_a_toy_only() {
        let dir = scratch("portal-server");
        let file = dir.join("settings.xml");
        let server = |text: &str| {
            (
                setting(text, &["SkylandersIPC"], "enabled"),
                setting(text, &["SkylandersIPC"], "port"),
            )
        };

        // Another game first: a file that never had the element stays so.
        write_first_settings(&dir).unwrap();
        tune_settings(&file, None, 28014, &mut Settings::default()).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains("SkylandersIPC"), "{text}");

        tune_settings(&file, SKYLANDERS, 28014, &mut Settings::default()).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(
            text.contains("<SkylandersIPC><enabled>true</enabled><port>28014</port>\n</SkylandersIPC>\n</content>"),
            "inside <content>, where Cemu's settings are: {text}"
        );

        // Another port, when another program has Omoio's.
        tune_settings(&file, SKYLANDERS, 51234, &mut Settings::default()).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(server(&text), (Some("true".to_string()), Some("51234".to_string())));
        assert_eq!(text.matches("<SkylandersIPC>").count(), 1, "replaced, not added twice: {text}");
        assert_eq!(text.matches("<port>").count(), 1, "{text}");

        tune_settings(&file, None, 28014, &mut Settings::default()).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(server(&text), (Some("false".to_string()), Some("28014".to_string())));
        assert_eq!(text.matches("<SkylandersIPC>").count(), 1, "{text}");

        // On again for a Disney Infinity game.
        tune_settings(&file, Some(Toy::Infinity), 28014, &mut Settings::default()).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(server(&text), (Some("true".to_string()), Some("28014".to_string())));
        assert_eq!(text.matches("<SkylandersIPC>").count(), 1, "{text}");

        // As Cemu saves it, with its own layout, and the element written
        // over again.
        let saved = CEMU_SETTINGS.replace(
            "</content>",
            "    <SkylandersIPC>\n        <enabled>false</enabled>\n        <port>28014</port>\n    </SkylandersIPC>\n</content>",
        );
        std::fs::write(&file, &saved).unwrap();
        tune_settings(&file, SKYLANDERS, 28014, &mut Settings::default()).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(server(&text), (Some("true".to_string()), Some("28014".to_string())));
        assert!(text.contains("<SkylandersIPC>\n        <enabled>true</enabled>\n        <port>28014</port>"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The shape Cemu 2.6 writes, cut down.
    const CEMU_SETTINGS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<content>\n\
        \x20   <fullscreen_menubar>false</fullscreen_menubar>\n\
        \x20   <fullscreen>true</fullscreen>\n\
        \x20   <Graphic>\n        <api>1</api>\n        <Notification>\n\
        \x20           <ControllerProfiles>true</ControllerProfiles>\n\
        \x20           <ControllerBattery>true</ControllerBattery>\n\
        \x20       </Notification>\n    </Graphic>\n\
        \x20   <Audio>\n        <api>0</api>\n        <TVDevice></TVDevice>\n    </Audio>\n</content>\n";

    #[test]
    fn only_the_named_setting_changes() {
        let text = set_setting(CEMU_SETTINGS, &[], "fullscreen", "false");
        assert!(text.contains("<fullscreen_menubar>false</fullscreen_menubar>"));
        assert!(text.contains("<fullscreen>false</fullscreen>"));
        let text = set_setting(&text, &["Graphic", "Notification"], "ControllerProfiles", "false");
        assert!(text.contains("<ControllerProfiles>false</ControllerProfiles>"));
        assert!(text.contains("<ControllerBattery>true</ControllerBattery>"), "battery warnings stay");
        assert_eq!(setting(&text, &["Audio"], "api").as_deref(), Some("0"), "the sound api, not the graphics one");
        assert_eq!(setting(&text, &["Audio"], "TVDevice").as_deref(), Some(""));
    }

    #[test]
    fn a_sound_device_the_user_chose_is_kept() {
        let dir = scratch("sound");
        let file = dir.join("settings.xml");
        let chosen = CEMU_SETTINGS.replace(
            "<TVDevice></TVDevice>",
            "<TVDevice>{0.0.0.00000000}.{abc}</TVDevice><TVVolume>55</TVVolume>",
        );
        std::fs::write(&file, &chosen).unwrap();
        tune_settings(&file, SKYLANDERS, 28014, &mut Settings::default()).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("<TVDevice>{0.0.0.00000000}.{abc}</TVDevice>"), "{text}");
        assert!(text.contains("<TVVolume>55</TVVolume>"), "a volume someone chose stays: {text}");

        std::fs::write(&file, CEMU_SETTINGS).unwrap();
        tune_settings(&file, SKYLANDERS, 28014, &mut Settings::default()).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("<TVDevice>default</TVDevice>"), "an empty one is filled in");
        let sound = if cfg!(windows) { "0" } else { CUBEB };
        assert_eq!(setting(&text, &["Audio"], "api").as_deref(), Some(sound), "one this system has");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A settings.xml as the faster Cemu left it, cut down (home-c1, 27
    /// December 2026).
    const FROM_MAIN: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<content>\n    <console_language>1</console_language>\n\
        \x20   <Graphic>\n        <api>1</api>\n    </Graphic>\n\
        \x20   <Audio>\n        <api>0</api>\n        <TVVolume>100</TVVolume>\n        <PadVolume>0</PadVolume>\n\
        \x20       <InputVolume>20</InputVolume>\n        <PortalVolume>20</PortalVolume>\n        <TVDevice>default</TVDevice>\n\
        \x20       <PortalDevice></PortalDevice>\n    </Audio>\n    <language>177</language>\n</content>\n";

    #[test]
    fn the_portals_own_speaker_follows_the_tv_until_it_has_a_device() {
        let dir = scratch("from-main");
        let file = dir.join("settings.xml");
        let fitted = |before: &str| {
            std::fs::write(&file, before).unwrap();
            fit_to_main(&file).unwrap();
            std::fs::read_to_string(&file).unwrap()
        };
        let volume = |text: &str| setting(text, &["Audio"], "PortalVolume").unwrap();
        assert_eq!(volume(&fitted(FROM_MAIN)), "100");
        let muted = FROM_MAIN.replace("<TVVolume>100<", "<TVVolume>0<");
        assert_eq!(volume(&fitted(&muted)), "0", "silent with the TV");
        assert_eq!(volume(&fitted(&fitted(&muted).replace("<TVVolume>0<", "<TVVolume>70<"))), "70", "and heard with it again");

        let own = FROM_MAIN.replace("<PortalDevice><", "<PortalDevice>{abc}<");
        assert_eq!(volume(&fitted(&own)), "100", "only its starting value is raised");
        assert_eq!(volume(&fitted(&own.replace("<PortalVolume>20<", "<PortalVolume>35<"))), "35", "one someone set stays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cemu_from_the_main_branch_is_in_english_and_so_is_the_one_gone_back_to() {
        assert_eq!([Some("2.6"), Some(release::OMOIO.version()), None].map(english), [ENGLISH; 3]);
        assert_eq!([release::FASTER, release::NEXT].map(|build| english(Some(build.version()))), [ENGLISH_FROM_MAIN; 2]);
        let dir = scratch("to-main-and-back");
        let file = dir.join("settings.xml");
        let usual = tuned(&dir, CEMU_SETTINGS, SKYLANDERS);
        fit_to_main(&file).unwrap();
        let faster = std::fs::read_to_string(&file).unwrap();
        assert!(faster.contains("<language>177</language>"), "{faster}");
        assert!(faster.contains("<TVVolume>100</TVVolume>") && faster.contains("<EmulateSkylanderPortal>true"), "{faster}");

        // v2.6-4 leaves the one setting it doesn't know unread.
        let back = tuned(&dir, &faster, SKYLANDERS);
        assert_eq!(back.replace("<PortalVolume>100</PortalVolume>\n", ""), usual, "as it was before");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// From the zips Cemu comes in on Windows. On Linux only `app` is changed
    /// (linux/appimage.rs).
    #[test]
    #[cfg(windows)]
    fn going_to_the_faster_cemu_and_back_leaves_everything_in_portable() {
        use std::io::Write;
        let dir = scratch("switch-and-back");
        let zipped = |version: &str, exe: &str| {
            let path = dir.join(format!("cemu-{version}.zip"));
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            for (name, text) in [("Cemu.exe", exe), ("resources/de/cemu.mo", exe), ("portable/settings.xml", "theirs")] {
                zip.start_file(format!("Cemu_{version}/{name}"), zip::write::SimpleFileOptions::default()).unwrap();
                zip.write_all(text.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
            path
        };
        let (usual, faster) = (zipped("2.6-4", "usual"), zipped("2.6-6", "faster"));
        let cemu = dir.join("cemu");
        let kept = [
            ("portable/settings.xml", "mine"),
            ("portable/keys.txt", "keys"),
            ("portable/controllerProfiles/My pad.xml", "profile"),
            ("portable/gameProfiles/0005000010140400.ini", "game"),
            ("portable/mlc01/usr/save/00050000/10140400/user/80000001/save.dat", "save"),
        ];
        unpack(&usual, &cemu).unwrap();
        for (name, text) in kept {
            std::fs::create_dir_all(cemu.join(name).parent().unwrap()).unwrap();
            std::fs::write(cemu.join(name), text).unwrap();
        }
        for (zip, exe) in [(&faster, "faster"), (&usual, "usual")] {
            unpack(zip, &cemu).unwrap();
            for name in ["Cemu.exe", "resources/de/cemu.mo"] {
                assert_eq!(std::fs::read_to_string(cemu.join(name)).unwrap(), exe, "{name}");
            }
            for (name, text) in kept {
                assert_eq!(std::fs::read_to_string(cemu.join(name)).unwrap(), text, "{name} with {exe}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn picked(language: &str) -> Settings {
        Settings { game_language: Some(language.to_string()), ..Settings::default() }
    }

    fn tuned_with(dir: &Path, before: &str, toy: Option<Toy>, omoio: &mut Settings) -> String {
        let file = dir.join("settings.xml");
        std::fs::write(&file, before).unwrap();
        tune_settings(&file, toy, 28014, omoio).unwrap();
        std::fs::read_to_string(&file).unwrap()
    }

    fn console_language(text: &str) -> Option<String> {
        setting(text, &[], "console_language")
    }

    /// `CEMU_SETTINGS` with the console language Cemu writes on every save,
    /// where it writes it, among the settings straight inside `<content>`.
    fn saved_in(language: &str) -> String {
        CEMU_SETTINGS.replace(
            "    <fullscreen>true</fullscreen>\n",
            &format!("    <fullscreen>true</fullscreen>\n    <console_language>{language}</console_language>\n"),
        )
    }

    #[test]
    fn a_picked_language_is_set_inside_content() {
        let dir = scratch("language-first");
        let mut omoio = picked("de");
        let text = tuned_with(&dir, FIRST_SETTINGS, SKYLANDERS, &mut omoio);
        assert_eq!(console_language(&text).as_deref(), Some("3"), "{text}");
        assert!(
            text.contains("</Graphic>\n<console_language>3</console_language>\n"),
            "straight inside <content>: {text}"
        );
        assert_eq!(setting(&text, &["Graphic"], "console_language"), None, "{text}");
        assert_eq!(text.matches("<language>175</language>").count(), 1, "the interface stays English: {text}");
        assert_eq!(devices(&text)[0].as_deref(), Some("true"), "the portal as before: {text}");
        assert_eq!(setting(&text, &["SkylandersIPC"], "port").as_deref(), Some("28014"));
        assert_eq!(omoio.language_kept["cemu"], "1", "a file without one is on Cemu's default, English");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_picked_language_replaces_the_one_cemu_saved() {
        let dir = scratch("language-saved");
        let mut omoio = picked("de");
        let text = tuned_with(&dir, &saved_in("1"), None, &mut omoio);
        assert_eq!(console_language(&text).as_deref(), Some("3"), "{text}");
        assert_eq!(text.matches("<console_language>").count(), 1, "replaced, not added twice: {text}");
        assert!(text.contains("\n    <console_language>3</console_language>\n"), "where Cemu had it: {text}");
        assert_eq!(text.matches("<language>").count(), 1, "{text}");
        assert_eq!(omoio.language_kept["cemu"], "1");

        // Another language later: what is kept is still what Cemu had first.
        omoio.game_language = Some("fr".to_string());
        let text = tuned_with(&dir, &text, None, &mut omoio);
        assert_eq!(console_language(&text).as_deref(), Some("2"), "{text}");
        assert_eq!(omoio.language_kept["cemu"], "1");

        // Cemu has no Danish, so its games start in English.
        let mut omoio = picked("da");
        let text = tuned_with(&dir, &saved_in("3"), None, &mut omoio);
        assert_eq!(console_language(&text).as_deref(), Some("1"), "{text}");
        assert_eq!(omoio.language_kept["cemu"], "3");

        // A language Cemu is on already changes nothing, so nothing is kept.
        let mut omoio = picked("ja");
        let text = tuned_with(&dir, &saved_in("0"), None, &mut omoio);
        assert_eq!(console_language(&text).as_deref(), Some("0"));
        assert!(omoio.language_kept.is_empty(), "{:?}", omoio.language_kept);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_default_leaves_cemus_own_language_alone() {
        let dir = scratch("language-default");
        let mut omoio = Settings::default();
        // One set in Omoio's Cemu by hand.
        let text = tuned_with(&dir, &saved_in("4"), None, &mut omoio);
        assert_eq!(console_language(&text).as_deref(), Some("4"), "{text}");
        assert_eq!(text.matches("<console_language>").count(), 1);
        let text = tuned_with(&dir, FIRST_SETTINGS, SKYLANDERS, &mut omoio);
        assert!(!text.contains("console_language"), "none is added: {text}");
        assert!(omoio.language_kept.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_language_cemu_had_is_put_back_once_on_the_default() {
        let dir = scratch("language-back");
        let mut omoio = Settings::default();
        omoio.language_kept.insert("cemu".to_string(), "1".to_string());
        omoio.language_kept.insert("rpcs3".to_string(), "English (UK)".to_string());
        let text = tuned_with(&dir, &saved_in("3"), None, &mut omoio);
        assert_eq!(console_language(&text).as_deref(), Some("1"), "{text}");
        assert_eq!(text.matches("<console_language>").count(), 1, "{text}");
        assert!(!omoio.language_kept.contains_key("cemu"), "forgotten once it is back");
        assert_eq!(omoio.language_kept["rpcs3"], "English (UK)", "RPCS3's is left to RPCS3");

        // From then on Cemu's own is left alone, as before any was picked.
        let text = tuned_with(&dir, &saved_in("4"), None, &mut omoio);
        assert_eq!(console_language(&text).as_deref(), Some("4"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    const SKYLANDERS: Option<Toy> = Some(Toy::Skylanders);

    fn wii_u_game(title_id: &str, title: &str) -> Game {
        Game {
            console: Console::WiiU,
            title_id: title_id.to_string(),
            title: title.to_string(),
            version: None,
            update_version: None,
            path: PathBuf::new(),
            size_bytes: 0,
        }
    }

    #[test]
    fn each_game_is_played_with_its_own_toy() {
        assert_eq!(toy(&wii_u_game("0005000010139200", "Skylanders SWAP Force")), SKYLANDERS);
        assert_eq!(toy(&wii_u_game("00050000101F4D00", "Skylanders Imaginators")), SKYLANDERS);
        // A disc image, whose id is made from its file's name.
        assert_eq!(toy(&wii_u_game(&disc_id("Skylanders Trap Team.wud"), "Skylanders Trap Team")), SKYLANDERS);
        assert_eq!(toy(&wii_u_game("000500001010EC00", "Mario Kart 8")), None);
        // The Wii U's base and Toy Pad menus are left out of this release
        // (Bertram, 4 November 2026), so these start as they did in 0.3.4,
        // with no toy, though each is known for the game it is. The Japanese
        // 3.0's meta.xml names it in Japanese, and LEGO Dimensions, US and
        // Europe, is named as WiiUBrew's title database names it (read 4
        // November 2026).
        let left_out = [
            ("00050000101AC900", "Disney Infinity 3.0 Edition", Toy::Infinity),
            ("00050000101DDC00", "ディズニーインフィニティ3.0", Toy::Infinity),
            ("0005000010194200", "LEGO® Dimensions™", Toy::ToyPad),
            ("0005000010195D00", "LEGO® DIMENSIONS™", Toy::ToyPad),
        ];
        for (title_id, title, known) in left_out {
            assert_eq!(crate::core::toys::toy_of(Console::WiiU, title_id, title), Some(known), "{title}");
            assert_eq!(toy(&wii_u_game(title_id, title)), None, "{title}");
        }
    }

    #[test]
    fn the_toy_calls_never_reach_the_portal() {
        use crate::backends::EmulatorBackend;
        let refused = Err(super::super::NO_TOY.to_string());
        let figure = ToyFigure { name: "Spyro".into(), number: 1, series: None };
        let file = Path::new("C:\\Figures\\Spyro.sky");
        assert_eq!(Cemu.toy_places(0, Toy::Skylanders), refused);
        assert_eq!(Cemu.toy_load(0, Toy::Skylanders, 0, file), refused);
        assert_eq!(Cemu.toy_remove(0, Toy::Skylanders, 0), refused);
        assert_eq!(Cemu.toy_create(0, Toy::Skylanders, 0, &figure, file), refused);
    }

    #[test]
    fn first_settings_ask_for_vulkan_and_are_written_once() {
        let dir = scratch("settings");
        write_first_settings(&dir).unwrap();
        let text = std::fs::read_to_string(dir.join("settings.xml")).unwrap();
        assert!(text.contains("<Graphic>") && text.contains("<api>1</api>"), "{text}");
        assert!(text.contains("<check_update>false</check_update>"), "Omoio does the updating");

        std::fs::write(dir.join("settings.xml"), "mine").unwrap();
        write_first_settings(&dir).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("settings.xml")).unwrap(), "mine");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn unpacking_again_replaces_the_program_and_leaves_portable() {
        use std::io::Write;
        let root = std::env::temp_dir().join(format!("omoio-cemu-again-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let cemu = root.join("cemu");
        let save = cemu.join("portable/mlc01/usr/save/00050000/10181f00/user/80000001");
        std::fs::create_dir_all(&save).unwrap();
        std::fs::write(save.join("save.dat"), "level 20").unwrap();
        std::fs::write(cemu.join("portable/keys.txt"), "mine").unwrap();
        std::fs::write(cemu.join("Cemu.exe"), "broken").unwrap();
        let zip_path = root.join("new.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        for (name, text) in [
            ("Cemu_2.6/Cemu.exe", "new"),
            ("Cemu_2.6/portable/keys.txt", "theirs"),
            ("Cemu_2.6/Portable/mlc01/usr/save/00050000/10181f00/user/80000001/save.dat", "empty"),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();

        unpack(&zip_path, &cemu).unwrap();

        assert_eq!(std::fs::read_to_string(cemu.join("Cemu.exe")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(cemu.join("portable/keys.txt")).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(save.join("save.dat")).unwrap(), "level 20");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn the_release_folder_is_dropped_when_unpacking() {
        assert_eq!(without_top_folder(Path::new("Cemu_2.6/Cemu.exe")), Some(PathBuf::from("Cemu.exe")));
        assert_eq!(
            without_top_folder(Path::new("Cemu_2.6/resources/de/cemu.mo")),
            Some(PathBuf::from("resources/de/cemu.mo"))
        );
        assert_eq!(without_top_folder(Path::new("Cemu_2.6")), None);
    }
}
