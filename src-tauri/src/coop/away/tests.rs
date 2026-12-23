//! A figure on its way to the host's portal and home again, in folders of
//! its own.

use super::super::visitors::tests::{bytes, played, scratch, Try as Host};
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
        (Home(data.clone()), Trip::new(data), figure)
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

fn version(version: u32, last: bool, figure: &Bytes1024) -> FromHost {
    FromHost::Version { slot: 1, version, last, figure: figure.clone() }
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
    assert!(trip.put(&home.path()) == Some(FromFriend::Put { ask: 1, figure: figure.clone() }));
    assert!(home.is_away());
    assert!(trip.put(&home.path()).is_none());
    assert_eq!(said(&trip), "Bash is on its way. One at a time.");
    assert!(trip.hear(&FromHost::Done { ask: 1, slot: 1 }, "B").is_none());
    assert!(trip.put(&home.path()).is_none());
    assert_eq!(said(&trip), "Bash is on your friend's portal. It comes home when you take it off there or leave.");

    let better = played(&figure, 1);
    assert!(trip.hear(&version(4, false, &better), "B") == Some(FromFriend::Have { slot: 1, version: 4 }));
    assert_eq!(home.own(), figure.0.as_slice(), "its own file waits");
    assert!(trip.off(&home.path()) == Some(FromFriend::Off { slot: 1 }));
    let best = played(&figure, 2);
    assert!(trip.hear(&version(5, true, &best), "B") == Some(FromFriend::Have { slot: 1, version: 5 }));
    assert_eq!(home.own(), best.0.as_slice());
    assert_eq!(home.copies(), [figure.0.as_slice()], "the old one is kept");
    assert!(trip.is_home() && !home.is_away());
    assert!(trip.hear(&version(5, true, &best), "B") == Some(FromFriend::Have { slot: 1, version: 5 }), "said again");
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
        trip.put(&home.path());
        trip.hear(&FromHost::Done { ask: 1, slot: 1 }, "B");
        assert!(trip.hear(&version(1, false, &bytes(wrong)), "B").is_none(), "not kept, so not said to be");
        trip.hear(&version(2, true, &bytes(wrong)), "B");
        assert_eq!(home.own(), figure.0.as_slice(), "{at}");
        assert!(!home.is_away() && home.copies() == [figure.0.as_slice()]);
    }

    // Its own file changed meanwhile, by hand: both stay.
    let (home, mut trip, figure) = Home::new("c16-own");
    trip.put(&home.path());
    trip.hear(&FromHost::Done { ask: 1, slot: 1 }, "B");
    let (own, theirs) = (played(&figure, 8), played(&figure, 9));
    std::fs::write(home.path(), own.0.as_slice()).unwrap();
    trip.hear(&version(1, true, &theirs), "B");
    assert_eq!(home.own(), own.0.as_slice());
    assert_eq!(home.copies(), [figure.0.as_slice(), theirs.0.as_slice()]);
}

#[test]
fn one_that_does_not_go_on_is_here_as_it_was() {
    for why in [Why::PortalFull, Why::HostFirst, Why::HostsTrap, Why::HostsVehicle, Why::NotAFigure, Why::TooFast, Why::GameEnded, Why::Failed] {
        let (home, mut trip, figure) = Home::new("no");
        trip.put(&home.path());
        trip.hear(&FromHost::No { ask: 1, why }, "Bertram");
        assert!(trip.is_home() && !home.is_away() && home.own() == figure.0.as_slice());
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
        trip.put(&home.path());
        trip.hear(&FromHost::Done { ask: 1, slot: 1 }, "B");
        trip.hear(&version(1, false, &better), "B");
    };
    set_out(&mut trip);
    // Before anything was put back.
    assert_eq!(take_in_all(&home.0), 0);
    assert_eq!((home.own(), home.copies()), (better.0.to_vec(), vec![figure.0.to_vec()]));
    assert!(!home.0.join(FOLDER).exists());

    // After it was put back, and before it was noted.
    std::fs::write(home.path(), figure.0.as_slice()).unwrap();
    set_out(&mut Trip::new(home.0.clone()));
    replace(&home.path(), better.0.as_slice()).unwrap();
    assert_eq!(take_in_all(&home.0), 0);
    assert_eq!(home.own(), better.0.as_slice());

    // It can't be written now: it is still away, and nothing is lost.
    std::fs::write(home.path(), figure.0.as_slice()).unwrap();
    set_out(&mut Trip::new(home.0.clone()));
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
        set_out(&mut Trip::new(home.0.clone()));
        std::fs::remove_file(home.path()).unwrap();
        assert_eq!(take_in_all(&home.0), 0);
        assert_eq!(home.own(), after.0.as_slice());
    }
}

/// The line is cut after each word the two say, in either direction, for good
/// or until they meet again. Whatever the friend has heard of is in the
/// figure's place, the one it replaced is kept, and the host has nothing.
#[test]
fn a_cut_at_every_step_loses_no_version() {
    for meets_again in [false, true] {
        for crashes in [false, true] {
            for cut in 0..12 {
                let name = format!("cut-{cut}-{meets_again}-{crashes}");
                let (home, mut trip, figure) = Home::new(&name);
                let mut host = Host::new(&format!("host-{name}"));
                let mut line = Line { left: cut, newest: 0 };
                let wrote = [played(&figure, 1), played(&figure, 2), played(&figure, 3)];

                let put = trip.put(&home.path());
                line.to_host(put, &mut host, &mut trip);
                for one in &wrote[..2] {
                    if !host.files().is_empty() {
                        host.game_writes(one);
                    }
                    host.wait(200);
                    host.wait(1_000);
                    line.to_friend(&mut host, &mut trip);
                }
                if meets_again {
                    line.left = usize::MAX;
                    for word in trip.again() {
                        host.wait(1_000);
                        line.to_host(Some(word), &mut host, &mut trip);
                    }
                    host.visitors.again();
                    line.to_friend(&mut host, &mut trip);
                    host.game_writes(&wrote[2]);
                    let off = trip.off(&home.path());
                    line.to_host(off, &mut host, &mut trip);
                    assert!(trip.is_home() && host.visitors.is_home(true) && host.files().is_empty(), "{name}");
                    assert_eq!(home.own(), wrote[2].0.as_slice(), "{name}");
                } else {
                    host.visitors.end(false);
                    assert!(host.visitors.is_home(false), "off the host's portal");
                }
                if crashes {
                    assert_eq!(take_in_all(&home.0), 0);
                } else {
                    trip.end();
                }
                assert!(!home.is_away(), "{name}");
                let own = home.own();
                assert_eq!(own[0x80], line.newest, "{name}: the newest the friend heard of");
                assert!(own[..0x80] == figure.0[..0x80] && own.len() == SIZE);
                assert!(home.copies().contains(&figure.0.to_vec()), "{name}: the one that went is kept");
            }
        }
    }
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
            FromFriend::Put { ask, figure } => host.put(ask, &figure),
            FromFriend::Off { slot } => host.visitors.off(slot, host.now),
            FromFriend::Have { slot, version } => host.visitors.have(slot, version),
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
