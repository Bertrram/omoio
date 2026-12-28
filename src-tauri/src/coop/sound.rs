//! Captures the sound of the emulator's process, and of no other, and sends it
//! on in Opus.
//!
//! Windows can record what one process plays (process loopback). It takes the
//! programs that process started along with it, such as a browser opened from
//! the emulator's own menu, and there is no way to ask for less. So while one
//! of those runs, silence is sent instead.
//!
//! Linux records each stream of the emulator's apart (sound_linux.rs). The
//! Opus encoder and the packets are the same on both.

#[cfg(windows)]
use super::peer::Out;
#[cfg(windows)]
use super::{Running, Trouble};
#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::mem::ManuallyDrop;
#[cfg(windows)]
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(windows)]
use std::sync::{mpsc, Arc};
#[cfg(windows)]
use std::time::{Duration, Instant};
#[cfg(windows)]
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
#[cfg(windows)]
use windows::core::{w, IUnknown, IUnknown_Vtbl, Interface, GUID, HRESULT};
#[cfg(windows)]
use windows::Win32::Foundation::{E_FAIL, E_NOINTERFACE, HANDLE, S_OK, WAIT_TIMEOUT};
#[cfg(windows)]
use windows::Win32::Media::Audio::{
    ActivateAudioInterfaceAsync, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Vtbl, IAudioCaptureClient, IAudioClient, AUDCLNT_BUFFERFLAGS_SILENT,
    AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
    VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVEFORMATEX,
};
#[cfg(windows)]
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
#[cfg(windows)]
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
#[cfg(windows)]
use windows::Win32::System::Com::{CoInitializeEx, IAgileObject, BLOB, COINIT_MULTITHREADED};
#[cfg(windows)]
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
#[cfg(windows)]
use windows::Win32::System::ProcessStatus::K32EnumProcesses;
#[cfg(windows)]
use windows::Win32::System::Threading::{
    AvSetMmThreadCharacteristicsW, CreateEventW, OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
};
#[cfg(windows)]
use windows::Win32::System::Variant::VT_BLOB;
use opus::{Application, Bitrate, Channels, Encoder};
#[cfg(target_os = "linux")]
#[path = "sound_linux.rs"]
mod system;
#[cfg(target_os = "linux")]
pub use system::{sound, Outputs};

const RATE: u32 = 48_000;
/// 10 ms in stereo.
const PACKET: usize = 960;
const PACKET_US: u64 = 10_000;
const BITS: i32 = 128_000;

#[cfg(windows)]
/// How long Windows may take to begin a recording. Ending the session waits
/// for this thread, and has three seconds in all.
const OPENING: Duration = Duration::from_secs(1);
#[cfg(windows)]
/// Between two tries, at first and once this many have failed in a row.
const AGAIN: Duration = Duration::from_millis(500);
#[cfg(windows)]
const AT_FIRST: u32 = 6;
#[cfg(windows)]
const LATER: Duration = Duration::from_secs(5);
#[cfg(windows)]
/// Between two looks for programs the emulator started.
const LOOK: Duration = Duration::from_millis(20);
#[cfg(any(windows, test))]
/// The time given to a piece may be this far off before it is moved.
const SLACK_US: u64 = 5_000;
#[cfg(any(windows, test))]
/// Without sound for this long, silence is sent in its place.
const LATE_US: u64 = 40_000;
#[cfg(any(windows, test))]
/// A hole larger than this, as after the PC slept, isn't filled.
const HOLE_US: u64 = 1_000_000;

#[cfg(windows)]
/// Sends the sound process `pid` makes to `out`, in Opus: 48 kHz stereo, a
/// packet every 10 ms, silence too. Each packet's time is exactly 10 ms after
/// the one before, but for a leap forward when the PC slept.
///
/// `Err` when there is nothing to record. A recording Windows doesn't begin,
/// or that breaks off, only makes it silent, and is tried again until it
/// works: a PC busy starting a game can be slow to answer. `silent` is told
/// once it has failed for some seconds, and is not to wait for anything.
pub fn sound(pid: u32, out: Arc<dyn Out>, silent: impl Fn() + Send + 'static) -> Result<Running, Trouble> {
    let emulator = Emulator::find(pid).ok_or(Trouble::NoSound)?;
    let encoder = encoder().map_err(|_| Trouble::NoSound)?;
    Ok(Running::start(move |stop| {
        // For this thread's whole life, which ends with it.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            // A game keeps every core busy, and Windows lets sound go first.
            let _ = AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut 0);
        }
        listen(&emulator, Tries::new(Instant::now()), encoder, &*out, &silent, stop);
    }))
}

#[cfg(windows)]
/// When to try to begin the recording, after those that failed.
struct Tries {
    next: Instant,
    failed: u32,
    /// What the last one failed with, which is logged once.
    why: Option<HRESULT>,
}

#[cfg(windows)]
impl Tries {
    fn new(next: Instant) -> Tries {
        Tries { next, failed: 0, why: None }
    }

    /// One failed. True for the one that makes it time to say so.
    fn failed(&mut self, now: Instant, why: HRESULT) -> bool {
        self.failed = self.failed.saturating_add(1);
        self.next = now + if self.failed < AT_FIRST { AGAIN } else { LATER };
        if self.why.replace(why) != Some(why) {
            crate::omoio_log::line(&format!("the game's sound can't be recorded yet: {why}"));
        }
        self.failed == AT_FIRST
    }
}

fn encoder() -> opus::Result<Encoder> {
    // LowDelay leaves out the part for speech at low rates, which this rate
    // never uses, and its 4 ms of waiting.
    let mut encoder = Encoder::new(RATE, Channels::Stereo, Application::LowDelay)?;
    encoder.set_bitrate(Bitrate::Bits(BITS))?;
    Ok(encoder)
}

#[cfg(windows)]
/// Records the emulator and sends what is heard until `stop`, or until the
/// emulator has ended, and begins again when the recording breaks off.
fn listen(
    emulator: &Emulator,
    mut tries: Tries,
    mut encoder: Encoder,
    out: &dyn Out,
    silent: &dyn Fn(),
    stop: &AtomicBool,
) {
    let mut recording: Option<Recording> = None;
    let mut others = Others::new(emulator.pid);
    // From a little before, since the first piece may have begun already.
    let mut cut = Cut::new(now_us().saturating_sub(LATE_US));
    let mut packet = [0; 1_000];
    while !stop.load(Ordering::Relaxed) && emulator.runs() {
        let quiet = others.any();
        match &recording {
            Some(open) => {
                if open.read(quiet, &mut cut).is_err() {
                    recording = None;
                    tries = Tries::new(Instant::now() + AGAIN);
                }
            }
            None if Instant::now() >= tries.next => match Recording::start(emulator.pid) {
                Ok(open) => recording = Some(open),
                Err(why) => {
                    if tries.failed(Instant::now(), why.code()) {
                        silent();
                    }
                }
            },
            None => std::thread::sleep(Duration::from_millis(10)),
        }
        cut.keep_up(now_us());
        while let Some((sound, at_us)) = cut.next() {
            if let Some(opus) = encoder.encode_float(&sound, &mut packet).ok().and_then(|size| packet.get(..size)) {
                out.sound(opus, at_us);
            }
        }
    }
}

#[cfg(windows)]
/// Now, on the clock Windows stamps sound and pictures with.
fn now_us() -> u64 {
    let (mut count, mut a_second) = (0, 0);
    // Neither fails on any Windows since XP.
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut a_second);
    }
    (count as u128 * 1_000_000 / a_second.max(1) as u128) as u64
}

#[cfg(windows)]
/// The emulator's process. Its number stays its own while this is held, even
/// once it has ended, so a later program can't be recorded in its place.
struct Emulator {
    pid: u32,
    process: OwnedHandle,
}

#[cfg(windows)]
impl Emulator {
    fn find(pid: u32) -> Option<Emulator> {
        let process = unsafe { OwnedHandle::from_raw_handle(OpenProcess(PROCESS_SYNCHRONIZE, false, pid).ok()?.0) };
        let emulator = Emulator { pid, process };
        emulator.runs().then_some(emulator)
    }

    fn runs(&self) -> bool {
        unsafe { WaitForSingleObject(HANDLE(self.process.as_raw_handle()), 0) == WAIT_TIMEOUT }
    }
}

#[cfg(windows)]
/// The programs the emulator started, whose sound Windows would record too.
struct Others {
    emulator: u32,
    system: System,
    looked: Instant,
    /// Every process there at the last look.
    seen: Vec<u32>,
    any: bool,
}

#[cfg(windows)]
impl Others {
    fn new(emulator: u32) -> Others {
        let (system, looked, seen) = (System::new(), Instant::now(), Vec::new());
        let mut others = Others { emulator, system, looked, seen, any: false };
        others.look();
        others
    }

    fn any(&mut self) -> bool {
        if self.looked.elapsed() >= LOOK {
            self.look();
        }
        self.any
    }

    fn look(&mut self) {
        self.looked = Instant::now();
        // Who started each one takes Windows 10 ms to say, which ones there are
        // a fifth of one. So it is asked only when it may have changed.
        let now = processes();
        let came = now.is_empty() || now.iter().any(|one| !self.seen.contains(one));
        if came || self.any && now != self.seen {
            let all = ProcessesToUpdate::All;
            let told = self.system.refresh_processes_specifics(all, true, ProcessRefreshKind::nothing()) > 0;
            let running: Vec<_> = self
                .system
                .processes()
                .values()
                .map(|one| {
                    let parent = one.parent().map_or(0, |parent| parent.as_u32());
                    (one.pid().as_u32(), parent, one.start_time(), one.name().to_string_lossy())
                })
                .collect();
            // Not knowing means silence too.
            self.any = !told || started_by(self.emulator, &running);
        }
        self.seen = now;
    }
}

#[cfg(windows)]
/// The number of every process, or none when Windows won't say.
fn processes() -> Vec<u32> {
    let mut all = vec![0; 8_192];
    let mut bytes = 0;
    let told = unsafe { K32EnumProcesses(all.as_mut_ptr(), size_of_val(all.as_slice()) as u32, &mut bytes) };
    all.truncate(if told.as_bool() { bytes as usize / size_of::<u32>() } else { 0 });
    all
}

#[cfg(windows)]
/// Whether `emulator` started a process of `running` (number, parent, second
/// it began, name).
/// What that one started needs no look of its own: once their link to the
/// emulator has ended, Windows leaves them out. A console window is Windows'
/// own and makes no sound.
///
/// Windows gives a number again once its process has ended, and says who
/// started a program by the number alone. So one older than the emulator was
/// started by another that had its number before. Where the time isn't known,
/// which is 0, it counts.
fn started_by(emulator: u32, running: &[(u32, u32, u64, impl AsRef<str>)]) -> bool {
    let began = running.iter().find(|(number, ..)| *number == emulator).map_or(0, |(_, _, began, _)| *began);
    running.iter().any(|(_, parent, at, name)| {
        *parent == emulator && (*at == 0 || *at >= began) && !name.as_ref().eq_ignore_ascii_case("conhost.exe")
    })
}

#[cfg(windows)]
/// A recording of one process. It belongs to no sound device, so it goes on
/// when the emulator moves to another.
struct Recording {
    client: IAudioClient,
    pieces: IAudioCaptureClient,
    heard: OwnedHandle,
}

#[cfg(windows)]
impl Recording {
    fn start(pid: u32) -> windows::core::Result<Recording> {
        let bytes = 2 * size_of::<f32>() as u16;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * bytes as u32,
            nBlockAlign: bytes,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        unsafe {
            let client = open(pid)?;
            // 200 ms to hold what comes while this thread waits its turn.
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                2_000_000,
                0,
                &format,
                None,
            )?;
            let heard = OwnedHandle::from_raw_handle(CreateEventW(None, false, false, None)?.0);
            client.SetEventHandle(HANDLE(heard.as_raw_handle()))?;
            let pieces = client.GetService()?;
            client.Start()?;
            Ok(Recording { client, pieces, heard })
        }
    }

    /// Waits a moment for sound and hands what came to `cut`, as silence when
    /// `quiet`.
    fn read(&self, quiet: bool, cut: &mut Cut) -> windows::core::Result<()> {
        unsafe {
            WaitForSingleObject(HANDLE(self.heard.as_raw_handle()), 20);
            while self.pieces.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags, mut at) = (std::ptr::null_mut(), 0, 0, 0);
                self.pieces.GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut at))?;
                let has = |flag: i32| flags & flag as u32 != 0;
                // The time is in tenths of a microsecond.
                let at_us = (!has(AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0)).then_some(at / 10);
                if quiet || data.is_null() || has(AUDCLNT_BUFFERFLAGS_SILENT.0) {
                    cut.silence(frames as usize, at_us);
                } else {
                    // Windows says it is this long and leaves it alone until
                    // ReleaseBuffer.
                    cut.hear(std::slice::from_raw_parts(data.cast::<f32>(), 2 * frames as usize), at_us);
                }
                self.pieces.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
impl Drop for Recording {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

#[cfg(windows)]
/// Asks Windows for the sound of `pid` and waits for its answer.
unsafe fn open(pid: u32) -> windows::core::Result<IAudioClient> {
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    let blob = BLOB { cbSize: size_of_val(&params) as u32, pBlobData: (&raw mut params).cast() };
    // Never dropped: that would free `params`, which is on the stack.
    let asked = ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 { blob },
            }),
        },
    });
    let (say, answered) = mpsc::channel();
    let asking = ActivateAudioInterfaceAsync(
        VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        &IAudioClient::IID,
        Some(&*asked),
        &Answered::new(say),
    )?;
    answered.recv_timeout(OPENING).map_err(|_| E_FAIL)?;
    let (mut result, mut client) = (E_FAIL, None::<IUnknown>);
    asking.GetActivateResult(&mut result, &mut client)?;
    result.ok()?;
    client.ok_or(E_FAIL)?.cast()
}

#[cfg(windows)]
/// What Windows calls, on a thread of its own, once it has an answer. The
/// `implement` macro would make this, but only with windows-core as a
/// dependency of Omoio's own. It is an `Arc` whose count is COM's.
#[repr(C)]
struct Answered {
    calls: &'static IActivateAudioInterfaceCompletionHandler_Vtbl,
    say: mpsc::Sender<()>,
}

#[cfg(windows)]
impl Answered {
    const CALLS: IActivateAudioInterfaceCompletionHandler_Vtbl = IActivateAudioInterfaceCompletionHandler_Vtbl {
        base__: IUnknown_Vtbl { QueryInterface: Self::query, AddRef: Self::add, Release: Self::release },
        ActivateCompleted: Self::answered,
    };

    fn new(say: mpsc::Sender<()>) -> IActivateAudioInterfaceCompletionHandler {
        let raw = Arc::into_raw(Arc::new(Answered { calls: &Self::CALLS, say }));
        unsafe { IActivateAudioInterfaceCompletionHandler::from_raw(raw as *mut c_void) }
    }

    unsafe extern "system" fn query(this: *mut c_void, asked: *const GUID, out: *mut *mut c_void) -> HRESULT {
        // Windows takes only one that says any thread may call it (agile).
        let known = [IUnknown::IID, IAgileObject::IID, IActivateAudioInterfaceCompletionHandler::IID].contains(&*asked);
        *out = if known { this } else { std::ptr::null_mut() };
        if !known {
            return E_NOINTERFACE;
        }
        Self::add(this);
        S_OK
    }

    // COM uses what these two return for nothing but debugging.
    unsafe extern "system" fn add(this: *mut c_void) -> u32 {
        Arc::increment_strong_count(this as *const Answered);
        1
    }

    unsafe extern "system" fn release(this: *mut c_void) -> u32 {
        Arc::decrement_strong_count(this as *const Answered);
        1
    }

    unsafe extern "system" fn answered(this: *mut c_void, _: *mut c_void) -> HRESULT {
        let _ = (*(this as *const Answered)).say.send(());
        S_OK
    }
}

#[cfg(any(windows, test))]
/// Cuts the sound into packets with no hole between them, whatever comes in.
struct Cut {
    held: Vec<f32>,
    /// When the first of `held` was heard.
    from_us: u64,
    /// How much earlier than it was the sound now is said to be.
    early_us: u64,
}

#[cfg(any(windows, test))]
impl Cut {
    fn new(from_us: u64) -> Cut {
        Cut { held: Vec::new(), from_us, early_us: 0 }
    }

    fn end_us(&self) -> u64 {
        self.from_us + frames_us(self.held.len() / 2)
    }

    /// Takes `sound` heard at `at_us`, or right after the last without one.
    /// Where some is missing there is silence, and what comes twice is left
    /// out.
    fn hear(&mut self, sound: &[f32], at_us: Option<u64>) {
        let skip = 2 * self.line_up(at_us);
        self.held.extend(sound.iter().skip(skip));
    }

    fn silence(&mut self, frames: usize, at_us: Option<u64>) {
        let frames = frames.saturating_sub(self.line_up(at_us));
        self.held.resize(self.held.len() + 2 * frames, 0.0);
    }

    /// Fills up to `at_us` with silence. Says how many frames from there on
    /// are here already.
    ///
    /// The silence ends with a packet, up to 10 ms early. Windows' pieces are
    /// as long as a packet, so each goes out as it comes. Else a part of every
    /// one would wait for the next, and all sound be that much later.
    fn line_up(&mut self, at_us: Option<u64>) -> usize {
        let end = self.end_us();
        let at_us = at_us.map(|at| at.saturating_sub(self.early_us));
        // One far in the past is no time at all.
        let at = at_us.filter(|at| at + HOLE_US > end).unwrap_or(end);
        if at > end + HOLE_US {
            *self = Cut::new(at);
        } else if at > end + SLACK_US {
            let silence = us_frames(at + self.early_us - end);
            let over = ((self.held.len() / 2 + silence) % (PACKET / 2)).min(silence);
            self.held.resize(self.held.len() + 2 * (silence - over), 0.0);
            self.early_us = frames_us(over);
        } else if at + SLACK_US < end {
            return us_frames(end - at);
        }
        0
    }

    /// Sends silence for sound that never came, since nothing comes while the
    /// recording is broken.
    fn keep_up(&mut self, now_us: u64) {
        if now_us > self.end_us() + LATE_US + SLACK_US {
            self.silence(0, Some(now_us - LATE_US));
        }
    }

    fn next(&mut self) -> Option<([f32; PACKET], u64)> {
        let packet = *self.held.first_chunk::<PACKET>()?;
        let at_us = self.from_us;
        self.held.drain(..PACKET);
        self.from_us += PACKET_US;
        Some((packet, at_us))
    }
}

#[cfg(any(windows, test))]
fn frames_us(frames: usize) -> u64 {
    frames as u64 * 1_000_000 / RATE as u64
}

#[cfg(any(windows, test))]
fn us_frames(us: u64) -> usize {
    (us * RATE as u64 / 1_000_000) as usize
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use opus::Decoder;
    pub(super) fn tone(hertz: f32, at: usize) -> f32 {
        (at as f32 * hertz / RATE as f32).fract() * std::f32::consts::TAU
    }

    /// How loud `hertz` is in `sound`, one channel (Goertzel's way).
    pub(super) fn loud(sound: &[f32], hertz: f32) -> f32 {
        let (mut real, mut other) = (0.0, 0.0);
        for (at, value) in sound.iter().enumerate() {
            real += value * tone(hertz, at).cos();
            other += value * tone(hertz, at).sin();
        }
        2.0 * (real * real + other * other).sqrt() / sound.len() as f32
    }

    /// 10 ms at a time in stereo at 128 kbit/s, as the friend's page expects.
    #[test]
    fn a_tone_comes_back_out_of_opus() {
        let mut encoder = encoder().unwrap();
        let mut decoder = Decoder::new(RATE, Channels::Stereo).unwrap();
        let mut heard = Vec::new();
        for packet in 0..50 {
            let sound: Vec<f32> = (0..480).flat_map(|at| [tone(440.0, packet * 480 + at).sin() * 0.5; 2]).collect();
            let encoded = encoder.encode_vec_float(&sound, 1_000).unwrap();
            assert!(encoded.len() < 400, "{} bytes", encoded.len());
            let mut out = [0.0; PACKET];
            assert_eq!(decoder.decode_float(&encoded, &mut out, false).unwrap(), 480);
            heard.extend(out.iter().step_by(2));
        }
        let level = loud(&heard[2_400..], 440.0);
        assert!((level - 0.5).abs() < 0.02, "as loud as it went in: {level}");
    }

    fn packets(cut: &mut Cut) -> Vec<(f32, u64)> {
        std::iter::from_fn(|| cut.next()).map(|(sound, at)| (sound[0], at)).collect()
    }

    #[test]
    fn sound_is_cut_into_packets_ten_milliseconds_apart() {
        let mut cut = Cut::new(5_000);
        for piece in 0..4 {
            // Windows' own times are never exactly even.
            cut.hear(&[1.0; 882], Some(5_000 + piece * 9_188 + piece % 2 * 900));
        }
        assert_eq!(packets(&mut cut), [(1.0, 5_000), (1.0, 15_000), (1.0, 25_000)]);
        assert_eq!(cut.held.len(), 4 * 882 - 3 * PACKET);
    }

    #[test]
    fn a_hole_is_filled_and_what_comes_twice_left_out() {
        let mut cut = Cut::new(0);
        cut.hear(&[1.0; PACKET], Some(0));
        cut.hear(&[2.0; PACKET], Some(40_000));
        cut.hear(&[3.0; 3 * PACKET], Some(30_000));
        let all = [(1.0, 0), (0.0, 10_000), (0.0, 20_000), (0.0, 30_000), (2.0, 40_000), (3.0, 50_000)];
        assert_eq!(packets(&mut cut), all);
        assert!(cut.held.is_empty());
    }

    #[test]
    fn a_piece_that_comes_after_a_pause_waits_for_no_other() {
        let mut cut = Cut::new(0);
        for start in [47_000, 203_000, 391_500] {
            for piece in 0..5 {
                // Windows' own times waver a little.
                cut.hear(&[1.0; PACKET], Some(start + piece * 10_000 + piece % 2 * 300));
                let sent = packets(&mut cut);
                let (sound, at) = *sent.last().unwrap();
                assert!(cut.held.is_empty() && sound == 1.0, "it is out, whole");
                assert!((start - 10_000..=start).contains(&(at - piece * 10_000)), "{at} for {start} and {piece}");
                assert!(piece == 0 || sent.len() == 1, "no silence between");
            }
        }
    }

    #[test]
    fn silence_goes_on_while_nothing_comes() {
        let mut cut = Cut::new(0);
        cut.keep_up(LATE_US);
        assert!(packets(&mut cut).is_empty(), "it may still come");
        for now in (0..500_000).step_by(20_000) {
            cut.keep_up(now);
        }
        let sent = packets(&mut cut);
        assert!(sent.iter().enumerate().all(|(at, one)| *one == (0.0, at as u64 * PACKET_US)));
        assert!((42..=44).contains(&sent.len()), "{}", sent.len());
    }

    #[test]
    fn a_pc_that_slept_leaps_ahead() {
        let mut cut = Cut::new(0);
        cut.hear(&[1.0; PACKET], Some(0));
        assert_eq!(packets(&mut cut).len(), 1);
        cut.keep_up(3_600_000_000);
        cut.hear(&[2.0; PACKET], Some(3_600_000_000 - LATE_US));
        assert_eq!(packets(&mut cut), [(2.0, 3_600_000_000 - LATE_US)]);
    }

    #[test]
    fn sound_with_no_time_to_it_follows_the_last() {
        let mut cut = Cut::new(5_000_000);
        cut.hear(&[1.0; PACKET], None);
        cut.hear(&[2.0; PACKET], Some(0));
        assert_eq!(packets(&mut cut), [(1.0, 5_000_000), (2.0, 5_010_000)]);
    }
}

#[cfg(all(test, windows))]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod windows_tests {
    use super::tests::{loud, tone};
    use super::*;
    use opus::Decoder;
    use std::process::{Child, Command, Stdio};
    use std::sync::Mutex;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator,
        AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

    #[test]
    fn a_program_the_emulator_started_counts_and_its_console_does_not() {
        let usual = [(4, 0, 0, "System"), (20, 4, 90, "omoio.exe"), (24, 20, 100, "Cemu.exe"), (28, 20, 91, "msedgewebview2.exe")];
        let others = |rest: &[(u32, u32, u64, &'static str)]| started_by(24, &[&usual, rest].concat());
        assert!(!others(&[]));
        assert!(!others(&[(32, 24, 101, "conhost.exe")]));
        assert!(!others(&[(44, 28, 102, "chrome.exe")]));
        assert!(others(&[(36, 24, 101, "cmd.exe"), (40, 36, 101, "chrome.exe")]));
        assert!(others(&[(36, 24, 100, "cmd.exe")]), "in the same second");
        assert!(others(&[(36, 24, 0, "cmd.exe")]), "no one knows when");
        assert!(!others(&[(36, 24, 99, "explorer.exe")]), "an older one, started by another 24");
    }

    #[test]
    fn windows_says_when_each_process_began() {
        let mut system = System::new();
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
        let this = system.process(sysinfo::Pid::from_u32(std::process::id())).unwrap();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        assert!((now - 86_400..=now).contains(&this.start_time()), "{} of {now}", this.start_time());
    }

    #[test]
    fn a_process_that_is_not_there_has_no_sound() {
        let out = Arc::new(Heard::default());
        assert_eq!(sound(0, out.clone(), || ()).err(), Some(Trouble::NoSound));
        assert_eq!(sound(3, out, || ()).err(), Some(Trouble::NoSound));
    }

    #[test]
    fn a_recording_windows_does_not_begin_is_tried_again_and_told_once() {
        let mut now = Instant::now();
        let mut tries = Tries::new(now);
        let mut told = Vec::new();
        for _ in 0..20 {
            assert!(tries.next <= now + LATER, "never given up");
            now = tries.next;
            told.push(tries.failed(now, E_FAIL));
            assert!(tries.next > now);
        }
        assert!(!told[0], "one slow start is nothing to tell");
        assert_eq!(told.iter().filter(|told| **told).count(), 1);
    }

    // The rest plays quiet tones from programs of its own: this test program,
    // started again as `play` below.

    #[derive(Default)]
    struct Heard(Mutex<Vec<(Vec<u8>, u64, u64)>>);

    impl Out for Heard {
        fn video(&self, _: super::super::encode::Encoded) {}

        fn sound(&self, opus: &[u8], at_us: u64) {
            self.0.lock().unwrap().push((opus.to_vec(), at_us, now_us()));
        }
    }

    impl Heard {
        /// What came since the last call, decoded, and when it began.
        fn take(&self) -> (Vec<f32>, u64) {
            let all = std::mem::take(&mut *self.0.lock().unwrap());
            for two in all.windows(2) {
                assert_eq!(two[1].1 - two[0].1, PACKET_US, "a hole");
            }
            let mut decoder = Decoder::new(RATE, Channels::Stereo).unwrap();
            let mut sound = Vec::new();
            for (opus, _, _) in &all {
                let mut out = [0.0; PACKET];
                decoder.decode_float(opus, &mut out, false).unwrap();
                sound.extend(out.iter().step_by(2));
            }
            let mut waits: Vec<_> = all.iter().map(|one| one.2.saturating_sub(one.1) as f32 / 1_000.0).collect();
            waits.sort_by(f32::total_cmp);
            if let (Some(half), Some(most)) = (waits.get(waits.len() / 2), waits.last()) {
                println!("{} packets, heard to sent {half:.1} ms, {most:.1} at most", all.len());
            }
            (sound, all.first().map_or(0, |one| one.1))
        }
    }

    /// A program playing, ended with this.
    struct Player(Child);

    impl Player {
        /// `plays` is what `play` takes, one after the other.
        fn start(plays: &str) -> Player {
            let (_, here) = module_path!().split_once("::").unwrap();
            let mut play = Command::new(std::env::current_exe().unwrap());
            play.args(["--ignored", "--exact", "--nocapture", &format!("{here}::play")]);
            Player(play.env("OMOIO_TEST_PLAYS", plays).stdout(Stdio::null()).spawn().unwrap())
        }

        fn pid(&self) -> u32 {
            self.0.id()
        }
    }

    impl Drop for Player {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// Plays tones, each "hertz seconds [device]": hertz 0 is silence, "none"
    /// no sound at all. "start hertz seconds" starts another player and goes on.
    #[test]
    #[ignore = "the program the tests below start"]
    fn play() {
        let Ok(plays) = std::env::var("OMOIO_TEST_PLAYS") else { return };
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.unwrap();
        let mut started = Vec::new();
        for one in plays.split(',') {
            if let Some(plays) = one.strip_prefix("start ") {
                started.push(Player::start(plays));
                continue;
            }
            let mut words = one.split_whitespace();
            let (hertz, seconds) = (words.next().unwrap(), words.next().unwrap());
            let long = Duration::from_secs_f32(seconds.parse().unwrap());
            match hertz {
                "none" => std::thread::sleep(long),
                _ => play_tone(hertz.parse().unwrap(), long, words.next().map(|at| at.parse().unwrap())),
            }
        }
    }

    /// How loud the test tones are, which a player on this PC hardly hears.
    const QUIET: f32 = 0.01;
    /// Below anything 24 bits can hold.
    const NOTHING: f32 = 1e-9;

    fn play_tone(hertz: f32, long: Duration, device: Option<u32>) {
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let device = match device {
                Some(at) => all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).unwrap().Item(at).unwrap(),
                None => all.GetDefaultAudioEndpoint(eRender, eConsole).unwrap(),
            };
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).unwrap();
            let format = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
                nChannels: 2,
                nSamplesPerSec: RATE,
                nAvgBytesPerSec: RATE * 8,
                nBlockAlign: 8,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 1_000_000, 0, &format, None).unwrap();
            let size = client.GetBufferSize().unwrap();
            let fill: IAudioRenderClient = client.GetService().unwrap();
            let (end, mut at) = (Instant::now() + long, 0);
            client.Start().unwrap();
            while Instant::now() < end {
                let room = size - client.GetCurrentPadding().unwrap();
                let into = fill.GetBuffer(room).unwrap().cast::<[f32; 2]>();
                for frame in 0..room as usize {
                    into.add(frame).write([if hertz > 0.0 { tone(hertz, at).sin() * QUIET } else { 0.0 }; 2]);
                    at += 1;
                }
                fill.ReleaseBuffer(room, 0).unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    /// Records `player` for `seconds`, once it had time to begin.
    fn record(player: &Player, seconds: f32) -> Vec<f32> {
        let out = Arc::new(Heard::default());
        let running = sound(player.pid(), out.clone(), || ()).unwrap();
        std::thread::sleep(Duration::from_secs_f32(seconds));
        drop(running);
        out.take().0
    }

    /// How loud `hertz` is in each tenth of a second.
    fn tenths(sound: &[f32], hertz: f32) -> Vec<f32> {
        sound.chunks_exact(4_800).map(|tenth| loud(tenth, hertz)).collect()
    }

    fn most(levels: &[f32]) -> f32 {
        levels.iter().copied().fold(0.0, f32::max)
    }

    #[test]
    #[ignore = "plays quiet tones"]
    fn only_the_sound_of_its_own_program_comes() {
        let (one, other) = (Player::start("440 20"), Player::start("1000 20"));
        std::thread::sleep(Duration::from_secs(1));
        let heard = std::thread::scope(|scope| {
            let (one, other) = (scope.spawn(|| record(&one, 5.0)), scope.spawn(|| record(&other, 5.0)));
            [one.join().unwrap(), other.join().unwrap()]
        });
        for (sound, its_own, not_its_own) in [(&heard[0], 440.0, 1_000.0), (&heard[1], 1_000.0, 440.0)] {
            let (own, not_own) = (tenths(sound, its_own), tenths(sound, not_its_own));
            println!("{its_own} Hz at {:.5}, {not_its_own} Hz at {:.5}", own[own.len() / 2], most(&not_own));
            assert!((own[own.len() / 2] - QUIET).abs() < QUIET / 10.0);
            assert!(most(&not_own) < QUIET / 100.0);
        }
    }

    #[test]
    #[ignore = "plays quiet tones"]
    fn a_program_the_emulator_started_is_not_heard() {
        let heard = record(&Player::start("440 3,start 1000 2,440 7"), 8.0);
        let (game, other) = (tenths(&heard, 440.0), tenths(&heard, 1_000.0));
        assert!(most(&other) < QUIET / 20.0, "{other:?}");
        assert!(game[10] > QUIET * 0.9 && game[game.len() - 2] > QUIET * 0.9, "{game:?}");
        assert!(game.iter().any(|level| *level < NOTHING), "silent while the other program runs: {game:?}");
    }

    #[test]
    #[ignore = "plays quiet tones, and needs two sound devices"]
    fn the_sound_follows_to_another_device() {
        let heard = record(&Player::start("440 3 0,1000 5 1"), 6.0);
        let (first, second) = (tenths(&heard, 440.0), tenths(&heard, 1_000.0));
        assert!(first[15] > QUIET * 0.9 && second[15] < QUIET / 20.0, "{first:?} {second:?}");
        assert!(first[55] < QUIET / 20.0 && second[55] > QUIET * 0.9, "{first:?} {second:?}");
    }

    #[test]
    #[ignore = "plays quiet tones"]
    fn silence_is_sent_until_there_is_sound_and_nothing_once_the_emulator_ended() {
        let player = Player::start("none 2,440 2");
        let out = Arc::new(Heard::default());
        let running = sound(player.pid(), out.clone(), || ()).unwrap();
        std::thread::sleep(Duration::from_secs(1));
        let (before, _) = out.take();
        assert!((4_800 * 9..=4_800 * 11).contains(&before.len()), "{} packets", before.len() / 480);
        assert!(most(&before) < NOTHING, "{}", most(&before));
        std::thread::sleep(Duration::from_secs(5));
        assert!(most(&tenths(&out.take().0, 440.0)) > QUIET * 0.9);
        std::thread::sleep(Duration::from_millis(300));
        assert!(out.take().0.is_empty(), "the emulator has ended");
        let stopping = Instant::now();
        drop(running);
        assert!(stopping.elapsed() < Duration::from_millis(100));
    }

    #[test]
    #[ignore = "plays quiet tones"]
    fn a_recording_that_broke_off_begins_again() {
        let player = Player::start("440 6");
        std::thread::sleep(Duration::from_secs(1));
        let (out, emulator) = (Arc::new(Heard::default()), Emulator::find(player.pid()).unwrap());
        let to = out.clone();
        let running = Running::start(move |stop| {
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.unwrap();
            // As `listen` is once reading has failed.
            listen(&emulator, Tries::new(Instant::now() + AGAIN), encoder().unwrap(), &*to, &|| (), stop);
        });
        std::thread::sleep(Duration::from_secs(2));
        drop(running);
        let levels = tenths(&out.take().0, 440.0);
        assert!(levels[0] < QUIET / 20.0 && levels[15] > QUIET * 0.9, "{levels:?}");
    }

    /// Prints how late the packets of a minute were, for a release build.
    #[test]
    #[ignore = "plays a quiet tone for a minute"]
    fn a_minute_stays_on_time() {
        let player = Player::start("440 70");
        std::thread::sleep(Duration::from_secs(1));
        let out = Arc::new(Heard::default());
        let running = sound(player.pid(), out.clone(), || ()).unwrap();
        for _ in 0..6 {
            std::thread::sleep(Duration::from_secs(10));
            let (heard, _) = out.take();
            assert!((980..=1_020).contains(&(heard.len() / 480)), "{}", heard.len() / 480);
            let levels = tenths(&heard, 440.0);
            let steady = levels.iter().filter(|level| (*level - QUIET).abs() < QUIET / 20.0).count();
            println!("{steady} of {} tenths of a second whole", levels.len());
        }
        drop(running);
    }
}
