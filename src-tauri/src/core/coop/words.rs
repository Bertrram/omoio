//! What the two sides say to each other on the ordered channel, as JSON with
//! the kind in `t`. The friend's page has the same in src/coop/types.ts.
//!
//! None of these is `Debug`: they hold names, codes and figures, which must
//! never reach a log.

use super::code::Fingerprint;
use super::turns::{Turn, Way};
use crate::core::console::Console;
use crate::core::figures::Character;
use crate::core::portal_slots::Owner;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::{de, Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest, Sha256};

/// The longest message the host reads from a friend, and the longest it
/// sends one, in bytes.
pub const FROM_FRIEND: usize = 2 * 1024;
pub const FROM_HOST: usize = 16 * 1024;

/// Exactly `N` bytes, base64 on the way.
#[derive(Clone, PartialEq, Eq)]
pub struct Bytes<const N: usize>(pub Box<[u8; N]>);

/// The name one trip of a figure to the host goes by, and a PC's own.
pub type Bytes16 = Bytes<16>;
/// What a trip is asked for by (`mark`).
pub type Bytes32 = Bytes<32>;
/// A figure.
pub type Bytes1024 = Bytes<1024>;
/// A step of a duel (duel_link.rs).
pub type Bytes256 = Bytes<256>;

impl<const N: usize> Serialize for Bytes<N> {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&STANDARD.encode(self.0.as_slice()))
    }
}

impl<'de, const N: usize> Deserialize<'de> for Bytes<N> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct Text<const N: usize>;
        impl<const N: usize> de::Visitor<'_> for Text<N> {
            type Value = Bytes<N>;

            fn expecting(&self, to: &mut std::fmt::Formatter) -> std::fmt::Result {
                write!(to, "{N} bytes in base64")
            }

            fn visit_str<E: de::Error>(self, text: &str) -> Result<Bytes<N>, E> {
                let mut bytes = Box::new([0u8; N]);
                match STANDARD.decode_slice(text, bytes.as_mut_slice()) {
                    Ok(length) if length == N => Ok(Bytes(bytes)),
                    _ => Err(E::invalid_value(de::Unexpected::Other("other text"), &self)),
                }
            }
        }
        from.deserialize_str(Text::<N>)
    }
}

/// What the friend says to the host. `ask` is a number the friend counts up,
/// and the answer names it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "kebab-case", deny_unknown_fields)]
pub enum FromFriend {
    /// The first thing said. `v` is the version of these words, `VERSION`.
    Hello { v: u16, name: String },
    /// `at` is the friend's clock in microseconds, given back in the `Pong`.
    Ping { n: u32, at: u64 },
    /// Puts a figure of the friend's own on the portal. `trip` is what it goes
    /// by from here until the host has nothing of it any more, in this session
    /// or a later one. Nobody else knows it, so nobody else can ask for it.
    Put { ask: u32, trip: Bytes16, figure: Bytes1024 },
    /// Asks for a new figure of a character, for the friend to keep.
    Make { ask: u32, id: u16, variant: u16 },
    /// Takes the friend's figure off.
    Off { trip: Bytes16 },
    /// The version of a figure that the friend has kept.
    Have { trip: Bytes16, version: u32 },
    /// Asks for what is left of a trip in an earlier session, by its `mark`,
    /// since a host who doesn't know the trip may not learn of it. The answer
    /// is its last `Version`, or `Gone`, and `Unknown` from any other host.
    Owed { mark: Bytes32 },
    /// Asks the host for the controller, in `Way::Turns`.
    AskTurn {},
    /// Gives it back.
    GiveBack {},
    /// How long a press of the friend's takes to show in the picture, for the
    /// host to see too.
    Delay { ms: u32 },
    Duel { b: Bytes256 },
    /// A new invite over the open line, for the friend to host from now on.
    Swap { code: String },
    /// This Omoio can hold a session at rest, said once the host has said
    /// theirs can. One that doesn't know the word leaves it, and the session
    /// ends with the line as it always did.
    Keeps {},
    /// How many pictures a second this PC can show, said when that changes. 60
    /// until then. One that doesn't know the word leaves it, and sends them all.
    Takes { fps: u32 },
    /// No picture has come for some seconds though the line is there, for the
    /// host's log. One that doesn't know the word leaves it.
    NoPicture {},
    // With braces: serde takes a kind without fields and any others beside
    // it, whatever `deny_unknown_fields` says.
    Bye {},
}

/// What the host says to the friend.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "kebab-case", deny_unknown_fields)]
pub enum FromHost {
    /// `pc` is the same each time the friend meets this host, so they know
    /// where to ask for what they are owed.
    Welcome { v: u16, pc: Bytes16, name: String, console: Console, title_id: String, title: String },
    /// How the two play, said right after `Welcome`. `figures` is whether the
    /// friend can put figures of their own on, which is never in `Way::Turns`.
    Plays { way: Way, figures: bool },
    /// `host_at` is the host's clock in microseconds.
    Pong { n: u32, at: u64, host_at: u64 },
    Phase { now: Phase },
    /// Who has the controller now, in `Way::Turns`. The host alone decides.
    Turn { now: Turn },
    /// All that is on the portal.
    Portal { slots: Vec<Slot> },
    /// The characters the emulator makes figures of, in `of` parts.
    Characters { part: u8, of: u8, list: Vec<Character> },
    /// The ask went well, and the figure is in this slot.
    Done { ask: u32, slot: u8 },
    /// It didn't.
    No { ask: u32, why: Why },
    /// The friend's figure as the game has just written it. `last` once it is
    /// off the portal.
    Version { trip: Bytes16, version: u32, last: bool, figure: Bytes1024 },
    /// Nothing of this trip is on the host's PC any more. Its name is the
    /// proof that this is the PC it went to.
    Gone { trip: Bytes16 },
    /// This PC knows of no such trip.
    Unknown { mark: Bytes32 },
    Made { ask: u32, figure: Bytes1024 },
    Duel { b: Bytes256 },
    Swap { code: String },
    /// This Omoio can hold a session at rest.
    Keeps {},
    /// The game's picture has ended on this PC, and starting it again didn't
    /// help. One that doesn't know the word leaves it.
    NoPicture {},
    Bye { why: Why },
}

/// What a trip is asked for by. The host's certificate is in it, so another
/// host who is asked can't pass the question on as their own.
pub fn mark(trip: &Bytes16, host: &Fingerprint) -> Bytes32 {
    let sum = Sha256::new().chain_update(b"omoio owed").chain_update(trip.0.as_slice()).chain_update(host.0).finalize();
    Bytes(Box::new(sum.into()))
}

/// The version of the words, said in `Hello` and `Welcome`.
pub const VERSION: u16 = 1;

/// What is on one slot of the portal. The character's name is the emulator's
/// or Omoio's own for it, never what the player called the file.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub slot: u8,
    pub owner: Owner,
    pub id: u16,
    pub variant: u16,
    pub name: String,
}

/// What the game is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    /// Not started yet.
    Waiting,
    Playing,
    /// The host is in a menu over it.
    Menu,
    /// Big Picture is over it.
    Hidden,
    /// The host is in another program, and the game hears no pad meanwhile.
    Away,
    Ending,
}

/// Why something wasn't done, or why it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Why {
    PortalFull,
    /// The host's first figure goes on before the friend's.
    HostFirst,
    HostsTrap,
    HostsVehicle,
    NotAFigure,
    Busy,
    DuelOn,
    TooFast,
    Removed,
    GameEnded,
    Failed,
}

/// Something the friend said, or nothing for anything else.
pub fn from_friend(text: &str) -> Option<FromFriend> {
    (text.len() <= FROM_FRIEND).then(|| serde_json::from_str(text).ok())?
}

/// Something the host said, or nothing for anything else.
pub fn from_host(text: &str) -> Option<FromHost> {
    (text.len() <= FROM_HOST).then(|| serde_json::from_str(text).ok())?
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn figure() -> Bytes1024 {
        Bytes(Box::new(std::array::from_fn(|at| at as u8)))
    }

    /// Each word both ways, against how the page writes and reads it.
    #[test]
    fn words_are_the_json_the_page_speaks() {
        let b64 = STANDARD.encode(figure().0.as_slice());
        let step = STANDARD.encode([7; 256]);
        let duel = || Bytes(Box::new([7; 256]));
        let trip = || Bytes(Box::new([5; 16]));
        let t64 = STANDARD.encode([5; 16]);
        for (word, json) in [
            (FromFriend::Hello { v: 1, name: "Mia".into() }, r#"{"t":"hello","v":1,"name":"Mia"}"#.to_string()),
            (FromFriend::Ping { n: 3, at: 9 }, r#"{"t":"ping","n":3,"at":9}"#.to_string()),
            (FromFriend::Put { ask: 4, trip: trip(), figure: figure() }, format!(r#"{{"t":"put","ask":4,"trip":"{t64}","figure":"{b64}"}}"#)),
            (FromFriend::Make { ask: 5, id: 16, variant: 0x1801 }, r#"{"t":"make","ask":5,"id":16,"variant":6145}"#.to_string()),
            (FromFriend::Off { trip: trip() }, format!(r#"{{"t":"off","trip":"{t64}"}}"#)),
            (FromFriend::Have { trip: trip(), version: 8 }, format!(r#"{{"t":"have","trip":"{t64}","version":8}}"#)),
            (FromFriend::Owed { mark: Bytes(Box::new([6; 32])) }, format!(r#"{{"t":"owed","mark":"{}"}}"#, STANDARD.encode([6; 32]))),
            (FromFriend::AskTurn {}, r#"{"t":"ask-turn"}"#.to_string()),
            (FromFriend::GiveBack {}, r#"{"t":"give-back"}"#.to_string()),
            (FromFriend::Delay { ms: 62 }, r#"{"t":"delay","ms":62}"#.to_string()),
            (FromFriend::Duel { b: duel() }, format!(r#"{{"t":"duel","b":"{step}"}}"#)),
            (FromFriend::Swap { code: "omoio1-A".into() }, r#"{"t":"swap","code":"omoio1-A"}"#.to_string()),
            (FromFriend::Keeps {}, r#"{"t":"keeps"}"#.to_string()),
            (FromFriend::Takes { fps: 30 }, r#"{"t":"takes","fps":30}"#.to_string()),
            (FromFriend::NoPicture {}, r#"{"t":"no-picture"}"#.to_string()),
            (FromFriend::Bye {}, r#"{"t":"bye"}"#.to_string()),
        ] {
            assert_eq!(serde_json::to_string(&word).unwrap(), json);
            assert!(from_friend(&json) == Some(word), "{json}");
        }
        let slot = Slot { slot: 1, owner: Owner::Friend, id: 16, variant: 0, name: "Spyro".into() };
        let spyro = Character { name: "Spyro".into(), id: 16, variant: 0 };
        for (word, json) in [
            (
                FromHost::Welcome { v: 1, pc: trip(), name: "Bertram".into(), console: Console::WiiU, title_id: "10139200".into(), title: "SWAP Force".into() },
                format!(r#"{{"t":"welcome","v":1,"pc":"{t64}","name":"Bertram","console":"wiiu","title_id":"10139200","title":"SWAP Force"}}"#),
            ),
            (FromHost::Pong { n: 3, at: 9, host_at: 11 }, r#"{"t":"pong","n":3,"at":9,"host_at":11}"#.to_string()),
            (FromHost::Phase { now: Phase::Menu }, r#"{"t":"phase","now":"menu"}"#.to_string()),
            (FromHost::Plays { way: Way::Two, figures: true }, r#"{"t":"plays","way":"two","figures":true}"#.to_string()),
            (FromHost::Phase { now: Phase::Away }, r#"{"t":"phase","now":"away"}"#.to_string()),
            (FromHost::Turn { now: Turn::Friend }, r#"{"t":"turn","now":"friend"}"#.to_string()),
            (FromHost::Portal { slots: vec![slot] }, r#"{"t":"portal","slots":[{"slot":1,"owner":"friend","id":16,"variant":0,"name":"Spyro"}]}"#.to_string()),
            (FromHost::Characters { part: 1, of: 2, list: vec![spyro] }, r#"{"t":"characters","part":1,"of":2,"list":[{"name":"Spyro","id":16,"variant":0}]}"#.to_string()),
            (FromHost::Done { ask: 4, slot: 1 }, r#"{"t":"done","ask":4,"slot":1}"#.to_string()),
            (FromHost::No { ask: 4, why: Why::HostsTrap }, r#"{"t":"no","ask":4,"why":"hosts-trap"}"#.to_string()),
            (
                FromHost::Version { trip: trip(), version: 8, last: true, figure: figure() },
                format!(r#"{{"t":"version","trip":"{t64}","version":8,"last":true,"figure":"{b64}"}}"#),
            ),
            (FromHost::Gone { trip: trip() }, format!(r#"{{"t":"gone","trip":"{t64}"}}"#)),
            (FromHost::Unknown { mark: Bytes(Box::new([6; 32])) }, format!(r#"{{"t":"unknown","mark":"{}"}}"#, STANDARD.encode([6; 32]))),
            (FromHost::Made { ask: 5, figure: figure() }, format!(r#"{{"t":"made","ask":5,"figure":"{b64}"}}"#)),
            (FromHost::Duel { b: duel() }, format!(r#"{{"t":"duel","b":"{step}"}}"#)),
            (FromHost::Swap { code: "omoio1-A".into() }, r#"{"t":"swap","code":"omoio1-A"}"#.to_string()),
            (FromHost::Keeps {}, r#"{"t":"keeps"}"#.to_string()),
            (FromHost::NoPicture {}, r#"{"t":"no-picture"}"#.to_string()),
            (FromHost::Bye { why: Why::GameEnded }, r#"{"t":"bye","why":"game-ended"}"#.to_string()),
        ] {
            assert_eq!(serde_json::to_string(&word).unwrap(), json);
            assert!(from_host(&json) == Some(word), "{json}");
        }
    }

    #[test]
    fn anything_else_is_nothing() {
        let sized = |length: usize| format!(r#"{{"t":"put","ask":1,"trip":"{}","figure":"{}"}}"#, STANDARD.encode([5; 16]), STANDARD.encode(vec![0; length]));
        assert!(from_friend(&sized(1024)).is_some());
        for json in [
            String::new(),
            "null".into(),
            "[]".into(),
            r#"{"t":"shell","run":"cmd"}"#.into(),
            r#"{"t":"bye","x":1}"#.into(),
            r#"{"t":"off","trip":"BQUFBQUFBQUFBQUFBQUFBQ==","file":"..\x"}"#.into(),
            r#"{"t":"off","trip":"..\x"}"#.into(),
            r#"{"t":"off","trip":"BQU="}"#.into(),
            r#"{"t":"have","trip":"BQUFBQUFBQUFBQUFBQUFBQ==","version":-1}"#.into(),
            r#"{"t":"off"}"#.into(),
            r#"{"t":"put","ask":1,"trip":"BQUFBQUFBQUFBQUFBQUFBQ==","figure":"not base64"}"#.into(),
            sized(0),
            sized(1023),
            sized(1025),
            sized(1024 * 1024),
            // Longer than a friend may say, whatever is in it.
            format!(r#"{{"t":"hello","v":1,"name":"{}"}}"#, "x".repeat(FROM_FRIEND)),
        ] {
            assert!(from_friend(&json).is_none(), "{}", &json[..json.len().min(80)]);
        }
        assert!(from_host(r#"{"t":"hello","v":1,"name":"Mia"}"#).is_none(), "a friend's word from the host");
        assert!(from_host(r#"{"t":"bye","why":"removed","path":"C:"}"#).is_none());
        assert!(from_host(r#"{"t":"no","ask":1,"why":"Something else"}"#).is_none());
    }

    /// The largest thing a friend says has to fit in what the host reads.
    #[test]
    fn a_figure_and_the_longest_code_fit() {
        let put = FromFriend::Put { ask: u32::MAX, trip: Bytes(Box::new([255; 16])), figure: figure() };
        let swap = FromFriend::Swap { code: "x".repeat(407) };
        for word in [put, swap] {
            let json = serde_json::to_string(&word).unwrap();
            assert!(from_friend(&json).is_some(), "{} bytes", json.len());
        }
    }
}
