//! What two Omoios send each other on the path between their PCs. The first
//! byte, 0xC0 to 0xC4, tells these from WebRTC's own packets and from an
//! address server's answers, none of which start that way.
//!
//! | Kind | Layout | Signed |
//! |---|---|---|
//! | C0 data | u8 0, u16 group, payload | no, WebRTC protects it |
//! | C1 repair | u8 count, u16 group, XOR of every (u16 length, payload) | no |
//! | C2 probe | u8 what, u8 side, u8 0, u64 counter, u64 sent, u64 echo | yes |
//! | C3 report | u8 side, u16 0, u64 counter, u16 received, u16 mended, u16 lost, i32 delay change | yes |
//! | C4 set-up | u8 side, u16 epoch, u64 counter, u8 length and ufrag, u8 length and password | yes |
//!
//! Numbers are little-endian. In the XOR a shorter payload counts as filled
//! up with zeros. A signature is the first 16 bytes of HMAC-SHA256 over
//! everything before it, and comes last. `vectors.json` has examples made by
//! a separate program.
//!
//! C0 and C1 are written and read by repair.rs. The three signed ones are
//! written and read here.

#![expect(unused_variables, reason = "the bodies marked todo")]

use super::code::Fingerprint;
use super::Side;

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
    /// It is, with the ask's `sent` in `echo`.
    Answer = 2,
    /// This way is the one the host uses from now on.
    Chosen = 3,
    /// This side has ended the session.
    Bye = 4,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Body {
    /// Times are in microseconds by the sender's own clock.
    Probe { what: What, sent: u64, echo: u64 },
    /// Packets since the last report, and how much longer they took to come
    /// than they did then, in microseconds.
    Report { received: u16, mended: u16, lost: u16, delay_us: i32 },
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

/// The key both sides sign with: HMAC-SHA256, keyed by the invite's secret,
/// of `omoio-path-1`, the host's fingerprint and the friend's.
pub fn key(secret: &[u8; 16], host: &Fingerprint, friend: &Fingerprint) -> [u8; 32] {
    todo!()
}

pub fn write(packet: &Signed, key: &[u8; 32]) -> Vec<u8> {
    todo!()
}

/// `packet` read, when it is whole and `from` signed it. Whether its counter
/// has risen is for the caller, who knows the last one.
pub fn read(packet: &[u8], key: &[u8; 32], from: Side) -> Option<Signed> {
    todo!()
}
