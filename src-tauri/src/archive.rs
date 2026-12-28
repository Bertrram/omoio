//! Unpacking a compressed dump, or a 3DS package.
//!
//! These archives run to 19 GB, so extraction reports progress as it goes and
//! stops when asked. Stopping leaves nothing behind: a half-unpacked game is
//! not something the user should have to clean up.

use crate::core::ctr;
use crate::core::files::{in_use, move_folder, move_folder_while};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    SevenZip,
    Zip,
    /// A 3DS game's package (.cia), which holds its program as it is, among
    /// what the console installs it with. Azahar plays the program only once
    /// the package is installed or, as here, taken out of it.
    Package,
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
        (ctr::kind(&mut file) == Some(ctr::Kind::Package)).then_some(Kind::Package)
    }
}

/// Total unpacked size, read from the archive's index before extracting, so
/// progress is a real percentage and we can check the disk first.
pub fn unpacked_size(path: &Path, kind: Kind) -> Result<u64, String> {
    Ok(files(path, kind)?.iter().map(|file| file.size).sum())
}

/// A file that comes out of an archive.
struct Packed {
    /// Its path inside.
    name: String,
    size: u64,
    /// The checksum the archive holds for it. A package has none.
    crc: Option<u32>,
}

/// Every file that comes out of the archive, from its index.
fn files(path: &Path, kind: Kind) -> Result<Vec<Packed>, String> {
    let mut found: Vec<Packed> = match kind {
        Kind::SevenZip => {
            let reader = open_7z(path)?;
            let files = reader.archive().files.iter().filter(|f| !f.is_directory());
            // A 7z holds no checksum for an empty file, whose own is 0.
            let crc = |f: &sevenz_rust2::ArchiveEntry| (f.has_crc || f.size == 0).then_some(f.crc as u32);
            files.map(|f| Packed { name: f.name.clone(), size: f.size, crc: crc(f) }).collect()
        }
        Kind::Zip => {
            let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
            let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
            let mut found = Vec::new();
            for i in 0..archive.len() {
                let entry = archive.by_index(i).map_err(|e| e.to_string())?;
                if !entry.is_dir() {
                    found.push(Packed { name: entry.name().to_string(), size: entry.size(), crc: Some(entry.crc32()) });
                }
            }
            found
        }
        Kind::Package => vec![Packed { name: program_name(path), size: program(path)?.1.size, crc: None }],
    };
    found.retain(|file| !is_mac_leftover(&file.name));
    Ok(found)
}

/// The folder in `parent` this archive was unpacked into before, under
/// `name` or a number after it, when every file in it is still as it came
/// out. Removing a game from the library leaves its files, so importing its
/// archive again put a second copy of it all on the drive.
///
/// The files are read through, since every GameCube disc image is the same
/// size, and two games often come in archives named alike. `progress` gets
/// the bytes read.
pub fn unpacked_before(
    path: &Path,
    kind: Kind,
    parent: &Path,
    name: &str,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<Option<PathBuf>, Cancelled> {
    let files = files(path, kind).unwrap_or_default();
    if files.is_empty() {
        return Ok(None);
    }
    for folder in folders_named(parent, name) {
        let root = extended_length(&folder);
        let there = |file: &Packed| {
            let held = safe_join(&root, &file.name)?;
            std::fs::metadata(&held).is_ok_and(|now| now.is_file() && now.len() == file.size).then_some(held)
        };
        let held: Option<Vec<PathBuf>> = files.iter().map(there).collect();
        if let Some(held) = held {
            if as_packed(path, kind, &files, &held, cancel, progress)? {
                return Ok(Some(folder));
            }
        }
    }
    Ok(None)
}

/// Whether each of `held` holds what the archive has for it. Where that
/// can't be told, it doesn't.
fn as_packed(
    path: &Path,
    kind: Kind,
    files: &[Packed],
    held: &[PathBuf],
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<bool, Cancelled> {
    let mut done = 0;
    for (file, held) in files.iter().zip(held) {
        let packed = match file.crc {
            None if kind == Kind::Package => match open_program(path) {
                Ok(mut program) => checksum(&mut program, cancel, &mut |_| {})?,
                Err(_) => None,
            },
            crc => crc,
        };
        let Ok(mut now) = std::fs::File::open(held) else {
            return Ok(false);
        };
        let now = checksum(&mut now, cancel, &mut |read| {
            done += read;
            progress(done);
        })?;
        if packed.is_none() || packed != now {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The checksum a zip and a 7z keep of each file, or `None` for one that
/// can't be read to its end.
fn checksum(from: &mut dyn Read, cancel: &AtomicBool, read: &mut dyn FnMut(u64)) -> Result<Option<u32>, Cancelled> {
    let mut crc = flate2::Crc::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Cancelled);
        }
        match from.read(&mut buffer) {
            Ok(0) => return Ok(Some(crc.sum())),
            Ok(count) => {
                crc.update(&buffer[..count]);
                read(count as u64);
            }
            Err(_) => return Ok(None),
        }
    }
}

/// Whether a file or folder is what a Mac leaves beside the player's own: a
/// "._" file for each one, kept in a __MACOSX folder in a zip. It is named
/// like the game's image, and was counted as a second one.
pub fn is_mac_leftover(name: &str) -> bool {
    let mut parts = name.split(['/', '\\']).filter(|part| !part.is_empty());
    parts.clone().any(|part| part == "__MACOSX") || parts.next_back().is_some_and(|file| file.starts_with("._"))
}

/// The path of every file inside, read from the archive's index, so what an
/// archive holds can be judged before a byte of it is unpacked.
pub fn names(path: &Path, kind: Kind) -> Result<Vec<String>, String> {
    match kind {
        Kind::SevenZip => {
            let reader = open_7z(path)?;
            Ok(reader.archive().files.iter().map(|f| f.name.clone()).filter(|name| !is_mac_leftover(name)).collect())
        }
        Kind::Zip => {
            let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
            let archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
            Ok(archive.file_names().filter(|name| !is_mac_leftover(name)).map(str::to_string).collect())
        }
        Kind::Package => Ok(vec![program_name(path)]),
    }
}

/// Something in an archive or a folder, as it is told of before any of it is
/// let in.
pub struct Entry {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
    /// A link to somewhere else, or anything else that is no plain file.
    pub is_link: bool,
}

/// Everything an archive says it holds, folders and links too, for one that
/// must be judged before a byte of it is unpacked.
pub fn listing(path: &Path, kind: Kind) -> Result<Vec<Entry>, String> {
    let mut found = Vec::new();
    match kind {
        Kind::SevenZip => {
            // Windows' own mark for a link, and the Unix file type 7-Zip
            // keeps in the upper half when it says there is one.
            const REPARSE_POINT: u32 = 0x400;
            const HAS_UNIX: u32 = 0x8000;
            let is_link = |entry: &sevenz_rust2::ArchiveEntry| {
                let marks = if entry.has_windows_attributes { entry.windows_attributes } else { 0 };
                let unix = (marks & HAS_UNIX != 0).then_some((marks >> 16) & 0o170000);
                marks & REPARSE_POINT != 0 || unix.is_some_and(|unix| ![0, 0o040000, 0o100000].contains(&unix)) || entry.is_anti_item
            };
            for entry in &open_7z(path)?.archive().files {
                found.push(Entry { name: entry.name.clone(), size: entry.size, is_dir: entry.is_directory, is_link: is_link(entry) });
            }
        }
        Kind::Zip => {
            let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
            let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
            for i in 0..archive.len() {
                let entry = archive.by_index(i).map_err(|e| e.to_string())?;
                found.push(Entry { name: entry.name().to_string(), size: entry.size(), is_dir: entry.is_dir(), is_link: entry.is_symlink() });
            }
        }
        Kind::Package => return Err("a package".to_string()),
    }
    found.retain(|entry| !is_mac_leftover(&entry.name));
    Ok(found)
}

/// The path of an archive's file below one of its folders, `None` for one
/// outside it. No folder is all of it.
pub fn below(name: &str, folder: &str) -> Option<String> {
    let real = |part: &&str| !part.is_empty() && *part != ".";
    let mut parts = name.split(['/', '\\']).filter(real);
    for wanted in folder.split('/').filter(real) {
        if !parts.next()?.eq_ignore_ascii_case(wanted) {
            return None;
        }
    }
    Some(parts.collect::<Vec<_>>().join("/"))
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
        Kind::Package => None,
        Kind::Zip => {
            let file = std::fs::File::open(path).ok()?;
            let mut archive = zip::ZipArchive::new(file).ok()?;
            let mut entry = archive.by_name(name).ok()?;
            if entry.size() > LARGEST {
                return None;
            }
            let mut bytes = Vec::new();
            // It may hold more than it says.
            (&mut entry).take(LARGEST).read_to_end(&mut bytes).ok()?;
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

/// The first `count` bytes of a file in the archive, however large the file
/// is. `None` when it isn't the first one in its part of a 7z, since what is
/// packed before it would have to be decoded to reach it.
pub fn read_start(path: &Path, kind: Kind, name: &str, count: usize) -> Option<Vec<u8>> {
    let mut start = Vec::new();
    match kind {
        Kind::Package => return None,
        Kind::Zip => {
            let mut archive = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
            let entry = archive.by_name(name).ok()?;
            entry.take(count as u64).read_to_end(&mut start).ok()?;
        }
        Kind::SevenZip => {
            let index = open_7z(path).ok()?;
            let archive = index.archive();
            let at = archive.files.iter().position(|file| file.name == name)?;
            let block = archive.stream_map.file_block_index.get(at).copied().flatten()?;
            if archive.stream_map.block_first_file_index.get(block) != Some(&at) {
                return None;
            }
            let password = sevenz_rust2::Password::empty();
            let mut file = std::io::BufReader::new(std::fs::File::open(path).ok()?);
            sevenz_rust2::BlockDecoder::new(1, block, archive, &password, &mut file)
                .for_each_entries(&mut |_, data| {
                    data.take(count as u64).read_to_end(&mut start)?;
                    Ok(false)
                })
                .ok()?;
        }
    }
    Some(start)
}

#[derive(Debug)]
pub struct Cancelled;

/// Why an archive didn't unpack. They are told apart because they ask
/// different things of the player: another copy of the archive, a look at
/// the drive it unpacks to, or some patience.
#[derive(Debug)]
pub enum Failure {
    Archive(String),
    Drive(std::io::Error),
    /// All of it came out, but another program kept its files open, so its
    /// folder couldn't be given its own name.
    InUse(String),
}

/// How long a virus scanner or the search indexer gets to let go of a game
/// that was only now unpacked. A disc image of 25 GB on a slow drive takes
/// one some minutes to read, and giving up throws the whole game away.
pub(crate) const PATIENCE: Duration = Duration::from_secs(15 * 60);

/// What the folder an archive is unpacked into is called until all of it is
/// out. A part of a game can hold everything an import looks for, so one left
/// by Omoio being closed half way must never be taken for a whole game.
const PARTIAL: &str = ".omoio-part";

pub fn is_partial(folder: &Path) -> bool {
    folder.file_name().is_some_and(|name| name.to_string_lossy().ends_with(PARTIAL))
}

pub(crate) fn partial(folder: &Path) -> PathBuf {
    let mut name = folder.file_name().unwrap_or_default().to_os_string();
    name.push(PARTIAL);
    folder.with_file_name(name)
}

/// Unpacks into a folder of its own in `parent`, named after the archive,
/// and gives that folder once everything is in it. The folder is in `note`
/// while it is a part (leftovers.rs), so one that Omoio was closed in the
/// middle of goes at a later start. Whole, it is there by its own name until
/// the caller has done something with it.
pub fn unpack(
    path: &Path,
    kind: Kind,
    parent: &Path,
    name: &str,
    note: &Path,
    cancel: &Arc<AtomicBool>,
    progress: &mut dyn FnMut(u64),
) -> Result<Result<PathBuf, Cancelled>, Failure> {
    let dest = free_folder(parent, name);
    let part = partial(&dest);
    std::fs::create_dir_all(&part).map_err(Failure::Drive)?;
    crate::leftovers::add(note, &part);
    let in_use = hold(&part);
    let outcome = extract(path, kind, &part, cancel, progress);
    #[cfg(target_os = "linux")]
    if matches!(outcome, Ok(Ok(()))) {
        spell_as_the_emulators_look(&part);
    }
    drop(in_use);
    let outcome = match outcome {
        Ok(Ok(())) => give_its_name(&part, dest, name, cancel, PATIENCE),
        Ok(Err(cancelled)) => Ok(Err(cancelled)),
        Err(why) => Err(why),
    };
    if let Ok(Ok(whole)) = &outcome {
        crate::leftovers::add(note, whole);
    }
    // Renamed, it is only forgotten.
    crate::leftovers::remove(note, &part);
    outcome
}

/// Spells the folders and files an emulator opens by name the way it asks
/// for them, in what Omoio itself has unpacked, at its top or one folder
/// down, where the game is looked for. A dump made on Windows may have
/// `Ps3_Game` or `Code`, which Omoio finds in any case (`core::files`) but
/// RPCS3, Cemu and Dolphin on Linux don't. A player's own folder is never
/// renamed.
#[cfg(target_os = "linux")]
fn spell_as_the_emulators_look(unpacked: &Path) {
    use crate::core::files::any_case;
    let spell = |folder: &Path, inside: &str| {
        let mut at = folder.to_path_buf();
        for part in inside.split('/') {
            let found = any_case(&at, part);
            let wanted = at.join(part);
            if found != wanted && std::fs::symlink_metadata(&found).is_ok() {
                let _ = std::fs::rename(&found, &wanted);
            }
            at = wanted;
        }
    };
    let there = |folder: &Path, inside: &str| any_case(folder, inside).exists();
    let inner = std::fs::read_dir(unpacked).into_iter().flatten().flatten().map(|entry| entry.path());
    for folder in std::iter::once(unpacked.to_path_buf()).chain(inner.filter(|path| path.is_dir())) {
        let mut spelled: Vec<&str> = Vec::new();
        if there(&folder, "PS3_GAME") {
            spelled.extend(["PS3_DISC.SFB", "PS3_GAME/PARAM.SFO", "PS3_GAME/ICON0.PNG", "PS3_GAME/USRDIR/EBOOT.BIN"]);
            spelled.push("PS3_GAME/TROPDIR");
        } else if there(&folder, "USRDIR/EBOOT.BIN") {
            spelled.extend(["PARAM.SFO", "ICON0.PNG", "USRDIR/EBOOT.BIN", "TROPDIR"]);
        }
        if ["code", "content", "meta"].iter().all(|part| there(&folder, part)) {
            spelled.extend(["code", "content", "meta/meta.xml"]);
        }
        if there(&folder, "sys/main.dol") {
            spelled.extend(["sys/main.dol", "sys/boot.bin", "files"]);
        }
        for inside in spelled {
            spell(&folder, inside);
        }
    }
}

/// Renames what was unpacked to `dest`, waiting for any program that has one
/// of its files open. Should something else have taken that name meanwhile,
/// the next free one is given.
fn give_its_name(
    part: &Path,
    mut dest: PathBuf,
    name: &str,
    cancel: &AtomicBool,
    patience: Duration,
) -> Result<Result<PathBuf, Cancelled>, Failure> {
    let started = Instant::now();
    let stopped = || cancel.load(Ordering::Relaxed);
    let patient = || started.elapsed() < patience;
    loop {
        if stopped() {
            return Ok(Err(Cancelled));
        }
        if dest.exists() {
            dest = free_folder(part.parent().unwrap_or(part), name);
        }
        match move_folder_while(part, &dest, || !stopped() && !dest.exists() && patient()) {
            Ok(()) => return Ok(Ok(dest)),
            Err(_) if stopped() || (dest.exists() && patient()) => {}
            Err(why) if in_use(&why) => return Err(Failure::InUse(why.to_string())),
            Err(why) => return Err(Failure::Drive(why)),
        }
    }
}

/// Makes a whole folder a part again, for one that is only on the way to a
/// game, and gives its new place. It keeps its name when another program has
/// it open.
pub fn as_part(folder: &Path) -> PathBuf {
    let part = partial(folder);
    match move_folder(folder, &part) {
        Ok(()) => part,
        Err(_) => folder.to_path_buf(),
    }
}

/// Removes a part an unpacking that Omoio was closed in the middle of left.
/// One another Omoio is still filling can't be renamed (`hold`), and is
/// left. Says whether it was free to go.
pub fn clear(left: &Path) -> bool {
    #[cfg(target_os = "linux")]
    let Some(_ours) = locked(left, libc::LOCK_EX) else {
        return false;
    };
    let going = partial(left);
    let free = std::fs::rename(left, &going).is_ok();
    if free {
        let _ = std::fs::remove_dir_all(extended_length(&going));
    }
    free
}

/// `clear` for every part in `parent`.
pub fn clear_partial(parent: &Path) {
    for entry in std::fs::read_dir(parent).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) && is_partial(&entry.path()) {
            clear(&entry.path());
        }
    }
}

/// Keeps a folder from being cleared while this is open. Linux renames and
/// removes a folder held open, so it is locked, and `clear` asks for the lock.
#[cfg(target_os = "linux")]
fn hold(folder: &Path) -> Option<std::fs::File> {
    locked(folder, libc::LOCK_SH)
}

#[cfg(target_os = "linux")]
fn locked(folder: &Path, how: i32) -> Option<std::fs::File> {
    use std::os::fd::AsRawFd;
    let open = std::fs::File::open(folder).ok()?;
    // SAFETY: a lock on a descriptor this owns, let go as it is closed.
    (unsafe { libc::flock(open.as_raw_fd(), how | libc::LOCK_NB) } == 0).then_some(open)
}

/// The same on Windows.
#[cfg(windows)]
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
pub(crate) fn extract(
    path: &Path,
    kind: Kind,
    dest: &Path,
    cancel: &Arc<AtomicBool>,
    progress: &mut dyn FnMut(u64),
) -> Result<Result<(), Cancelled>, Failure> {
    extract_folder(path, kind, "", dest, cancel, progress)
}

/// `extract`, for one folder of the archive and nothing beside it.
pub(crate) fn extract_folder(
    path: &Path,
    kind: Kind,
    folder: &str,
    dest: &Path,
    cancel: &Arc<AtomicBool>,
    progress: &mut dyn FnMut(u64),
) -> Result<Result<(), Cancelled>, Failure> {
    std::fs::create_dir_all(dest).map_err(Failure::Drive)?;

    // Game dumps nest deeply enough to pass Windows' 260-character path limit:
    // one real archive reaches 283. Writing through the extended-length form of
    // the destination lifts that limit; the plain path is what we hand back.
    let write_root = extended_length(dest);
    let result = match kind {
        Kind::SevenZip => extract_7z(path, folder, &write_root, cancel, progress),
        Kind::Zip => extract_zip(path, folder, &write_root, cancel, progress),
        Kind::Package => extract_program(path, &write_root, cancel, progress),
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
    folder: &str,
    dest: &Path,
    cancel: &Arc<AtomicBool>,
    progress: &mut dyn FnMut(u64),
) -> Result<Result<(), Cancelled>, Failure> {
    let mut reader = open_7z(path).map_err(Failure::Archive)?;

    let mut written: u64 = 0;
    let mut stopped = false;
    // Reported after the walk rather than raised inside it, so we never have to
    // build one of the archive crate's own error values just to stop.
    let mut failure: Option<Failure> = None;

    let walked = reader.for_each_entries(|entry, data| {
        // `Ok(false)` ends only the block being read, and a large archive has
        // several (sevenz-rust2 0.22.2, `ArchiveReader::for_each_entries`).
        if failure.is_some() {
            return Ok(false);
        }
        if cancel.load(Ordering::Relaxed) {
            stopped = true;
            return Ok(false);
        }
        let Some(target) = place_of(entry.name(), folder, dest) else {
            // Read past: the next file in the block starts where this one's
            // bytes end, and would otherwise get them.
            return match copy_watching_cancel(data, &mut std::io::sink(), cancel, &mut 0, &mut |_| {}) {
                Ok(Completed::Whole) => Ok(true),
                Ok(Completed::Stopped) => {
                    stopped = true;
                    Ok(false)
                }
                Err(why) => {
                    failure = Some(why);
                    Ok(false)
                }
            };
        };
        if entry.is_directory() {
            let _ = std::fs::create_dir_all(&target);
            return Ok(true);
        }
        if let Some(parent) = target.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                failure = Some(Failure::Drive(e));
                return Ok(false);
            }
        }

        let mut file = match std::fs::File::create(&target) {
            Ok(file) => file,
            Err(e) => {
                failure = Some(Failure::Drive(e));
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
                failure = Some(e);
                Ok(false)
            }
        }
    });

    // Stopping on request outranks whatever the walk reported on its way out.
    if stopped {
        return Ok(Err(Cancelled));
    }
    if let Some(failure) = failure {
        return Err(failure);
    }
    walked.map_err(|e| Failure::Archive(e.to_string()))?;
    Ok(Ok(()))
}

fn extract_zip(
    path: &Path,
    folder: &str,
    dest: &Path,
    cancel: &Arc<AtomicBool>,
    progress: &mut dyn FnMut(u64),
) -> Result<Result<(), Cancelled>, Failure> {
    let file = std::fs::File::open(path).map_err(|e| Failure::Archive(e.to_string()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| Failure::Archive(e.to_string()))?;
    let mut written: u64 = 0;

    for i in 0..archive.len() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(Err(Cancelled));
        }
        let mut entry = archive.by_index(i).map_err(|e| Failure::Archive(e.to_string()))?;
        let Some(target) = place_of(entry.name(), folder, dest) else {
            continue;
        };
        if entry.is_dir() {
            std::fs::create_dir_all(&target).map_err(Failure::Drive)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(Failure::Drive)?;
        }
        let mut out = std::fs::File::create(&target).map_err(Failure::Drive)?;
        match copy_watching_cancel(&mut entry, &mut out, cancel, &mut written, progress) {
            Ok(Completed::Whole) => {}
            Ok(Completed::Stopped) => return Ok(Err(Cancelled)),
            Err(e) => return Err(e),
        }
    }

    Ok(Ok(()))
}

/// Where a file of the archive is unpacked to, `None` for one that isn't.
fn place_of(name: &str, folder: &str, dest: &Path) -> Option<PathBuf> {
    if is_mac_leftover(name) {
        return None;
    }
    let inside = below(name, folder).filter(|inside| folder.is_empty() || !inside.is_empty())?;
    let place = safe_join(dest, &inside);
    if place.is_none() {
        crate::omoio_log::line(&format!("Import: left {name:?} out of an archive: its name leads outside the game's folder"));
    }
    place
}

/// A package's program, and the package open to read it from.
fn program(package: &Path) -> Result<(std::fs::File, ctr::Part), String> {
    let mut file = std::fs::File::open(package).map_err(|e| e.to_string())?;
    let part = ctr::read(&mut file)?.program;
    Ok((file, part))
}

/// A package's program, to be read from its start to its end.
fn open_program(package: &Path) -> Result<std::io::Take<std::fs::File>, String> {
    let (mut file, part) = program(package)?;
    file.seek(SeekFrom::Start(part.at)).map_err(|e| e.to_string())?;
    Ok(file.take(part.size))
}

fn program_name(package: &Path) -> String {
    let stem = package.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    format!("{stem}.cxi")
}

/// Copies a package's program out as a file of its own, byte for byte.
fn extract_program(
    package: &Path,
    dest: &Path,
    cancel: &Arc<AtomicBool>,
    progress: &mut dyn FnMut(u64),
) -> Result<Result<(), Cancelled>, Failure> {
    let mut whole = open_program(package).map_err(Failure::Archive)?;
    let size = whole.limit();
    let mut out = std::fs::File::create(dest.join(program_name(package))).map_err(Failure::Drive)?;
    let mut written = 0;
    match copy_watching_cancel(&mut whole, &mut out, cancel, &mut written, progress) {
        Ok(Completed::Whole) if written == size => Ok(Ok(())),
        Ok(Completed::Whole) => Err(Failure::Archive("the package ended early".to_string())),
        Ok(Completed::Stopped) => Ok(Err(Cancelled)),
        Err(why) => Err(why),
    }
}

pub(crate) enum Completed {
    Whole,
    Stopped,
}

/// Copies in chunks so a single huge file inside the archive still reports
/// progress and can still be stopped partway through it.
pub(crate) fn copy_watching_cancel(
    from: &mut dyn Read,
    to: &mut dyn std::io::Write,
    cancel: &Arc<AtomicBool>,
    written: &mut u64,
    progress: &mut dyn FnMut(u64),
) -> Result<Completed, Failure> {
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(Completed::Stopped);
        }
        let read = from.read(&mut buffer).map_err(|e| Failure::Archive(e.to_string()))?;
        if read == 0 {
            return Ok(Completed::Whole);
        }
        to.write_all(&buffer[..read]).map_err(Failure::Drive)?;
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
pub(crate) fn free_folder(parent: &Path, name: &str) -> PathBuf {
    let free = |folder: &PathBuf| !folder.exists() && !partial(folder).exists();
    folders_for(parent, name).find(free).unwrap_or_else(|| parent.join(windows_name(name)))
}

/// The folders an archive called `name` unpacks into, the first choice first.
fn folders_for(parent: &Path, name: &str) -> impl Iterator<Item = PathBuf> {
    let first = parent.join(windows_name(name));
    let named = first.clone();
    std::iter::once(first).chain((2..).map(move |n| {
        let mut numbered = named.clone().into_os_string();
        numbered.push(format!(" ({n})"));
        PathBuf::from(numbered)
    }))
}

/// The folders `folders_for` gives that are there, whichever of them are
/// gone: an archive inside another is first unpacked into the second one,
/// while the outer one has the first.
fn folders_named(parent: &Path, name: &str) -> Vec<PathBuf> {
    let named = windows_name(name).to_lowercase();
    let number = |folder: &str| match folder.to_lowercase().strip_prefix(&named)? {
        "" => Some(1),
        rest => rest.strip_prefix(" (")?.strip_suffix(')')?.parse::<u32>().ok(),
    };
    let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir(parent)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| Some((number(&entry.file_name().to_string_lossy())?, entry.path())))
        .filter(|(_, folder)| folder.is_dir())
        .collect();
    found.sort();
    found.into_iter().map(|(_, folder)| folder).collect()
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

/// A file or folder name as Windows can hold it. An archive made on a Mac or
/// Linux may carry a colon or a question mark, as in "Skylanders: Trap Team",
/// which Windows refuses. A dot or a space at the end is kept when written
/// through a `\\?\` path and then can't be opened by an ordinary one.
pub(crate) fn windows_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
        .collect();
    match name.trim_end_matches(['.', ' ']) {
        "" => "_".to_string(),
        name => name.to_string(),
    }
}

/// Keeps an archive from writing outside the folder we chose for it, however
/// its entries are named.
pub(crate) fn safe_join(dest: &Path, name: &str) -> Option<PathBuf> {
    let mut out = dest.to_path_buf();
    for part in name.split(['/', '\\']) {
        match part {
            "" | "." => continue,
            ".." => return None,
            _ => out.push(windows_name(part)),
        }
    }
    (out != dest).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn what_is_unpacked_is_spelled_as_the_emulators_look_for_it() {
        let dir = std::env::temp_dir().join(format!("omoio-spelled-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for file in [
            "Disc/ps3_game/usrdir/eboot.bin",
            "Disc/ps3_game/param.sfo",
            "Disc/ps3_disc.sfb",
            "Disc/ps3_game/usrdir/Content/Keep.Me",
            "WiiU/Code/a.rpx",
            "WiiU/CONTENT/x",
            "WiiU/Meta/Meta.XML",
        ] {
            let at = dir.join(file);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, "x").unwrap();
        }
        spell_as_the_emulators_look(&dir);
        for file in [
            "Disc/PS3_GAME/USRDIR/EBOOT.BIN",
            "Disc/PS3_GAME/PARAM.SFO",
            "Disc/PS3_DISC.SFB",
            "Disc/PS3_GAME/USRDIR/Content/Keep.Me",
            "WiiU/code/a.rpx",
            "WiiU/content/x",
            "WiiU/meta/meta.xml",
        ] {
            assert!(dir.join(file).is_file(), "{file}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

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
    fn a_path_below_a_folder_of_the_archive_is_told_from_one_beside_it() {
        assert_eq!(below("Mod\\Pack/content/a.pak", "mod/pack").as_deref(), Some("content/a.pak"));
        assert_eq!(below("./Mod/Pack/", "Mod/Pack").as_deref(), Some(""));
        assert_eq!(below("Mod/Packs/a.pak", "Mod/Pack"), None);
        assert_eq!(below("Mod", "Mod/Pack"), None);
        assert_eq!(below("a/b", "").as_deref(), Some("a/b"));
        assert_eq!(place_of("Mod/../../a", "Mod", Path::new("C:/x")), None);
        assert_eq!(place_of("Mod/", "Mod", Path::new("C:/x")), None);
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
        let found = || crate::import::find_dumps(&games, crate::import::SCAN_DEPTH, &AtomicBool::new(false), &mut |_| {}).0;
        let cancel = Arc::new(AtomicBool::new(false));
        let note = dir.join("unpacking.txt");

        // What is on disk while it unpacks is what a power cut would leave.
        let mut looked = 0;
        let dest = unpack(&path, Kind::Zip, &games, "Game", &note, &cancel, &mut |_| {
            looked += 1;
            assert_eq!(found(), Vec::<PathBuf>::new());
            assert_eq!(crate::leftovers::noted(&note), [games.join("Game.omoio-part")]);
            clear_partial(&games);
        });
        assert!(looked > 0);
        let dest = dest.unwrap().unwrap();
        assert_eq!(dest, games.join("Game"));
        assert_eq!(crate::leftovers::noted(&note), [dest.clone()], "until it is in the library");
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
        assert!(unpack(&broken, Kind::Zip, &games, "Broken", &note, &cancel, &mut |_| {}).is_err());
        cancel.store(true, Ordering::Relaxed);
        assert!(unpack(&path, Kind::Zip, &games, "Game", &note, &cancel, &mut |_| {}).unwrap().is_err());
        assert_eq!(std::fs::read_dir(&games).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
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
        let note = dir.join("unpacking.txt");

        // Longer than `move_folder` tries for.
        let mut scanner = None;
        let dest = unpack(&path, Kind::Zip, &games, "Game", &note, &cancel, &mut |_| {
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
        let named = |patience| give_its_name(&part, games.join("Other"), "Other", &cancel, patience);
        assert!(matches!(named(Duration::ZERO), Err(Failure::InUse(_))));
        cancel.store(true, Ordering::Relaxed);
        assert!(matches!(named(PATIENCE), Ok(Err(Cancelled))));
        drop(open);
        // A name something else took meanwhile isn't waited for.
        cancel.store(false, Ordering::Relaxed);
        std::fs::create_dir_all(games.join("Other").join("theirs")).unwrap();
        assert_eq!(named(Duration::ZERO).unwrap().unwrap(), games.join("Other (2)"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_start_of_a_large_file_comes_out_by_itself() {
        use std::io::Write;
        let dir = scratch("start");
        let game: Vec<u8> = (0..300_000u32).map(|n| (n % 251) as u8).collect();
        let zipped = dir.join("game.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&zipped).unwrap());
        zip.start_file("Game/Game.3ds", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(&game).unwrap();
        zip.finish().unwrap();
        assert_eq!(read_start(&zipped, Kind::Zip, "Game/Game.3ds", 1000).as_deref(), Some(&game[..1000]));
        assert_eq!(read_start(&zipped, Kind::Zip, "Game/Other.3ds", 1000), None);

        let packed = dir.join("game.7z");
        let mut writer = sevenz_rust2::ArchiveWriter::create(&packed).unwrap();
        writer
            .push_archive_entries(
                ["Game.3ds", "Second.3ds"].map(sevenz_rust2::ArchiveEntry::new_file).to_vec(),
                [&game[..], &game[..]].map(sevenz_rust2::SourceReader::new).into_iter().collect(),
            )
            .unwrap();
        writer.finish().unwrap();
        assert_eq!(read_start(&packed, Kind::SevenZip, "Game.3ds", 1000).as_deref(), Some(&game[..1000]));
        assert_eq!(read_start(&packed, Kind::SevenZip, "Second.3ds", 1000), None, "behind the first");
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
        assert_eq!(safe_join(dest, "C:\\Windows\\evil.exe"), Some(dest.join("C_").join("Windows").join("evil.exe")), "kept inside");
        assert_eq!(safe_join(dest, "a/.. /b"), Some(dest.join("a").join("_").join("b")), "Windows would read '.. ' as '..'");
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

    #[test]
    fn names_windows_cannot_hold_are_changed_to_ones_it_can() {
        let dest = Path::new("C:\\games\\out");
        assert_eq!(
            safe_join(dest, "Skylanders: Trap Team/PS3_GAME/PARAM.SFO"),
            Some(dest.join("Skylanders_ Trap Team").join("PS3_GAME").join("PARAM.SFO"))
        );
        assert_eq!(safe_join(dest, "Game Inc./what?.bin"), Some(dest.join("Game Inc").join("what_.bin")));
        assert_eq!(windows_name("..."), "_");
        let free = std::env::temp_dir().join(format!("omoio-free-name-{}", std::process::id()));
        assert_eq!(free_folder(&free, "Trap Team "), free.join("Trap Team"));
    }

    fn seven_zip(path: &Path, files: &[(&str, &[u8])], solid: bool) {
        let mut writer = sevenz_rust2::ArchiveWriter::create(path).unwrap();
        if solid {
            let entries = files.iter().map(|(name, _)| sevenz_rust2::ArchiveEntry::new_file(name)).collect();
            let bytes = files.iter().map(|(_, bytes)| sevenz_rust2::SourceReader::new(*bytes)).collect();
            writer.push_archive_entries(entries, bytes).unwrap();
        } else {
            for (name, bytes) in files {
                writer.push_archive_entry(sevenz_rust2::ArchiveEntry::new_file(name), (!bytes.is_empty()).then_some(*bytes)).unwrap();
            }
        }
        writer.finish().unwrap();
    }

    fn out_of(path: &Path, dest: &Path) -> Result<Result<(), Cancelled>, Failure> {
        extract(path, detect_kind(path).unwrap(), dest, &Arc::new(AtomicBool::new(false)), &mut |_| {})
    }

    #[test]
    fn a_game_packed_on_a_mac_comes_out_whole_and_can_be_opened() {
        let dir = scratch("mac");
        let files: [(&str, &[u8]); 2] = [("Game: One Inc./a.bin", b"first"), ("Game: One Inc./b?.bin", b"second")];
        seven_zip(&dir.join("game.7z"), &files, true);
        out_of(&dir.join("game.7z"), &dir.join("out")).unwrap().unwrap();
        let game = dir.join("out").join("Game_ One Inc");
        assert_eq!(std::fs::read(game.join("a.bin")).unwrap(), b"first");
        assert_eq!(std::fs::read(game.join("b_.bin")).unwrap(), b"second");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_a_mac_adds_to_an_archive_is_left_out() {
        use std::io::Write;
        for (name, leftover) in [
            ("__MACOSX/._Game.wux", true),
            ("Games\\._Game.iso", true),
            ("__MACOSX", true),
            ("Game.wux", false),
            ("Game._1/a.bin", false),
        ] {
            assert_eq!(is_mac_leftover(name), leftover, "{name}");
        }
        let dir = scratch("mac-zip");
        let files: [(&str, &[u8]); 2] = [("__MACOSX/._Game.wux", b"\0\x05\x16\x07"), ("Game.wux", b"the game")];
        let mut zip = zip::ZipWriter::new(std::fs::File::create(dir.join("game.zip")).unwrap());
        for (name, bytes) in files {
            zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        seven_zip(&dir.join("game.7z"), &files, true);
        for packed in ["game.zip", "game.7z"] {
            let (path, out) = (dir.join(packed), dir.join("out"));
            let kind = detect_kind(&path).unwrap();
            assert_eq!(names(&path, kind).unwrap(), ["Game.wux"], "{packed}");
            assert_eq!(unpacked_size(&path, kind).unwrap(), 8, "{packed}");
            out_of(&path, &out).unwrap().unwrap();
            assert_eq!(std::fs::read(out.join("Game.wux")).unwrap(), b"the game");
            assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1, "{packed}");
            std::fs::remove_dir_all(&out).unwrap();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn before(path: &Path, games: &Path, name: &str) -> Result<Option<PathBuf>, Cancelled> {
        unpacked_before(path, detect_kind(path).unwrap(), games, name, &AtomicBool::new(false), &mut |_| {})
    }

    /// Every GameCube disc image is the same size, and dumps of two regions
    /// often carry the same name.
    #[test]
    fn another_game_of_the_same_name_and_size_is_never_taken_for_this_one() {
        use crate::core::ctr::tests::{package, program, TITLE};
        use std::io::Write;
        let dir = scratch("alike");
        let games = dir.join("games");
        let archives = |folder: &str, game: &[u8]| {
            let folder = dir.join(folder);
            std::fs::create_dir_all(&folder).unwrap();
            let files: [(&str, &[u8]); 2] = [("Giants.iso", game), ("empty.txt", b"")];
            seven_zip(&folder.join("solid.7z"), &files, true);
            seven_zip(&folder.join("each.7z"), &files, false);
            let mut zip = zip::ZipWriter::new(std::fs::File::create(folder.join("zipped.zip")).unwrap());
            for (name, bytes) in files {
                zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
                zip.write_all(bytes).unwrap();
            }
            zip.finish().unwrap();
        };
        archives("pal", b"the European game");
        archives("us", b"the American game");
        let mut other = program(TITLE);
        *other.last_mut().unwrap() ^= 1;
        std::fs::write(dir.join("pal").join("package.cia"), package(TITLE, &program(TITLE), false)).unwrap();
        std::fs::write(dir.join("us").join("package.cia"), package(TITLE, &other, false)).unwrap();

        for archive in ["solid.7z", "each.7z", "zipped.zip", "package.cia"] {
            let (pal, us) = (dir.join("pal").join(archive), dir.join("us").join(archive));
            out_of(&pal, &games.join(archive)).unwrap().unwrap();
            assert_eq!(before(&us, &games, archive).unwrap(), None, "{archive}");
            assert_eq!(before(&pal, &games, archive).unwrap(), Some(games.join(archive)), "{archive}");
        }

        let mut read = 0;
        let pal = dir.join("pal").join("solid.7z");
        let found = unpacked_before(&pal, Kind::SevenZip, &games, "solid.7z", &AtomicBool::new(false), &mut |now| read = now);
        assert!(found.unwrap().is_some());
        assert_eq!(read, b"the European game".len() as u64);
        let stop = AtomicBool::new(true);
        assert!(unpacked_before(&pal, Kind::SevenZip, &games, "solid.7z", &stop, &mut |_| {}).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_game_still_unpacked_from_before_is_found_only_when_it_is_whole() {
        let dir = scratch("before");
        let games = dir.join("games");
        std::fs::create_dir_all(&games).unwrap();
        let path = dir.join("game.7z");
        seven_zip(&path, &[("Game: One/a.bin", b"first"), ("Game: One/b.bin", b"second")], true);
        let before = || before(&path, &games, "game").unwrap();
        assert_eq!(before(), None, "never unpacked");
        out_of(&path, &games.join("game (2)")).unwrap().unwrap();
        assert_eq!(before(), Some(games.join("game (2)")), "the first folder is gone");
        // Another game's folder has the archive's own name.
        std::fs::create_dir_all(games.join("game")).unwrap();
        assert_eq!(before(), Some(games.join("game (2)")));
        let file = games.join("game (2)").join("Game_ One").join("b.bin");
        std::fs::write(&file, b"cut").unwrap();
        assert_eq!(before(), None, "one of its files is shorter");
        std::fs::remove_file(&file).unwrap();
        assert_eq!(before(), None, "one of its files is gone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One left out on purpose sits in the same block as the file after it,
    /// which once got its bytes and was called damaged.
    #[test]
    fn a_file_left_out_of_a_solid_7z_doesnt_break_the_next_one() {
        let dir = scratch("left-out");
        seven_zip(&dir.join("game.7z"), &[("../evil.exe", b"not this"), ("good.bin", b"this")], true);
        out_of(&dir.join("game.7z"), &dir.join("out")).unwrap().unwrap();
        assert_eq!(std::fs::read(dir.join("out").join("good.bin")).unwrap(), b"this");
        assert!(!dir.join("evil.exe").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_cant_be_written_stops_the_rest_and_blames_the_drive() {
        let dir = scratch("unwritable");
        // "a" is a file, so nothing can be written under it.
        let files: [(&str, &[u8]); 3] = [("a", b"file"), ("a/b.bin", b"no room"), ("c.bin", &[7; 4096])];
        seven_zip(&dir.join("game.7z"), &files, false);
        let mut written = 0;
        let cancel = Arc::new(AtomicBool::new(false));
        let failed = extract(&dir.join("game.7z"), Kind::SevenZip, &dir.join("out"), &cancel, &mut |done| written = done);
        assert!(matches!(failed, Err(Failure::Drive(_))), "{failed:?}");
        assert_eq!(written, 4, "nothing after the failure is unpacked");
        assert!(!dir.join("out").exists());
        std::fs::write(dir.join("cut.7z"), &std::fs::read(dir.join("game.7z")).unwrap()[..64]).unwrap();
        assert!(matches!(out_of(&dir.join("cut.7z"), &dir.join("out")), Err(Failure::Archive(_))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_3ds_package_gives_its_program_whole() {
        use crate::core::ctr::tests::{package, program, TITLE};
        let dir = std::env::temp_dir().join(format!("omoio-package-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Some game.cia");
        std::fs::write(&path, package(TITLE, &program(TITLE), false)).unwrap();
        assert_eq!(detect_kind(&path), Some(Kind::Package));
        assert_eq!(names(&path, Kind::Package).unwrap(), ["Some game.cxi"]);
        assert_eq!(unpacked_size(&path, Kind::Package).unwrap(), program(TITLE).len() as u64);
        let out = dir.join("out");
        let go = Arc::new(AtomicBool::new(false));
        let mut seen = 0;
        extract(&path, Kind::Package, &out, &go, &mut |done| seen = done).unwrap().unwrap();
        assert_eq!(std::fs::read(out.join("Some game.cxi")).unwrap(), program(TITLE));
        assert_eq!(seen, program(TITLE).len() as u64);

        let stop = Arc::new(AtomicBool::new(true));
        assert!(extract(&path, Kind::Package, &out, &stop, &mut |_| {}).unwrap().is_err());
        assert!(!out.exists(), "nothing half unpacked is left");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
