//! Reads every byte of a game once, for a player who fears that the drive or
//! the copy on it is bad. A drive that can't give some part back says so only
//! when that part is asked for, which in a game can be hours in. What comes
//! back isn't judged: it can be read and still be wrong.

use crate::archive::extended_length;
use crate::session::Session;
use std::io::{ErrorKind, Read};
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::FILE_FLAG_NO_BUFFERING;

const GONE: &str = "This game's files went away while Omoio was reading them. Reconnect the drive, then check again.";
const PLAYING: &str = "A game is running, so Omoio stopped checking. Check again once it is closed.";
const BUSY: &str = "Omoio is already checking a game's files. Wait for it to finish.";

/// What Windows answers when a drive can't give back what is on it: a failed
/// checksum, seek or sector, a read fault, a device that isn't working, a
/// file whose checksum is wrong, a fault in the drive itself, an I/O error, a
/// read that failed even after Windows tried again, and a damaged file or file
/// system (winerror.h).
#[cfg(windows)]
const BAD_DRIVE: [i32; 11] = [23, 25, 27, 30, 31, 323, 483, 1117, 1127, 1392, 1393];
/// And Linux: an I/O error, a sector that couldn't be read, and a damaged file
/// system or checksum (`blk_errors`, block/blk-core.c, and `EFSCORRUPTED` and
/// `EFSBADCRC`, fs/ext4/ext4.h).
#[cfg(not(windows))]
const BAD_DRIVE: [i32; 4] = [libc::EIO, libc::ENODATA, libc::EUCLEAN, libc::EBADMSG];

const PIECE: usize = 4 << 20;

/// The largest sector a drive has. A read past Windows' cache starts at a
/// whole one, in the file and in memory alike.
const SECTOR: usize = 4096;

static CANCEL: AtomicBool = AtomicBool::new(false);
static READING: AtomicBool = AtomicBool::new(false);

/// Lets the next check begin, however this one ends.
struct Reading;

impl Drop for Reading {
    fn drop(&mut self) {
        READING.store(false, Ordering::Relaxed);
    }
}

/// Why a file couldn't be read, by its name alone. Only what Windows itself
/// puts down to the drive is said to be the drive's doing.
fn why(path: &Path, error: &std::io::Error) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // Asked first: a drive pulled out in the middle of a read answers as a
    // failing one does.
    if error.kind() == ErrorKind::NotFound || matches!(path.try_exists(), Ok(false)) {
        return GONE.to_string();
    }
    if error.raw_os_error().is_some_and(|code| BAD_DRIVE.contains(&code)) {
        return format!(
            "Windows couldn't read all of {name}, which is part of this game. The file is damaged or the drive is failing. \
             Copy the game from your dump again, to another drive if you can."
        );
    }
    if !path.exists() {
        return GONE.to_string();
    }
    format!(
        "Windows wouldn't let Omoio read {name}, so the check stopped there. Another program may be using it, or it isn't \
         all on this PC. Try again in a moment."
    )
}

/// Every file in `roots`, each a file or a folder, with its size.
fn files_in(roots: &[PathBuf], stop: &dyn Fn() -> Option<String>) -> Result<Vec<(PathBuf, u64)>, String> {
    let mut found = Vec::new();
    // A dump's folders go past the length Windows gives a plain path.
    let mut left: Vec<PathBuf> = roots.iter().map(|root| extended_length(root)).collect();
    while let Some(path) = left.pop() {
        if let Some(stopped) = stop() {
            return Err(stopped);
        }
        let about = std::fs::metadata(&path).map_err(|error| why(&path, &error))?;
        if about.is_file() {
            found.push((path, about.len()));
            continue;
        }
        for entry in std::fs::read_dir(&path).map_err(|error| why(&path, &error))? {
            left.push(entry.map_err(|error| why(&path, &error))?.path());
        }
    }
    Ok(found)
}

/// Opens a file to be read from the drive itself. Windows keeps what was read
/// or copied lately in memory, and a game that only came from there would say
/// nothing of the drive. A file system that can't do that is read the usual way.
#[cfg(windows)]
fn open(path: &Path) -> std::io::Result<std::fs::File> {
    let past_the_cache = std::fs::OpenOptions::new().read(true).custom_flags(FILE_FLAG_NO_BUFFERING.0).open(path);
    past_the_cache.or_else(|_| std::fs::File::open(path))
}

/// The same on Linux, which is told to forget what it has in memory of it
/// (posix_fadvise(2)).
#[cfg(not(windows))]
fn open(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::fd::AsRawFd;
    let file = std::fs::File::open(path)?;
    // SAFETY: only takes the number of a file that is open.
    unsafe { libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED) };
    Ok(file)
}

/// Reads all of `roots` and gives how much that was. `stop` says why to stop
/// early, and `progress` is told how much is read, of how much.
fn read_all(roots: &[PathBuf], stop: &dyn Fn() -> Option<String>, progress: &mut dyn FnMut(u64, u64)) -> Result<u64, String> {
    let files = files_in(roots, stop)?;
    let total = files.iter().map(|(_, size)| size).sum();
    let mut memory = vec![0u8; PIECE + SECTOR];
    let start = memory.as_ptr().align_offset(SECTOR);
    let piece = &mut memory[start..start + PIECE];
    let mut done = 0;
    for (path, _) in &files {
        let mut file = open(path).map_err(|error| why(path, &error))?;
        loop {
            if let Some(stopped) = stop() {
                return Err(stopped);
            }
            let read = match file.read(piece) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) => return Err(why(path, &error)),
            };
            done += read as u64;
            progress(done, total);
            // Only the end of a file comes in less than whole sectors, and
            // Windows refuses to read on from inside one.
            if read % SECTOR != 0 {
                break;
            }
        }
    }
    Ok(done)
}

#[derive(Clone, serde::Serialize)]
struct ReadProgress {
    title_id: String,
    done: u64,
    of: u64,
}

/// Reads every file of a game and gives how many bytes there were, or why it
/// stopped. A game that is played has the drive to itself.
#[tauri::command]
pub async fn check_files(app: AppHandle, title_id: String) -> Result<u64, String> {
    let (backend, game) = crate::commands::game_and_emulator(&app, &title_id)?;
    if READING.swap(true, Ordering::Relaxed) {
        return Err(BUSY.to_string());
    }
    CANCEL.store(false, Ordering::Relaxed);
    let reading = Reading;
    let work = tauri::async_runtime::spawn_blocking(move || {
        let _reading = reading;
        let stop = || {
            if CANCEL.load(Ordering::Relaxed) {
                return Some("cancelled".to_string());
            }
            app.state::<Session>().pid().map(|_| PLAYING.to_string())
        };
        let mut told = Instant::now();
        read_all(&backend.files(&game), &stop, &mut |done, of| {
            if told.elapsed() >= Duration::from_millis(200) {
                told = Instant::now();
                let _ = app.emit("files-checked", ReadProgress { title_id: game.title_id.clone(), done, of });
            }
        })
    });
    // A drive that is failing can keep one read for a minute, and Stop
    // doesn't wait for it: the thread ends itself once Windows gives up.
    match crate::net::or_cancelled(&CANCEL, work).await {
        Some(read) => read.map_err(|e| e.to_string())?,
        None => Err("cancelled".to_string()),
    }
}

#[tauri::command]
pub fn stop_checking_files() {
    CANCEL.store(true, Ordering::Relaxed);
}

/// Why this game most likely won't play from the files it has
/// (`EmulatorBackend::missing_file`), for its page.
#[tauri::command]
pub async fn files_missing(app: AppHandle, title_id: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (backend, game) = crate::commands::game_and_emulator(&app, &title_id)?;
        Ok(backend.missing_file(&game))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("omoio-read-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("game").join("inside")).unwrap();
        std::fs::write(dir.join("game").join("a.bin"), vec![1; PIECE + 10]).unwrap();
        std::fs::write(dir.join("game").join("inside").join("b.bin"), [2; 100]).unwrap();
        std::fs::write(dir.join("game").join("inside").join("sectors.bin"), [4; 2 * SECTOR]).unwrap();
        std::fs::write(dir.join("game").join("empty.txt"), b"").unwrap();
        std::fs::write(dir.join("Game.wbf1"), [3; 7]).unwrap();
        dir
    }

    #[test]
    fn every_file_is_read_and_the_progress_ends_at_the_whole() {
        let dir = scratch("all");
        let whole = (PIECE + 2 * SECTOR + 117) as u64;
        let mut last = (0, 0);
        let read = read_all(&[dir.join("game"), dir.join("Game.wbf1")], &|| None, &mut |done, of| last = (done, of));
        assert_eq!(read, Ok(whole));
        assert_eq!(last, (whole, whole));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn it_stops_when_asked_in_the_middle_of_a_file() {
        let dir = scratch("stop");
        let asked = Cell::new(false);
        let mut done = 0;
        let stop = || asked.get().then(|| "cancelled".to_string());
        let stopped = read_all(&[dir.join("game").join("a.bin")], &stop, &mut |read, _| {
            done = read;
            asked.set(true);
        });
        assert_eq!(stopped, Err("cancelled".to_string()));
        assert!(done < PIECE as u64 + 10);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn only_what_windows_puts_down_to_the_drive_is_said_of_it() {
        let dir = scratch("why");
        let path = dir.join("game").join("a.bin");
        for code in BAD_DRIVE {
            let said = why(&path, &std::io::Error::from_raw_os_error(code));
            assert!(said.contains("a.bin") && said.contains("failing"), "{said}");
            assert!(!said.contains(&*dir.to_string_lossy()), "no path");
        }
        // Held by another program, no access, and a cloud drive offline.
        for code in [5, 32, 33, 362] {
            assert!(!why(&path, &std::io::Error::from_raw_os_error(code)).contains("failing"), "{code}");
        }
        let gone = dir.join("not here");
        // A drive pulled out, whatever Windows calls it.
        for code in [31, 1117, 1167] {
            assert_eq!(why(&gone, &std::io::Error::from_raw_os_error(code)), GONE);
        }
        assert_eq!(read_all(&[gone], &|| None, &mut |_, _| {}), Err(GONE.to_string()));

        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        let said = read_all(&[path], &|| None, &mut |_, _| {}).unwrap_err();
        assert!(said.contains("wouldn't let"), "{said}");
        drop(held);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
