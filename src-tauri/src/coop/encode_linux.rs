//! The Linux half of encode.rs: H.264 with openh264, built from source, one
//! picture in and one out.
//!
//! It works on the processor, so it is a `Maker` with `card: false`, as
//! Windows' own encoder is: 30 pictures a second and `View::Slow`. Like that
//! one it does the work on the thread that hands it a picture.
//!
//! The stream is what upstream's Windows build sends and the page's fixed
//! description names: Annex B, Main profile (`4D`) at level 3.2, one picture
//! per picture (no B pictures), how to read it in front of every whole one,
//! HD television's colours, and whole pictures only when asked for.

use openh264::encoder::{
    BitRate, Complexity, EncoderConfig, FrameRate, FrameType, IntraFramePeriod, Level, Profile, RateControlMode,
    SpsPpsStrategy, UsageType, VuiConfig,
};
use openh264::formats::YUVSource;
use openh264::{OpenH264API, Timestamp};
use openh264_sys2 as sys;
use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

pub type Result<T> = std::result::Result<T, String>;

/// One encoded picture, as an H.264 byte stream (Annex B).
pub struct Encoded {
    pub bytes: Vec<u8>,
    /// When it was captured, in microseconds by this PC's monotonic clock.
    pub at_us: u64,
    /// Whether it can be shown without the pictures before it.
    pub key: bool,
    /// How many of its packets one repair packet covers (`Setting::k`).
    pub k: usize,
}

/// What an encoder says, while it is handed a picture.
pub enum Told {
    /// It takes one more picture.
    Ready,
    Picture { bytes: Vec<u8>, at_us: u64, key: bool },
    /// It has stopped working, and says nothing more.
    #[allow(dead_code, reason = "openh264 says so from `give`")]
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

/// A picture in NV12.
#[derive(Clone)]
pub struct Nv12(Arc<Vec<u8>>);

impl Nv12 {
    /// A picture of `shape` with what `fill` writes in it: every row of
    /// brightness, then every row of colour, with nothing between them.
    pub fn new(shape: Shape, fill: impl FnOnce(&mut [u8])) -> Result<Nv12> {
        let mut bytes = vec![0; shape.bytes()];
        fill(&mut bytes);
        Ok(Nv12(Arc::new(bytes)))
    }

    #[cfg(test)]
    pub fn read(&self) -> Vec<u8> {
        self.0.to_vec()
    }
}

/// An encoder this PC has.
pub struct Maker {
    pub card: bool,
    pub name: String,
}

/// openh264, which is part of Omoio.
pub fn makers() -> Vec<Maker> {
    vec![Maker { card: false, name: "openh264".into() }]
}

impl Maker {
    /// Starts it. It says `Told::Ready` before it takes the first picture.
    pub fn start(&self, shape: Shape, kbps: u32, tell: Tell) -> Result<Encoder> {
        let inner = Inner::new(shape, kbps)?;
        tell(Told::Ready);
        Ok(Encoder { shape, tell, inner: RefCell::new(inner) })
    }
}

struct Inner {
    encoder: openh264::encoder::Encoder,
    kbps: u32,
    /// The kbit/s the encoder was last told of.
    told: u32,
    /// The colour planes apart, as openh264 takes them.
    u: Vec<u8>,
    v: Vec<u8>,
}

impl Inner {
    fn new(shape: Shape, kbps: u32) -> Result<Inner> {
        let config = EncoderConfig::new()
            .bitrate(BitRate::from_bps(kbps.saturating_mul(1000)))
            .max_frame_rate(FrameRate::from_hz(shape.fps as f32))
            .rate_control_mode(RateControlMode::Bitrate)
            // One picture in is one picture out, or the capture takes the
            // encoder for hung.
            .skip_frames(false)
            .profile(Profile::Main)
            .level(Level::Level_3_2)
            // Each picture is late by as long as it takes to encode.
            .complexity(Complexity::Low)
            .usage_type(UsageType::CameraVideoRealTime)
            .sps_pps_strategy(SpsPpsStrategy::ConstantId)
            // Whole pictures come when they are asked for, not at a change of
            // scene or after a while.
            .scene_change_detect(false)
            .intra_frame_period(IntraFramePeriod::from_num_frames(0))
            .vui(VuiConfig::bt709());
        let encoder = openh264::encoder::Encoder::with_api_config(OpenH264API::from_source(), config)
            .map_err(|why| why.to_string())?;
        let half = shape.width as usize * shape.height as usize / 4;
        Ok(Inner { encoder, kbps, told: kbps, u: vec![0; half], v: vec![0; half] })
    }

    /// Tells the encoder the rate. It takes it only once it has had a picture.
    fn set_rate(&mut self) {
        if self.told == self.kbps {
            return;
        }
        let bits = i32::try_from(self.kbps.saturating_mul(1000)).unwrap_or(i32::MAX);
        let mut to = sys::SBitrateInfo { iLayer: sys::SPATIAL_LAYER_ALL, iBitrate: bits };
        // SAFETY: the option takes this struct, read during the call, and the
        // encoder is set up by then.
        let done = unsafe {
            self.encoder.raw_api().set_option(sys::ENCODER_OPTION_BITRATE, std::ptr::from_mut(&mut to).cast())
        };
        if done == 0 {
            self.told = self.kbps;
        }
    }
}

/// NV12 taken apart.
struct Planes<'a> {
    size: (usize, usize),
    y: &'a [u8],
    u: &'a [u8],
    v: &'a [u8],
}

impl YUVSource for Planes<'_> {
    fn dimensions(&self) -> (usize, usize) {
        self.size
    }

    fn strides(&self) -> (usize, usize, usize) {
        (self.size.0, self.size.0 / 2, self.size.0 / 2)
    }

    fn y(&self) -> &[u8] {
        self.y
    }

    fn u(&self) -> &[u8] {
        self.u
    }

    fn v(&self) -> &[u8] {
        self.v
    }
}

/// An encoder at work.
pub struct Encoder {
    shape: Shape,
    tell: Tell,
    inner: RefCell<Inner>,
}

impl Encoder {
    pub fn shape(&self) -> Shape {
        self.shape
    }

    /// Changes how much it may use from the next picture on.
    pub fn rate(&mut self, kbps: u32) {
        self.inner.get_mut().kbps = kbps;
    }

    /// Hands it a picture, which it must have asked for with `Told::Ready`.
    /// With `whole` it can be shown without the ones before it.
    pub fn give(&self, picture: &Nv12, at_us: u64, whole: bool) -> Result<()> {
        let size = (self.shape.width as usize, self.shape.height as usize);
        let (y, colours) = picture.0.split_at_checked(size.0 * size.1).ok_or("a picture of another size")?;
        let (bytes, key) = {
            let mut inner = self.inner.try_borrow_mut().map_err(|_| "the encoder is busy")?;
            inner.set_rate();
            let Inner { encoder, u, v, .. } = &mut *inner;
            for ((u, v), two) in u.iter_mut().zip(v.iter_mut()).zip(colours.chunks_exact(2)) {
                if let [first, second] = two {
                    (*u, *v) = (*first, *second);
                }
            }
            if whole {
                encoder.force_intra_frame();
            }
            let planes = Planes { size, y, u, v };
            let made = encoder.encode_at(&planes, Timestamp::from_millis(at_us / 1000)).map_err(|why| why.to_string())?;
            let key = made.frame_type() == FrameType::IDR;
            (made.to_vec(), key)
        };
        if !bytes.is_empty() {
            (self.tell)(Told::Picture { bytes, at_us, key });
        }
        (self.tell)(Told::Ready);
        Ok(())
    }

    pub fn end(self, _within: Duration) -> bool {
        true
    }

    pub fn leave(self) {}
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Receiver};
    use std::time::Instant;

    const SHAPE: Shape = Shape { width: 1280, height: 720, fps: 30 };

    /// The kinds of unit in a stream.
    fn kinds(bytes: &[u8]) -> Vec<u8> {
        bytes.windows(4).filter(|at| at[..3] == [0, 0, 1]).map(|at| at[3] & 31).collect()
    }

    /// A picture that moves and has grain in it, so it costs something.
    fn moving(shape: Shape, at: usize) -> Nv12 {
        let mut grain = at as u32 + 1;
        Nv12::new(shape, |bytes| {
            let width = shape.width as usize;
            for (i, byte) in bytes.iter_mut().enumerate() {
                grain = grain.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *byte = (60 + (i % width + at * 5) / 40 % 2 * 60 + (grain >> 27) as usize) as u8;
            }
        })
        .unwrap()
    }

    struct Rig {
        encoder: Encoder,
        told: Receiver<Told>,
        given: u64,
    }

    fn start(shape: Shape, kbps: u32) -> Rig {
        let (tell, told) = channel();
        let tell = std::sync::Mutex::new(tell);
        let encoder = makers()[0].start(shape, kbps, Arc::new(move |what| drop(tell.lock().unwrap().send(what)))).unwrap();
        Rig { encoder, told, given: 0 }
    }

    impl Rig {
        fn encode(&mut self, count: usize, whole: &[usize]) -> Vec<(Vec<u8>, u64, bool)> {
            let mut made = Vec::new();
            for _ in 0..count {
                let picture = moving(self.encoder.shape(), self.given as usize);
                let at = self.given * 1_000_000 / u64::from(self.encoder.shape().fps);
                self.encoder.give(&picture, at, whole.contains(&(self.given as usize))).unwrap();
                self.given += 1;
            }
            for told in self.told.try_iter() {
                if let Told::Picture { bytes, at_us, key } = told {
                    made.push((bytes, at_us, key));
                }
            }
            made
        }
    }

    #[test]
    fn openh264_gives_whole_pictures_when_asked_and_only_then_in_main_profile() {
        for shape in [SHAPE, Shape { width: 960, height: 540, fps: 30 }] {
            let made = start(shape, 6_000).encode(90, &[40]);
            assert_eq!(made.len(), 90, "one out for each in");
            let whole: Vec<_> = made.iter().enumerate().filter(|(_, picture)| picture.2).map(|(at, _)| at).collect();
            assert_eq!(whole, [0, 40], "{shape:?}");
            let at = made[0].0.windows(7).find(|at| at[..4] == [0, 0, 1, 0x67]).expect("how to read it");
            println!("profile {:02x}, constraints {:02x}, level {:02x}", at[4], at[5], at[6]);
            assert_eq!(at[4], 0x4D, "Main, as the page is told");
            assert_eq!(at[6], 0x20, "level 3.2");
            for (at, (bytes, at_us, key)) in made.iter().enumerate() {
                assert_eq!(*at_us, at as u64 * 1_000_000 / 30);
                assert_eq!(kinds(bytes).contains(&7), *key, "how to read it comes with each whole one");
                assert_eq!(kinds(bytes).contains(&5), *key);
            }
        }
    }

    #[test]
    fn an_encoder_follows_the_rate_while_it_runs() {
        let mut rig = start(SHAPE, 12_000);
        let mut kbps = |to: u32| {
            rig.encoder.rate(to);
            let later = rig.encode(90, &[]);
            later[45..].iter().map(|picture| picture.0.len()).sum::<usize>() * 8 * 30 / 45 / 1000
        };
        let (fast, slow, again) = (kbps(12_000), kbps(3_000), kbps(8_000));
        println!("{fast}, {slow}, then {again} kbit/s");
        assert!((8_000..16_000).contains(&fast), "{fast}");
        assert!((2_000..4_500).contains(&slow), "{slow}");
        assert!((5_500..11_000).contains(&again), "{again}");
    }

    #[test]
    #[ignore = "a measurement, for a release build"]
    fn how_long_a_picture_takes_to_encode() {
        for shape in [SHAPE, Shape { width: 960, height: 540, fps: 30 }] {
            let rig = start(shape, 8_000);
            let pictures: Vec<_> = (0..120).map(|at| moving(shape, at)).collect();
            let began = Instant::now();
            for (at, picture) in pictures.iter().enumerate() {
                rig.encoder.give(picture, at as u64 * 33_333, false).unwrap();
            }
            println!("{}x{}: {:.1} ms a picture", shape.width, shape.height, began.elapsed().as_secs_f64() * 1000.0 / 120.0);
        }
    }
}
