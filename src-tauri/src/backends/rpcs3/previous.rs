//! RPCS3 builds from before the one installed, kept so a player can go back
//! when an update makes a game worse.
//!
//! RPCS3 has several builds a day and Omoio updates it at every start, so the
//! build before this one is seldom the one that worked. Two are kept, at
//! least a week apart. One of them then always ran more than a week ago, so a
//! player has a week to find that a game got worse.
//!
//! An update unpacks over the old build, so the files it is about to replace
//! are copied first, about 150 MB. RPCS3's settings, saves and caches live
//! beside them and are left alone: both builds use the same ones, and RPCS3
//! passes over a setting it doesn't know (Utilities/Config.cpp line 507,
//! RPCS3/rpcs3 7172747, read 22 December 2026).

use crate::archive::safe_join;
use crate::core::versions::is_newer_release;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The first build with the portal server (rpcs3/portal_ipc.rs). Omoio never
/// goes back past it, since older builds fill the portal much slower.
const PORTAL_SERVER: u32 = 20280;

const APART: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const KEPT: usize = 2;

/// The file a kept build is told by. On Linux it is the build's AppImage,
/// which is all there is to keep and what going back unpacks.
#[cfg(windows)]
pub const PROGRAM: &str = "rpcs3.exe";
#[cfg(target_os = "linux")]
pub const PROGRAM: &str = "rpcs3.AppImage";

fn folder(install: &Path) -> PathBuf {
    install.join("previous-builds")
}

/// Written last, when a build is whole. Its time is when the build was kept.
fn stamp(install: &Path, version: &str) -> PathBuf {
    folder(install).join(version).join("kept")
}

/// Whether a build such as "0.0.43-20565-eee3f0f7" is new enough to keep.
fn new_enough(version: &str) -> bool {
    version.split('-').nth(1).and_then(|build| build.parse::<u32>().ok()).is_some_and(|build| build >= PORTAL_SERVER)
}

/// Every build kept and when, the latest kept first.
fn builds(install: &Path) -> Vec<(String, SystemTime)> {
    let mut found: Vec<(String, SystemTime)> = std::fs::read_dir(folder(install))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let version = entry.file_name().into_string().ok().filter(|name| new_enough(name))?;
            let kept = std::fs::metadata(stamp(install, &version)).ok()?.modified().ok()?;
            Some((version, kept))
        })
        .collect();
    found.sort_by_key(|(_, kept)| std::cmp::Reverse(*kept));
    found
}

/// Keeps the build now in `install`, which is `version`, before `names`, the
/// files of the build replacing it, are unpacked over it. Left out while the
/// last one kept is under a week old.
pub fn keep(install: &Path, version: &str, names: &[String]) -> std::io::Result<()> {
    let kept = builds(install);
    // A clock set back makes a build look kept in the future, which counts
    // as long ago, or nothing would be kept until that day.
    let recent = kept.first().is_some_and(|(_, at)| at.elapsed().is_ok_and(|age| age < APART));
    if !new_enough(version) || recent || kept.iter().any(|(name, _)| name == version) {
        return Ok(());
    }
    // Put together under another name, so a copy that stops part way, on a
    // full disk say, is never offered.
    let part = folder(install).join("part");
    let _ = std::fs::remove_dir_all(&part);
    let copied = copy_files(install, &part.join("files"), names).and_then(|()| std::fs::write(part.join("kept"), ""));
    if let Err(e) = copied {
        let _ = std::fs::remove_dir_all(&part);
        return Err(e);
    }
    let whole = folder(install).join(version);
    if whole.exists() {
        std::fs::remove_dir_all(&whole)?;
    }
    std::fs::rename(&part, &whole)?;
    for (old, _) in kept.iter().skip(KEPT - 1) {
        let _ = std::fs::remove_dir_all(folder(install).join(old));
    }
    Ok(())
}

/// Copies each of `names` that is a file in `from` to the same place in `to`.
fn copy_files(from: &Path, to: &Path, names: &[String]) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for name in names {
        let (Some(source), Some(target)) = (safe_join(from, name), safe_join(to, name)) else {
            continue;
        };
        if !source.is_file() {
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&source, &target)?;
    }
    Ok(())
}

/// The builds kept from before `installed`, the newest first.
pub fn before(install: &Path, installed: &str) -> Vec<String> {
    let mut found: Vec<String> = builds(install)
        .into_iter()
        .map(|(version, _)| version)
        .filter(|version| {
            is_newer_release(installed, version) && folder(install).join(version).join("files").join(PROGRAM).is_file()
        })
        .collect();
    found.sort_by(|a, b| is_newer_release(b, a).cmp(&is_newer_release(a, b)));
    found
}

/// Puts `version`, one of `before`, back over the build installed. It stays
/// kept, as the latest one: it is the build known to work, so the next
/// updates must not be what takes it away.
pub fn restore(install: &Path, version: &str) -> std::io::Result<()> {
    let files = folder(install).join(version).join("files");
    let mut names = Vec::new();
    let mut stack = vec![files.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(name) = path.strip_prefix(&files) {
                names.push(name.to_string_lossy().into_owned());
            }
        }
    }
    copy_files(&files, install, &names)?;
    std::fs::write(stamp(install, version), "")
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "0.0.43-20564-1a2b3c4d";
    const B: &str = "0.0.43-20570-2b3c4d5e";
    const C: &str = "0.0.43-20575-3c4d5e6f";
    const D: &str = "0.0.43-20600-4d5e6f70";

    fn install(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("omoio-previous-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("qt6")).unwrap();
        std::fs::create_dir_all(dir.join("config")).unwrap();
        std::fs::write(dir.join(PROGRAM), b"old").unwrap();
        std::fs::write(dir.join("qt6").join("qwindows.dll"), b"old").unwrap();
        std::fs::write(dir.join("config").join("config.yml"), b"mine").unwrap();
        dir
    }

    fn read(dir: &Path, name: &str) -> String {
        std::fs::read_to_string(dir.join(name)).unwrap()
    }

    fn exe() -> Vec<String> {
        vec![PROGRAM.to_string()]
    }

    fn kept_days_ago(dir: &Path, version: &str, days: u64) {
        let file = std::fs::File::options().write(true).open(stamp(dir, version)).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(days * 24 * 60 * 60)).unwrap();
    }

    #[test]
    fn going_back_puts_the_old_program_back_and_leaves_the_settings() {
        let dir = install("back");
        let names = [PROGRAM, "qt6", "qt6/qwindows.dll", "new.dll", "../outside.txt"].map(String::from);
        keep(&dir, A, &names).unwrap();
        assert_eq!(before(&dir, B), [A]);

        for name in [PROGRAM, "qt6/qwindows.dll", "new.dll", "config/config.yml"] {
            std::fs::write(dir.join(name), b"new").unwrap();
        }
        restore(&dir, A).unwrap();
        assert_eq!(read(&dir, PROGRAM), "old");
        assert_eq!(read(&dir, "qt6/qwindows.dll"), "old");
        assert_eq!(read(&dir, "config/config.yml"), "new", "the player's own files stay");
        assert!(before(&dir, A).is_empty(), "nothing to go back to from the oldest one");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_build_that_worked_outlasts_the_updates_after_it() {
        let dir = install("daily");
        keep(&dir, A, &exe()).unwrap();
        // The next day's update replaces B, where the game got worse.
        keep(&dir, B, &exe()).unwrap();
        assert_eq!(before(&dir, C), [A]);

        kept_days_ago(&dir, A, 8);
        keep(&dir, C, &exe()).unwrap();
        assert_eq!(before(&dir, D), [C, A], "the newest first");

        kept_days_ago(&dir, A, 16);
        kept_days_ago(&dir, C, 8);
        keep(&dir, D, &exe()).unwrap();
        assert_eq!(before(&dir, "0.0.43-20700-00000000"), [D, C], "two at most");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_build_gone_back_to_is_still_there_after_the_next_update() {
        let dir = install("returned");
        keep(&dir, A, &exe()).unwrap();
        kept_days_ago(&dir, A, 10);
        keep(&dir, B, &exe()).unwrap();
        restore(&dir, A).unwrap();
        keep(&dir, A, &exe()).unwrap();
        assert_eq!(before(&dir, C), [B, A]);
        // B is the one to go, though A was kept first.
        kept_days_ago(&dir, B, 9);
        kept_days_ago(&dir, A, 8);
        keep(&dir, C, &exe()).unwrap();
        assert_eq!(before(&dir, D), [C, A]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_build_without_the_portal_server_is_never_kept() {
        assert!(new_enough("0.0.43-20280-dfc486f0"));
        assert!(!new_enough("0.0.43-20279-00000000"));
        assert!(!new_enough("unknown"));
        let dir = install("too-old");
        keep(&dir, "0.0.42-19985-6ba56a52", &exe()).unwrap();
        assert!(before(&dir, A).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
