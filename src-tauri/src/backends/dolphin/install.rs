//! Getting Dolphin: the release Omoio was checked against (release.rs),
//! downloaded from Dolphin's own server, checked, and unpacked into Omoio's
//! folder, where it keeps everything of its own beside itself.

use super::release;
#[cfg(windows)]
use crate::backends::not_unpacked_7z;
use crate::backends::{not_written, processes, Temporary};
use crate::core::types::Progress;
use crate::net::{answer, or_cancelled, stopped};
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;

/// Dolphin.exe has no way to say its version without opening its window, so
/// the release Omoio installed is kept here instead, as it is for Cemu.
const VERSION_FILE: &str = "omoio-version.txt";

pub fn install_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let local_data = app.path().local_data_dir().map_err(|e| e.to_string())?;
    Ok(local_data.join("Omoio").join("dolphin"))
}

pub fn exe_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(program(&install_dir(app)?))
}

pub fn tool_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(tool(&install_dir(app)?))
}

/// Where the program of the Dolphin in `dir` is.
pub(crate) fn program(dir: &Path) -> PathBuf {
    if cfg!(windows) {
        dir.join("Dolphin.exe")
    } else {
        dir.join("app").join("usr").join("bin").join("dolphin-emu")
    }
}

/// Where its DolphinTool is. The Linux AppImage carries it beside Dolphin.
pub(crate) fn tool(dir: &Path) -> PathBuf {
    if cfg!(windows) {
        dir.join("DolphinTool.exe")
    } else {
        dir.join("app").join("usr").join("bin").join("dolphin-tool")
    }
}

/// The `Sys` folder Dolphin comes with, beside its program.
pub(crate) fn sys_dir(dir: &Path) -> PathBuf {
    program(dir).parent().map_or_else(|| dir.join("Sys"), |beside| beside.join("Sys"))
}

/// Where Dolphin keeps its settings, saves and logs. A file named
/// `portable.txt` beside Dolphin.exe has it keep them in a `User` folder
/// beside itself rather than in %APPDATA%, where the user may already have a
/// Dolphin of their own, and then it writes nothing to the registry either
/// (`SetUserDirectory` in Source/Core/UICommon/UICommon.cpp and
/// `PORTABLE_USER_DIR` in Common/CommonPaths.h, Dolphin 2609a, read
/// 8 October 2026). On Linux the program is inside what the AppImage unpacks,
/// which an update replaces, so the `User` folder is named to Dolphin
/// instead: with `--user` as a game starts, and `DOLPHIN_EMU_USERPATH` for
/// DolphinTool (`command`).
pub fn user_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(install_dir(app)?.join("User"))
}

pub fn detect_version(app: &AppHandle) -> Option<String> {
    let dir = install_dir(app).ok()?;
    if !program(&dir).is_file() {
        return None;
    }
    let version = std::fs::read_to_string(version_file(&dir)).ok()?;
    Some(version.trim().to_string()).filter(|version| !version.is_empty())
}

/// On Linux the version lies in the unpacked program, so the two change
/// together.
fn version_file(dir: &Path) -> PathBuf {
    if cfg!(windows) {
        dir.join(VERSION_FILE)
    } else {
        dir.join("app").join(VERSION_FILE)
    }
}

fn emit(app: &AppHandle, stage: &str, bytes: u64, total: u64) {
    let _ = app.emit(
        "dolphin-install-progress",
        Progress {
            stage: stage.to_string(),
            bytes,
            total,
        },
    );
}

/// Whether Omoio's own Dolphin is running, in a game or on its own, or its
/// DolphinTool, which carries on with a copy for the figures' pictures when
/// Omoio is closed part way. Their files are held open while they run, and
/// an update that met one part way through would leave Dolphin half old,
/// half new.
pub fn running(app: &AppHandle) -> bool {
    [exe_path(app), tool_path(app)]
        .into_iter()
        .flatten()
        .any(|exe| processes::running(&exe))
}

/// Downloads the release Omoio was checked against, checks it is that file,
/// and unpacks it into Omoio's folder. Returns the version installed.
pub async fn install(app: AppHandle, cancel: Arc<AtomicBool>) -> Result<String, String> {
    emit(&app, "checking", 0, 0);
    if !crate::vc_runtime::present() {
        emit(&app, "runtime", 0, 0);
        crate::vc_runtime::ensure(&cancel, |done, total| emit(&app, "runtime", done, total)).await?;
        // What goes wrong from here on isn't the runtime's.
        emit(&app, "downloading", 0, 0);
    }
    let dir = install_dir(&app)?;
    let not_written = |why: std::io::Error| not_written("Dolphin", &why);
    std::fs::create_dir_all(&dir).map_err(not_written)?;
    let archive = dir.join(release::FILE);
    let _archive = Temporary(archive.clone());

    let request = crate::net::client().get(release::DOWNLOAD).header("User-Agent", "Omoio");
    let download = or_cancelled(&cancel, answer("Dolphin's download server", "Dolphin", request)).await.ok_or("cancelled")??;
    let total = download.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(&archive).await.map_err(not_written)?;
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
        let chunk = chunk.map_err(|why| stopped("Dolphin", why))?;
        file.write_all(&chunk).await.map_err(not_written)?;
        hasher.update(&chunk);
        done += chunk.len() as u64;
        emit(&app, "downloading", done, total);
    }
    file.flush().await.map_err(not_written)?;
    drop(file);

    emit(&app, "verifying", 0, 1);
    let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != release::SHA256 {
        return Err("The Dolphin download wasn't the file Omoio expects. Try again in a while.".to_string());
    }

    if running(&app) {
        return Err("Close Dolphin first. It can't be replaced while it runs.".to_string());
    }
    emit(&app, "extracting", 0, 1);
    let (from, into) = (archive.clone(), dir.clone());
    tauri::async_runtime::spawn_blocking(move || unpack(&from, &into))
        .await
        .map_err(|e| e.to_string())??;

    #[cfg(windows)]
    std::fs::write(dir.join("portable.txt"), "").map_err(not_written)?;
    std::fs::create_dir_all(user_dir(&app)?).map_err(not_written)?;
    std::fs::write(version_file(&dir), release::VERSION).map_err(not_written)?;

    emit(&app, "done", 1, 1);
    #[cfg(windows)]
    const GONE: &str = "Dolphin unpacked, but Dolphin.exe isn't where it should be.";
    #[cfg(target_os = "linux")]
    const GONE: &str = "Dolphin unpacked, but its program isn't where it should be.";
    detect_version(&app).ok_or_else(|| GONE.to_string())
}

/// The release is an AppImage on Linux, unpacked into `app` (appimage.rs).
#[cfg(target_os = "linux")]
fn unpack(archive: &Path, dest: &Path) -> Result<(), String> {
    crate::backends::appimage::install(archive, dest, |new| std::fs::write(new.join(VERSION_FILE), release::VERSION))
        .map_err(|why| crate::backends::not_unpacked("Dolphin", &why))
}

/// The archive holds one folder, `Dolphin-x64`, around everything. It is
/// dropped, so Dolphin.exe sits in Omoio's folder whatever the release.
/// Nothing is ever unpacked into the `User` folder, so settings and saves
/// stay as they are through an update or a second install.
#[cfg(windows)]
fn unpack(archive: &Path, dest: &Path) -> Result<(), String> {
    let top = dest.join(release::TOP_FOLDER);
    sevenz_rust2::decompress_file_with_extract_fn(archive, dest, |entry, reader, path| {
        // The library has already refused any name that climbs out of `dest`.
        match path.strip_prefix(&top) {
            Ok(inner) if inner.components().next().is_some_and(|first| !first.as_os_str().eq_ignore_ascii_case("User")) => {
                sevenz_rust2::default_entry_extract_fn(entry, reader, &dest.join(inner))
            }
            _ => Ok(true),
        }
    })
    .map_err(|why| not_unpacked_7z("Dolphin", why))
}

/// Dolphin is a program with windows; without this every start of it from
/// Omoio would flash a console window too. DolphinTool, which is a console
/// program, runs out of sight the same way.
pub fn command(exe: &Path) -> std::process::Command {
    let home = exe.ancestors().find(|dir| dir.file_name().is_some_and(|name| name == "app")).and_then(Path::parent);
    let mut command = crate::spawn::emulator(exe, home);
    if let Some(home) = home.filter(|_| cfg!(target_os = "linux")) {
        // Its menus in English, whatever the player's language (settings.rs).
        command.env("LC_ALL", "C.UTF-8").env_remove("LANGUAGE");
        // For DolphinTool, which takes no `--user`. The slash ends the folder.
        command.env("DOLPHIN_EMU_USERPATH", home.join("User").join(""));
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn unpacking_again_replaces_the_program_and_leaves_the_users_folder() {
        let root = std::env::temp_dir().join(format!("omoio-dolphin-again-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let write = |at: &str, text: &str| {
            let path = root.join(at);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("new/Dolphin-x64/Dolphin.exe", "new");
        write("new/Dolphin-x64/user/GC/EUR/Card A/a.gci", "an empty card");
        write("dolphin/Dolphin.exe", "broken");
        write("dolphin/User/GC/EUR/Card A/a.gci", "level 20");
        write("dolphin/User/Config/Dolphin.ini", "settings");
        let archive = root.join("new.7z");
        sevenz_rust2::compress_to_path(root.join("new"), &archive).unwrap();

        unpack(&archive, &root.join("dolphin")).unwrap();

        let read = |at: &str| std::fs::read_to_string(root.join("dolphin").join(at)).unwrap();
        assert_eq!(read("Dolphin.exe"), "new");
        assert_eq!(read("User/GC/EUR/Card A/a.gci"), "level 20");
        assert_eq!(read("User/Config/Dolphin.ini"), "settings");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Needs the release archive on disk, so it runs only by hand:
    /// `OMOIO_DOLPHIN_7Z=<dolphin-2609a-x64.7z> cargo test unpacks_the_release -- --ignored`
    /// Needs the AppImage on disk:
    /// `OMOIO_DOLPHIN_APPIMAGE=<dolphin-2612-x64.AppImage> cargo test unpacks_the_appimage -- --ignored`
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore]
    fn unpacks_the_appimage() {
        let archive = PathBuf::from(std::env::var("OMOIO_DOLPHIN_APPIMAGE").unwrap());
        let dest = std::env::temp_dir().join(format!("omoio-dolphin-unpack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dest);
        std::fs::create_dir_all(&dest).unwrap();
        unpack(&archive, &dest).unwrap();
        assert!(program(&dest).is_file() && tool(&dest).is_file());
        assert!(sys_dir(&dest).join("GameSettings").join("SVX.ini").is_file());
        assert_eq!(std::fs::read_to_string(version_file(&dest)).unwrap(), release::VERSION);
        let _ = std::fs::remove_dir_all(&dest);
    }

    #[cfg(windows)]
    #[test]
    #[ignore]
    fn unpacks_the_release() {
        let archive = PathBuf::from(std::env::var("OMOIO_DOLPHIN_7Z").unwrap());
        let dest = std::env::temp_dir().join(format!("omoio-dolphin-unpack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dest);
        let started = std::time::Instant::now();
        unpack(&archive, &dest).unwrap();
        println!("unpacked in {:?}", started.elapsed());
        assert!(dest.join("Dolphin.exe").is_file());
        assert!(dest.join("DolphinTool.exe").is_file());
        assert!(dest.join("Sys").join("GameSettings").is_dir());
        assert!(!dest.join(release::TOP_FOLDER).exists(), "the top folder is dropped");
        let _ = std::fs::remove_dir_all(&dest);
    }
}
