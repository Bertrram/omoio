//! The Linux half of sound.rs: the sound the emulator makes, through
//! PulseAudio's API, which PipeWire answers as well.
//!
//! Every stream a program plays is a "sink input", and PulseAudio can record
//! one of them alone from the monitor of the sink it plays on. So the streams
//! of the emulator's process, and of what it started, are each recorded and
//! added together. Streams come and go, and move to another sink when the
//! default device changes, and each recording follows. With none there is
//! silence.
//!
//! A web browser the emulator opened is left out, with everything under it, so
//! a friend never hears what the host then plays in it.

use super::{encoder, PACKET, PACKET_US};
use crate::coop::peer::Out;
use crate::coop::{clock_us, Running, Trouble};
use libpulse_binding as pulse;
use opus::Encoder;
use pulse::callbacks::ListResult;
use pulse::context::subscribe::InterestMaskSet;
use pulse::context::{Context, FlagSet as ContextFlags, State as ContextState};
use pulse::def::BufferAttr;
use pulse::mainloop::standard::Mainloop;
use pulse::sample::{Format, Spec};
use pulse::stream::{FlagSet as StreamFlags, PeekResult, State as StreamState, Stream};
use pulse::time::MicroSeconds;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A stream is played once this much of it is here, so that the small
/// unevenness of its pieces leaves no hole. In samples, both sides: 20 ms.
const START: usize = 2 * PACKET;
/// More than this waiting is dropped from the front, or a sound card whose
/// clock runs fast would make all of it later and later: 60 ms.
const MOST: usize = 6 * PACKET;
/// Without word of anything new the streams are looked at this often.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// Between two tries to reach the sound server.
const AGAIN: Duration = Duration::from_millis(500);
/// Said to be silent once this many tries in a row have failed.
const AT_FIRST: u32 = 6;
/// How long the server gets to answer.
const ANSWERS_IN: Duration = Duration::from_secs(1);
/// A hole larger than this, as after the PC slept, isn't filled.
const HOLE_US: u64 = 1_000_000;

/// Programs whose sound is never sent, by the name of their process.
const BROWSERS: [&str; 14] = [
    "firefox",
    "firefox-esr",
    "firefox-bin",
    "chrome",
    "chromium",
    "chromium-browse",
    "brave",
    "opera",
    "vivaldi-bin",
    "msedge",
    "librewolf",
    "waterfox",
    "epiphany",
    "falkon",
];

/// Sends the sound process `pid` makes to `out`, in Opus: 48 kHz stereo, a
/// packet every 10 ms, silence too. Each packet's time is exactly 10 ms after
/// the one before, but for a leap forward when the PC slept.
///
/// `Err` when there is nothing to record. A sound server that doesn't answer,
/// or that goes away, only makes it silent, and is tried again until it works.
/// `silent` is told once it has failed for some seconds.
pub fn sound(pid: u32, out: Arc<dyn Out>, silent: impl Fn() + Send + 'static) -> Result<Running, Trouble> {
    let emulator = (pid > 1).then(|| crate::process_watch::pidfd(pid)).flatten().ok_or(Trouble::NoSound)?;
    let encoder = encoder().map_err(|_| Trouble::NoSound)?;
    Ok(Running::start(move |stop| {
        crate::coop::capture::go_first();
        listen(pid, &emulator, encoder, &*out, &silent, stop);
    }))
}

/// A connection to the sound server, worked by the thread that has it.
struct Server {
    // Before the loop it works on, which is let go of after it.
    context: Context,
    mainloop: Mainloop,
}

impl Server {
    fn connect() -> Option<Server> {
        let mainloop = Mainloop::new()?;
        let mut context = Context::new(&mainloop, "Omoio")?;
        context.connect(None, ContextFlags::NOAUTOSPAWN, None).ok()?;
        let mut server = Server { mainloop, context };
        let until = Instant::now() + ANSWERS_IN;
        loop {
            server.turn(Duration::from_millis(5))?;
            match server.context.get_state() {
                ContextState::Ready => return Some(server),
                ContextState::Failed | ContextState::Terminated => return None,
                _ if Instant::now() >= until => return None,
                _ => {}
            }
        }
    }

    /// Does what there is to do, waiting `at_most` for something. `None` once
    /// the connection has gone.
    fn turn(&mut self, at_most: Duration) -> Option<()> {
        self.mainloop.prepare(Some(MicroSeconds(at_most.as_micros() as u64))).ok()?;
        self.mainloop.poll().ok()?;
        self.mainloop.dispatch().ok()?;
        (!matches!(self.context.get_state(), ContextState::Failed | ContextState::Terminated)).then_some(())
    }

    /// Waits until `done`, for as long as an answer may take.
    fn wait(&mut self, done: &Cell<bool>) -> Option<()> {
        let until = Instant::now() + ANSWERS_IN;
        while !done.get() {
            if Instant::now() >= until {
                return None;
            }
            self.turn(Duration::from_millis(2))?;
        }
        Some(())
    }

    /// Every stream that is playing: its number, its sink's and its process's.
    fn playing(&mut self) -> Option<Vec<(u32, u32, u32)>> {
        let (found, done) = (Rc::new(RefCell::new(Vec::new())), Rc::new(Cell::new(false)));
        let (into, over) = (found.clone(), done.clone());
        let asked = self.context.introspect().get_sink_input_info_list(move |one| match one {
            ListResult::Item(input) => {
                let pid = input.proplist.get_str("application.process.id").and_then(|pid| pid.parse().ok());
                if let Some(pid) = pid {
                    into.borrow_mut().push((input.index, input.sink, pid));
                }
            }
            _ => over.set(true),
        });
        let answered = self.wait(&done);
        drop(asked);
        answered?;
        let all = std::mem::take(&mut *found.borrow_mut());
        Some(all)
    }

    /// What records sink `sink`: the name of its monitor.
    fn monitor_of(&mut self, sink: u32) -> Option<String> {
        let (found, done) = (Rc::new(RefCell::new(None)), Rc::new(Cell::new(false)));
        let (into, over) = (found.clone(), done.clone());
        let asked = self.context.introspect().get_sink_info_by_index(sink, move |one| match one {
            ListResult::Item(sink) => *into.borrow_mut() = sink.monitor_source_name.as_ref().map(|name| name.to_string()),
            _ => over.set(true),
        });
        let answered = self.wait(&done);
        drop(asked);
        answered?;
        let name = found.borrow_mut().take();
        name
    }

    /// The name of the default sink, `None` inside for none at all.
    fn default_sink(&mut self) -> Option<Option<String>> {
        let (found, done) = (Rc::new(RefCell::new(None)), Rc::new(Cell::new(false)));
        let (into, over) = (found.clone(), done.clone());
        let asked = self.context.introspect().get_server_info(move |server| {
            // PipeWire and PulseAudio name their stand-in for no device so.
            *into.borrow_mut() =
                server.default_sink_name.as_ref().map(|name| name.to_string()).filter(|name| name != "auto_null");
            over.set(true);
        });
        let answered = self.wait(&done);
        drop(asked);
        answered?;
        let name = found.borrow_mut().take();
        Some(name)
    }

    /// A recording of stream `input`, which plays on `sink`.
    fn record(&mut self, input: u32, sink: u32) -> Option<Stream> {
        let monitor = self.monitor_of(sink)?;
        let spec = Spec { format: Format::F32le, rate: super::RATE, channels: 2 };
        let mut stream = Stream::new(&mut self.context, "a friend hears the game", &spec, None)?;
        stream.set_monitor_stream(input).ok()?;
        // Pieces of 10 ms.
        let piece = (PACKET * size_of::<f32>()) as u32;
        let buffer = BufferAttr { maxlength: u32::MAX, tlength: u32::MAX, prebuf: u32::MAX, minreq: u32::MAX, fragsize: piece };
        let flags = StreamFlags::ADJUST_LATENCY | StreamFlags::DONT_MOVE;
        stream.connect_record(Some(&monitor), Some(&buffer), flags).ok()?;
        Some(stream)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.context.disconnect();
    }
}

/// The default sound device of this PC, asked again and again, for the log.
pub struct Outputs(Option<Server>);

impl Outputs {
    pub fn new() -> Outputs {
        Outputs(Server::connect())
    }

    /// Its name, or `None` while there is none or no sound server.
    pub fn now(&mut self) -> Option<String> {
        if self.0.is_none() {
            self.0 = Server::connect();
        }
        let found = self.0.as_mut()?.default_sink();
        if found.is_none() {
            self.0 = None;
        }
        found.flatten()
    }
}

/// Which process started process `pid`, and what it is called.
fn parent_of(pid: u32) -> Option<(u32, String)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // "pid (name) state parent ...", where the name may hold anything.
    let (start, rest) = stat.rsplit_once(") ")?;
    let name = start.split_once(" (")?.1.to_string();
    Some((rest.split(' ').nth(1)?.parse().ok()?, name))
}

/// Whether the sound of process `pid` is the game's: it is the emulator or was
/// started by it, and no browser lies between.
fn is_the_games(emulator: u32, pid: u32, parent_of: impl Fn(u32) -> Option<(u32, String)>) -> bool {
    let mut at = pid;
    // Far deeper than any program starts another.
    for _ in 0..64 {
        if at == emulator {
            return true;
        }
        let Some((parent, name)) = parent_of(at) else { return false };
        if BROWSERS.contains(&name.as_str()) || parent <= 1 {
            return false;
        }
        at = parent;
    }
    false
}

/// One stream's sound that waits to be mixed.
#[derive(Default)]
struct Waiting {
    sound: VecDeque<f32>,
    playing: bool,
}

/// Adds the streams' sound together, 10 ms at a time.
#[derive(Default)]
struct Mixer {
    streams: HashMap<u32, Waiting>,
}

impl Mixer {
    fn hear(&mut self, stream: u32, sound: impl Iterator<Item = f32>) {
        let waiting = self.streams.entry(stream).or_default();
        waiting.sound.extend(sound);
        let over = waiting.sound.len().saturating_sub(MOST);
        waiting.sound.drain(..over);
    }

    fn keep(&mut self, streams: &HashMap<u32, Recording>) {
        self.streams.retain(|stream, _| streams.contains_key(stream));
    }

    /// The next 10 ms, silence where nothing waits.
    fn next(&mut self) -> [f32; PACKET] {
        let mut all = [0.0; PACKET];
        for waiting in self.streams.values_mut() {
            waiting.playing |= waiting.sound.len() >= START;
            if !waiting.playing {
                continue;
            }
            // One that has run out begins again from a little ahead.
            waiting.playing = waiting.sound.len() >= PACKET;
            let take = waiting.sound.len().min(PACKET);
            for (into, sound) in all.iter_mut().zip(waiting.sound.drain(..take)) {
                *into += sound;
            }
        }
        all.iter_mut().for_each(|sound| *sound = sound.clamp(-1.0, 1.0));
        all
    }
}

/// The recording of one stream.
struct Recording {
    sink: u32,
    stream: Stream,
}

impl Drop for Recording {
    fn drop(&mut self) {
        let _ = self.stream.disconnect();
    }
}

/// The server and what is recorded on it. The recordings go first.
struct Listening {
    recordings: HashMap<u32, Recording>,
    server: Server,
    changed: Rc<Cell<bool>>,
    looked: Instant,
}

impl Listening {
    fn start() -> Option<Listening> {
        let mut server = Server::connect()?;
        let changed = Rc::new(Cell::new(true));
        let told = changed.clone();
        server.context.set_subscribe_callback(Some(Box::new(move |_, _, _| told.set(true))));
        server.context.subscribe(InterestMaskSet::SINK_INPUT, |_| {});
        Some(Listening { recordings: HashMap::new(), server, changed, looked: Instant::now() })
    }

    /// Records each stream of the game's that plays now, and no other.
    fn follow(&mut self, emulator: u32) -> Option<()> {
        self.changed.set(false);
        self.looked = Instant::now();
        let playing: HashMap<u32, u32> = self
            .server
            .playing()?
            .into_iter()
            .filter(|&(_, _, pid)| is_the_games(emulator, pid, parent_of))
            .map(|(input, sink, _)| (input, sink))
            .collect();
        self.recordings.retain(|input, recording| {
            let alive = matches!(recording.stream.get_state(), StreamState::Creating | StreamState::Ready);
            alive && playing.get(input) == Some(&recording.sink)
        });
        for (input, sink) in playing {
            if let std::collections::hash_map::Entry::Vacant(free) = self.recordings.entry(input) {
                    if let Some(stream) = self.server.record(input, sink) {
                    free.insert(Recording { sink, stream });
                }
            }
        }
        Some(())
    }

    /// Takes what each recording has heard.
    fn hear(&mut self, mixer: &mut Mixer) {
        mixer.keep(&self.recordings);
        for (input, recording) in &mut self.recordings {
            if recording.stream.get_state() != StreamState::Ready {
                continue;
            }
            loop {
                match recording.stream.peek() {
                    Ok(PeekResult::Data(bytes)) => {
                        let sound = bytes.chunks_exact(4).filter_map(|four| four.try_into().ok()).map(f32::from_le_bytes);
                        mixer.hear(*input, sound);
                    }
                    Ok(PeekResult::Hole(bytes)) => mixer.hear(*input, std::iter::repeat_n(0.0, bytes / 4)),
                    Ok(PeekResult::Empty) | Err(_) => break,
                }
                if recording.stream.discard().is_err() {
                    break;
                }
            }
        }
    }
}

/// Records the emulator and sends what is heard until `stop`, or until the
/// emulator has ended.
fn listen(
    pid: u32,
    emulator: &std::os::fd::OwnedFd,
    mut encoder: Encoder,
    out: &dyn Out,
    silent: &dyn Fn(),
    stop: &AtomicBool,
) {
    let mut listening: Option<Listening> = None;
    let (mut tries, mut next_try) = (0_u32, Instant::now());
    let mut mixer = Mixer::default();
    // When the next packet is due.
    let mut due = clock_us() + PACKET_US;
    let mut packet = [0; 1_000];
    while !stop.load(Ordering::Relaxed) && !crate::process_watch::ends_within(emulator, 0) {
        if listening.is_none() && Instant::now() >= next_try {
            listening = Listening::start();
            if listening.is_none() {
                tries = tries.saturating_add(1);
                next_try = Instant::now() + if tries < AT_FIRST { AGAIN } else { AGAIN * 10 };
                if tries == 1 {
                    crate::omoio_log::line("the game's sound can't be recorded yet: no sound server answers");
                }
                if tries == AT_FIRST {
                    silent();
                }
            } else {
                tries = 0;
            }
        }
        let wait = Duration::from_micros(due.saturating_sub(clock_us()).min(PACKET_US));
        let gone = match &mut listening {
            Some(open) => {
                let mut fine = open.server.turn(wait);
                if fine.is_some() && (open.changed.get() || open.looked.elapsed() >= LOOK_EVERY) {
                    fine = open.follow(pid);
                }
                open.hear(&mut mixer);
                fine.is_none()
            }
            None => {
                std::thread::sleep(wait);
                false
            }
        };
        if gone {
            listening = None;
            mixer = Mixer::default();
            next_try = Instant::now() + AGAIN;
        }
        let now = clock_us();
        if now > due + HOLE_US {
            due = now;
        }
        while due <= now {
            let sound = mixer.next();
            if let Some(opus) = encoder.encode_float(&sound, &mut packet).ok().and_then(|size| packet.get(..size)) {
                out.sound(opus, due - PACKET_US);
            }
            due += PACKET_US;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use opus::{Channels, Decoder};
    use std::process::{Child, Command, Stdio};
    use std::sync::Mutex;

    #[test]
    fn what_the_emulator_started_counts_and_a_browser_under_it_does_not() {
        let tree = |pid: u32| {
            let (parent, name) = match pid {
                10 => (1, "rpcs3"),
                11 => (10, "sh"),
                12 => (11, "paplay"),
                13 => (10, "firefox"),
                14 => (13, "Web Content"),
                20 => (1, "spotify"),
                _ => return None,
            };
            Some((parent, name.to_string()))
        };
        for (pid, the_games) in [(10, true), (11, true), (12, true), (13, false), (14, false), (20, false), (99, false)] {
            assert_eq!(is_the_games(10, pid, tree), the_games, "{pid}");
        }
    }

    #[test]
    fn a_process_is_told_apart_by_who_started_it() {
        let (parent, name) = parent_of(std::process::id()).unwrap();
        assert!(parent > 0 && !name.is_empty());
        assert!(is_the_games(parent, std::process::id(), parent_of));
    }

    #[test]
    fn streams_are_added_together_and_silence_fills_what_is_missing() {
        let mut mixer = Mixer::default();
        assert_eq!(mixer.next(), [0.0; PACKET]);
        mixer.hear(1, [0.25; PACKET].into_iter());
        assert_eq!(mixer.next(), [0.0; PACKET], "it waits for a little more");
        mixer.hear(1, [0.25; PACKET].into_iter());
        mixer.hear(2, [0.5; 2 * PACKET].into_iter());
        assert_eq!(mixer.next(), [0.75; PACKET]);
        assert_eq!(mixer.next(), [0.75; PACKET]);
        assert_eq!(mixer.next(), [0.0; PACKET]);
        mixer.hear(1, [0.9; 2 * PACKET].into_iter());
        mixer.hear(2, [0.9; 2 * PACKET].into_iter());
        assert_eq!(mixer.next(), [1.0; PACKET], "no louder than there is");
        mixer.hear(3, std::iter::repeat_n(0.1, 100 * PACKET));
        assert_eq!(mixer.streams[&3].sound.len(), MOST, "never far behind");
    }

    #[test]
    fn a_process_that_is_not_there_has_no_sound() {
        let out = Arc::new(Heard::default());
        assert_eq!(sound(0, out.clone(), || ()).err(), Some(Trouble::NoSound));
        assert_eq!(sound(u32::MAX - 7, out, || ()).err(), Some(Trouble::NoSound));
    }

    #[derive(Default)]
    struct Heard(Mutex<Vec<(Vec<u8>, u64, u64)>>);

    impl Out for Heard {
        fn video(&self, _: crate::coop::encode::Encoded) {}

        fn sound(&self, opus: &[u8], at_us: u64) {
            self.0.lock().unwrap().push((opus.to_vec(), at_us, clock_us()));
        }
    }

    impl Heard {
        /// What came since the last call, decoded, one side of it.
        fn take(&self) -> Vec<f32> {
            let all = std::mem::take(&mut *self.0.lock().unwrap());
            for two in all.windows(2) {
                assert_eq!(two[1].1 - two[0].1, PACKET_US, "a hole");
            }
            let mut decoder = Decoder::new(super::super::RATE, Channels::Stereo).unwrap();
            let mut heard = Vec::new();
            for (opus, _, _) in &all {
                let mut out = [0.0; PACKET];
                decoder.decode_float(opus, &mut out, false).unwrap();
                heard.extend(out.iter().step_by(2));
            }
            let mut waits: Vec<_> = all.iter().map(|one| one.2.saturating_sub(one.1) as f32 / 1_000.0).collect();
            waits.sort_by(f32::total_cmp);
            if let (Some(half), Some(most)) = (waits.get(waits.len() / 2), waits.last()) {
                println!("{} packets, due to sent {half:.1} ms, {most:.1} at most", all.len());
            }
            heard
        }
    }

    /// How loud `hertz` is in `sound` (Goertzel's way).
    fn loud(sound: &[f32], hertz: f32) -> f32 {
        let (mut real, mut other) = (0.0, 0.0);
        for (at, value) in sound.iter().enumerate() {
            let phase = (at as f32 * hertz / 48_000.0).fract() * std::f32::consts::TAU;
            real += value * phase.cos();
            other += value * phase.sin();
        }
        2.0 * (real * real + other * other).sqrt() / sound.len().max(1) as f32
    }

    /// A tone in a file paplay plays, 30 seconds of it.
    fn tone(hertz: f32) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("omoio-tone-{hertz}-{}.wav", std::process::id()));
        let samples: Vec<u8> = (0..48_000 * 30)
            .flat_map(|at| {
                let value = ((at as f32 * hertz / 48_000.0).fract() * std::f32::consts::TAU).sin() * 8_000.0;
                let one = (value as i16).to_le_bytes();
                [one[0], one[1], one[0], one[1]]
            })
            .collect();
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + samples.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        for part in [16_u32.to_le_bytes(), [1, 0, 2, 0], 48_000_u32.to_le_bytes(), 192_000_u32.to_le_bytes(), [4, 0, 16, 0]] {
            wav.extend(part);
        }
        wav.extend(b"data");
        wav.extend((samples.len() as u32).to_le_bytes());
        wav.extend(samples);
        std::fs::write(&path, wav).unwrap();
        path
    }

    /// A program playing, ended with this.
    struct Player(Child);

    impl Player {
        /// paplay as the emulator, or with `under` a shell that starts it.
        fn start(file: &std::path::Path, under: bool, sink: Option<&str>) -> Player {
            let mut command = if under {
                let mut command = Command::new("sh");
                command.args(["-c", "paplay \"$@\"; true", "sh", "--latency-msec=50"]);
                command
            } else {
                let mut command = Command::new("paplay");
                command.arg("--latency-msec=50");
                command
            };
            if let Some(sink) = sink {
                command.args(["-d", sink]);
            }
            use std::os::unix::process::CommandExt;
            Player(command.arg(file).process_group(0).stdout(Stdio::null()).spawn().unwrap())
        }
    }

    impl Drop for Player {
        fn drop(&mut self) {
            // SAFETY: only numbers; the group is this child's own.
            unsafe { libc::kill(-(self.0.id() as i32), libc::SIGKILL) };
            let _ = self.0.wait();
        }
    }

    fn pactl(args: &[&str]) -> String {
        let out = Command::new("pactl").args(args).output().unwrap();
        assert!(out.status.success(), "pactl {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn pause(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    #[test]
    #[ignore = "needs a sound server of its own, and paplay"]
    fn one_programs_sound_and_its_childrens_is_heard_and_no_others() {
        let (ours, others) = (tone(440.0), tone(1_500.0));
        let other = Player::start(&others, false, None);
        for under in [false, true] {
            // A shell that waits, so the emulator is there before it plays.
            let mut emulator = Command::new("sh");
            let inner = if under { "sleep 1; paplay --latency-msec=50 \"$0\"; true" } else { "sleep 1; exec paplay --latency-msec=50 \"$0\"" };
            use std::os::unix::process::CommandExt;
            let emulator = Player(emulator.args(["-c", inner]).arg(&ours).process_group(0).spawn().unwrap());
            let out = Arc::new(Heard::default());
            let running = sound(emulator.0.id(), out.clone(), || panic!("it is there")).unwrap();
            pause(600);
            let quiet = out.take();
            assert!(quiet.len() > 20_000 && loud(&quiet, 440.0) < 0.01 && loud(&quiet, 1_500.0) < 0.01, "quiet before it plays");
            pause(1_200);
            out.take();
            pause(1_000);
            let heard = out.take();
            let (own, not) = (loud(&heard, 440.0), loud(&heard, 1_500.0));
            println!("under: {under}, ours {own:.3}, the other program's {not:.4}");
            assert!(own > 0.15, "{own}");
            assert!(not < 0.01, "{not}");
            drop(running);
        }
        drop(other);
    }

    #[test]
    #[ignore = "needs a sound server of its own, and paplay"]
    fn it_follows_streams_that_come_and_go_and_a_default_device_that_changes() {
        let second = pactl(&["load-module", "module-null-sink", "sink_name=second"]);
        let first = pactl(&["get-default-sink"]);
        let file = tone(440.0);
        // A shell that starts one player after another. A null sink can take
        // some seconds to show a new stream in its monitor.
        use std::os::unix::process::CommandExt;
        let script = "p='paplay --latency-msec=50'; sleep 2; $p \"$0\" & one=$!; sleep 9; kill $one; sleep 3; $p \"$0\"";
        let emulator = Player(Command::new("sh").args(["-c", script]).arg(&file).process_group(0).spawn().unwrap());
        let out = Arc::new(Heard::default());
        let running = sound(emulator.0.id(), out.clone(), || ()).unwrap();
        let mut outputs = Outputs::new();
        assert_eq!(outputs.now().as_deref(), Some(first.as_str()));
        let level = |what: &str, after: u64| {
            pause(after);
            out.take();
            pause(600);
            let level = loud(&out.take(), 440.0);
            println!("{what}: {level:.3}");
            level
        };
        assert!(level("nothing plays yet", 500) < 0.01);
        assert!(level("a stream has come", 4_000) > 0.15);
        pactl(&["set-default-sink", "second"]);
        for input in pactl(&["list", "short", "sink-inputs"]).lines() {
            pactl(&["move-sink-input", input.split_whitespace().next().unwrap(), "second"]);
        }
        assert_eq!(outputs.now().as_deref(), Some("second"));
        assert!(level("moved to the other device", 0) > 0.15);
        assert!(level("the stream has gone", 6_000) < 0.01);
        assert!(level("another has come, on the new device", 4_000) > 0.15);
        assert!(level("and it goes on", 500) > 0.15);
        drop((running, emulator));
        pactl(&["set-default-sink", &first]);
        pactl(&["unload-module", &second]);
    }
}
