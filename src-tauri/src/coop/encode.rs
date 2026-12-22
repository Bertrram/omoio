//! Turns the game's picture into H.264 with the graphics card's encoder, or
//! Windows' own when there is none.

/// One encoded picture, as an H.264 byte stream (Annex B).
pub struct Encoded {
    pub bytes: Vec<u8>,
    /// When it was captured, in microseconds by this PC's performance counter.
    pub at_us: u64,
    /// Whether it can be shown without the pictures before it.
    pub key: bool,
}
