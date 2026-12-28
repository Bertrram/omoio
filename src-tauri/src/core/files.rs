//! Reading and writing the files that hold what the player has: written
//! whole or not at all, and never written over when they couldn't be read.

use crate::core::library::aside;
use serde::de::DeserializeOwned;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Writes a file whole, through one beside it that is renamed over it once
/// it is all on the disk, so a write cut short by a crash or a power cut
/// leaves the file as it was. A file marked read-only is left alone, as a
/// plain write leaves it, where the rename would replace it.
pub fn replace(path: &Path, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    // Each write's own name, so two at once never rename each other's.
    static WRITES: AtomicU32 = AtomicU32::new(0);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if std::fs::metadata(path).is_ok_and(|held| held.permissions().readonly()) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".part-{}-{}", std::process::id(), WRITES.fetch_add(1, Ordering::Relaxed)));
    let part = path.with_file_name(name);
    let written = std::fs::File::create(&part).and_then(|mut file| {
        file.write_all(bytes.as_ref())?;
        file.sync_all()
    });
    let renamed = written.and_then(|()| std::fs::rename(&part, path));
    if renamed.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    renamed
}

/// Renames a folder Omoio has only now filled. Windows refuses while
/// anything has a file in it open, as a virus scanner has for a moment
/// after a file is written, so it is tried for five seconds.
pub fn move_folder(from: &Path, to: &Path) -> io::Result<()> {
    let started = Instant::now();
    move_folder_while(from, to, || started.elapsed() < Duration::from_secs(5))
}

/// Renames a file, failing rather than replacing one already there:
/// MoveFileExW without MOVEFILE_REPLACE_EXISTING (Microsoft Learn), where
/// `std::fs::rename` replaces.
#[cfg(windows)]
pub fn move_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVE_FILE_FLAGS};
    let wide = |path: &Path| path.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let (from, to) = (wide(from), wide(to));
    unsafe { MoveFileExW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr()), MOVE_FILE_FLAGS(0)) }?;
    Ok(())
}

/// The same on Linux: renameat2 with RENAME_NOREPLACE, and where a file
/// system knows no such thing, a second name for the file, which is refused
/// where one is there, and then the first name taken away.
#[cfg(target_os = "linux")]
pub fn move_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let c = |path: &Path| std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other);
    let (old, new) = (c(from)?, c(to)?);
    // SAFETY: two paths ending in a zero, which outlive the call.
    let renamed =
        unsafe { libc::renameat2(libc::AT_FDCWD, old.as_ptr(), libc::AT_FDCWD, new.as_ptr(), libc::RENAME_NOREPLACE) };
    if renamed == 0 {
        return Ok(());
    }
    let why = io::Error::last_os_error();
    match why.raw_os_error() {
        Some(libc::EINVAL | libc::ENOSYS) => std::fs::hard_link(from, to).and_then(|()| std::fs::remove_file(from)),
        _ => Err(why),
    }
}

/// Whether any program has the file open, which on Linux nothing else says:
/// Windows refuses to open such a file without sharing. Read from what each
/// process has open (`/proc/<pid>/fd`), which shows the player's own
/// programs, the emulators among them.
#[cfg(target_os = "linux")]
pub fn open_elsewhere(path: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let wanted = std::fs::metadata(path)?;
    let found = std::fs::read_dir("/proc")?.flatten().any(|process| {
        std::fs::read_dir(process.path().join("fd")).is_ok_and(|open| {
            open.flatten().any(|fd| {
                std::fs::metadata(fd.path())
                    .is_ok_and(|held| held.dev() == wanted.dev() && held.ino() == wanted.ino())
            })
        })
    });
    Ok(found)
}

/// `folder` joined with `inside`, whose parts are split by `/`, each part
/// found as the drive spells it, whatever its case, as Windows finds it.
/// Dumps come from Windows, and a game may have its `PS3_GAME` as `Ps3_Game`.
/// A part that isn't there is taken as given, so the answer is a path to ask
/// about like any other.
pub fn any_case(folder: &Path, inside: &str) -> PathBuf {
    let mut path = folder.to_path_buf();
    for part in inside.split('/').filter(|part| !part.is_empty()) {
        #[cfg(target_os = "linux")]
        let found = spelled(&path, part);
        #[cfg(windows)]
        let found: Option<std::ffi::OsString> = None;
        match found {
            Some(name) => path.push(name),
            None => path.push(part),
        }
    }
    path
}

/// The name in `folder` that is `wanted` in any case. The one spelled as
/// asked comes first, where both are there.
#[cfg(target_os = "linux")]
fn spelled(folder: &Path, wanted: &str) -> Option<std::ffi::OsString> {
    if std::fs::symlink_metadata(folder.join(wanted)).is_ok() {
        return Some(wanted.into());
    }
    let mut found: Vec<std::ffi::OsString> = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.file_name())
        .filter(|name| name.to_str().is_some_and(|name| name.to_lowercase() == wanted.to_lowercase()))
        .collect();
    found.sort();
    found.into_iter().next()
}

/// What Windows says of a folder that can't be renamed because a program has
/// a file in it open.
pub fn in_use(error: &io::Error) -> bool {
    // Linux renames a folder with files open in it, and 32 is another error
    // there, so only Windows' own number counts.
    const SHARING_VIOLATION: i32 = 32;
    error.kind() == io::ErrorKind::PermissionDenied || (cfg!(windows) && error.raw_os_error() == Some(SHARING_VIOLATION))
}

/// `move_folder`, tried for as long as `keep_trying` says.
pub fn move_folder_while(from: &Path, to: &Path, keep_trying: impl Fn() -> bool) -> io::Result<()> {
    loop {
        match std::fs::rename(from, to) {
            Err(error) if in_use(&error) && keep_trying() => std::thread::sleep(Duration::from_millis(100)),
            done => return done,
        }
    }
}

/// A file's SHA-256, read in pieces, so its size is no matter.
pub fn sha256_hex(path: &Path) -> io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The room free on the drive `path` is on, whether or not `path` is there
/// yet. `None` when Windows won't say, as for some network drives.
#[cfg(target_os = "linux")]
pub fn free_space(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let there = path.ancestors().find(|dir| dir.is_dir())?;
    let there = std::ffi::CString::new(there.as_os_str().as_bytes()).ok()?;
    // SAFETY: an all-zero statvfs is a valid one to be filled in.
    let mut told: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: a path ending in a zero and the struct to fill in.
    if unsafe { libc::statvfs(there.as_ptr(), &mut told) } != 0 {
        return None;
    }
    // What is free to the player, without what is kept for the system.
    Some((told.f_bavail as u64).saturating_mul(told.f_frsize as u64))
}

#[cfg(windows)]
pub fn free_space(path: &Path) -> Option<u64> {
    let there = path.ancestors().find(|dir| dir.is_dir())?;
    let there = windows::core::HSTRING::from(there);
    let mut free = 0u64;
    unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(&there, Some(&mut free), None, None) }.ok()?;
    Some(free)
}

/// A text file's text, to change and write back. One that isn't there is
/// empty. Any other failure is an error, so a file Omoio couldn't read is
/// never written over as if it held nothing.
pub fn read_text(path: &Path) -> io::Result<String> {
    match std::fs::read_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        read => read,
    }
}

/// How much of an emulator's log is kept, from its start and from its end
/// each: a long session's can take gigabytes, and what matters sits at the
/// two ends.
pub const LOG_END: u64 = 4 * 1024 * 1024;

/// A text file, read no further in than `half` bytes from its start and from
/// its end, in whole lines, with how much was left out said between them.
/// Read as bytes: a log carries text from games, drivers and Windows, and
/// one byte that isn't UTF-8 would otherwise lose the whole of it.
pub fn read_ends(path: &Path, half: u64) -> io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let size = file.metadata()?.len();
    let mut start = Vec::new();
    if size <= half * 2 {
        // Whoever writes it may still be at it.
        file.take(half * 2).read_to_end(&mut start)?;
        return Ok(String::from_utf8_lossy(&start).into_owned());
    }
    (&mut file).take(half).read_to_end(&mut start)?;
    if let Some(at) = start.iter().rposition(|byte| *byte == b'\n') {
        start.truncate(at + 1);
    }
    file.seek(SeekFrom::Start(size - half))?;
    let mut end = Vec::new();
    file.take(half).read_to_end(&mut end)?;
    let from = end.iter().position(|byte| *byte == b'\n').map_or(0, |at| at + 1);
    let left_out = size - start.len() as u64 - (end.len() - from) as u64;
    Ok(format!(
        "{}[{} KB in the middle left out]\n{}",
        String::from_utf8_lossy(&start),
        left_out / 1024,
        String::from_utf8_lossy(&end[from..])
    ))
}

/// One of Omoio's own JSON lists. One that isn't there is empty, and one
/// that can't be opened, as while something else has it locked, is an
/// error. One that holds something else than the list is set aside beside
/// itself (`aside`), so the next save doesn't write over it.
pub fn read_list<T: DeserializeOwned + Default>(path: &Path) -> io::Result<T> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
        Err(error) => return Err(error),
    };
    match serde_json::from_slice(&bytes) {
        Ok(list) => Ok(list),
        Err(_) => std::fs::rename(path, aside(path)).map(|()| T::default()),
    }
}

/// Reads one of Omoio's own lists, lets `change` change it, and saves it
/// when `change` says it did, with no other such change in between. Nothing
/// is saved over a list that couldn't be opened.
pub fn change_list<T>(path: &Path, change: impl FnOnce(&mut T) -> bool) -> io::Result<()>
where
    T: Serialize + DeserializeOwned + Default,
{
    static CHANGING: Mutex<()> = Mutex::new(());
    let _turn = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut list = read_list(path)?;
    if change(&mut list) {
        replace(path, serde_json::to_vec(&list)?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    type Names = std::collections::BTreeMap<String, u16>;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("omoio-files-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names_in(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir).unwrap().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect()
    }

    fn add(list: &mut Names, name: &str, id: u16) -> bool {
        list.insert(name.to_string(), id).is_none()
    }

    #[test]
    fn a_dumps_folders_are_found_in_whatever_case_they_are_spelled() {
        let dir = scratch("any-case");
        std::fs::create_dir_all(dir.join("Ps3_Game").join("usrdir")).unwrap();
        std::fs::write(dir.join("Ps3_Game").join("usrdir").join("Eboot.Bin"), b"x").unwrap();
        let found = any_case(&dir, "PS3_GAME/USRDIR/EBOOT.BIN");
        assert!(found.is_file(), "{found:?}");
        assert_eq!(any_case(&dir, "PS3_GAME/nothing"), any_case(&dir, "PS3_GAME").join("nothing"));
        assert_eq!(any_case(&dir, "missing/a"), dir.join("missing").join("a"));
        #[cfg(target_os = "linux")]
        {
            std::fs::create_dir(dir.join("PS3_GAME")).unwrap();
            assert_eq!(any_case(&dir, "PS3_GAME"), dir.join("PS3_GAME"), "the one spelled as asked");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_huge_log_is_read_only_at_its_two_ends() {
        let dir = scratch("ends");
        let path = dir.join("RPCS3.log");
        let line = |n: u32| format!("line {n:05} \u{e6}\n");
        let log: String = (0..10_000).map(line).collect();
        std::fs::write(&path, &log).unwrap();
        let kept = read_ends(&path, 1000).unwrap();
        assert!(kept.len() < 2100, "{}", kept.len());
        assert!(kept.starts_with(&line(0)) && kept.ends_with(&line(9_999)));
        assert!(kept.contains("KB in the middle left out]\nline 0"), "whole lines: {kept}");
        assert_eq!(read_ends(&path, 1 << 20).unwrap(), log, "one that fits is whole");
        std::fs::write(&path, b"one line \xff\n").unwrap();
        assert_eq!(read_ends(&path, 1000).unwrap(), "one line \u{fffd}\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_write_into_a_locked_folder_leaves_the_file_as_it_was() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("whole-linux");
        let path = dir.join("keys.txt");
        replace(&path, "first").unwrap();
        replace(&path, "second").unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
        // Root writes where it likes, so this says nothing when run as root.
        // SAFETY: only reads who runs this.
        if unsafe { libc::geteuid() } != 0 {
            assert!(replace(&path, "third").is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
        }
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(names_in(&dir), ["keys.txt"], "nothing is left beside it");
        assert!(free_space(&dir.join("not-there-yet")).is_some_and(|free| free > 0));
        std::fs::write(dir.join("other.txt"), "x").unwrap();
        assert!(move_without_replacing(&dir.join("other.txt"), &path).is_err());
        move_without_replacing(&dir.join("other.txt"), &dir.join("moved.txt")).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("moved.txt")).unwrap(), "x");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_held_open_is_told_from_a_free_one() {
        let dir = scratch("held");
        let path = dir.join("figure.sky");
        std::fs::write(&path, "figure").unwrap();
        assert!(!open_elsewhere(&path).unwrap());
        let held = std::fs::File::open(&path).unwrap();
        assert!(open_elsewhere(&path).unwrap());
        drop(held);
        assert!(open_elsewhere(&dir.join("gone.sky")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn a_write_that_fails_leaves_the_file_as_it_was() {
        let dir = scratch("whole");
        let path = dir.join("keys.txt");
        replace(&path, "first").unwrap();
        replace(&path, "second").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
        let keep_open = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 1)
            .open(&path)
            .unwrap();
        assert!(replace(&path, "third").is_err(), "something else holds the file");
        drop(keep_open);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
        assert_eq!(names_in(&dir), ["keys.txt"], "nothing is left beside it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_is_never_written_over_bit_by_bit() {
        let dir = scratch("swapped");
        let path = dir.join("keys.txt");
        std::fs::write(&path, "the old keys").unwrap();
        // The old file, opened before the write, still holds all it held: it
        // was put out of the way whole, and never emptied to be filled again.
        let mut old = std::fs::File::open(&path).unwrap();
        replace(&path, "new").unwrap();
        assert_eq!(io::read_to_string(&mut old).unwrap(), "the old keys");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_read_only_file_is_left_alone() {
        let dir = scratch("read-only");
        let path = dir.join("config.yml");
        std::fs::write(&path, "mine").unwrap();
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&path, permissions.clone()).unwrap();
        assert!(replace(&path, "Omoio's").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine");
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        std::fs::set_permissions(&path, permissions).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn a_list_that_cant_be_opened_is_not_saved_over() {
        let dir = scratch("locked");
        let path = dir.join("made-figures.json");
        change_list(&path, |list: &mut Names| add(list, "Spyro.sky", 16)).unwrap();
        // Opened with no sharing, as a scan of the file may.
        let locked = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 0)
            .open(&path)
            .unwrap();
        assert!(change_list(&path, |list: &mut Names| add(list, "Eruptor.sky", 10)).is_err());
        drop(locked);
        assert_eq!(read_list::<Names>(&path).unwrap()["Spyro.sky"], 16);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_list_is_set_aside_and_not_saved_over() {
        let dir = scratch("damaged");
        let path = dir.join("made-figures.json");
        std::fs::write(&path, r#"{"Spyro.sky":16,"Erup"#).unwrap();
        change_list(&path, |list: &mut Names| add(list, "Eruptor.sky", 10)).unwrap();
        assert_eq!(read_list::<Names>(&path).unwrap().len(), 1);
        let kept = names_in(&dir).into_iter().find(|name| name.starts_with("made-figures.json.unreadable")).unwrap();
        assert!(std::fs::read_to_string(dir.join(kept)).unwrap().contains("Spyro.sky"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
