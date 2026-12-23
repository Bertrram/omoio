//! How two PCs that share a short code (short.rs) find each other through a
//! server that must learn nothing: what goes over the wire, and each side's
//! steps. The requests themselves are in crate::coop::meeting.
//!
//! The code's five secret characters can be guessed, so they never encrypt
//! anything. They are the password of an OPAQUE key exchange (RFC 9807, the
//! crate `opaque-ke`): both sides end with the same strong key if they have
//! the same secret, and whoever sits between them, the server too, gets one
//! guess at each side and no way to try more on its own. OPAQUE is made for
//! a client and a server. Here the friend is the client, and the host is the
//! server, registering the secret with itself.
//!
//! Each step takes the one before it by value, which in Rust uses it up: the
//! compiler refuses code that answers a second guess at the same code.
//!
//! Every message is `OM`, version 1, a kind, then fields of fixed sizes,
//! little-endian. meet/vectors.json has examples of all of them, made by a
//! separate program.
//!
//! None of the types with something in them is `Debug`: keys, names and
//! codes must never reach a log.

use super::code::Name;
use super::short::{Short, ROOMS};
use aws_lc_rs::{aead, hkdf};
use opaque_ke::{
    ksf, CipherSuite, ClientLogin, ClientLoginFinishParameters, ClientRegistration, ClientRegistrationFinishParameters,
    CredentialFinalization, CredentialRequest, CredentialResponse, Identifiers, Ristretto255, ServerLogin,
    ServerLoginParameters, ServerRegistration, ServerSetup, TripleDh,
};
use rand::rngs::OsRng;

const MARK: [u8; 2] = *b"OM";
const VERSION: u8 = 1;

/// What the exchange is for, so that nothing from another use, version or
/// room fits it.
const CONTEXT: &[u8] = b"omoio-meet-1";
const CREDENTIAL: &[u8] = b"omoio-meet";

/// The first message from the friend, the host's answer, and the proof that
/// the friend's secret was the same.
pub type Ke1 = [u8; 96];
pub type Ke2 = [u8; 320];
const KE3: usize = 64;
/// The proof and the friend's locked name.
pub type Prove = [u8; KE3 + HELLO];
/// A locked invite or reply.
pub type Locked = [u8; 448];

/// A locked name.
const HELLO: usize = 80;
/// What ChaCha20-Poly1305 adds to what it locks.
const TAG: usize = 16;

/// Drawn for each code a PC makes or joins. The server knows a PC by it.
pub type Ticket = [u8; 16];

/// This step can't go on: the other side's secret was another one, or what
/// came was changed on the way. The two look the same, as they should.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failed;

// The wire

pub enum Request<'a> {
    Open,
    /// How many messages from the other side this PC has.
    Wait(u8),
    Join { room: u16, ke1: &'a Ke1 },
    Answer(&'a Ke2),
    Prove(&'a Prove),
    Invite(&'a Locked),
    Reply(&'a Locked),
    End(End),
}

/// Why this PC ends it.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum End {
    Finished = 0,
    WrongCode = 2,
    NotLetIn = 3,
    Left = 4,
}

impl Request<'_> {
    pub fn write(&self, ticket: &Ticket) -> Vec<u8> {
        let (kind, fields): (u8, &[&[u8]]) = match self {
            Request::Open => (1, &[]),
            Request::Wait(have) => (2, &[&[*have]]),
            Request::Join { room, ke1 } => (3, &[&room.to_le_bytes(), *ke1]),
            Request::Answer(ke2) => (4, &[*ke2]),
            Request::Prove(prove) => (5, &[*prove]),
            Request::Invite(locked) => (INVITE, &[*locked]),
            Request::Reply(locked) => (REPLY, &[*locked]),
            Request::End(why) => (8, &[&[*why as u8]]),
        };
        [MARK.as_slice(), &[VERSION, kind], ticket].into_iter().chain(fields.iter().copied()).flatten().copied().collect()
    }
}

pub enum Answer {
    /// The room of the code this PC asked for.
    Room(u16),
    Nothing,
    Asked(Ke1),
    Answered(Ke2),
    Proved(Prove),
    Invited(Locked),
    Replied(Locked),
    Taken,
    Ended(Ended),
}

/// Why the server says it is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    NoSuchCode,
    WrongCode,
    NotLetIn,
    OtherLeft,
    TimeRanOut,
    TooManyTries,
    Full,
    SwitchedOff,
    TooOld,
    OtherVersions,
    /// It didn't understand this PC, or gave a reason this Omoio doesn't know.
    NotUnderstood,
}

/// The longest answer there is.
pub const LONGEST_ANSWER: usize = 4 + 448;

/// What the server said, or nothing for bytes that aren't exactly one of its
/// answers.
pub fn read_answer(bytes: &[u8]) -> Option<Answer> {
    let (head, fields) = bytes.split_first_chunk::<4>()?;
    let [a, b, version, kind] = *head;
    if [a, b] != MARK {
        return None;
    }
    // This one is the same in every version, so that an Omoio can always be
    // told it is too old.
    if kind == 0x89 {
        let [why] = *fields else { return None };
        return Some(Answer::Ended(match why {
            1 => Ended::NoSuchCode,
            2 => Ended::WrongCode,
            3 => Ended::NotLetIn,
            4 => Ended::OtherLeft,
            5 => Ended::TimeRanOut,
            6 => Ended::TooManyTries,
            7 => Ended::Full,
            8 => Ended::SwitchedOff,
            9 => Ended::TooOld,
            10 => Ended::OtherVersions,
            _ => Ended::NotUnderstood,
        }));
    }
    if version != VERSION {
        return None;
    }
    // Turning a slice into an array only works at exactly its length.
    Some(match kind {
        0x81 => Answer::Room(u16::from_le_bytes(fields.try_into().ok()?)).in_range()?,
        0x82 if fields.is_empty() => Answer::Nothing,
        0x83 => Answer::Asked(fields.try_into().ok()?),
        0x84 => Answer::Answered(fields.try_into().ok()?),
        0x85 => Answer::Proved(fields.try_into().ok()?),
        0x86 => Answer::Invited(fields.try_into().ok()?),
        0x87 => Answer::Replied(fields.try_into().ok()?),
        0x88 if fields.is_empty() => Answer::Taken,
        _ => return None,
    })
}

impl Answer {
    fn in_range(self) -> Option<Answer> {
        match self {
            Answer::Room(room) if room > ROOMS => None,
            other => Some(other),
        }
    }
}

// The key exchange

struct Suite;

impl CipherSuite for Suite {
    type OprfCs = Ristretto255;
    type KeyExchange = TripleDh<Ristretto255, sha2_opaque::Sha512>;
    // A slow hash is for passwords kept in a database. This one is used once
    // and never written down.
    type Ksf = ksf::Identity;
}

fn identifiers() -> Identifiers<'static> {
    Identifiers { client: Some(b"friend"), server: Some(b"host") }
}

fn context(room: u16) -> Vec<u8> {
    [CONTEXT, &room.to_le_bytes()].concat()
}

/// The host's PC with a code shown.
pub struct Host {
    room: u16,
    setup: ServerSetup<Suite>,
    file: ServerRegistration<Suite>,
}

/// The host's PC once it has answered someone, whoever that is.
pub struct Answered {
    room: u16,
    login: ServerLogin<Suite>,
}

/// The host's PC once the friend has proved to have the code.
pub struct Asked(Locks);

/// The host's PC once it has let the friend in.
pub struct Invited(Locks);

impl Host {
    pub fn new(code: &Short) -> Result<Host, Failed> {
        let setup = ServerSetup::<Suite>::new(&mut OsRng);
        let secret = code.secret();
        let asked = ClientRegistration::<Suite>::start(&mut OsRng, secret).map_err(|_| Failed)?;
        let answered = ServerRegistration::<Suite>::start(&setup, asked.message, CREDENTIAL).map_err(|_| Failed)?;
        let parameters = ClientRegistrationFinishParameters::new(identifiers(), None);
        let done = asked.state.finish(&mut OsRng, secret, answered.message, parameters).map_err(|_| Failed)?;
        Ok(Host { room: code.room, setup, file: ServerRegistration::finish(done.message) })
    }

    /// Answers whoever joined. Whatever comes of it, the code is spent.
    pub fn answer(self, ke1: &Ke1) -> Result<(Answered, Ke2), Failed> {
        let Host { room, setup, file } = self;
        let ke1 = CredentialRequest::deserialize(ke1).map_err(|_| Failed)?;
        let context = context(room);
        let parameters = ServerLoginParameters { context: Some(&context), identifiers: identifiers() };
        let started = ServerLogin::start(&mut OsRng, &setup, Some(file), ke1, CREDENTIAL, parameters).map_err(|_| Failed)?;
        let ke2 = started.message.serialize().as_slice().try_into().map_err(|_| Failed)?;
        Ok((Answered { room, login: started.state }, ke2))
    }
}

impl Answered {
    /// The friend's name, once what came proves they have the code.
    pub fn name(self, proved: &Prove) -> Result<(Asked, Name), Failed> {
        let (ke3, hello) = proved.split_first_chunk::<KE3>().ok_or(Failed)?;
        let ke3 = CredentialFinalization::deserialize(ke3).map_err(|_| Failed)?;
        let context = context(self.room);
        let parameters = ServerLoginParameters { context: Some(&context), identifiers: identifiers() };
        let session = self.login.finish(ke3, parameters).map_err(|_| Failed)?.session_key;
        let locks = Locks::new(&session, self.room);
        let name = read_name(&locks.open(Message::Hello, hello)?)?;
        Ok((Asked(locks), name))
    }
}

impl Asked {
    /// Locks the invite, now that the player has let the friend in.
    pub fn let_in(self, invite: &str) -> Result<(Invited, Locked), Failed> {
        let locked = self.0.lock_text(Message::Invite, invite)?;
        Ok((Invited(self.0), locked))
    }
}

impl Invited {
    pub fn reply(self, locked: &Locked) -> Result<String, Failed> {
        self.0.open_text(Message::Reply, locked)
    }
}

/// The friend's PC with a code typed in.
pub struct Friend {
    code: Short,
    login: ClientLogin<Suite>,
}

/// The friend's PC once the host has proved to have the same code.
pub struct Proved(Locks);

/// The friend's PC with the invite.
pub struct Replying(Locks);

impl Friend {
    pub fn new(code: &Short) -> Result<(Friend, Ke1), Failed> {
        let started = ClientLogin::<Suite>::start(&mut OsRng, code.secret()).map_err(|_| Failed)?;
        let ke1 = started.message.serialize().as_slice().try_into().map_err(|_| Failed)?;
        Ok((Friend { code: code.clone(), login: started.state }, ke1))
    }

    /// Proves this PC has the code, with the player's name for the host to
    /// see. Fails when whoever answered doesn't have it.
    pub fn prove(self, ke2: &Ke2, name: &Name) -> Result<(Proved, Prove), Failed> {
        let ke2 = CredentialResponse::deserialize(ke2).map_err(|_| Failed)?;
        let context = context(self.code.room);
        let parameters = ClientLoginFinishParameters::new(Some(&context), identifiers(), None);
        let done = self.login.finish(&mut OsRng, self.code.secret(), ke2, parameters).map_err(|_| Failed)?;
        let locks = Locks::new(&done.session_key, self.code.room);
        let hello = locks.lock(Message::Hello, &write_name(name)?)?;
        let proved = [done.message.serialize().as_slice(), &hello].concat();
        Ok((Proved(locks), proved.try_into().map_err(|_| Failed)?))
    }
}

impl Proved {
    pub fn invite(self, locked: &Locked) -> Result<(Replying, String), Failed> {
        let invite = self.0.open_text(Message::Invite, locked)?;
        Ok((Replying(self.0), invite))
    }
}

impl Replying {
    pub fn reply(self, reply: &str) -> Result<Locked, Failed> {
        self.0.lock_text(Message::Reply, reply)
    }
}

// The locked messages

const INVITE: u8 = 6;
const REPLY: u8 = 7;

#[derive(Clone, Copy)]
enum Message {
    Hello,
    Invite,
    Reply,
}

impl Message {
    /// The request that carries it.
    fn kind(self) -> u8 {
        match self {
            Message::Hello => 5,
            Message::Invite => INVITE,
            Message::Reply => REPLY,
        }
    }

    fn info(self) -> &'static [u8] {
        match self {
            Message::Hello => b"omoio-meet-1 hello",
            Message::Invite => b"omoio-meet-1 invite",
            Message::Reply => b"omoio-meet-1 reply",
        }
    }
}

/// The keys both PCs work out from the one they agreed on, one for each of
/// the three messages.
struct Locks {
    from: hkdf::Prk,
    room: u16,
}

impl Locks {
    fn new(session: &[u8], room: u16) -> Locks {
        Locks { from: hkdf::Salt::new(hkdf::HKDF_SHA512, &[]).extract(session), room }
    }

    fn key(&self, message: Message) -> Result<aead::LessSafeKey, Failed> {
        let info = [message.info()];
        let key = self.from.expand(&info, &aead::CHACHA20_POLY1305).map_err(|_| Failed)?;
        Ok(aead::LessSafeKey::new(aead::UnboundKey::from(key)))
    }

    /// Goes with the message without being in it, so one from another room
    /// or in another's place doesn't open.
    fn beside(&self, message: Message) -> aead::Aad<[u8; 6]> {
        let [mark, also] = MARK;
        let [low, high] = self.room.to_le_bytes();
        aead::Aad::from([mark, also, VERSION, message.kind(), low, high])
    }

    /// Each key locks one message only, so the nonce never has to change.
    fn nonce() -> aead::Nonce {
        aead::Nonce::assume_unique_for_key([0; 12])
    }

    fn lock(&self, message: Message, inside: &[u8]) -> Result<Vec<u8>, Failed> {
        let mut bytes = inside.to_vec();
        self.key(message)?.seal_in_place_append_tag(Self::nonce(), self.beside(message), &mut bytes).map_err(|_| Failed)?;
        Ok(bytes)
    }

    fn open(&self, message: Message, locked: &[u8]) -> Result<Vec<u8>, Failed> {
        let mut bytes = locked.to_vec();
        let length = self.key(message)?.open_in_place(Self::nonce(), self.beside(message), &mut bytes).map_err(|_| Failed)?.len();
        bytes.truncate(length);
        Ok(bytes)
    }

    /// The text with its length before it, and zeros up to one size, so the
    /// server can't tell a long one from a short one.
    fn lock_text(&self, message: Message, text: &str) -> Result<Locked, Failed> {
        let length = u16::try_from(text.len()).map_err(|_| Failed)?;
        let inside: [u8; TEXT] = padded(&length.to_le_bytes(), text)?;
        self.lock(message, &inside)?.try_into().map_err(|_| Failed)
    }

    fn open_text(&self, message: Message, locked: &Locked) -> Result<String, Failed> {
        let inside = self.open(message, locked)?;
        let (length, rest) = inside.split_first_chunk::<2>().ok_or(Failed)?;
        unpadded(usize::from(u16::from_le_bytes(*length)), rest).map(str::to_string)
    }
}

const TEXT: usize = 448 - TAG;
const NAME: usize = HELLO - TAG;

fn write_name(name: &Name) -> Result<[u8; NAME], Failed> {
    let name = name.as_str();
    padded(&[u8::try_from(name.len()).map_err(|_| Failed)?], name)
}

fn read_name(inside: &[u8]) -> Result<Name, Failed> {
    let (length, rest) = inside.split_first().ok_or(Failed)?;
    if !(1..=Name::BYTES).contains(&usize::from(*length)) {
        return Err(Failed);
    }
    unpadded(usize::from(*length), rest).map(Name::clean)
}

fn padded<const N: usize>(length: &[u8], text: &str) -> Result<[u8; N], Failed> {
    if length.len() + text.len() > N {
        return Err(Failed);
    }
    let mut inside = [0; N];
    inside.iter_mut().zip(length.iter().chain(text.as_bytes())).for_each(|(to, from)| *to = *from);
    Ok(inside)
}

/// The first `length` bytes of `rest`, when they are text with only zeros
/// after them.
fn unpadded(length: usize, rest: &[u8]) -> Result<&str, Failed> {
    let (text, zeros) = rest.split_at_checked(length).ok_or(Failed)?;
    if zeros.iter().any(|byte| *byte != 0) {
        return Err(Failed);
    }
    std::str::from_utf8(text).map_err(|_| Failed)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests;
