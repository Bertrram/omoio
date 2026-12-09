//! Omoio's own log, `%APPDATA%\Omoio\logs\omoio.log`: what Omoio saw and did
//! that no emulator's log holds, such as which pads it found and what it did
//! on a portal. The emulators' logs are kept per game on the Logs page; this
//! one sits beside them in the same folder, which Settings opens. Once it
//! passes a megabyte it becomes omoio.old.log and a new one starts, so two
//! are kept at most.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const LIMIT: u64 = 1024 * 1024;

fn folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Omoio").join("logs"))
}

pub fn path() -> Option<PathBuf> {
    Some(folder()?.join("omoio.log"))
}

/// Writes one line, stamped with the time in UTC. Never fails out loud: a
/// log that can't be written must not stop what it describes.
pub fn line(what: &str) {
    static WRITING: Mutex<()> = Mutex::new(());
    let _one_at_a_time = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (Some(folder), Some(path)) = (folder(), path()) else {
        return;
    };
    if std::fs::create_dir_all(&folder).is_err() {
        return;
    }
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > LIMIT) {
        let _ = std::fs::rename(&path, folder.join("omoio.old.log"));
    }
    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let _ = writeln!(file, "{} {what}", stamp(now.as_millis() as u64));
}

/// `2026-12-09 14:03:07.250`, from milliseconds since 1970 in UTC. The
/// date is Howard Hinnant's `civil_from_days`
/// (howardhinnant.github.io/date_algorithms.html), as no crate in the build
/// formats a date.
fn stamp(millis: u64) -> String {
    let secs = millis / 1000;
    let days = (secs / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let in_day = secs % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}.{:03}",
        in_day / 3600,
        in_day / 60 % 60,
        in_day % 60,
        millis % 1000
    )
}

#[cfg(test)]
mod tests {
    use super::stamp;

    #[test]
    fn times_are_written_in_utc() {
        assert_eq!(stamp(0), "1970-01-01 00:00:00.000");
        // 9 December 2026, 14:03:07.250 UTC.
        assert_eq!(stamp(1_796_824_987_250), "2026-12-09 14:03:07.250");
        assert_eq!(stamp(951_782_400_000), "2000-02-29 00:00:00.000", "a leap day");
    }
}
