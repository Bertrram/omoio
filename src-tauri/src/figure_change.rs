//! Changing one of the player's own Skylanders when they ask for it: its
//! level, gold, path and upgrades (Bertram, 31 December 2026). What may be
//! changed and how the bytes come to be is core/figure_edit.rs.
//!
//! Only a file in the figures folder is ever written, and in this order:
//! everything is looked at first, a copy of the figure is kept that never
//! ages out (`portal_menu::keep_before_change`), the changed one is written
//! to a file beside it and swapped in, and then read back. Stopped at any
//! point, the figure is whole, as it was or as it was to be. Going back to a
//! copy is `portal_menu::restore`.

use crate::coop::{self, away};
use crate::core::figure_data::{self, Progress, SIZE};
use crate::core::figure_edit::{self, Limits, No, Wanted};
use crate::core::figures;
use crate::core::files::replace;
use crate::figure_notes::is_free;
use crate::portal_menu::{self, data_dir, hold, keep_before_change, put_in_place, NotPut, IN_USE};
use crate::session::Session;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

/// What the page needs to have a figure changed.
#[derive(Serialize)]
pub struct Changeable {
    /// Given back with the change, so one played since isn't written over.
    sum: String,
    #[serde(flatten)]
    limits: Limits,
    /// What the figure has now.
    now: Progress,
    /// Why it can't be changed at the moment, in words.
    blocked: Option<String>,
}

/// A change that was made. The page gives both back to undo it.
#[derive(Debug, PartialEq, Serialize)]
pub struct Changed {
    /// The figure as it was.
    copy: PathBuf,
    /// Of what it is now, so one played since isn't undone.
    sum: String,
}

/// Why a figure wasn't changed. The page does something of its own for some.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// On a portal, or a game runs.
    Blocked,
    /// Not the figure the page was opened with any more.
    Played,
    Gone,
    Unreadable,
    /// More than it can have, or a kind that can't be changed.
    NotAllowed,
    NoCopy,
    /// Not written, or put back at once.
    AsItWas,
    /// The figure may be neither, and its newest copy is what it was.
    Broken,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Refused {
    why: Why,
    said: String,
}

impl Refused {
    fn new(why: Why, name: &str) -> Self {
        let said = match why {
            Why::Blocked => format!("{name} is on the portal. Take it off first, then change it."),
            Why::Played => format!("{name} has been played since you opened this page, so nothing was changed. This is how it is now."),
            Why::Gone => format!("{name} isn't in your figures folder any more."),
            Why::Unreadable => format!("Couldn't read {name}, so it can't be changed. An earlier copy may still be good."),
            Why::NotAllowed => format!("{name} can't be changed like that."),
            Why::NoCopy => format!("Couldn't keep a copy of {name} first, so nothing was changed. Check that the drive has room."),
            Why::AsItWas => format!("Couldn't change {name}. It is as it was. Try again."),
            Why::Broken => format!("Couldn't finish changing {name}. Put the newest copy back."),
        };
        Self { why, said }
    }
}

fn name_of(figure: &Path) -> String {
    figure.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

pub(crate) fn sum(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Why no figure, or not this one, can be changed now. Any Skylanders game
/// counts, a friend's too: it may keep what it read of a figure that is off
/// the portal.
fn blocked(app: &AppHandle, figure: &Path) -> Option<String> {
    let playing = app.state::<Session>().playing().filter(|playing| figures::is_skylanders(&playing.title));
    if let Some(playing) = playing {
        let game = playing.title;
        return Some(format!("Close {game} first. A game writes to its figures while it runs, and would write over the change."));
    }
    if let Some(visiting) = coop::visiting(app).filter(|visiting| figures::is_skylanders(&visiting.title)) {
        let game = visiting.title;
        return Some(format!("Leave your friend's game first. {game} may write over the change while it runs."));
    }
    if let Err(said) = away::is_here(app, figure) {
        return Some(said);
    }
    matches!(is_free(figure), Ok(false)).then(|| Refused::new(Why::Blocked, &name_of(figure)).said)
}

/// What can be changed on one of the player's saved figures. `None` for a
/// kind that can't be, and for one no game has saved to.
#[tauri::command]
pub async fn figure_change(app: AppHandle, path: String) -> Result<Option<Changeable>, Refused> {
    let figure = portal_menu::saved(&app, &path).map_err(|_| Refused::new(Why::Gone, &name_of(Path::new(&path))))?;
    // Dolphin lets nobody read one it has on the portal.
    let bytes = portal_menu::as_it_was(figure);
    changeable(&name_of(figure), bytes.as_ref(), blocked(&app, figure))
}

fn changeable(name: &str, bytes: Option<&[u8; SIZE]>, blocked: Option<String>) -> Result<Option<Changeable>, Refused> {
    let unreadable = || Refused::new(Why::Unreadable, name);
    let bytes = bytes.ok_or_else(unreadable)?;
    match figure_edit::limits(bytes) {
        Ok(limits) => {
            let now = figure_data::progress(bytes).ok_or_else(unreadable)?;
            Ok(Some(Changeable { sum: sum(bytes), limits, now, blocked }))
        }
        Err(No::Kind | No::New) => Ok(None),
        Err(No::Unreadable | No::Beyond) => Err(unreadable()),
    }
}

/// Changes one of the player's saved figures. `sum` is the one the page got
/// with what it shows. Gives `None` when it was that way already.
#[tauri::command]
pub async fn change_figure(app: AppHandle, path: String, sum: String, wanted: Wanted) -> Result<Option<Changed>, Refused> {
    let gone = || Refused::new(Why::Gone, &name_of(Path::new(&path)));
    let figure = portal_menu::saved(&app, &path).map_err(|_| gone())?;
    if let Some(said) = blocked(&app, figure) {
        return Err(Refused { why: Why::Blocked, said });
    }
    let backups = data_dir(&app).map_err(|_| gone())?.join("figures").join("Backups");
    let done = change_in(figure, &backups, &sum, &wanted, |file, bytes| replace(file, bytes));
    let which = portal_menu::in_log(portal_menu::character_of(&app, figure));
    crate::omoio_log::line(&match &done {
        Ok(Some(_)) => format!("Changed {which} as the player asked: {wanted:?}"),
        Ok(None) => format!("Nothing to change on {which}"),
        Err(refused) => format!("Didn't change {which}: {:?}", refused.why),
    });
    done
}

/// `change_figure`, with `write` to put bytes in the figure's file.
fn change_in(
    figure: &Path,
    backups: &Path,
    expected: &str,
    wanted: &Wanted,
    write: impl Fn(&Path, &[u8]) -> io::Result<()>,
) -> Result<Option<Changed>, Refused> {
    let _turn = portal_menu::one_at_a_time();
    let refused = |why| Refused::new(why, &name_of(figure));
    // Held until the changed one is in its place, so no emulator can take the
    // figure in between.
    let mut file = hold(figure).map_err(|error| {
        refused(match (error.raw_os_error(), error.kind()) {
            (Some(IN_USE), _) => Why::Blocked,
            (_, io::ErrorKind::NotFound) => Why::Gone,
            _ => Why::Unreadable,
        })
    })?;
    let mut held = Vec::new();
    file.read_to_end(&mut held).map_err(|_| refused(Why::Unreadable))?;
    if sum(&held) != expected {
        return Err(refused(Why::Played));
    }
    let old = <[u8; SIZE]>::try_from(held).map_err(|_| refused(Why::Unreadable))?;
    let new = figure_edit::changed(&old, wanted).map_err(|no| {
        refused(match no {
            No::Kind | No::New | No::Beyond => Why::NotAllowed,
            No::Unreadable => Why::Unreadable,
        })
    })?;
    if new == old {
        return Ok(None);
    }
    let taken = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let (name, extension) = (figure.file_name().unwrap_or_default(), figure.extension().unwrap_or_default());
    let copy = keep_before_change(name, extension, &old, backups, taken).map_err(|_| refused(Why::NoCopy))?;
    put_in_place(figure, &old, &new, write).map_err(|not| match not {
        NotPut::AsItWas => refused(Why::AsItWas),
        NotPut::PutBack => {
            let name = name_of(figure);
            Refused { why: Why::AsItWas, said: format!("The change didn't hold, so {name} was put back as it was.") }
        }
        NotPut::Broken => refused(Why::Broken),
    })?;
    Ok(Some(Changed { copy, sum: sum(&new) }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::figure_data::tests::{made, one_played};
    use crate::portal_menu::copies_in;
    #[cfg(windows)]
    use std::os::windows::fs::OpenOptionsExt;

    /// A figures folder of its own for one test, with a played Spyro in it.
    struct Folder(PathBuf);

    impl Folder {
        fn new(test: &str) -> Self {
            let folder = Self(std::env::temp_dir().join(format!("omoio-figure-change-{}-{test}", std::process::id())));
            let _ = std::fs::remove_dir_all(&folder.0);
            std::fs::create_dir_all(&folder.0).unwrap();
            std::fs::write(folder.spyro(), one_played(16)).unwrap();
            folder
        }

        fn spyro(&self) -> PathBuf {
            self.0.join("Spyro.sky")
        }

        fn change(&self, gold: u16, write: impl Fn(&Path, &[u8]) -> io::Result<()>) -> Result<Option<PathBuf>, Why> {
            let wanted = Wanted { gold: Some(gold), ..Wanted::default() };
            self.with(&sum(&one_played(16)), &wanted, write)
        }

        fn with(&self, expected: &str, wanted: &Wanted, write: impl Fn(&Path, &[u8]) -> io::Result<()>) -> Result<Option<PathBuf>, Why> {
            let done = change_in(&self.spyro(), &self.0.join("Backups"), expected, wanted, write).map_err(|refused| {
                assert!(refused.said.contains("Spyro"), "{}", refused.said);
                refused.why
            })?;
            Ok(done.map(|done| {
                assert_eq!(done.sum, sum(&self.held()));
                done.copy
            }))
        }

        fn copies(&self) -> Vec<PathBuf> {
            copies_in(&self.0.join("Backups").join("Spyro.sky"))
        }

        fn held(&self) -> Vec<u8> {
            std::fs::read(self.spyro()).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn whole(file: &Path, bytes: &[u8]) -> io::Result<()> {
        replace(file, bytes)
    }

    fn never(_: &Path, _: &[u8]) -> io::Result<()> {
        panic!("nothing is to be written")
    }

    #[test]
    fn a_figure_is_changed_and_goes_back_to_the_copy() {
        let at = Folder::new("changed");
        let copy = at.change(5, whole).unwrap().unwrap();
        let now = <[u8; SIZE]>::try_from(at.held()).unwrap();
        assert_eq!(figure_data::progress(&now).unwrap().gold, Some(5));
        assert_eq!(std::fs::read(&copy).unwrap(), one_played(16));
        assert_eq!(at.copies(), [copy.clone()]);
        // Nothing is left beside it.
        assert_eq!(std::fs::read_dir(&at.0).unwrap().count(), 2);
        // The next change keeps the figure as it is by then.
        let wanted = Wanted { gold: Some(6), ..Wanted::default() };
        let next = at.with(&sum(&now), &wanted, whole).unwrap().unwrap();
        assert_eq!(at.copies(), [copy, next.clone()]);
        assert_eq!(std::fs::read(next).unwrap(), now);
    }

    #[test]
    fn nothing_is_written_or_kept_when_nothing_changes() {
        let at = Folder::new("same");
        assert_eq!(at.change(728, never), Ok(None));
        assert_eq!(at.change(65_001, never), Err(Why::NotAllowed));
        assert_eq!(at.with(&sum(b"another"), &Wanted::default(), never), Err(Why::Played));
        assert_eq!(at.copies().len(), 0);
        assert_eq!(at.held(), one_played(16));
    }

    /// As each emulator has the file of a figure on its portal: open to write,
    /// letting others in or not.
    #[cfg(windows)]
    #[test]
    fn a_figure_on_the_portal_is_left_alone() {
        let at = Folder::new("on");
        for share in [0, 1, 3, 7] {
            let on = std::fs::OpenOptions::new().read(true).write(true).share_mode(share).open(at.spyro()).unwrap();
            assert_eq!(at.change(5, never), Err(Why::Blocked), "shared as {share}");
            drop(on);
        }
        assert_eq!((at.held(), at.copies().len()), (one_played(16).to_vec(), 0));
        std::fs::remove_file(at.spyro()).unwrap();
        assert_eq!(at.change(5, never), Err(Why::Gone));
    }

    #[cfg(windows)]
    #[test]
    fn no_emulator_can_take_the_figure_while_it_is_changed() {
        let at = Folder::new("held");
        let tried = |file: &Path, bytes: &[u8]| {
            let taken = std::fs::OpenOptions::new().read(true).write(true).open(at.spyro());
            assert_eq!(taken.unwrap_err().raw_os_error(), Some(IN_USE));
            replace(file, bytes)
        };
        assert!(at.change(5, tried).is_ok());
    }

    #[test]
    fn without_a_copy_nothing_is_changed() {
        let at = Folder::new("no-copy");
        // A file where the folder of its copies goes.
        std::fs::write(at.0.join("Backups"), b"").unwrap();
        assert_eq!(at.change(5, never), Err(Why::NoCopy));
        assert_eq!(at.held(), one_played(16));
    }

    #[test]
    fn a_write_that_fails_or_stops_halfway_leaves_the_figure_and_the_copy() {
        let at = Folder::new("stopped");
        let fails = |_: &Path, _: &[u8]| Err(io::ErrorKind::StorageFull.into());
        assert_eq!(at.change(5, fails), Err(Why::AsItWas));
        assert_eq!(at.held(), one_played(16));
        // Omoio is closed or the PC goes off with the new file half written.
        let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            at.change(5, |file, bytes| {
                std::fs::write(file.with_extension("sky.part-1-1"), &bytes[..300]).unwrap();
                panic!("stopped");
            })
        }));
        assert!(stopped.is_err());
        assert_eq!(at.held(), one_played(16));
        assert_eq!(std::fs::read(&at.copies()[0]).unwrap(), one_played(16));
        assert!(!portal_menu::is_figure(&at.0.join("Spyro.sky.part-1-1")), "what is left is no figure");
        assert!(at.change(5, whole).is_ok(), "and it can be changed again");
        assert_eq!(at.copies().len(), 1);
    }

    #[test]
    fn one_that_reads_back_wrong_is_put_back() {
        let at = Folder::new("wrong");
        let old = one_played(16);
        // The drive takes the changed one wrong, and the old one well.
        let wrong = |file: &Path, bytes: &[u8]| {
            let mut bytes = bytes.to_vec();
            if bytes != old {
                bytes[700] ^= 1;
            }
            replace(file, bytes)
        };
        assert_eq!(at.change(5, wrong), Err(Why::AsItWas));
        assert_eq!(at.held(), old);
        // And one that takes neither: the copy is what is left.
        let cut = |file: &Path, bytes: &[u8]| replace(file, &bytes[..512]);
        assert_eq!(at.change(5, cut), Err(Why::Broken));
        assert_eq!(std::fs::read(&at.copies()[0]).unwrap(), old);
    }

    #[test]
    fn a_damaged_or_cut_figure_is_not_changed() {
        let at = Folder::new("damaged");
        for (damaged, why) in [(one_played(16)[..512].to_vec(), Why::Unreadable), (vec![0; SIZE], Why::Unreadable), (made(16, 0).to_vec(), Why::NotAllowed)] {
            std::fs::write(at.spyro(), &damaged).unwrap();
            let wanted = Wanted { gold: Some(5), ..Wanted::default() };
            // All zeros is Whirlwind's number with a checksum that is off.
            assert_eq!(at.with(&sum(&damaged), &wanted, never), Err(why));
            assert_eq!((at.held(), at.copies().len()), (damaged, 0));
        }
    }

    #[test]
    fn the_page_is_told_what_can_be_changed() {
        let of = |bytes: &[u8; SIZE]| changeable("Spyro", Some(bytes), None);
        let known = of(&one_played(16)).unwrap().unwrap();
        assert_eq!((known.limits.most_level, known.now.level, known.sum.len()), (Some(20), Some(11), 64));
        assert!(of(&made(16, 0)).unwrap().is_none(), "no game has saved to it");
        assert!(of(&one_played(680)).unwrap().is_none() && of(&one_played(210)).unwrap().is_none());
        let sensei = of(&one_played(601)).unwrap().unwrap();
        assert_eq!((sensei.limits.most_level, sensei.limits.can_change_soul_gem), (Some(20), false));
        assert!(of(&one_played(3400)).unwrap().unwrap().limits.can_change_soul_gem);
        let mut damaged = one_played(16);
        damaged[8 * 16] ^= 1;
        assert_eq!(of(&damaged).err().unwrap().why, Why::Unreadable);
        assert_eq!(changeable("Spyro", None, None).err().unwrap().why, Why::Unreadable);
    }

    /// The change runs beside the page, so a second one, or a copy put back,
    /// can be asked for before the first is done.
    #[test]
    fn two_changes_at_once_never_undo_or_mix_each_other() {
        let at = Folder::new("two");
        for _ in 0..40 {
            std::fs::write(at.spyro(), one_played(16)).unwrap();
            let start = std::sync::Barrier::new(2);
            let one = |gold| {
                start.wait();
                at.change(gold, whole)
            };
            let (five, six) = std::thread::scope(|both| {
                let five = both.spawn(|| one(5));
                let six = one(6);
                (five.join().unwrap(), six)
            });
            let gold = figure_data::progress(&at.held().try_into().unwrap()).unwrap().gold.unwrap();
            let (done, other) = if gold == 5 { (five, six) } else { (six, five) };
            assert!(matches!(done, Ok(Some(_))), "{gold}: {done:?}, {other:?}");
            assert_eq!(other, Err(Why::Played), "it was changed since");
        }
    }
}
