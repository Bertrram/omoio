pub mod account;
pub mod compat;
pub mod controllers;
mod dimensions;
pub mod firmware;
pub mod firmware_downloads;
pub mod fixes;
mod fps;
pub mod game_config;
mod image_copy;
pub use image_copy::{encrypted as image_encrypted, ENCRYPTED as ENCRYPTED_IMAGE};
pub mod graphics;
mod infinity;
pub mod keyboard;
pub mod launch;
pub mod overlay;
pub mod packages;
pub mod patches;
pub mod portal;
pub mod portal_ipc;
pub(crate) mod old;
mod previous;
pub mod saves;
mod trophies;
pub mod updates;

#[cfg(windows)]
use super::not_unpacked_7z;
#[cfg(target_os = "linux")]
use super::not_unpacked;
use super::{not_written, Temporary};
use crate::core::library::is_plain_id;
use crate::core::types::Progress;
use crate::net::{answer, or_cancelled, stopped};
use crate::prepared_graphics::{folders_named, Prepared};
use futures_util::StreamExt;
use serde::Deserialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;

#[cfg(windows)]
const RELEASES_API: &str = "https://api.github.com/repos/RPCS3/rpcs3-binaries-win/releases/latest";
#[cfg(target_os = "linux")]
const RELEASES_API: &str = "https://api.github.com/repos/RPCS3/rpcs3-binaries-linux/releases/latest";
/// What RPCS3 itself asks for a newer build (rpcs3qt/update_manager.cpp,
/// line 116, RPCS3/rpcs3 master, read 24 December 2026), from a build of no
/// known commit. It names the newest one all the same, with a `return_code`
/// of -1 for the commit it doesn't know.
#[cfg(windows)]
const UPDATE_API: &str =
    "https://update.rpcs3.net/?api=v3&c=00000000&os_type=windows&os_arch=x64&os_version=10.0.0";
#[cfg(target_os = "linux")]
const UPDATE_API: &str =
    "https://update.rpcs3.net/?api=v3&c=00000000&os_type=linux&os_arch=x64&os_version=10.0.0";

/// What this system's build ends in, and where RPCS3's answer names it.
#[cfg(windows)]
const BUILD_ENDS: &str = "_win64_msvc.7z";
#[cfg(target_os = "linux")]
const BUILD_ENDS: &str = "_linux64.AppImage";
#[cfg(windows)]
const ANSWERS_BUILD: &str = "/latest_build/windows";
#[cfg(target_os = "linux")]
const ANSWERS_BUILD: &str = "/latest_build/linux";
const USER_AGENT: &str = "Omoio";

#[derive(Deserialize)]
struct Release {
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

/// RPCS3's newest build for this system: its archive's name, where that is and
/// the SHA-256 its makers published for it.
#[derive(Debug, PartialEq)]
struct Build {
    archive: String,
    url: String,
    sha256: String,
}

impl Build {
    /// Only one from RPCS3's own releases, as RPCS3's updater takes them
    /// (update_manager.cpp, line 249).
    fn new(url: &str, sha256: &str) -> Option<Build> {
        let archive = url.strip_prefix("https://github.com/RPCS3/rpcs3")?.rsplit(['/', '\\']).next()?;
        version_from_archive(archive)?;
        Some(Build { archive: archive.to_string(), url: url.to_string(), sha256: sha256.to_lowercase() })
    }

    fn from_github(text: &str) -> Option<Build> {
        let release: Release = serde_json::from_str(text).ok()?;
        release.assets.iter().find_map(|asset| {
            Build::new(&asset.browser_download_url, asset.digest.as_deref()?.strip_prefix("sha256:")?)
        })
    }

    fn from_rpcs3(text: &str) -> Option<Build> {
        let answer: serde_json::Value = serde_json::from_str(text).ok()?;
        let build = answer.pointer(ANSWERS_BUILD)?;
        Build::new(build.get("download")?.as_str()?, build.get("checksum")?.as_str()?)
    }
}

// RPCS3 ships as a portable folder, not an installer - extracting the
// archive here is the whole install.
/// Omoio's folder for RPCS3, which on Windows holds the program and all its
/// data together.
fn root_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let local_data = app.path().local_data_dir().map_err(|e| e.to_string())?;
    Ok(local_data.join("Omoio").join("rpcs3"))
}

/// Where RPCS3 keeps its settings, firmware, saves, caches and log. On Linux
/// it is `rpcs3` inside Omoio's folder for it, which is named to RPCS3 as
/// both `XDG_CONFIG_HOME` and `XDG_CACHE_HOME` (`command`), so it finds its
/// config folder and cache folder there (`fs::get_config_dir` and
/// `get_cache_dir`, Utilities/File.cpp, RPCS3/rpcs3 127867b). The program
/// lies beside it, in `app`.
pub fn install_dir(app: &AppHandle) -> Result<PathBuf, String> {
    data_in(&root_dir(app)?)
}

fn data_in(root: &Path) -> Result<PathBuf, String> {
    Ok(if cfg!(windows) { root.to_path_buf() } else { root.join("rpcs3") })
}

/// Where RPCS3 keeps config.yml and the settings beside it, in its data
/// folder `install`: `config` on Windows, and the folder itself on Linux,
/// where `get_config_dir` has no `config` of its own.
pub(super) fn config_dir(install: &Path) -> PathBuf {
    if cfg!(windows) {
        install.join("config")
    } else {
        install.to_path_buf()
    }
}

/// RPCS3's log: `log\RPCS3.log` on Windows, and on Linux in the cache
/// folder, which is its data folder (`fs::get_log_dir`).
pub(super) fn log_path(install: &Path) -> PathBuf {
    if cfg!(windows) {
        install.join("log").join("RPCS3.log")
    } else {
        install.join("RPCS3.log")
    }
}

/// Every `shaders_cache` in the game's cache, which is what RPCS3's own
/// Remove Shader Cache removes (`remove_shader_cache`,
/// rpcs3qt/game_list_actions.cpp lines 1240 to 1288, RPCS3/rpcs3 c365ea7).
/// The `ppu-` folders beside them are the game's own program made ready,
/// which takes minutes, and stay.
fn prepared_graphics(install: &Path, title_id: &str) -> Prepared {
    if !is_plain_id(title_id) {
        return Prepared::default();
    }
    let folder = install.join("cache");
    Prepared { parts: folders_named(&folder.join(title_id), "shaders_cache"), folder }
}

fn exe_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(program(&root_dir(app)?))
}

/// Where the program of the RPCS3 in `root` is.
fn program(root: &Path) -> PathBuf {
    if cfg!(windows) {
        root.join("rpcs3.exe")
    } else {
        // The process that runs: AppRun hands over to it (appimage.rs).
        root.join("app").join("usr").join("bin").join("rpcs3")
    }
}

/// The version `rpcs3.exe --version` last gave, with the size and time of the
/// file that gave it. Asking means starting RPCS3, which holds its files open
/// while it runs, and an update that met one of those files part way through
/// stopped half done (2 October 2026). So RPCS3 is asked again only when its
/// program has changed, and never while an update is replacing it.
static KNOWN: Mutex<Option<(u64, SystemTime, String)>> = Mutex::new(None);

/// Set while `install` replaces RPCS3's files.
static INSTALLING: AtomicBool = AtomicBool::new(false);

/// Clears `INSTALLING` however `install` ends, an error included.
struct Installing;

impl Drop for Installing {
    fn drop(&mut self) {
        INSTALLING.store(false, Ordering::Relaxed);
    }
}

pub fn detect_version(app: &AppHandle) -> Option<String> {
    let exe = exe_path(app).ok()?;
    let meta = std::fs::metadata(&exe).ok()?;
    let stamp = (meta.len(), meta.modified().ok()?);
    // Held while RPCS3 answers, so screens asking at once start it once.
    let mut known = KNOWN.lock().unwrap();
    let installing = INSTALLING.load(Ordering::Relaxed);
    if let Some((len, time, version)) = known.as_ref() {
        // One that wouldn't say says it in its log once it runs.
        let in_its_log = version == UNKNOWN_VERSION && !installing && running(&exe);
        if installing || ((*len, *time) == stamp && !in_its_log) {
            return Some(version.clone());
        }
    }
    if installing {
        return None;
    }
    // Without the runtime RPCS3 can't start, and each try would put up
    // Windows' "was not found" box. Installing it again puts the runtime in
    // first.
    if !crate::vc_runtime::present() {
        return None;
    }
    let kept = exe.with_file_name("omoio-version.txt");
    let version = if let Some(version) = kept_version(&kept, stamp) {
        version
    } else if running(&exe) {
        let log = super::first_bytes(&log_path(&install_dir(app).ok()?), 1024);
        log.and_then(|log| log_version(&String::from_utf8_lossy(&log))).unwrap_or_else(|| UNKNOWN_VERSION.to_string())
    } else {
        read_version(&exe, VERSION_LIMIT)?
    };
    if version != UNKNOWN_VERSION {
        keep_version(&kept, stamp, &version);
    }
    *known = Some((stamp.0, stamp.1, version.clone()));
    Some(version)
}

/// What an RPCS3 that is there but didn't say its version in time is at. It
/// is no version, so it is never taken for a missing RPCS3 or an older one.
pub const UNKNOWN_VERSION: &str = "Unknown version";

/// The version kept in `file` for the program with this size and time, so a
/// slow start of Windows doesn't have to wait for RPCS3 to say it again.
fn kept_version(file: &Path, stamp: (u64, SystemTime)) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    text.strip_prefix(&stamp_text(stamp)?).filter(|version| !version.is_empty()).map(str::to_string)
}

fn keep_version(file: &Path, stamp: (u64, SystemTime), version: &str) {
    if kept_version(file, stamp).as_deref() != Some(version) {
        if let Some(stamp) = stamp_text(stamp) {
            let _ = crate::core::files::replace(file, format!("{stamp}{version}"));
        }
    }
}

fn stamp_text((len, time): (u64, SystemTime)) -> Option<String> {
    Some(format!("{len} {} ", time.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_nanos()))
}

/// Whether Omoio's RPCS3 is running. It allows one copy of itself at a
/// time: a second, even one asked only for `--version`, puts up a "Fatal
/// Error" window over the game and waits there until someone presses OK, and
/// whatever started it waits with it.
fn running(exe: &Path) -> bool {
    super::processes::running(exe)
}

/// For anything that starts RPCS3 to do one job and waits for it, such as
/// installing firmware or a package.
pub fn refuse_while_running(app: &AppHandle) -> Result<(), String> {
    if running(&exe_path(app)?) {
        return Err("Close the game first. RPCS3 can only do one thing at a time.".to_string());
    }
    Ok(())
}

/// The version a running RPCS3 gives on its log's first line, "RPCS3
/// v0.0.43-20240-5f8dd1de Alpha | master", in the form `--version` gives it.
/// The log is rewritten at every start, so it is the running copy's.
fn log_version(log: &str) -> Option<String> {
    let first = log.trim_start_matches('\u{feff}').lines().next()?;
    let mut words = first.split_whitespace();
    (words.next()? == "RPCS3").then_some(())?;
    words.next()?.strip_prefix('v').map(str::to_string)
}

pub fn open_in_explorer(folder: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(folder)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        show_folder(folder)
    }
}

/// Opens `folder` in the desktop's file manager: `xdg-open`, or else the
/// file manager's own D-Bus service, which also works where no program is
/// set for folders.
#[cfg(target_os = "linux")]
fn show_folder(folder: &Path) -> Result<(), String> {
    let opened = crate::spawn::command("xdg-open").arg(folder).status().is_ok_and(|ended| ended.success());
    let shown = opened || {
        let address = format!("['{}']", folder_address(folder));
        crate::spawn::command("gdbus")
            .args(["call", "--session", "--dest", "org.freedesktop.FileManager1"])
            .args(["--object-path", "/org/freedesktop/FileManager1"])
            .args(["--method", "org.freedesktop.FileManager1.ShowFolders", &address, ""])
            .status()
            .is_ok_and(|ended| ended.success())
    };
    shown.then_some(()).ok_or_else(|| "Couldn't open that folder in your file manager.".to_string())
}

/// `folder` as a `file://` address, with all but plain letters, digits and
/// `/-_.~` written as `%xx`, so a space or quote in a name can't break the
/// call.
#[cfg(target_os = "linux")]
fn folder_address(folder: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut address = "file://".to_string();
    for &byte in folder.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
            address.push(byte as char);
        } else {
            address.push_str(&format!("%{byte:02X}"));
        }
    }
    address
}

// RPCS3 is a console-less GUI binary; without this flag every call to it
// flashes a console window over whatever the user is looking at.
fn command(exe: &Path) -> std::process::Command {
    // On Linux, Omoio's folder for RPCS3 is the one that holds `app`.
    let root = exe.ancestors().find(|dir| dir.file_name().is_some_and(|name| name == "app")).and_then(Path::parent);
    crate::spawn::emulator(exe, root)
}

// Asking the binary itself rather than trusting whatever we last installed:
// the installed build's actual behaviour is what counts.
fn read_version(exe: &Path, limit: Duration) -> Option<String> {
    version_said(said_within(command(exe).arg("--version"), limit))
}

fn version_said(said: std::io::Result<String>) -> Option<String> {
    match said {
        // "RPCS3 0.0.42-19884-3ef20ebb Alpha" -> "0.0.42-19884-3ef20ebb". On
        // Linux it first says where it found itself.
        Ok(text) => text
            .lines()
            .find_map(|line| line.strip_prefix("RPCS3 ")?.split_whitespace().next().map(str::to_string)),
        Err(why) => (why.kind() == std::io::ErrorKind::TimedOut).then(|| UNKNOWN_VERSION.to_string()),
    }
}

/// `read_version` for an RPCS3 only now put in place, which has to show that
/// it starts.
fn new_version(exe: &Path) -> Option<String> {
    read_version(exe, NEW_VERSION_LIMIT).filter(|version| version != UNKNOWN_VERSION)
}

/// How long RPCS3 gets to say its version. Screens and a game asked for wait
/// on it, and one stuck on a message of its own would never end. One only
/// now unpacked may have a virus scanner go through it first.
pub const VERSION_LIMIT: Duration = Duration::from_secs(20);
const NEW_VERSION_LIMIT: Duration = Duration::from_secs(120);

/// What a program prints, a line or two, once it has ended by itself. One
/// that hasn't within `limit` is ended, and has timed out.
fn said_within(program: &mut std::process::Command, limit: Duration) -> std::io::Result<String> {
    use std::process::Stdio;
    let mut running = program.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let until = Instant::now() + limit;
    while running.try_wait()?.is_none() {
        if Instant::now() >= until {
            let _ = running.kill();
            let _ = running.wait();
            crate::omoio_log::line("RPCS3: didn't say its version in time, so it was ended");
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut said = Vec::new();
    if let Some(mut out) = running.stdout.take() {
        out.read_to_end(&mut said)?;
    }
    Ok(String::from_utf8_lossy(&said).into_owned())
}

#[cfg(windows)]
const NO_BUILD: &str = "The newest RPCS3 release has no Windows build yet. Try again in a while.";
#[cfg(target_os = "linux")]
const NO_BUILD: &str = "The newest RPCS3 release has no Linux build yet. Try again in a while.";

async fn asked(client: &reqwest::Client, host: &str, url: &str) -> Result<String, String> {
    let answered = answer(host, "RPCS3", client.get(url).header("User-Agent", USER_AGENT)).await?;
    answered.text().await.map_err(|why| stopped("RPCS3", why))
}

/// The newest build, from GitHub or else from RPCS3's own updates. GitHub
/// answers an address sixty times an hour, and everyone on a VPN shares one,
/// so there it may answer nobody. The download itself has no such limit.
async fn latest_build(client: &reqwest::Client, github: &str, rpcs3: &str) -> Result<Build, String> {
    let from_github = asked(client, "GitHub", github).await;
    let why = match from_github.map(|text| Build::from_github(&text)) {
        Ok(Some(build)) => return Ok(build),
        Ok(None) => NO_BUILD.to_string(),
        Err(why) => why,
    };
    crate::omoio_log::line("RPCS3: GitHub named no build, so RPCS3's own update service is asked");
    let own = asked(client, "RPCS3's update service", rpcs3).await;
    own.ok().and_then(|text| Build::from_rpcs3(&text)).ok_or(why)
}

/// The version a build's archive carries in its name, in the form
/// `--version` prints: `rpcs3-v0.0.42-19985-6ba56a52_win64_msvc.7z` is
/// `0.0.42-19985-6ba56a52`.
fn version_from_archive(name: &str) -> Option<&str> {
    name.strip_prefix("rpcs3-v")?.strip_suffix(BUILD_ENDS)
}

pub async fn newest_version() -> Result<String, String> {
    let build = latest_build(&crate::net::client(), RELEASES_API, UPDATE_API).await?;
    version_from_archive(&build.archive).map(str::to_string).ok_or_else(|| NO_BUILD.to_string())
}

pub async fn install(app: AppHandle, cancel: Arc<AtomicBool>) -> Result<String, String> {
    let client = crate::net::client();

    emit(&app, "checking", 0, 0);
    let build = or_cancelled(&cancel, latest_build(&client, RELEASES_API, UPDATE_API)).await.ok_or("cancelled")??;

    // Asked before the download, since RPCS3 is started once it is unpacked.
    if !crate::vc_runtime::present() {
        emit(&app, "runtime", 0, 0);
        crate::vc_runtime::ensure(&cancel, |done, total| emit(&app, "runtime", done, total)).await?;
        // What goes wrong from here on isn't the runtime's.
        emit(&app, "downloading", 0, 0);
    }

    let dest_dir = root_dir(&app)?;
    std::fs::create_dir_all(data_in(&dest_dir)?).map_err(|e| not_written("RPCS3", &e))?;
    remove_old_archives(&dest_dir);
    let archive_path = dest_dir.join(&build.archive);
    let _archive_path = Temporary(archive_path.clone());

    download(&client, &build.url, &archive_path, &app, &cancel).await?;
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".to_string());
    }

    emit(&app, "verifying", 0, 1);
    let actual = crate::core::files::sha256_hex(&archive_path).map_err(|e| not_written("RPCS3", &e))?;
    if actual != build.sha256 {
        return Err("The RPCS3 download wasn't the file its makers published. Try again.".to_string());
    }

    emit(&app, "extracting", 0, 1);
    // Its files are held open while it runs, and an update that met one part
    // way through would leave RPCS3 half old, half new.
    refuse_while_running(&app)?;
    // The build to go back to, unless this one is only being put in again.
    let before = detect_version(&app).filter(|now| version_from_archive(&build.archive) != Some(now));
    INSTALLING.store(true, Ordering::Relaxed);
    let _installing = Installing;
    let extract_dir = dest_dir.clone();
    let archive_path_clone = archive_path.clone();
    #[cfg(target_os = "linux")]
    let unpacked = tauri::async_runtime::spawn_blocking(move || put_in(&extract_dir, &archive_path_clone, before))
        .await
        .map_err(|e| e.to_string())?;
    #[cfg(target_os = "linux")]
    unpacked.map_err(|e| not_unpacked("RPCS3", &e))?;
    #[cfg(windows)]
    let unpacked = tauri::async_runtime::spawn_blocking(move || {
        if let Some(before) = before {
            // An update goes on without a way back rather than not at all.
            let kept = crate::archive::names(&archive_path_clone, crate::archive::Kind::SevenZip)
                .and_then(|names| previous::keep(&extract_dir, &before, &names).map_err(|e| e.to_string()));
            if let Err(why) = kept {
                crate::omoio_log::line(&format!("RPCS3: couldn't keep {before} to go back to: {why}"));
            }
        }
        sevenz_rust2::decompress_file(&archive_path_clone, &extract_dir)
    })
    .await
    .map_err(|e| e.to_string())?;
    #[cfg(windows)]
    unpacked.map_err(|e| not_unpacked_7z("RPCS3", e))?;

    let exe = exe_path(&app)?;
    let version = new_version(&exe).ok_or("RPCS3 is unpacked, but didn't start. Another program, such as a virus scanner, may be in the way. Try again.")?;
    emit(&app, "done", 1, 1);
    Ok(version)
}

/// Unpacks the AppImage at `download` into `app`, after keeping the build it
/// replaces, `before`, to go back to. The AppImage itself is kept, since it is
/// what going back unpacks.
#[cfg(target_os = "linux")]
fn put_in(root: &Path, download: &Path, before: Option<String>) -> std::io::Result<()> {
    if let Some(before) = before {
        // An update goes on without a way back rather than not at all.
        if let Err(why) = previous::keep(root, &before, &[previous::PROGRAM.to_string()]) {
            crate::omoio_log::line(&format!("RPCS3: couldn't keep {before} to go back to: {why}"));
        }
    }
    super::appimage::install(download, root, |_| Ok(()))?;
    std::fs::rename(download, root.join(previous::PROGRAM))
}

/// The builds from before the one installed that can be put back, the newest
/// first.
pub fn previous_versions(app: &AppHandle) -> Vec<String> {
    match (root_dir(app), detect_version(app)) {
        (Ok(dir), Some(installed)) => previous::before(&dir, &installed),
        _ => Vec::new(),
    }
}

/// Puts one of `previous_versions` back, and gives the version RPCS3 is at.
pub fn go_back(app: &AppHandle, version: &str) -> Result<String, String> {
    refuse_while_running(app)?;
    if !previous_versions(app).iter().any(|kept| kept == version) {
        return Err("That RPCS3 isn't kept any more. Open Settings again to see which ones are.".to_string());
    }
    INSTALLING.store(true, Ordering::Relaxed);
    let _installing = Installing;
    let root = root_dir(app)?;
    let restored = previous::restore(&root, version);
    #[cfg(target_os = "linux")]
    let restored = restored.and_then(|()| super::appimage::install(&root.join(previous::PROGRAM), &root, |_| Ok(())));
    restored.map_err(|e| {
        crate::omoio_log::line(&format!("RPCS3: couldn't go back: {e}"));
        "Couldn't put the previous RPCS3 back. Try again, or reinstall RPCS3 to get the newest one.".to_string()
    })?;
    new_version(&exe_path(app)?).ok_or_else(|| "RPCS3 is back but didn't say its version. Reinstall RPCS3 to get the newest one.".to_string())
}

async fn download(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    app: &AppHandle,
    cancel: &Arc<AtomicBool>,
) -> Result<(), String> {
    // Stopping isn't told apart here: the caller looks at `cancel` after.
    let request = client.get(url).header("User-Agent", USER_AGENT);
    let Some(response) = or_cancelled(cancel, answer("GitHub", "RPCS3", request)).await else {
        return Ok(());
    };
    let response = response?;
    let not_written = |why: std::io::Error| not_written("RPCS3", &why);
    let total = response.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(dest).await.map_err(not_written)?;
    let mut downloaded: u64 = 0;
    let mut stream = response.bytes_stream();

    while let Some(chunk) = or_cancelled(cancel, stream.next()).await.flatten() {
        let chunk = chunk.map_err(|why| stopped("RPCS3", why))?;
        file.write_all(&chunk).await.map_err(not_written)?;
        downloaded += chunk.len() as u64;
        emit(app, "downloading", downloaded, total);
    }

    // The last chunk's error comes only here.
    file.flush().await.map_err(not_written)
}

/// Archives an earlier update left behind when it stopped part way. Each is
/// as big as RPCS3 itself.
fn remove_old_archives(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if version_from_archive(name).is_some() {
            let _ = std::fs::remove_file(&path);
        }
    }
}

pub fn emit(app: &AppHandle, stage: &str, bytes: u64, total: u64) {
    let _ = app.emit(
        "rpcs3-install-progress",
        Progress {
            stage: stage.to_string(),
            bytes,
            total,
        },
    );
}

/// RPCS3 as the PS3's emulator, for the parts of Omoio that work across
/// consoles. Each method hands on to the modules above.
pub struct Rpcs3;

impl super::EmulatorBackend for Rpcs3 {
    fn console(&self) -> crate::core::console::Console {
        crate::core::console::Console::Ps3
    }

    fn name(&self) -> &'static str {
        "RPCS3"
    }

    fn newest_version(&self, _app: &AppHandle) -> futures_util::future::BoxFuture<'static, Result<String, String>> {
        Box::pin(newest_version())
    }

    fn exe(&self, app: &AppHandle) -> Result<PathBuf, String> {
        exe_path(app)
    }

    fn learn_saves(&self, app: &AppHandle, title_id: &str, _log: &str, began: std::time::SystemTime) {
        saves::note_others(app, title_id, began);
    }

    fn features(&self) -> crate::core::console::Features {
        crate::core::console::Features {
            updates: true,
            packs: true,
            settings: true,
            saves: true,
            language: true,
            compatibility: true,
            portal: true,
            // Omoio switches RPCS3's background input off before each game.
            quiet_behind: true,
            // RPCS3's keyboard handler puts the mouse moving on a stick
            // (controllers.rs).
            mouse_aims: true,
            // RPCS3 always emulates one Infinity Base and one Toy Pad,
            // unless a real one is plugged in (`get_num_emu_devices`,
            // Emu/Io/Infinity.cpp lines 380 to 383 and Emu/Io/Dimensions.cpp
            // lines 573 to 576; Emu/Cell/lv2/sys_usbd.cpp lines 189 and 557
            // to 566; RPCS3/rpcs3 b2e52d6, read 4 November 2026).
            infinity: true,
            toypad: true,
        }
    }

    fn missing_file(&self, game: &crate::core::library::Game) -> Option<String> {
        launch::missing_file(&game.path)
    }

    fn prepared_graphics(&self, app: &AppHandle, game: &crate::core::library::Game) -> Prepared {
        install_dir(app).map(|dir| prepared_graphics(&dir, &game.title_id)).unwrap_or_default()
    }

    /// RPCS3's portal server on for a Skylanders game, unless it is played on
    /// the player's own portal (own_portal.rs), and off for any other,
    /// written before RPCS3 starts, which is when it reads it. A file that
    /// couldn't be written leaves the portal to RPCS3's windows, so the game
    /// starts all the same.
    ///
    /// A friend's pad is plugged in first: RPCS3 reads none that Omoio could
    /// serve it, and a start without the friend is no start.
    fn prepare(&self, app: &AppHandle, game: &crate::core::library::Game, _screen_rate: Option<u32>) -> Result<(), String> {
        crate::coop::plug_in(app, &game.title_id)?;
        let skylanders =
            crate::core::figures::is_skylanders(&game.title) && !crate::own_portal::picked(app, &game.title_id);
        if exe_path(app)?.exists() {
            let config = config_dir(&install_dir(app)?);
            let _ = portal_ipc::get_ready(&config, skylanders);
            crate::fps_counter::prepare(app, &config.join("config.yml"), &fps::COUNTER);
        }
        #[cfg(windows)]
        if skylanders {
            if let Ok(data) = app.path().data_dir() {
                let kept = crate::core::figures::characters_file(crate::core::console::Console::Ps3);
                portal::know_kept_names(&data.join("Omoio").join(kept));
            }
        }
        Ok(())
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

    /// Imaginators turns away the Senseis and Creation Crystals RPCS3 makes,
    /// and RPCS3 has nothing that lets them in (`figures::made_figures_note`).
    fn made_figures(&self, _app: &AppHandle, title: &str) -> crate::core::community::MadeFigures {
        use crate::core::{community::{Check, MadeFigures}, console::Console, figures};
        let never = figures::turns_away_made(Console::Ps3, figures::game_from_title(title));
        MadeFigures { check: if never { Check::Never } else { Check::None }, ..Default::default() }
    }

    fn portal_characters(&self, pid: u32, _game: Option<crate::core::figures::Game>) -> Result<super::Listed<crate::core::figures::Character>, String> {
        portal::characters(pid)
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

    fn toy_places(&self, pid: u32, toy: crate::core::toys::Toy) -> Result<Vec<String>, String> {
        match toy {
            crate::core::toys::Toy::Infinity => infinity::places(pid),
            crate::core::toys::Toy::ToyPad => dimensions::places(pid),
            _ => Err(super::NO_TOY.to_string()),
        }
    }

    fn toy_load(&self, pid: u32, toy: crate::core::toys::Toy, place: usize, figure: &Path) -> Result<Vec<String>, String> {
        match toy {
            crate::core::toys::Toy::Infinity => infinity::load(pid, place, figure),
            crate::core::toys::Toy::ToyPad => dimensions::load(pid, place, figure),
            _ => Err(super::NO_TOY.to_string()),
        }
    }

    fn toy_remove(&self, pid: u32, toy: crate::core::toys::Toy, place: usize) -> Result<Vec<String>, String> {
        match toy {
            crate::core::toys::Toy::Infinity => infinity::remove(pid, place),
            crate::core::toys::Toy::ToyPad => dimensions::remove(pid, place),
            _ => Err(super::NO_TOY.to_string()),
        }
    }

    fn toy_list(
        &self,
        app: &AppHandle,
        pid: u32,
        toy: crate::core::toys::Toy,
    ) -> Result<super::Listed<crate::core::toys::ToyFigure>, String> {
        match toy {
            crate::core::toys::Toy::Infinity => infinity::list(app, pid),
            crate::core::toys::Toy::ToyPad => dimensions::figures(pid),
            _ => Err(super::NO_TOY.to_string()),
        }
    }

    fn toy_create(
        &self,
        pid: u32,
        toy: crate::core::toys::Toy,
        place: usize,
        figure: &crate::core::toys::ToyFigure,
        file: &Path,
    ) -> Result<Vec<String>, String> {
        match toy {
            crate::core::toys::Toy::Infinity => infinity::create(pid, place, figure, file),
            crate::core::toys::Toy::ToyPad => dimensions::create(pid, place, figure, file),
            _ => Err(super::NO_TOY.to_string()),
        }
    }

    fn ready_toy(&self, pid: u32, toy: crate::core::toys::Toy) {
        match toy {
            crate::core::toys::Toy::Infinity => infinity::ready(pid),
            crate::core::toys::Toy::ToyPad => dimensions::ready(pid),
            crate::core::toys::Toy::Skylanders => {}
        }
    }

    /// Through the Dimensions Manager's Move and its Figure Mover, as a
    /// player moves a tag (dimensions.rs). RPCS3 answers the game's light
    /// commands and keeps none of them (Emu/Io/Dimensions.cpp lines 647 to
    /// 659, RPCS3/rpcs3 b2e52d6, read 4 November 2026), so `toypad_lights`
    /// is left as the trait has it.
    fn toypad_move(&self, pid: u32, from: usize, to: usize) -> Result<Vec<String>, String> {
        dimensions::move_figure(pid, from, to)
    }

    fn is_game_window(&self, title: &str) -> bool {
        title.starts_with(portal::GAME_TITLE)
    }

    fn tidy_window(&self, pid: u32, _game: isize) {
        portal::tidy(pid);
    }

    fn close_after_game(&self, pid: u32) -> bool {
        portal::close_after_game(pid)
    }

    /// RPCS3 tells the game to exit, as the PS3 does, and gives it a second
    /// to hear that and about five more to end by itself. Then it stops the
    /// game's threads and quits (`Emulator::GracefulShutdown` and
    /// `Emulator::Kill`, Emu/System.cpp, v0.0.44, read 26 December 2026).
    fn ask_to_close(&self, pid: u32) -> bool {
        portal::ask_to_close(pid)
    }

    /// Asked once: a second close would tell the game to exit again. Longer
    /// than the six seconds a game can take, and short of the ten after which
    /// RPCS3 asks whether to keep waiting ("PS3 Game/Application Is
    /// Unresponsive", `on_emulation_stop_no_response`,
    /// rpcs3qt/gui_application.cpp).
    fn patience(&self) -> super::Patience {
        super::Patience { ask_again: None, give_up: Duration::from_secs(9) }
    }

    fn asks_back(&self, pid: u32) -> bool {
        portal::asks_back(pid)
    }

    fn first_start(&self, app: &AppHandle, title_id: &str) -> Option<String> {
        launch::first_start(app, title_id).map(str::to_string)
    }

    fn refused_start(&self, app: &AppHandle, since: std::time::SystemTime) -> Option<String> {
        launch::refused_image(app, since).map(str::to_string)
    }

    #[cfg(windows)]
    fn session_notes(&self, pid: u32) -> Vec<String> {
        portal::way_used(pid).map(str::to_string).into_iter().collect()
    }

    /// RPCS3's mouse lock, without which aiming stops at the window's edge
    /// (launch.rs, `KEYBOARD_SETTINGS`).
    fn hold_mouse(&self, game: isize) -> bool {
        launch::lock_mouse(game)
    }

    /// Omoio's menus keep the game deaf by taking the keyboard from its
    /// window, since Omoio switches its background input off (launch.rs,
    /// `keep_pad_to_the_game`). When it may hear again, the game gets the
    /// keyboard back if one of RPCS3's own windows has it, as the portal's
    /// file windows take it, which Omoio's own hand-over can't take back
    /// from them.
    #[cfg(windows)]
    fn hush(&self, pid: u32, hushed: bool) -> Result<(), String> {
        if !hushed {
            portal::give_back_to_game(pid);
        }
        Ok(())
    }

    /// A PS3 game in a folder is plain files, which is all the picture
    /// reader needs. A disc image is copied from instead: omoio-portraits
    /// reads folders and Cemu's .wua, and takes any other file for a .wua.
    fn readable_copy(
        &self,
        _app: &AppHandle,
        game: &crate::core::library::Game,
        _title_of: &dyn Fn(&Path) -> Option<String>,
    ) -> Option<PathBuf> {
        game.path.is_dir().then(|| game.path.clone())
    }

    /// The few files the picture reader needs from a plain disc image
    /// (image_copy.rs).
    fn copy_size(&self, game: &crate::core::library::Game) -> Option<u64> {
        if !crate::import::is_image(&game.path) {
            return None;
        }
        image_copy::size(game)
    }

    fn make_copy(
        &self,
        _app: &AppHandle,
        game: &crate::core::library::Game,
        into: &Path,
        progress: &dyn Fn(u32),
        cancel: &AtomicBool,
    ) -> Result<PathBuf, String> {
        image_copy::make(game, into, progress, cancel)
    }

    fn game_settings(
        &self,
        app: &AppHandle,
        game: &crate::core::library::Game,
    ) -> Result<crate::core::game_settings::GameSettings, String> {
        Ok(crate::core::game_settings::GameSettings {
            emulator: "RPCS3".to_string(),
            options: game_config::catalogue(app),
            chosen: game_config::read(app, &game.title_id),
            reasons: fixes::setting_reasons(&game.title_id)
                .into_iter()
                .map(|(key, reason)| (key.to_string(), reason.to_string()))
                .collect(),
            omoio_defaults: Vec::new(),
            common_groups: ["Video", "Core", "Audio"].map(String::from).to_vec(),
            picture: None,
            smooth: None,
        })
    }

    fn picture(&self, app: &AppHandle, game: &crate::core::library::Game, screen: &crate::core::picture::Screen) -> Option<crate::core::picture::Picture> {
        game_config::picture(app, &game.title_id, screen)
    }

    fn set_game_settings(
        &self,
        app: &AppHandle,
        game: &crate::core::library::Game,
        chosen: &crate::core::game_settings::Chosen,
    ) -> Result<(), String> {
        game_config::write(app, &game.title_id, chosen)
    }

    fn save_folders(&self, app: &AppHandle, game: &crate::core::library::Game) -> Vec<super::SaveFolder> {
        saves::folders(app, &game.title_id)
    }

    fn save_folder(&self, app: &AppHandle, _game: &crate::core::library::Game, kept_as: &str) -> Option<PathBuf> {
        saves::folder(app, kept_as)
    }

    fn is_save_of(&self, game: &crate::core::library::Game, _kept_as: &str, save: &Path) -> bool {
        saves::is_save_of(&game.title_id, save)
    }

    fn is_game_folder(&self, folder: &Path) -> bool {
        crate::import::is_dump(folder)
    }

    fn old_copies(&self, app: &AppHandle) -> Vec<super::OldCopy> {
        if cfg!(target_os = "linux") {
            return Vec::new();
        }
        old::copies(app)
    }

    fn old_copy(&self, _app: &AppHandle, picked: &Path) -> Option<Result<super::OldCopy, String>> {
        // Only Cemu's old folders are read on Linux so far (cemu/old.rs).
        if cfg!(target_os = "linux") {
            return None;
        }
        old::picked(picked, old::config_dir().as_deref())
    }

    fn look_through(&self, app: &AppHandle, old: &super::OldCopy, _cancel: &AtomicBool) -> Result<super::Holds, String> {
        let home = install_dir(app)?.join("dev_hdd0").join("home").join(account::USER);
        let mut holds = old::look(old, &home, firmware::detect_version(app).is_some())?;
        patches::from_old(app, &old.data, &mut holds);
        Ok(holds)
    }

    fn trophies(&self, app: &AppHandle, game: &crate::core::library::Game) -> crate::core::trophies::Trophies {
        trophies::read(app, game)
    }

    fn trophy_picture(&self, app: &AppHandle, game: &crate::core::library::Game, set: &str, trophy: u32) -> Option<Vec<u8>> {
        trophies::picture(app, game, set, trophy)
    }

    fn recognises(&self, path: &Path) -> bool {
        crate::import::recognises(path)
    }

    fn identify(&self, path: &Path) -> Result<crate::core::library::Game, String> {
        crate::import::identify(path).map_err(|e| e.to_string())
    }

    fn identify_packed(
        &self,
        names: &[String],
        read: &dyn Fn(&str) -> Option<Vec<u8>>,
    ) -> Option<crate::core::import_warning::Imported> {
        crate::import::identify_packed(names, read)
    }

    fn icon(&self, _app: &AppHandle, game: &crate::core::library::Game) -> Option<Vec<u8>> {
        crate::import::icon(&game.path)
    }

    fn button_names(&self) -> &'static [(&'static str, &'static str)] {
        &controllers::BUTTON_NAMES
    }

    fn hears_later(
        &self,
        app: &AppHandle,
        title_id: &str,
        players: &[crate::core::pad_layout::Player],
    ) -> Vec<crate::core::pad_layout::Pad> {
        if controllers::plays_on_rpcs3s_own(app, title_id) {
            return Vec::new();
        }
        controllers::heard_later(players)
    }

    fn missing_first_player(
        &self,
        _app: &AppHandle,
        players: &[crate::core::pad_layout::Player],
        _connected: &[crate::core::pad_layout::Pad],
    ) -> Option<String> {
        controllers::missing_first_player(players)
    }

    fn write_layout(
        &self,
        app: &AppHandle,
        title_id: &str,
        players: &[crate::core::pad_layout::Player],
    ) -> Result<(), String> {
        controllers::write(app, title_id, players)
    }

    /// RPCS3 looks for the pads its players wait for all the time
    /// (controllers.rs).
    fn way_in(&self, _app: &AppHandle, _game: &crate::core::library::Game, _pid: u32) -> Option<crate::backends::friend::WayIn> {
        let slot = crate::controllers::player_two_waits_on()?;
        crate::coop::pad_would_land_in(slot).then_some(crate::backends::friend::WayIn::PluggedIn(slot))
    }

    /// The driver a friend's pad needs isn't asked about here: the host is
    /// offered it on the way in (pad_driver.rs).
    fn takes_a_friend(
        &self,
        app: &AppHandle,
        game: &crate::core::library::Game,
        way: crate::core::coop::turns::Way,
    ) -> Result<super::Seat, String> {
        use crate::core::coop::turns::Way;
        if self.detect_version(app).is_none() {
            return Err("Install RPCS3 first, in Settings, under Emulators.".to_string());
        }
        if controllers::plays_on_rpcs3s_own(app, &game.title_id) {
            return Err("This game uses a controller setup made in RPCS3, so Omoio can't add your friend to it. \
                        Open Controls on the game's page, press Reset all players, then try again."
                .to_string());
        }
        let plays_with = match way {
            Way::Two => "Player 2 has a PS3 controller.",
            Way::Turns => "You pass one PS3 controller between you.",
        };
        Ok(super::Seat { plays_with: plays_with.to_string() })
    }

    fn unfound_pad(&self, app: &AppHandle, title_id: &str) -> Option<String> {
        controllers::unfound(app, title_id)
    }

    fn made_layout_types(&self, app: &AppHandle, title_id: &str) -> Option<bool> {
        controllers::keyboard_plays_on_rpcs3s_own(app, title_id)
    }

    fn forget_layout(&self, app: &AppHandle, title_id: &str) -> Result<(), String> {
        controllers::forget(app, title_id)
    }

    fn keep_layout(&self, app: &AppHandle, title_id: &str) -> Result<(), String> {
        controllers::keep_setup(app, title_id)
    }

    fn give_back_layouts(&self, app: &AppHandle) {
        controllers::give_back_setups(app);
    }

    fn existing_layouts(&self, app: &AppHandle) -> Vec<(String, Vec<crate::core::pad_layout::Player>)> {
        controllers::existing(app)
    }

    fn tune_picture(
        &self,
        app: &AppHandle,
        _display_width: u32,
        display_height: u32,
        graphics_memory: u64,
    ) -> Result<Option<u32>, String> {
        graphics::apply(app, display_height, graphics_memory)
    }

    fn launch(&self, app: &AppHandle, game: &crate::core::library::Game) -> Result<crate::process_watch::Launched, String> {
        launch::launch(app, game)
    }

    fn detect_version(&self, app: &AppHandle) -> Option<String> {
        detect_version(app)
    }

    fn log_file(&self, app: &AppHandle) -> Option<PathBuf> {
        install_dir(app).ok().map(|dir| log_path(&dir))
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

    fn catalogue_source(&self) -> Option<(&'static str, &'static str)> {
        Some(("PS3 results from RPCS3", "https://rpcs3.net/compatibility"))
    }

    /// Read from RPCS3's own files rather than from Omoio's note, since RPCS3
    /// runs an update in its dev_hdd0 however it went in (updates.rs,
    /// `running_version`).
    fn running_version(&self, app: &AppHandle, game: &crate::core::library::Game) -> Option<String> {
        updates::running_version(app, game)
    }

    /// Asked as the game starts, so a fix is matched against the version
    /// RPCS3 is about to run.
    fn apply_fixes(
        &self,
        app: &AppHandle,
        game: &crate::core::library::Game,
        applied: &[String],
    ) -> Vec<&'static str> {
        let version = updates::running_version(app, game).unwrap_or_default();
        fixes::apply(app, &game.title_id, &version, applied)
    }

    /// RPCS3's community patches, matched against the version RPCS3 runs,
    /// read each time the game's page asks, so a game with an official
    /// update sees the patches written for it, however the update went in.
    ///
    /// A switch is kept under the version it was made for (`entry_keys` in
    /// patches.rs), and RPCS3 reads only the one under the version it runs
    /// (Utilities/bin_patch.cpp, `patch_engine::apply`, lines 1484 to 1535,
    /// RPCS3/rpcs3 b2e52d6, read 4 November 2026), so this list reads the
    /// same one (`match_title`). Until 4 November 2026 Omoio took a game
    /// updated outside it for its disc's version, so a patch written for
    /// both versions may have been switched on under the disc's: it shows
    /// as off for the update, as RPCS3 has it, and switching it on here
    /// writes the update's. A patch written for every version keeps its one
    /// switch whatever version runs.
    fn community_packs(
        &self,
        app: &AppHandle,
        title_id: &str,
        game: Option<&crate::core::library::Game>,
    ) -> crate::core::community::Packs {
        let version = game.and_then(|g| updates::running_version(app, g)).unwrap_or_default();
        crate::core::community::Packs {
            have_list: patches::have_catalogue(app),
            source: "the RPCS3 community".to_string(),
            waiting: None,
            with_emulator: false,
            can_add: false,
            kept_aside: false,
            packs: patches::for_title(app, title_id, &version).into_iter().map(patches::as_pack).collect(),
        }
    }

    fn set_community_pack(
        &self,
        app: &AppHandle,
        game: &crate::core::library::Game,
        change: &crate::core::community::PackChange,
    ) -> Result<(), String> {
        let version = updates::running_version(app, game).unwrap_or_default();
        let all = patches::for_title(app, &game.title_id, &version);
        let patch = all
            .iter()
            .find(|patch| patches::pack_id(patch) == change.id)
            .ok_or("That patch isn't in the list any more. Download the latest patches.")?;
        patches::set_enabled(app, &all, patch, &game.title_id, &version, change.on)?;
        // The player's own choice from here on, also before the first start,
        // which would otherwise switch on one they had switched off.
        if let Some(id) = fixes::id_of(&game.title_id, &patch.hash, &patch.name) {
            let _ = crate::core::settings::Settings::edit(&crate::commands::settings_path(app)?, |settings| {
                let decided = settings.applied_fixes.entry(game.title_id.clone()).or_default();
                if !decided.iter().any(|one| one == id) {
                    decided.push(id.to_string());
                }
            });
        }
        Ok(())
    }

    fn refresh_community<'a>(
        &'a self,
        app: &'a AppHandle,
        _cancel: &'a std::sync::atomic::AtomicBool,
    ) -> futures_util::future::BoxFuture<'a, Result<usize, String>> {
        Box::pin(patches::refresh(app))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both as they answered on 24 December 2026, less what isn't read.
    #[cfg(windows)]
    const GITHUB: &str = r#"{"name":"0.0.44-20783","assets":[
        {"name":"rpcs3-v0.0.44-20783-127867be_win64_msvc.7z.sha256","digest":"sha256:5d44f7396ab8a82b655fc9e5e04b6487f4aa00b7827b867267c3a3bb7ef601c1","browser_download_url":"https://github.com/RPCS3/rpcs3-binaries-win/releases/download/build-127867be7ace3eb40b2bdc0ac0b2e75bfedce18b/rpcs3-v0.0.44-20783-127867be_win64_msvc.7z.sha256"},
        {"name":"rpcs3-v0.0.44-20783-127867be_win64_msvc.7z","digest":"sha256:86704603ad1889da591bed5cfa05b57631681e931db2b3482f176e7be6fde79d","browser_download_url":"https://github.com/RPCS3/rpcs3-binaries-win/releases/download/build-127867be7ace3eb40b2bdc0ac0b2e75bfedce18b/rpcs3-v0.0.44-20783-127867be_win64_msvc.7z"}]}"#;
    #[cfg(windows)]
    const RPCS3: &str = r#"{"return_code":-1,"latest_build":{"pr":20252,"version":"0.0.44-20783","windows":{
        "download":"https:\/\/github.com\/RPCS3\/rpcs3-binaries-win\/releases\/download\/build-127867be7ace3eb40b2bdc0ac0b2e75bfedce18b\/rpcs3-v0.0.44-20783-127867be_win64_msvc.7z",
        "size":36659823,"checksum":"86704603AD1889DA591BED5CFA05B57631681E931DB2B3482F176E7BE6FDE79D"}}}"#;

    /// As they answered on 27 December 2026, less what isn't read.
    #[cfg(target_os = "linux")]
    const GITHUB: &str = r#"{"name":"0.0.44-20783","assets":[
        {"name":"rpcs3-v0.0.44-20783-127867be_linux64.AppImage","digest":"sha256:4f06dfa1f02b917ae09d19a48ac579365557a4ceb43eb1918f6bb71f6b9d8f89","browser_download_url":"https://github.com/RPCS3/rpcs3-binaries-linux/releases/download/build-127867be7ace3eb40b2bdc0ac0b2e75bfedce18b/rpcs3-v0.0.44-20783-127867be_linux64.AppImage"}]}"#;
    #[cfg(target_os = "linux")]
    const RPCS3: &str = r#"{"return_code":-1,"latest_build":{"pr":20252,"version":"0.0.44-20783","linux":{
        "download":"https:\/\/github.com\/RPCS3\/rpcs3-binaries-linux\/releases\/download\/build-127867be7ace3eb40b2bdc0ac0b2e75bfedce18b\/rpcs3-v0.0.44-20783-127867be_linux64.AppImage",
        "size":84066152,"checksum":"4F06DFA1F02B917AE09D19A48AC579365557A4CEB43EB1918F6BB71F6B9D8F89"}}}"#;
    #[cfg(windows)]
    const SUM: &str = "86704603ad1889da591bed5cfa05b57631681e931db2b3482f176e7be6fde79d";
    #[cfg(target_os = "linux")]
    const SUM: &str = "4f06dfa1f02b917ae09d19a48ac579365557a4ceb43eb1918f6bb71f6b9d8f89";

    #[test]
    fn both_places_name_the_same_build() {
        let build = Build::from_github(GITHUB).unwrap();
        assert_eq!(version_from_archive(&build.archive), Some("0.0.44-20783-127867be"));
        assert_eq!(build.sha256, SUM);
        assert_eq!(Build::from_rpcs3(RPCS3), Some(build));
    }

    #[test]
    fn a_build_is_taken_only_from_rpcs3s_own_releases() {
        assert_eq!(Build::from_rpcs3(&RPCS3.replace("github.com\\/RPCS3", "github.com\\/someone")), None);
        assert_eq!(Build::from_rpcs3(&RPCS3.replace("github.com", "example.com")), None);
    }

    #[test]
    fn rpcs3_is_still_found_when_github_answers_no_more() {
        use crate::net::{client, tests::silent_server};
        let says = |status: &str, body: &str| {
            let answer = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n{body}", body.len());
            silent_server(answer.leak().as_bytes())
        };
        let ask = |github: String, rpcs3: String| {
            tauri::async_runtime::block_on(latest_build(&client(), &github, &rpcs3))
        };
        let limit = r#"{"message":"API rate limit exceeded"}"#;
        let build = Build::from_github(GITHUB).unwrap();
        for github in [says("403 Forbidden", limit), says("200 OK", r#"{"assets":[]}"#)] {
            assert_eq!(ask(github, says("200 OK", RPCS3)), Ok(Build::from_rpcs3(RPCS3).unwrap()));
        }
        assert_eq!(ask(says("200 OK", GITHUB), says("500 Internal Server Error", "")), Ok(build));
        let said = ask(says("403 Forbidden", limit), says("500 Internal Server Error", "")).unwrap_err();
        assert!(said.starts_with("GitHub isn't handing out RPCS3 right now."), "{said}");
    }

    #[test]
    fn a_games_prepared_graphics_go_and_its_program_stays() {
        let tree = crate::prepared_graphics::testing::Tree::new("rpcs3", &[
            "cache/BLES01234/ppu-a-EBOOT.BIN/v7-kusa.obj.gz",
            "cache/BLES01234/ppu-a-EBOOT.BIN/shaders_cache/raw/1.fp",
            "cache/BLES01234/ppu-a-EBOOT.BIN/shaders_cache/pipelines/VK/v1.95/1.bin",
            "cache/BLES01234/ppu-b-EBOOT.BIN/shaders_cache/raw/2.fp",
            "cache/BLES09999/ppu-a-EBOOT.BIN/shaders_cache/raw/1.fp",
            "cache/ppu-c-liblv2.sprx/v7.obj.gz",
        ]);
        for no_id in ["", "..", "BLES01234/..", "BLES0"] {
            assert_eq!(prepared_graphics(&tree.0, no_id).clear(), Ok(0), "{no_id:?}");
        }
        assert_eq!(prepared_graphics(&tree.0, "BLES01234").clear(), Ok(12));
        assert_eq!(tree.left(), [
            "cache/BLES01234/ppu-a-EBOOT.BIN/v7-kusa.obj.gz",
            "cache/BLES09999/ppu-a-EBOOT.BIN/shaders_cache/raw/1.fp",
            "cache/ppu-c-liblv2.sprx/v7.obj.gz",
        ]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_linux_builds_version_is_read_from_its_appimages_name() {
        let name = "rpcs3-v0.0.42-19985-6ba56a52_linux64.AppImage";
        assert_eq!(version_from_archive(name), Some("0.0.42-19985-6ba56a52"));
        assert_eq!(version_from_archive(&format!("{name}.sha256")), None);
        assert_eq!(version_from_archive(previous::PROGRAM), None, "the one kept is no download left behind");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_folders_address_takes_any_name() {
        assert_eq!(folder_address(Path::new("/a b/it's")), "file:///a%20b/it%27s");
    }

    #[cfg(windows)]
    #[test]
    fn a_builds_version_is_read_from_its_archive_name() {
        assert_eq!(
            version_from_archive("rpcs3-v0.0.42-19985-6ba56a52_win64_msvc.7z"),
            Some("0.0.42-19985-6ba56a52")
        );
        assert_eq!(version_from_archive("rpcs3-v0.0.42-19985-6ba56a52_win64_msvc.7z.sha256"), None);
    }

    #[test]
    fn a_program_that_never_ends_is_not_waited_for() {
        // What runs long and what says a line, on either system.
        #[cfg(windows)]
        let (long, short): ((&str, &[&str]), (&str, &[&str])) =
            (("ping", &["-n", "30", "127.0.0.1"]), ("cmd", &["/c", "echo RPCS3 0.0.42 Alpha"]));
        #[cfg(target_os = "linux")]
        let (long, short): ((&str, &[&str]), (&str, &[&str])) =
            (("sleep", &["30"]), ("echo", &["RPCS3 0.0.42 Alpha"]));
        let mut stuck = command(Path::new(long.0));
        let started = Instant::now();
        let said = said_within(stuck.args(long.1), Duration::from_millis(300));
        assert_eq!(version_said(said).as_deref(), Some(UNKNOWN_VERSION), "it is there, so never missing");
        assert!(started.elapsed() < Duration::from_secs(10));
        let mut quick = command(Path::new(short.0));
        let said = said_within(quick.args(short.1), Duration::from_secs(20)).unwrap();
        assert_eq!(version_said(Ok(said)).as_deref(), Some("0.0.42"));
        assert_eq!(version_said(Ok(String::new())), None, "it doesn't start");
        let linux = "No AppImage path found, checking for executable\nFound exec path: /x/rpcs3\nRPCS3 0.0.44-20783-127867be Alpha\n";
        assert_eq!(version_said(Ok(linux.to_string())).as_deref(), Some("0.0.44-20783-127867be"));
        let missing = said_within(&mut command(Path::new("omoio-no-such-program")), Duration::from_secs(20));
        assert_eq!(version_said(missing), None);
    }

    #[test]
    fn a_version_is_kept_only_for_the_program_that_said_it() {
        let file = std::env::temp_dir().join(format!("omoio-rpcs3-version-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let stamp = (7, SystemTime::UNIX_EPOCH + Duration::from_nanos(1_700_000_000_123_456_700));
        assert_eq!(kept_version(&file, stamp), None);
        keep_version(&file, stamp, "0.0.42-19884-3ef20ebb");
        assert_eq!(kept_version(&file, stamp).as_deref(), Some("0.0.42-19884-3ef20ebb"));
        assert_eq!(kept_version(&file, (8, stamp.1)), None, "another build");
        assert_eq!(kept_version(&file, (7, stamp.1 + Duration::from_secs(1))), None);
        std::fs::write(&file, "7").unwrap();
        assert_eq!(kept_version(&file, stamp), None, "cut short");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn a_running_rpcs3s_version_is_read_from_its_log() {
        let log = "\u{feff}RPCS3 v0.0.43-20240-5f8dd1de Alpha | master\nArchitecture: x64\n";
        assert_eq!(log_version(log), Some("0.0.43-20240-5f8dd1de".to_string()));
        assert_eq!(log_version("RPCS3 v0.0.43-20240-5f8dd1de Alpha"), Some("0.0.43-20240-5f8dd1de".to_string()));
        assert_eq!(log_version("·! 0:00:00.00000 SYS: something"), None);
        assert_eq!(log_version(""), None);
    }

    #[cfg(windows)]
    #[test]
    fn an_old_updates_archive_is_cleared_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("omoio-rpcs3-archives-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["rpcs3-v0.0.43-20160-0850e0ff_win64_msvc.7z", "rpcs3.exe", "notes.7z"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        remove_old_archives(&dir);
        assert!(!dir.join("rpcs3-v0.0.43-20160-0850e0ff_win64_msvc.7z").exists());
        assert!(dir.join("rpcs3.exe").exists());
        assert!(dir.join("notes.7z").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
