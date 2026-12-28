// The Linux half of start_errors.rs, taken into it with `include!`: Cemu's
// message boxes, found, read and answered over AT-SPI (portal_linux.rs). The
// words Cemu uses and what each means are start_errors.rs' own.

use crate::backends::qt::out_of_sight;
use crate::win_types::HWND;

/// Whether a window is a message of Cemu's, rather than a window the portal
/// opens.
fn is_box(window: HWND) -> bool {
    is_message(window, &portal::OWN_WINDOWS)
}

fn buttons(message: HWND) -> usize {
    portal::message(message).map_or(0, |message| message.buttons)
}

/// All a message says.
fn read(message: HWND) -> String {
    portal::message(message).map(|message| message.said).unwrap_or_default()
}

/// Answers No to Cemu's question, by the words Cemu gives that button in
/// English, which it speaks in Omoio.
fn say_no(message: HWND) {
    out_of_sight(message);
    portal::answer(message, CACHE_ANSWER);
}
