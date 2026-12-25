//! What two Omoios send each other on the path between their PCs. The first
//! byte, 0xC0 to 0xC4, tells these from WebRTC's own packets and from an
//! address server's answers, none of which start that way.
//!
//! | Kind | Layout | Signed |
//! |---|---|---|
//! | C0 data | u8 0, u16 group, payload | no, WebRTC protects it |
//! | C1 repair | u8 count, u16 group, XOR of every (u16 length, payload) | no |
//! | C2 probe | u8 what, u8 side, u8 0, u64 counter, u64 sent, u64 echo | yes |
//! | C3 report | u8 side, u16 0, u64 counter, u16 received, u16 mended, u16 lost, i32 delay change, u32 kbit/s | yes |
//! | C4 set-up | u8 side, u16 epoch, u64 counter, u8 length and ufrag, u8 length and password | yes |
//!
//! Numbers are little-endian. In the XOR a shorter payload counts as filled
//! up with zeros. A signature is the first 16 bytes of HMAC-SHA256 over
//! everything before it, and comes last. `vectors.json` has examples made by
//! a separate program.
//!
//! C0 and C1 are written and read by repair.rs. The three signed ones are
//! written and read here.

use super::code::Fingerprint;
use super::Side;
use hmac::Mac;

pub const DATA: u8 = 0xC0;
pub const REPAIR: u8 = 0xC1;
pub const PROBE: u8 = 0xC2;
pub const REPORT: u8 = 0xC3;
pub const SETUP: u8 = 0xC4;

/// How long the two parts of a set-up may be, in characters. WebRTC asks for
/// 4 and 22 at least (RFC 8839, section 5.4).
pub const UFRAG: std::ops::RangeInclusive<usize> = 4..=32;
pub const PASS: std::ops::RangeInclusive<usize> = 22..=64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum What {
    /// Is this way open?
    Ask = 1,
    /// It is, with the ask's `echo` in its own.
    Answer = 2,
    /// This way is the one the host uses from now on.
    Chosen = 3,
    /// This side has ended the session.
    Bye = 4,
    /// This side holds the session at rest: nobody plays, and the friend has
    /// to ask before the host connects again. Said, like the next, only to an
    /// Omoio that has said it knows them (`Keeps` in words.rs).
    Rests = 5,
    /// The friend asks to come back into a session at rest.
    Again = 6,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Body {
    /// `sent` is when, in microseconds by the sender's own clock. `echo` is a
    /// number by chance that only the PC it is sent to gets to know, and in an
    /// answer it is the one from the packet that is answered. A clock's time
    /// won't do for that: whoever is asked at one address could work out what
    /// was sent to another, and say it with that other as the sender.
    Probe { what: What, sent: u64, echo: u64 },
    /// Packets since the last report, how much longer they took to come than
    /// they did then, in microseconds, and how fast they came.
    Report { received: u16, mended: u16, lost: u16, delay_us: i32, kbps: u32 },
    /// The WebRTC name and password of the side that sends it. `epoch` goes
    /// up each time the connection is made anew.
    Setup { epoch: u16, ufrag: String, pass: String },
}

/// A packet that is signed. Not `Debug`: a set-up holds a password.
#[derive(Clone, PartialEq, Eq)]
pub struct Signed {
    /// Who made it, so it can't be sent back at them.
    pub side: Side,
    /// Counts up across all of a side's signed packets. One that isn't higher
    /// than the last is an old packet sent again.
    pub counter: u64,
    pub body: Body,
}

const SIGNATURE: usize = 16;

/// The key both sides sign with: HMAC-SHA256, keyed by the invite's secret,
/// of `omoio-path-1`, the host's fingerprint and the friend's.
pub fn key(secret: &[u8; 16], host: &Fingerprint, friend: &Fingerprint) -> [u8; 32] {
    let named = [b"omoio-path-1".as_slice(), &host.0, &friend.0].concat();
    super::signed(secret, &named).finalize().into_bytes().into()
}

/// Whether both parts can go in a set-up: of the right length and only of
/// the characters WebRTC allows, so they can stand in a session description
/// as they are.
pub fn fits(ufrag: &str, pass: &str) -> bool {
    let plain = |text: &str| text.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/'));
    UFRAG.contains(&ufrag.len()) && PASS.contains(&pass.len()) && plain(ufrag) && plain(pass)
}

/// `packet` signed. A set-up in it must be one that `fits`.
pub fn write(packet: &Signed, key: &[u8; 32]) -> Vec<u8> {
    let side = packet.side as u8;
    let counter = packet.counter.to_le_bytes();
    let mut out = Vec::with_capacity(160);
    match &packet.body {
        Body::Probe { what, sent, echo } => {
            out.extend([PROBE, *what as u8, side, 0]);
            out.extend(counter);
            out.extend(sent.to_le_bytes());
            out.extend(echo.to_le_bytes());
        }
        Body::Report { received, mended, lost, delay_us, kbps } => {
            out.extend([REPORT, side, 0, 0]);
            out.extend(counter);
            for count in [received, mended, lost] {
                out.extend(count.to_le_bytes());
            }
            out.extend(delay_us.to_le_bytes());
            out.extend(kbps.to_le_bytes());
        }
        Body::Setup { epoch, ufrag, pass } => {
            out.extend([SETUP, side]);
            out.extend(epoch.to_le_bytes());
            out.extend(counter);
            for text in [ufrag, pass] {
                out.push(text.len() as u8);
                out.extend(text.as_bytes());
            }
        }
    }
    let signature = super::signed(key, &out).finalize().into_bytes();
    out.extend(signature.iter().take(SIGNATURE));
    out
}

/// `packet` read, when it is whole and `from` signed it. Whether its counter
/// has risen is for the caller, who knows the last one.
pub fn read(packet: &[u8], key: &[u8; 32], from: Side) -> Option<Signed> {
    let (body, signature) = packet.split_last_chunk::<SIGNATURE>()?;
    // The longest is a set-up, and hashing a longer one would be work a
    // stranger could ask for.
    if body.len() > 14 + UFRAG.end() + PASS.end() {
        return None;
    }
    super::signed(key, body).verify_truncated_left(signature).ok()?;
    let mut rest = Rest(body);
    let kind = rest.byte()?;
    let what = if kind == PROBE { Some(rest.byte()?) } else { None };
    if rest.byte()? != from as u8 {
        return None;
    }
    let epoch = if kind == PROBE { u16::from(rest.byte()?) } else { u16::from_le_bytes(rest.bytes()?) };
    if kind != SETUP && epoch != 0 {
        return None;
    }
    let counter = rest.long()?;
    let body = match kind {
        PROBE => {
            let what = match what? {
                1 => What::Ask,
                2 => What::Answer,
                3 => What::Chosen,
                4 => What::Bye,
                5 => What::Rests,
                6 => What::Again,
                _ => return None,
            };
            Body::Probe { what, sent: rest.long()?, echo: rest.long()? }
        }
        REPORT => {
            let [received, mended, lost] = [rest.bytes()?, rest.bytes()?, rest.bytes()?].map(u16::from_le_bytes);
            Body::Report { received, mended, lost, delay_us: i32::from_le_bytes(rest.bytes()?), kbps: u32::from_le_bytes(rest.bytes()?) }
        }
        SETUP => {
            let (ufrag, pass) = (rest.text()?, rest.text()?);
            if !fits(&ufrag, &pass) {
                return None;
            }
            Body::Setup { epoch, ufrag, pass }
        }
        _ => return None,
    };
    rest.0.is_empty().then_some(Signed { side: from, counter, body })
}

struct Rest<'a>(&'a [u8]);

impl Rest<'_> {
    fn bytes<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (bytes, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*bytes)
    }

    fn byte(&mut self) -> Option<u8> {
        self.bytes::<1>().map(|[byte]| byte)
    }

    fn long(&mut self) -> Option<u64> {
        self.bytes().map(u64::from_le_bytes)
    }

    fn text(&mut self) -> Option<String> {
        let length = usize::from(self.byte()?);
        let (text, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        std::str::from_utf8(text).ok().map(str::to_string)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::super::Chance;
    use super::*;

    /// Signed with the right key, so the parts behind the signature are
    /// reached too: a friend's own Omoio could send these.
    #[test]
    fn no_packet_however_made_stops_the_reader() {
        let mut random = Chance(3);
        let key = [5; 32];
        for _ in 0..300_000 {
            let mut body: Vec<u8> = (0..random.next() % 140).map(|_| random.next() as u8).collect();
            if let Some(kind) = body.first_mut() {
                *kind = PROBE + (random.next() % 3) as u8;
            }
            let _ = read(&body, &key, Side::Host);
            let signature = super::super::signed(&key, &body).finalize().into_bytes();
            body.extend(&signature[..SIGNATURE]);
            for from in [Side::Host, Side::Friend] {
                if let Some(read) = read(&body, &key, from) {
                    assert!(write(&read, &key) == body, "read as something it isn't");
                }
            }
        }
    }

    #[test]
    fn a_set_up_that_could_write_into_a_session_description_is_refused() {
        let good = "abcdefghijklmnopqrstuvwx";
        assert!(fits("aB3+", good));
        for (ufrag, pass) in [("abc", good), ("ab\r\n", good), ("ab d", good), ("abcd", "short"), ("abcd", "abcdefghijklmnopqrstuv\n=")] {
            assert!(!fits(ufrag, pass), "{ufrag:?} {pass:?}");
            let packet = Signed { side: Side::Host, counter: 1, body: Body::Setup { epoch: 1, ufrag: ufrag.into(), pass: pass.into() } };
            assert!(read(&write(&packet, &[1; 32]), &[1; 32], Side::Host).is_none());
        }
    }
}
