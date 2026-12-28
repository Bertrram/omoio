//! A graphic pack the player adds, from a .zip or .7z or from a folder.
//!
//! What they pick is somebody else's work, so nothing in it is taken at its
//! word. The names are judged before a byte is unpacked, only the pack's own
//! folder is unpacked, and what came out is judged again before it is given
//! its place. Until then it stands beside `graphicPacks`, where Cemu doesn't
//! look, and it goes in switched off.
//!
//! It gets a folder of its own in `graphicPacks/omoioAdded`, which a new
//! download of the community's packs never touches. Cemu reads every pack
//! below `graphicPacks` (`GraphicPack2::LoadAll`).

use super::packs::{parse_rules, Rules};
use crate::archive::{self, Completed, Entry, Failure};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Where they are kept in Cemu's data folder, as settings.xml names it.
pub const ADDED: [&str; 2] = ["graphicPacks", "omoioAdded"];

pub const NOT_A_PACK: &str = "There is no Cemu graphic pack in this. A pack is a folder with a file called rules.txt in it.";
pub const NOT_AN_ARCHIVE: &str = "Omoio takes a pack as a .zip, a .7z or a folder. Unpack anything else first, then choose the folder.";
const OLD_PACK: &str = "This pack is made for a Cemu older than 2, and Omoio's Cemu can't read it.";
pub const OTHER_GAME: &str = "This pack is for another game, or for this game from another region.";
const SEVERAL: &str = "There is more than one pack in this. Unpack it, then choose the folder of the one you want.";
pub const WHOLE_GAME: &str = "This has a game or a game's own program in it, not only a graphic pack, so Omoio won't add it.";
const PROGRAM: &str = "This pack has a Windows program in it, which a graphic pack never needs, so Omoio won't add it.";
const LINK: &str = "This pack has a link to another place in it, so Omoio won't add it.";
const LEADS_OUT: &str = "This has files in it that would land outside the pack's folder, so Omoio won't add it.";
#[cfg(windows)]
const BAD_NAME: &str = "This pack has a file in it with a name Windows can't use, so Omoio won't add it.";
#[cfg(target_os = "linux")]
const BAD_NAME: &str = "This pack has a file in it with a name Omoio can't use, so Omoio won't add it.";
const TOO_MANY: &str = "There is too much in this for a graphic pack. Choose the pack's own folder.";
const UNREADABLE: &str =
    "Couldn't read this pack. It may be damaged, not fully downloaded or locked with a password. Unpack it with another program, then choose the folder.";
const UNREADABLE_FOLDER: &str = "Couldn't read everything in this folder. Close any program that uses it, then try again.";
const MORE_THAN_SAID: &str = "This file holds more than it says it does, so Omoio stopped and added nothing.";
pub const ALREADY_THERE: &str = "This pack is in Cemu's own folder already, so there is nothing to add.";
pub const ON_ANOTHER_DRIVE: &str =
    "Cemu's folder of graphic packs is a link to another drive, and Omoio can't put packs in place across drives. Move the folder back, then try again.";
pub const NOT_WRITTEN: &str =
    "Couldn't put the pack in place. Another program, such as a virus scanner, may be in the way. Try again.";
const DRIVE_FULL: &str = "The drive Omoio is on is full. Free some room and try again.";

/// More files than any pack has, and few enough to look through at once.
const MOST_FILES: usize = 100_000;
/// More packs than anybody means to choose between, each of which is read.
const MOST_PACKS: usize = 50;
const LONGEST_RULES: u64 = 1024 * 1024;
/// The largest of the community's has some hundred.
const MOST_PRESETS: usize = 1000;

/// What was found in what the player picked.
#[derive(Debug)]
pub struct Survey {
    /// `None` for a folder.
    kind: Option<archive::Kind>,
    /// The pack's folder inside, empty when it is the top.
    folder: String,
    /// What its files come to.
    size: u64,
    /// `None` where reading it means unpacking most of a .7z first.
    pub rules: Option<Rules>,
}

/// Whether no rules.txt in an archive has said it is a pack's: each is either
/// written as something else, or too far in to be read before most of the
/// archive is unpacked. It may be a game's then.
pub fn none_says_a_pack(from: &Path) -> bool {
    let Some(kind) = archive::detect_kind(from) else {
        return false;
    };
    let names = archive::names(from, kind).unwrap_or_default();
    let mut rules = names.iter().filter(|name| is_rules(name)).take(MOST_PACKS).peekable();
    rules.peek().is_some() && rules.all(|name| archive::read_small(from, kind, name).is_none_or(|bytes| !is_definition(&bytes)))
}

/// Whether anything here says that this is a pack at all, as somebody who
/// drops one on the window hasn't said it. A game may have a rules.txt of its
/// own, so one with a game's files beside it is left to the import, and so is
/// one whose rules.txt isn't written as a pack's.
pub fn looks_like_one(from: &Path) -> bool {
    let kind = archive::detect_kind(from);
    let names = match kind {
        Some(archive::Kind::Package) => return false,
        Some(kind) => archive::names(from, kind).unwrap_or_default(),
        None if from.is_dir() => near_the_top(from),
        None => return false,
    };
    // One that can't be read before most of a .7z is unpacked may be a pack's.
    let may_be_a_packs = |name: &&String| {
        let bytes = match kind {
            Some(kind) => archive::read_small(from, kind, name),
            None => some_of(&from.join(name)).ok(),
        };
        bytes.is_none_or(|bytes| is_definition(&bytes))
    };
    !names.iter().any(|name| is_of_a_game(name)) && names.iter().filter(|name| is_rules(name)).take(MOST_PACKS).any(|name| may_be_a_packs(&name))
}

fn is_definition(rules: &[u8]) -> bool {
    String::from_utf8_lossy(rules).to_ascii_lowercase().contains("[definition]")
}

/// As much of a rules.txt as is ever taken, and one byte that says there is
/// too much.
fn some_of(rules: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(rules)?.take(LONGEST_RULES + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The names in a folder and the three below it, and no more of them than it
/// takes a moment to read: this is asked of every game dropped as well.
fn near_the_top(root: &Path) -> Vec<String> {
    const MOST: usize = 5000;
    let mut names = Vec::new();
    let mut left = std::collections::VecDeque::from([(root.to_path_buf(), String::new(), 0)]);
    while let Some((dir, inside, depth)) = left.pop_front() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = format!("{inside}{}", entry.file_name().to_string_lossy());
            if depth < 3 && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                left.push_back((entry.path(), format!("{name}/"), depth + 1));
            }
            names.push(name);
            if names.len() >= MOST {
                return names;
            }
        }
    }
    names
}

fn parts(name: &str) -> impl Iterator<Item = &str> {
    name.split(['/', '\\']).filter(|part| !part.is_empty() && *part != ".")
}

fn file_of(name: &str) -> String {
    archive::windows_name(parts(name).last().unwrap_or_default()).to_ascii_lowercase()
}

fn is_rules(name: &str) -> bool {
    file_of(name) == "rules.txt"
}

fn ends_in(file: &str, endings: &[&str]) -> bool {
    file.rsplit_once('.').is_some_and(|(_, ending)| endings.contains(&ending))
}

/// A whole game, its program, or what one is installed from.
fn is_of_a_game(name: &str) -> bool {
    const FILES: &[&str] = &[
        "meta.xml", "app.xml", "cos.xml", "title.tmd", "title.tik", "param.sfo", "ps3_disc.sfb", "eboot.bin", "main.dol",
    ];
    const ENDINGS: &[&str] = &[
        "wua", "wud", "wux", "rpx", "rpl", "iso", "wbfs", "rvz", "gcm", "gcz", "wia", "ciso", "tgc", "wad", "pkg", "3ds", "3dsx", "cci",
        "cia", "cxi",
    ];
    let file = file_of(name);
    FILES.contains(&file.as_str()) || ends_in(&file, ENDINGS)
}

/// What Windows runs, or opens as something other than data, by its name.
fn is_program(name: &str) -> bool {
    const ENDINGS: &[&str] = &[
        "exe", "dll", "com", "scr", "pif", "cpl", "sys", "drv", "ocx", "msi", "msp", "msix", "appx", "bat", "cmd", "ps1", "psm1",
        "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "jar", "lnk", "reg", "scf", "chm", "gadget", "appref-ms",
    ];
    ends_in(&file_of(name), ENDINGS)
}

/// A name with a way out of the folder in it, or a drive's.
fn leads_out(name: &str) -> bool {
    name.starts_with(['/', '\\']) || name.as_bytes().get(1) == Some(&b':') || parts(name).any(|part| part == "..")
}

/// The names Windows keeps for its devices, with any ending.
fn is_a_device(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or_default().trim_end().to_ascii_lowercase();
    let numbered = stem.strip_prefix("com").or_else(|| stem.strip_prefix("lpt"));
    ["con", "prn", "aux", "nul", "conin$", "conout$"].contains(&stem.as_str())
        || numbered.is_some_and(|rest| rest.chars().count() == 1 && rest.chars().all(|c| c.is_ascii_digit() || "¹²³".contains(c)))
}

/// Everything in a folder, with links told of and not followed.
fn walk(root: &Path, cancel: &AtomicBool) -> Result<Vec<Entry>, String> {
    let unreadable = |why: std::io::Error| {
        crate::omoio_log::line(&format!("Packs: couldn't read a folder: {why}"));
        UNREADABLE_FOLDER.to_string()
    };
    let mut found = Vec::new();
    // Paths may be longer than Windows takes without this.
    let mut left = vec![(archive::extended_length(root), String::new())];
    while let Some((dir, inside)) = left.pop() {
        for entry in std::fs::read_dir(&dir).map_err(unreadable)? {
            not_cancelled(cancel)?;
            let entry = entry.map_err(unreadable)?;
            // One that isn't proper Unicode couldn't be found again by this.
            let own = entry.file_name().into_string().map_err(|_| BAD_NAME)?;
            let (name, about) = (format!("{inside}{own}"), entry.metadata().map_err(unreadable)?);
            let is_dir = about.is_dir();
            if is_dir {
                left.push((entry.path(), format!("{name}/")));
            }
            found.push(Entry { name, size: if is_dir { 0 } else { about.len() }, is_dir, is_link: about.is_symlink() });
            if found.len() > MOST_FILES {
                return Err(TOO_MANY.to_string());
            }
        }
    }
    Ok(found)
}

/// The folders with a rules.txt, leaving out any inside another: Cemu
/// doesn't look for a pack in a pack.
fn pack_folders(entries: &[Entry]) -> Vec<String> {
    let mut folders: Vec<String> = entries
        .iter()
        .filter(|entry| !entry.is_dir && is_rules(&entry.name))
        .map(|entry| {
            let all: Vec<&str> = parts(&entry.name).collect();
            all[..all.len() - 1].join("/")
        })
        .collect();
    folders.sort_by_key(|folder| (folder.len(), folder.clone()));
    let mut outer: Vec<String> = Vec::new();
    for folder in folders {
        if !outer.iter().any(|one| archive::below(&folder, one).is_some()) {
            outer.push(folder);
        }
    }
    outer
}

/// What stands against the pack's own files, by their names.
fn refused(entries: &[Entry], folder: &str) -> Result<(), String> {
    for entry in entries.iter().filter(|entry| archive::below(&entry.name, folder).is_some()) {
        if entry.is_link {
            return Err(LINK.to_string());
        }
        if parts(&entry.name).any(|part| is_a_device(&archive::windows_name(part))) {
            return Err(BAD_NAME.to_string());
        }
        if !entry.is_dir && is_program(&entry.name) {
            return Err(PROGRAM.to_string());
        }
    }
    Ok(())
}

/// A pack's rules.txt, as Omoio takes it from a stranger.
fn rules_from(bytes: &[u8]) -> Result<Rules, String> {
    let text = String::from_utf8_lossy(bytes);
    // Its names go into Cemu's settings, which such a character would break.
    if text.chars().any(|c| c.is_control() && !['\r', '\n', '\t'].contains(&c)) {
        return Err(NOT_A_PACK.to_string());
    }
    let Some(rules) = parse_rules(&text) else {
        return Err(if is_definition(bytes) { OLD_PACK } else { NOT_A_PACK }.to_string());
    };
    if rules.presets.len() > MOST_PRESETS {
        return Err(NOT_A_PACK.to_string());
    }
    Ok(rules)
}

fn read_rules(folder: &Path) -> Result<Rules, String> {
    match some_of(&folder.join("rules.txt")) {
        Ok(bytes) if bytes.len() as u64 <= LONGEST_RULES => rules_from(&bytes),
        _ => Err(NOT_A_PACK.to_string()),
    }
}

fn fits(rules: &Rules, titles: &[String]) -> bool {
    rules.title_ids.iter().any(|id| titles.contains(id))
}

/// Looks through what the player picked without unpacking it. With more than
/// one pack in it, the only one for a game in `titles` is taken.
pub fn survey(from: &Path, titles: &[String], cancel: &AtomicBool) -> Result<Survey, String> {
    let kind = archive::detect_kind(from).filter(|kind| *kind != archive::Kind::Package);
    let entries = match kind {
        Some(kind) => archive::listing(from, kind).map_err(|why| {
            crate::omoio_log::line(&format!("Packs: couldn't read an archive: {why}"));
            UNREADABLE.to_string()
        })?,
        None if from.is_dir() => walk(from, cancel)?,
        None => return Err(NOT_AN_ARCHIVE.to_string()),
    };
    if entries.len() > MOST_FILES {
        return Err(TOO_MANY.to_string());
    }
    if entries.iter().any(|entry| leads_out(&entry.name)) {
        return Err(LEADS_OUT.to_string());
    }
    if entries.iter().any(|entry| is_of_a_game(&entry.name)) {
        return Err(WHOLE_GAME.to_string());
    }

    let rules_in = |folder: &str| -> Option<Result<Rules, String>> {
        let Some(kind) = kind else {
            return Some(read_rules(&from.join(folder)));
        };
        let own = entries.iter().find(|entry| archive::below(&entry.name, folder).is_some_and(|name| name.eq_ignore_ascii_case("rules.txt")))?;
        archive::read_small(from, kind, &own.name).map(|bytes| rules_from(&bytes))
    };
    if entries.iter().filter(|entry| !entry.is_dir && is_rules(&entry.name)).count() > MOST_PACKS {
        return Err(SEVERAL.to_string());
    }
    let mut folders = pack_folders(&entries);
    if folders.len() > 1 {
        folders.retain(|folder| not_cancelled(cancel).is_ok() && matches!(rules_in(folder), Some(Ok(rules)) if fits(&rules, titles)));
        not_cancelled(cancel)?;
        if folders.len() != 1 {
            return Err(SEVERAL.to_string());
        }
    }
    let folder = folders.pop().ok_or(NOT_A_PACK)?;
    refused(&entries, &folder)?;
    let own = entries.iter().filter(|entry| archive::below(&entry.name, &folder).is_some());
    let size = own.fold(0u64, |sum, entry| sum.saturating_add(entry.size));
    let rules = rules_in(&folder).transpose()?;
    Ok(Survey { kind, folder, size, rules })
}

/// Refuses a pack for no game in `titles`, with what `refusal` says of it.
pub fn check_game(rules: &Rules, titles: &[String], refusal: &dyn Fn(&Rules) -> String) -> Result<(), String> {
    if fits(rules, titles) { Ok(()) } else { Err(refusal(rules)) }
}

fn not_cancelled(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) { Err("cancelled".to_string()) } else { Ok(()) }
}

fn room(place: &Path, needed: u64) -> Result<(), String> {
    match crate::core::files::free_space(place).filter(|free| *free < needed) {
        Some(free) => Err(format!(
            "This needs {}, and the drive the emulators are on has {} free. Free some room, then try again.",
            crate::commands::size_text(needed, true),
            crate::commands::size_text(free, false)
        )),
        None => Ok(()),
    }
}

fn failed(why: Failure) -> String {
    let (said, why) = match why {
        Failure::Archive(why) => (UNREADABLE, why),
        Failure::Drive(why) if why.kind() == std::io::ErrorKind::StorageFull => (DRIVE_FULL, why.to_string()),
        Failure::Drive(why) => (NOT_WRITTEN, why.to_string()),
        Failure::InUse(why) => (NOT_WRITTEN, why),
    };
    crate::omoio_log::line(&format!("Packs: couldn't add one: {why}"));
    said.to_string()
}

/// Puts the pack's own folder in `part`, checked, and gives its rules.
/// `wanted` refuses a pack for a game that isn't meant. What
/// is left in `part` after an error is the caller's to delete.
pub fn bring(
    from: &Path,
    found: &Survey,
    wanted: &dyn Fn(&Rules) -> Result<(), String>,
    part: &Path,
    cancel: &Arc<AtomicBool>,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<Rules, String> {
    not_cancelled(cancel)?;
    if let Some(rules) = &found.rules {
        wanted(rules)?;
    }
    room(part, found.size)?;
    let (total, mut told) = (found.size, 0);
    progress(0, total);
    let mut over = false;
    let mut step = |done: u64| {
        // An archive can hold more than its index says, and fill the drive.
        if done > total {
            over = true;
            cancel.store(true, Ordering::Relaxed);
        } else if done - told >= (total / 100).max(1) || done == total {
            told = done;
            progress(done, total);
        }
    };
    let outcome = match found.kind {
        Some(kind) => archive::extract_folder(from, kind, &found.folder, part, cancel, &mut step).map(|done| done.is_ok()),
        None => copy(&from.join(&found.folder), part, cancel, &mut step)?,
    };
    if over {
        return Err(MORE_THAN_SAID.to_string());
    }
    if !outcome.map_err(failed)? {
        return Err("cancelled".to_string());
    }
    judge(part, wanted, cancel)
}

/// Copies a folder. The outcome is told as the archive's is, and `false` is a
/// Cancel.
fn copy(from: &Path, part: &Path, cancel: &Arc<AtomicBool>, step: &mut dyn FnMut(u64)) -> Result<Result<bool, Failure>, String> {
    // Looked through anew, so what is copied is what was just judged.
    let entries = walk(from, cancel)?;
    refused(&entries, "")?;
    let mut fill = || -> Result<bool, Failure> {
        std::fs::create_dir_all(part).map_err(Failure::Drive)?;
        let (from, part) = (archive::extended_length(from), archive::extended_length(part));
        let mut written = 0;
        for entry in entries.iter().filter(|entry| !archive::is_mac_leftover(&entry.name)) {
            let place = archive::safe_join(&part, &entry.name).ok_or_else(|| Failure::Archive(format!("the name {:?}", entry.name)))?;
            if entry.is_dir {
                std::fs::create_dir_all(&place).map_err(Failure::Drive)?;
                continue;
            }
            if let Some(parent) = place.parent() {
                std::fs::create_dir_all(parent).map_err(Failure::Drive)?;
            }
            let source = parts(&entry.name).fold(from.clone(), |path, part| path.join(part));
            let mut source = std::fs::File::open(source).map_err(|why| Failure::InUse(why.to_string()))?;
            let mut copy = std::fs::File::create(&place).map_err(Failure::Drive)?;
            if let Completed::Stopped = archive::copy_watching_cancel(&mut source, &mut copy, cancel, &mut written, step)? {
                return Ok(false);
            }
        }
        Ok(true)
    };
    Ok(fill())
}

/// Judges what came out by the files themselves, whatever the archive said
/// of them: two entries can share a name, and a program can have any.
fn judge(part: &Path, wanted: &dyn Fn(&Rules) -> Result<(), String>, cancel: &AtomicBool) -> Result<Rules, String> {
    let entries = walk(part, cancel)?;
    refused(&entries, "")?;
    for entry in entries.iter().filter(|entry| !entry.is_dir) {
        not_cancelled(cancel)?;
        if is_of_a_game(&entry.name) {
            return Err(WHOLE_GAME.to_string());
        }
        let file = parts(&entry.name).fold(archive::extended_length(part), |path, part| path.join(part));
        match program_inside(&file) {
            Ok(None) => {}
            Ok(Some(refusal)) => return Err(refusal.to_string()),
            Err(why) => return Err(failed(Failure::Drive(why))),
        }
    }
    let rules = read_rules(part)?;
    wanted(&rules)?;
    Ok(rules)
}

/// A program by how it starts: Windows' own, with the mark its header leads
/// to, and the ELF a Wii U game's program is (.rpx).
fn program_inside(file: &Path) -> std::io::Result<Option<&'static str>> {
    use std::io::{Seek, SeekFrom};
    let mut file = std::fs::File::open(file)?;
    let mut start = Vec::new();
    (&mut file).take(64).read_to_end(&mut start)?;
    if start.starts_with(b"\x7fELF") {
        return Ok(Some(WHOLE_GAME));
    }
    if start.len() < 64 || !start.starts_with(b"MZ") {
        return Ok(None);
    }
    let at = u32::from_le_bytes([start[60], start[61], start[62], start[63]]);
    let mut mark = Vec::new();
    file.seek(SeekFrom::Start(u64::from(at)))?;
    (&mut file).take(4).read_to_end(&mut mark)?;
    Ok((mark == b"PE\0\0").then_some(PROGRAM))
}

/// What the pack's folder is called: after what the player picked, in the
/// letters every Cemu writes to its settings the same way, and short, since
/// Cemu opens the files in it by paths Windows ends at 260 letters.
pub fn folder_name(from: &Path) -> String {
    let name = if from.is_dir() { from.file_name() } else { from.file_stem() };
    let name = name.unwrap_or_default().to_string_lossy();
    let kept: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || " -_.()".contains(c) { c } else { '_' }).take(40).collect();
    let kept = kept.trim_matches([' ', '.', '_']);
    if kept.is_empty() || is_a_device(kept) { "Pack".to_string() } else { kept.to_string() }
}

/// Whether a pack changes the game's code (`GraphicPack2::LoadCemuPatches`).
pub fn changes_code(pack: &Path) -> bool {
    std::fs::read_dir(pack).into_iter().flatten().flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        name == "patches.txt" || (name.starts_with("patch_") && name.ends_with(".asm"))
    })
}

/// Whether the folder really is one of the added packs', and not a way
/// through a link to somewhere else, before it is deleted.
pub fn is_ours(pack: &Path, added: &Path) -> bool {
    let plain = std::fs::symlink_metadata(pack).is_ok_and(|about| about.is_dir());
    let (Ok(pack), Ok(added)) = (std::fs::canonicalize(pack), std::fs::canonicalize(added)) else {
        return false;
    };
    plain && pack != added && pack.starts_with(added)
}

/// Whether what was picked is among Cemu's packs already.
pub fn already_there(from: &Path, data: &Path) -> bool {
    let packs = std::fs::canonicalize(data.join(ADDED[0]));
    matches!((&std::fs::canonicalize(from), &packs), (Ok(from), Ok(packs)) if from.starts_with(packs))
}

pub fn added(data: &Path) -> PathBuf {
    data.join(ADDED[0]).join(ADDED[1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const TITLE: &str = "00050000101f4d00";
    const RULES: &str = "[Definition]\ntitleIds = 00050000101F4D00,00050000101FB100\nname = Mine\npath = \"A game/Mods/Mine\"\nversion = 7\ndefault = 1\n";

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("omoio-added-packs-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn zipped(dir: &Path, files: &[(&str, &[u8])]) -> PathBuf {
        let path = dir.join("pack.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, bytes) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    fn titles() -> Vec<String> {
        vec![TITLE.to_string()]
    }

    fn wanted(rules: &Rules) -> Result<(), String> {
        check_game(rules, &titles(), &|_| OTHER_GAME.to_string())
    }

    fn add(from: &Path, part: &Path, cancel: &Arc<AtomicBool>, progress: &mut dyn FnMut(u64, u64)) -> Result<Rules, String> {
        let found = survey(from, &titles(), cancel)?;
        bring(from, &found, &wanted, part, cancel, progress)
    }

    fn tried(files: &[(&str, &[u8])]) -> Result<Rules, String> {
        let dir = scratch(&format!("tried-{:?}", std::thread::current().id()));
        let added = add(&zipped(&dir, files), &dir.join("part"), &Arc::default(), &mut |_, _| {});
        let _ = std::fs::remove_dir_all(&dir);
        added
    }

    fn held(root: &Path) -> Vec<String> {
        let mut names: Vec<String> =
            walk(root, &AtomicBool::new(false)).unwrap().into_iter().filter(|entry| !entry.is_dir).map(|entry| entry.name).collect();
        names.sort();
        names
    }

    #[test]
    fn rules_nobody_could_read_say_nothing_of_what_an_archive_is() {
        let dir = scratch("out-of-reach");
        // More than is read ahead of the unpacking.
        let long = vec![b'a'; 1024 * 1024 + 1];
        let files: [(&str, &[u8]); 2] = [("One/rules.txt", &long), ("Two/rules.txt", &long)];
        assert!(none_says_a_pack(&zipped(&dir, &files)));
        // One that can be read and is a game's own changes nothing.
        let files: [(&str, &[u8]); 2] = [("One/rules.txt", &long), ("Two/rules.txt", b"No running in the halls.")];
        assert!(none_says_a_pack(&zipped(&dir, &files)));
        let files: [(&str, &[u8]); 2] = [("One/rules.txt", &long), ("Two/rules.txt", RULES.as_bytes())];
        assert!(!none_says_a_pack(&zipped(&dir, &files)));
        assert!(!none_says_a_pack(&zipped(&dir, &[("read me.txt", b"hello")])));
        assert!(!none_says_a_pack(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_the_packs_own_folder_comes_out_of_an_archive() {
        let dir = scratch("only-own");
        let files: [(&str, &[u8]); 5] = [
            ("read me.txt", b"hello"),
            ("For a console/content/a.pak", b"the same again"),
            ("For Cemu/Mine/rules.txt", RULES.as_bytes()),
            ("For Cemu/Mine/content/a.pak", b"music"),
            ("For Cemu/Mine/inner/rules.txt", b"not a pack of its own"),
        ];
        let part = dir.join("part");
        let mut seen = Vec::new();
        let rules = add(&zipped(&dir, &files), &part, &Arc::default(), &mut |done, all| seen.push((done, all))).unwrap();
        assert_eq!(rules.name, "Mine");
        assert_eq!(held(&part), ["content/a.pak", "inner/rules.txt", "rules.txt"]);
        let all = (RULES.len() + 5 + 21) as u64;
        assert_eq!((seen.first(), seen.last()), (Some(&(0, all)), Some(&(all, all))));

        // The same from a 7z and from the folder it was unpacked into.
        let packed = dir.join("pack.7z");
        let mut writer = sevenz_rust2::ArchiveWriter::create(&packed).unwrap();
        writer
            .push_archive_entries(
                files.iter().map(|(name, _)| sevenz_rust2::ArchiveEntry::new_file(name)).collect(),
                files.iter().map(|(_, bytes)| sevenz_rust2::SourceReader::new(*bytes)).collect(),
            )
            .unwrap();
        writer.finish().unwrap();
        let again = dir.join("again");
        add(&packed, &again, &Arc::default(), &mut |_, _| {}).unwrap();
        assert_eq!(held(&again), held(&part));
        assert_eq!(std::fs::read(again.join("content/a.pak")).unwrap(), b"music");
        let copied = dir.join("copied");
        add(&again, &copied, &Arc::default(), &mut |_, _| {}).unwrap();
        assert_eq!(held(&copied), held(&part));
        assert_eq!(held(&again).len(), 3, "the player's folder is as it was");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_a_pack_never_holds_is_refused() {
        let rules = ("Mine/rules.txt", RULES.as_bytes());
        let mut program = vec![0u8; 200];
        program[..2].copy_from_slice(b"MZ");
        program[60] = 100;
        program[100..104].copy_from_slice(b"PE\0\0");
        for (name, bytes, why) in [
            ("Mine/setup.exe", &b"x"[..], PROGRAM),
            ("Mine/setup.EXE. ", b"x", PROGRAM),
            ("Mine/content/run.bat", b"x", PROGRAM),
            ("Mine/content/a.pak", &program, PROGRAM),
            ("Mine/content/b.pak", b"\x7fELF and a game's program", WHOLE_GAME),
            ("Mine/../../a.pak", b"x", LEADS_OUT),
            ("..\\a.pak", b"x", LEADS_OUT),
            ("/a.pak", b"x", LEADS_OUT),
            ("C:/a.pak", b"x", LEADS_OUT),
            ("Mine/content/nul.txt", b"x", BAD_NAME),
            ("Game/code/game.rpx", b"x", WHOLE_GAME),
            ("Game/meta/meta.xml", b"x", WHOLE_GAME),
            ("Other/rules.txt", RULES.as_bytes(), SEVERAL),
        ] {
            assert_eq!(tried(&[rules, (name, bytes)]).unwrap_err(), why, "{name}");
        }
        // Beside the pack it isn't unpacked, so it is no matter.
        assert!(tried(&[rules, ("tool.exe", b"x")]).is_ok());
        // Not every file that starts with MZ is one.
        assert!(tried(&[rules, ("Mine/content/a.pak", &[b"MZ".as_slice(), &[0; 100]].concat())]).is_ok());
    }

    #[test]
    fn a_pack_has_to_be_one_cemu_reads_and_for_this_game() {
        assert_eq!(tried(&[("Mine/readme.txt", b"x")]).unwrap_err(), NOT_A_PACK);
        assert_eq!(tried(&[("rules.txt", b"No running in the halls.")]).unwrap_err(), NOT_A_PACK);
        let old = RULES.replace("version = 7", "version = 2");
        assert_eq!(tried(&[("rules.txt", old.as_bytes())]).unwrap_err(), OLD_PACK);
        let other = RULES.replace("101F", "101E");
        assert_eq!(tried(&[("rules.txt", other.replace("101FB", "101EB").as_bytes())]).unwrap_err(), OTHER_GAME);
        let strange = RULES.replace("name = Mine", "name = Mi\u{1}ne");
        assert_eq!(tried(&[("rules.txt", strange.as_bytes())]).unwrap_err(), NOT_A_PACK);
        // Of two, the one for this game.
        assert!(tried(&[("A/rules.txt", RULES.as_bytes()), ("B/rules.txt", other.replace("101FB", "101EB").as_bytes())]).is_ok());
        // Names in another country's letters are no reason to refuse it.
        let latin = [RULES.as_bytes(), b"description = Made by Jos\xe9\n"].concat();
        assert!(tried(&[("rules.txt", &latin)]).is_ok());
    }

    #[test]
    fn a_link_in_an_archive_or_a_folder_is_refused() {
        let dir = scratch("links");
        let path = dir.join("pack.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.start_file("rules.txt", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(RULES.as_bytes()).unwrap();
        zip.add_symlink("content", "C:/Users", zip::write::SimpleFileOptions::default()).unwrap();
        zip.finish().unwrap();
        assert_eq!(survey(&path, &titles(), &AtomicBool::new(false)).unwrap_err(), LINK);

        let (pack, private) = (dir.join("pack"), dir.join("private"));
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::create_dir_all(&private).unwrap();
        std::fs::write(pack.join("rules.txt"), RULES).unwrap();
        #[cfg(windows)]
        {
            let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(pack.join("content")).arg(&private).output().unwrap();
            assert!(made.status.success());
        }
        #[cfg(target_os = "linux")]
        std::os::unix::fs::symlink(&private, pack.join("content")).unwrap();
        assert_eq!(survey(&pack, &titles(), &AtomicBool::new(false)).unwrap_err(), LINK);
        assert!(is_ours(&pack, &dir));
        assert!(!is_ours(&pack.join("content"), &pack), "a link is never deleted through");
        assert!(!is_ours(&dir, &dir));
        let _ = std::fs::remove_dir(pack.join("content"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancel_stops_part_way() {
        let dir = scratch("cancel");
        let big = vec![7u8; 3 * 1024 * 1024];
        let zip = zipped(&dir, &[("rules.txt", RULES.as_bytes()), ("content/a.pak", &big), ("content/b.pak", &big)]);
        let (cancel, part) = (Arc::new(AtomicBool::new(false)), dir.join("part"));
        let stopped = add(&zip, &part, &cancel, &mut |done, _| cancel.store(done > 1024 * 1024, Ordering::Relaxed));
        assert_eq!(stopped.unwrap_err(), "cancelled");
        assert!(!part.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_archive_with_more_in_it_than_it_says_is_stopped() {
        let dir = scratch("more");
        let zip = zipped(&dir, &[("rules.txt", RULES.as_bytes()), ("content/a.pak", &vec![0u8; 2 * 1024 * 1024])]);
        let cancel = Arc::new(AtomicBool::new(false));
        let mut found = survey(&zip, &titles(), &cancel).unwrap();
        found.size = 1000;
        let part = dir.join("part");
        assert_eq!(bring(&zip, &found, &wanted, &part, &cancel, &mut |_, _| {}).unwrap_err(), MORE_THAN_SAID);
        assert!(!part.exists());
        found.size = u64::MAX;
        cancel.store(false, Ordering::Relaxed);
        assert!(bring(&zip, &found, &wanted, &part, &cancel, &mut |_, _| {}).unwrap_err().starts_with("This needs "));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_collection_is_not_read_pack_by_pack() {
        let names: Vec<String> = (0..60).map(|number| format!("{number}/rules.txt")).collect();
        let files: Vec<(&str, &[u8])> = names.iter().map(|name| (name.as_str(), b"x".as_slice())).collect();
        assert_eq!(tried(&files).unwrap_err(), SEVERAL);
    }

    #[test]
    fn a_dropped_game_isnt_taken_for_a_pack() {
        let dir = scratch("dropped");
        assert!(looks_like_one(&zipped(&dir, &[("Mine/rules.txt", RULES.as_bytes())])));
        assert!(!looks_like_one(&zipped(&dir, &[("Game/rules.txt", b"Take turns."), ("Game/build.bat", b"x")])));
        assert!(!looks_like_one(&zipped(&dir, &[("Game/a.bin", b"x")])));
        assert!(!looks_like_one(&zipped(&dir, &[("Game/PS3_GAME/PARAM.SFO", b"x"), ("Game/PS3_GAME/USRDIR/rules.txt", RULES.as_bytes())])));
        let folder = dir.join("a").join("b");
        std::fs::create_dir_all(&folder).unwrap();
        assert!(!looks_like_one(&dir.join("a")));
        std::fs::write(folder.join("Rules.txt"), "Take turns.").unwrap();
        assert!(!looks_like_one(&folder));
        std::fs::write(folder.join("Rules.txt"), RULES).unwrap();
        assert!(looks_like_one(&dir.join("a")) && looks_like_one(&folder));
        std::fs::write(dir.join("a").join("EBOOT.BIN"), "x").unwrap();
        assert!(!looks_like_one(&dir.join("a")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_packs_folder_has_a_plain_short_name() {
        assert_eq!(folder_name(Path::new("C:/x/My Pack v1.2.7z")), "My Pack v1.2");
        assert_eq!(folder_name(Path::new("C:/x/Pok\u{e9}mon & <co>.zip")), "Pok_mon _ _co");
        assert_eq!(folder_name(Path::new("C:/x/\u{30ab}\u{30aa}\u{30b9}.zip")), "Pack");
        assert_eq!(folder_name(Path::new("C:/x/aux.1.zip")), "Pack");
        #[cfg(windows)]
        assert_eq!(folder_name(Path::new("C:/")), "Pack");
        assert_eq!(folder_name(Path::new(&format!("C:/{}.zip", "a".repeat(100)))).len(), 40);
    }
}
