//! The one Azahar release Omoio installs: the newest it has been checked
//! against.
//!
//! Omoio writes Azahar's settings by name, finds its game's window by its
//! title and pauses it with a key of its own (window.rs). All of that was
//! read in Azahar's source at this release and tried on it, and a later one
//! can change any of it, so Omoio goes no further until the next has been
//! read and tried, as it does with Cemu and Dolphin.
//!
//! Azahar publishes two Windows builds. This is the one it builds with MXE,
//! which needs no Visual C++ runtime. The download is a fixed file, and the
//! SHA-256 is the one GitHub publishes for it (read 22 December 2026).

/// The release's tag, which is its name.
pub const VERSION: &str = "2127.1.1";

#[cfg(windows)]
pub const DOWNLOAD: &str =
    "https://github.com/azahar-emu/azahar/releases/download/2127.1.1/azahar-windows-mxe-2127.1.1.zip";

/// Azahar's one Linux build, an AppImage, whose SHA-256 was checked against
/// the file on 27 December 2026.
#[cfg(target_os = "linux")]
pub const DOWNLOAD: &str = "https://github.com/azahar-emu/azahar/releases/download/2127.1.1/azahar.AppImage";

/// The file's name, which is what it is saved as while it downloads.
#[cfg(windows)]
pub const FILE: &str = "azahar-windows-mxe-2127.1.1.zip";
#[cfg(target_os = "linux")]
pub const FILE: &str = "azahar.AppImage";

/// SHA-256 of `DOWNLOAD`, as hex. 94,281,880 bytes.
#[cfg(windows)]
pub const SHA256: &str = "1801ed086a66bc7150b372eda2586ad70c111349f71a84ab1e1ef0e8ed1b3294";
#[cfg(target_os = "linux")]
pub const SHA256: &str = "0338235f2391744ec4ce11b624e5d4b1ff59b344175f91d5e7d7c2c65fd59641";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::versions::is_newer_release;

    #[cfg(target_os = "linux")]
    #[test]
    fn the_linux_download_is_the_release() {
        assert!(DOWNLOAD.ends_with(&format!("/releases/download/{VERSION}/{FILE}")));
        assert_eq!(FILE, "azahar.AppImage");
        assert_eq!(SHA256.len(), 64);
        assert!(SHA256.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    }

    #[cfg(windows)]
    #[test]
    fn the_download_is_the_release() {
        assert_eq!(FILE, format!("azahar-windows-mxe-{VERSION}.zip"));
        assert!(DOWNLOAD.ends_with(&format!("/releases/download/{VERSION}/{FILE}")));
        assert_eq!(SHA256.len(), 64);
        assert!(SHA256.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    }

    #[test]
    fn an_older_azahar_is_updated_to_the_checked_release_and_no_further() {
        assert!(is_newer_release(VERSION, "2127.1"));
        assert!(is_newer_release(VERSION, "2126.0"));
        assert!(!is_newer_release(VERSION, VERSION), "the checked release is kept");
        assert!(!is_newer_release(VERSION, "2128"), "a newer Azahar is never taken back");
    }
}
