//! The two codes that set up a session: the host's invite and the friend's
//! reply, each pasted into a chat.
//!
//! `omoio1-` and base64url without padding. Every number is little-endian, an
//! address's own bytes are in the order it is written, and nothing may follow
//! the last field.
//!
//! | Invite | Bytes |
//! |---|---|
//! | version 1, kind 1 | 2 |
//! | place, router | 2 |
//! | secret | 16 |
//! | host's fingerprint | 32 |
//! | console, title's length, title | 2 + n |
//! | name's length, name | 1 + n |
//! | how many addresses, then each | 1 + 7 or 19 each |
//! | CRC-32 of all before | 4 |
//!
//! | Reply | Bytes |
//! |---|---|
//! | version 1, kind 2 | 2 |
//! | router | 1 |
//! | SHA-256 of the secret, its first 8 | 8 |
//! | friend's fingerprint | 32 |
//! | name's length, name | 1 + n |
//! | how many addresses, then each | 1 + 7 or 19 each |
//! | HMAC-SHA256 of all before, keyed by the secret, its first 16 | 16 |
//! | CRC-32 of all before | 4 |
//!
//! An address is 4 or 6, its 4 or 16 bytes, and its port. A place is 1 for
//! home and 2 for elsewhere. A router is 0 unknown, 1 keeps, 2 changes. A
//! console is 1 PS3, 2 Wii U, 3 Wii, 4 GameCube, and a number this Omoio
//! doesn't know means the code is from a newer one. `vectors.json` has
//! examples made by a separate program.
//!
//! None of these types is `Debug`: they hold the secret, names and internet
//! addresses, which must never reach a log.

#![expect(unused_variables, reason = "the bodies marked todo")]

use crate::core::console::Console;
use std::net::SocketAddr;

/// What a code starts with. The 1 is the version of the form it is written
/// in, so a later form can be told from a broken code.
pub const PREFIX: &str = "omoio1-";

/// The longest code that is looked at. The longest that is ever written is
/// 407 characters.
pub const LONGEST: usize = 2048;

/// How many addresses a code holds at most.
pub const ADDRESSES: usize = 8;

/// The longest title in an invite, in bytes. A longer one is cut between two
/// characters.
pub const TITLE: usize = 40;

/// Where the two play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Place {
    /// Both on this home's own network.
    Home = 1,
    Elsewhere = 2,
}

/// What this PC's router does with the port Omoio sends from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Router {
    /// Nothing answered that could tell.
    Unknown = 0,
    /// One outside port whoever is written to, so the other PC can reach it.
    Keeps = 1,
    /// Another outside port for everyone written to.
    Changes = 2,
}

/// The SHA-256 of a PC's DTLS certificate, which WebRTC checks the other end
/// of the connection by.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Fingerprint(pub [u8; 32]);

/// A player's name as it may be shown: 24 characters and 48 bytes at most,
/// none of them control characters, ones that turn the writing round, or
/// ones that can't be seen.
#[derive(Clone, PartialEq, Eq)]
pub struct Name(String);

impl Name {
    /// The most characters and bytes a name has.
    pub const CHARACTERS: usize = 24;
    pub const BYTES: usize = 48;

    /// What is left of `name` once everything a name can't have is out. A
    /// name with nothing left is "Friend".
    pub fn clean(name: &str) -> Name {
        todo!()
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Invite {
    pub place: Place,
    pub router: Router,
    pub secret: [u8; 16],
    pub key: Fingerprint,
    pub console: Console,
    pub title: String,
    pub name: Name,
    pub at: Vec<SocketAddr>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Reply {
    pub router: Router,
    pub key: Fingerprint,
    pub name: Name,
    pub at: Vec<SocketAddr>,
}

/// Why a pasted text can't be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unreadable {
    /// There is no code in it.
    NotACode,
    /// An invite where a reply belongs, or a reply where an invite does.
    OtherKind,
    /// Part of the code is missing or changed.
    Broken,
    NewerOmoio,
    OlderOmoio,
    /// A reply to another invite.
    WrongInvite,
    /// Nowhere to reach the other PC.
    NoAddress,
}

pub fn write_invite(invite: &Invite) -> String {
    todo!()
}

/// The invite anywhere in `pasted`, with its name cleaned.
pub fn read_invite(pasted: &str) -> Result<Invite, Unreadable> {
    todo!()
}

pub fn write_reply(reply: &Reply, secret: &[u8; 16]) -> String {
    todo!()
}

/// The reply anywhere in `pasted`, to the invite that has `secret`, with its
/// name cleaned.
pub fn read_reply(pasted: &str, secret: &[u8; 16]) -> Result<Reply, Unreadable> {
    todo!()
}
