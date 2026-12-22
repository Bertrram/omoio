//! Unpacking a compressed dump.
//!
//! These archives run to 19 GB, so extraction reports progress as it goes and
//! stops when asked. Stopping leaves nothing behind: a half-unpacked game is
//! not something the user should have to clean up.

use crate::core::files::move_folder_while;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    SevenZip,
    Zip,
}

/// Decided by what the file actually starts with, not by its extension, so a
/// mislabelled file is caught before we start unpacking 19 GB of it.
pub fn detect_kind(path: &Path) -> Option<Kind> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut magic = [0u8; 6];
    file.read_exact(&mut magic).ok()?;
    if magic == [0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C] {
        Some(Kind::SevenZip)
    } else if magic[..2] == [0x50, 0x4B] {
        Some(Kind::Zip)
    } else {
        None
    }
}

/// Total unpacked size, read from the archive's index before extracting, so
/// progress is a real percentage and we can check the disk first.
pub fn unpacked_size(path: &Path, kind: Kind) -> Result<u64, String> {
    match kind {
        Kind::SevenZip => {
            let reader = open_7z(path)?;
            Ok(reader.archive().files.iter().map(|f| f.size).sum())
        }
        Kind::Zip => {
            let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
            let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
            let mut total = 0;
            for i in 0..archive.len() {
                total += archive.by_index(i).map_err(|e| e.to_string())?.size();
            }
            Ok(total)
        }
    }
}

/// The path of every file inside, read from the archive's index, so what an
/// archive holds can be judged before a byte of it is unpacked.
pub fn names(path: &Path, kind: Kind) -> Result<Vec<String>, String> {
    match kind {
        Kind::SevenZip => {
            let reader = open_7z(path)?;
            Ok(reader.archive().files.iter().map(|f| f.name.clone()).collect())
        }
        Kind::Zip => {
            let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
            let archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
            Ok(archive.file_names().map(str::to_string).collect())
        }
    }
}

/// One small file out of the archive, such as the PARAM.SFO that says which
/// game it holds, when that takes a moment. `None` when getting it would mean
/// unpacking much of the archive first, as it can in a solid 7z, where a file
/// is reached only by decoding everything packed before it.
pub fn read_small(path: &Path, kind: Kind, name: &str) -> Option<Vec<u8>> {
    // Decoded in a second or two.
    read_within(path, kind, name, 64 * 1024 * 1024)
}

/// `read_small`, with how much may be decoded ahead of the file to get it.
fn read_within(path: &Path, kind: Kind, name: &str, most_ahead: u64) -> Option<Vec<u8>> {
    // A PARAM.SFO is a couple of kilobytes and a meta.xml a few dozen.
    const LARGEST: u64 = 1024 * 1024;

    match kind {
        Kind::Zip => {
            let file = std::fs::File::open(path).ok()?;
            let mut archive = zip::ZipArchive::new(file).ok()?;
            let mut entry = archive.by_name(name).ok()?;
            if entry.size() > LARGEST {
                return None;
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).ok()?;
            Some(bytes)
        }
        Kind::SevenZip => {
            let mut reader = open_7z(path).ok()?;
            let archive = reader.archive();
            let at = archive.files.iter().position(|file| file.name == name)?;
            if archive.files[at].size > LARGEST {
                return None;
            }
            if archive.is_solid {
                let block = archive.stream_map.file_block_index.get(at).copied().flatten()?;
                let first = *archive.stream_map.block_first_file_index.get(block)?;
                let ahead: u64 = (first..at)
                    .filter(|&i| archive.stream_map.file_block_index[i] == Some(block))
                    .map(|i| archive.files[i].size)
                    .sum();
                if ahead > most_ahead {
                    return None;
                }
            }
            reader.read_file(name).ok()
        }
    }
}

#[derive(Debug)]
pub struct Cancelled;

#[derive(Debug)]
pub enum Failed {
    /// The archive couldn't be unpacked.
    Unpacking(String),
    /// All of it came out, but its folder couldn't be given its own name.
    Renaming(String),
}

/// How long a virus scanner or the search indexer gets to let go of a game
/// that was only now unpacked. One of its files can be 20 GB, and giving up
/// throws the whole game away.
const PATIENCE: Duration = Duration::from_secs(5 * 60);

/// What the folder an archive is unpacked into is called until all of it is
/// out. A part of a game can hold everything an import looks for, so one left
/// by Omoio being closed half way must never be taken for a whole game.
const PARTIAL: &str = ".omoio-part";

pub fn is_partial(folder: &Path) -> bool {
    folder.file_name().is_some_and(|name| name.to_string_lossy().ends_with(PARTIAL))
}

fn partial(folder: &Path) -> PathBuf {
    let mut name = folder.file_name().unwrap_or_default().to_os_string();
    name.push(PARTIAL);
    folder.with_file_name(name)
}

/// Unpacks into a folder of its own in `parent`, named after the archive,
/// and gives that folder once everything is in it.
pub fn unpack(
    path: &Path,
    kind: Kind,
    parent: &Path,
    name: &str,
    cancel: &Arc<AtomicBool>,
    progress: &mut dyn FnMut(u64),
) -> Result<Result<PathBuf, Cancelled>, Failed> {
    let dest = free_folder(parent, name);
    let part = partial(&dest);
    std::fs::create_dir_all(&part).map_err(|e| Failed::Unpacking(e.to_string()))?;
    let in_use = hold(&part);
    let outcome = extract(path, kind, &part, cancel, progress);
    drop(in_use);
    let outcome = match outcome {
        Ok(Ok(())) => give_its_name(&part, &dest, cancel, PATIENCE).map(|named| named.map(|()| dest)),
        Ok(Err(cancelled)) => Ok(Err(cancelled)),
        Err(why) => Err(Failed::Unpacking(why)),
    };
    if !matches!(outcome, Ok(Ok(_))) {
        let _ = std::fs::remove_dir_all(extended_length(&part));
    }
    outcome
}

/// Renames what was unpacked to `dest`, waiting for any program that has one
/// of its files open.
fn give_its_name(
    part: &Path,
    dest: &Path,
    cancel: &AtomicBool,
    patience: Duration,
) -> Result<Result<(), Cancelled>, Failed> {
    let started = Instant::now();
    let stopped = || cancel.load(Ordering::Relaxed);
    match move_folder_while(part, dest, || !stopped() && started.elapsed() < patience) {
        Ok(()) => Ok(Ok(())),
        Err(_) if stopped() => Ok(Err(Cancelled)),
        Err(why) => Err(Failed::Renaming(why.to_string())),
    }
}

/// Removes what an unpacking that Omoio was closed in the middle of left in
/// `parent`. One another Omoio is still filling can't be renamed (`hold`),
/// and is left.
pub fn clear_partial(parent: &Path) {
    for entry in std::fs::read_dir(parent).into_iter().flatten().flatten() {
        let left = entry.path();
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) || !is_partial(&left) {
            continue;
        }
        let going = partial(&left);
        if std::fs::rename(&left, &going).is_ok() {
            let _ = std::fs::remove_dir_all(extended_length(&going));
        }
    }
}

/// Keeps a folder from being renamed or removed while this is open.
fn hold(folder: &Path) -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_READ, FILE_SHARE_WRITE};
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(folder)
        .ok()
}

/// Unpacks into `dest`, calling `progress` with bytes written so far.
fn extract(
    path: &Path,
    kind: Kind,
    dest: &Path,
    cancel: &Arc<AtomicBool>,
    progress: &mut dyn FnMut(u64),
) -> Result<Result<(), Cancelled>, String> {
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;

    // Game dumps nest deeply enough to pass Windows' 260-character path limit:
    // one real archive reaches 283. Writing through the extended-length form of
    // the destination lifts that limit; the plain path is what we hand back.
    let write_root = extended_length(dest);
    let result = match kind {
        Kind::SevenZip => extract_7z(path, &write_root, cancel, progress),
        Kind::Zip => extract_zip(path, &write_root, cancel, progress),
    };

    // Whether the user stopped it or it failed, what is on disk is a partial
    // game. Take it away rather than leave it looking importable.
    match &result {
        Ok(Ok(())) => {}
        _ => {
            let _ = std::fs::remove_dir_all(dest);
        }
    }
    result
}

/// The decoder pulls from the archive in small reads. Straight off a file
/// handle that is one syscall each, which dominates the time on an archive
/// this size, so it reads through a large buffer instead.
fn open_7z(
    path: &Path,
) -> Result<sevenz_rust2::ArchiveReader<std::io::BufReader<std::fs::File>>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let buffered = std::io::BufReader::with_capacity(4 * 1024 * 1024, file);
    sevenz_rust2::ArchiveReader::new(buffered, sevenz_rust2::Password::empty())
        .map_err(|e| e.to_string())
}

fn extract_7z(
    path: &Path,
    dest: &Path,
    cancel: &Arc<AtomicBool>,
    progress: &mut dyn FnMut(u64),
) -> Result<Result<(), Cancelled>, String> {
    let mut reader = open_7z(path)?;

    let mut written: u64 = 0;
    let mut stopped = false;
    // Reported after the walk rather than raised inside it, so we never have to
    // build one of the archive crate's own error values just to stop.
    let mut failure: Option<String> = None;

    let walked = reader.for_each_entries(|entry, data| {
        if cancel.load(Ordering::Relaxed) {
            stopped = true;
            return Ok(false);
        }
        let Some(target) = safe_join(dest, entry.name()) else {
            return Ok(true);
        };
        if entry.is_directory() {
            let _ = std::fs::create_dir_all(&target);
            return Ok(true);
        }
        if let Some(parent) = target.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                failure = Some(e.to_string());
                return Ok(false);
            }
        }

        let mut file = match std::fs::File::create(&target) {
            Ok(file) => file,
            Err(e) => {
                failure = Some(e.to_string());
                return Ok(false);
            }
        };
        match copy_watching_cancel(data, &mut file, cancel, &mut written, progress) {
            Ok(Completed::Whole) => Ok(true),
            Ok(Completed::Stopped) => {
                stopped = true;
                Ok(false)
            }
            Err(e) => {
                failure = Some(e.to_string());
                Ok(false)
            }
        }
    });

    // Stopping on request outranks whatever the walk reported on its way out.
    if stopped {
        return Ok(Err(Cancelled));
    }
    if let Some(message) = failure {
        return Err(message);
    }
    walked.map_err(|e| e.to_string())?;
    Ok(Ok(()))
}

fn extract_zip(
    path: &Path,
    dest: &Path,
    cancel: &Arc<AtomicBool>,
    progress: &mut dyn FnMut(u64),
) -> Result<Result<(), Cancelled>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut written: u64 = 0;

    for i in 0..archive.len() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(Err(Cancelled));
        }
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        // enclosed_name already refuses anything that climbs out of the folder.
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        let Some(target) = safe_join(dest, &name.to_string_lossy()) else {
            continue;
        };
        if entry.is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = std::fs::File::create(&target).map_err(|e| e.to_string())?;
        match copy_watching_cancel(&mut entry, &mut out, cancel, &mut written, progress) {
            Ok(Completed::Whole) => {}
            Ok(Completed::Stopped) => return Ok(Err(Cancelled)),
            Err(e) => return Err(e.to_string()),
        }
    }

    Ok(Ok(()))
}

enum Completed {
    Whole,
    Stopped,
}

/// Copies in chunks so a single huge file inside the archive still reports
/// progress and can still be stopped partway through it.
fn copy_watching_cancel(
    from: &mut dyn Read,
    to: &mut dyn std::io::Write,
    cancel: &Arc<AtomicBool>,
    written: &mut u64,
    progress: &mut dyn FnMut(u64),
) -> std::io::Result<Completed> {
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(Completed::Stopped);
        }
        let read = from.read(&mut buffer)?;
        if read == 0 {
            return Ok(Completed::Whole);
        }
        to.write_all(&buffer[..read])?;
        *written += read as u64;
        progress(*written);
    }
}

/// The `\\?\` form of a path, which Windows exempts from its 260-character
/// limit. Canonicalising produces it; anything joined onto the result keeps it.
pub fn extended_length(path: &Path) -> PathBuf {
    if cfg!(windows) {
        std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    } else {
        path.to_path_buf()
    }
}

/// A folder in `parent` to unpack an archive called `name` into that nothing
/// uses yet: the name itself, then "name (2)", "name (3)" and so on. One
/// game's versions for two consoles often come in archives named alike.
fn free_folder(parent: &Path, name: &str) -> PathBuf {
    let free = |folder: &PathBuf| !folder.exists() && !partial(folder).exists();
    let first = parent.join(name);
    if free(&first) {
        return first;
    }
    (2..)
        .map(|n| parent.join(format!("{name} ({n})")))
        .find(free)
        .unwrap_or(first)
}

/// The .zip and .7z files a folder is mostly made of, by their size, for an
/// archive that held another one rather than the game. A game with a small
/// archive among its own files has none.
pub fn archives_inside(folder: &Path) -> Vec<PathBuf> {
    let mut archives = Vec::new();
    let (mut packed, mut rest) = (0u64, 0u64);
    let mut stack = vec![folder.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            let named = path.extension().is_some_and(|end| end.eq_ignore_ascii_case("zip") || end.eq_ignore_ascii_case("7z"));
            if named && detect_kind(&path).is_some() {
                packed += size;
                archives.push(path);
            } else {
                rest += size;
            }
        }
    }
    if packed > rest { archives } else { Vec::new() }
}

/// Keeps an archive from writing outside the folder we chose for it, however
/// its entries are named.
pub(crate) fn safe_join(dest: &Path, name: &str) -> Option<PathBuf> {
    let mut out = dest.to_path_buf();
    for part in name.split(['/', '\\']) {
        match part {
            "" | "." => continue,
            ".." => return None,
            _ if part.contains(':') => return None,
            _ => out.push(part),
        }
    }
    (out != dest).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_kind_from_the_file_itself() {
        let dir = std::env::temp_dir().join(format!("omoio-arc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let seven = dir.join("a.7z");
        std::fs::write(&seven, [0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C, 0, 0]).unwrap();
        assert_eq!(detect_kind(&seven), Some(Kind::SevenZip));

        // Named .7z but actually a zip: believe the bytes.
        let liar = dir.join("b.7z");
        std::fs::write(&liar, b"PK\x03\x04rest").unwrap();
        assert_eq!(detect_kind(&liar), Some(Kind::Zip));

        let neither = dir.join("c.7z");
        std::fs::write(&neither, b"just text here").unwrap();
        assert_eq!(detect_kind(&neither), None);

        let tiny = dir.join("d.7z");
        std::fs::write(&tiny, b"PK").unwrap();
        assert_eq!(detect_kind(&tiny), None);

        assert_eq!(detect_kind(Path::new("no-such-archive.7z")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_taken_folder_name_gets_a_number() {
        let dir = std::env::temp_dir().join(format!("omoio-free-{}", std::process::id()));
        let name = "Skylanders - Swap Force (Europe)";
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(free_folder(&dir, name), dir.join(name));

        std::fs::create_dir(dir.join(name)).unwrap();
        assert_eq!(free_folder(&dir, name), dir.join(format!("{name} (2)")));

        std::fs::create_dir(dir.join(format!("{name} (2)"))).unwrap();
        assert_eq!(free_folder(&dir, name), dir.join(format!("{name} (3)")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_archive_that_held_another_is_told_from_a_game_with_one() {
        let dir = std::env::temp_dir().join(format!("omoio-nested-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let folder = dir.join("Giants");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("read me.txt"), b"hi").unwrap();
        assert!(archives_inside(&folder).is_empty());

        let inner = folder.join("Giants.ZIP");
        std::fs::write(&inner, b"PK\x03\x04 and the game").unwrap();
        assert_eq!(archives_inside(&dir), [inner.clone()], "found below the top as well");
        std::fs::write(dir.join("Giants.7z"), b"not an archive").unwrap();
        assert_eq!(archives_inside(&dir), [inner], "by its bytes, not its name");

        std::fs::write(folder.join("EBOOT.BIN"), [0; 500]).unwrap();
        assert!(archives_inside(&dir).is_empty(), "a game's own small archive");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Reads a real archive's index. Archives are not committed, so point this
    /// at one to run it:
    ///   set OMOIO_ARCHIVE=D:\dumps\game.7z
    ///   cargo test real_archive -- --ignored --nocapture
    #[test]
    #[ignore = "needs OMOIO_ARCHIVE pointing at a real archive"]
    fn reads_a_real_archive_index() {
        let path = std::env::var("OMOIO_ARCHIVE").expect("set OMOIO_ARCHIVE");
        let path = Path::new(&path);
        let kind = detect_kind(path).expect("should recognise the archive");
        let size = unpacked_size(path, kind).expect("should read the index");
        println!("kind:     {kind:?}");
        println!("unpacked: {size} bytes ({:.1} GB)", size as f64 / 1024f64.powi(3));
        assert!(size > 0);
    }

    /// Unpacks a real archive far enough to prove progress is reported, then
    /// stops it and checks nothing is left behind. Same setup as above:
    ///   cargo test stops_and_cleans_up -- --ignored --nocapture
    #[test]
    #[ignore = "needs OMOIO_ARCHIVE pointing at a real archive"]
    fn stops_and_cleans_up_when_cancelled() {
        let path = std::env::var("OMOIO_ARCHIVE").expect("set OMOIO_ARCHIVE");
        let path = Path::new(&path);
        let kind = detect_kind(path).unwrap();
        let dest = std::env::temp_dir().join(format!("omoio-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dest);

        let stop_after: u64 = std::env::var("OMOIO_STOP_AFTER_MB")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(200)
            * 1024
            * 1024;

        let cancel = Arc::new(AtomicBool::new(false));
        let stopper = cancel.clone();
        let mut furthest = 0u64;
        let mut updates = 0u32;
        let started = std::time::Instant::now();

        let outcome = extract(path, kind, &dest, &cancel, &mut |done| {
            furthest = done;
            updates += 1;
            if done > stop_after {
                stopper.store(true, Ordering::Relaxed);
            }
        })
        .expect("extraction itself should not fail");

        let elapsed = started.elapsed().as_secs_f64();
        println!(
            "progress updates: {updates}, furthest: {furthest} bytes, {:.1}s, {:.1} MB/s",
            elapsed,
            furthest as f64 / 1024.0 / 1024.0 / elapsed,
        );
        assert!(outcome.is_err(), "should report that it was stopped");
        assert!(updates > 1, "should report progress as it goes");
        assert!(furthest > stop_after, "should have unpacked something first");
        assert!(!dest.exists(), "a stopped extraction should leave nothing behind");
    }

    /// Unpacks a real archive all the way and checks a game comes out of it.
    /// Slow and needs room on disk, so it only runs when asked:
    ///   set OMOIO_ARCHIVE=D:\dumps\game.7z
    ///   set OMOIO_EXTRACT_TO=D:\PS3 Games
    ///   cargo test --release unpacks_a_real_archive -- --ignored --nocapture
    #[test]
    #[ignore = "needs OMOIO_ARCHIVE and OMOIO_EXTRACT_TO"]
    fn unpacks_a_real_archive_completely() {
        let archive = std::env::var("OMOIO_ARCHIVE").expect("set OMOIO_ARCHIVE");
        let into = std::env::var("OMOIO_EXTRACT_TO").expect("set OMOIO_EXTRACT_TO");
        let archive = Path::new(&archive);
        let kind = detect_kind(archive).unwrap();
        let expected = unpacked_size(archive, kind).unwrap();

        let dest = Path::new(&into).join(archive.file_stem().unwrap());
        let _ = std::fs::remove_dir_all(&dest);

        let cancel = Arc::new(AtomicBool::new(false));
        let mut written = 0u64;
        let started = std::time::Instant::now();
        extract(archive, kind, &dest, &cancel, &mut |done| written = done)
            .expect("extraction should succeed")
            .expect("should not report being cancelled");
        let elapsed = started.elapsed().as_secs_f64();

        println!(
            "unpacked {written} of {expected} bytes in {:.0}s ({:.1} MB/s)",
            elapsed,
            written as f64 / 1024.0 / 1024.0 / elapsed
        );
        assert_eq!(written, expected, "should unpack every byte the index promised");

        let game = crate::import::identify(&dest).expect("a game should come out of it");
        println!("game: {} {} v{}", game.title_id, game.title, game.version.as_deref().unwrap_or("-"));
        println!("root: {}", game.path.display());
        println!("beside the dump: {} bytes", expected - game.size_bytes);

        // The game measures a little under the archive as a whole: readmes and
        // the like sit beside the dump rather than inside it, and the library
        // should report the game's size, not the download's.
        assert!(game.size_bytes > 0, "the game should have a size");
        assert!(
            game.size_bytes <= expected,
            "the dump cannot be larger than the archive it came out of"
        );
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("omoio-small-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_small_file_comes_out_of_a_zip_without_unpacking_the_rest() {
        use std::io::Write;
        let dir = scratch("zip");
        let path = dir.join("game.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("Game/PS3_GAME/USRDIR/EBOOT.BIN", options).unwrap();
        zip.write_all(&[0; 4096]).unwrap();
        zip.start_file("Game/PS3_GAME/PARAM.SFO", options).unwrap();
        zip.write_all(b"sfo").unwrap();
        zip.finish().unwrap();

        assert_eq!(read_small(&path, Kind::Zip, "Game/PS3_GAME/PARAM.SFO").as_deref(), Some(&b"sfo"[..]));
        assert_eq!(read_small(&path, Kind::Zip, "Game/PS3_GAME/ICON0.PNG"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_part_of_a_game_is_never_taken_for_a_whole_one() {
        use std::io::Write;
        let dir = scratch("unpack");
        let path = dir.join("Game.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        for file in ["PS3_GAME/PARAM.SFO", "PS3_GAME/USRDIR/EBOOT.BIN", "PS3_GAME/USRDIR/DATA.BIN"] {
            zip.start_file(file, options).unwrap();
            zip.write_all(&[7; 4096]).unwrap();
        }
        zip.finish().unwrap();
        let games = dir.join("games");
        let found = || crate::import::find_dumps(&games, &AtomicBool::new(false), &mut |_| {});
        let cancel = Arc::new(AtomicBool::new(false));

        // What is on disk while it unpacks is what a power cut would leave.
        let mut looked = 0;
        let dest = unpack(&path, Kind::Zip, &games, "Game", &cancel, &mut |_| {
            looked += 1;
            assert_eq!(found(), Vec::<PathBuf>::new());
            clear_partial(&games);
        });
        assert!(looked > 0);
        let dest = dest.unwrap().unwrap();
        assert_eq!(dest, games.join("Game"));
        assert!(dest.join("PS3_GAME").join("USRDIR").join("DATA.BIN").is_file());
        assert_eq!(found(), [dest.clone()]);

        // One left by Omoio closing half way goes, and nothing else does.
        let left = games.join("Other.omoio-part");
        std::fs::create_dir_all(left.join("PS3_GAME")).unwrap();
        std::fs::write(left.join("PS3_GAME").join("PARAM.SFO"), b"x").unwrap();
        assert_eq!(found(), [dest.clone()]);
        clear_partial(&games);
        assert_eq!(std::fs::read_dir(&games).unwrap().count(), 1);

        // Damaged, or stopped on the way, it leaves nothing.
        let mut damaged = std::fs::read(&path).unwrap();
        damaged[40..60].fill(0xff);
        let broken = dir.join("Broken.zip");
        std::fs::write(&broken, damaged).unwrap();
        assert!(unpack(&broken, Kind::Zip, &games, "Broken", &cancel, &mut |_| {}).is_err());
        cancel.store(true, Ordering::Relaxed);
        assert!(unpack(&path, Kind::Zip, &games, "Game", &cancel, &mut |_| {}).unwrap().is_err());
        assert_eq!(std::fs::read_dir(&games).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Windows renames no folder while anything has a file in it open, and a
    /// virus scanner can take its time over a large one.
    #[test]
    fn a_game_another_program_still_reads_is_waited_for() {
        use std::io::Write;
        let dir = scratch("scanned");
        let path = dir.join("Game.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.start_file("DATA.BIN", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(&[7; 4096]).unwrap();
        zip.finish().unwrap();
        let games = dir.join("games");
        let cancel = Arc::new(AtomicBool::new(false));

        // Longer than `move_folder` tries for.
        let mut scanner = None;
        let dest = unpack(&path, Kind::Zip, &games, "Game", &cancel, &mut |_| {
            scanner.get_or_insert_with(|| {
                let open = std::fs::File::open(games.join("Game.omoio-part").join("DATA.BIN")).unwrap();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(7));
                    drop(open);
                })
            });
        });
        assert!(scanner.is_some());
        assert_eq!(std::fs::read(dest.unwrap().unwrap().join("DATA.BIN")).unwrap(), [7; 4096]);

        // Given up on, it isn't called a damaged archive, and Cancel ends the wait.
        let part = games.join("Other.omoio-part");
        std::fs::create_dir_all(&part).unwrap();
        let open = std::fs::File::create(part.join("DATA.BIN")).unwrap();
        let named = |patience| give_its_name(&part, &games.join("Other"), &cancel, patience);
        assert!(matches!(named(Duration::ZERO), Err(Failed::Renaming(_))));
        cancel.store(true, Ordering::Relaxed);
        assert!(matches!(named(PATIENCE), Ok(Err(Cancelled))));
        drop(open);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// In a solid 7z a file is reached by decoding everything packed before
    /// it, so one sitting behind the game's data is not worth the wait.
    #[test]
    fn a_small_file_comes_out_of_a_solid_7z_only_when_little_is_ahead_of_it() {
        let dir = scratch("7z");
        let path = dir.join("game.7z");
        let mut writer = sevenz_rust2::ArchiveWriter::create(&path).unwrap();
        writer
            .push_archive_entries(
                vec![
                    sevenz_rust2::ArchiveEntry::new_file("Game/PS3_GAME/PARAM.SFO"),
                    sevenz_rust2::ArchiveEntry::new_file("Game/PS3_GAME/USRDIR/EBOOT.BIN"),
                    sevenz_rust2::ArchiveEntry::new_file("Game/meta/meta.xml"),
                ],
                [&b"sfo"[..], &[7u8; 4096][..], &b"<menu/>"[..]]
                    .into_iter()
                    .map(sevenz_rust2::SourceReader::new)
                    .collect(),
            )
            .unwrap();
        writer.finish().unwrap();
        assert!(open_7z(&path).unwrap().archive().is_solid);

        assert_eq!(read_within(&path, Kind::SevenZip, "Game/PS3_GAME/PARAM.SFO", 1024).as_deref(), Some(&b"sfo"[..]));
        assert_eq!(read_within(&path, Kind::SevenZip, "Game/meta/meta.xml", 1024), None, "4 KB ahead of it");
        assert_eq!(read_within(&path, Kind::SevenZip, "Game/meta/meta.xml", 8192).as_deref(), Some(&b"<menu/>"[..]));
        assert_eq!(read_small(&path, Kind::SevenZip, "nothing.txt"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_entries_that_escape_the_destination() {
        let dest = Path::new("C:\\games\\out");
        assert_eq!(safe_join(dest, "..\\..\\evil.exe"), None);
        assert_eq!(safe_join(dest, "a/../../evil.exe"), None);
        assert_eq!(safe_join(dest, "C:\\Windows\\evil.exe"), None);
        assert_eq!(safe_join(dest, ""), None);
    }

    #[test]
    fn joins_ordinary_entries_below_the_destination() {
        let dest = Path::new("C:\\games\\out");
        assert_eq!(
            safe_join(dest, "PS3_GAME/USRDIR/EBOOT.BIN"),
            Some(dest.join("PS3_GAME").join("USRDIR").join("EBOOT.BIN"))
        );
        assert_eq!(
            safe_join(dest, "PS3_GAME\\PARAM.SFO"),
            Some(dest.join("PS3_GAME").join("PARAM.SFO"))
        );
        assert_eq!(safe_join(dest, "./PS3_DISC.SFB"), Some(dest.join("PS3_DISC.SFB")));
    }
}
