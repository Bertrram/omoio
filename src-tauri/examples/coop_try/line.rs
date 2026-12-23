//! A worse line between the two PCs, laid over this PC's own network: what
//! one side sends and what it hears are both late and lost as a line far away
//! would have them. The other side needs none.

use crate::net::{Chance, Lane, Way};
use omoio_lib::coop::path::Wire;
use omoio_lib::core::coop::address::Net;
use omoio_lib::core::coop::packet::DATA;
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

type Packet = (Vec<u8>, SocketAddr);

/// The line as it is now, which can be changed while it is used.
pub struct Line {
    wire: Arc<dyn Wire>,
    state: Mutex<State>,
    came: Condvar,
    flies: Condvar,
    stop: AtomicBool,
    /// When the first packet of the other PC came, by `clock`.
    pub first: AtomicU64,
    clock: fn() -> u64,
}

struct State {
    way: Way,
    chance: Chance,
    /// What is on its way out, and in.
    out: (Lane, VecDeque<(Instant, Packet)>),
    back: (Lane, VecDeque<(Instant, Packet)>),
    came: VecDeque<Packet>,
}

/// The end of the line that is given to the path. The line ends with it.
struct End(Arc<Line>);

impl Line {
    pub fn over(wire: Arc<dyn Wire>, way: Way, clock: fn() -> u64) -> (Arc<Line>, Arc<dyn Wire>) {
        let lane = || (Lane::new(), VecDeque::new());
        let state = State { way, chance: Chance::new(clock()), out: lane(), back: lane(), came: VecDeque::new() };
        let line = Arc::new(Line { wire, state: Mutex::new(state), came: Condvar::new(), flies: Condvar::new(), stop: AtomicBool::new(false), first: AtomicU64::new(0), clock });
        for work in [Line::listen, Line::deliver] {
            let line = line.clone();
            std::thread::spawn(move || work(&line));
        }
        (line.clone(), Arc::new(End(line)))
    }

    pub fn change(&self, way: Way) {
        self.state.lock().unwrap().way = way;
    }

    fn listen(&self) {
        let mut packet = [0; 2048];
        while !self.stop.load(Relaxed) {
            let Some((length, from)) = self.wire.receive(&mut packet) else { continue };
            if packet[0] >= DATA {
                let _ = self.first.compare_exchange(0, (self.clock)(), Relaxed, Relaxed);
            }
            let packet = (packet[..length].to_vec(), from);
            let mut state = self.state.lock().unwrap();
            let state = &mut *state;
            if state.way == Way::default() {
                state.came.push_back(packet);
                self.came.notify_one();
            } else if let Some(at) = state.back.0.carries(&state.way, &mut state.chance, length) {
                state.back.1.push_back((at, packet));
                self.flies.notify_one();
            }
        }
    }

    fn deliver(&self) {
        while !self.stop.load(Relaxed) {
            {
                let mut state = self.state.lock().unwrap();
                if state.out.1.is_empty() && state.back.1.is_empty() {
                    drop(self.flies.wait_timeout(state, Duration::from_millis(100)).unwrap());
                    continue;
                }
                let now = Instant::now();
                while let Some((_, (packet, to))) = state.out.1.pop_front_if(|(at, _)| *at <= now) {
                    self.wire.send(&packet, to);
                }
                while let Some((_, packet)) = state.back.1.pop_front_if(|(at, _)| *at <= now) {
                    state.came.push_back(packet);
                    self.came.notify_one();
                }
            }
            std::thread::sleep(Duration::from_micros(300));
        }
    }
}

impl Wire for End {
    fn send(&self, packet: &[u8], to: SocketAddr) {
        let mut state = self.0.state.lock().unwrap();
        let state = &mut *state;
        if state.way == Way::default() {
            self.0.wire.send(packet, to);
        } else if let Some(at) = state.out.0.carries(&state.way, &mut state.chance, packet.len()) {
            state.out.1.push_back((at, (packet.to_vec(), to)));
            self.0.flies.notify_one();
        }
    }

    fn receive(&self, into: &mut [u8]) -> Option<(usize, SocketAddr)> {
        let mut state = self.0.state.lock().unwrap();
        if state.came.is_empty() {
            state = self.0.came.wait_timeout(state, Duration::from_millis(250)).unwrap().0;
        }
        let (packet, from) = state.came.pop_front()?;
        into[..packet.len()].copy_from_slice(&packet);
        Some((packet.len(), from))
    }

    fn wake(&self) {
        self.0.came.notify_all();
    }

    fn port(&self) -> u16 {
        self.0.wire.port()
    }

    fn networks(&self) -> Vec<Net> {
        self.0.wire.networks()
    }
}

impl Drop for End {
    fn drop(&mut self) {
        self.0.stop.store(true, Relaxed);
        self.0.wire.wake();
        self.0.flies.notify_all();
    }
}
