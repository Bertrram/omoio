//! Mends lost packets without asking for them again, which would take a trip
//! there and back. With every few packets goes one more, the XOR of them
//! all, and any one of them can be made again from the rest. How both kinds
//! are laid out is in packet.rs.
//!
//! No input or output, and no clock.

#![expect(unused_variables, reason = "the bodies marked todo")]

/// Puts repair packets into what is sent.
#[derive(Default)]
pub struct Guard {}

impl Guard {
    /// `packets`, which are one frame, ready to send: each in an envelope,
    /// and one repair packet for every group. There are as many groups as it
    /// takes for none to have more than `k` packets, and the packets are
    /// dealt out over them in turn, so two lost in a row are in different
    /// groups. A group ends with its frame, so nothing waits for the next.
    /// The packets come first, in their order, then the repair packets by
    /// group. Groups are numbered from 0 and go round after 65,535.
    ///
    /// With `k` 0 the packets go alone, for sound and the pad, each a group of
    /// its own.
    pub fn frame(&mut self, packets: Vec<Vec<u8>>, k: usize) -> Vec<Vec<u8>> {
        todo!()
    }
}

/// Takes them out again.
#[derive(Default)]
pub struct Mender {}

impl Mender {
    /// What `packet` gives: nothing, what was in it, or that and one more it
    /// mended.
    pub fn take(&mut self, packet: &[u8]) -> Vec<Vec<u8>> {
        todo!()
    }
}
