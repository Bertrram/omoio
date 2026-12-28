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

use super::shown;
use crate::core::console::Console;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use std::net::{IpAddr, SocketAddr};

const INVITE: u8 = 1;
const REPLY: u8 = 2;
const VERSION: u8 = 1;

/// How many codes in one pasted text are looked at. A copied chat may hold
/// the invite and the reply to it.
const TRIED: usize = 8;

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
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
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
        let clean = shown(name, Self::CHARACTERS, Self::BYTES);
        Name(if clean.is_empty() { "Friend".to_string() } else { clean })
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

/// A new invite's secret, from Windows' own generator.
pub fn secret() -> Result<[u8; 16], String> {
    let mut secret = [0; 16];
    getrandom::fill(&mut secret).map_err(|_| format!("{} couldn't make a random number.", if cfg!(windows) { "Windows" } else { "Linux" }))?;
    Ok(secret)
}

pub fn write_invite(invite: &Invite) -> String {
    let mut body = vec![VERSION, INVITE, invite.place as u8, invite.router as u8];
    body.extend(invite.secret);
    body.extend(invite.key.0);
    body.push(console_number(invite.console));
    put_text(&mut body, &shown(&invite.title, TITLE, TITLE));
    put_text(&mut body, invite.name.as_str());
    put_addresses(&mut body, &invite.at);
    seal(body)
}

/// The invite anywhere in `pasted`, with its title and name cleaned.
pub fn read_invite(pasted: &str) -> Result<Invite, Unreadable> {
    find(pasted, |code| {
        let body = open(code, INVITE)?;
        let mut rest = Rest(&body);
        let place = match rest.byte()? {
            1 => Place::Home,
            2 => Place::Elsewhere,
            _ => return Err(Unreadable::Broken),
        };
        let router = rest.router()?;
        let secret = rest.bytes()?;
        let key = Fingerprint(rest.bytes()?);
        let console = match rest.byte()? {
            1 => Console::Ps3,
            2 => Console::WiiU,
            3 => Console::Wii,
            4 => Console::GameCube,
            5 => Console::N3ds,
            _ => return Err(Unreadable::NewerOmoio),
        };
        let title = shown(rest.text(TITLE)?, TITLE, TITLE);
        let name = Name::clean(rest.text(Name::BYTES)?);
        let at = rest.addresses()?;
        rest.end()?;
        Ok(Invite { place, router, secret, key, console, title, name, at })
    })
}

pub fn write_reply(reply: &Reply, secret: &[u8; 16]) -> String {
    let mut body = vec![VERSION, REPLY, reply.router as u8];
    body.extend(invite_mark(secret));
    body.extend(reply.key.0);
    put_text(&mut body, reply.name.as_str());
    put_addresses(&mut body, &reply.at);
    let signature = signature(secret, &body).finalize().into_bytes();
    body.extend(signature.iter().take(SIGNATURE));
    seal(body)
}

/// The reply anywhere in `pasted`, to the invite that has `secret`, with its
/// name cleaned.
pub fn read_reply(pasted: &str, secret: &[u8; 16]) -> Result<Reply, Unreadable> {
    find(pasted, |code| {
        let body = open(code, REPLY)?;
        let mut rest = Rest(&body);
        let router = rest.router()?;
        if rest.bytes::<8>()? != invite_mark(secret) {
            return Err(Unreadable::WrongInvite);
        }
        let key = Fingerprint(rest.bytes()?);
        let name = Name::clean(rest.text(Name::BYTES)?);
        let at = rest.addresses();
        let (signed, theirs) = body.split_last_chunk::<SIGNATURE>().ok_or(Unreadable::Broken)?;
        // The two bytes `open` took off are signed too.
        let whole = [&[VERSION, REPLY], signed].concat();
        signature(secret, &whole).verify_truncated_left(theirs).map_err(|_| Unreadable::Broken)?;
        let at = at?;
        rest.bytes::<SIGNATURE>()?;
        rest.end()?;
        Ok(Reply { router, key, name, at })
    })
}

const SIGNATURE: usize = 16;

fn console_number(console: Console) -> u8 {
    match console {
        Console::Ps3 => 1,
        Console::WiiU => 2,
        Console::Wii => 3,
        Console::GameCube => 4,
        Console::N3ds => 5,
    }
}

/// Tells one invite from another without giving its secret away.
fn invite_mark(secret: &[u8; 16]) -> [u8; 8] {
    let mut mark = [0; 8];
    mark.iter_mut().zip(Sha256::digest(secret)).for_each(|(to, from)| *to = from);
    mark
}

fn signature(secret: &[u8; 16], body: &[u8]) -> Hmac<Sha256> {
    super::signed(secret, body)
}

/// Both texts are cut well under 256 bytes before they come here.
fn put_text(body: &mut Vec<u8>, text: &str) {
    body.push(text.len() as u8);
    body.extend(text.as_bytes());
}

fn put_addresses(body: &mut Vec<u8>, at: &[SocketAddr]) {
    body.push(at.len().min(ADDRESSES) as u8);
    for at in at.iter().take(ADDRESSES) {
        match at.ip() {
            IpAddr::V4(ip) => {
                body.push(4);
                body.extend(ip.octets());
            }
            IpAddr::V6(ip) => {
                body.push(6);
                body.extend(ip.octets());
            }
        }
        body.extend(at.port().to_le_bytes());
    }
}

fn crc32(body: &[u8]) -> [u8; 4] {
    let mut crc = flate2::Crc::new();
    crc.update(body);
    crc.sum().to_le_bytes()
}

fn seal(mut body: Vec<u8>) -> String {
    body.extend(crc32(&body));
    format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(body))
}

/// What `read` makes of the first code in `pasted` it can read, or what is
/// wrong with the first of the kind it wants.
fn find<T>(pasted: &str, read: impl Fn(&str) -> Result<T, Unreadable>) -> Result<T, Unreadable> {
    let mut wrong = None;
    for (at, start) in pasted.match_indices(PREFIX).take(TRIED) {
        let after = pasted.get(at + start.len()..).unwrap_or_default();
        let end = after.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).unwrap_or(after.len());
        match read(after.get(..end).unwrap_or_default()) {
            Ok(code) => return Ok(code),
            Err(why) => {
                if matches!(wrong, None | Some(Unreadable::OtherKind)) {
                    wrong = Some(why);
                }
            }
        }
    }
    Err(wrong.unwrap_or_else(|| another_form(pasted)))
}

/// Whether `pasted` has a code that starts as another Omoio's do.
fn another_form(pasted: &str) -> Unreadable {
    for (at, start) in pasted.match_indices("omoio").take(TRIED) {
        let after = pasted.get(at + start.len()..).unwrap_or_default();
        let digits = after.find(|c: char| !c.is_ascii_digit()).unwrap_or(after.len());
        if !(1..=4).contains(&digits) || !after.get(digits..).is_some_and(|rest| rest.starts_with('-')) {
            continue;
        }
        return match after.get(..digits).and_then(|number| number.parse::<u16>().ok()) {
            Some(0) => Unreadable::OlderOmoio,
            _ => Unreadable::NewerOmoio,
        };
    }
    Unreadable::NotACode
}

/// The body of `code` after its version and kind and before its checksum,
/// when it is whole and of the kind that belongs here.
fn open(code: &str, kind: u8) -> Result<Vec<u8>, Unreadable> {
    if code.len() + PREFIX.len() > LONGEST {
        return Err(Unreadable::Broken);
    }
    // The decoder refuses a last character with bits that mean nothing, so
    // there is one way to write each code.
    let whole = URL_SAFE_NO_PAD.decode(code).map_err(|_| Unreadable::Broken)?;
    let (body, check) = whole.split_last_chunk::<4>().ok_or(Unreadable::Broken)?;
    if crc32(body) != *check {
        return Err(Unreadable::Broken);
    }
    let ([version, this], body) = body.split_first_chunk::<2>().ok_or(Unreadable::Broken)?;
    match *version {
        0 => return Err(Unreadable::OlderOmoio),
        VERSION => {}
        _ => return Err(Unreadable::NewerOmoio),
    }
    if *this == kind {
        Ok(body.to_vec())
    } else if matches!(*this, INVITE | REPLY) {
        Err(Unreadable::OtherKind)
    } else {
        Err(Unreadable::Broken)
    }
}

/// What is left to read of a code's body.
struct Rest<'a>(&'a [u8]);

impl<'a> Rest<'a> {
    fn byte(&mut self) -> Result<u8, Unreadable> {
        self.bytes::<1>().map(|[byte]| byte)
    }

    fn bytes<const N: usize>(&mut self) -> Result<[u8; N], Unreadable> {
        let (bytes, rest) = self.0.split_first_chunk::<N>().ok_or(Unreadable::Broken)?;
        self.0 = rest;
        Ok(*bytes)
    }

    fn router(&mut self) -> Result<Router, Unreadable> {
        match self.byte()? {
            0 => Ok(Router::Unknown),
            1 => Ok(Router::Keeps),
            2 => Ok(Router::Changes),
            _ => Err(Unreadable::Broken),
        }
    }

    fn text(&mut self, longest: usize) -> Result<&'a str, Unreadable> {
        let length = usize::from(self.byte()?);
        let (text, rest) = self.0.split_at_checked(length).ok_or(Unreadable::Broken)?;
        self.0 = rest;
        std::str::from_utf8(text).ok().filter(|_| length <= longest).ok_or(Unreadable::Broken)
    }

    fn addresses(&mut self) -> Result<Vec<SocketAddr>, Unreadable> {
        let count = usize::from(self.byte()?);
        if count > ADDRESSES {
            return Err(Unreadable::Broken);
        }
        let mut at = Vec::with_capacity(count);
        for _ in 0..count {
            let ip: IpAddr = match self.byte()? {
                4 => self.bytes::<4>()?.into(),
                6 => self.bytes::<16>()?.into(),
                _ => return Err(Unreadable::Broken),
            };
            at.push(SocketAddr::new(ip, u16::from_le_bytes(self.bytes()?)));
        }
        if at.is_empty() { Err(Unreadable::NoAddress) } else { Ok(at) }
    }

    fn end(&self) -> Result<(), Unreadable> {
        if self.0.is_empty() { Ok(()) } else { Err(Unreadable::Broken) }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn invite() -> Invite {
        Invite {
            place: Place::Elsewhere,
            router: Router::Keeps,
            secret: [7; 16],
            key: Fingerprint([9; 32]),
            console: Console::WiiU,
            title: "Skylanders SWAP Force".to_string(),
            name: Name::clean("Bertram"),
            at: vec!["198.51.100.4:50000".parse().unwrap(), "[2001:db8::7]:50000".parse().unwrap()],
        }
    }

    fn reply() -> Reply {
        Reply { router: Router::Keeps, key: Fingerprint([3; 32]), name: Name::clean("Mia"), at: vec!["198.51.100.9:40000".parse().unwrap()] }
    }

    #[test]
    fn every_bit_of_a_code_matters() {
        for (code, invite) in [(write_invite(&invite()), true), (write_reply(&reply(), &[7; 16]), false)] {
            let body = URL_SAFE_NO_PAD.decode(code.strip_prefix(PREFIX).unwrap()).unwrap();
            for bit in 0..body.len() * 8 {
                let mut changed = body.clone();
                changed[bit / 8] ^= 1 << (bit % 8);
                let changed = format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(changed));
                let refused = if invite { read_invite(&changed).is_err() } else { read_reply(&changed, &[7; 16]).is_err() };
                assert!(refused, "bit {bit}, invite {invite}");
            }
            for at in PREFIX.len()..code.len() {
                let mut changed = code.clone().into_bytes();
                changed[at] = if changed[at] == b'A' { b'B' } else { b'A' };
                let changed = String::from_utf8(changed).unwrap();
                assert!(if invite { read_invite(&changed).is_err() } else { read_reply(&changed, &[7; 16]).is_err() }, "character {at}");
            }
        }
    }

    /// Someone who reads the chat but wasn't given the invite can't make a
    /// reply to it, even one with a checksum that fits.
    #[test]
    fn a_reply_changed_and_sealed_again_is_refused() {
        let code = write_reply(&reply(), &[7; 16]);
        let body = URL_SAFE_NO_PAD.decode(code.strip_prefix(PREFIX).unwrap()).unwrap();
        let body = &body[..body.len() - 4];
        for bit in 0..body.len() * 8 {
            let mut changed = body.to_vec();
            changed[bit / 8] ^= 1 << (bit % 8);
            assert!(read_reply(&seal(changed), &[7; 16]).is_err(), "bit {bit}");
        }
    }

    #[test]
    fn a_chat_with_both_codes_gives_the_one_that_is_wanted() {
        let chat = format!("Bertram: {}\r\nMia: {}", write_invite(&invite()), write_reply(&reply(), &[7; 16]));
        assert!(read_reply(&chat, &[7; 16]) == Ok(reply()));
        assert!(read_invite(&chat) == Ok(invite()));
    }

    #[test]
    fn a_text_of_any_size_or_bytes_is_answered() {
        assert_eq!(read_invite(&format!("{PREFIX}{}", "A".repeat(5_000_000))).err(), Some(Unreadable::Broken));
        assert_eq!(read_invite(&PREFIX.repeat(100_000)).err(), Some(Unreadable::Broken));
        assert_eq!(read_invite("omoio99999-abc omoio-abc omoio7").err(), Some(Unreadable::NotACode));
        let mut random = super::super::Chance(1);
        for _ in 0..200_000 {
            let mut body: Vec<u8> = (0..random.next() % 200).map(|_| random.next() as u8).collect();
            if body.len() > 2 {
                body[0] = 1;
                body[1] = 1 + (random.next() % 2) as u8;
            }
            let _ = read_invite(&seal(body.clone()));
            let _ = read_reply(&seal(body), &[7; 16]);
        }
    }

    #[test]
    fn no_two_secrets_are_alike() {
        let made: std::collections::HashSet<_> = (0..10_000).map(|_| secret().unwrap()).collect();
        assert_eq!(made.len(), 10_000);
    }

    #[test]
    fn a_title_is_cut_between_two_characters_and_loses_what_cant_be_seen() {
        let long = Invite { title: format!("\u{202e}{}", "ø".repeat(30)), ..invite() };
        assert_eq!(read_invite(&write_invite(&long)).map(|read| read.title).ok(), Some("ø".repeat(20)));
    }
}
