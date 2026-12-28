//! The friend's side: stands between the page and the path, so the page sees
//! one address on this PC that never changes.
//!
//! The page may send from several ports at once while it looks for its way,
//! and from a new one for every connection. What WebRTC asks is answered
//! where it was asked from, and everything else goes to where the page last
//! sent something of its own.

use super::capture::go_first;
use super::path::{networks, Path};
use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// How long the page's side waits before it looks whether the path is still
/// there.
const LOOK: Duration = Duration::from_millis(200);

/// How many of the page's questions wait for an answer.
const QUESTIONS: usize = 64;

/// The longest packet of WebRTC's own.
const LONGEST: usize = 1500;

/// Where the page is.
#[derive(Default)]
struct Page {
    at: Option<SocketAddr>,
    /// Whether what came from `at` was more than a question.
    sure: bool,
    questions: VecDeque<([u8; 12], SocketAddr)>,
}

impl Page {
    /// Notes where `packet` came from.
    fn sent(&mut self, packet: &[u8], from: SocketAddr) {
        match stun(packet) {
            Some((QUESTION, id)) => {
                if self.questions.len() >= QUESTIONS {
                    self.questions.pop_front();
                }
                self.questions.push_back((id, from));
                if !self.sure {
                    self.at = Some(from);
                }
            }
            Some(_) => {}
            None => {
                self.at = Some(from);
                self.sure = true;
            }
        }
    }

    /// Where `packet` from the other PC belongs.
    fn takes(&mut self, packet: &[u8]) -> Option<SocketAddr> {
        let asked = match stun(packet) {
            Some((kind, id)) if kind != QUESTION => self.questions.iter().position(|(asked, _)| *asked == id),
            _ => None,
        };
        asked.and_then(|at| self.questions.remove(at)).map(|(_, from)| from).or(self.at)
    }
}

/// STUN's binding request (RFC 8489, section 5).
const QUESTION: [u8; 2] = [0, 1];

/// The kind and id of a packet of WebRTC's that looks for the way.
fn stun(packet: &[u8]) -> Option<([u8; 2], [u8; 12])> {
    let (kind, rest) = packet.split_first_chunk::<2>()?;
    let (cookie, rest) = rest.get(2..)?.split_first_chunk::<4>()?;
    let (id, _) = rest.split_first_chunk::<12>()?;
    let [first, _] = kind;
    (*first < 2 && *cookie == [0x21, 0x12, 0xA4, 0x42]).then_some((*kind, *id))
}

/// Starts passing packets between `path` and the page, and gives the port on
/// 127.0.0.1 the page should connect to. It ends with the path.
pub fn start(path: Arc<Path>) -> Result<u16, String> {
    let failed = |_| if cfg!(windows) { "Windows couldn't open a connection for the picture." } else { "Couldn't open a connection for the picture." }.to_string();
    let socket = Arc::new(UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).map_err(failed)?);
    socket.set_read_timeout(Some(LOOK)).map_err(failed)?;
    let port = socket.local_addr().map_err(failed)?.port();
    let page = Arc::new(Mutex::new(Page::default()));

    let (to, there) = (socket.clone(), page.clone());
    path.hand_to(move |packet| {
        let at = there.lock().unwrap_or_else(PoisonError::into_inner).takes(packet);
        if let Some(at) = at {
            let _ = to.send_to(packet, at);
        }
    });

    // Only looked at, never kept, or the path would keep itself alive here.
    let path = Arc::downgrade(&path);
    std::thread::spawn(move || {
        go_first();
        // Windows gives a packet to this PC the address its socket is bound
        // to, which the page may have bound to the network's.
        let mine: Vec<IpAddr> = networks().iter().map(|net| net.ip).collect();
        let mut packet = [0; 2048];
        loop {
            let came = socket.recv_from(&mut packet);
            let Some(path) = path.upgrade() else { return };
            let Ok((length, from)) = came else { continue };
            let Some(packet) = packet.get(..length).filter(|packet| (1..=LONGEST).contains(&packet.len())) else { continue };
            if from.ip().is_loopback() || mine.contains(&from.ip()) {
                page.lock().unwrap_or_else(PoisonError::into_inner).sent(packet, from);
                path.send(packet);
            }
        }
    });
    Ok(port)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn stun(kind: [u8; 2], id: u8) -> Vec<u8> {
        [kind.as_slice(), &[0, 0, 0x21, 0x12, 0xA4, 0x42], &[id; 12]].concat()
    }

    #[test]
    fn answers_go_to_who_asked_and_the_rest_to_where_the_page_plays() {
        let (one, other): (SocketAddr, SocketAddr) = ("127.0.0.1:1111".parse().unwrap(), "127.0.0.1:2222".parse().unwrap());
        let mut page = Page::default();
        assert_eq!(page.takes(b"\x80picture"), None, "no page yet");
        page.sent(&stun([0, 1], 1), one);
        page.sent(&stun([0, 1], 2), other);
        assert_eq!(page.takes(&stun([1, 1], 1)), Some(one));
        assert_eq!(page.takes(&stun([1, 1], 2)), Some(other));
        page.sent(b"\x16hello", one);
        page.sent(&stun([0, 1], 3), other);
        assert_eq!(page.takes(b"\x80picture"), Some(one));
        assert_eq!(page.takes(&stun([0, 1], 9)), Some(one), "the host's own question");
        page.sent(b"\x16a new connection", other);
        assert_eq!(page.takes(b"\x80picture"), Some(other));
        for id in 0..=255 {
            page.sent(&stun([0, 1], id), one);
        }
        assert!(page.questions.len() <= QUESTIONS);
    }
}
