//! The one Dolphin release Omoio installs: the newest it has been checked
//! against.
//!
//! Omoio drives Dolphin's own windows from outside (its Skylanders portal),
//! writes its controller profiles with the names its input code gives each
//! pad, and sets values in its settings files by name. Every one of those
//! was read in Dolphin's source at this release, and a later release can
//! change any of them, so Omoio goes no further than this release until the
//! next one has been read and tried, as it does with Cemu.
//!
//! The download is a fixed file, so it is checked against the SHA-256 it had
//! when it was checked (8 October 2026: downloaded twice, the same both
//! times). Dolphin publishes no checksum for the archive itself.

/// The release, as Dolphin names it: year and month, and a letter for a fix.
#[cfg(windows)]
pub const VERSION: &str = "2609a";
/// Dolphin's first release with a Linux AppImage. What Omoio reads and writes
/// of it was checked against its source (tag 2612, 27 December 2026).
#[cfg(target_os = "linux")]
pub const VERSION: &str = "2612";

/// The Windows build of `VERSION`, from Dolphin's own download server, the
/// one dolphin-emu.org/download links to.
#[cfg(windows)]
pub const DOWNLOAD: &str = "https://dl.dolphin-emu.org/releases/2609a/dolphin-2609a-x64.7z";
/// SHA-256 checked on 27 December 2026, downloaded twice.
#[cfg(target_os = "linux")]
pub const DOWNLOAD: &str = "https://dl.dolphin-emu.org/releases/2612/dolphin-2612-x64.AppImage";

/// The file's name, which is what it is saved as while it downloads.
#[cfg(windows)]
pub const FILE: &str = "dolphin-2609a-x64.7z";
#[cfg(target_os = "linux")]
pub const FILE: &str = "dolphin-2612-x64.AppImage";

/// SHA-256 of `DOWNLOAD`, as hex. 20,037,671 bytes.
#[cfg(windows)]
pub const SHA256: &str = "bbfd13bf9e6d2a4164a15c392b1f32a9b18150e5136746b388704608fbb60f76";
#[cfg(target_os = "linux")]
pub const SHA256: &str = "ed4559203f9212cd9a265dd5cdec08219b8918f5b7fea75f9a32a67ac688bd01";

/// The one folder the archive holds everything in.
#[cfg(windows)]
pub const TOP_FOLDER: &str = "Dolphin-x64";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::versions::is_newer_release;

    #[cfg(target_os = "linux")]
    #[test]
    fn the_linux_download_is_the_release() {
        assert!(DOWNLOAD.ends_with(&format!("/releases/{VERSION}/{FILE}")));
        assert_eq!(FILE, format!("dolphin-{VERSION}-x64.AppImage"));
        assert_eq!(SHA256.len(), 64);
        assert!(SHA256.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert!(is_newer_release(VERSION, "2609a"));
        assert!(!is_newer_release(VERSION, VERSION), "the checked release is kept");
    }

    #[cfg(windows)]
    #[test]
    fn the_download_is_the_release() {
        assert!(DOWNLOAD.contains(&format!("/releases/{VERSION}/")));
        assert!(DOWNLOAD.ends_with(&format!("/{FILE}")));
        assert!(FILE.ends_with("-x64.7z"), "the Windows build for x64");
        assert!(FILE.contains(VERSION));
        assert_eq!(SHA256.len(), 64);
        assert!(SHA256.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    }

    #[cfg(windows)]
    #[test]
    fn an_older_dolphin_is_updated_to_the_checked_release_and_no_further() {
        assert!(is_newer_release(VERSION, "2609"));
        assert!(is_newer_release(VERSION, "2606"));
        assert!(!is_newer_release(VERSION, "2609a"), "the checked release is kept");
        assert!(!is_newer_release(VERSION, "2612"), "a newer Dolphin is never taken back");
    }
}
