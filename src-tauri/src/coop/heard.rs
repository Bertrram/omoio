//! What the path has heard and the session hasn't taken yet.
//!
//! The session may be busy for seconds, putting a figure on or ending, and
//! what waits here comes from another PC. So it can't pile up: of the reports
//! on the line one waits at most, and of the packets as many as WebRTC would
//! take. The rest comes a few times a minute, and none of it is ever left out.

use crate::core::coop::rate::Line;
use std::collections::VecDeque;
use std::sync::mpsc::{RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// What comes over the path.
pub enum Heard {
    /// A packet of WebRTC's own, from the address the signed probe proved.
    Packet(Vec<u8>),
    /// The other side's name and password for connection `epoch`.
    Setup { epoch: u16, ufrag: String, pass: String },
    /// The way is open, or open again.
    Up { rtt_us: u32 },
    Down,
    Line(Line),
    Bye,
    /// The other side holds the session at rest.
    Rests,
    /// The friend asks to come back into it.
    Again,
}

/// How many packets wait at most.
const PACKETS: usize = 512;

#[derive(Default)]
struct Waiting {
    heard: VecDeque<Heard>,
    packets: usize,
    over: bool,
}

#[derive(Default)]
struct Queue {
    waiting: Mutex<Waiting>,
    came: Condvar,
}

impl Queue {
    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The path's end.
#[derive(Default)]
pub(super) struct Says(Arc<Queue>);

/// The session's end. It works as the receiver of a channel does.
pub struct Hears(Arc<Queue>);

impl Says {
    pub fn hears(&self) -> Hears {
        Hears(self.0.clone())
    }

    pub fn say(&self, heard: Heard) {
        let mut waiting = self.0.waiting();
        match heard {
            Heard::Packet(_) if waiting.packets >= PACKETS => return,
            Heard::Packet(_) => waiting.packets += 1,
            // Each says how the trip changed since the one before, so the
            // change in one that is replaced isn't lost.
            Heard::Line(new) => {
                if let Some(Heard::Line(old)) = waiting.heard.iter_mut().find(|heard| matches!(heard, Heard::Line(_))) {
                    *old = Line { delay_up_us: old.delay_up_us.saturating_add(new.delay_up_us), ..new };
                    return;
                }
            }
            // Said for as long as it is so.
            Heard::Rests if waiting.heard.iter().any(|heard| matches!(heard, Heard::Rests)) => return,
            Heard::Again if waiting.heard.iter().any(|heard| matches!(heard, Heard::Again)) => return,
            _ => {}
        }
        waiting.heard.push_back(heard);
        self.0.came.notify_one();
    }
}

impl Drop for Says {
    fn drop(&mut self) {
        self.0.waiting().over = true;
        self.0.came.notify_all();
    }
}

impl Hears {
    pub fn recv_timeout(&self, within: Duration) -> Result<Heard, RecvTimeoutError> {
        self.next(Some(within))
    }

    pub fn try_recv(&self) -> Result<Heard, TryRecvError> {
        self.next(Some(Duration::ZERO)).map_err(|why| match why {
            RecvTimeoutError::Timeout => TryRecvError::Empty,
            RecvTimeoutError::Disconnected => TryRecvError::Disconnected,
        })
    }

    /// Everything that comes, until the path is gone.
    pub fn iter(&self) -> impl Iterator<Item = Heard> + '_ {
        std::iter::from_fn(|| self.next(None).ok())
    }

    fn next(&self, within: Option<Duration>) -> Result<Heard, RecvTimeoutError> {
        let until = within.map(|within| Instant::now() + within);
        let mut waiting = self.0.waiting();
        loop {
            if let Some(heard) = waiting.heard.pop_front() {
                waiting.packets -= usize::from(matches!(heard, Heard::Packet(_)));
                return Ok(heard);
            }
            if waiting.over {
                return Err(RecvTimeoutError::Disconnected);
            }
            let left = until.map_or(Duration::MAX, |until| until.saturating_duration_since(Instant::now()));
            if left.is_zero() {
                return Err(RecvTimeoutError::Timeout);
            }
            waiting = self.0.came.wait_timeout(waiting, left.min(Duration::from_secs(60))).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn what_no_one_takes_never_piles_up_and_nothing_that_matters_is_left_out() {
        let says = Says::default();
        let hears = says.hears();
        says.say(Heard::Up { rtt_us: 5 });
        for turn in 0..100_000 {
            says.say(Heard::Line(Line { lost: 0.0, mended: 0.0, delay_up_us: 2, kbps: turn }));
            says.say(Heard::Packet(vec![0; 40]));
        }
        says.say(Heard::Setup { epoch: 2, ufrag: "abcd".into(), pass: "pass".into() });
        says.say(Heard::Down);
        says.say(Heard::Bye);
        assert_eq!(hears.0.waiting().heard.len(), PACKETS + 5);
        assert!(matches!(hears.recv_timeout(Duration::ZERO), Ok(Heard::Up { rtt_us: 5 })));
        let Ok(Heard::Line(line)) = hears.try_recv() else { panic!("a report") };
        assert_eq!((line.kbps, line.delay_up_us), (99_999, 200_000), "the newest, with the whole change in the trip");
        for _ in 0..PACKETS {
            assert!(matches!(hears.try_recv(), Ok(Heard::Packet(_))));
        }
        assert!(matches!(hears.try_recv(), Ok(Heard::Setup { epoch: 2, .. })));
        assert!(matches!(hears.try_recv(), Ok(Heard::Down)));
        assert!(matches!(hears.try_recv(), Ok(Heard::Bye)));
        assert_eq!(hears.try_recv().err(), Some(TryRecvError::Empty));
        says.say(Heard::Packet(Vec::new()));
        drop(says);
        assert_eq!(hears.iter().count(), 1, "what came before the end is still there after it");
        assert_eq!(hears.recv_timeout(Duration::from_secs(5)).err(), Some(RecvTimeoutError::Disconnected));
    }

    #[test]
    fn a_session_at_rest_said_all_evening_waits_once() {
        let says = Says::default();
        let hears = says.hears();
        for _ in 0..1_000 {
            says.say(Heard::Rests);
            says.say(Heard::Again);
        }
        assert!(matches!(hears.try_recv(), Ok(Heard::Rests)));
        says.say(Heard::Rests);
        assert!(matches!(hears.try_recv(), Ok(Heard::Again)));
        assert!(matches!(hears.try_recv(), Ok(Heard::Rests)), "said again once it was taken");
        assert_eq!(hears.try_recv().err(), Some(TryRecvError::Empty));
    }
}
