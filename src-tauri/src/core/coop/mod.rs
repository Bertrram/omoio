//! Playing with a friend over the internet: the parts with no input or output
//! of their own. The network, the capture and the windows are in `crate::coop`.
//!
//! The host's PC runs the game. The friend gets its picture and sound, and
//! sends a controller's state and figures. Two pasted codes set it up
//! (code.rs); no server of Omoio's has any part in it.
//!
//! What is read here comes from another PC. Nothing in it may stop Omoio,
//! which a panic does (`panic = "abort"`), so none of these modules may
//! unwrap or index into what it was sent.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

pub mod address;
pub mod code;
pub mod packet;
pub mod pad;
pub mod rate;
pub mod repair;
pub mod words;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod vectors;

/// Whose PC this is, or whose a packet came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Side {
    /// Runs the game.
    Host = 1,
    /// Sees it and plays along as player 2.
    Friend = 2,
}
