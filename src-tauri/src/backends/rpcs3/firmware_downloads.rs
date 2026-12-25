//! Finds the firmware the player downloads from Sony's page in their
//! Downloads folder, so there is no file for them to look for. Omoio never
//! downloads it. The folder is read only while a page that asks for the
//! firmware waits for it, its top level only, and only files with the name
//! Sony gives the firmware. Nothing in it is moved, changed or deleted.
use super::firmware::{newest, problem, version_in};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Manager};

/// How long a look waits after the one before.
pub const LOOK_EVERY: Duration = Duration::from_millis(1500);
/// A file unchanged for this long is one its browser is done with.
const SETTLED: Duration = Duration::from_secs(1);
/// A download that has stood still this long doesn't hold up a whole copy.
const STALLED: Duration = Duration::from_secs(10);
/// And one that has for this long isn't waited for any more.
const GIVEN_UP: Duration = Duration::from_secs(60);

const NO_FOLDER: &str = "Omoio can't open your Downloads folder. Once you have the file, choose it yourself.";

#[derive(Debug, PartialEq, serde::Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Found {
    Nothing,
    /// The browser is still writing it.
    Coming,
    Ready {
        path: PathBuf,
        version: String,
    },
    /// The only one there can't be used, and why.
    Unfit {
        says: String,
    },
}

/// What tells one state of a file from another.
type Stamp = (u64, Option<SystemTime>);

/// What the looks so far have seen of each file.
#[derive(Default)]
struct Watch {
    seen: HashMap<PathBuf, Seen>,
}

#[derive(Clone, Copy)]
struct Seen {
    stamp: Stamp,
    /// Since when it has been the way it is, as far as Omoio saw.
    since: Instant,
    /// It has changed while Omoio looked.
    moved: bool,
}

static WATCH: Mutex<Option<Watch>> = Mutex::new(None);
/// Copies RPCS3 found damaged, which would otherwise be taken again at once.
static DAMAGED: Mutex<Vec<(PathBuf, Stamp)>> = Mutex::new(Vec::new());

/// Read from the file itself, since a folder's list has the size a file had
/// when it was last closed.
fn stamp(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok().filter(|meta| meta.is_file())?;
    Some((meta.len(), meta.modified().ok()))
}

pub fn remember_damaged(path: &Path) {
    if let Some(stamp) = stamp(path) {
        DAMAGED.lock().unwrap().push((path.to_path_buf(), stamp));
    }
}

/// `PS3UPDAT.PUP`, and what browsers call the next copies of it:
/// `PS3UPDAT (1).PUP`, or `PS3UPDAT(1).PUP` in Firefox.
fn is_firmware(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let Some(rest) = name.strip_prefix("ps3updat").and_then(|rest| rest.strip_suffix(".pup")) else {
        return false;
    };
    let copy = rest.trim_start().strip_prefix('(').and_then(|rest| rest.strip_suffix(')'));
    rest.is_empty() || copy.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// What a browser writes into until the file is whole:
/// `PS3UPDAT.PUP.crdownload` in Chrome and Edge, `PS3UPDAT.x1y2z3.PUP.part`
/// in Firefox, beside an empty `PS3UPDAT.PUP`.
fn is_partial(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("ps3updat") && [".crdownload", ".part", ".partial"].iter().any(|end| name.ends_with(end))
}

/// Windows is asked where the Downloads folder is, since it can be moved.
fn downloads(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().download_dir().map_err(|e| {
        crate::omoio_log::line(&format!("Firmware: Windows gave no Downloads folder: {e}"));
        NO_FOLDER.to_string()
    })
}

/// One look in the Downloads folder. `begin` forgets what was seen before.
pub fn look(app: &AppHandle, begin: bool) -> Result<Found, String> {
    let dir = downloads(app)?;
    let mut watch = WATCH.lock().unwrap();
    if begin {
        *watch = None;
    }
    let damaged = DAMAGED.lock().unwrap().clone();
    let newest = newest(super::firmware::detect_version(app));
    watch.get_or_insert_default().look(&dir, &newest, &damaged, Instant::now()).map_err(|e| {
        crate::omoio_log::line(&format!("Firmware: couldn't read the Downloads folder: {}", e.kind()));
        NO_FOLDER.to_string()
    })
}

impl Watch {
    fn look(&mut self, dir: &Path, newest: &str, damaged: &[(PathBuf, Stamp)], now: Instant) -> std::io::Result<Found> {
        let mut seen = HashMap::new();
        let mut files = Vec::new();
        let mut moving = false;
        let mut waiting = false;
        for entry in std::fs::read_dir(dir)?.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let partial = is_partial(&name);
            if !partial && !is_firmware(&name) {
                continue;
            }
            let path = entry.path();
            let Some(stamp) = stamp(&path) else { continue };
            let now_seen = match self.seen.get(&path) {
                Some(before) if before.stamp == stamp => *before,
                before => Seen { stamp, since: now, moved: before.is_some() },
            };
            seen.insert(path.clone(), now_seen);
            let still = now.duration_since(now_seen.since);
            if partial {
                moving |= still < STALLED;
                waiting |= still < GIVEN_UP;
            } else {
                files.push((path, name, stamp, still, now_seen.moved || is_recent(stamp)));
            }
        }
        self.seen = seen;

        let mut best: Option<(PathBuf, String, Option<SystemTime>)> = None;
        // The one changed last is the one the player just downloaded.
        let mut unfit: Option<(String, Option<SystemTime>)> = None;
        for (path, name, stamp, still, fresh) in files {
            if still < SETTLED {
                waiting = true;
                continue;
            }
            let version = match problem(&path) {
                // A file that isn't whole yet may still be written to, but not
                // one left from days ago.
                Some(_) if fresh && still < STALLED => {
                    waiting = true;
                    continue;
                }
                Some(problem) => Err(problem.in_downloads(&name)),
                None if damaged.contains(&(path.clone(), stamp)) => Err(looks_damaged(&name)),
                None => version_in(&path).ok_or_else(|| looks_damaged(&name)),
            };
            let version = version.and_then(|version| {
                if super::compat::is_newer(newest, &version) {
                    return Err(format!(
                        "{name} in your Downloads folder is version {version}, and the newest is {newest}. Download it on Sony's page."
                    ));
                }
                Ok(version)
            });
            match version {
                Ok(version) => {
                    let better = best.as_ref().is_none_or(|(_, other, changed)| {
                        super::compat::is_newer(&version, other)
                            || (!super::compat::is_newer(other, &version) && stamp.1 > *changed)
                    });
                    if better {
                        best = Some((path, version, stamp.1));
                    }
                }
                Err(says) if unfit.as_ref().is_none_or(|(_, changed)| stamp.1 > *changed) => {
                    unfit = Some((says, stamp.1));
                }
                Err(_) => {}
            }
        }
        Ok(match (best, unfit) {
            (Some((path, version, _)), _) if !moving => Found::Ready { path, version },
            (Some(_), _) => Found::Coming,
            _ if waiting => Found::Coming,
            (None, Some((says, _))) => Found::Unfit { says },
            (None, None) => Found::Nothing,
        })
    }
}

/// Whether a file was last changed so lately that something may be writing it.
/// One Windows gives no time for, or a time to come, may be.
fn is_recent((_, changed): Stamp) -> bool {
    changed.and_then(|at| at.elapsed().ok()).is_none_or(|age| age < STALLED)
}

fn looks_damaged(name: &str) -> String {
    format!("{name} in your Downloads folder may be damaged. Download it again on Sony's page.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backends::rpcs3::firmware::tests::pup_of;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("omoio-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        /// `age` is how many seconds ago it was last changed.
        fn put(&self, name: &str, bytes: &[u8], age: u64) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, bytes).unwrap();
            let file = std::fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(SystemTime::now() - Duration::from_secs(age)).unwrap();
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Looks at the given seconds, with 4.93 the newest there is.
    struct Looks(Watch, Instant);

    impl Looks {
        fn new() -> Self {
            Self(Watch::default(), Instant::now())
        }

        fn at(&mut self, dir: &Path, seconds: u64) -> Found {
            self.0.look(dir, "4.93", &[], self.1 + Duration::from_secs(seconds)).unwrap()
        }
    }

    fn ready(path: &Path, version: &str) -> Found {
        Found::Ready { path: path.to_path_buf(), version: version.to_string() }
    }

    fn says(found: Found) -> String {
        match found {
            Found::Unfit { says } => says,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn knows_the_firmware_by_its_name_alone() {
        for name in ["PS3UPDAT.PUP", "ps3updat.pup", "PS3UPDAT (1).PUP", "PS3UPDAT(1).PUP", "PS3UPDAT (12).PUP"] {
            assert!(is_firmware(name), "{name}");
        }
        for name in [
            "PS3UPDAT.PUP.crdownload", "PS3UPDAT.PUP.part", "PS3UPDAT.PUP.zip", "PS4UPDATE.PUP", "MY PS3UPDAT.PUP",
            "PS3UPDAT ().PUP", "PS3UPDAT (1.PUP", "PS3UPDAT (a).PUP", "PS3UPDAT-old.PUP", "PS3UPDAT", "photo.jpg",
        ] {
            assert!(!is_firmware(name), "{name}");
        }
        for name in ["PS3UPDAT.PUP.crdownload", "PS3UPDAT (1).PUP.crdownload", "PS3UPDAT.x1y2z3.PUP.part", "PS3UPDAT.PUP.part"] {
            assert!(is_partial(name), "{name}");
        }
        assert!(!is_partial("holiday.mp4.part") && !is_partial("PS3UPDAT.PUP"));
    }

    #[test]
    fn takes_a_file_already_there_once_it_stands_still() {
        let folder = Folder::new("lying");
        let mut looks = Looks::new();
        folder.put("photo.jpg", b"x", 0);
        assert_eq!(looks.at(&folder.0, 0), Found::Nothing);
        let file = folder.put("PS3UPDAT.PUP", &pup_of("4.93"), 500);
        assert_eq!(looks.at(&folder.0, 2), Found::Coming, "seen once says nothing about its size");
        assert_eq!(looks.at(&folder.0, 4), ready(&file, "4.93"));
        assert!(file.exists(), "it stays where it is");
    }

    #[test]
    fn never_looks_inside_folders() {
        let folder = Folder::new("inside");
        std::fs::create_dir_all(folder.0.join("PS3").join("UPDATE")).unwrap();
        std::fs::create_dir(folder.0.join("PS3UPDAT.PUP")).unwrap();
        folder.put("PS3/UPDATE/PS3UPDAT.PUP", &pup_of("4.93"), 0);
        let mut looks = Looks::new();
        assert_eq!((looks.at(&folder.0, 0), looks.at(&folder.0, 5)), (Found::Nothing, Found::Nothing));
    }

    #[test]
    fn waits_for_chrome_to_finish() {
        let folder = Folder::new("chrome");
        let whole = pup_of("4.93");
        let mut looks = Looks::new();
        for (at, part) in [(0, 10), (2, 60), (4, whole.len())] {
            folder.put("PS3UPDAT.PUP.crdownload", &whole[..part], 0);
            assert_eq!(looks.at(&folder.0, at), Found::Coming);
        }
        let file = folder.0.join("PS3UPDAT.PUP");
        std::fs::rename(folder.0.join("PS3UPDAT.PUP.crdownload"), &file).unwrap();
        assert_eq!(looks.at(&folder.0, 6), Found::Coming);
        assert_eq!(looks.at(&folder.0, 8), ready(&file, "4.93"));
    }

    #[test]
    fn waits_for_firefox_which_leaves_an_empty_file_beside_it() {
        let folder = Folder::new("firefox");
        let mut looks = Looks::new();
        folder.put("PS3UPDAT.PUP", b"", 0);
        for at in 0..20 {
            folder.put("PS3UPDAT.x1y2z3.PUP.part", &vec![7; 10 + at as usize], 0);
            assert_eq!(looks.at(&folder.0, at * 5), Found::Coming, "after {} seconds", at * 5);
        }
    }

    #[test]
    fn waits_for_a_file_written_under_its_own_name() {
        let folder = Folder::new("plain");
        let whole = pup_of("4.93");
        let mut looks = Looks::new();
        for (at, part) in [(0, 20), (3, 60), (12, whole.len() - 1)] {
            folder.put("PS3UPDAT.PUP", &whole[..part], 0);
            assert_eq!(looks.at(&folder.0, at), Found::Coming);
        }
        let file = folder.put("PS3UPDAT.PUP", &whole, 0);
        assert_eq!(looks.at(&folder.0, 14), Found::Coming);
        assert_eq!(looks.at(&folder.0, 16), ready(&file, "4.93"));
    }

    #[test]
    fn says_so_of_a_half_file_and_takes_the_next_one() {
        let folder = Folder::new("half");
        let whole = pup_of("4.93");
        folder.put("PS3UPDAT.PUP", &whole[..whole.len() - 1], 500);
        let mut looks = Looks::new();
        assert_eq!(looks.at(&folder.0, 0), Found::Coming);
        let said = says(looks.at(&folder.0, 2));
        assert!(said.starts_with("PS3UPDAT.PUP in your Downloads folder is cut short"), "{said}");
        // The browser gives the next one another name, and starts on it.
        folder.put("PS3UPDAT (1).PUP.crdownload", &whole[..9], 0);
        assert_eq!(looks.at(&folder.0, 13), Found::Coming);
        std::fs::remove_file(folder.0.join("PS3UPDAT (1).PUP.crdownload")).unwrap();
        let next = folder.put("PS3UPDAT (1).PUP", &whole, 0);
        assert_eq!(looks.at(&folder.0, 15), Found::Coming);
        assert_eq!(looks.at(&folder.0, 17), ready(&next, "4.93"));
    }

    #[test]
    fn waits_for_an_old_file_that_is_written_over() {
        let folder = Folder::new("written over");
        let whole = pup_of("4.93");
        let mut looks = Looks::new();
        folder.put("PS3UPDAT.PUP", &whole[..20], 500);
        looks.at(&folder.0, 0);
        folder.put("PS3UPDAT.PUP", &whole[..60], 500);
        assert_eq!(looks.at(&folder.0, 2), Found::Coming);
        assert_eq!(looks.at(&folder.0, 4), Found::Coming, "it changed while Omoio looked, so its age says nothing");
        assert!(says(looks.at(&folder.0, 13)).contains("cut short"));
    }

    #[test]
    fn a_download_given_up_long_ago_holds_nothing_up_for_long() {
        let folder = Folder::new("stalled");
        folder.put("PS3UPDAT.PUP.crdownload", b"SCEUF", 90_000);
        let mut looks = Looks::new();
        assert_eq!(looks.at(&folder.0, 0), Found::Coming);
        assert_eq!(looks.at(&folder.0, 61), Found::Nothing);
        let file = folder.put("PS3UPDAT.PUP", &pup_of("4.93"), 0);
        looks.at(&folder.0, 62);
        assert_eq!(looks.at(&folder.0, 64), ready(&file, "4.93"));
    }

    #[test]
    fn says_what_is_wrong_with_the_only_file_there() {
        let folder = Folder::new("wrong");
        let mut looks = Looks::new();
        folder.put("PS3UPDAT.PUP", &pup_of("4.80"), 500);
        looks.at(&folder.0, 0);
        assert_eq!(
            says(looks.at(&folder.0, 2)),
            "PS3UPDAT.PUP in your Downloads folder is version 4.80, and the newest is 4.93. Download it on Sony's page."
        );
        folder.put("PS3UPDAT.PUP", b"<html>not a firmware file", 400);
        looks.at(&folder.0, 4);
        assert!(says(looks.at(&folder.0, 20)).contains("isn't PS3 firmware"));
        folder.put("PS3UPDAT.PUP", &pup_of("not a version"), 300);
        looks.at(&folder.0, 22);
        assert!(says(looks.at(&folder.0, 24)).contains("may be damaged"));
    }

    #[test]
    fn takes_the_newest_version_and_of_two_alike_the_last_one() {
        let folder = Folder::new("several");
        folder.put("PS3UPDAT.PUP", &pup_of("4.92"), 1);
        folder.put("PS3UPDAT (1).PUP", &pup_of("4.93"), 500);
        let newest = folder.put("PS3UPDAT (2).PUP", &pup_of("4.94"), 900);
        folder.put("PS3UPDAT (3).PUP", b"half", 0);
        let mut looks = Looks::new();
        looks.at(&folder.0, 0);
        assert_eq!(looks.at(&folder.0, 2), ready(&newest, "4.94"));
        let last = folder.put("PS3UPDAT (4).PUP", &pup_of("4.94"), 3);
        looks.at(&folder.0, 4);
        assert_eq!(looks.at(&folder.0, 6), ready(&last, "4.94"));
    }

    #[test]
    fn leaves_a_copy_rpcs3_found_damaged() {
        let folder = Folder::new("damaged");
        let file = folder.put("PS3UPDAT.PUP", &pup_of("4.93"), 500);
        let damaged = [(file.clone(), stamp(&file).unwrap())];
        let mut watch = Watch::default();
        let start = Instant::now();
        let mut at = |seconds| watch.look(&folder.0, "4.93", &damaged, start + Duration::from_secs(seconds)).unwrap();
        at(0);
        assert!(says(at(2)).contains("may be damaged"));
        // Downloaded again over it, it is another file.
        folder.put("PS3UPDAT.PUP", &pup_of("4.93"), 5);
        at(4);
        assert_eq!(at(6), ready(&file, "4.93"));
    }

    #[test]
    fn a_folder_that_is_gone_is_an_error() {
        let folder = Folder::new("gone");
        std::fs::remove_dir_all(&folder.0).unwrap();
        assert!(Watch::default().look(&folder.0, "4.93", &[], Instant::now()).is_err());
    }

    /// Windows is asked for the folder at every look, so one moved between
    /// two of them is read where it is by then.
    #[test]
    fn a_folder_moved_meanwhile_is_read_where_it_is_now() {
        let old = Folder::new("old place");
        let new = Folder::new("Téléchargements 下载");
        old.put("PS3UPDAT.PUP", &pup_of("4.94"), 500);
        let mut looks = Looks::new();
        looks.at(&old.0, 0);
        let file = new.put("PS3UPDAT.PUP", &pup_of("4.93"), 500);
        assert_eq!(looks.at(&new.0, 2), Found::Coming);
        assert_eq!(looks.at(&new.0, 4), ready(&file, "4.93"));
    }
}
