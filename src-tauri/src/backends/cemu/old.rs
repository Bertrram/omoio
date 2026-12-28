//! What a Cemu the player had before Omoio holds, for bringing it over
//! (crate::bring_over). Everything here only reads, apart from `renumbered`,
//! which changes a copy.
//!
//! Read in Cemu's source at v2.6, 25 December 2026. Of the accounts only the
//! folders' names and the number in the settings are looked at.

use super::{extras, ACCOUNTS, BESIDE};
use crate::backends::{old_places, Adapt, ExtraKind, Holds, OldCopy, OldKeys, OldSaves};
use crate::core::console::Console;
use crate::core::types::drive_is_away;
use crate::import::{find_dumps, SCAN_DEPTH};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::SystemTime;
use tauri::{AppHandle, Manager};

#[cfg(windows)]
const EXE: &str = "Cemu.exe";
/// The process of an AppImage or a build of one's own.
#[cfg(target_os = "linux")]
const EXE: &str = "Cemu";

#[cfg(windows)]
pub fn appdata(app: &AppHandle) -> Option<PathBuf> {
    app.path().config_dir().ok().map(|dir| dir.join("Cemu"))
}

#[cfg(windows)]
pub fn copies(app: &AppHandle) -> Vec<OldCopy> {
    let appdata = appdata(app);
    // EmuDeck's place for it is in functions/EmuScripts/emuDeckCemu.ps1.
    let programs = old_places::programs(app, EXE, "cemu", "cemu");
    let folders = programs.iter().filter_map(|program| program.parent()).chain(appdata.as_deref());
    folders.filter_map(|folder| picked(folder, appdata.as_deref())?.ok()).collect()
}

#[cfg(target_os = "linux")]
pub fn copies(_app: &AppHandle) -> Vec<OldCopy> {
    standard_places().iter().filter(|(config, data)| split_holds(config, data)).map(|(_, data)| data_copy(data)).collect()
}

/// The config and data folders a Cemu that isn't portable keeps its own in on
/// Linux: settings.xml in the first, keys.txt and mlc01 in the second
/// (`CemuApp::DeterminePaths`, gui/CemuApp.cpp, Cemu v2.6). The player's own
/// and the flatpak's.
#[cfg(target_os = "linux")]
fn standard_places() -> Vec<(PathBuf, PathBuf)> {
    let set = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
    let Some(home) = set("HOME") else { return Vec::new() };
    let config = set("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
    let data = set("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
    let flatpak = home.join(".var/app/info.cemu.Cemu");
    vec![
        (config.join("Cemu"), data.join("Cemu")),
        (flatpak.join("config/Cemu"), flatpak.join("data/Cemu")),
    ]
}

#[cfg(target_os = "linux")]
fn split_holds(config: &Path, data: &Path) -> bool {
    config.join("settings.xml").is_file() || data.join("keys.txt").is_file() || data.join("mlc01").is_dir()
}

#[cfg(target_os = "linux")]
fn data_copy(data: &Path) -> OldCopy {
    OldCopy { console: Console::WiiU, name: "Cemu", data: data.to_path_buf(), program: None, exes: &[EXE], user: None }
}

/// Where the settings.xml of the Cemu with its data in `data` is.
#[cfg(windows)]
pub fn settings_dir(data: &Path) -> PathBuf {
    data.to_path_buf()
}

#[cfg(target_os = "linux")]
pub fn settings_dir(data: &Path) -> PathBuf {
    settings_among(data, &standard_places())
}

#[cfg(target_os = "linux")]
fn settings_among(data: &Path, standard: &[(PathBuf, PathBuf)]) -> PathBuf {
    let beside = standard.iter().find(|(config, held)| held == data && config.join("settings.xml").is_file());
    beside.map_or_else(|| data.to_path_buf(), |(config, _)| config.clone())
}

/// `picked`, for a Linux folder: a config or data folder of a Cemu that isn't
/// portable, a flatpak's folder, or the one an AppImage lies in. A portable
/// one and a folder that holds its data are read as on Windows.
#[cfg(target_os = "linux")]
pub fn picked_here(folder: &Path) -> Option<Result<OldCopy, String>> {
    picked_among(folder, &standard_places())
}

#[cfg(target_os = "linux")]
fn picked_among(folder: &Path, standard: &[(PathBuf, PathBuf)]) -> Option<Result<OldCopy, String>> {
    let nothing = || Err("This Cemu hasn't saved anything yet, so there is nothing to bring over.".to_string());
    let found = |config: &Path, data: &Path| if split_holds(config, data) { Ok(data_copy(data)) } else { nothing() };
    if folder.join("portable").is_dir() {
        return Some(Ok(data_copy(&folder.join("portable"))));
    }
    if let Some((config, data)) = standard.iter().find(|(config, data)| folder == config || folder == data) {
        return Some(found(config, data));
    }
    let (config, data) = (folder.join("config/Cemu"), folder.join("data/Cemu"));
    if config.is_dir() || data.is_dir() {
        return Some(found(&config, &data));
    }
    if let Some(copy) = picked(folder, None) {
        return Some(copy);
    }
    // The folder the program is in, an AppImage or a build of its own.
    let has_program = std::fs::read_dir(folder).into_iter().flatten().flatten().any(|entry| {
        entry.path().is_file() && entry.file_name().to_string_lossy().to_ascii_lowercase().starts_with("cemu")
    });
    has_program.then(|| {
        let held = standard.iter().find(|(config, data)| split_holds(config, data));
        held.map_or_else(nothing, |(_, data)| Ok(data_copy(data)))
    })
}

fn holds_data(dir: &Path) -> bool {
    dir.join("keys.txt").is_file() || dir.join("settings.xml").is_file() || dir.join("mlc01").is_dir()
}

/// A folder with Cemu in it, or its data folder.
///
/// Cemu 2 keeps its data in `portable` beside Cemu.exe when that folder is
/// there, and otherwise in %APPDATA%\Cemu, while Cemu 1 kept everything
/// beside Cemu.exe (`ActiveSettings.cpp`).
pub fn picked(folder: &Path, appdata: Option<&Path>) -> Option<Result<OldCopy, String>> {
    // Linux also meets a Windows Cemu's folder, on a drive both systems use.
    let named = |dir: &Path| {
        let found = [EXE, "Cemu.exe"].into_iter().map(|name| dir.join(name)).find(|file| file.is_file());
        found.unwrap_or_else(|| dir.join(EXE))
    };
    let program = named(folder);
    let copy = |data: PathBuf, program: PathBuf| {
        let program = Some(program).filter(|file| file.is_file());
        Ok(OldCopy { console: Console::WiiU, name: "Cemu", data, program, exes: &[EXE], user: None })
    };
    let portable = folder.join("portable");
    if program.is_file() && portable.is_dir() {
        return Some(copy(portable, program));
    }
    if holds_data(folder) {
        let program = if program.is_file() { program } else { named(folder.parent().unwrap_or(folder)) };
        return Some(copy(folder.to_path_buf(), program));
    }
    program.is_file().then(|| match appdata.filter(|dir| holds_data(dir)) {
        Some(data) => copy(data.to_path_buf(), program),
        None => Err("This Cemu hasn't saved anything yet, so there is nothing to bring over.".to_string()),
    })
}

/// The Wii U's storage of the Cemu with its data in `root`.
fn mlc(root: &Path) -> PathBuf {
    let config = settings_dir(root);
    let named = super::mlc_folder(&config);
    // None named: beside the other data, which on Linux isn't where the
    // settings are.
    if named == config.join("mlc01") {
        return root.join("mlc01");
    }
    // `join` leaves one that is whole as it is.
    root.join(named)
}

/// The account games are played as, by its folder's name (`m_persistent_id`,
/// config/CemuConfig.h line 489 and CemuConfig.cpp line 314).
fn account(root: &Path) -> String {
    let text = std::fs::read_to_string(settings_dir(root).join("settings.xml")).unwrap_or_default();
    let set = super::setting(&text, &["Account"], "PersistentId").and_then(|id| id.trim().parse::<u32>().ok());
    format!("{:08x}", set.unwrap_or(0x8000_0001))
}

/// The folders Cemu looks for games in (config/CemuConfig.cpp lines 124 to
/// 139), and the games installed in its storage (Cafe/TitleList/
/// TitleList.cpp lines 278 to 289).
fn games(root: &Path, mlc: &Path, holds: &mut Holds, cancel: &AtomicBool) {
    let text = std::fs::read_to_string(settings_dir(root).join("settings.xml")).unwrap_or_default();
    let listed = super::setting(&text, &[], "GamePaths").unwrap_or_default();
    let entries = listed.split("<Entry>").skip(1).filter_map(|rest| rest.split("</Entry>").next());
    let folders = entries.map(|raw| PathBuf::from(quick_xml::escape::unescape(raw).map_or(raw.into(), |text| text.into_owned())));
    for folder in folders.filter(|folder| !folder.as_os_str().is_empty()) {
        if drive_is_away(&folder) {
            holds.away.push(folder);
        } else {
            holds.games.extend(find_dumps(&folder, SCAN_DEPTH, cancel, &mut |_| {}).0);
        }
    }
    let installed = std::fs::read_dir(mlc.join("usr").join("title").join("00050000")).into_iter().flatten().flatten();
    holds.games.extend(installed.map(|title| title.path()).filter(|title| super::is_game_folder(title)));
    holds.games.sort();
    holds.games.dedup();
}

/// Every file under a folder.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut left = vec![dir.to_path_buf()];
    while let Some(next) = left.pop() {
        for path in std::fs::read_dir(next).into_iter().flatten().flatten().map(|entry| entry.path()) {
            if path.is_dir() { left.push(path) } else { found.push(path) }
        }
    }
    found
}

pub(super) fn has_files(dir: &Path) -> bool {
    !files(dir).is_empty()
}

/// Each game's title id: usr/save, then its two halves. Other folders there,
/// such as Cemu's `system`, are not a game's and are left.
fn titles(mlc: &Path) -> Vec<String> {
    let halves = |dir: PathBuf| {
        let names = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().to_ascii_lowercase());
        names.filter(|name| name.len() == 8 && name.bytes().all(|b| b.is_ascii_hexdigit())).collect::<Vec<_>>()
    };
    let saves = mlc.join("usr").join("save");
    let lows = |high: String| halves(saves.join(&high)).into_iter().map(move |low| format!("{high}{low}"));
    let mut found: Vec<String> = halves(saves.clone()).into_iter().flat_map(lows).collect();
    found.sort();
    found
}

/// The game's name from the copy of its meta.xml kept beside the save.
fn save_name(folder: &Path) -> Option<String> {
    let xml = std::fs::read_to_string(crate::core::files::any_case(folder, "meta/meta.xml")).ok()?;
    let name = super::element(&xml, "longname_en")?;
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty()).then_some(name)
}

/// A game's saves for the account it was played with, or the one saved last
/// when that account has none, and whether other accounts' stay. The game
/// only sees the account that is active (IOSU/legacy/iosu_act.cpp lines 107
/// to 114), so they go to the one Omoio's Cemu plays as.
fn saves(mlc: &Path, id: String, from: &str, to: &str) -> Option<(OldSaves, bool)> {
    let folder = super::title_save(mlc, &id)?;
    let mut theirs = super::save_folders_in(mlc, &id);
    let name_of = |save: &Path| save.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    let is_account = |save: &Path| name_of(save).len() == 8 && u32::from_str_radix(&name_of(save), 16).is_ok();
    let last = |save: &PathBuf| {
        let changed = files(save).iter().filter_map(|file| file.metadata().ok()?.modified().ok()).max();
        changed.unwrap_or(SystemTime::UNIX_EPOCH)
    };
    let users = theirs.iter_mut().find(|part| part.kept_as == ACCOUNTS);
    let (mut source, mut others) = (to.to_string(), false);
    if let Some(users) = users {
        let played: Vec<PathBuf> = users.saves.iter().filter(|save| is_account(save) && has_files(save)).cloned().collect();
        let one = played.iter().find(|save| name_of(save) == from).or_else(|| played.iter().max_by_key(|save| last(save)));
        others = played.len() > 1;
        source = one.map_or(source, |save| name_of(save));
        users.saves.retain(|save| !is_account(save) || name_of(save) == source);
    }
    theirs.retain(|part| part.saves.iter().any(|save| save.is_file() || has_files(save)));
    if theirs.is_empty() {
        return None;
    }
    let adapt = (source != to).then(|| {
        let (from, to) = (source, to.to_string());
        Box::new(move |copy: &Path| renumbered(copy, &from, &to)) as Adapt
    });
    Some((OldSaves { console: Console::WiiU, id, name: save_name(&folder), theirs, adapt, ..OldSaves::default() }, others))
}

/// Gives a copy of a save another account's number, as Cemu's own "transfer
/// save" does (gui/dialogs/SaveImport/SaveTransfer.cpp lines 146 to 180): the
/// account's folder, and its line in meta/saveinfo.xml.
fn renumbered(copy: &Path, from: &str, to: &str) -> Result<(), String> {
    let accounts = copy.join(ACCOUNTS);
    std::fs::rename(accounts.join(from), accounts.join(to)).map_err(|why| why.to_string())?;
    let info = copy.join(BESIDE).join("meta").join("saveinfo.xml");
    // A game can have none.
    let Ok(text) = std::fs::read_to_string(&info) else {
        return Ok(());
    };
    std::fs::write(&info, with_account(text, from, to)).map_err(|why| why.to_string())
}

/// `<account persistentId="80000001">` once for each account (Cafe/IOSU/
/// nn/iosu_acp.cpp lines 597 to 675).
fn with_account(mut xml: String, from: &str, to: &str) -> String {
    let line = |xml: &str, id: &str| xml.to_ascii_lowercase().find(&format!("persistentid=\"{id}\""));
    if line(&xml, from).is_none() {
        return xml;
    }
    while let Some(at) = line(&xml, to) {
        let start = xml[..at].rfind("<account");
        let tag = xml[at..].find('>').map(|end| at + end + 1);
        let end = tag.and_then(|tag| match xml[..tag].ends_with("/>") {
            true => Some(tag),
            false => xml[tag..].find("</account>").map(|end| tag + end + "</account>".len()),
        });
        match (start, end) {
            (Some(start), Some(end)) => xml.replace_range(start..end, ""),
            _ => return xml,
        }
    }
    if let Some(at) = line(&xml, from) {
        let id = at + "persistentid=\"".len();
        xml.replace_range(id..id + from.len(), to);
    }
    xml
}

const CANT_READ_THEIR_KEYS: &str = "Couldn't read your keys.txt, so your keys were left out. \
Close any program that has it open, then look again.";

/// A keys.txt `keys::keys_text` refuses that still holds keys, saved as
/// UTF-16 with no mark, reads once it is saved again as UTF-8.
#[cfg(windows)]
const THEIR_KEYS_NOT_TEXT: &str = "Your keys.txt isn't plain text, so your keys were left out. \
Save it as UTF-8 in Notepad, then look again.";
#[cfg(target_os = "linux")]
const THEIR_KEYS_NOT_TEXT: &str = "Your keys.txt isn't plain text, so your keys were left out. \
Save it as UTF-8 in a text editor, then look again.";

/// The text of their keys.txt, read the way a keys file they add is
/// (`keys::keys_text`). None when their Cemu has no keys.txt.
fn their_keys(file: &Path) -> Result<Option<String>, String> {
    match std::fs::read(file) {
        Ok(bytes) => their_keys_text(&bytes).map(Some),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(CANT_READ_THEIR_KEYS.to_string()),
    }
}

fn their_keys_text(bytes: &[u8]) -> Result<String, String> {
    let text = super::keys::keys_text(bytes).ok_or_else(|| THEIR_KEYS_NOT_TEXT.to_string())?;
    if let (_, Some(line)) = super::keys::read(&text) {
        return Err(format!("Line {line} of your keys.txt isn't a key, so your keys were left out."));
    }
    Ok(text)
}

/// How long each title was played, which the console counts in minutes: how
/// many there are, then 20 bytes for each, starting with the title's id and
/// the minutes (Cafe/IOSU/PDM/iosu_pdm.cpp lines 25 to 83).
fn time_played(held: &[u8]) -> Vec<(String, u64)> {
    let number = |at: usize| Some(u32::from_be_bytes(held.get(at..at + 4)?.try_into().ok()?));
    let titles = (0..number(0).unwrap_or(0).min(256) as usize).map(|index| 4 + index * 20);
    titles.filter_map(|at| Some((format!("{:08x}{:08x}", number(at)?, number(at + 4)?), u64::from(number(at + 8)?) * 60))).collect()
}

fn keys(theirs: &Path, omoios: PathBuf) -> Option<OldKeys> {
    let (text, problem) = match their_keys(theirs) {
        Ok(text) => (text?, None),
        Err(problem) => (String::new(), Some(problem)),
    };
    // Should Omoio's own keys.txt not read, bringing them says so.
    let have = super::keys::in_cemus(&omoios).unwrap_or_default();
    let new = super::keys::read(&text).0.iter().filter(|key| !have.contains(key)).count();
    Some(OldKeys { new, problem, add: Box::new(move || super::keys::merged(&omoios, &text)) })
}

/// The updates and add-ons in Cemu's storage, and those unpacked among
/// `games`, which are taken out of it: what they are and where, since each
/// goes in through Import game (extras.rs) once its game is in.
fn updates(root: &Path, mlc: &Path, games: &mut Vec<PathBuf>) -> Vec<String> {
    let titles = |kind: &str| std::fs::read_dir(mlc.join("usr").join("title").join(kind)).into_iter().flatten().flatten();
    let mut found: Vec<PathBuf> = ["0005000e", "0005000c"].iter().flat_map(|kind| titles(kind)).map(|title| title.path()).collect();
    found.sort();
    let (beside, rest): (Vec<_>, Vec<_>) = std::mem::take(games).into_iter().partition(|game| game.is_dir() && extras::find(game).is_some());
    *games = rest;
    found.extend(beside);
    let mut broken = 0;
    let mut lines = Vec::new();
    for folder in found {
        let Some(extra) = extras::find(&folder).filter(|extra| extra.version.is_some()) else {
            broken += usize::from(has_files(&folder));
            continue;
        };
        let kind = if extra.kind == ExtraKind::Update { "update" } else { "add-ons" };
        lines.push(format!("{}, {kind}: {}", extra.title, folder.strip_prefix(root).unwrap_or(&folder).display()));
    }
    if !lines.is_empty() {
        lines.insert(0, "Game updates and add-ons, listed below. A save made with an update may not load without it. \
Once the game is in Omoio, press Import game, then Choose a folder, and pick the folder named here.".to_string());
    }
    lines.extend(old_places::counted(
        broken,
        "1 game update or add-on in Cemu that isn't whole, so Omoio can't use it.",
        "{n} game updates or add-ons in Cemu that aren't whole, so Omoio can't use them.",
    ));
    lines
}

/// `omoio` is the data folder of Omoio's own Cemu.
pub fn look(old: &OldCopy, omoio: &Path, cancel: &AtomicBool) -> Result<Holds, String> {
    old_places::settings("Cemu", &settings_dir(&old.data).join("settings.xml"))?;
    let (root, mlc) = (&old.data, mlc(&old.data));
    let mut holds = Holds { keys: keys(&root.join("keys.txt"), omoio.join("keys.txt")), ..Holds::default() };
    games(root, &mlc, &mut holds, cancel);
    let shut = || old_places::shut("Cemu", &[mlc.join("usr").join("save"), mlc.join("usr").join("save").join("00050000")]);
    holds.problems.extend(if drive_is_away(&mlc) { Some(old_places::saves_away("Cemu", &mlc)) } else { shut() });
    let (from, to) = (account(root), account(omoio));
    let mut others = false;
    for id in titles(&mlc) {
        if let Some((saves, more)) = saves(&mlc, id, &from, &to) {
            holds.saves.push(saves);
            others |= more;
        }
    }
    holds.time = std::fs::read(mlc.join("usr/save/system/pdm/80000001/PlayStats.dat")).map_or_else(|_| Vec::new(), |held| time_played(&held));
    holds.stays = [old_places::CONTROLLERS, old_places::SETTINGS].map(str::to_string).to_vec();
    holds.left = updates(root, &mlc, &mut holds.games);
    holds.left.extend(others.then(|| "Other Wii U accounts' saves. Omoio plays as one account, and takes the one you played as.".to_string()));
    Ok(holds)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::backends::old_places::tests::Folder;

    pub(crate) const KEY: &str = "00112233445566778899aabbccddeeff";
    const OTHER_KEY: &str = "ffeeddccbbaa99887766554433221100";
    pub(crate) const GAME: &str = "0005000010172700";

    const INFO: &str = "<info><account persistentId=\"80000002\"><timestamp>0000000028B4C2A1</timestamp></account>\
                        <account persistentId=\"80000001\"><timestamp>0000000000000001</timestamp></account></info>";

    /// A portable Cemu 2 played as its second account.
    pub(crate) fn cemu(at: &Folder) -> OldCopy {
        at.file("Cemu/Cemu.exe", b"");
        at.file("Cemu/portable/keys.txt", format!("# my keys\r\n{KEY} # a disc\r\n").as_bytes());
        at.file("Cemu/portable/settings.xml", b"<content><Account><PersistentId>2147483650</PersistentId></Account></content>");
        let save = "Cemu/portable/mlc01/usr/save/00050000/10172700";
        at.file(&format!("{save}/user/80000002/game.dat"), b"theirs");
        at.file(&format!("{save}/user/common/all.dat"), b"for all");
        at.file(&format!("{save}/meta/saveinfo.xml"), INFO.as_bytes());
        at.file(&format!("{save}/meta/meta.xml"), b"<menu><longname_en type=\"string\">Skylanders\nTrap Team</longname_en></menu>");
        at.file("Cemu/portable/mlc01/usr/save/system/act/80000002/account.dat", b"never read");
        picked(&at.0.join("Cemu"), None).unwrap().unwrap()
    }

    fn looked(at: &Folder, old: &OldCopy) -> Holds {
        look(old, &at.0.join("omoio"), &AtomicBool::new(false)).unwrap()
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_linux_cemus_data_is_found_split_between_its_two_folders() {
        let at = Folder::new("cemu-split");
        at.file("config/Cemu/settings.xml", b"<content></content>");
        at.file("data/Cemu/keys.txt", KEY.as_bytes());
        at.file("data/Cemu/mlc01/usr/save/00050000/10172700/user/80000001/a", b"a");
        at.file("apps/Cemu-2.6-x86_64.AppImage", b"x");
        at.file("flatpak/data/Cemu/keys.txt", b"");
        at.file("portable-one/portable/keys.txt", b"");
        let (config, data) = (at.0.join("config/Cemu"), at.0.join("data/Cemu"));
        let standard = [(config.clone(), data.clone())];
        let held = |folder: &Path| picked_among(folder, &standard).unwrap().unwrap().data;
        for picked in [&config, &data, &at.0.join("apps")] {
            assert_eq!(held(picked), data);
        }
        assert_eq!(settings_among(&data, &standard), config);
        assert_eq!(held(&at.0.join("flatpak")), at.0.join("flatpak/data/Cemu"));
        assert_eq!(held(&at.0.join("portable-one")), at.0.join("portable-one/portable"));
        assert!(picked_among(&at.0.join("apps"), &[]).unwrap().is_err(), "nothing saved anywhere");
        assert!(picked_among(&at.0.join("nothing"), &standard).is_none(), "not a Cemu folder");
    }

    #[test]
    fn time_played_is_read_as_the_wii_u_keeps_it() {
        let words = [2u32, 0x0005_0000, 0x1017_2700, 90, 4, 1, 0x0005_0000, 0x1010_1c00, 3, 1, 1];
        let held: Vec<u8> = words.iter().flat_map(|word| word.to_be_bytes()).collect();
        let played = [(GAME.to_string(), 5400), ("0005000010101c00".to_string(), 180)];
        assert_eq!(time_played(&held), played);
        assert_eq!(time_played(&held[..30]), played[..1], "one cut short");
        assert!(time_played(&[]).is_empty());
    }

    #[test]
    fn each_kind_of_cemu_folder_is_understood() {
        let at = Folder::new("cemu-places");
        at.file("portable-cemu/Cemu.exe", b"");
        std::fs::create_dir_all(at.0.join("portable-cemu/portable")).unwrap();
        let data = |folder: &str, appdata: Option<&Path>| picked(&at.0.join(folder), appdata).map(|copy| copy.map(|copy| copy.data));
        assert_eq!(data("portable-cemu", None), Some(Ok(at.0.join("portable-cemu").join("portable"))));

        at.file("AppData/Cemu/settings.xml", b"<content></content>");
        at.file("installed/Cemu.exe", b"");
        let appdata = at.0.join("AppData").join("Cemu");
        assert_eq!(data("installed", Some(&appdata)), Some(Ok(appdata.clone())));
        assert!(data("installed", None).unwrap().is_err(), "nothing saved yet");
        assert_eq!(picked(&appdata, None).unwrap().unwrap().data, appdata, "the data folder itself");

        at.file("cemu_1.26/Cemu.exe", b"");
        at.file("cemu_1.26/keys.txt", KEY.as_bytes());
        assert_eq!(data("cemu_1.26", None), Some(Ok(at.0.join("cemu_1.26"))), "Cemu 1 keeps everything beside it");
        assert_eq!(data("AppData", None), None);

        let elsewhere = at.0.join("D").join("mlc01");
        at.file("AppData/Cemu/settings.xml", format!("<content><mlc_path>{}</mlc_path></content>", elsewhere.display()).as_bytes());
        assert_eq!(mlc(&appdata), elsewhere);
    }

    #[test]
    fn games_come_from_its_folders_and_its_storage() {
        let at = Folder::new("cemu-games");
        let old = cemu(&at);
        at.file("R&D/one.wua", b"");
        let entry = at.0.join("R&D").to_string_lossy().replace('&', "&amp;");
        at.file("Cemu/portable/settings.xml", format!("<content><GamePaths><Entry>{entry}</Entry></GamePaths></content>").as_bytes());
        for part in ["code", "content", "meta"] {
            std::fs::create_dir_all(at.0.join("Cemu/portable/mlc01/usr/title/00050000/10172700").join(part)).unwrap();
        }
        let games = looked(&at, &old).games;
        assert_eq!(games.len(), 2);
        assert!(games.iter().any(|game| game.ends_with("one.wua")) && games.iter().any(|game| game.ends_with("10172700")));
    }

    #[test]
    fn updates_are_named_with_where_they_are_and_are_no_games() {
        let at = Folder::new("cemu-updates");
        let old = cemu(&at);
        let title = |folder: &str, id: &str| {
            let xml = |inside: &str| format!("<app><title_id type=\"hexBinary\">{id}</title_id>{inside}</app>");
            at.file(&format!("{folder}/meta/meta.xml"), xml("<longname_en type=\"string\">Example\nGame</longname_en>").as_bytes());
            at.file(&format!("{folder}/code/app.xml"), xml("<title_version type=\"hexBinary\">0010</title_version>").as_bytes());
            at.file(&format!("{folder}/code/cos.xml"), b"<app/>");
            at.file(&format!("{folder}/content/data.bin"), b"x");
        };
        let settings = format!("<content><GamePaths><Entry>{}</Entry></GamePaths></content>", at.0.join("Games").display());
        at.file("Cemu/portable/settings.xml", settings.as_bytes());
        title("Games/Example", "0005000010abcd00");
        title("Games/Example (Update)", "0005000e10abcd00");
        title("Cemu/portable/mlc01/usr/title/0005000c/10abcd00", "0005000c10abcd00");
        at.file("Cemu/portable/mlc01/usr/title/0005000e/10999900/content/half.bin", b"x");
        std::fs::create_dir_all(at.0.join("Cemu/portable/mlc01/usr/title/0005000e/10888800")).unwrap();

        let holds = looked(&at, &old);
        assert_eq!(holds.games, [at.0.join("Games").join("Example")]);
        assert_eq!(holds.left.len(), 4, "{:?}", holds.left);
        assert!(holds.left[0].contains("press Import game"));
        assert!(holds.left[1].starts_with("Example Game, add-ons: mlc01") && holds.left[1].ends_with("10abcd00"), "{}", holds.left[1]);
        assert!(holds.left[2].starts_with("Example Game, update: ") && holds.left[2].ends_with("Example (Update)"), "{}", holds.left[2]);
        assert!(holds.left[3].starts_with("1 game update or add-on in Cemu that isn't whole"));
    }

    #[test]
    fn a_save_goes_to_the_account_omoio_plays_as() {
        let at = Folder::new("cemu-account");
        let old = cemu(&at);
        let holds = looked(&at, &old);
        assert_eq!(holds.saves.len(), 1, "the system's folder is no game's");
        let save = &holds.saves[0];
        assert_eq!((save.id.as_str(), save.name.as_deref()), (GAME, Some("Skylanders Trap Team")));
        let copy = at.0.join("copy");
        crate::saves::fill(&save.theirs, &copy).unwrap();
        save.adapt.as_ref().unwrap()(&copy).unwrap();
        assert_eq!(std::fs::read(copy.join("user/80000001/game.dat")).unwrap(), b"theirs");
        assert!(copy.join("user/common/all.dat").is_file() && !copy.join("user/80000002").exists());
        let info = std::fs::read_to_string(copy.join("title/meta/saveinfo.xml")).unwrap();
        assert_eq!(info, "<info><account persistentId=\"80000001\"><timestamp>0000000028B4C2A1</timestamp></account></info>");

        at.file("omoio/settings.xml", b"<content><Account><PersistentId>2147483650</PersistentId></Account></content>");
        assert!(looked(&at, &old).saves[0].adapt.is_none(), "the same account in both");
    }

    #[test]
    fn only_the_account_it_was_played_as_comes() {
        let at = Folder::new("cemu-accounts");
        let old = cemu(&at);
        at.file("Cemu/portable/mlc01/usr/save/00050000/10172700/user/80000003/game.dat", b"a brother's");
        let holds = looked(&at, &old);
        let users = holds.saves[0].theirs.iter().find(|part| part.kept_as == ACCOUNTS).unwrap();
        let names: Vec<_> = users.saves.iter().map(|save| save.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["80000002", "common"]);
        assert!(holds.left.iter().any(|said| said.contains("accounts")));
    }

    /// The names this gives the parts are those Omoio's own saves are found
    /// and put back by.
    #[test]
    fn saves_are_found_where_omoios_cemu_has_them() {
        let at = Folder::new("cemu-to");
        let old = cemu(&at);
        let (saves, omoio) = (looked(&at, &old).saves, at.0.join("omoio").join("mlc01"));
        let part = |part: &crate::backends::SaveFolder| {
            let into = super::super::save_folder_in(&omoio, &saves[0].id, &part.kept_as).unwrap();
            part.saves.iter().map(|save| (save.clone(), into.join(save.file_name().unwrap()))).collect::<Vec<_>>()
        };
        let all: Vec<_> = saves[0].theirs.iter().flat_map(part).collect();
        crate::saves::put_all_in(&at.0, &all, &|| Ok(())).unwrap();
        let found = super::super::save_folders_in(&omoio, GAME);
        assert_eq!(found.iter().map(|part| (part.kept_as.as_str(), part.saves.len())).collect::<Vec<_>>(), [(ACCOUNTS, 2), (BESIDE, 1)]);
    }

    #[cfg(windows)]
    #[test]
    fn settings_that_cant_be_read_stop_the_look() {
        use std::os::windows::fs::OpenOptionsExt;
        let at = Folder::new("cemu-held-settings");
        let old = cemu(&at);
        let settings = at.0.join("Cemu/portable/settings.xml");
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(settings).unwrap();
        let why = look(&old, &at.0.join("omoio"), &AtomicBool::new(false)).err().unwrap();
        drop(held);
        assert!(why.contains("couldn't read Cemu's settings"));
    }

    #[test]
    fn keys_are_added_and_none_taken_away() {
        let at = Folder::new("cemu-keys");
        let old = cemu(&at);
        let ours = at.file("omoio/keys.txt", format!("{OTHER_KEY}\r\n").as_bytes());
        let keys = looked(&at, &old).keys.unwrap();
        assert_eq!((keys.new, &keys.problem), (1, &None));
        assert_eq!((keys.add)(), Ok(1));
        let held = std::fs::read_to_string(ours).unwrap();
        assert!(held.contains(KEY) && held.contains(OTHER_KEY));
        assert_eq!(looked(&at, &old).keys.unwrap().new, 0);
        std::fs::remove_file(at.0.join("Cemu/portable/keys.txt")).unwrap();
        assert!(looked(&at, &old).keys.is_none());
    }

    #[cfg(windows)]
    #[test]
    fn a_keys_txt_that_cant_be_used_says_why_and_the_saves_still_come() {
        use std::os::windows::fs::OpenOptionsExt;
        let at = Folder::new("cemu-bad-keys");
        let old = cemu(&at);
        let file = at.file("Cemu/portable/keys.txt", format!("{KEY}\r\nnot a key\r\n").as_bytes());
        let problem = || {
            let holds = looked(&at, &old);
            assert_eq!(holds.saves.len(), 1);
            let keys = holds.keys.unwrap();
            assert_eq!(keys.new, 0);
            keys.problem.unwrap()
        };
        assert!(problem().contains("Line 2"));
        std::fs::write(&file, b"PK\x03\x04\x14\x00\x00\x00\x08\x00").unwrap();
        assert_eq!(problem(), THEIR_KEYS_NOT_TEXT);
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&file).unwrap();
        assert_eq!(problem(), CANT_READ_THEIR_KEYS);
        drop(held);
    }

    #[cfg(windows)]
    #[test]
    fn omoios_keys_txt_that_cant_be_read_is_kept() {
        use std::os::windows::fs::OpenOptionsExt;
        let at = Folder::new("cemu-held-keys");
        let old = cemu(&at);
        let ours = at.file("omoio/keys.txt", format!("{OTHER_KEY}\r\n").as_bytes());
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&ours).unwrap();
        let keys = looked(&at, &old).keys.unwrap();
        assert_eq!(keys.new, 1, "the look still shows their key");
        assert!((keys.add)().unwrap_err().starts_with("Couldn't read the keys Omoio's Cemu already has"));
        drop(held);
        assert_eq!(std::fs::read_to_string(ours).unwrap(), format!("{OTHER_KEY}\r\n"));
    }

    #[test]
    fn a_keys_txt_is_read_with_or_without_a_mark() {
        let text = format!("# my keys\r\n{KEY} # a disc\r\n");
        assert_eq!(their_keys_text(text.as_bytes()), Ok(text.clone()));
        let marked = [b"\xEF\xBB\xBF".as_slice(), text.as_bytes()].concat();
        assert_eq!(their_keys_text(&marked), Ok(text.clone()), "UTF-8 with the mark");
        let utf16: Vec<u8> = b"\xFF\xFE".iter().copied().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(their_keys_text(&utf16), Ok(text), "UTF-16");
        let ansi = [b"# caf\xE9\r\n".as_slice(), KEY.as_bytes()].concat();
        assert!(their_keys_text(&ansi).is_ok_and(|text| super::super::keys::read(&text).0 == [KEY]), "ANSI");
    }
}
