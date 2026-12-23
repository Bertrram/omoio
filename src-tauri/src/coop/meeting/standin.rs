//! A small server on this PC for the tests, over HTTPS with a certificate it
//! makes for itself. It answers with whatever a test gives it, so it can be
//! as broken or as hostile as the test needs. `Rooms` is the one that
//! behaves, written from the specification and not from the real server.

use super::{Server, Times, CONTENT_TYPE};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub enum Says {
    /// One of our server's answers.
    Answer(Vec<u8>),
    /// These bytes, HTTP and all.
    Raw(Vec<u8>),
    /// These bytes, then more of the last ones for as long as they are taken.
    Endless(Vec<u8>, &'static [u8]),
    /// Nothing, for longer than anyone waits.
    Silence,
    /// Hangs up.
    Cut,
}

/// An answer of `kind`.
pub fn answer(kind: u8, fields: &[u8]) -> Says {
    Says::Answer([&[0x4f, 0x4d, 1, kind], fields].concat())
}

pub fn ended(why: u8) -> Says {
    answer(0x89, &[why])
}

pub struct StandIn {
    pub address: String,
    pub certificate: Vec<u8>,
    /// Every request whole, its head and its body.
    heard: Arc<Mutex<Vec<(String, Vec<u8>)>>>,
    gone: Arc<AtomicBool>,
}

impl StandIn {
    pub fn new(says: impl Fn(&[u8]) -> Says + Send + Sync + 'static) -> StandIn {
        let (certificate, key) = certificate();
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![CertificateDer::from(certificate.clone())], PrivateKeyDer::Pkcs8(key.into()))
            .unwrap();
        let config = Arc::new(config);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("https://{}/meet", listener.local_addr().unwrap());
        let (heard, gone) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(false)));
        let (hears, says, stopped) = (heard.clone(), Arc::new(says), gone.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stopped.load(Ordering::Relaxed) {
                    return;
                }
                let (config, hears, says, stopped) = (config.clone(), hears.clone(), says.clone(), stopped.clone());
                std::thread::spawn(move || {
                    // A client that hangs up or doesn't trust us is an error
                    // here, and nothing to do about.
                    let _ = serve(stream.unwrap(), config, &hears, &*says, &stopped);
                });
            }
        });
        StandIn { address, certificate, heard, gone }
    }

    /// The client's side of it, which trusts only this one's certificate.
    pub fn server(&self, times: Times) -> Server {
        self.server_that_trusts(self, times)
    }

    pub fn server_that_trusts(&self, trusted: &StandIn, times: Times) -> Server {
        let certificate = reqwest::Certificate::from_der(&trusted.certificate).unwrap();
        Server::new(&self.address, reqwest::Client::builder().tls_certs_only([certificate]), times).unwrap()
    }

    pub fn heard(&self) -> Vec<(String, Vec<u8>)> {
        self.heard.lock().unwrap().clone()
    }

    /// The kinds of the requests so far, in order.
    pub fn kinds(&self) -> Vec<u8> {
        self.heard().iter().map(|(_, body)| body[3]).collect()
    }

    /// Why this server was told it is over, once it has been.
    pub fn told_why(&self) -> Option<u8> {
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            if let Some((_, body)) = self.heard().iter().find(|(_, body)| body[3] == 8) {
                return Some(body[20]);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    /// Takes no more connections and drops the ones it has.
    pub fn go(&self) {
        self.gone.store(true, Ordering::Relaxed);
        // Wakes the listener, so it sees.
        let _ = TcpStream::connect(self.address.trim_start_matches("https://").trim_end_matches("/meet"));
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        self.go();
    }
}

fn serve(
    mut stream: TcpStream,
    config: Arc<rustls::ServerConfig>,
    heard: &Mutex<Vec<(String, Vec<u8>)>>,
    says: &(dyn Fn(&[u8]) -> Says + Send + Sync),
    gone: &AtomicBool,
) -> std::io::Result<()> {
    let mut tls = rustls::ServerConnection::new(config).unwrap();
    let mut stream = rustls::Stream::new(&mut tls, &mut stream);
    while !gone.load(Ordering::Relaxed) {
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte)?;
            head.push(byte[0]);
        }
        let head = String::from_utf8(head).unwrap();
        let length = head.to_lowercase().split("content-length: ").nth(1).unwrap().split('\r').next().unwrap().parse().unwrap();
        let mut body = vec![0; length];
        stream.read_exact(&mut body)?;
        heard.lock().unwrap().push((head, body.clone()));
        let said = says(&body);
        if gone.load(Ordering::Relaxed) {
            break;
        }
        match said {
            Says::Answer(bytes) => stream.write_all(&http("200 OK", CONTENT_TYPE, &bytes))?,
            Says::Raw(bytes) => stream.write_all(&bytes)?,
            Says::Endless(head, more) => {
                stream.write_all(&head)?;
                loop {
                    stream.write_all(more)?;
                }
            }
            Says::Silence => std::thread::sleep(Duration::from_secs(40)),
            Says::Cut => break,
        }
        stream.flush()?;
    }
    Ok(())
}

pub fn http(status: &str, kind: &str, body: &[u8]) -> Vec<u8> {
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\r\n", body.len());
    [head.as_bytes(), body].concat()
}

/// A certificate for 127.0.0.1, signed by its own key, and that key.
fn certificate() -> (Vec<u8>, Vec<u8>) {
    fn part(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
        let body = parts.concat();
        let length = match body.len() {
            short @ 0..128 => vec![short as u8],
            middle @ 128..256 => vec![0x81, middle as u8],
            long => [&[0x82], &(long as u16).to_be_bytes()[..]].concat(),
        };
        [&[tag], &length[..], &body].concat()
    }
    const ECDSA_SHA256: &[u8] = &[0x06, 8, 0x2a, 0x86, 0x48, 0xce, 0x3d, 4, 3, 2];
    const EC_KEY: &[u8] = &[0x06, 7, 0x2a, 0x86, 0x48, 0xce, 0x3d, 2, 1];
    const P256: &[u8] = &[0x06, 8, 0x2a, 0x86, 0x48, 0xce, 0x3d, 3, 1, 7];
    const COMMON_NAME: &[u8] = &[0x06, 3, 0x55, 4, 3];
    const OTHER_NAMES: &[u8] = &[0x06, 3, 0x55, 0x1d, 0x11];

    let random = SystemRandom::new();
    let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &random).unwrap();
    let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref()).unwrap();
    let name = part(0x30, &[&part(0x31, &[&part(0x30, &[COMMON_NAME, &part(0x0c, &[b"Omoio test"])])])]);
    let signed_with = part(0x30, &[ECDSA_SHA256]);
    let addresses = part(0x30, &[&part(0x87, &[&[127, 0, 0, 1]])]);
    let body = part(
        0x30,
        &[
            &[0xa0, 3, 2, 1, 2],
            &[2, 1, 1],
            &signed_with,
            &name,
            &part(0x30, &[&part(0x17, &[b"200101000000Z"]), &part(0x17, &[b"491231235959Z"])]),
            &name,
            &part(0x30, &[&part(0x30, &[EC_KEY, P256]), &part(0x03, &[&[0], key.public_key().as_ref()])]),
            &part(0xa3, &[&part(0x30, &[&part(0x30, &[OTHER_NAMES, &part(0x04, &[&addresses])])])]),
        ],
    );
    let signature = key.sign(&random, &body).unwrap();
    let whole = part(0x30, &[&body, &signed_with, &part(0x03, &[&[0], signature.as_ref()])]);
    (whole, pkcs8.as_ref().to_vec())
}

/// The rooms, as the specification has them, without its limits and timers.
pub struct Rooms {
    rooms: Mutex<Vec<Room>>,
    changed: Condvar,
    hold: Duration,
}

struct Room {
    number: u16,
    host: Vec<u8>,
    friend: Option<Vec<u8>>,
    to_host: Vec<Vec<u8>>,
    to_friend: Vec<Vec<u8>>,
    /// Why it is over. Kept for the requests held at that moment.
    over: Option<u8>,
}

impl Rooms {
    pub fn new(hold: Duration) -> Arc<Rooms> {
        Arc::new(Rooms { rooms: Mutex::default(), changed: Condvar::new(), hold })
    }

    /// Ends every room for `why`, as one of its timers does. 1 is what
    /// everyone hears from a server that has started again.
    pub fn end_all(&self, why: u8) {
        self.rooms.lock().unwrap().iter_mut().filter(|room| room.over.is_none()).for_each(|room| room.over = Some(why));
        self.changed.notify_all();
    }

    pub fn says(&self, request: &[u8]) -> Says {
        let (kind, ticket, fields) = (request[3], &request[4..20], &request[20..]);
        let mut rooms = self.rooms.lock().unwrap();
        let live = |room: &Room| room.over.is_none();
        let mine = rooms.iter().position(|room| live(room) && (room.host == ticket || room.friend.as_deref() == Some(ticket)));
        if kind == 1 {
            let number = mine.map_or(20023 + rooms.len() as u16, |at| rooms[at].number);
            if mine.is_none() {
                let (to_host, to_friend) = (Vec::new(), Vec::new());
                rooms.push(Room { number, host: ticket.to_vec(), friend: None, to_host, to_friend, over: None });
            }
            return answer(0x81, &number.to_le_bytes());
        }
        if kind == 3 {
            let number = u16::from_le_bytes([fields[0], fields[1]]);
            return match rooms.iter_mut().find(|room| live(room) && room.number == number) {
                Some(room) if room.friend.is_none() => {
                    room.friend = Some(ticket.to_vec());
                    room.to_host.push([&[0x83], &fields[2..]].concat());
                    self.changed.notify_all();
                    answer(0x82, &[])
                }
                Some(room) if room.friend.as_deref() == Some(ticket) => answer(0x82, &[]),
                _ => ended(1),
            };
        }
        let Some(at) = mine else {
            let theirs = |room: &&Room| room.host == ticket || room.friend.as_deref() == Some(ticket);
            // Between two requests a player still hears that the time ran out.
            let late = rooms.iter().filter(theirs).any(|room| room.over == Some(5));
            return if kind == 8 { answer(0x88, &[]) } else { ended(if late { 5 } else { 1 }) };
        };
        let room = &mut rooms[at];
        let host = room.host == ticket;
        let first = |to: &mut Vec<Vec<u8>>, have: usize, kind: u8| {
            if to.len() == have {
                to.push([&[kind], fields].concat());
            }
        };
        let have = match kind {
            2 => usize::from(fields[0]),
            4 => {
                first(&mut room.to_friend, 0, 0x84);
                1
            }
            5 => {
                first(&mut room.to_host, 1, 0x85);
                1
            }
            6 => {
                first(&mut room.to_friend, 1, 0x86);
                2
            }
            7 => {
                first(&mut room.to_host, 2, 0x87);
                self.changed.notify_all();
                return answer(0x88, &[]);
            }
            8 => {
                // "Finished" is no reason the other side knows.
                room.over = Some(if fields[0] == 0 { 4 } else { fields[0] });
                self.changed.notify_all();
                return answer(0x88, &[]);
            }
            _ => return ended(11),
        };
        self.changed.notify_all();
        let until = Instant::now() + self.hold;
        loop {
            let room = &rooms[at];
            if let Some(why) = room.over {
                return ended(why);
            }
            if let Some(message) = (if host { &room.to_host } else { &room.to_friend }).get(have) {
                return answer(message[0], &message[1..]);
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return answer(0x82, &[]);
            }
            rooms = self.changed.wait_timeout(rooms, left).unwrap().0;
        }
    }
}
