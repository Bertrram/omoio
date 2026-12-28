//! Putting an emulator's AppImage into Omoio's folder.
//!
//! An AppImage mounts itself with FUSE, which many systems don't have, and then
//! the process's program lies at a new path each time. So it is unpacked once,
//! with its own `--appimage-extract`, into `app` in the emulator's folder, and
//! started from there: `AppRun`, which hands over to the program inside, or the
//! program itself. Settings and saves are kept beside `app`, never in it.
//!
//! The new program is made ready beside the old one and swapped in whole, so an
//! install that stops part way, on a full disk or a power cut, leaves the old
//! one or the new one, never half of each.

use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// The folder in an emulator's own where its program is unpacked.
pub const APP: &str = "app";
const UNPACKING: &str = "app.part";
const NEW: &str = "app.new";
const OLD: &str = "app.old";

/// Puts back what an install that stopped part way left, and clears away what
/// it was making. Cheap, and asked for before every install.
pub fn tidy(folder: &Path) -> io::Result<()> {
    if !folder.join(APP).exists() && folder.join(OLD).is_dir() {
        std::fs::rename(folder.join(OLD), folder.join(APP))?;
    }
    for left in [UNPACKING, NEW, OLD] {
        remove(&folder.join(left))?;
    }
    Ok(())
}

fn remove(path: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(path) {
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

/// Unpacks `appimage` into `app` of `folder`, made whole before it takes the
/// old one's place. `finish` adds what the unpacked folder needs before then,
/// such as the version installed.
pub fn install(appimage: &Path, folder: &Path, finish: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    tidy(folder)?;
    let unpacked = extract(appimage, folder)?;
    finish(&unpacked)?;
    swap_in(folder, &unpacked)
}

/// `appimage` unpacked into a folder of its own under `folder`, not yet in use.
fn extract(appimage: &Path, folder: &Path) -> io::Result<PathBuf> {
    let part = folder.join(UNPACKING);
    std::fs::create_dir_all(&part)?;
    std::fs::set_permissions(appimage, std::fs::Permissions::from_mode(0o755))?;
    let appimage = std::path::absolute(appimage)?;
    let said = run_extract(&appimage, &part)?;
    if !said.status.success() {
        let why = String::from_utf8_lossy(&said.stderr);
        let why: String = why.chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect();
        crate::omoio_log::line(&format!("{} wouldn't unpack ({}): {why}", appimage.display(), said.status));
        // A full drive is told apart from a damaged download.
        if crate::core::files::free_space(folder).is_some_and(|free| free < 64 * 1024 * 1024) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        return Err(io::Error::other("the AppImage wouldn't unpack"));
    }
    // Most leave `squashfs-root`. RPCS3's leaves `AppDir`, with a link of
    // that name to it.
    let root = std::fs::canonicalize(part.join("squashfs-root"))?;
    if !root.starts_with(std::fs::canonicalize(&part)?) || !root.join("AppRun").exists() {
        return Err(io::Error::other("the AppImage held no program"));
    }
    let new = folder.join(NEW);
    std::fs::rename(&root, &new)?;
    remove(&part)?;
    Ok(new)
}

/// A program just written can be "busy" for a moment, while a process another
/// thread started meanwhile still holds it open.
fn run_extract(appimage: &Path, into: &Path) -> io::Result<std::process::Output> {
    let mut tries = 0;
    loop {
        let ran = crate::spawn::command(appimage)
            .arg("--appimage-extract")
            .current_dir(into)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output();
        match ran {
            Err(why) if why.kind() == io::ErrorKind::ExecutableFileBusy && tries < 100 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            ran => return ran,
        }
    }
}

/// Puts `new` where `app` is, in one step where the file system can exchange
/// two folders, and in two renames where it can't, which `tidy` mends.
pub fn swap_in(folder: &Path, new: &Path) -> io::Result<()> {
    let app = folder.join(APP);
    if !app.exists() {
        return std::fs::rename(new, &app);
    }
    if exchange(new, &app).is_ok() {
        return remove(new);
    }
    let old = folder.join(OLD);
    remove(&old)?;
    std::fs::rename(&app, &old)?;
    std::fs::rename(new, &app)?;
    remove(&old)
}

fn exchange(one: &Path, other: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let name = |path: &Path| std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other);
    let (one, other) = (name(one)?, name(other)?);
    // SAFETY: two paths ending in a zero, and no memory of ours is written.
    let done = unsafe {
        libc::syscall(libc::SYS_renameat2, libc::AT_FDCWD, one.as_ptr(), libc::AT_FDCWD, other.as_ptr(), libc::RENAME_EXCHANGE)
    };
    if done == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// What to start to run the program at `exe`: the `AppRun` above it when that
/// script hands over to this very program, so the process is the program's
/// own and finds its libraries, and else `exe` itself.
pub fn launcher(exe: &Path) -> PathBuf {
    let run = exe
        .ancestors()
        .skip(1)
        .find(|dir| dir.join("AppRun.wrapped").symlink_metadata().is_ok())
        .filter(|dir| {
            std::fs::canonicalize(dir.join("AppRun.wrapped"))
                .ok()
                .zip(std::fs::canonicalize(exe).ok())
                .is_some_and(|(wrapped, target)| wrapped == target)
                && dir.join("AppRun").is_file()
        });
    run.map_or_else(|| exe.to_path_buf(), |dir| dir.join("AppRun"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("omoio-appimage-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A script that stands in for an AppImage: it "unpacks" the way RPCS3's
    /// does, into `AppDir` with a link to it.
    fn fake(dir: &Path, says: &str) -> PathBuf {
        let file = dir.join("fake.AppImage");
        let script = format!(
            "#!/bin/sh\nmkdir -p AppDir/usr/bin\nprintf '{says}' > AppDir/usr/bin/prog\n\
             printf '#!/bin/sh\\n' > AppDir/AppRun\nln -s usr/bin/prog AppDir/AppRun.wrapped\n\
             ln -s ./AppDir squashfs-root\n"
        );
        std::fs::write(&file, script).unwrap();
        file
    }

    #[test]
    fn a_new_program_takes_the_old_ones_place_and_what_is_beside_it_stays() {
        let dir = scratch("swap");
        std::fs::create_dir_all(dir.join("portable")).unwrap();
        std::fs::write(dir.join("portable").join("save"), "mine").unwrap();
        for version in ["one", "two"] {
            install(&fake(&dir, version), &dir, |new| std::fs::write(new.join("version"), version)).unwrap();
            assert_eq!(std::fs::read_to_string(dir.join("app/usr/bin/prog")).unwrap(), version);
            assert_eq!(std::fs::read_to_string(dir.join("app/version")).unwrap(), version);
        }
        assert_eq!(std::fs::read_to_string(dir.join("portable/save")).unwrap(), "mine");
        for left in [UNPACKING, NEW, OLD] {
            assert!(!dir.join(left).exists(), "{left}");
        }
        let exe = dir.join("app/usr/bin/prog");
        assert_eq!(launcher(&exe), dir.join("app/AppRun"));
        assert_eq!(launcher(&dir.join("app/usr/bin/tool")), dir.join("app/usr/bin/tool"), "AppRun starts another");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_download_that_wont_unpack_leaves_the_old_program_as_it_was() {
        let dir = scratch("bad");
        install(&fake(&dir, "old"), &dir, |_| Ok(())).unwrap();
        let bad = dir.join("bad.AppImage");
        std::fs::write(&bad, "#!/bin/sh\nexit 1\n").unwrap();
        assert!(install(&bad, &dir, |_| Ok(())).is_err());
        let stopped = |_: &Path| Err(io::Error::other("stopped"));
        assert!(install(&fake(&dir, "new"), &dir, stopped).is_err());
        assert_eq!(std::fs::read_to_string(dir.join("app/usr/bin/prog")).unwrap(), "old");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_install_cut_short_between_the_two_renames_is_mended() {
        let dir = scratch("cut");
        std::fs::create_dir_all(dir.join(OLD)).unwrap();
        std::fs::write(dir.join(OLD).join("prog"), "old").unwrap();
        std::fs::create_dir_all(dir.join(NEW)).unwrap();
        tidy(&dir).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(APP).join("prog")).unwrap(), "old");
        assert!(!dir.join(NEW).exists() && !dir.join(OLD).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
