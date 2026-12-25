//! How long each game has been played and when it was last, kept for good.
//! The Logs page's sessions are pruned with their logs and can be deleted
//! all at once, so the totals have a file of their own, outside the logs
//! folder, and nothing that clears logs touches it.
//!
//! What counts is the time the emulator had the game open, by the clock. A
//! game paused in its own menu counts, since no emulator says when one is,
//! and so does the time it waits behind Big Picture, where it runs on. A
//! start the emulator refused, or whose window never came, counts as nothing,
//! and neither does the time the PC sleeps (session.rs, `Awake`).

use super::playlog::{Ending, Session};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Played {
    pub seconds: u64,
    /// The last moment it was open, in Unix seconds.
    pub last: u64,
    /// How much of `seconds` was played in an emulator from before Omoio
    /// (bring_over.rs). In the same file, so the time is never there without
    /// it and never added twice.
    #[serde(default)]
    pub brought: u64,
}

/// By title id, which names a game's library entry too.
pub type Totals = BTreeMap<String, Played>;

/// One at a time from reading to writing, so two games' ends never lose one
/// another's time.
static WRITER: Mutex<()> = Mutex::new(());

/// Every game's total, from Omoio's data folder. The first time ever, they
/// start from the sessions still kept.
pub fn read(data: &Path) -> Result<Totals, String> {
    let _writer = WRITER.lock().unwrap_or_else(PoisonError::into_inner);
    open(data)
}

/// Adds the sessions of an Omoio from before the totals, played after going
/// back to it: that one keeps only its sessions. What the totals started from
/// is older than the last moment in them, so nothing is added twice.
pub fn catch_up(data: &Path) -> Result<(), String> {
    let _writer = WRITER.lock().unwrap_or_else(PoisonError::into_inner);
    let mut totals = open(data)?;
    let last = totals.values().map(|game| game.last).max().unwrap_or(0);
    let mut missed = kept_sessions(data)?;
    missed.retain(|session| !session.counted && session.started.parse().is_ok_and(|at: u64| at > last));
    let missed = seed(&missed);
    if missed.is_empty() {
        return Ok(());
    }
    for (title_id, played) in missed {
        count(&mut totals, &title_id, played.seconds, played.last);
    }
    save(data, &totals)
}

/// Adds time to a game's total and moves its last played time on.
pub fn add(data: &Path, title_id: &str, seconds: u64, at: u64) -> Result<(), String> {
    let _writer = WRITER.lock().unwrap_or_else(PoisonError::into_inner);
    let mut totals = open(data)?;
    count(&mut totals, title_id, seconds, at);
    save(data, &totals)
}

/// Adds what a game was played before Omoio, `played` seconds in all, less
/// what of it came over earlier. `false` when nothing is new. When it was last
/// played stays: not every emulator says.
pub fn bring(data: &Path, title_id: &str, played: u64) -> Result<bool, String> {
    let _writer = WRITER.lock().unwrap_or_else(PoisonError::into_inner);
    let mut totals = open(data)?;
    let game = totals.entry(title_id.to_string()).or_default();
    if played <= game.brought {
        return Ok(false);
    }
    game.seconds += played - game.brought;
    game.brought = played;
    save(data, &totals).map(|()| true)
}

fn count(totals: &mut Totals, title_id: &str, seconds: u64, at: u64) {
    let game = totals.entry(title_id.to_string()).or_default();
    game.seconds += seconds;
    game.last = game.last.max(at);
}

/// The file made from the kept sessions is written before anything is added
/// to it, so no session is ever both in it and added again. One that isn't
/// readable as totals is set aside rather than written over.
fn open(data: &Path) -> Result<Totals, String> {
    let path = data.join("playtime.json");
    match std::fs::read(&path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(totals) => return Ok(totals),
            Err(_) => std::fs::rename(&path, super::library::aside(&path)).map_err(|e| e.to_string())?,
        },
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e.to_string()),
    }
    let totals = seed(&kept_sessions(data)?);
    save(data, &totals)?;
    Ok(totals)
}

/// Every kept session that can be read. A list that can't be opened is an
/// error, as the totals start from it only once.
fn kept_sessions(data: &Path) -> Result<Vec<Session>, String> {
    let kept = match std::fs::read(data.join("logs").join("sessions.json")) {
        Ok(bytes) => serde_json::from_slice::<Vec<serde_json::Value>>(&bytes).unwrap_or_default(),
        Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e.to_string()),
    };
    Ok(kept.into_iter().filter_map(|session| serde_json::from_value(session).ok()).collect())
}

/// A session's `started` is stamped as it ends (`keep_session_log`).
fn seed(sessions: &[Session]) -> Totals {
    let mut totals = Totals::new();
    for session in sessions.iter().filter(|session| session.ending != Ending::Refused) {
        count(&mut totals, &session.title_id, session.seconds, session.started.parse().unwrap_or(0));
    }
    totals
}

fn save(data: &Path, totals: &Totals) -> Result<(), String> {
    let text = serde_json::to_string_pretty(totals).map_err(|e| e.to_string())?;
    super::files::replace(&data.join("playtime.json"), text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("omoio-playtime-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("logs")).unwrap();
        dir
    }

    fn sessions(dir: &Path, kept: &[(&str, &str, u64, &str)]) {
        let all: Vec<String> = kept
            .iter()
            .map(|(id, started, seconds, ending)| {
                format!(
                    r#"{{"title_id":"{id}","title":"A game","started":"{started}","seconds":{seconds},"ending":"{ending}",
                    "machine":{{}},"problems":[],"log_file":"{id}-{started}.log"}}"#
                )
            })
            .collect();
        std::fs::write(dir.join("logs").join("sessions.json"), format!("[{}]", all.join(","))).unwrap();
    }

    #[test]
    fn totals_start_from_the_kept_sessions_once_and_outlive_them() {
        let dir = data("seed");
        sessions(
            &dir,
            &[("BLES01689", "300", 60, "closed"), ("BLES01689", "100", 40, "crashed"), ("SSPP52", "200", 9, "refused")],
        );
        let first = read(&dir).unwrap();
        assert_eq!(first["BLES01689"], Played { seconds: 100, last: 300, brought: 0 });
        assert!(!first.contains_key("SSPP52"), "a refused start is no play time");
        assert_eq!(read(&dir).unwrap(), first, "never seeded twice");

        // The next session goes into the logs after it is added here.
        add(&dir, "BLES01689", 5, 400).unwrap();
        sessions(&dir, &[("BLES01689", "400", 5, "closed")]);
        assert_eq!(read(&dir).unwrap()["BLES01689"], Played { seconds: 105, last: 400, brought: 0 });

        std::fs::remove_dir_all(dir.join("logs")).unwrap();
        assert_eq!(read(&dir).unwrap()["BLES01689"], Played { seconds: 105, last: 400, brought: 0 });
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_session_from_an_earlier_omoio_is_added_once() {
        let dir = data("catch-up");
        sessions(&dir, &[("BLES01689", "100", 40, "closed")]);
        read(&dir).unwrap();
        add(&dir, "BLES01689", 5, 200).unwrap();
        // The second was played in 0.4.0. The third is ours, and its window
        // never came.
        let list = dir.join("logs").join("sessions.json");
        sessions(
            &dir,
            &[("BLES01689", "100", 40, "closed"), ("SSPP52", "300", 60, "closed"), ("BLES01689", "400", 7, "crashed")],
        );
        let mut kept: Vec<Session> = serde_json::from_slice(&std::fs::read(&list).unwrap()).unwrap();
        kept[2].counted = true;
        std::fs::write(&list, serde_json::to_vec(&kept).unwrap()).unwrap();
        for _ in 0..2 {
            catch_up(&dir).unwrap();
            let totals = read(&dir).unwrap();
            assert_eq!(totals["SSPP52"], Played { seconds: 60, last: 300, brought: 0 });
            assert_eq!(totals["BLES01689"], Played { seconds: 45, last: 200, brought: 0 });
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn totals_wait_for_kept_sessions_that_cant_be_opened() {
        let dir = data("locked");
        sessions(&dir, &[("SSPP52", "100", 40, "closed")]);
        // Opened with no sharing, as a virus scanner may.
        let locked = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 0)
            .open(dir.join("logs").join("sessions.json"))
            .unwrap();
        assert!(read(&dir).is_err() && add(&dir, "SSPP52", 10, 200).is_err());
        assert!(!dir.join("playtime.json").exists());
        drop(locked);
        assert_eq!(read(&dir).unwrap()["SSPP52"], Played { seconds: 40, last: 100, brought: 0 });
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_kept_session_that_cant_be_read_costs_only_itself() {
        let dir = data("odd");
        sessions(&dir, &[("SSPP52", "100", 40, "closed"), ("SSPP52", "200", 5, "an ending of another version")]);
        assert_eq!(read(&dir).unwrap()["SSPP52"], Played { seconds: 40, last: 100, brought: 0 });
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_first_session_is_added_to_what_was_kept_before_it() {
        let dir = data("first");
        sessions(&dir, &[("SSPP52", "100", 40, "closed")]);
        add(&dir, "SSPP52", 10, 200).unwrap();
        assert_eq!(read(&dir).unwrap()["SSPP52"], Played { seconds: 50, last: 200, brought: 0 });
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unreadable_file_is_set_aside() {
        let dir = data("unreadable");
        std::fs::write(dir.join("playtime.json"), "{half").unwrap();
        assert_eq!(read(&dir).unwrap(), Totals::new());
        let kept = std::fs::read_dir(&dir).unwrap().flatten().map(|entry| entry.path()).find(|path| {
            path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("playtime.json.unreadable"))
        });
        assert_eq!(std::fs::read_to_string(kept.unwrap()).unwrap(), "{half");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
