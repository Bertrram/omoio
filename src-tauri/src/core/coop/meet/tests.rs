//! The library against the standard's own test vectors, the wire and the
//! locked messages against what a separate program made, and both sides
//! against everything that has been changed on the way.
//!
//! Where the doc comment of a test says which change to the code has to make
//! it fail, that change was made once and the test seen to fail.

use super::super::Chance;
use super::*;
use crate::core::coop::short::Mistyped;
use rand::{CryptoRng, RngCore};
use serde_json::Value;

type Registering = ClientRegistration<Suite>;

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn shared() -> Value {
    json(include_str!("../../../../../meet/vectors.json"))
}

fn list<'a>(from: &'a Value, name: &str) -> &'a [Value] {
    let list = from[name].as_array().unwrap();
    assert!(!list.is_empty(), "{name}");
    list
}

fn text<'a>(from: &'a Value, name: &str) -> &'a str {
    from[name].as_str().unwrap_or_else(|| panic!("no {name}"))
}

fn bytes(from: &Value, name: &str) -> Vec<u8> {
    let hex = text(from, name);
    assert!(hex.len().is_multiple_of(2));
    (0..hex.len()).step_by(2).map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap()).collect()
}

fn exactly<const N: usize>(from: &[u8]) -> [u8; N] {
    from.try_into().unwrap()
}

/// Gives the library the numbers the standard's vectors were made with.
struct Fed(Vec<u8>, usize);

impl Fed {
    fn new(parts: &[&[u8]]) -> Fed {
        Fed(parts.concat(), 0)
    }

    fn used(&self) -> bool {
        self.1 == self.0.len()
    }
}

impl RngCore for Fed {
    fn next_u32(&mut self) -> u32 {
        panic!("only bytes are asked for")
    }

    fn next_u64(&mut self) -> u64 {
        panic!("only bytes are asked for")
    }

    fn fill_bytes(&mut self, to: &mut [u8]) {
        to.copy_from_slice(&self.0[self.1..self.1 + to.len()]);
        self.1 += to.len();
    }

    fn try_fill_bytes(&mut self, to: &mut [u8]) -> Result<(), rand::Error> {
        self.fill_bytes(to);
        Ok(())
    }
}

impl CryptoRng for Fed {}

/// RFC 9807, C.1.1 and C.1.2, every message of both sides from the first,
/// through the library's public functions with the suite Omoio uses. C.1.2
/// is the one with names for the two sides, which Omoio has too.
/// Fails when the suite is another one.
#[test]
fn the_library_makes_what_the_standard_says() {
    let vectors = json(include_str!("rfc9807.json"));
    for name in ["C.1.1", "C.1.2"] {
        let v = |field: &str| bytes(&vectors[name], field);
        let has = |field: &str| vectors[name].get(field).map(|_| v(field));
        let (client, server) = (has("client_identity"), has("server_identity"));
        let who = Identifiers { client: client.as_deref(), server: server.as_deref() };
        let (password, credential, context) = (v("password"), v("credential_identifier"), v("Context"));
        let setup = [v("oprf_seed"), v("server_private_key"), v("server_public_key")].concat();
        let setup = ServerSetup::<Suite>::deserialize(&setup).unwrap();
        // A number between 0 and the order is itself when it is read as 64 bytes.
        let zeros = [0; 32];

        let asked = Registering::start(&mut Fed::new(&[&v("blind_registration"), &zeros]), &password).unwrap();
        assert_eq!(asked.message.serialize().to_vec(), v("registration_request"), "{name}");
        let answered = ServerRegistration::<Suite>::start(&setup, asked.message, &credential).unwrap();
        assert_eq!(answered.message.serialize().to_vec(), v("registration_response"), "{name}");
        let parameters = ClientRegistrationFinishParameters::new(who, None);
        let done = asked.state.finish(&mut Fed::new(&[&v("envelope_nonce")]), &password, answered.message, parameters).unwrap();
        assert_eq!(done.message.serialize().to_vec(), v("registration_upload"), "{name}");
        assert_eq!(done.export_key.to_vec(), v("export_key"), "{name}");
        let file = ServerRegistration::finish(done.message);

        let mut fed = Fed::new(&[&v("blind_login"), &zeros, &v("client_keyshare_seed"), &v("client_nonce")]);
        let friend = ClientLogin::<Suite>::start(&mut fed, &password).unwrap();
        assert!(fed.used());
        assert_eq!(friend.message.serialize().to_vec(), v("KE1"), "{name}");
        let parameters = || ServerLoginParameters { context: Some(&context), identifiers: who };
        // It draws a mask for somebody it has no file of first, and drops it.
        let mut fed = Fed::new(&[&[0; 64], &v("masking_nonce"), &v("server_keyshare_seed"), &v("server_nonce")]);
        let host = ServerLogin::start(&mut fed, &setup, Some(file), friend.message, &credential, parameters()).unwrap();
        assert!(fed.used());
        assert_eq!(host.message.serialize().to_vec(), v("KE2"), "{name}");
        let parameters_friend = ClientLoginFinishParameters::new(Some(&context), who, None);
        let friend = friend.state.finish(&mut OsRng, &password, host.message, parameters_friend).unwrap();
        assert_eq!(friend.message.serialize().to_vec(), v("KE3"), "{name}");
        assert_eq!(friend.session_key.to_vec(), v("session_key"), "{name}");
        assert_eq!(friend.export_key.to_vec(), v("export_key"), "{name}");
        let host = host.state.finish(friend.message, parameters()).unwrap();
        assert_eq!(host.session_key.to_vec(), v("session_key"), "{name}");
    }
}

/// Fails when a field is moved, or its bytes put in the other order.
#[test]
fn requests_are_the_bytes_the_server_reads() {
    let all = shared();
    let ticket = exactly(&bytes(&all, "ticket"));
    let requests: Vec<(Vec<u8>, usize)> = list(&all, "requests")
        .iter()
        .map(|request| (bytes(request, "hex"), request["size"].as_u64().unwrap() as usize))
        .collect();
    let field = |at: usize, from: usize| requests[at].0[from..].to_vec();
    let written = [
        Request::Open.write(&ticket),
        Request::Wait(0).write(&ticket),
        Request::Wait(1).write(&ticket),
        Request::Wait(2).write(&ticket),
        Request::Join { room: all["room"].as_u64().unwrap() as u16, ke1: &exactly(&field(4, 22)) }.write(&ticket),
        Request::Answer(&exactly(&field(5, 20))).write(&ticket),
        Request::Prove(&exactly(&field(6, 20))).write(&ticket),
        Request::Invite(&exactly(&field(7, 20))).write(&ticket),
        Request::Reply(&exactly(&field(8, 20))).write(&ticket),
        Request::End(End::Finished).write(&ticket),
        Request::End(End::WrongCode).write(&ticket),
        Request::End(End::NotLetIn).write(&ticket),
        Request::End(End::Left).write(&ticket),
    ];
    assert_eq!(written.len(), requests.len());
    for (written, (bytes, size)) in written.iter().zip(&requests) {
        assert_eq!(written, bytes);
        assert_eq!(written.len(), *size);
    }
}

/// Fails when a size isn't checked.
#[test]
fn answers_are_read_at_their_size_only() {
    let all = shared();
    let mut kinds = Vec::new();
    for answer in list(&all, "answers") {
        let bytes = bytes(answer, "hex");
        let fields = bytes[4..].to_vec();
        kinds.push(bytes[3]);
        let same = match read_answer(&bytes).unwrap_or_else(|| panic!("{}", answer["name"])) {
            Answer::Room(room) => bytes[3] == 0x81 && u64::from(room) == all["room"].as_u64().unwrap(),
            Answer::Nothing => bytes[3] == 0x82,
            Answer::Asked(ke1) => bytes[3] == 0x83 && ke1[..] == fields,
            Answer::Answered(ke2) => bytes[3] == 0x84 && ke2[..] == fields,
            Answer::Proved(proved) => bytes[3] == 0x85 && proved[..] == fields,
            Answer::Invited(locked) => bytes[3] == 0x86 && locked[..] == fields,
            Answer::Replied(locked) => bytes[3] == 0x87 && locked[..] == fields,
            Answer::Taken => bytes[3] == 0x88,
            Answer::Ended(why) => {
                bytes[3] == 0x89
                    && why
                        == [
                            Ended::NoSuchCode,
                            Ended::WrongCode,
                            Ended::NotLetIn,
                            Ended::OtherLeft,
                            Ended::TimeRanOut,
                            Ended::TooManyTries,
                            Ended::Full,
                            Ended::SwitchedOff,
                            Ended::TooOld,
                            Ended::OtherVersions,
                            Ended::NotUnderstood,
                        ][usize::from(bytes[4]) - 1]
            }
        };
        assert!(same, "{}", answer["name"]);
    }
    assert_eq!(kinds.iter().collect::<std::collections::HashSet<_>>().len(), 9);
    for refused in list(&all, "refused_answers") {
        assert!(read_answer(&bytes(refused, "hex")).is_none(), "{}", refused["name"]);
    }
    for ended in list(&all, "ended_in_other_versions") {
        let expected = if ended["why"] == 9 { Ended::TooOld } else { Ended::OtherVersions };
        assert!(matches!(read_answer(&bytes(ended, "hex")), Some(Answer::Ended(why)) if why == expected));
    }
    // Any other answer in another version isn't guessed at, and there are
    // only 32,768 rooms.
    assert!(read_answer(&[0x4f, 0x4d, 2, 0x82]).is_none());
    assert!(read_answer(&[0x4f, 0x4d, 1, 0x81, 0xff, 0x7f]).is_some());
    assert!(read_answer(&[0x4f, 0x4d, 1, 0x81, 0x00, 0x80]).is_none());
}

/// Fails when the check character isn't looked at, or the alphabet changes.
#[test]
fn codes_are_the_ones_the_other_program_makes() {
    let all = shared();
    for code in list(&all, "codes") {
        let shown = text(code, "code");
        let short = Short::read(shown).unwrap_or_else(|_| panic!("{shown}"));
        assert_eq!(u64::from(short.room), code["room"].as_u64().unwrap());
        assert_eq!(short.secret(), text(code, "secret").as_bytes());
        assert_eq!(short.show(), shown);
    }
    for typed in list(&all, "typed") {
        assert!(Short::read(text(typed, "typed")).is_ok_and(|short| short.show() == text(typed, "code")), "{typed}");
    }
    for refused in list(&all, "refused_codes") {
        let why = match text(refused, "why") {
            "length" => Mistyped::Length,
            "character" => Mistyped::Character,
            "check" => Mistyped::Check,
            other => panic!("{other}"),
        };
        assert!(Short::read(text(refused, "typed")).err() == Some(why), "{refused}");
    }
}

/// The three locked messages, whole, both ways.
/// Fails when the extra data is left empty, or two messages share a key.
#[test]
fn messages_are_locked_as_the_other_program_locks_them() {
    let all = shared();
    for (vector, message) in list(&all, "locked").iter().zip([Message::Hello, Message::Invite, Message::Reply]) {
        let locks = Locks::new(&bytes(vector, "session"), vector["room"].as_u64().unwrap() as u16);
        assert_eq!(message.info(), text(vector, "info").as_bytes());
        assert_eq!(locks.beside(message).as_ref(), bytes(vector, "extra"));
        let (inside, locked) = (bytes(vector, "inside"), bytes(vector, "locked"));
        assert!(locks.lock(message, &inside) == Ok(locked.clone()));
        assert!(locks.open(message, &locked) == Ok(inside));
    }
    // The ends of the three, as the specification has them.
    for (vector, end) in list(&all, "locked").iter().zip([
        "634cf9b76a2823d0a468000b5d7b51424b9ad4bd78d5c149",
        "45f5d4111b0324afcdc321fb2d8cdcfce6643fccd44423b9",
        "7d459868845cb07230491043c284663f8ca2869521429b75",
    ]) {
        assert!(text(vector, "locked").ends_with(end));
    }
}

fn code(shown: &str) -> Short {
    Short::read(shown).unwrap_or_else(|_| panic!("{shown}"))
}

const CODE: &str = "KHQ-4MP-2X1";

struct Met {
    asked: Asked,
    proved: Proved,
    name: Name,
}

fn meet(host: &Short, friend: &Short) -> Result<Met, &'static str> {
    let (friend, ke1) = Friend::new(friend).unwrap();
    let (answered, ke2) = Host::new(host).unwrap().answer(&ke1).unwrap();
    let (proved, prove) = friend.prove(&ke2, &Name::clean("Mia")).map_err(|_| "the friend refuses")?;
    let (asked, name) = answered.name(&prove).map_err(|_| "the host refuses")?;
    Ok(Met { asked, proved, name })
}

#[test]
fn two_pcs_with_one_code_exchange_the_long_codes() {
    let vectors = json(include_str!("../vectors.json"));
    let texts = |kind: &str| -> Vec<String> {
        list(&vectors, kind).iter().map(|one| text(one, "code").to_string()).collect()
    };
    let longest = |length: usize| format!("omoio1-{}", "A".repeat(length - 7));
    let invites = [texts("invites"), vec![longest(407), longest(TEXT - 2)]].concat();
    let replies = [texts("replies"), vec![longest(361), String::new()]].concat();
    for (invite, reply) in invites.iter().zip(replies.iter().cycle()) {
        let Met { asked, proved, name } = meet(&code(CODE), &code(CODE)).unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(name.as_str(), "Mia");
        let (invited, locked) = asked.let_in(invite).unwrap_or_else(|_| panic!("{invite}"));
        let (replying, read) = proved.invite(&locked).unwrap_or_else(|_| panic!("{invite}"));
        assert_eq!(&read, invite);
        assert!(invited.reply(&replying.reply(reply).unwrap()).unwrap() == *reply);
    }
    // One byte more than there is room for isn't cut, it is refused.
    let Met { asked, .. } = meet(&code(CODE), &code(CODE)).unwrap_or_else(|why| panic!("{why}"));
    assert!(asked.let_in(&longest(TEXT - 1)).is_err());
}

/// Fails when the context is left empty (another room) or the password is
/// (another secret).
#[test]
fn another_secret_or_another_room_is_refused_by_both() {
    let right = code(CODE);
    let room = right.room;
    let other_secret = loop {
        let other = Short::new(room).unwrap();
        if other != right {
            break other;
        }
    };
    let shown = right.show();
    // The same secret in another room.
    let other_room = "0123456789ABCDEFGHJKMNPQRSTVWXYZ"
        .chars()
        .find_map(|check| Short::read(&format!("KHR{}{check}", &shown[4..10].replace('-', ""))).ok())
        .unwrap();
    assert!(other_room.room == room + 1 && other_room.secret() == right.secret());

    for other in [&other_secret, &other_room] {
        assert!(meet(&right, other).err() == Some("the friend refuses"));
        assert!(meet(other, &right).err() == Some("the friend refuses"));
        // A friend who goes on anyway, with what they can make up.
        let (friend, ke1) = Friend::new(other).unwrap();
        let (answered, ke2) = Host::new(&right).unwrap().answer(&ke1).unwrap();
        let (_, own) = Host::new(other).unwrap().answer(&ke1).unwrap();
        assert!(own != ke2);
        let (_, prove) = friend.prove(&own, &Name::clean("Mia")).unwrap_or_else(|_| panic!("its own answer"));
        assert!(answered.name(&prove).is_err());
    }
}

/// Every bit of every message, changed one at a time.
/// Fails when the extra data is left empty, or an error is taken for a yes.
#[test]
fn a_changed_bit_anywhere_is_refused() {
    fn each_bit<const N: usize>(right: &[u8; N], mut taken: impl FnMut(&[u8; N]) -> bool) {
        assert!(taken(right), "the right one");
        for bit in 0..N * 8 {
            let mut changed = *right;
            changed[bit / 8] ^= 1 << (bit % 8);
            assert!(!taken(&changed), "bit {bit} of {N} bytes");
        }
    }
    let short = code(CODE);
    let name = Name::clean("Mia");
    // The steps are used up by using them, so what is in them is copied here.
    let host = Host::new(&short).unwrap();
    let again = |host: &Host| Host { room: host.room, setup: host.setup.clone(), file: host.file.clone() };
    let (friend, ke1) = Friend::new(&short).unwrap();
    let friends = |friend: &Friend| Friend { code: friend.code.clone(), login: friend.login.clone() };

    each_bit(&ke1, |ke1| {
        again(&host).answer(ke1).is_ok_and(|(_, ke2)| friends(&friend).prove(&ke2, &name).is_ok())
    });
    let (answered, ke2) = host.answer(&ke1).unwrap();
    each_bit(&ke2, |ke2| friends(&friend).prove(ke2, &name).is_ok());
    let (proved, prove) = friend.prove(&ke2, &name).unwrap_or_else(|_| panic!("the right code"));
    each_bit(&prove, |prove| Answered { room: answered.room, login: answered.login.clone() }.name(prove).is_ok());

    let (Asked(host), _) = answered.name(&prove).unwrap_or_else(|_| panic!("the right proof"));
    let Proved(friend) = proved;
    let invite = host.lock_text(Message::Invite, "omoio1-A").unwrap();
    each_bit(&invite, |locked| friend.open_text(Message::Invite, locked).is_ok());
    let reply = friend.lock_text(Message::Reply, "omoio1-B").unwrap();
    each_bit(&reply, |locked| host.open_text(Message::Reply, locked).is_ok());
    // One sent back at its maker, or in the other's place.
    assert!(host.open_text(Message::Reply, &invite).is_err());
    assert!(friend.open_text(Message::Invite, &reply).is_err());
    // Even with the right key, another room's doesn't open.
    let elsewhere = Locks { from: friend.from, room: friend.room ^ 1 };
    assert!(elsewhere.open_text(Message::Invite, &invite).is_err());
}

/// A friend's PC that has the key but is not to be trusted with what it
/// puts under it.
/// Fails when the zeros after the content aren't checked.
#[test]
fn what_is_inside_has_to_be_right_too() {
    let locks = Locks::new(&[7; 64], 3);
    let text = |length: u16, content: &[u8]| {
        let mut inside = [0; TEXT];
        inside[..2].copy_from_slice(&length.to_le_bytes());
        inside[2..2 + content.len()].copy_from_slice(content);
        let locked = exactly(&locks.lock(Message::Invite, &inside).unwrap());
        locks.open_text(Message::Invite, &locked)
    };
    assert!(text(3, b"abc").as_deref() == Ok("abc"));
    assert!(text(2, b"abc").is_err(), "something after the content");
    assert!(text(430, &[b'a'; 430]).is_ok());
    assert!(text(431, &[b'a'; 430]).is_err());
    assert!(text(u16::MAX, b"").is_err());
    assert!(text(2, &[0xff, 0xfe]).is_err(), "not text");

    let name = |length: u8, content: &[u8]| {
        let mut inside = [0; NAME];
        inside[0] = length;
        inside[1..1 + content.len()].copy_from_slice(content);
        read_name(&inside).map(|name| name.as_str().to_string())
    };
    assert!(name(3, b"Mia").as_deref() == Ok("Mia"));
    assert!(name(0, b"").is_err());
    assert!(name(2, b"Mia").is_err());
    assert!(name(48, "é".repeat(24).as_bytes()).is_ok());
    assert!(name(49, &[b'a'; 49]).is_err());
    assert!(name(255, b"").is_err());
    // Cleaned as any other PC's name is: this one turns the writing round.
    assert!(name(6, "\u{202e}Mia".as_bytes()).as_deref() == Ok("Mia"));
}

/// A million answers and a few thousand steps on bytes that mean nothing.
/// Fails on any panic.
#[test]
fn random_bytes_do_nothing() {
    let mut chance = Chance(20023);
    let mut fill = |to: &mut [u8]| {
        for part in to.chunks_mut(8) {
            let next = chance.next().to_le_bytes();
            part.copy_from_slice(&next[..part.len()]);
        }
    };
    let mut buffer = [0; LONGEST_ANSWER + 40];
    let sizes = [0, 1, 3, 4, 5, 6, 7, 100, 148, 324, 452, 453, buffer.len()];
    for round in 0..1_000_000usize {
        let bytes = &mut buffer[..sizes[round % sizes.len()]];
        fill(bytes);
        // Every other one starts as ours do, so the fields are reached.
        if let ([a, b, version, kind, ..], true) = (&mut *bytes, round & 1 == 0) {
            (*a, *b, *version, *kind) = (0x4f, 0x4d, 1, 0x80 | *kind & 15);
        }
        let _ = read_answer(bytes);
    }

    let short = code(CODE);
    let host = Host::new(&short).unwrap();
    let (friend, ke1) = Friend::new(&short).unwrap();
    let (answered, _) = Host { room: host.room, setup: host.setup.clone(), file: host.file.clone() }.answer(&ke1).unwrap();
    for _ in 0..2_000 {
        let (mut ke1, mut ke2, mut prove, mut locked) = ([0; 96], [0; 320], [0; 144], [0; 448]);
        fill(&mut ke1);
        fill(&mut ke2);
        fill(&mut prove);
        fill(&mut locked);
        let host = Host { room: host.room, setup: host.setup.clone(), file: host.file.clone() };
        let _ = host.answer(&ke1);
        let friend = Friend { code: short.clone(), login: friend.login.clone() };
        assert!(friend.prove(&ke2, &Name::clean("Mia")).is_err());
        let answered = Answered { room: answered.room, login: answered.login.clone() };
        assert!(answered.name(&prove).is_err());
        assert!(Locks::new(&ke1, 1).open_text(Message::Invite, &locked).is_err());
    }
}

/// The two points OPAQUE says must never be taken: nothing at all, and the
/// friend's own sent back to it. Fails if the library stops checking.
#[test]
fn bad_points_are_refused() {
    let short = code(CODE);
    let (friend, ke1) = Friend::new(&short).unwrap();
    for (from, to) in [(0, 32), (64, 96)] {
        let mut without = ke1;
        without[from..to].fill(0);
        assert!(Host::new(&short).unwrap().answer(&without).is_err(), "bytes {from} to {to}");
    }
    let (_, ke2) = Host::new(&short).unwrap().answer(&ke1).unwrap();
    let mut reflected = ke2;
    reflected[..32].copy_from_slice(&ke1[..32]);
    let mut without = ke2;
    without[..32].fill(0);
    for ke2 in [reflected, without] {
        let friend = Friend { code: short.clone(), login: friend.login.clone() };
        assert!(friend.prove(&ke2, &Name::clean("Mia")).is_err());
    }
}
