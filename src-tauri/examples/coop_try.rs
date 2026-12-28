//! Playing with a friend without a game. Two of these, each on its own PC or
//! both on one, connect with a pasted invite and reply. The host's shows a
//! test picture in a window of its own, which is captured with its sound and
//! sent to the friend's, and the friend's controller, keyboard and a made-up
//! figure come back. It has its own app id and touches none of Omoio's data.
//! The page's folder is in the temp folder until the next start.
//!
//!   cargo run --release --example coop_try -- [what] ...
//!
//! | What | |
//! |---|---|
//! | (nothing) | for people |
//! | pair (line) (seconds) [soft or weak] | starts two, passes the codes between them and measures |
//! | cut (seconds) | the same, with the line gone that long |
//! | wrong (friend or host) | the same, where one of them isn't who the codes say |
//! | codes | changed, used and old codes, and a second person with the same invite |
//! | cost (seconds) [soft] | what capture and encoding cost the processor |
//! | far ... | one side alone, with the other on a PC elsewhere, see far.rs |
//!
//! The lines are in `line_named`. With `soft` the picture is encoded by
//! Windows and not by the graphics card, and with `weak` the page has no
//! graphics card to decode it with.
//!
//! On Linux it is another program, coop_try/linux.rs, which plays the host's
//! side and the friend's in one, with no page.

#![windows_subsystem = "windows"]

#[cfg(windows)]
#[path = "coop_try/windows.rs"]
mod system;
#[cfg(target_os = "linux")]
#[path = "coop_try/linux.rs"]
mod system;

fn main() {
    system::main();
}
