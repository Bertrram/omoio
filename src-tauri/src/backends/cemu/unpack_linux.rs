//! Putting Cemu into Omoio's folder on Linux.
//!
//! No Linux build of Omoio's own Cemu is published, so it comes inside
//! Omoio's package, as `emulators/cemu-2.6-4-linux-x64.tar.zst` with its
//! SHA-256 beside it, and installing it is unpacking that. The official Cemu
//! is its AppImage (backends/appimage.rs). Either goes into `app`, and keeps
//! its data in the `portable` folder beside `app`, which a link beside the
//! program points to: Cemu takes a `portable` folder beside its program
//! (`CemuApp::DeterminePaths`, gui/CemuApp.cpp, Cemu v2.6).

use super::release;
use crate::backends::appimage;
use sha2::{Digest, Sha256};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

/// The folder in the archive that holds everything.
const TOP: &str = "Cemu_2.6-4";

const MISSING: &str = "This copy of Omoio came without its Cemu. Install Omoio again from its download page, \
                       or switch to the official Cemu.";

/// The packaged Cemu among Omoio's resources.
pub(super) fn packaged(app: &AppHandle) -> Result<PathBuf, String> {
    let resources = app.path().resource_dir().map_err(|e| e.to_string())?;
    let archive = resources.join("emulators").join(release::OMOIO.file);
    if !archive.is_file() {
        crate::omoio_log::line(&format!("Cemu: {} isn't there", archive.display()));
        return Err(MISSING.to_string());
    }
    Ok(archive)
}

/// Whether the archive is the one the file beside it names, so one damaged in
/// the package or on the drive is never unpacked.
pub(super) fn check(archive: &Path) -> Result<(), String> {
    const DAMAGED: &str = "Omoio's Cemu is damaged. Install Omoio again from its download page.";
    let mut beside = archive.as_os_str().to_owned();
    beside.push(".sha256");
    let listed = std::fs::read_to_string(PathBuf::from(beside)).map_err(|_| DAMAGED.to_string())?;
    let wanted = listed.split_whitespace().next().unwrap_or_default().to_ascii_lowercase();
    let mut file = std::fs::File::open(archive).map_err(|_| DAMAGED.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 16];
    loop {
        match file.read(&mut buffer).map_err(|_| DAMAGED.to_string())? {
            0 => break,
            read => hasher.update(&buffer[..read]),
        }
    }
    let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    (got == wanted).then_some(()).ok_or_else(|| DAMAGED.to_string())
}

/// Where the program of the Cemu in `dir` is: Omoio's build lies in `app`
/// itself, and the official AppImage keeps its one in `app/usr/bin`.
pub(super) fn program(dir: &Path) -> PathBuf {
    let own = dir.join(appimage::APP).join("Cemu");
    if own.is_file() {
        own
    } else {
        dir.join(appimage::APP).join("usr").join("bin").join("Cemu")
    }
}

/// The game profiles the installed Cemu comes with.
pub(super) fn shipped_profiles(dir: &Path) -> PathBuf {
    let own = dir.join(appimage::APP).join("gameProfiles");
    if own.is_dir() {
        own
    } else {
        dir.join(appimage::APP).join("usr").join("share").join("Cemu").join("gameProfiles")
    }
}

fn link(target: &str, at: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

/// Unpacks Omoio's build from `archive` into `app` of `dir`.
pub(super) fn unpack_packaged(archive: &Path, dir: &Path, version: &str) -> io::Result<()> {
    appimage::tidy(dir)?;
    let part = dir.join("app.part");
    std::fs::create_dir_all(&part)?;
    let zstd = zstd::Decoder::new(std::fs::File::open(archive)?)?;
    let mut tar = tar::Archive::new(zstd);
    // `unpack` refuses any name that climbs out of the folder.
    tar.unpack(&part)?;
    let top = part.join(TOP);
    if !top.join("Cemu").is_file() {
        return Err(io::Error::other("the archive holds no Cemu"));
    }
    link("../portable", &top.join("portable"))?;
    std::fs::write(top.join(super::VERSION_FILE), version)?;
    appimage::swap_in(dir, &top)?;
    std::fs::remove_dir_all(&part)
}

/// Unpacks the official Cemu's AppImage into `app` of `dir`.
pub(super) fn unpack_official(appimage_file: &Path, dir: &Path, version: &str) -> io::Result<()> {
    appimage::install(appimage_file, dir, |new| {
        let beside = new.join("usr").join("bin");
        link("../../../portable", &beside.join("portable"))?;
        // In portable mode Cemu looks for these beside its program.
        link("../share/Cemu/gameProfiles", &beside.join("gameProfiles"))?;
        link("../share/Cemu/resources", &beside.join("resources"))?;
        std::fs::write(new.join(super::VERSION_FILE), version)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("omoio-cemu-unpack-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn packed(dir: &Path, program: &str) -> PathBuf {
        let from = dir.join("from");
        let _ = std::fs::remove_dir_all(&from);
        std::fs::create_dir_all(from.join(TOP).join("gameProfiles").join("default")).unwrap();
        std::fs::write(from.join(TOP).join("Cemu"), program).unwrap();
        let archive = dir.join("cemu.tar.zst");
        let out = zstd::Encoder::new(std::fs::File::create(&archive).unwrap(), 1).unwrap();
        let mut tar = tar::Builder::new(out);
        tar.append_dir_all(TOP, from.join(TOP)).unwrap();
        tar.into_inner().unwrap().finish().unwrap();
        archive
    }

    #[test]
    fn omoios_cemu_is_unpacked_again_and_portable_stays() {
        let dir = scratch("again");
        let cemu = dir.join("cemu");
        std::fs::create_dir_all(cemu.join("portable")).unwrap();
        std::fs::write(cemu.join("portable").join("keys.txt"), "mine").unwrap();
        for version in ["first", "second"] {
            unpack_packaged(&packed(&dir, version), &cemu, version).unwrap();
            assert_eq!(std::fs::read_to_string(program(&cemu)).unwrap(), version);
            assert_eq!(std::fs::read_to_string(cemu.join("app/portable/keys.txt")).unwrap(), "mine");
            assert_eq!(std::fs::read_to_string(cemu.join("app/omoio-version.txt")).unwrap(), version);
        }
        assert_eq!(shipped_profiles(&cemu), cemu.join("app/gameProfiles"));
        assert!(!cemu.join("app.part").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_the_archive_named_beside_it_is_taken() {
        let dir = scratch("check");
        let archive = packed(&dir, "x");
        assert!(check(&archive).is_err(), "nothing names it");
        let beside = dir.join("cemu.tar.zst.sha256");
        let sum: String =
            Sha256::digest(std::fs::read(&archive).unwrap()).iter().map(|b| format!("{b:02x}")).collect();
        std::fs::write(&beside, format!("{sum}  cemu.tar.zst\n")).unwrap();
        assert_eq!(check(&archive), Ok(()));
        std::fs::write(&archive, "damaged").unwrap();
        assert!(check(&archive).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
