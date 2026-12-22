//! Which addresses Omoio may send to when a code names them. A code comes
//! from someone else, so it must never turn Omoio on this PC, its router or
//! another machine in the home.

#![expect(unused_variables, reason = "the bodies marked todo")]

use super::code::Place;
use std::net::{IpAddr, SocketAddr};

/// One network this PC is on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Net {
    pub ip: IpAddr,
    /// How many bits of `ip` are the network's.
    pub prefix: u8,
    pub gateway: Option<IpAddr>,
}

/// Whether Omoio may send to `at`. Never loopback, multicast, link-local or
/// a port under 1024. Elsewhere only a public address, at home only one on
/// a network in `mine`, and never its router.
pub fn allowed(at: SocketAddr, place: Place, mine: &[Net]) -> bool {
    todo!()
}
