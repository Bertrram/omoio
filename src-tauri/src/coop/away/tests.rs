//! A figure on its way to the host's portal and home again, in folders of
//! its own.

use super::super::visitors::tests::{bytes, played, scratch, trip as pc, Try as Host};
use super::*;
use crate::core::coop::words::Why;
use crate::core::figure_data::tests::made;

const FILE: &str = "Bash.sky";

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> (Home, Trip, Bytes1024) {
        let data = scratch(&format!("away-{name}"));
        std::fs::create_dir_all(data.join("figures")).unwrap();
        let figure = bytes(made(4, 0));
        std::fs::write(data.join("figures").join(FILE), figure.0.as_slice()).unwrap();
        let home = Home(data);
        let trip = home.meets();
        (home, trip, figure)
    }

    /// A session with B, on the same PC of theirs each time.
    fn meets(&self) -> Trip {
        let mut trip = Trip::new(self.0.clone());
        trip.meet(&pc(9), "B");
        trip
    }

    /// Nothing of any trip is left.
    fn is_settled(&self) -> bool {
        read_list::<Notes>(&list(&self.0)).unwrap().is_empty() && !was(&self.0, 1).exists() && !now(&self.0, 1).exists()
    }

    fn path(&self) -> PathBuf {
        self.0.join("figures").join(FILE)
    }

    fn own(&self) -> Vec<u8> {
        std::fs::read(self.path()).unwrap()
    }

    fn copies(&self) -> Vec<Vec<u8>> {
        copies_in(&self.0.join("figures").join("Backups").join(FILE)).iter().map(|copy| std::fs::read(copy).unwrap()).collect()
    }

    fn is_away(&self) -> bool {
        is_here_in(&self.0, &self.path()).is_err()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn put(trip: &mut Trip, path: &Path) -> Bytes16 {
    match trip.put(path) {
        Some(FromFriend::Put { trip, .. }) => trip,
        _ => panic!("{}", said(trip)),
    }
}

/// Out and on, and the name of the trip.
fn on(trip: &mut Trip, path: &Path) -> Bytes16 {
    let name = put(trip, path);
    trip.hear(&FromHost::Done { ask: trip.asks, slot: 1 }, "B");
    name
}

fn version(trip: &Bytes16, version: u32, last: bool, figure: &Bytes1024) -> FromHost {
    FromHost::Version { trip: trip.clone(), version, last, figure: figure.clone() }
}

fn have(trip: &Bytes16, version: u32) -> Option<FromFriend> {
    Some(FromFriend::Have { trip: trip.clone(), version })
}

fn said(trip: &Trip) -> String {
    match trip.shown() {
        ToPage::Figures { said, .. } => said.unwrap_or_default(),
        _ => panic!("not about figures"),
    }
}

#[test]
fn a_figure_goes_out_and_comes_home_with_what_it_earned() {
    let (home, mut trip, figure) = Home::new("round");
    let sent = trip.put(&home.path()).unwrap();
    let FromFriend::Put { ask: 1, trip: name, figure: went } = &sent else { panic!("not put") };
    assert!(*went == figure && home.is_away());
    assert!(trip.meet(&pc(9), "B") == [sent.clone()], "said again, and not asked for as something late");
    assert!(trip.put(&home.path()).is_none());
    assert_eq!(said(&trip), "Bash is on its way. One at a time.");
    assert!(trip.hear(&FromHost::Done { ask: 1, slot: 1 }, "B").is_none());
    assert!(trip.put(&home.path()).is_none());
    assert_eq!(said(&trip), "Bash is on your friend's portal. It comes home when you take it off there or leave.");

    let better = played(&figure, 1);
    assert!(trip.hear(&version(name, 4, false, &better), "B") == have(name, 4));
    assert_eq!(home.own(), figure.0.as_slice(), "its own file waits");
    assert!(trip.off(&home.path()) == Some(FromFriend::Off { trip: name.clone() }));
    let best = played(&figure, 2);
    assert!(trip.hear(&version(name, 5, true, &best), "B") == have(name, 5));
    assert_eq!(home.own(), best.0.as_slice());
    assert_eq!(home.copies(), [figure.0.as_slice()], "the old one is kept");
    assert!(trip.is_home() && !home.is_away());
    assert!(trip.hear(&version(name, 5, true, &best), "B") == have(name, 5), "said again");
    trip.hear(&FromHost::Gone { trip: name.clone() }, "B");
    assert!(home.is_settled());
    trip.end();
    assert_eq!(said(&trip), "Your figures are home.");
}

/// C16. What comes back is taken only when it is the same figure, and its
/// own file only written over when nobody has changed it.
#[test]
fn what_comes_back_must_be_the_figure_that_went() {
    let mut other = made(4, 0);
    other[0] ^= 1;
    let mut end = made(4, 0);
    end[0x3F0] ^= 1;
    for (at, wrong) in [made(5, 0), other, end].into_iter().enumerate() {
        let (home, mut trip, figure) = Home::new(&format!("c16-{at}"));
        let name = on(&mut trip, &home.path());
        assert!(trip.hear(&version(&name, 1, false, &bytes(wrong)), "B").is_none(), "not kept, so not said to be");
        assert!(trip.hear(&version(&name, 2, true, &bytes(wrong)), "B").is_none(), "nor when it is the last");
        assert_eq!(home.own(), figure.0.as_slice(), "{at}");
        assert!(!home.is_away() && home.copies() == [figure.0.as_slice()]);
    }

    // Its own file changed meanwhile, by hand: both stay.
    let (home, mut trip, figure) = Home::new("c16-own");
    let name = on(&mut trip, &home.path());
    let (own, theirs) = (played(&figure, 8), played(&figure, 9));
    std::fs::write(home.path(), own.0.as_slice()).unwrap();
    trip.hear(&version(&name, 1, true, &theirs), "B");
    assert_eq!(home.own(), own.0.as_slice());
    assert_eq!(home.copies(), [figure.0.as_slice(), theirs.0.as_slice()]);
}

#[test]
fn one_that_does_not_go_on_is_here_as_it_was() {
    for why in [Why::PortalFull, Why::HostFirst, Why::HostsTrap, Why::HostsVehicle, Why::NotAFigure, Why::TooFast, Why::GameEnded, Why::Failed] {
        let (home, mut trip, figure) = Home::new("no");
        put(&mut trip, &home.path());
        trip.hear(&FromHost::No { ask: 1, why }, "Bertram");
        assert!(trip.is_home() && home.is_settled() && home.own() == figure.0.as_slice());
        assert!(said(&trip).ends_with('.') && !said(&trip).contains('\u{2014}'), "{}", said(&trip));
    }
}

#[test]
fn only_a_saved_figure_goes() {
    let (home, mut trip, _) = Home::new("saved");
    let elsewhere = home.0.join("Bash.sky");
    std::fs::copy(home.path(), &elsewhere).unwrap();
    let note = home.0.join("figures").join("note.txt");
    std::fs::write(&note, [0; SIZE]).unwrap();
    let broken = home.0.join("figures").join("Broken.sky");
    std::fs::write(&broken, [0; 12]).unwrap();
    for path in [elsewhere, note, broken, home.0.join("figures").join("..").join("Bash.sky")] {
        assert!(trip.put(&path).is_none(), "{}", path.display());
        assert!(trip.is_home());
    }
}

/// Omoio is gone after any step of putting the newest version in its place,
/// and starts again.
#[test]
fn a_crash_at_any_step_of_coming_home_is_made_good() {
    let (home, mut trip, figure) = Home::new("crash");
    let better = played(&figure, 3);
    let set_out = |trip: &mut Trip| {
        // The host has nothing of the time before any more.
        for word in trip.meet(&pc(9), "B") {
            let FromFriend::Owed { trip: name } = word else { panic!("another word") };
            trip.hear(&FromHost::Gone { trip: name }, "B");
        }
        let name = on(trip, &home.path());
        trip.hear(&version(&name, 1, false, &better), "B");
    };
    set_out(&mut trip);
    // Before anything was put back.
    assert_eq!(take_in_all(&home.0), 0);
    assert_eq!((home.own(), home.copies()), (better.0.to_vec(), vec![figure.0.to_vec()]));
    assert!(!home.is_away() && waits_in(&home.0).is_some(), "the host may have more");

    // After it was put back, and before it was noted.
    std::fs::write(home.path(), figure.0.as_slice()).unwrap();
    set_out(&mut home.meets());
    replace(&home.path(), better.0.as_slice()).unwrap();
    assert_eq!(take_in_all(&home.0), 0);
    assert_eq!(home.own(), better.0.as_slice());

    // It can't be written now: it is still away, and nothing is lost.
    std::fs::write(home.path(), figure.0.as_slice()).unwrap();
    set_out(&mut home.meets());
    let locked = std::fs::File::open(home.path()).unwrap();
    let mut held = locked.metadata().unwrap().permissions();
    held.set_readonly(true);
    std::fs::set_permissions(home.path(), held.clone()).unwrap();
    assert_eq!(take_in_all(&home.0), 1);
    assert!(home.is_away() && home.own() == figure.0.as_slice());
    #[allow(clippy::permissions_set_readonly_false)]
    held.set_readonly(false);
    std::fs::set_permissions(home.path(), held).unwrap();
    drop(locked);
    assert_eq!(take_in_all(&home.0), 0);
    assert_eq!(home.own(), better.0.as_slice());

    // Its own file is gone: the newest version that came home is put there,
    // or what went out when the game had changed nothing.
    for (before, after) in [(&figure, &better), (&better, &better)] {
        std::fs::write(home.path(), before.0.as_slice()).unwrap();
        set_out(&mut home.meets());
        std::fs::remove_file(home.path()).unwrap();
        assert_eq!(take_in_all(&home.0), 0);
        assert_eq!(home.own(), after.0.as_slice());
    }
}

/// The line is cut after each word the two say, in either direction. Then they
/// meet again, on a new connection or in another session, after an end or a
/// crash on either side. What the figure earned is home whenever it ended up
/// in the game at all, the one it replaced is kept, and nothing of it is left
/// on the host's PC.
#[test]
fn a_cut_at_every_step_loses_no_version() {
    for (same_session, friend_crashes, host_crashes) in
        [(true, false, false), (false, false, false), (false, true, false), (false, false, true), (false, true, true)]
    {
        for cut in 0..14 {
            let name = format!("cut-{cut}-{same_session}-{friend_crashes}-{host_crashes}");
            let (home, mut trip, figure) = Home::new(&name);
            let mut host = Host::new(&format!("host-{name}"));
            let mut line = Line { left: cut, newest: 0 };
            let mut wrote = 0;
            let mut plays = |host: &mut Host, mark: u8| {
                if !host.files().is_empty() {
                    host.game_writes(&played(&figure, mark));
                    wrote = mark;
                }
            };

            let sent = trip.put(&home.path());
            line.to_host(sent, &mut host, &mut trip);
            for mark in [1, 2] {
                plays(&mut host, mark);
                host.wait(200);
                host.wait(1_000);
                line.to_friend(&mut host, &mut trip);
            }
            if same_session {
                line.left = usize::MAX;
                for word in trip.meet(&pc(9), "B") {
                    host.wait(1_000);
                    line.to_host(Some(word), &mut host, &mut trip);
                }
                host.visitors.again();
                line.to_friend(&mut host, &mut trip);
                plays(&mut host, 3);
                let off = trip.off(&home.path());
                line.to_host(off, &mut host, &mut trip);
                assert!(trip.is_home() && host.visitors.is_home(true), "{name}");
            } else {
                // The game goes on without the friend for a moment.
                plays(&mut host, 3);
                host.visitors.end(false, host.now);
                line.to_friend(&mut host, &mut trip);
                if !host_crashes {
                    assert!(host.visitors.is_home(false), "off the host's portal");
                }
                if friend_crashes {
                    assert_eq!(take_in_all(&home.0), 0);
                } else {
                    trip.end();
                }
                host.crash();
                assert!(!home.is_away(), "{name}");
                assert_eq!(home.own()[0x80], line.newest, "{name}: the newest the friend heard of");
                if wrote != line.newest {
                    assert_eq!(host.files().len(), 1, "{name}: nobody else has it");
                    assert!(waits_in(&home.0).is_some(), "{name}: and the friend is told");
                }
                assert!(take_in_all(&home.0) == 0, "{name}: nor does starting Omoio forget it");

                line.left = usize::MAX;
                let mut later = Trip::new(home.0.clone());
                for word in later.meet(&pc(9), "B") {
                    line.to_host(Some(word), &mut host, &mut later);
                }
            }
            assert!(host.files().is_empty() && home.is_settled() && waits_in(&home.0).is_none(), "{name}");
            let own = home.own();
            assert_eq!(own[0x80], wrote, "{name}: all the game wrote");
            assert!(own[..0x80] == figure.0[..0x80] && own.len() == SIZE);
            assert!(home.copies().contains(&figure.0.to_vec()), "{name}: the one that went is kept");
        }
    }
}

/// B's PC has a newer version of a figure than the one that came home.
fn owed(name: &str) -> (Home, Bytes1024, Bytes16, Bytes1024) {
    let (home, mut trip, figure) = Home::new(name);
    let name = on(&mut trip, &home.path());
    trip.hear(&version(&name, 1, false, &played(&figure, 1)), "B");
    trip.end();
    assert_eq!(said(&trip), "Your figures are home, but what Bash did last may still be on B's PC. It comes home the next time you two play.");
    assert_eq!(waits_in(&home.0).unwrap(), "What Bash did last may still be on B's PC. It comes home the next time you two play.");
    let late = played(&figure, 2);
    (home, figure, name, late)
}

#[test]
fn what_is_late_is_asked_of_the_pc_that_has_it_and_waited_for() {
    let (home, _, name, late) = owed("late");
    let mut other = Trip::new(home.0.clone());
    assert!(other.meet(&pc(8), "C").is_empty(), "nothing for C to know");

    let mut trip = Trip::new(home.0.clone());
    assert!(trip.meet(&pc(9), "B") == [FromFriend::Owed { trip: name.clone() }]);
    assert!(trip.put(&home.path()).is_none(), "or there would be two of it");
    assert_eq!(said(&trip), "What Bash did last time is still on its way from B's PC. Try again in a moment.");
    assert!(trip.hear(&version(&name, 1, true, &late), "B") == have(&name, 1));
    assert_eq!((home.own(), said(&trip).as_str()), (late.0.to_vec(), "What Bash did last time is home now"));
    trip.hear(&FromHost::Gone { trip: name }, "B");
    assert!(home.is_settled());
    put(&mut trip, &home.path());
}

/// The figure was used, renamed, deleted or replaced here since. What it did
/// there is kept each time, and nothing that was done here is written over.
#[test]
fn what_is_late_goes_over_nothing_that_was_done_since() {
    let comes = |home: &Home, name: &Bytes16, late: &Bytes1024| {
        let mut trip = home.meets();
        assert!(trip.hear(&version(name, 1, true, late), "B") == have(name, 1));
    };
    let (home, figure, name, late) = owed("late-used");
    let used = played(&figure, 77);
    std::fs::write(home.path(), used.0.as_slice()).unwrap();
    comes(&home, &name, &late);
    assert!(home.own() == used.0.as_slice() && home.copies().contains(&late.0.to_vec()));

    let figures = |home: &Home| home.0.join("figures");
    let (home, _, name, late) = owed("late-renamed");
    let renamed = figures(&home).join("Basher.sky");
    std::fs::rename(home.path(), &renamed).unwrap();
    comes(&home, &name, &late);
    assert!(std::fs::read(&renamed).unwrap() == late.0.as_slice() && !home.path().exists());

    let (home, _, name, late) = owed("late-deleted");
    std::fs::remove_file(home.path()).unwrap();
    comes(&home, &name, &late);
    assert_eq!(home.own(), late.0.as_slice());

    let (home, _, name, late) = owed("late-replaced");
    let other = made(5, 0);
    std::fs::write(home.path(), other).unwrap();
    comes(&home, &name, &late);
    assert_eq!(home.own(), other);
    assert_eq!(std::fs::read(figures(&home).join("Bash 2.sky")).unwrap(), late.0.as_slice());
}

/// The disk is full as the last version comes. The host isn't told that it is
/// kept, another figure in the same slot isn't taken for this one, and it is
/// kept once there is room.
#[test]
fn a_disk_that_refuses_to_write_loses_nothing_and_mixes_up_nothing() {
    let (home, mut trip, figure) = Home::new("full");
    let zap = home.0.join("figures").join("Zap.sky");
    let second = bytes(made(5, 0));
    std::fs::write(&zap, second.0.as_slice()).unwrap();
    let (first, best) = (on(&mut trip, &home.path()), played(&figure, 1));
    // Nothing can be renamed over a folder.
    std::fs::create_dir(now(&home.0, 1)).unwrap();
    for _ in 0..2 {
        assert!(trip.hear(&version(&first, 1, true, &best), "B").is_none());
        assert_eq!(said(&trip), "Couldn't save what Bash has done. Make room on this PC, and Omoio tries again by itself.");
        assert!(!trip.is_home() && home.is_away());
    }

    let (other, better) = (on(&mut trip, &zap), played(&second, 2));
    assert!(trip.hear(&version(&other, 2, false, &better), "B") == have(&other, 2));
    assert!(trip.hear(&version(&other, 3, true, &better), "B") == have(&other, 3));
    assert_eq!(std::fs::read(&zap).unwrap(), better.0.as_slice());
    assert!(home.own() == figure.0.as_slice() && !trip.is_home());

    std::fs::remove_dir(now(&home.0, 1)).unwrap();
    assert!(trip.hear(&version(&first, 1, true, &best), "B") == have(&first, 1));
    assert!(home.own() == best.0.as_slice() && trip.is_home());
}

/// The same with the host's half in it: the session ends while the friend's
/// disk is full, and the version is on the host's PC until there is room.
#[test]
fn what_a_full_disk_kept_out_comes_the_next_time() {
    let (home, mut trip, figure) = Home::new("full-end");
    let mut host = Host::new("host-full-end");
    let mut line = Line { left: usize::MAX, newest: 0 };
    let sent = trip.put(&home.path());
    line.to_host(sent, &mut host, &mut trip);
    std::fs::create_dir(now(&home.0, 1)).unwrap();
    host.game_writes(&played(&figure, 6));
    host.visitors.end(false, host.now);
    line.to_friend(&mut host, &mut trip);
    assert!(!host.visitors.is_home(true));
    trip.end();
    host.crash();
    assert_eq!(host.files().len(), 1);
    std::fs::remove_dir(now(&home.0, 1)).unwrap();
    take_in_all(&home.0);
    let mut later = Trip::new(home.0.clone());
    for word in later.meet(&pc(9), "B") {
        line.to_host(Some(word), &mut host, &mut later);
    }
    assert!(home.own()[0x80] == 6 && host.files().is_empty() && home.is_settled());
}

/// A late version there was no room for doesn't keep the figure from being
/// used once the session is over.
#[test]
fn a_late_version_that_could_not_be_saved_keeps_no_figure_away() {
    let (home, _, name, late) = owed("late-full");
    let before = home.own();
    let mut trip = home.meets();
    let kept = now(&home.0, 1);
    let mut rights = std::fs::metadata(&kept).unwrap().permissions();
    rights.set_readonly(true);
    std::fs::set_permissions(&kept, rights.clone()).unwrap();
    assert!(trip.hear(&version(&name, 1, true, &late), "B").is_none());
    assert!(home.is_away());
    trip.end();
    assert!(!home.is_away() && home.own() == before);
    #[allow(clippy::permissions_set_readonly_false)]
    rights.set_readonly(false);
    std::fs::set_permissions(&kept, rights).unwrap();
    assert!(home.meets().hear(&version(&name, 1, true, &late), "B") == have(&name, 1));
    assert_eq!(home.own(), late.0.as_slice());
}

/// Carries words until it is cut.
struct Line {
    left: usize,
    /// What the game had written in the newest version that got through.
    newest: u8,
}

impl Line {
    fn carries(&mut self) -> bool {
        let carries = self.left > 0;
        self.left = self.left.saturating_sub(1);
        carries
    }

    fn to_host(&mut self, word: Option<FromFriend>, host: &mut Host, trip: &mut Trip) {
        let Some(word) = word.filter(|_| self.carries()) else { return };
        match word {
            FromFriend::Put { ask, trip, figure } => {
                host.wait(1_000);
                host.visitors.put(ask, trip, figure, host.now);
            }
            FromFriend::Off { trip } => host.visitors.off(&trip, host.now),
            FromFriend::Have { trip, version } => host.visitors.have(&trip, version, host.now),
            FromFriend::Owed { trip } => host.visitors.owed(trip, host.now),
            _ => panic!("not about figures"),
        }
        self.to_friend(host, trip);
    }

    fn to_friend(&mut self, host: &mut Host, trip: &mut Trip) {
        for word in host.said() {
            if !self.carries() {
                return;
            }
            if let FromHost::Version { figure, .. } = &word {
                self.newest = figure.0[0x80];
            }
            let answer = trip.hear(&word, "B");
            self.to_host(answer, host, trip);
        }
    }
}
