//! Turns the game's picture into H.264 with the graphics card's encoder, or
//! Windows' own when there is none.
//!
//! Both are Media Foundation transforms. The card's works on its own and
//! tells when it wants a picture and when it has one ready. Windows' own does
//! the work on the thread that hands it a picture. `Encoder` hides the
//! difference: either way `Told` says what happened.
//!
//! Media Foundation is looked up as it is needed. Windows N comes without it,
//! and Omoio itself has to start there too.

use super::capture::go_first;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use windows::core::{s, w, Interface, Result, GUID, HRESULT, PCSTR};
use windows::Win32::Foundation::{E_FAIL, HMODULE};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Variant::VARIANT;

/// One encoded picture, as an H.264 byte stream (Annex B).
pub struct Encoded {
    pub bytes: Vec<u8>,
    /// When it was captured, in microseconds by this PC's performance counter.
    pub at_us: u64,
    /// Whether it can be shown without the pictures before it.
    pub key: bool,
    /// How many of its packets one repair packet covers (`Setting::k`).
    pub k: usize,
}

/// What an encoder says, on a thread of its own or while it is handed a
/// picture.
pub enum Told {
    /// It takes one more picture.
    Ready,
    Picture { bytes: Vec<u8>, at_us: u64, key: bool },
    /// It has stopped working, and says nothing more.
    Failed,
}

type Tell = Arc<dyn Fn(Told) + Send + Sync>;

/// How a picture is encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

impl Shape {
    /// The bytes of a picture in NV12: a byte of brightness for every pixel,
    /// then two of colour for every four.
    fn bytes(self) -> usize {
        self.width as usize * self.height as usize * 3 / 2
    }
}

/// The five functions of mfplat.dll that are used.
struct Library {
    media_type: unsafe extern "system" fn(*mut *mut c_void) -> HRESULT,
    sample: unsafe extern "system" fn(*mut *mut c_void) -> HRESULT,
    buffer: unsafe extern "system" fn(u32, *mut *mut c_void) -> HRESULT,
    list: unsafe extern "system" fn(
        GUID,
        MFT_ENUM_FLAG,
        *const MFT_REGISTER_TYPE_INFO,
        *const MFT_REGISTER_TYPE_INFO,
        *mut *mut Option<IMFActivate>,
        *mut u32,
    ) -> HRESULT,
}

/// Media Foundation, started once for as long as Omoio runs. `None` on a
/// Windows without it.
fn library() -> Option<&'static Library> {
    static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();
    let load = || unsafe {
        let dll = LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        // SAFETY: each is the documented signature of the function it names.
        let start: unsafe extern "system" fn(u32, u32) -> HRESULT = std::mem::transmute(find(dll, s!("MFStartup"))?);
        let library = Library {
            media_type: std::mem::transmute(find(dll, s!("MFCreateMediaType"))?),
            sample: std::mem::transmute(find(dll, s!("MFCreateSample"))?),
            buffer: std::mem::transmute(find(dll, s!("MFCreateMemoryBuffer"))?),
            list: std::mem::transmute(find(dll, s!("MFTEnumEx"))?),
        };
        start(MF_VERSION, MFSTARTUP_FULL).is_ok().then_some(library)
    };
    LIBRARY.get_or_init(load).as_ref()
}

unsafe fn find(dll: HMODULE, name: PCSTR) -> Option<unsafe extern "system" fn() -> isize> {
    GetProcAddress(dll, name)
}

/// Calls one of the functions above that make an object.
fn make<T: Interface>(call: impl FnOnce(&Library, *mut *mut c_void) -> HRESULT) -> Result<T> {
    let library = library().ok_or(E_FAIL)?;
    let mut made = std::ptr::null_mut();
    call(library, &mut made).ok()?;
    if made.is_null() {
        return Err(E_FAIL.into());
    }
    // SAFETY: the call succeeded, so this is an object of the kind it makes,
    // with one reference that is now ours.
    Ok(unsafe { T::from_raw(made) })
}

/// A picture in NV12, in memory the encoder can read.
#[derive(Clone)]
pub struct Nv12(IMFMediaBuffer);

impl Nv12 {
    /// A picture of `shape` with what `fill` writes in it: every row of
    /// brightness, then every row of colour, with nothing between them.
    pub fn new(shape: Shape, fill: impl FnOnce(&mut [u8])) -> Result<Nv12> {
        let size = shape.bytes() as u32;
        let buffer: IMFMediaBuffer = make(|library, made| unsafe { (library.buffer)(size, made) })?;
        let mut at = std::ptr::null_mut();
        unsafe {
            buffer.Lock(&mut at, None, None)?;
            // SAFETY: the buffer was made with this many bytes and is locked.
            fill(std::slice::from_raw_parts_mut(at, shape.bytes()));
            buffer.Unlock()?;
            buffer.SetCurrentLength(size)?;
        }
        Ok(Nv12(buffer))
    }

    #[cfg(test)]
    pub fn read(&self) -> Vec<u8> {
        read(&self.0).unwrap_or_default()
    }
}

fn read(buffer: &IMFMediaBuffer) -> Result<Vec<u8>> {
    let (mut at, mut length) = (std::ptr::null_mut(), 0);
    unsafe {
        buffer.Lock(&mut at, None, Some(&mut length))?;
        // SAFETY: the buffer is locked, and this is where and how long it is.
        let bytes = std::slice::from_raw_parts(at, length as usize).to_vec();
        buffer.Unlock()?;
        Ok(bytes)
    }
}

/// An encoder this PC has.
pub struct Maker {
    activate: IMFActivate,
    /// The graphics card's, not Windows' own.
    pub card: bool,
    /// What its maker calls it, for the log. Empty when it doesn't say.
    pub name: String,
}

/// This PC's H.264 encoders, the graphics card's first. None on a Windows
/// without Media Foundation.
pub fn makers() -> Vec<Maker> {
    // Harmless where the thread has done it already.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut makers = list(MFT_ENUM_FLAG_HARDWARE, true);
    makers.extend(list(MFT_ENUM_FLAG_SYNCMFT, false));
    makers
}

fn list(kind: MFT_ENUM_FLAG, card: bool) -> Vec<Maker> {
    let Some(library) = library() else { return Vec::new() };
    let of = |kind| MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: kind };
    let (from, to) = (of(MFVideoFormat_NV12), of(MFVideoFormat_H264));
    let (mut found, mut count) = (std::ptr::null_mut(), 0);
    let flags = MFT_ENUM_FLAG(kind.0 | MFT_ENUM_FLAG_SORTANDFILTER.0);
    unsafe {
        if (library.list)(MFT_CATEGORY_VIDEO_ENCODER, flags, &from, &to, &mut found, &mut count).is_err() || found.is_null() {
            return Vec::new();
        }
        // SAFETY: it gave an array of this many, which is ours to empty and free.
        let list = std::slice::from_raw_parts_mut(found, count as usize);
        let makers = list.iter_mut().filter_map(Option::take).map(|activate| Maker { name: name(&activate), activate, card }).collect();
        CoTaskMemFree(Some(found as *const c_void));
        makers
    }
}

/// Read from what Windows has listed, without starting the encoder.
fn name(activate: &IMFActivate) -> String {
    let mut name = [0; 128];
    let _ = unsafe { activate.GetString(&MFT_FRIENDLY_NAME_Attribute, &mut name, None) };
    String::from_utf16_lossy(&name).trim_end_matches('\0').into()
}

impl Maker {
    /// Starts it. It says `Told::Ready` before it takes the first picture.
    pub fn start(&self, shape: Shape, kbps: u32, tell: Tell) -> Result<Encoder> {
        // An activation object hands out the same transform until it is told
        // the last one is done with.
        let mft: IMFTransform = unsafe {
            let _ = self.activate.ShutdownObject();
            self.activate.ActivateObject()?
        };
        let made = Encoder::new(mft, self.activate.clone(), self.card, shape, kbps, tell);
        if made.is_err() {
            let _ = unsafe { self.activate.ShutdownObject() };
        }
        made
    }

    /// What breaks the encoder this has started, from any thread.
    #[cfg(test)]
    pub fn breaks(&self) -> impl Fn() + Send {
        struct Its(IMFActivate);
        // SAFETY: Media Foundation's objects take calls from any thread.
        unsafe impl Send for Its {}
        let its = Its(self.activate.clone());
        move || {
            let Its(activate) = &its;
            unsafe {
                // The one at work, not another. Windows' own goes on after a
                // shutdown for as long as it is held, but not without a type.
                let mft: windows::core::Result<IMFTransform> = activate.ActivateObject();
                let _ = mft.map(|mft| mft.SetInputType(0, None, 0));
                let _ = activate.ShutdownObject();
            }
        }
    }
}

/// An encoder at work.
pub struct Encoder {
    mft: IMFTransform,
    settings: ICodecAPI,
    activate: IMFActivate,
    shape: Shape,
    card: bool,
    kbps: u32,
    /// It has turned down another rate, which the log says once.
    refused: bool,
    tell: Tell,
    stopped: Arc<AtomicBool>,
    /// Nothing is ever said over it. It is gone when the listening thread is.
    listens: Option<Receiver<()>>,
}

/// How long a card's encoder gets to finish the pictures still in it when the
/// session ends.
const EMPTIES: Duration = Duration::from_millis(400);
/// How long it keeps after its last word. The thread it says that from is
/// still inside it for a moment.
const SETTLES: Duration = Duration::from_millis(20);

impl Encoder {
    fn new(mft: IMFTransform, activate: IMFActivate, card: bool, shape: Shape, kbps: u32, tell: Tell) -> Result<Encoder> {
        unsafe {
            if card {
                let attributes = mft.GetAttributes()?;
                attributes.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
                let _ = attributes.SetUINT32(&MF_LOW_LATENCY, 1);
            }
            let settings: ICodecAPI = mft.cast()?;
            // Not every encoder knows every one of these, and it works with
            // those it does. The picture is only as late as the encoder holds
            // on to it, so nothing here may make it wait for the next one.
            let set = |what: &GUID, to: VARIANT| {
                let _ = settings.SetValue(what, &to);
            };
            set(&CODECAPI_AVEncCommonRateControlMode, (eAVEncCommonRateControlMode_CBR.0 as u32).into());
            set(&CODECAPI_AVEncCommonMeanBitRate, (kbps * 1000).into());
            set(&CODECAPI_AVLowLatencyMode, true.into());
            set(&CODECAPI_AVEncMPVDefaultBPictureCount, 0u32.into());
            // Whole pictures come when they are asked for. Left at its
            // default an encoder adds its own, each many times as large. Ten
            // minutes, since Windows' own loses count of the rate with more.
            set(&CODECAPI_AVEncMPVGOPSize, (shape.fps * 600).into());
            if !card {
                set(&CODECAPI_AVEncCommonQualityVsSpeed, 0u32.into());
            }
            let to = video(MFVideoFormat_H264, shape)?;
            to.SetUINT32(&MF_MT_AVG_BITRATE, kbps * 1000)?;
            // High would look a little better for the same rate, but a browser
            // on a PC whose graphics card doesn't decode turns it down.
            to.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32)?;
            mft.SetOutputType(0, &to, 0)?;
            mft.SetInputType(0, &video(MFVideoFormat_NV12, shape)?, 0)?;

            let mut encoder = Encoder { mft, settings, activate, shape, card, kbps, refused: false, tell, stopped: Arc::default(), listens: None };
            if card {
                encoder.listens = Some(encoder.listen()?);
            }
            encoder.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            encoder.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            if !card {
                (encoder.tell)(Told::Ready);
            }
            Ok(encoder)
        }
    }

    pub fn shape(&self) -> Shape {
        self.shape
    }

    /// Changes how much it may use from the next picture on.
    pub fn rate(&mut self, kbps: u32) {
        if kbps != self.kbps {
            self.kbps = kbps;
            let set = unsafe { self.settings.SetValue(&CODECAPI_AVEncCommonMeanBitRate, &(kbps * 1000).into()) };
            if let (Err(why), false) = (set, self.refused) {
                self.refused = true;
                crate::omoio_log::line(&format!("a friend's picture: the encoder didn't take {kbps} kbit/s: {why}"));
            }
        }
    }

    /// Hands it a picture, which it must have asked for with `Told::Ready`.
    /// With `whole` it can be shown without the ones before it.
    pub fn give(&self, picture: &Nv12, at_us: u64, whole: bool) -> Result<()> {
        unsafe {
            if whole {
                self.settings.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &1u32.into())?;
            }
            let sample: IMFSample = make(|library, made| (library.sample)(made))?;
            sample.AddBuffer(&picture.0)?;
            sample.SetSampleTime(at_us as i64 * 10)?;
            sample.SetSampleDuration(10_000_000 / i64::from(self.shape.fps))?;
            self.mft.ProcessInput(0, &sample, 0)?;
        }
        if !self.card {
            while let Some(told) = take(&self.mft)? {
                (self.tell)(told);
            }
            (self.tell)(Told::Ready);
        }
        Ok(())
    }

    /// Passes on what the card's encoder says, until it has been stopped and
    /// is empty.
    fn listen(&self) -> Result<Receiver<()>> {
        struct Its {
            events: IMFMediaEventGenerator,
            mft: IMFTransform,
        }
        // SAFETY: a transform that works on its own is made to be used from
        // any thread, which is why it has to be unlocked first.
        unsafe impl Send for Its {}

        let its = Its { events: self.mft.cast()?, mft: self.mft.clone() };
        let (tell, stopped) = (self.tell.clone(), self.stopped.clone());
        let (end, listens) = channel();
        std::thread::spawn(move || {
            let _end: std::sync::mpsc::Sender<()> = end;
            let its = its;
            go_first();
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let over = || stopped.load(Ordering::Relaxed);
            loop {
                let event = next(&its.events);
                if over() && event.as_ref().map_or(true, |event| *event == METransformDrainComplete) {
                    break;
                }
                // What it still finishes is taken from it, or it never says
                // that it is empty.
                let told = event.and_then(|event| heard(event, &its.mft));
                if over() {
                    continue;
                }
                match told {
                    Ok(Some(told)) => tell(told),
                    Ok(None) => {}
                    Err(_) => {
                        tell(Told::Failed);
                        break;
                    }
                }
            }
        });
        Ok(listens)
    }

    /// Lets a card's encoder finish what is in it. `false` when it hasn't
    /// `within` this long.
    ///
    /// NVIDIA's calls itself back on a thread of its own as each picture is
    /// done, and nothing keeps it there until then. Shut down with a picture
    /// still in it, it went for a lock it no longer had, and Omoio crashed.
    fn empties(&self, within: Duration) -> bool {
        let Some(listens) = &self.listens else { return true };
        unsafe {
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            // One that is broken turns this down, and has nothing to finish.
            if self.mft.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0).is_err() {
                return true;
            }
        }
        let emptied = listens.recv_timeout(within) != Err(RecvTimeoutError::Timeout);
        std::thread::sleep(SETTLES);
        emptied
    }

    /// Ends it. `false` when it hasn't finished `within` this long and was
    /// left as it is. Its maker isn't to start another then, since that would
    /// shut this one down after all.
    pub fn end(self, within: Duration) -> bool {
        self.close(within)
    }

    /// Lets go of one that has hung without a word to it: its driver would
    /// hang Omoio as well.
    pub fn leave(self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    fn close(&self, within: Duration) -> bool {
        // Ended or left already.
        if self.stopped.swap(true, Ordering::Relaxed) {
            return false;
        }
        let emptied = self.empties(within);
        if emptied {
            unsafe {
                let _ = self.mft.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
                let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
                let _ = self.activate.ShutdownObject();
            }
        }
        emptied
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        self.close(EMPTIES);
    }
}

/// What a video of this kind and shape is, in Media Foundation's words. The
/// colours are HD television's, which is what the picture is turned into and
/// what a browser takes a video for that doesn't say.
fn video(kind: GUID, shape: Shape) -> Result<IMFMediaType> {
    let media: IMFMediaType = make(|library, made| unsafe { (library.media_type)(made) })?;
    let pair = |high: u32, low: u32| u64::from(high) << 32 | u64::from(low);
    unsafe {
        media.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        media.SetGUID(&MF_MT_SUBTYPE, &kind)?;
        media.SetUINT64(&MF_MT_FRAME_SIZE, pair(shape.width, shape.height))?;
        media.SetUINT64(&MF_MT_FRAME_RATE, pair(shape.fps, 1))?;
        media.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        media.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        media.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        media.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        media.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        media.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
    }
    Ok(media)
}

/// Waits for the next thing the card's encoder says.
fn next(events: &IMFMediaEventGenerator) -> Result<MF_EVENT_TYPE> {
    let event = unsafe { events.GetEvent(MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS(0))? };
    unsafe { event.GetStatus()? }.ok()?;
    Ok(MF_EVENT_TYPE(unsafe { event.GetType()? } as i32))
}

/// What there is to pass on when it has said `event`.
fn heard(event: MF_EVENT_TYPE, mft: &IMFTransform) -> Result<Option<Told>> {
    #[allow(non_upper_case_globals)]
    match event {
        METransformNeedInput => Ok(Some(Told::Ready)),
        METransformHaveOutput => take(mft),
        MEError => Err(E_FAIL.into()),
        _ => Ok(None),
    }
}

/// Takes the next encoded picture out of `mft`, if it has one.
fn take(mft: &IMFTransform) -> Result<Option<Told>> {
    unsafe {
        let info = mft.GetOutputStreamInfo(0)?;
        let brings_its_own = (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32;
        let sample = if info.dwFlags & brings_its_own == 0 {
            let sample: IMFSample = make(|library, made| (library.sample)(made))?;
            let buffer: IMFMediaBuffer = make(|library, made| (library.buffer)(info.cbSize, made))?;
            sample.AddBuffer(&buffer)?;
            Some(sample)
        } else {
            None
        };
        let mut out = [MFT_OUTPUT_DATA_BUFFER { pSample: std::mem::ManuallyDrop::new(sample), ..Default::default() }];
        let mut status = 0;
        let done = mft.ProcessOutput(0, &mut out, &mut status);
        let [out] = out;
        let sample = std::mem::ManuallyDrop::into_inner(out.pSample);
        drop(std::mem::ManuallyDrop::into_inner(out.pEvents));
        match done {
            Ok(()) => {}
            Err(why) if why.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(None),
            // Some settle the details of what they write with the first
            // picture, and go on once those are agreed to.
            Err(why) if why.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                mft.SetOutputType(0, &mft.GetOutputAvailableType(0, 0)?, 0)?;
                return Ok(None);
            }
            Err(why) => return Err(why),
        }
        let Some(sample) = sample else { return Ok(None) };
        let bytes = read(&sample.ConvertToContiguousBuffer()?)?;
        let key = kinds(&bytes).any(|kind| kind == WHOLE);
        let bytes = if key && !kinds(&bytes).any(|kind| kind == HEADER) { with_headers(mft, bytes)? } else { bytes };
        Ok(Some(Told::Picture { bytes, at_us: sample.GetSampleTime()? as u64 / 10, key }))
    }
}

/// The kinds of unit in an H.264 stream that matter here: one that starts a
/// whole picture, and the one that says how to read what follows.
const WHOLE: u8 = 5;
const HEADER: u8 = 7;

/// The kind of every unit in an H.264 byte stream.
fn kinds(bytes: &[u8]) -> impl Iterator<Item = u8> + '_ {
    bytes.windows(4).filter_map(|at| match at {
        [0, 0, 1, first] => Some(first & 31),
        _ => None,
    })
}

/// `bytes` with how to read them in front. Not every encoder repeats that
/// with every whole picture, and a friend who comes back has missed the first.
fn with_headers(mft: &IMFTransform, bytes: Vec<u8>) -> Result<Vec<u8>> {
    let (mut at, mut length) = (std::ptr::null_mut(), 0);
    unsafe {
        mft.GetOutputCurrentType(0)?.GetAllocatedBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut at, &mut length)?;
        // SAFETY: it gave this many bytes, which are ours to free.
        let mut whole = std::slice::from_raw_parts(at, length as usize).to_vec();
        CoTaskMemFree(Some(at as *const c_void));
        whole.extend(bytes);
        Ok(whole)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use std::time::Instant;

    const SHAPE: Shape = Shape { width: 1280, height: 720, fps: 60 };

    /// An encoder with what it has said and been given.
    struct Rig {
        encoder: Encoder,
        told: Receiver<Told>,
        ready: usize,
        given: usize,
    }

    fn start(maker: &Maker, shape: Shape, kbps: u32) -> Rig {
        let (tell, told) = channel();
        let encoder = maker.start(shape, kbps, Arc::new(move |what| drop(tell.send(what)))).unwrap();
        Rig { encoder, told, ready: 0, given: 0 }
    }

    /// A picture that moves and has grain in it, so it costs something.
    fn moving(shape: Shape, at: usize) -> Nv12 {
        let mut grain = at as u32 + 1;
        Nv12::new(shape, |bytes| {
            for (i, byte) in bytes.iter_mut().enumerate() {
                grain = grain.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *byte = (60 + (i % 1280 + at * 5) / 40 % 2 * 60 + (grain >> 27) as usize) as u8;
            }
        })
        .unwrap()
    }

    impl Rig {
        /// Encodes `count` more pictures, asking for a whole one at each of
        /// `whole`.
        fn encode(&mut self, count: usize, whole: &[usize]) -> Vec<(Vec<u8>, u64, bool)> {
            let (end, mut made) = (self.given + count, Vec::new());
            while made.len() < count {
                while self.ready > 0 && self.given < end {
                    let picture = moving(self.encoder.shape(), self.given);
                    self.encoder.give(&picture, self.given as u64 * 16_667, whole.contains(&self.given)).unwrap();
                    (self.ready, self.given) = (self.ready - 1, self.given + 1);
                }
                match self.told.recv_timeout(Duration::from_secs(5)).expect("it says something") {
                    Told::Ready => self.ready += 1,
                    Told::Picture { bytes, at_us, key } => made.push((bytes, at_us, key)),
                    Told::Failed => panic!("the encoder failed"),
                }
            }
            made
        }
    }

    #[test]
    fn the_units_of_a_stream_are_told_apart() {
        let stream = [0, 0, 0, 1, 0x67, 9, 0, 0, 1, 0x68, 7, 0, 0, 1, 0x65, 1, 2, 0, 0, 3];
        assert_eq!(kinds(&stream).collect::<Vec<_>>(), [7, 8, 5]);
        assert_eq!(kinds(&[0, 0]).count(), 0);
    }

    #[test]
    #[ignore = "needs this PC's encoders"]
    fn every_encoder_gives_whole_pictures_when_asked_and_only_then() {
        let makers = makers();
        assert!(!makers.is_empty());
        for maker in &makers {
            assert!(!maker.name.is_empty(), "the log needs it to tell two cards apart");
            for shape in [SHAPE, Shape { width: 960, height: 540, fps: 30 }] {
                let made = start(maker, shape, 6_000).encode(90, &[40]);
                let whole: Vec<_> = made.iter().enumerate().filter(|(_, picture)| picture.2).map(|(at, _)| at).collect();
                assert_eq!(whole, [0, 40], "card: {}, {shape:?}", maker.card);
                let profile = made[0].0.windows(5).find(|at| at[..4] == [0, 0, 1, 0x67]).map(|at| at[4]);
                assert_eq!(profile, Some(77), "Main, as the page is told");
                for (at, (bytes, at_us, key)) in made.iter().enumerate() {
                    assert_eq!(*at_us, at as u64 * 16_667, "in the order they went in, each with its own time");
                    assert_eq!(kinds(bytes).any(|kind| kind == HEADER), *key, "how to read it comes with each whole one");
                }
            }
        }
    }

    #[test]
    #[ignore = "needs this PC's encoders"]
    fn an_encoder_follows_the_rate_while_it_runs() {
        for maker in &makers() {
            let mut rig = start(maker, SHAPE, 12_000);
            let mut kbps = |to: u32| {
                rig.encoder.rate(to);
                let later = &rig.encode(120, &[])[60..];
                later.iter().map(|picture| picture.0.len()).sum::<usize>() * 8 / 1000
            };
            let (fast, slow) = (kbps(12_000), kbps(3_000));
            println!("card: {}, {fast} then {slow} kbit/s", maker.card);
            assert!((9_000..15_000).contains(&fast), "{fast}");
            assert!((2_000..4_500).contains(&slow), "{slow}");
        }
    }

    #[test]
    #[ignore = "needs this PC's encoders"]
    fn an_encoder_stops_at_once_and_says_nothing_after() {
        for maker in &makers() {
            for _ in 0..3 {
                let mut rig = start(maker, SHAPE, 6_000);
                rig.encode(5, &[]);
                let (told, began) = (rig.told, Instant::now());
                drop(rig.encoder);
                assert!(began.elapsed() < Duration::from_millis(500), "{:?}", began.elapsed());
                std::thread::sleep(Duration::from_millis(100));
                assert!(!told.try_iter().any(|what| matches!(what, Told::Failed)), "stopping isn't failing");
            }
        }
    }

    /// A friend can leave between any two moments of a picture's way through.
    /// The large ones are in the encoder for longer.
    #[test]
    #[ignore = "needs this PC's encoders"]
    fn an_encoder_can_be_stopped_with_a_picture_still_in_it() {
        let large = Shape { width: 3840, height: 2160, fps: 60 };
        let picture = moving(large, 1);
        for maker in makers().iter().filter(|maker| maker.card) {
            for turn in 0..150 {
                let mut rig = start(maker, large, 20_000);
                let (mut made, mut in_it) = (0, 0);
                while made < 2 || in_it == 0 {
                    match rig.told.recv_timeout(Duration::from_secs(5)).expect("it says something") {
                        Told::Ready => {
                            rig.encoder.give(&picture, rig.given as u64 * 16_667, false).unwrap();
                            (rig.given, in_it) = (rig.given + 1, in_it + 1);
                        }
                        Told::Picture { .. } => (made, in_it) = (made + 1, in_it - 1),
                        Told::Failed => panic!("the encoder failed"),
                    }
                }
                std::thread::sleep(Duration::from_micros(turn % 50 * 150));
                let began = Instant::now();
                drop(rig.encoder);
                assert!(began.elapsed() < EMPTIES, "it was left as it is after {:?}", began.elapsed());
            }
        }
    }
}
