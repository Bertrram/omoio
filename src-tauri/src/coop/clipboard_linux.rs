//! The text on the X server's clipboard, asked of whoever holds it (ICCCM,
//! section 2).

use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, CreateWindowAux, WindowClass};
use x11rb::protocol::Event;

/// How long the program that holds it gets to answer.
const ANSWERS_IN: Duration = Duration::from_secs(1);
/// Longer than any code with a message around it, in words of four bytes.
const LONGEST: u32 = 64 * 1024 / 4;

pub fn text() -> Option<String> {
    let (conn, screen) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(screen)?.root;
    let atom = |name: &str| Some(conn.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom);
    let (clipboard, utf8, into) = (atom("CLIPBOARD")?, atom("UTF8_STRING")?, atom("OMOIO_PASTE")?);
    // A window of our own for the answer to go to, never shown.
    let window = conn.generate_id().ok()?;
    let aux = CreateWindowAux::new();
    conn.create_window(0, window, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &aux).ok()?.check().ok()?;
    conn.convert_selection(window, clipboard, utf8, into, x11rb::CURRENT_TIME).ok()?;
    conn.flush().ok()?;
    let until = Instant::now() + ANSWERS_IN;
    loop {
        match conn.poll_for_event().ok()? {
            // No property: nobody holds it, or what is held is no text.
            Some(Event::SelectionNotify(said)) if said.requestor == window => {
                if said.property == x11rb::NONE {
                    return None;
                }
                break;
            }
            Some(_) => {}
            None if Instant::now() >= until => return None,
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    let property = conn.get_property(true, window, into, AtomEnum::ANY, 0, LONGEST).ok()?.reply().ok()?;
    // Sent in pieces (INCR) is longer than any code.
    (property.type_ == utf8).then(|| String::from_utf8_lossy(&property.value).into_owned())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use x11rb::protocol::xproto::{EventMask, PropMode, SelectionNotifyEvent, SELECTION_NOTIFY_EVENT};
    use x11rb::wrapper::ConnectionExt as _;

    /// Holds the clipboard with `text` until `stop`, as another program does.
    fn hold(text: &'static str, ready: &AtomicBool, stop: &AtomicBool) {
        let (conn, screen) = x11rb::connect(None).unwrap();
        let root = conn.setup().roots[screen].root;
        let atom = |name: &str| conn.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom;
        let (clipboard, utf8) = (atom("CLIPBOARD"), atom("UTF8_STRING"));
        let window = conn.generate_id().unwrap();
        let aux = CreateWindowAux::new();
        conn.create_window(0, window, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &aux).unwrap();
        conn.set_selection_owner(window, clipboard, x11rb::CURRENT_TIME).unwrap();
        conn.flush().unwrap();
        ready.store(true, Ordering::SeqCst);
        while !stop.load(Ordering::SeqCst) {
            if let Some(Event::SelectionRequest(asked)) = conn.poll_for_event().unwrap() {
                conn.change_property8(PropMode::REPLACE, asked.requestor, asked.property, utf8, text.as_bytes()).unwrap();
                let said = SelectionNotifyEvent {
                    response_type: SELECTION_NOTIFY_EVENT,
                    sequence: 0,
                    time: asked.time,
                    requestor: asked.requestor,
                    selection: asked.selection,
                    target: asked.target,
                    property: asked.property,
                };
                conn.send_event(false, asked.requestor, EventMask::NO_EVENT, said).unwrap();
                conn.flush().unwrap();
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_code_another_program_copied_is_read() {
        let (ready, stop) = (AtomicBool::new(false), AtomicBool::new(false));
        std::thread::scope(|scope| {
            scope.spawn(|| hold("OMOIO-1234 é", &ready, &stop));
            while !ready.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(2));
            }
            let read = text();
            stop.store(true, Ordering::SeqCst);
            assert_eq!(read.as_deref(), Some("OMOIO-1234 é"));
        });
    }
}
