//! Checks the codes and packets against `vectors.json`, which a program that
//! shares no code with Omoio made from the same tables. Reading and writing
//! are each checked, so both sides of a connection are held to one form even
//! when the two are different versions of Omoio.

use super::code::{self, Fingerprint, Invite, Name, Place, Reply, Router, Unreadable};
use super::packet::{self, Body, Signed, What};
use super::pad::{self, FriendPad};
use super::repair::{Guard, Mender};
use super::Side;
use crate::core::console::Console;
use crate::core::pad_state::PadState;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, KeyInit, Mac};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::time::Instant;

fn all() -> Value {
    serde_json::from_str(include_str!("vectors.json")).unwrap()
}

fn list<'a>(from: &'a Value, name: &str) -> &'a [Value] {
    let list = from[name].as_array().unwrap();
    assert!(!list.is_empty(), "{name}");
    list
}

fn text<'a>(from: &'a Value, name: &str) -> &'a str {
    from[name].as_str().unwrap_or_else(|| panic!("no {name} in {from}"))
}

fn number(from: &Value, name: &str) -> u64 {
    from[name].as_u64().unwrap_or_else(|| panic!("no {name} in {from}"))
}

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len()).step_by(2).map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap()).collect()
}

fn exactly<const N: usize>(from: &Value, name: &str) -> [u8; N] {
    bytes(text(from, name)).try_into().unwrap()
}

fn sign(key: &[u8], what: &[u8]) -> [u8; 32] {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).unwrap();
    mac.update(what);
    mac.finalize().into_bytes().into()
}

fn router(from: &Value) -> Router {
    match text(from, "router") {
        "unknown" => Router::Unknown,
        "keeps" => Router::Keeps,
        "changes" => Router::Changes,
        other => panic!("{other}"),
    }
}

fn side(from: &Value) -> Side {
    match text(from, "side") {
        "host" => Side::Host,
        "friend" => Side::Friend,
        other => panic!("{other}"),
    }
}

fn invite(from: &Value) -> Invite {
    Invite {
        place: if text(from, "place") == "home" { Place::Home } else { Place::Elsewhere },
        router: router(from),
        secret: exactly(from, "secret"),
        key: Fingerprint(exactly(from, "key")),
        console: serde_json::from_value::<Console>(from["console"].clone()).unwrap(),
        title: text(from, "title").to_string(),
        name: Name::clean(text(from, "name")),
        at: list(from, "at").iter().map(|at| at.as_str().unwrap().parse().unwrap()).collect(),
    }
}

fn reply(from: &Value) -> Reply {
    Reply {
        router: router(from),
        key: Fingerprint(exactly(from, "key")),
        name: Name::clean(text(from, "name")),
        at: list(from, "at").iter().map(|at| at.as_str().unwrap().parse().unwrap()).collect(),
    }
}

fn signed(from: &Value) -> Signed {
    let body = match text(from, "kind") {
        "probe" => Body::Probe {
            what: match text(from, "what") {
                "ask" => What::Ask,
                "answer" => What::Answer,
                "chosen" => What::Chosen,
                "bye" => What::Bye,
                other => panic!("{other}"),
            },
            sent: number(from, "sent"),
            echo: number(from, "echo"),
        },
        "report" => Body::Report {
            received: number(from, "received") as u16,
            mended: number(from, "mended") as u16,
            lost: number(from, "lost") as u16,
            delay_us: from["delay_us"].as_i64().unwrap() as i32,
        },
        "setup" => Body::Setup {
            epoch: number(from, "epoch") as u16,
            ufrag: text(from, "ufrag").to_string(),
            pass: text(from, "pass").to_string(),
        },
        other => panic!("{other}"),
    };
    Signed { side: side(from), counter: number(from, "counter"), body }
}

/// The checks in the examples come out the same here, so the crates Omoio
/// makes them with agree with the program that made the file.
#[test]
fn the_checksums_and_signatures_are_the_ones_the_crates_make() {
    let all = all();
    for code in list(&all, "invites").iter().chain(list(&all, "replies")) {
        let whole = text(code, "code");
        assert!(whole.len() <= 407, "code.rs says none is longer: {}", whole.len());
        let body = URL_SAFE_NO_PAD.decode(whole.strip_prefix(code::PREFIX).unwrap()).unwrap();
        let (body, check) = body.split_at(body.len() - 4);
        let mut crc = flate2::Crc::new();
        crc.update(body);
        assert_eq!(crc.sum().to_le_bytes(), check, "{}", code["what"]);
        if body[1] == 2 {
            let secret: [u8; 16] = exactly(code, "secret");
            let (body, signature) = body.split_at(body.len() - 16);
            assert_eq!(sign(&secret, body)[..16], *signature, "{}", code["what"]);
            assert_eq!(Sha256::digest(secret)[..8], body[3..11], "{}", code["what"]);
        }
    }
    let path = &all["path"];
    let named = [b"omoio-path-1".as_slice(), &bytes(text(path, "host")), &bytes(text(path, "friend"))].concat();
    let key = sign(&bytes(text(path, "secret")), &named);
    assert_eq!(key, exactly(path, "key"));
    for one in list(path, "signed") {
        let packet = bytes(text(one, "packet"));
        let (body, signature) = packet.split_at(packet.len() - 16);
        assert_eq!(sign(&key, body)[..16], *signature, "{one}");
    }
}

#[test]
#[ignore = "code.rs has no body yet"]
fn codes_are_written_as_the_examples_are() {
    let all = all();
    for one in list(&all, "invites") {
        assert_eq!(code::write_invite(&invite(one)), text(one, "code"), "{}", one["what"]);
    }
    for one in list(&all, "replies") {
        assert_eq!(code::write_reply(&reply(one), &exactly(one, "secret")), text(one, "code"), "{}", one["what"]);
    }
}

#[test]
#[ignore = "code.rs has no body yet"]
fn codes_are_read_wherever_they_sit_in_what_was_pasted() {
    let all = all();
    for around in list(&all, "around") {
        for one in list(&all, "invites") {
            let pasted = text(around, "text").replace("{}", text(one, "code"));
            assert!(code::read_invite(&pasted) == Ok(invite(one)), "{} {}", one["what"], around["what"]);
        }
        for one in list(&all, "replies") {
            let pasted = text(around, "text").replace("{}", text(one, "code"));
            assert!(code::read_reply(&pasted, &exactly(one, "secret")) == Ok(reply(one)), "{} {}", one["what"], around["what"]);
        }
    }
}

#[test]
#[ignore = "code.rs has no body yet"]
fn a_code_that_cant_be_used_says_why() {
    let why = |from: &Value| match text(from, "why") {
        "NotACode" => Unreadable::NotACode,
        "OtherKind" => Unreadable::OtherKind,
        "Broken" => Unreadable::Broken,
        "NewerOmoio" => Unreadable::NewerOmoio,
        "OlderOmoio" => Unreadable::OlderOmoio,
        "WrongInvite" => Unreadable::WrongInvite,
        "NoAddress" => Unreadable::NoAddress,
        other => panic!("{other}"),
    };
    let all = all();
    for one in list(&all, "invites_refused") {
        assert_eq!(code::read_invite(text(one, "text")).err(), Some(why(one)), "{}", one["what"]);
    }
    let secret = exactly(&list(&all, "invites")[0], "secret");
    for one in list(&all, "replies_refused") {
        assert_eq!(code::read_reply(text(one, "text"), &secret).err(), Some(why(one)), "{}", one["what"]);
    }
}

#[test]
#[ignore = "code.rs has no body yet"]
fn names_are_cleaned() {
    for one in list(&all(), "names") {
        assert_eq!(Name::clean(text(one, "name")).as_str(), text(one, "clean"), "{one}");
    }
}

#[test]
#[ignore = "packet.rs has no body yet"]
fn signed_packets_are_written_and_read_as_the_examples_are() {
    let all = all();
    let path = &all["path"];
    let key = packet::key(&exactly(path, "secret"), &Fingerprint(exactly(path, "host")), &Fingerprint(exactly(path, "friend")));
    assert_eq!(key, exactly(path, "key"));
    for one in list(path, "signed") {
        let (whole, packet) = (bytes(text(one, "packet")), signed(one));
        let (from, other) = if packet.side == Side::Host { (Side::Host, Side::Friend) } else { (Side::Friend, Side::Host) };
        assert_eq!(packet::write(&packet, &key), whole, "{one}");
        assert!(packet::read(&whole, &key, from) == Some(packet), "{one}");
        assert!(packet::read(&whole, &key, other).is_none(), "sent back at its maker: {one}");
        assert!(packet::read(&whole, &[0; 32], from).is_none(), "another key: {one}");
        for length in 0..whole.len() {
            assert!(packet::read(&whole[..length], &key, from).is_none(), "cut to {length}: {one}");
        }
        for bit in 0..whole.len() * 8 {
            let mut changed = whole.clone();
            changed[bit / 8] ^= 1 << (bit % 8);
            assert!(packet::read(&changed, &key, from).is_none(), "bit {bit} changed: {one}");
        }
    }
}

#[test]
#[ignore = "repair.rs has no body yet"]
fn frames_are_guarded_as_the_examples_are_and_any_one_packet_is_mended() {
    let hexed = |from: &Value, name: &str| -> Vec<Vec<u8>> { list(from, name).iter().map(|one| bytes(one.as_str().unwrap())).collect() };
    let mut guard = Guard::default();
    for one in list(&all(), "frames") {
        let (packets, sent) = (hexed(one, "packets"), hexed(one, "sent"));
        let k = number(one, "k") as usize;
        assert_eq!(guard.frame(packets.clone(), k), sent, "{}", one["what"]);
        for lost in 0..sent.len() {
            let mut mender = Mender::default();
            let mut came: Vec<Vec<u8>> = sent.iter().enumerate().filter(|(at, _)| *at != lost).flat_map(|(_, packet)| mender.take(packet)).collect();
            let mut meant = packets.clone();
            if k == 0 {
                meant.remove(lost);
            }
            came.sort();
            meant.sort();
            assert_eq!(came, meant, "{}, number {lost} lost", one["what"]);
        }
    }
}

#[test]
#[ignore = "pad.rs has no body yet"]
fn the_pad_is_written_and_heard_as_the_examples_are() {
    let all = all();
    let now = Instant::now();
    for one in list(&all, "pads") {
        let eight = |name: &str| list(one, name).iter().map(|value| value.as_u64().unwrap() as u8).collect::<Vec<_>>();
        let state = PadState {
            buttons: number(one, "buttons") as u16,
            sticks: eight("sticks").try_into().unwrap(),
            triggers: eight("triggers").try_into().unwrap(),
            ..PadState::rest()
        };
        let packet = pad::write(&state, one["rest"].as_bool().unwrap(), number(one, "number") as u32);
        assert_eq!(packet.as_slice(), bytes(text(one, "packet")), "{one}");
        let heard = FriendPad::default();
        assert!(heard.hear(&packet, now), "{one}");
        assert_eq!(heard.state(now), state, "{one}");
        assert_eq!(heard.state(now + pad::SILENCE + pad::SILENCE), PadState::rest(), "{one}");
    }
    for one in list(&all, "pads_refused") {
        assert!(!FriendPad::default().hear(&bytes(text(one, "packet")), now), "{}", one["what"]);
    }
}
