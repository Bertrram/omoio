//! A friend's figures on a made-up portal, whose game writes into their files
//! as an emulator does.

use super::*;
use crate::core::coop::words::{from_friend, FromFriend};
use crate::core::figure_data::tests::made;
use crate::core::portal_slots::Slots;
use base64::Engine;
use std::sync::{Arc, Mutex};

pub(crate) fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("omoio-visitors-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub(crate) fn bytes(figure: [u8; SIZE]) -> Bytes1024 {
    Bytes(Box::new(figure))
}

/// The trip of the figure that is put on with `ask`.
pub(crate) fn trip(ask: u32) -> Bytes16 {
    Bytes(Box::new([ask as u8; 16]))
}

/// What the friend asks for a trip by, of a host who goes by `KEY`.
fn asks(ask: u32) -> Bytes32 {
    mark(&trip(ask), &KEY)
}

const KEY: Fingerprint = Fingerprint([9; 32]);

/// Gives the figure `file` another trip.
pub(crate) fn rename_trip(file: &Path, name: &Bytes16) {
    let figure = read_at(file).unwrap();
    kept::write(file, "Mia", name, &figure).unwrap();
    std::fs::write(file, played(&figure, 1).0.as_slice()).unwrap();
}

pub(crate) fn version(ask: u32, version: u32, last: bool, figure: &Bytes1024) -> FromHost {
    FromHost::Version { trip: trip(ask), version, last, figure: figure.clone() }
}

/// `figure` after a game wrote `mark` to it.
pub(crate) fn played(figure: &Bytes1024, mark: u8) -> Bytes1024 {
    let mut figure = figure.clone();
    figure.0[0x80] = mark;
    figure
}

/// Four slots, the host's Spyro in the first.
#[derive(Clone)]
pub(crate) struct Fake(Arc<Mutex<(Slots, Vec<String>)>>, Arc<Mutex<Trouble>>);

#[derive(Default)]
pub(crate) struct Trouble {
    /// A figure goes on, and nothing says that it did.
    pub silent: bool,
    /// A figure goes on, the game writes this to it, and it comes off again
    /// with an error.
    pub fails: Option<u8>,
    /// How many times more a figure isn't let go of.
    pub holds_on: usize,
    /// What the emulator can make, and why it doesn't after all.
    pub makes: Vec<Character>,
    pub cant_make: Option<Why>,
    /// It makes one by putting it on in the friend's name, and the game writes
    /// this to it at once.
    pub made_on: Option<u8>,
    /// One it made can't be read until it is off. This is what is in it then.
    pub locks: bool,
    pub locked: Option<Vec<u8>>,
    /// How long making one takes.
    pub takes: Duration,
}

impl Fake {
    pub fn new() -> Fake {
        let mut slots = Slots::default();
        slots.put(0, Placed { owner: Owner::Host, file: "own".into(), id: 16, variant: 0, kind: Kind::Character });
        Fake(Arc::new(Mutex::new((slots, vec!["Spyro".into(), String::new(), String::new(), String::new()]))), Arc::default())
    }

    pub fn trouble(&self) -> std::sync::MutexGuard<'_, Trouble> {
        self.1.lock().unwrap()
    }

    /// The host takes it off in the menu, or the emulator does.
    pub fn take(&self, slot: usize) {
        let mut all = self.0.lock().unwrap();
        all.0.off(slot);
        all.1[slot].clear();
    }
}

impl Portal for Fake {
    fn reads(&self, id: u16, _: u16) -> bool {
        id != 999
    }
    fn put(&mut self, file: &Path, id: u16, variant: u16) -> Result<On, Why> {
        if let Some(mark) = self.trouble().fails.take() {
            let mut figure = std::fs::read(file).unwrap();
            figure[0x80] = mark;
            std::fs::write(file, figure).unwrap();
            return Err(Why::Failed);
        }
        let mut all = self.0.lock().unwrap();
        let kind = figures::kind(id);
        let choice = all.0.choose(Owner::Friend, kind, &all.1)?;
        for slot in choice.off_first {
            all.0.off(slot);
        }
        all.0.put(choice.slot, Placed { owner: Owner::Friend, file: file.into(), id, variant, kind });
        all.1[choice.slot] = format!("Figure {id}");
        Ok(On { slot: choice.slot, sure: !self.trouble().silent })
    }
    fn holds(&self, slot: usize, file: &Path) -> bool {
        self.0.lock().unwrap().0.at(slot).is_some_and(|placed| placed.file == file)
    }
    fn off(&mut self, slot: usize, file: &Path) -> Result<(), String> {
        if self.trouble().holds_on > 0 {
            self.trouble().holds_on -= 1;
            return Err("busy".into());
        }
        if self.holds(slot, file) {
            self.take(slot);
        }
        if let Some(figure) = self.trouble().locked.take() {
            std::fs::write(file, figure).unwrap();
        }
        Ok(())
    }
    fn characters(&self) -> Vec<Character> {
        self.trouble().makes.clone()
    }
    fn make(&mut self, character: &Character, file: &Path) -> Result<Option<On>, Why> {
        assert!(!file.exists(), "over a file that is there");
        std::thread::sleep(self.trouble().takes);
        let mut figure = made(character.id, character.variant);
        let made_on = self.trouble().made_on;
        if let Some(mark) = made_on {
            figure[0x80] = mark;
        }
        if self.trouble().locks {
            std::fs::write(file, []).unwrap();
            self.trouble().locked = Some(figure.to_vec());
        } else {
            std::fs::write(file, figure).unwrap();
        }
        if let Some(why) = self.trouble().cant_make {
            return Err(why);
        }
        if made_on.is_none() {
            return Ok(None);
        }
        Portal::put(self, file, character.id, character.variant).map(Some)
    }
    fn all(&self) -> Vec<Slot> {
        let all = self.0.lock().unwrap();
        let slot = |(slot, placed): (usize, Placed)| Slot { slot: slot as u8, owner: placed.owner, id: placed.id, variant: placed.variant, name: all.1[slot].clone() };
        [Owner::Host, Owner::Friend].into_iter().flat_map(|owner| all.0.of(owner)).map(slot).collect()
    }
}

pub(crate) struct Try {
    pub visitors: Visitors<Fake>,
    pub portal: Fake,
    pub folder: PathBuf,
    said: Arc<Mutex<Vec<FromHost>>>,
    pub now: Instant,
}

impl Try {
    pub fn new(name: &str) -> Try {
        Try::over(scratch(name), Fake::new())
    }

    fn over(folder: PathBuf, portal: Fake) -> Try {
        let said = Arc::new(Mutex::new(Vec::new()));
        let heard = said.clone();
        let say = Box::new(move |word: &FromHost| heard.lock().unwrap().push(word.clone()));
        Try { visitors: Visitors::new(portal.clone(), folder.clone(), "Mia".into(), say), portal, folder, said, now: Instant::now() }
    }

    /// Omoio is gone here and now, the game too, and Omoio starts again.
    pub fn crash(&mut self) {
        kept::tidy(&self.folder).unwrap();
        let folder = std::mem::take(&mut self.folder);
        *self = Try::over(folder, Fake::new());
    }

    pub fn wait(&mut self, ms: u64) {
        self.now += Duration::from_millis(ms);
        self.visitors.look(self.now);
    }

    pub fn put(&mut self, ask: u32, figure: &Bytes1024) {
        self.wait(1_000);
        self.visitors.put(ask, trip(ask), figure.clone(), self.now);
    }

    /// What was said since the last look, but for what is on the portal.
    pub fn said(&self) -> Vec<FromHost> {
        std::mem::take(&mut *self.said.lock().unwrap()).into_iter().filter(|word| !matches!(word, FromHost::Portal { .. })).collect()
    }

    /// How much the friend was told is on the portal, each time.
    fn portals(&self) -> Vec<usize> {
        let said = std::mem::take(&mut *self.said.lock().unwrap());
        said.iter().filter_map(|word| if let FromHost::Portal { slots } = word { Some(slots.len()) } else { None }).collect()
    }

    fn answer(&self) -> Result<u8, Why> {
        match self.said().as_slice() {
            [FromHost::Done { slot, .. }] => Ok(*slot),
            [FromHost::No { why, .. }, FromHost::Gone { .. }] => Err(*why),
            _ => panic!("not one answer"),
        }
    }

    pub fn have(&mut self, ask: u32, version: u32) {
        self.visitors.have(&trip(ask), version, self.now);
    }

    fn all_files(&self) -> Vec<PathBuf> {
        let files = std::fs::read_dir(&self.folder).unwrap().map(|entry| entry.unwrap().path());
        files.filter(|file| file.file_name().unwrap() != "ended.json").collect()
    }

    /// The figures, once each has its note and no note is alone.
    pub fn files(&self) -> Vec<PathBuf> {
        let (figures, notes): (Vec<_>, Vec<_>) = self.all_files().into_iter().partition(|file| file.extension().unwrap() == "sky");
        assert_eq!(figures.iter().map(|file| file.with_extension("json")).collect::<Vec<_>>(), notes);
        figures
    }

    /// The game writes to the only figure there is.
    pub fn game_writes(&self, figure: &Bytes1024) {
        std::fs::write(&self.files()[0], figure.0.as_slice()).unwrap();
    }
}

impl Drop for Try {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// C14. The sizes are turned away while the words are read, before there is
/// anything to hold them.
#[test]
fn only_a_whole_figure_that_is_nobodys_loan_is_let_in() {
    let put = |length: usize| {
        let figure = base64::engine::general_purpose::STANDARD.encode(vec![0; length]);
        from_friend(&format!(r#"{{"t":"put","ask":1,"trip":"BQUFBQUFBQUFBQUFBQUFBQ==","figure":"{figure}"}}"#))
    };
    for length in [0, 1023, 1025, 1024 * 1024] {
        assert!(put(length).is_none(), "{length}");
    }
    assert!(matches!(put(1024), Some(FromFriend::Put { .. })));

    let mut one = Try::new("c14");
    let good = bytes(made(4, 0));
    let mut broken = good.clone();
    broken.0[0x10] ^= 1;
    let mut loan = made(4, 0);
    loan[8..16].copy_from_slice(b"OmoioLn1");
    let crc = figure_data::crc16(&loan[..0x1E]);
    loan[0x1E..0x20].copy_from_slice(&crc.to_le_bytes());
    assert!(figure_data::number_ok(&loan), "only its mark tells it");
    for (ask, wrong) in [(1, broken), (2, bytes(loan)), (3, bytes([0; SIZE])), (4, bytes(made(999, 0)))] {
        one.put(ask, &wrong);
        assert_eq!(one.answer(), Err(Why::NotAFigure), "{ask}");
    }
    assert!(one.files().is_empty(), "none of them was written down");

    one.put(5, &good);
    assert_eq!(one.answer(), Ok(1));
    one.visitors.put(6, trip(6), good.clone(), one.now + Duration::from_millis(200));
    assert_eq!(one.answer(), Err(Why::TooFast));
    one.wait(400);
    one.visitors.put(7, trip(7), good.clone(), one.now);
    assert_eq!(one.answer(), Ok(2), "two on the way together");
    one.put(8, &good);
    assert_eq!(one.answer(), Ok(3));
    one.put(9, &good);
    assert_eq!(one.answer(), Err(Why::PortalFull));
    assert_eq!(one.files().len(), 3);
}

/// The host's own go on and off while the friend has brought nothing, and
/// also while the friend isn't there to hear of it.
#[test]
fn the_friend_knows_what_the_host_has_on() {
    let mut one = Try::new("told");
    one.visitors.again();
    assert_eq!(one.portals(), [1], "on before the friend was there");
    one.wait(200);
    assert!(one.portals().is_empty(), "once");
    one.portal.take(0);
    one.wait(200);
    // This one went out over a line that was gone.
    assert_eq!(one.portals(), [0]);
    one.visitors.again();
    assert_eq!(one.portals(), [0], "or the friend still sees the one that came off");
}

/// C15. There is no field a name could come in, and what is written has a
/// name of Omoio's.
#[test]
fn no_name_from_a_friend_becomes_a_file() {
    let figure = base64::engine::general_purpose::STANDARD.encode(made(4, 0));
    for name in [r"..\\x", "CON", r"C:\\x.sky", "a.sky:b"] {
        for field in ["name", "file", "path"] {
            let text = format!(r#"{{"t":"put","ask":1,"trip":"BQUFBQUFBQUFBQUFBQUFBQ==","figure":"{figure}","{field}":"{name}"}}"#);
            assert!(from_friend(&text).is_none(), "{field} {name}");
        }
    }
    let mut one = Try::new("c15");
    one.put(1, &bytes(made(4, 0)));
    one.put(2, &bytes(made(5, 0)));
    for file in one.files() {
        let name = file.file_name().unwrap().to_str().unwrap();
        let hex = name.strip_suffix(".sky").unwrap();
        assert!(hex.len() == 32 && hex.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)), "{name}");
    }
}

/// C17. The folder is emptied and nothing beside it, whatever is linked.
#[test]
fn what_is_left_behind_goes_and_a_link_is_not_followed() {
    let data = scratch("c17");
    let (folder, mine) = (data.join("visitors"), data.join("figures"));
    std::fs::create_dir_all(folder.join("deep")).unwrap();
    std::fs::create_dir_all(&mine).unwrap();
    std::fs::write(mine.join("Spyro.sky"), "mine").unwrap();
    std::fs::write(folder.join("0a.sky"), "nobody says whose").unwrap();
    std::fs::write(folder.join("0b.json"), "a note alone").unwrap();
    std::fs::write(folder.join("deep").join("b"), "theirs").unwrap();
    // A junction, which needs no rights to make.
    let link = |at: &Path| {
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(at).arg(&mine).output().unwrap();
        assert!(made.status.success());
    };
    link(&folder.join("link"));
    link(&folder.join("deep").join("link"));
    kept::tidy(&folder).unwrap();
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
    assert_eq!(std::fs::read_to_string(mine.join("Spyro.sky")).unwrap(), "mine");

    // The folder itself is one.
    std::fs::remove_dir(&folder).unwrap();
    link(&folder);
    kept::tidy(&folder).unwrap();
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
    assert_eq!(std::fs::read_to_string(mine.join("Spyro.sky")).unwrap(), "mine");
    let _ = std::fs::remove_dir_all(data);
}

#[test]
fn what_the_game_writes_goes_home_once_it_is_still() {
    let mut one = Try::new("still");
    let figure = bytes(made(4, 0));
    one.put(1, &figure);
    one.said();
    one.wait(5_000);
    assert!(one.said().is_empty(), "nothing was written");

    one.game_writes(&played(&figure, 1));
    one.wait(200);
    one.game_writes(&played(&figure, 2));
    one.wait(200);
    one.wait(800);
    assert!(one.said().is_empty(), "still being written");
    std::fs::write(&one.files()[0], [1; 100]).unwrap();
    one.wait(1_000);
    assert!(one.said().is_empty(), "half a figure");
    one.game_writes(&played(&figure, 2));
    one.wait(200);
    one.wait(1_000);
    assert!(one.said() == [version(1, 1, false, &played(&figure, 2))]);
    one.wait(5_000);
    assert!(one.said().is_empty(), "once");

    // The host may take it off, and it goes as it is.
    one.game_writes(&played(&figure, 3));
    one.portal.take(1);
    one.wait(200);
    let last = version(1, 2, true, &played(&figure, 3));
    assert!(one.said() == [last.clone()]);
    assert_eq!(one.files().len(), 1, "kept until the friend has it");
    one.visitors.again();
    assert!(one.said() == [FromHost::Done { ask: 1, slot: 1 }, last]);
    one.have(1, 1);
    assert!(!one.visitors.is_home(true) && one.said().is_empty());
    one.wait(5_000);
    assert!(one.said() == [version(1, 2, true, &played(&figure, 3))], "until the friend has it");
    one.have(1, 2);
    assert!(one.visitors.is_home(true) && one.files().is_empty(), "nothing of it stays here");
    assert!(one.said() == [FromHost::Gone { trip: trip(1) }]);
}

/// The answer was lost with the connection, and the friend asks once more.
#[test]
fn asked_twice_it_goes_on_once() {
    let mut one = Try::new("twice");
    let figure = bytes(made(4, 0));
    one.put(1, &figure);
    one.put(1, &figure);
    assert!(one.said() == [FromHost::Done { ask: 1, slot: 1 }, FromHost::Done { ask: 1, slot: 1 }]);
    assert_eq!(one.files().len(), 1);
}

/// A trap goes on in place of the friend's own, whose last version is said
/// before the other is there.
#[test]
fn one_that_makes_way_goes_home_first() {
    let mut one = Try::new("way");
    let (first, second) = (bytes(made(210, 0)), bytes(made(211, 0)));
    one.put(1, &first);
    one.said();
    one.put(2, &second);
    assert!(one.said() == [version(1, 1, true, &first), FromHost::Done { ask: 2, slot: 1 }]);
}

#[test]
fn everything_goes_home_at_the_end() {
    for stopping in [false, true] {
        let mut one = Try::new(if stopping { "stopping" } else { "ending" });
        let figure = bytes(made(4, 0));
        one.put(1, &figure);
        one.game_writes(&played(&figure, 7));
        one.said();
        one.visitors.end(stopping, one.now);
        assert!(one.said() == [version(1, 1, true, &played(&figure, 7))]);
        // Before a game is closed there is no time to take anything off.
        assert_eq!(one.portal.all().len(), if stopping { 2 } else { 1 });
        assert!(one.visitors.is_home(false) && !one.visitors.is_home(true));
        one.have(1, 1);
        assert!(one.visitors.is_home(true));
    }
}

#[cfg(windows)]
fn hold(file: &Path) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().read(true).share_mode(0).open(file).unwrap()
}

/// Dolphin lets nobody read a figure it has on, so it comes off first. What
/// can't be read even then is never said to be the last.
#[cfg(windows)]
#[test]
fn one_that_cannot_be_read_in_the_game_is_taken_off_first() {
    let mut one = Try::new("locked");
    let figure = bytes(made(4, 0));
    one.put(1, &figure);
    one.said();
    one.game_writes(&played(&figure, 5));
    let held = hold(&one.files()[0]);
    one.wait(1_500);
    assert!(one.said().is_empty());
    one.visitors.end(true, one.now);
    assert_eq!(one.portal.all().len(), 1, "off");
    assert!(one.said().is_empty() && !one.visitors.is_home(true), "nobody knows what is in it");
    drop(held);
    one.wait(200);
    assert!(one.said() == [version(1, 1, true, &played(&figure, 5))]);
}

/// The session ends without the friend, in every way it can. What they
/// haven't said they keep stays, for them alone, until they have.
#[cfg(windows)]
#[test]
fn what_the_friend_never_got_waits_through_the_end_and_a_crash() {
    for crashes in [false, true] {
        let mut one = Try::new(&format!("waits-{crashes}"));
        let figure = bytes(made(16, 0));
        let best = played(&figure, 9);
        one.put(1, &figure);
        one.put(2, &bytes(made(4, 0)));
        std::fs::write(kept::find(&one.folder, |name| *name == trip(1)).unwrap().unwrap().0, best.0.as_slice()).unwrap();
        if !crashes {
            one.visitors.end(false, one.now);
            assert!(one.visitors.is_home(false), "off the portal");
        }
        one.crash();
        one.crash();
        assert_eq!(one.files().len(), 1, "the one that is as its owner has it is gone");
        assert_eq!(kept::waits(&one.folder).unwrap(), "Mia's Spyro still has something to take home. It goes the next time you two play.");

        // Somebody else asks, and then for one there is nothing of.
        one.visitors.owed(asks(7), &KEY, one.now);
        one.visitors.owed(asks(2), &KEY, one.now);
        assert!(one.said() == [FromHost::Unknown { mark: asks(7) }, FromHost::Gone { trip: trip(2) }]);
        // Asked in words that were meant for another PC.
        one.visitors.owed(asks(1), &Fingerprint([8; 32]), one.now);
        assert!(one.said() == [FromHost::Unknown { mark: asks(1) }]);

        // An emulator has it open still.
        let held = hold(&one.files()[0]);
        one.visitors.owed(asks(1), &KEY, one.now);
        one.wait(200);
        assert!(one.said().is_empty() && one.visitors.is_home(true), "it holds nobody up");
        drop(held);
        one.wait(200);
        assert!(one.said() == [version(1, 1, true, &best)]);
        one.wait(5_000);
        assert!(one.said() == [version(1, 1, true, &best)], "again, until it is kept");
        one.crash();
        assert_eq!(one.files().len(), 1);
        one.visitors.owed(asks(1), &KEY, one.now);
        one.have(1, 1);
        assert!(one.said().last() == Some(&FromHost::Gone { trip: trip(1) }));
        assert!(one.all_files().is_empty() && kept::waits(&one.folder).is_none());
    }
}

/// The game had it for a moment and wrote to it, and then it was off with an
/// error.
#[test]
fn one_that_did_not_go_on_goes_home_with_what_the_game_wrote() {
    let mut one = Try::new("failed");
    let figure = bytes(made(4, 0));
    one.portal.trouble().fails = Some(6);
    one.put(1, &figure);
    let (no, last) = (FromHost::No { ask: 1, why: Why::Failed }, version(1, 1, true, &played(&figure, 6)));
    assert!(one.said() == [no.clone(), last.clone()]);
    one.put(1, &figure);
    assert!(one.said() == [no, last], "asked again on a new connection");
    one.visitors.again();
    assert!(one.said() == [version(1, 1, true, &played(&figure, 6))]);
    one.have(1, 1);
    assert!(one.said() == [FromHost::Gone { trip: trip(1) }] && one.files().is_empty());
}

/// The host's disk writes nothing more: a figure doesn't come in, and one
/// that is in isn't let go of on a word that couldn't be noted.
#[test]
fn a_disk_that_refuses_to_write_loses_nothing_here() {
    let mut one = Try::new("full");
    let figure = bytes(made(4, 0));
    let (folder, aside) = (one.folder.clone(), one.folder.with_extension("aside"));
    std::fs::rename(&folder, &aside).unwrap();
    std::fs::write(&folder, "in the way").unwrap();
    one.put(1, &figure);
    assert_eq!(one.answer(), Err(Why::Failed));
    std::fs::remove_file(&folder).unwrap();
    std::fs::rename(&aside, &folder).unwrap();

    one.put(2, &figure);
    let better = played(&figure, 1);
    one.game_writes(&better);
    one.said();
    one.visitors.off(&trip(2), one.now);
    let note = one.files()[0].with_extension("json");
    let mut rights = std::fs::metadata(&note).unwrap().permissions();
    rights.set_readonly(true);
    std::fs::set_permissions(&note, rights.clone()).unwrap();
    one.said();
    one.have(2, 1);
    assert!(one.files().len() == 1 && one.said().is_empty());
    #[allow(clippy::permissions_set_readonly_false)]
    rights.set_readonly(false);
    std::fs::set_permissions(&note, rights).unwrap();
    one.wait(5_000);
    assert!(one.said() == [version(2, 1, true, &better)], "so it is said again");
    one.have(2, 1);
    assert!(one.files().is_empty());
}

/// The emulator never says that it took the figure. It counts as the
/// friend's, what it earns goes home, and it is asked for until it is off.
#[test]
fn one_that_may_be_on_comes_off_again_with_what_it_earned() {
    let mut one = Try::new("maybe");
    let figure = bytes(made(4, 0));
    *one.portal.trouble() = Trouble { silent: true, holds_on: 45, ..Trouble::default() };
    one.put(1, &figure);
    assert_eq!(one.answer(), Ok(1));
    one.game_writes(&played(&figure, 3));
    for _ in 0..40 {
        one.wait(500);
    }
    assert!(one.said() == [version(1, 1, false, &played(&figure, 3))]);
    assert_eq!(one.portal.all().len(), 2);
    one.visitors.end(false, one.now);
    assert!(!one.visitors.is_home(false), "not over while it is on");
    for _ in 0..20 {
        one.wait(2_500);
    }
    assert_eq!(one.portal.all().len(), 1);
    assert!(one.said().first() == Some(&version(1, 2, true, &played(&figure, 3))));
}

fn character(id: u16) -> Character {
    Character { name: format!("Figure {id}"), id, variant: 0 }
}

#[test]
fn a_new_figure_is_made_for_the_friend_and_nothing_of_it_stays() {
    let mut one = Try::new("makes");
    one.portal.trouble().makes = vec![character(4), character(18)];
    one.wait(0);
    assert!(one.said() == [FromHost::Characters { part: 1, of: 1, list: vec![character(4), character(18)] }]);
    one.wait(5_000);
    assert!(one.said().is_empty(), "told once");

    one.visitors.make(1, 18, 0, one.now);
    assert!(one.said() == [FromHost::Made { ask: 1, figure: bytes(made(18, 0)) }]);
    assert!(one.all_files().is_empty(), "it is the friend's alone");
    assert_eq!(one.portal.all().len(), 1, "and goes on once they put it on");

    // Putting it on right after isn't too fast, and another one is.
    one.visitors.put(2, trip(2), bytes(made(18, 0)), one.now);
    assert_eq!(one.answer(), Ok(1));
    one.visitors.make(3, 4, 0, one.now);
    assert!(one.said() == [FromHost::No { ask: 3, why: Why::TooFast }]);

    // On a new connection the friend is told again.
    one.visitors.again();
    one.wait(0);
    assert!(one.said().iter().any(|word| matches!(word, FromHost::Characters { .. })));
}

#[test]
fn only_what_the_friend_was_told_of_is_made() {
    let mut one = Try::new("makes-only");
    one.portal.trouble().makes = vec![character(4)];
    one.visitors.make(1, 4, 0, one.now);
    one.wait(1_000);
    one.said();
    one.visitors.make(2, 5, 0, one.now);
    one.wait(1_000);
    one.visitors.make(3, 4, 7, one.now);
    one.wait(1_000);
    one.portal.trouble().cant_make = Some(Why::DuelOn);
    one.visitors.make(4, 4, 0, one.now);
    let no = |ask, why| FromHost::No { ask, why };
    assert!(one.said() == [no(2, Why::NotAFigure), no(3, Why::NotAFigure), no(4, Why::DuelOn)]);
    assert!(one.all_files().is_empty(), "half a figure stays behind");
}

/// RPCS3 and Dolphin put a figure on to make it.
#[test]
fn one_that_was_on_to_be_made_stays_on_for_its_owner() {
    let mut one = Try::new("makes-on");
    *one.portal.trouble() = Trouble { makes: vec![character(4), character(211)], made_on: Some(0), ..Trouble::default() };
    one.wait(0);
    one.said();
    one.visitors.make(1, 4, 0, one.now);
    assert!(one.said() == [FromHost::Made { ask: 1, figure: bytes(made(4, 0)) }]);
    // On a new connection the same one is asked for again.
    one.visitors.make(1, 4, 0, one.now);
    assert!(one.said() == [FromHost::Made { ask: 1, figure: bytes(made(4, 0)) }]);
    assert_eq!(one.portal.all().len(), 2);
    let there = one.portal.all();
    one.put(9, &bytes(made(4, 0)));
    assert_eq!(one.answer(), Ok(1));
    assert!(one.portal.all() == there, "never off in between");
    one.game_writes(&played(&bytes(made(4, 0)), 6));
    one.wait(200);
    one.wait(1_000);
    assert!(one.said() == [version(9, 1, false, &played(&bytes(made(4, 0)), 6))]);
    one.visitors.off(&trip(9), one.now);
    one.said();
    one.have(9, 2);
    assert!(one.said() == [FromHost::Gone { trip: trip(9) }]);
    assert!(one.all_files().is_empty() && one.portal.all().len() == 1);

    // Nobody puts it on.
    one.wait(1_000);
    one.visitors.make(10, 4, 0, one.now);
    one.wait(9_000);
    assert_eq!(one.portal.all().len(), 2);
    one.wait(2_000);
    assert!(one.portal.all().len() == 1 && one.all_files().is_empty());
    // The host took it off before its owner put it on.
    one.visitors.make(11, 4, 0, one.now);
    one.portal.take(1);
    one.put(12, &bytes(made(4, 0)));
    assert_eq!(one.portal.all().len(), 2);
    assert_eq!(one.files().len(), 1);
    one.visitors.off(&trip(12), one.now);
    one.have(12, 3);
    one.said();
    assert!(one.all_files().is_empty());

    // The friend's own trap made way, and goes home with what it earned.
    let trap = bytes(made(210, 0));
    one.put(2, &trap);
    one.game_writes(&played(&trap, 5));
    one.said();
    one.visitors.make(3, 211, 0, one.now);
    assert!(one.said() == [version(2, 4, true, &played(&trap, 5)), FromHost::Made { ask: 3, figure: bytes(made(211, 0)) }]);
    one.have(2, 4);
    one.said();
    one.wait(11_000);

    // The game had begun on it, and goes on.
    one.portal.trouble().made_on = Some(9);
    one.wait(2_000);
    one.visitors.make(4, 4, 0, one.now);
    let begun = played(&bytes(made(4, 0)), 9);
    assert!(one.said() == [FromHost::Made { ask: 4, figure: begun.clone() }]);
    let there = one.portal.all();
    // It is nobody's yet, so it has no note.
    std::fs::write(&one.all_files()[0], played(&begun, 10).0.as_slice()).unwrap();
    one.put(13, &begun);
    assert_eq!(one.answer(), Ok(1));
    assert!(one.portal.all() == there, "never off in between");
    one.wait(200);
    one.wait(1_000);
    assert!(one.said() == [version(13, 5, false, &played(&begun, 10))]);
    one.visitors.off(&trip(13), one.now);
    one.said();
    one.have(13, 6);
    one.said();
    assert!(one.all_files().is_empty());

    // The emulator keeps it, and is asked until it lets go.
    one.portal.trouble().holds_on = 2;
    one.wait(2_000);
    one.visitors.make(5, 4, 0, one.now);
    assert!(one.said() == [FromHost::Made { ask: 5, figure: begun }]);
    assert_eq!(one.portal.all().len(), 2);
    one.visitors.end(false, one.now);
    assert!(!one.visitors.is_home(false), "not over while it is on");
    one.wait(5_000);
    one.wait(5_000);
    assert!(one.portal.all().len() == 1 && one.all_files().is_empty() && one.visitors.is_home(false));
    assert!(one.said().is_empty(), "nobody is owed it");
}

/// Dolphin's: it comes off to be read, and goes on again as its owner's.
#[test]
fn one_that_cant_be_read_while_it_is_on_comes_off_for_its_owner() {
    let mut one = Try::new("makes-locked");
    *one.portal.trouble() = Trouble { makes: vec![character(4)], made_on: Some(0), locks: true, ..Trouble::default() };
    one.wait(0);
    one.said();
    one.visitors.make(1, 4, 0, one.now);
    assert!(one.said() == [FromHost::Made { ask: 1, figure: bytes(made(4, 0)) }]);
    assert!(one.portal.all().len() == 1 && one.all_files().is_empty());
    one.put(2, &bytes(made(4, 0)));
    assert_eq!(one.answer(), Ok(1));
    assert!(one.portal.all().len() == 2 && one.files().len() == 1);

    // Dolphin doesn't let go of it at first.
    one.portal.trouble().holds_on = 1;
    one.wait(2_000);
    one.visitors.make(3, 4, 0, one.now);
    assert!(one.said() == [FromHost::No { ask: 3, why: Why::Failed }]);
    one.wait(5_000);
    assert!(one.portal.all().len() <= 2 && one.files().len() <= 1, "only the friend's own is left");
}

/// One made through a window takes longer than two have to be apart.
#[test]
fn those_asked_for_while_one_is_made_are_too_fast() {
    let mut one = Try::new("makes-queue");
    let takes = MAKES_APART + Duration::from_millis(100);
    *one.portal.trouble() = Trouble { makes: vec![character(4)], takes, ..Trouble::default() };
    one.wait(0);
    one.said();
    one.visitors.make(1, 4, 0, one.now);
    assert!(one.said() == [FromHost::Made { ask: 1, figure: bytes(made(4, 0)) }]);
    one.now += takes;
    for ask in 2..5 {
        one.visitors.make(ask, 4, 0, one.now);
        assert!(one.said() == [FromHost::No { ask, why: Why::TooFast }]);
    }
}

#[test]
fn the_end_is_seen_before_what_was_asked_for_first_is_done() {
    let make = |ask| Job::Make { ask, id: 4, variant: 0 };
    let is_make = |job: &Result<Job, RecvTimeoutError>, nth| matches!(job, Ok(Job::Make { ask, .. }) if *ask == nth);
    let (jobs, asked) = channel();
    let mut waiting = VecDeque::new();
    for ask in 1..4 {
        jobs.send(make(ask)).unwrap();
    }
    let (job, ends) = next_job(&asked, &mut waiting);
    assert!(is_make(&job, 1) && !ends);
    jobs.send(Job::End { stopping: false, hears: true }).unwrap();
    for ask in 2..4 {
        let (job, ends) = next_job(&asked, &mut waiting);
        assert!(is_make(&job, ask) && ends, "{ask}");
    }
    assert!(matches!(next_job(&asked, &mut waiting), (Ok(Job::End { .. }), false)));

    jobs.send(make(4)).unwrap();
    drop(jobs);
    let (job, ends) = next_job(&asked, &mut waiting);
    assert!(is_make(&job, 4) && ends, "nobody is there to end it");
    assert!(matches!(next_job(&asked, &mut waiting), (Err(RecvTimeoutError::Disconnected), true)));
}

#[test]
fn a_long_list_fits_in_what_a_friend_reads() {
    let mut one = Try::new("makes-many");
    let long = |id| Character { name: "\"".repeat(LONGEST_NAME), id, variant: u16::MAX };
    one.portal.trouble().makes = (0..150).map(long).chain([Character { name: "x".repeat(LONGEST_NAME + 1), id: 4, variant: 0 }]).collect();
    one.wait(0);
    let said = one.said();
    assert_eq!(said.len(), 3);
    let mut heard = 0;
    for (at, word) in (1..).zip(&said) {
        let FromHost::Characters { part, of, list } = word else { panic!("not the list") };
        assert_eq!((*part, *of), (at, 3));
        heard += list.len();
        assert!(crate::core::coop::words::from_host(&serde_json::to_string(word).unwrap()).is_some());
    }
    assert_eq!(heard, 150);
}
