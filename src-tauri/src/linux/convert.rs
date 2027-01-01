//! The copy the figures' pictures are read from is made through Cemu's Title
//! Manager, which Omoio works on Windows only (backends/cemu/convert.rs).

use std::path::Path;
use std::sync::atomic::AtomicBool;

#[allow(clippy::too_many_arguments, reason = "the same as on Windows")]
pub fn make_wua(
    _exe: &Path,
    _settings: &Path,
    _english: &str,
    _disc: &Path,
    _title: &str,
    _into: &Path,
    _progress: &dyn Fn(u32),
    _cancel: &AtomicBool,
) -> Result<(), String> {
    Err("Omoio can't make a copy of a Wii U game on Linux yet.".to_string())
}
