//! The way between the two PCs. It owns the only socket that reaches outside
//! this PC: it finds the addresses this PC can be reached at, opens the way
//! through both routers, repairs loss, measures the line and moves to a new
//! address when the network changes. What it sends is laid out in
//! core/coop/packet.rs.

#![expect(unused_variables, reason = "the bodies marked todo")]

use crate::core::coop::code::{Place, Router};
use crate::core::coop::rate::Line;
use crate::core::coop::Side;
use std::net::SocketAddr;
use std::sync::mpsc::Receiver;

/// Where this PC can be reached.
pub struct Found {
    pub at: Vec<SocketAddr>,
    pub router: Router,
}

/// What comes over the path.
pub enum Heard {
    /// A packet of WebRTC's own, from the address the signed probe proved.
    Packet(Vec<u8>),
    /// The other side's name and password for connection `epoch`.
    Setup { epoch: u16, ufrag: String, pass: String },
    /// The way is open, or open again.
    Up { rtt_us: u32 },
    Down,
    Line(Line),
    Bye,
}

pub struct Path {}

impl Path {
    /// Opens the socket and finds this PC's addresses. Nothing goes to the
    /// other PC until `reach`.
    pub fn open(place: Place) -> Result<(Path, Found, Receiver<Heard>), String> {
        todo!()
    }

    /// Starts opening the way to the other PC, which said it is at one of
    /// `at`. `side` is this PC's.
    pub fn reach(&self, key: [u8; 32], side: Side, at: &[SocketAddr]) {
        todo!()
    }

    /// Sends one packet alone: sound, the pad, or one of WebRTC's own.
    pub fn send(&self, packet: &[u8]) {
        todo!()
    }

    /// Sends the packets of one frame with repair packets among them, one to
    /// every `k`.
    pub fn send_frame(&self, packets: Vec<Vec<u8>>, k: usize) {
        todo!()
    }

    /// Tells the other side this side's name and password for connection
    /// `epoch`, until it has them.
    pub fn setup(&self, epoch: u16, ufrag: &str, pass: &str) {
        todo!()
    }

    /// Tells the other side this one is leaving.
    pub fn bye(&self) {
        todo!()
    }
}
