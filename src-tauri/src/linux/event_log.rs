//! Linux has no log of Windows' to ask about an emulator that ended
//! (event_log.rs). How it ended says which signal ended it (process_watch.rs).

use std::time::SystemTime;

pub fn events_since(_since: SystemTime) -> Vec<String> {
    Vec::new()
}

pub fn wait_for_events(_started: SystemTime, _ended: SystemTime, _matches: impl Fn(&str) -> bool) -> Vec<String> {
    Vec::new()
}
