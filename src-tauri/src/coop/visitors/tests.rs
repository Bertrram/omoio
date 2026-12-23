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

/// `figure` after a game wrote `mark` to it.
pub(crate) fn played(figure: &Bytes1024, mark: u8) -> Bytes1024 {
    let mut figure = figure.clone();
    figure.0[0x80] = mark;
    figure
}

/// Four slots, the host's Spyro in the first.
#[derive(Clone)]
pub(crate) struct Fake(Arc<Mutex<(Slots, Vec<String>)>>);

impl Fake {
    pub fn new() -> Fake {
        let mut slots = Slots::default();
        slots.put(0, Placed { owner: Owner::Host, file: "own".into(), id: 16, variant: 0, kind: Kind::Character });
        Fake(Arc::new(Mutex::new((slots, vec!["Spyro".into(), String::new(), String::new(), String::new()]))))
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
    fn put(&mut self, file: &Path, id: u16, variant: u16) -> Result<usize, Why> {
        let mut all = self.0.lock().unwrap();
        let kind = figures::kind(id);
        let choice = all.0.choose(Owner::Friend, kind, &all.1)?;
        for slot in choice.off_first {
            all.0.off(slot);
        }
        all.0.put(choice.slot, Placed { owner: Owner::Friend, file: file.into(), id, variant, kind });
        all.1[choice.slot] = format!("Figure {id}");
        Ok(choice.slot)
    }
    fn holds(&self, slot: usize, file: &Path) -> bool {
        self.0.lock().unwrap().0.at(slot).is_some_and(|placed| placed.file == file)
    }
    fn off(&mut self, slot: usize, file: &Path) -> Result<(), String> {
        if self.holds(slot, file) {
            self.take(slot);
        }
        Ok(())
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
        let (folder, portal, said) = (scratch(name), Fake::new(), Arc::new(Mutex::new(Vec::new())));
        let heard = said.clone();
        let say = Box::new(move |word: &FromHost| heard.lock().unwrap().push(word.clone()));
        Try { visitors: Visitors::new(portal.clone(), folder.clone(), say), portal, folder, said, now: Instant::now() }
    }

    pub fn wait(&mut self, ms: u64) {
        self.now += Duration::from_millis(ms);
        self.visitors.look(self.now);
    }

    pub fn put(&mut self, ask: u32, figure: &Bytes1024) {
        self.wait(1_000);
        self.visitors.put(ask, figure.clone(), self.now);
    }

    /// What was said since the last look, but for what is on the portal.
    pub fn said(&self) -> Vec<FromHost> {
        std::mem::take(&mut *self.said.lock().unwrap()).into_iter().filter(|word| !matches!(word, FromHost::Portal { .. })).collect()
    }

    fn answer(&self) -> Result<u8, Why> {
        match self.said().as_slice() {
            [FromHost::Done { slot, .. }] => Ok(*slot),
            [FromHost::No { why, .. }] => Err(*why),
            _ => panic!("not one answer"),
        }
    }

    pub fn files(&self) -> Vec<PathBuf> {
        std::fs::read_dir(&self.folder).unwrap().map(|entry| entry.unwrap().path()).collect()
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
        from_friend(&format!(r#"{{"t":"put","ask":1,"figure":"{figure}"}}"#))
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
    one.visitors.put(6, good.clone(), one.now + Duration::from_millis(900));
    assert_eq!(one.answer(), Err(Why::TooFast));
    for (ask, slot) in [(7, 2), (8, 3)] {
        one.put(ask, &good);
        assert_eq!(one.answer(), Ok(slot));
    }
    one.put(9, &good);
    assert_eq!(one.answer(), Err(Why::PortalFull));
    assert_eq!(one.files().len(), 3);
}

/// C15. There is no field a name could come in, and what is written has a
/// name of Omoio's.
#[test]
fn no_name_from_a_friend_becomes_a_file() {
    let figure = base64::engine::general_purpose::STANDARD.encode(made(4, 0));
    for name in [r"..\\x", "CON", r"C:\\x.sky", "a.sky:b"] {
        for field in ["name", "file", "path"] {
            let text = format!(r#"{{"t":"put","ask":1,"figure":"{figure}","{field}":"{name}"}}"#);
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
    std::fs::write(folder.join("0a.sky"), "theirs").unwrap();
    std::fs::write(folder.join("deep").join("b"), "theirs").unwrap();
    // A junction, which needs no rights to make.
    let link = |at: &Path| {
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(at).arg(&mine).output().unwrap();
        assert!(made.status.success());
    };
    link(&folder.join("link"));
    link(&folder.join("deep").join("link"));
    empty(&folder).unwrap();
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
    assert_eq!(std::fs::read_to_string(mine.join("Spyro.sky")).unwrap(), "mine");

    // The folder itself is one.
    std::fs::remove_dir(&folder).unwrap();
    link(&folder);
    empty(&folder).unwrap();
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
    assert!(one.said() == [FromHost::Version { slot: 1, version: 1, last: false, figure: played(&figure, 2) }]);
    one.wait(5_000);
    assert!(one.said().is_empty(), "once");

    // The host may take it off, and it goes as it is.
    one.game_writes(&played(&figure, 3));
    one.portal.take(1);
    one.wait(200);
    let last = FromHost::Version { slot: 1, version: 2, last: true, figure: played(&figure, 3) };
    assert!(one.said() == [last.clone()]);
    assert_eq!(one.files().len(), 1, "kept until the friend has it");
    one.visitors.again();
    assert!(one.said() == [FromHost::Done { ask: 1, slot: 1 }, last]);
    one.visitors.have(1, 1);
    assert!(!one.visitors.is_home(true));
    one.visitors.have(1, 2);
    assert!(one.visitors.is_home(true) && one.files().is_empty(), "nothing of it stays here");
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
    assert!(one.said() == [FromHost::Version { slot: 1, version: 1, last: true, figure: first }, FromHost::Done { ask: 2, slot: 1 }]);
}

#[test]
fn everything_goes_home_at_the_end() {
    for stopping in [false, true] {
        let mut one = Try::new(if stopping { "stopping" } else { "ending" });
        let figure = bytes(made(4, 0));
        one.put(1, &figure);
        one.game_writes(&played(&figure, 7));
        one.said();
        one.visitors.end(stopping);
        assert!(one.said() == [FromHost::Version { slot: 1, version: 1, last: true, figure: played(&figure, 7) }]);
        // Before a game is closed there is no time to take anything off.
        assert_eq!(one.portal.all().len(), if stopping { 2 } else { 1 });
        assert!(one.visitors.is_home(false) && !one.visitors.is_home(true));
        one.visitors.have(1, 1);
        assert!(one.visitors.is_home(true));
    }
}

/// Dolphin lets nobody read a figure it has on, so it comes off first.
#[test]
fn one_that_cannot_be_read_in_the_game_is_taken_off_first() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut one = Try::new("locked");
    let figure = bytes(made(4, 0));
    one.put(1, &figure);
    one.said();
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&one.files()[0]).unwrap();
    one.wait(1_500);
    assert!(one.said().is_empty());
    one.visitors.end(true);
    assert_eq!(one.portal.all().len(), 1, "off");
    assert!(one.said() == [FromHost::Version { slot: 1, version: 1, last: true, figure }], "as it was last read");
    drop(held);
}
