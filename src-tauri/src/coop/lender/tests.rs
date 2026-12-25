//! The lent figures on a made-up portal, with real files.

use super::*;
use crate::coop::visitors::tests::scratch;
use crate::core::figure_data::tests::made;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Game {
    on: Vec<String>,
    /// How many times more a figure isn't let go of.
    holds_on: usize,
    /// How many go on before one doesn't.
    takes: usize,
    /// The next one goes on, nothing says that it did, and it isn't let go of
    /// this often.
    silent: Option<usize>,
    /// The emulator that goes with Omoio, and every change of it.
    tied: Vec<Option<u32>>,
    cant_tie: bool,
    closed: bool,
}

#[derive(Clone)]
struct Fake(Arc<Mutex<Game>>, PathBuf);

impl Portal for Fake {
    fn running(&self) -> Result<u32, String> {
        if self.0.lock().unwrap().closed { Err("closed".into()) } else { Ok(77) }
    }
    fn figures(&self) -> Result<Vec<String>, String> {
        Ok(self.0.lock().unwrap().on.clone())
    }
    fn load(&self, slot: usize, file: &Path) -> Result<Vec<String>, String> {
        assert!(file.exists());
        let mut game = self.0.lock().unwrap();
        game.takes = game.takes.checked_sub(1).ok_or("not read")?;
        assert_eq!(game.on[slot], "", "nothing lies under it");
        game.on[slot] = file.file_name().unwrap().to_string_lossy().into_owned();
        if let Some(holds_on) = game.silent.take() {
            game.holds_on = holds_on;
            return Err("no answer".into());
        }
        Ok(game.on.clone())
    }
    fn clear(&self, slot: usize) -> Result<Vec<String>, String> {
        let mut game = self.0.lock().unwrap();
        if game.holds_on > 0 {
            game.holds_on -= 1;
            return Err("busy".into());
        }
        game.on[slot].clear();
        Ok(game.on.clone())
    }
    fn write(&self, files: &[Vec<[u8; SIZE]>; 2]) -> Result<[Vec<PathBuf>; 2], String> {
        std::fs::create_dir_all(&self.1).unwrap();
        let mut names = (1..).map(|n| self.1.join(format!("{n}.sky")));
        Ok(files.each_ref().map(|side| {
            let write = |figure: &[u8; SIZE]| {
                let file = names.next().unwrap();
                std::fs::write(&file, figure).unwrap();
                file
            };
            side.iter().map(write).collect()
        }))
    }
    fn delete(&self) {
        let _ = std::fs::remove_dir_all(&self.1);
    }
    fn tie(&mut self, pid: Option<u32>) -> Result<(), String> {
        let mut game = self.0.lock().unwrap();
        assert!(pid.is_some() || game.closed || game.on.iter().all(|name| !name.ends_with(".sky")), "tied while they are on");
        game.tied.push(pid);
        if game.cant_tie { Err("no".into()) } else { Ok(()) }
    }
    fn changed(&self) {}
}

struct Try {
    fake: Fake,
    ask: Sender<Lend>,
    told: Receiver<Told>,
    thread: std::thread::JoinHandle<()>,
}

impl Try {
    /// A game with the host's Spyro in the second of four slots.
    fn new(name: &str, takes: usize) -> Try {
        let on = ["", "Spyro", "", ""].map(String::from).to_vec();
        let fake = Fake(Arc::new(Mutex::new(Game { on, takes, ..Game::default() })), scratch(name).join("loans"));
        let ((ask, asked), (tell, told)) = (channel(), channel());
        let mut lender = Lender::new(fake.clone(), "Mia".into());
        let thread = std::thread::spawn(move || lender.go_on(&asked, &tell));
        Try { fake, ask, told, thread }
    }

    fn put_on(&self) -> Result<(), String> {
        self.ask.send(Lend::On([vec![made(16, 0)], vec![made(1004, 0x2000), made(4, 0x2000)]])).unwrap();
        match self.told.recv_timeout(Duration::from_secs(20)).unwrap() {
            Told::Lent(how) => how,
            _ => panic!("another word"),
        }
    }

    fn on(&self) -> Vec<String> {
        self.fake.0.lock().unwrap().on.clone()
    }

    /// After one that didn't go on the files are away before the lender is
    /// asked, so with `over` it is also waited for to give the portal back.
    fn off(&self, over: bool) {
        self.ask.send(Lend::Off { over }).unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        while self.fake.1.exists() || (over && is_lent()) {
            assert!(Instant::now() < until, "the files are still there, or the portal is still lent");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(self.on(), ["", "", "", ""], "off before they are deleted");
    }
}

fn is_lent() -> bool {
    portal_lock::with(77, |portal| portal.lent.is_some())
}

#[test]
fn lent_figures_go_on_alone_and_are_gone_after_it() {
    let _alone = portal_lock::tests::alone();
    let one = Try::new("lent-on", 9);
    one.put_on().unwrap();
    assert_eq!(one.on(), ["1.sky", "2.sky", "3.sky", ""], "the host's own Spyro is off");
    let owners = portal_lock::with(77, |portal| [0, 1, 2].map(|slot| portal.slots.at(slot).unwrap().owner));
    assert_eq!(owners, [Owner::Host, Owner::Friend, Owner::Friend]);

    // Between two matches, with an emulator that is slow to let go.
    one.fake.0.lock().unwrap().holds_on = 4;
    one.off(false);
    assert!(is_lent(), "still the duel's");

    one.put_on().unwrap();
    one.off(true);
    assert!(!is_lent());

    // The session ends in the middle of a fight.
    one.put_on().unwrap();
    drop(one.ask);
    one.thread.join().unwrap();
    assert!(!one.fake.1.exists() && !is_lent());
    assert_eq!(one.fake.0.lock().unwrap().on, ["", "", "", ""]);
}

#[test]
fn one_that_doesnt_go_on_takes_the_rest_off_and_a_closed_game_leaves_no_file() {
    let _alone = portal_lock::tests::alone();
    let one = Try::new("lent-half", 2);
    assert!(one.put_on().is_err());
    assert_eq!(one.on(), ["", "", "", ""]);
    assert!(!one.fake.1.exists() && is_lent());

    one.fake.0.lock().unwrap().takes = 9;
    one.put_on().unwrap();
    one.fake.0.lock().unwrap().closed = true;
    drop(one.ask);
    one.thread.join().unwrap();
    assert!(!one.fake.1.exists());
}

/// The emulator took a figure and only its answer got lost, which leaves it
/// on unless it is taken off all the same.
#[test]
fn one_that_went_on_without_a_word_comes_off_too() {
    let _alone = portal_lock::tests::alone();
    let one = Try::new("lent-silent", 9);
    one.fake.0.lock().unwrap().silent = Some(0);
    assert!(one.put_on().is_err());
    one.off(true);
    assert!(!is_lent());

    // It isn't let go of at once, and the duel is over meanwhile: the portal
    // stays the duel's until it is.
    one.fake.0.lock().unwrap().silent = Some(4);
    assert!(one.put_on().is_err());
    one.ask.send(Lend::Off { over: true }).unwrap();
    // Both are looked at with the portal held, since the lender takes the last
    // one off and gives the portal back in one go.
    while portal_lock::with(77, |portal| {
        let still_on = one.on() != ["", "", "", ""];
        assert!(portal.lent.is_some() || !still_on);
        still_on
    }) {
        std::thread::sleep(Duration::from_millis(20));
    }
    one.off(true);
    assert!(!is_lent());
}

/// A friend's own figure that makes way has to be read and sent, and the game
/// may be stopped at any moment, so nobody waits for the lender's own waits.
#[test]
fn the_portal_is_free_between_the_steps() {
    let _alone = portal_lock::tests::alone();
    let one = Try::new("lent-free", 9);
    let done = std::sync::atomic::AtomicBool::new(false);
    let longest = std::thread::scope(|scope| {
        let other = scope.spawn(|| {
            let mut longest = Duration::ZERO;
            while !done.load(Ordering::Relaxed) {
                let asked = Instant::now();
                portal_lock::with(77, |_| ());
                longest = longest.max(asked.elapsed());
                std::thread::sleep(Duration::from_millis(5));
            }
            longest
        });
        let put = one.put_on();
        done.store(true, Ordering::Relaxed);
        put.unwrap();
        other.join().unwrap()
    });
    assert!(longest < Duration::from_millis(150), "{longest:?}");
    one.off(true);
}

/// Should Omoio end, the emulator ends with it for exactly as long as the
/// figures are on.
#[test]
fn the_emulator_is_tied_to_omoio_only_while_they_are_on() {
    let _alone = portal_lock::tests::alone();
    let one = Try::new("lent-tied", 9);
    one.put_on().unwrap();
    assert_eq!(one.fake.0.lock().unwrap().tied, [Some(77)]);
    one.off(true);
    assert_eq!(one.fake.0.lock().unwrap().tied, [Some(77), None]);

    one.fake.0.lock().unwrap().cant_tie = true;
    assert!(one.put_on().is_err());
    assert_eq!(one.on(), ["", "", "", ""], "then none goes on");
}
