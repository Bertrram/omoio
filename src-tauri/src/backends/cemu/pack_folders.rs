//! Puts a new download of the graphic packs in the place of the old one
//! without losing what the player put among them. The makers of a pack often
//! say to unpack it into Cemu's `downloadedGraphicPacks`, the very folder a
//! new download replaces.
//!
//! Nothing is deleted until everything of the player's is out of it. The old
//! folder is moved aside whole, the new one takes its place, and the player's
//! packs are moved over. Every step is a rename on one drive, and `finish`
//! carries on from wherever Omoio was closed. What is on its way stands
//! beside `graphicPacks`, never in it: Cemu reads every pack it finds there.

use crate::core::files::{move_folder_while, sha256_hex};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Where the downloaded packs sit in Cemu's data folder. settings.xml names
/// each pack by its path from that folder, which starts with this.
pub const DOWNLOADED: [&str; 2] = ["graphicPacks", "downloadedGraphicPacks"];

const FRESH: &str = "omoio-packs-new";
const OLD: &str = "omoio-packs-old";
/// The packs from before Omoio kept a list, once their update is in. A file
/// the player put inside one of the community's own packs can't be told there
/// from one its makers have taken out since, so none of it is deleted.
const BEFORE: &str = "omoio-packs-before";
/// In that folder until the player has been told of it.
const UNTOLD: &str = "omoio-untold.txt";
/// Holds nothing of the player's, so it can go whenever it is seen.
const GONE: &str = "omoio-packs-gone";

/// Every file of a download with its SHA-256, kept in its folder, so what the
/// player put there or changed since can be told from it.
const LIST: &str = "omoio-files.txt";
const VERSION: &str = "version.txt";

/// The files of a download, as `plain` writes them, with their SHA-256.
pub type Files = BTreeMap<String, String>;

pub fn downloaded(data: &Path) -> PathBuf {
    data.join(DOWNLOADED[0]).join(DOWNLOADED[1])
}

/// A path inside a folder in one spelling, since Windows takes any case.
pub fn plain(inside: &Path) -> String {
    let parts: Vec<String> = inside.components().map(|part| part.as_os_str().to_string_lossy().to_lowercase()).collect();
    parts.join("/")
}

/// The files a download came with, `None` for one from before Omoio kept
/// count, or one Cemu made itself.
pub fn listed(packs: &Path) -> io::Result<Option<Files>> {
    match std::fs::read_to_string(packs.join(LIST)) {
        Ok(text) => Ok(Some(text.lines().filter_map(|line| line.split_once(' ')).map(|(sum, name)| (name.to_string(), sum.to_string())).collect())),
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(why) => Err(why),
    }
}

fn is_there(path: &Path) -> io::Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(why) => Err(why),
    }
}

/// Every file below `root`, by its path from there. A link counts as one
/// file, whatever it leads to.
fn files_in(root: &Path, inside: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in std::fs::read_dir(root.join(inside))? {
        let entry = entry?;
        let at = inside.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            files_in(root, &at, found)?;
        } else {
            found.push(at);
        }
    }
    Ok(())
}

fn count(root: &Path) -> io::Result<Files> {
    let mut found = Vec::new();
    files_in(root, Path::new(""), &mut found)?;
    found.iter().map(|at| Ok((plain(at), sha256_hex(&root.join(at))?))).collect()
}

/// What Windows itself leaves in a folder somebody looked into.
fn is_windows_own(at: &Path) -> bool {
    at.file_name().is_some_and(|name| name.eq_ignore_ascii_case("desktop.ini") || name.eq_ignore_ascii_case("thumbs.db"))
}

/// Something of the player's among the downloaded packs.
#[derive(Debug, PartialEq)]
struct Theirs {
    at: PathBuf,
    /// A whole pack, or a link to one, rather than a loose file.
    pack: bool,
}

/// What in `root` isn't the download's: packs it didn't come with, loose
/// files, and, where `exact` says that `ours` is the list of this very
/// download, a pack of its own that somebody put more files in or changed.
fn theirs(root: &Path, ours: &Files, exact: bool) -> io::Result<Vec<Theirs>> {
    let mut found = Vec::new();
    look(root, Path::new(""), ours, exact, &mut found)?;
    Ok(found)
}

/// Whether the file at `at` is the download's own, and unchanged where that
/// can be told.
fn is_ours(root: &Path, at: &Path, ours: &Files, exact: bool) -> io::Result<bool> {
    match ours.get(&plain(at)) {
        Some(sum) if exact => Ok(sha256_hex(&root.join(at))? == *sum),
        known => Ok(known.is_some()),
    }
}

fn look(root: &Path, inside: &Path, ours: &Files, exact: bool, found: &mut Vec<Theirs>) -> io::Result<()> {
    for entry in std::fs::read_dir(root.join(inside))? {
        let entry = entry?;
        let at = inside.join(entry.file_name());
        let name = plain(&at);
        let kind = entry.file_type()?;
        if !kind.is_dir() {
            let known = name == LIST || name == VERSION || name == UNTOLD || is_windows_own(&at);
            if !known && (kind.is_symlink() || !is_ours(root, &at, ours, exact)?) {
                found.push(Theirs { at, pack: kind.is_symlink() });
            }
        } else if is_there(&root.join(&at).join("rules.txt"))? {
            let mut added = !ours.contains_key(&format!("{name}/rules.txt"));
            if !added && exact {
                let mut files = Vec::new();
                files_in(root, &at, &mut files)?;
                for file in files.iter().filter(|file| !is_windows_own(file)) {
                    added = added || !is_ours(root, file, ours, exact)?;
                }
            }
            if added {
                found.push(Theirs { at, pack: true });
            }
        } else {
            look(root, &at, ours, exact, found)?;
        }
    }
    Ok(())
}

/// What in `old` is the player's, by its own list or else by what the new
/// download came with. By the latter a pack its makers have taken out since
/// counts as the player's and stays, which costs less than a lost one.
fn theirs_in(old: &Path, new: &Files) -> io::Result<Vec<Theirs>> {
    match listed(old)? {
        Some(ours) => theirs(old, &ours, true),
        None => theirs(old, new, false),
    }
}

fn delete(path: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(why) => Err(why),
        Ok(about) if about.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
    }
}

/// Takes out of the new download what would stand where a pack of the
/// player's stands, or around it, where Cemu wouldn't look for theirs.
fn make_way(fresh: &Path, theirs: &[Theirs]) -> io::Result<()> {
    for at in theirs.iter().filter(|one| one.pack).map(|one| &one.at) {
        delete(&fresh.join(at))?;
        for around in at.ancestors().skip(1).filter(|dir| !dir.as_os_str().is_empty()) {
            let around = fresh.join(around);
            if around.is_file() || around.join("rules.txt").is_file() {
                delete(&around)?;
            }
        }
    }
    Ok(())
}

/// Moves without ever writing over anything: a name that is taken gets a
/// number.
fn move_in(from: &Path, to: &Path, patience: Duration) -> io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut free = to.to_path_buf();
    for number in 2.. {
        if !is_there(&free)? {
            break;
        }
        let mut name = to.file_name().unwrap_or_default().to_os_string();
        name.push(format!(" ({number})"));
        free = to.with_file_name(name);
    }
    rename(from, &free, patience)
}

fn rename(from: &Path, to: &Path, patience: Duration) -> io::Result<()> {
    let started = Instant::now();
    move_folder_while(from, to, || started.elapsed() < patience)
}

/// An empty folder to unpack a new download into.
pub fn fresh(data: &Path) -> io::Result<PathBuf> {
    let fresh = data.join(FRESH);
    delete(&fresh)?;
    std::fs::create_dir_all(&fresh)?;
    Ok(fresh)
}

/// Deletes a download that never got its place.
pub fn drop_fresh(data: &Path) {
    let _ = delete(&data.join(FRESH));
}

/// Puts the download in `fresh` in the place of the one before it, with
/// everything of the player's. An error before the new one is in place
/// leaves the old one there as it was.
pub fn swap(data: &Path, release: &str) -> io::Result<()> {
    const PATIENCE: Duration = Duration::from_secs(5);
    finish(data, PATIENCE)?;
    let (fresh, into, old) = (data.join(FRESH), downloaded(data), data.join(OLD));
    let had = is_there(&into)?;
    if had {
        // Its files may be on another drive, where nothing can be renamed to.
        if std::fs::symlink_metadata(&into)?.is_symlink() {
            return Err(io::ErrorKind::CrossesDevices.into());
        }
        make_way(&fresh, &theirs_in(&into, &count(&fresh)?)?)?;
    }
    let files: Vec<String> = count(&fresh)?.into_iter().map(|(name, sum)| format!("{sum} {name}")).collect();
    std::fs::write(fresh.join(LIST), files.join("\n"))?;
    std::fs::write(fresh.join(VERSION), release)?;
    if let Some(parent) = into.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if had {
        rename(&into, &old, PATIENCE)?;
    }
    if let Err(why) = rename(&fresh, &into, PATIENCE) {
        if had {
            rename(&old, &into, PATIENCE)?;
        }
        return Err(why);
    }
    finish(data, PATIENCE)
}

/// Carries on with a swap that was cut short: the old packs go back if the
/// new ones never came, and else the player's are moved over and the rest of
/// the old folder is deleted. Does nothing when there is none.
pub fn finish(data: &Path, patience: Duration) -> io::Result<()> {
    let (into, old, gone) = (downloaded(data), data.join(OLD), data.join(GONE));
    let _ = delete(&gone);
    if !is_there(&old)? {
        return Ok(());
    }
    if !is_there(&into)? {
        return rename(&old, &into, patience);
    }
    let new = match listed(&into)? {
        Some(files) => files,
        None => count(&into)?,
    };
    for one in theirs_in(&old, &new)? {
        move_in(&old.join(&one.at), &into.join(&one.at), patience)?;
    }
    // Looked through again, so nothing is deleted on the word of a list made
    // before the moving.
    if !theirs_in(&old, &new)?.is_empty() {
        return Err(io::Error::other("something of the player's is still in the old packs"));
    }
    if listed(&old)?.is_none() && !all_in(&old, &new)? {
        std::fs::write(old.join(UNTOLD), "")?;
        return move_in(&old, &data.join(BEFORE), patience);
    }
    // Under a name of its own first: half deleted, it could have lost its
    // list, and the rest of it would then be taken for the player's.
    rename(&old, &gone, patience)?;
    let _ = delete(&gone);
    Ok(())
}

/// Whether every file in `old` came again just as it is, so that nothing the
/// player did can be lost with it.
fn all_in(old: &Path, new: &Files) -> io::Result<bool> {
    let mut found = Vec::new();
    files_in(old, Path::new(""), &mut found)?;
    for at in found.iter().filter(|at| !is_windows_own(at) && !["version.txt", UNTOLD].contains(&plain(at).as_str())) {
        if !is_ours(old, at, new, true)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The folders old packs were kept in, the newest last.
fn kept(data: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(data).into_iter().flatten().flatten();
    let mut found: Vec<PathBuf> =
        entries.filter(|entry| entry.file_name().to_string_lossy().starts_with(BEFORE)).map(|entry| entry.path()).collect();
    // "(10)" after "(9)".
    found.sort_by_key(|path| (path.as_os_str().len(), path.clone()));
    found
}

pub fn last_kept(data: &Path) -> Option<PathBuf> {
    kept(data).pop()
}

/// Whether old packs were kept that the player hasn't been told of.
pub fn untold(data: &Path) -> bool {
    kept(data).iter().any(|folder| folder.join(UNTOLD).exists())
}

pub fn told(data: &Path) {
    for folder in kept(data) {
        let _ = std::fs::remove_file(folder.join(UNTOLD));
    }
}

/// Whether a swap was cut short and `finish` has something to do.
pub fn halfway(data: &Path) -> bool {
    data.join(OLD).exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Duration = Duration::ZERO;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("omoio-pack-folders-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(root: &Path, files: &[&str]) {
        for file in files {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, file).unwrap();
        }
    }

    fn update(data: &Path, release: &str, files: &[&str]) -> io::Result<()> {
        put(&fresh(data).unwrap(), files);
        swap(data, release)
    }

    /// What is in the packs' folder, but for Omoio's own two files.
    fn held(data: &Path) -> Vec<String> {
        let mut all = count(&downloaded(data)).unwrap();
        assert!(all.remove(LIST).is_some() && all.remove(VERSION).is_some());
        all.into_keys().collect()
    }

    fn nothing_beside(data: &Path) {
        let left: Vec<_> = std::fs::read_dir(data).unwrap().flatten().map(|entry| entry.file_name()).collect();
        assert_eq!(left, [DOWNLOADED[0]]);
        let inside: Vec<_> = std::fs::read_dir(data.join(DOWNLOADED[0])).unwrap().flatten().map(|entry| entry.file_name()).collect();
        assert_eq!(inside, [DOWNLOADED[1]], "Cemu reads whatever is in there");
    }

    #[test]
    fn an_update_keeps_the_players_packs_and_drops_what_the_makers_took_out() {
        let data = scratch("keeps");
        update(&data, "v1", &["Game/FPS/rules.txt", "Game/Old/rules.txt", "Game/Old/a.asm"]).unwrap();
        put(&downloaded(&data), &["Game/Mine/rules.txt", "Game/Mine/content/big.pak", "notes.txt", "Mine too/rules.txt", "Game/FPS/Thumbs.db"]);
        update(&data, "v2", &["Game/FPS/rules.txt", "Game/New/rules.txt"]).unwrap();
        assert_eq!(
            held(&data),
            ["game/fps/rules.txt", "game/mine/content/big.pak", "game/mine/rules.txt", "game/new/rules.txt", "mine too/rules.txt", "notes.txt"]
        );
        assert_eq!(std::fs::read_to_string(downloaded(&data).join(VERSION)).unwrap(), "v2");
        nothing_beside(&data);
        // They are still told from the download's own after it.
        update(&data, "v3", &["Game/New/rules.txt"]).unwrap();
        assert_eq!(held(&data).len(), 5);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_pack_of_the_communitys_the_player_changed_is_kept_as_they_have_it() {
        let data = scratch("changed");
        update(&data, "v1", &["Game/FPS/rules.txt", "Game/FPS/a.asm", "Game/Same/rules.txt"]).unwrap();
        let changed = downloaded(&data).join("Game/FPS/a.asm");
        std::fs::write(&changed, "faster").unwrap();
        for release in ["v2", "v3"] {
            update(&data, release, &["Game/FPS/rules.txt", "Game/FPS/a.asm"]).unwrap();
            assert_eq!(std::fs::read_to_string(&changed).unwrap(), "faster");
            assert_eq!(held(&data), ["game/fps/a.asm", "game/fps/rules.txt"]);
        }
        nothing_beside(&data);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn packs_from_before_the_list_are_kept_unless_the_new_download_has_them() {
        let data = scratch("no-list");
        put(&downloaded(&data), &["version.txt", "Game/FPS/rules.txt", "Game/FPS/old.asm", "Game/Mine/rules.txt"]);
        update(&data, "v2", &["Game/FPS/rules.txt"]).unwrap();
        assert_eq!(held(&data), ["game/fps/rules.txt", "game/mine/rules.txt"]);
        // It may have been the player's, so it is out of Cemu's sight and
        // not deleted.
        assert!(data.join(BEFORE).join("Game/FPS/old.asm").is_file());
        assert_eq!(last_kept(&data), Some(data.join(BEFORE)));
        assert!(untold(&data));
        told(&data);
        assert!(!untold(&data) && last_kept(&data).is_some());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn nothing_is_kept_aside_when_the_old_packs_came_again_as_they_were() {
        let data = scratch("same-again");
        put(&downloaded(&data), &["version.txt", "Game/FPS/rules.txt", "Game/Mine/rules.txt"]);
        update(&data, "v2", &["Game/FPS/rules.txt", "Game/New/rules.txt"]).unwrap();
        assert_eq!(held(&data), ["game/fps/rules.txt", "game/mine/rules.txt", "game/new/rules.txt"]);
        assert!(!untold(&data) && last_kept(&data).is_none());
        nothing_beside(&data);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn where_both_want_one_place_the_players_pack_has_it() {
        let data = scratch("same-place");
        update(&data, "v1", &["Game/FPS/rules.txt", "Other/A/rules.txt", "Third/rules.txt"]).unwrap();
        let packs = downloaded(&data);
        put(&packs, &["Game/Mine/rules.txt", "Other/rules.txt", "Third/content/swapped.pak"]);
        std::fs::write(packs.join("Game/Mine/rules.txt"), "the player's").unwrap();
        put(&packs, &["Deep/Mine/rules.txt"]);
        // Windows takes "game/mine" for the player's "Game/Mine", Linux's
        // Cemu reads them as two folders.
        let (same, also) = if cfg!(windows) { ("game/mine/rules.txt", "game/mine/more.asm") } else { ("Game/Mine/rules.txt", "Game/Mine/more.asm") };
        update(&data, "v2", &[same, also, "Other/A/rules.txt", "Third/rules.txt", "Deep/rules.txt"]).unwrap();
        assert_eq!(std::fs::read_to_string(packs.join("Game/Mine/rules.txt")).unwrap(), "the player's");
        assert_eq!(
            held(&data),
            [
                "deep/mine/rules.txt",
                "game/mine/rules.txt",
                "other/a/rules.txt",
                "other/rules.txt",
                "third/content/swapped.pak",
                "third/rules.txt"
            ]
        );
        let list = listed(&packs).unwrap().unwrap();
        assert!(list.is_empty(), "none of them is the download's: {list:?}");
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn an_update_cut_short_anywhere_loses_nothing() {
        let data = scratch("halfway");
        let (packs, old) = (downloaded(&data), data.join(OLD));
        let mine = "Game/Mine/rules.txt";
        update(&data, "v1", &["Game/FPS/rules.txt"]).unwrap();
        put(&packs, &[mine, "Game/Second/rules.txt"]);

        // Closed after the old packs went aside and before the new ones came.
        std::fs::rename(&packs, &old).unwrap();
        assert!(halfway(&data));
        finish(&data, NOW).unwrap();
        assert!(packs.join(mine).is_file() && !halfway(&data));

        // Closed with the new ones in and one of the player's two moved.
        std::fs::rename(&packs, &old).unwrap();
        put(&packs, &["Game/FPS/rules.txt", "Game/New/rules.txt"]);
        let list: Vec<String> = count(&packs).unwrap().into_iter().map(|(name, sum)| format!("{sum} {name}")).collect();
        std::fs::write(packs.join(LIST), list.join("\n")).unwrap();
        std::fs::write(packs.join(VERSION), "v2").unwrap();
        std::fs::create_dir_all(packs.join("Game")).unwrap();
        std::fs::rename(old.join("Game/Mine"), packs.join("Game/Mine")).unwrap();
        // The next update meets it as well.
        update(&data, "v3", &["Game/New/rules.txt"]).unwrap();
        assert_eq!(held(&data), ["game/mine/rules.txt", "game/new/rules.txt", "game/second/rules.txt"]);
        nothing_beside(&data);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_pack_put_there_again_meanwhile_is_kept_beside_the_first() {
        let data = scratch("twice");
        update(&data, "v1", &["Game/FPS/rules.txt"]).unwrap();
        put(&downloaded(&data), &["Mine/rules.txt"]);
        put(&data.join(OLD), &["Mine/rules.txt", "Mine/first.txt"]);
        std::fs::write(data.join(OLD).join(LIST), "").unwrap();
        finish(&data, NOW).unwrap();
        assert_eq!(held(&data), ["game/fps/rules.txt", "mine (2)/first.txt", "mine (2)/rules.txt", "mine/rules.txt"]);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_something_has_open_leaves_the_old_packs_as_they_were() {
        let data = scratch("open");
        update(&data, "v1", &["Game/FPS/rules.txt"]).unwrap();
        put(&downloaded(&data), &["Mine/rules.txt"]);
        let before = held(&data);
        let open = std::fs::File::open(downloaded(&data).join("Mine/rules.txt")).unwrap();
        assert!(update(&data, "v2", &["Game/New/rules.txt"]).is_err());
        drop(open);
        assert_eq!(held(&data), before);
        assert_eq!(std::fs::read_to_string(downloaded(&data).join(VERSION)).unwrap(), "v1");
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A player with little room keeps a pack on another drive and links to it.
    #[test]
    fn a_link_is_moved_as_a_link_and_what_it_leads_to_is_left_alone() {
        let data = scratch("link");
        update(&data, "v1", &["Game/FPS/rules.txt"]).unwrap();
        let elsewhere = scratch("link-elsewhere");
        put(&elsewhere, &["rules.txt", "content/big.pak"]);
        let link = downloaded(&data).join("Game").join("Linked");
        // A junction, which needs no rights to make.
        #[cfg(windows)]
        {
            let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&elsewhere).output().unwrap();
            assert!(made.status.success());
        }
        #[cfg(target_os = "linux")]
        std::os::unix::fs::symlink(&elsewhere, &link).unwrap();
        update(&data, "v2", &["Game/FPS/rules.txt"]).unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert!(link.join("content/big.pak").is_file() && elsewhere.join("content/big.pak").is_file());
        let _ = std::fs::remove_dir(&link);
        let _ = std::fs::remove_dir_all(&data);
        let _ = std::fs::remove_dir_all(&elsewhere);
    }
}
