//! A game's picture isn't encoded on Linux yet (coop/encode.rs).

/// A picture as it is sent.
pub struct Encoded {
    pub bytes: Vec<u8>,
    pub at_us: u64,
    pub key: bool,
    pub k: usize,
}

pub fn makers() -> Vec<String> {
    Vec::new()
}
