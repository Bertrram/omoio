//! Playing with a friend over the internet: the parts with no input or output
//! of their own. The network, the capture and the windows are in `crate::coop`.
//!
//! The host's PC runs the game. The friend gets its picture and sound, and
//! sends a controller's state and figures. Two codes set it up (code.rs).
//! The players paste them to each other, or they go sealed through a small
//! server of Omoio's that both PCs reach with a short code (short.rs,
//! meet.rs). Once the two are connected, no server has any part in it.
//!
//! What is read here comes from another PC. Nothing in it may stop Omoio,
//! which a panic does (`panic = "abort"`), so none of these modules may
//! unwrap or index into what it was sent.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

pub mod address;
pub mod code;
pub mod in_hand;
pub mod links;
pub mod meet;
pub mod packet;
pub mod pad;
pub mod rate;
pub mod repair;
pub mod short;
pub mod shown;
pub mod state;
pub mod stopped;
pub mod turns;
pub mod words;
pub mod xbox_report;

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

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

/// HMAC-SHA256 of `what`, for the caller to finish or to check another by.
fn signed<const N: usize>(key: &[u8; N], what: &[u8]) -> Hmac<Sha256> {
    // HMAC fills a key shorter than its block up with zeros. Doing that here
    // leaves nothing that can fail.
    const { assert!(N <= 64) };
    let mut block = hmac::digest::Key::<Hmac<Sha256>>::default();
    block.iter_mut().zip(key).for_each(|(to, from)| *to = *from);
    let mut mac = Hmac::new(&block);
    mac.update(what);
    mac
}

/// `text` from another PC as it may be shown: no control characters, none
/// that turn the writing round and none that can't be seen, and no longer
/// than both limits allow.
fn shown(text: &str, characters: usize, bytes: usize) -> String {
    let mut clean = String::new();
    // Looks no further than a text of the right length can need.
    for c in text.chars().take(characters * 16).filter(|c| !c.is_control() && !unseen(*c)).skip_while(|c| c.is_whitespace()).take(characters) {
        if clean.len() + c.len_utf8() > bytes {
            break;
        }
        clean.push(c);
    }
    clean.truncate(clean.trim_end().len());
    clean
}

/// The characters Unicode says to show nothing for
/// (Default_Ignorable_Code_Point, DerivedCoreProperties.txt), which are also
/// where the ones that turn the writing round are, with the line and
/// paragraph separators, the interlinear marks and the empty Braille cell.
fn unseen(c: char) -> bool {
    matches!(u32::from(c),
        0xAD | 0x34F | 0x61C | 0x115F..=0x1160 | 0x17B4..=0x17B5 | 0x180B..=0x180F | 0x200B..=0x200F
        | 0x2028..=0x202E | 0x2060..=0x206F | 0x2800 | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0
        | 0xFFF0..=0xFFFB | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0000..=0xE0FFF)
}

/// Numbers for tests that should be the same every run.
#[cfg(test)]
struct Chance(u64);

#[cfg(test)]
impl Chance {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}
