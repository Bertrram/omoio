//! Getting Azahar: the release Omoio was checked against (release.rs),
//! downloaded from Azahar's own GitHub releases, checked, and unpacked into
//! Omoio's folder, where it keeps everything of its own beside itself.

use super::release;
use crate::backends::processes::{self, copies};
use crate::core::types::Progress;
use crate::net::or_cancelled;
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;

/// The release Omoio installed, kept here as it is for Cemu and Dolphin.
const VERSION_FILE: &str = "omoio-version.txt";

pub fn install_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let local_data = app.path().local_data_dir().map_err(|e| e.to_string())?;
    Ok(local_data.join("Omoio").join("azahar"))
}

pub fn exe_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(install_dir(app)?.join("azahar.exe"))
}

/// Where Azahar keeps its settings, saves and logs. A folder named `user`
/// beside azahar.exe has it keep them there rather than in %APPDATA%, where
/// the user may already have an Azahar of their own (`SetUserPath` in
/// src/common/file_util.cpp, Azahar 2127.1.1, read 22 December 2026).
pub fn user_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(install_dir(app)?.join("user"))
}

pub fn detect_version(app: &AppHandle) -> Option<String> {
    let dir = install_dir(app).ok()?;
    if !dir.join("azahar.exe").is_file() {
        return None;
    }
    let version = std::fs::read_to_string(dir.join(VERSION_FILE)).ok()?;
    Some(version.trim().to_string()).filter(|version| !version.is_empty())
}

fn emit(app: &AppHandle, stage: &str, bytes: u64, total: u64) {
    let _ = app.emit(
        "azahar-install-progress",
        Progress {
            stage: stage.to_string(),
            bytes,
            total,
        },
    );
}

/// Whether Omoio's own Azahar is running. Its files are held open while it
/// runs, and an update would leave it half old, half new.
pub fn running(app: &AppHandle) -> bool {
    exe_path(app).is_ok_and(|exe| processes::running(&exe))
}

/// Downloads the release Omoio was checked against, checks it is that file,
/// and unpacks it into Omoio's folder. Returns the version installed.
pub async fn install(app: AppHandle, cancel: Arc<AtomicBool>) -> Result<String, String> {
    emit(&app, "checking", 0, 0);
    let dir = install_dir(&app)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let archive = dir.join(release::FILE);

    let request = crate::net::client().get(release::DOWNLOAD).header("User-Agent", "Omoio").send();
    let download = or_cancelled(&cancel, request)
        .await
        .ok_or("cancelled")?
        .map_err(|_| "Couldn't download Azahar. Check your internet connection and try again.".to_string())?;
    if !download.status().is_success() {
        return Err("Azahar's download server isn't handing it out right now. Try again in a while.".to_string());
    }
    let total = download.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(&archive).await.map_err(|e| e.to_string())?;
    let mut stream = download.bytes_stream();
    let mut done: u64 = 0;
    let mut hasher = Sha256::new();
    loop {
        let Some(next) = or_cancelled(&cancel, stream.next()).await else {
            drop(file);
            let _ = std::fs::remove_file(&archive);
            return Err("cancelled".to_string());
        };
        let Some(chunk) = next else {
            break;
        };
        let chunk = chunk.map_err(|_| "The download stopped part way. Try again.".to_string())?;
        file.write_all(&chunk).await.map_err(|e| e.to_string())?;
        hasher.update(&chunk);
        done += chunk.len() as u64;
        emit(&app, "downloading", done, total);
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);

    emit(&app, "verifying", 0, 1);
    let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != release::SHA256 {
        let _ = std::fs::remove_file(&archive);
        return Err("The Azahar download wasn't the file Omoio expects. Try again in a while.".to_string());
    }

    if running(&app) {
        let _ = std::fs::remove_file(&archive);
        return Err("Close Azahar first. It can't be replaced while it runs.".to_string());
    }
    emit(&app, "extracting", 0, 1);
    let (from, into) = (archive.clone(), dir.clone());
    let unpacked = tauri::async_runtime::spawn_blocking(move || unpack(&from, &into))
        .await
        .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&archive);
    unpacked?;

    std::fs::create_dir_all(user_dir(&app)?).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(VERSION_FILE), release::VERSION).map_err(|e| e.to_string())?;

    emit(&app, "done", 1, 1);
    detect_version(&app).ok_or_else(|| "Azahar unpacked, but azahar.exe isn't where it should be.".to_string())
}

/// The archive holds one folder around everything, which is dropped, so
/// azahar.exe sits in Omoio's folder whatever the release. It carries nothing
/// of the `user` folder, so settings and saves stay through an update.
fn unpack(archive: &Path, dest: &Path) -> Result<(), String> {
    let damaged = |_| "The Azahar download is damaged. Try again.".to_string();
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(damaged)?;
    for at in 0..archive.len() {
        let mut entry = archive.by_index(at).map_err(damaged)?;
        // `enclosed_name` refuses any name that climbs out of the folder.
        let Some(inner) = entry.enclosed_name().map(|name| name.components().skip(1).collect::<PathBuf>()) else {
            continue;
        };
        let target = dest.join(inner);
        if entry.is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = std::fs::File::create(&target).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Ends every copy of Omoio's Azahar still running before a game starts, such
/// as the game before on its way out: as it closes, it writes its settings
/// over whatever Omoio has just set. Each is asked first
/// (`backends::close`), and ended if it doesn't close.
pub fn end_running(exe: &Path) {
    let (system, ours) = copies(exe);
    for pid in &ours {
        if crate::backends::close(&super::Azahar, pid.as_u32()) {
            continue;
        }
        if let Some(process) = system.process(*pid) {
            process.kill();
        }
    }
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !ours.is_empty() && processes::running(exe) && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Unpacks the release at `AZAHAR_ZIP` into `AZAHAR_INTO`, as an install
    /// does once it has it.
    #[test]
    #[ignore = "needs the release's archive"]
    fn the_real_release_is_the_file_expected_and_unpacks() {
        let var = |name: &str| PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("{name} isn't set")));
        let (archive, into) = (var("AZAHAR_ZIP"), var("AZAHAR_INTO"));
        let got: String = Sha256::digest(std::fs::read(&archive).unwrap()).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(got, release::SHA256);
        unpack(&archive, &into).unwrap();
        assert!(into.join("azahar.exe").is_file());
    }

    #[test]
    fn the_top_folder_is_dropped_and_nothing_climbs_out() {
        let dir = std::env::temp_dir().join(format!("omoio-azahar-unpack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("azahar").join("user")).unwrap();
        std::fs::write(dir.join("azahar").join("user").join("mine.txt"), "kept").unwrap();
        let archive = dir.join("azahar.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
        for name in ["azahar-1/azahar.exe", "azahar-1/plugins/one.dll", "../outside.txt"] {
            zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(b"x").unwrap();
        }
        zip.finish().unwrap();
        unpack(&archive, &dir.join("azahar")).unwrap();
        assert!(dir.join("azahar").join("azahar.exe").is_file());
        assert!(dir.join("azahar").join("plugins").join("one.dll").is_file());
        assert!(dir.join("azahar").join("user").join("mine.txt").is_file());
        assert!(!dir.join("outside.txt").exists() && !dir.join("azahar").join("outside.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
