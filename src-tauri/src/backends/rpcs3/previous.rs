//! The RPCS3 build before the one installed, kept so a player can go back
//! when an update makes a game worse.
//!
//! An update unpacks over the old build, so the files it is about to replace
//! are copied first, about 150 MB. RPCS3's settings, saves and caches live
//! beside them and are left alone: both builds use the same ones, and RPCS3
//! passes over a setting it doesn't know (Utilities/Config.cpp line 507,
//! RPCS3/rpcs3 7172747, read 22 December 2026).

use crate::archive::safe_join;
use std::path::{Path, PathBuf};

/// The first build with the portal server (rpcs3/portal_ipc.rs). Omoio never
/// goes back past it, since older builds fill the portal much slower.
const PORTAL_SERVER: u32 = 20280;

fn folder(install: &Path) -> PathBuf {
    install.join("previous-build")
}

/// Whether a build such as "0.0.43-20565-eee3f0f7" is new enough to keep.
fn new_enough(version: &str) -> bool {
    version.split('-').nth(1).and_then(|build| build.parse::<u32>().ok()).is_some_and(|build| build >= PORTAL_SERVER)
}

/// Keeps the build now in `install`, which is `version`, before `names`, the
/// files of the build replacing it, are unpacked over it.
pub fn keep(install: &Path, version: &str, names: &[String]) -> std::io::Result<()> {
    if !new_enough(version) {
        return Ok(());
    }
    // Put together beside the one kept before, so a copy that stops part way,
    // on a full disk say, leaves that one whole.
    let part = install.join("previous-build.part");
    let _ = std::fs::remove_dir_all(&part);
    let copied = copy_files(install, &part.join("files"), names)
        .and_then(|()| std::fs::write(part.join("version.txt"), version));
    if let Err(e) = copied {
        let _ = std::fs::remove_dir_all(&part);
        return Err(e);
    }
    let kept = folder(install);
    if kept.exists() {
        std::fs::remove_dir_all(&kept)?;
    }
    std::fs::rename(&part, &kept)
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

/// The version kept, when there is one to go back to.
pub fn version(install: &Path) -> Option<String> {
    let kept = folder(install);
    let version = std::fs::read_to_string(kept.join("version.txt")).ok()?;
    (new_enough(&version) && kept.join("files").join("rpcs3.exe").is_file()).then_some(version)
}

/// Puts the kept build back over the one installed. What was kept is only
/// taken away once all of it is back, so a try that failed can be made again.
pub fn restore(install: &Path) -> std::io::Result<()> {
    let files = folder(install).join("files");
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
    let _ = std::fs::remove_dir_all(folder(install));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "0.0.43-20564-1a2b3c4d";

    fn install(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("omoio-previous-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("qt6")).unwrap();
        std::fs::create_dir_all(dir.join("config")).unwrap();
        std::fs::write(dir.join("rpcs3.exe"), b"old").unwrap();
        std::fs::write(dir.join("qt6").join("qwindows.dll"), b"old").unwrap();
        std::fs::write(dir.join("config").join("config.yml"), b"mine").unwrap();
        dir
    }

    fn read(dir: &Path, name: &str) -> String {
        std::fs::read_to_string(dir.join(name)).unwrap()
    }

    #[test]
    fn going_back_puts_the_old_program_back_and_leaves_the_settings() {
        let dir = install("back");
        let names = ["rpcs3.exe", "qt6", "qt6/qwindows.dll", "new.dll", "../outside.txt"].map(String::from);
        keep(&dir, OLD, &names).unwrap();
        assert_eq!(version(&dir).as_deref(), Some(OLD));

        for name in ["rpcs3.exe", "qt6/qwindows.dll", "new.dll", "config/config.yml"] {
            std::fs::write(dir.join(name), b"new").unwrap();
        }
        restore(&dir).unwrap();
        assert_eq!(read(&dir, "rpcs3.exe"), "old");
        assert_eq!(read(&dir, "qt6/qwindows.dll"), "old");
        assert_eq!(read(&dir, "config/config.yml"), "new", "the player's own files stay");
        assert_eq!(version(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_build_without_the_portal_server_is_never_kept() {
        assert!(new_enough("0.0.43-20280-dfc486f0"));
        assert!(!new_enough("0.0.43-20279-00000000"));
        assert!(!new_enough("unknown"));
        let dir = install("too-old");
        keep(&dir, "0.0.42-19985-6ba56a52", &["rpcs3.exe".to_string()]).unwrap();
        assert_eq!(version(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
