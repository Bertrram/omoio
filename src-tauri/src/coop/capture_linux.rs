//! The Linux half of capture.rs: the game's window, that window and nothing
//! else on the screen, read from the X server.
//!
//! XComposite keeps the window's whole content in a pixmap of its own, with a
//! compositor or without one, so what lies over it, Omoio's menu included, is
//! never in the picture and takes nothing out of it. XShm reads that pixmap
//! into memory the two programs share. Damage says when the window has drawn.
//! The processor then shrinks the picture, puts black bars where the shape
//! differs and turns it into NV12, as the graphics card does on Windows.

use super::{fit, Wake};
use crate::coop::encode::{Nv12, Shape};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::composite::{ConnectionExt as _, Redirect};
use x11rb::protocol::damage::{ConnectionExt as _, ReportLevel};
use x11rb::protocol::shm::ConnectionExt as _;
use x11rb::protocol::xproto::{ChangeWindowAttributesAux, ConnectionExt as _, EventMask, ImageFormat};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

/// Without a word from Damage for this long the window is read all the same,
/// since a driver that says nothing would else leave the friend with one
/// picture.
const UNTOLD: Duration = Duration::from_millis(100);
/// At most one word of a new picture in this long.
const APART: Duration = Duration::from_millis(4);
/// How long the event thread sleeps before it looks whether it should stop.
const LOOK_MS: i32 = 20;

pub(super) type Made<T> = Result<T, String>;

/// Writes down which step of a capture the X server turned down, and with
/// what.
pub(super) fn failed(step: &'static str) -> impl FnOnce(String) -> String {
    move |why| {
        crate::omoio_log::line(&format!("a friend's picture: {step} failed: {why}"));
        why
    }
}

fn say(why: impl std::fmt::Display) -> String {
    why.to_string()
}

/// Lets this thread go before the game's when all of the processor is in use,
/// or the friend's picture stops for as long as it waits. Linux allows that
/// only to some, so it is asked of the kernel and then of RealtimeKit, and
/// done without when both say no.
pub(in crate::coop) fn go_first() {
    const NICE: i32 = -8;
    // SAFETY: each only takes and returns numbers.
    let thread = unsafe { libc::syscall(libc::SYS_gettid) };
    let raised = unsafe { libc::setpriority(libc::PRIO_PROCESS, thread as libc::id_t, NICE) } == 0;
    if raised {
        return;
    }
    let _ = zbus::blocking::Connection::system().and_then(|bus| {
        bus.call_method(
            Some("org.freedesktop.RealtimeKit1"),
            "/org/freedesktop/RealtimeKit1",
            Some("org.freedesktop.RealtimeKit1"),
            "MakeThreadHighPriority",
            &(thread as u64, NICE),
        )
        .map(drop)
    });
}

/// Whether `window` is one of process `pid`'s. A window that has closed is
/// nobody's, and its number may be another's later.
pub(super) fn belongs(window: isize, pid: u32) -> bool {
    let owner = crate::x11::pid_of(window);
    owner != 0 && owner == pid
}

/// Whether `window` is minimised, or hidden as the game's is behind Big
/// Picture.
pub(super) fn away(window: isize) -> bool {
    crate::x11::minimised(window) || !crate::x11::visible(window)
}

/// A picture of the window, which stays in the X server until it is read.
pub(super) struct Shot {
    /// When the window said it had drawn, on this PC's monotonic clock.
    pub(super) at_us: u64,
}

/// Memory the X server writes into.
struct Shared {
    segment: u32,
    at: *mut u8,
    size: usize,
}

// SAFETY: the memory is this struct's alone on this side, and is read only
// after the server has answered that it wrote it.
unsafe impl Send for Shared {}

impl Shared {
    fn new(conn: &RustConnection, size: usize) -> Made<Shared> {
        // SAFETY: a new private segment, attached where the kernel likes and
        // marked to go once both sides have let go of it.
        unsafe {
            let id = libc::shmget(libc::IPC_PRIVATE, size, libc::IPC_CREAT | 0o600);
            if id < 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let at = libc::shmat(id, std::ptr::null(), 0);
            if at as isize == -1 {
                libc::shmctl(id, libc::IPC_RMID, std::ptr::null_mut());
                return Err(std::io::Error::last_os_error().to_string());
            }
            let attached = conn
                .generate_id()
                .map_err(say)
                .and_then(|segment| {
                    conn.shm_attach(segment, id as u32, false).map_err(say)?.check().map_err(say)?;
                    Ok(segment)
                });
            libc::shmctl(id, libc::IPC_RMID, std::ptr::null_mut());
            match attached {
                Ok(segment) => Ok(Shared { segment, at: at.cast(), size }),
                Err(why) => {
                    libc::shmdt(at);
                    Err(why)
                }
            }
        }
    }

    fn bytes(&self) -> &[u8] {
        // SAFETY: attached with this many bytes until `Drop`.
        unsafe { std::slice::from_raw_parts(self.at, self.size) }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // SAFETY: attached in `new`, and detached once.
        unsafe { libc::shmdt(self.at.cast()) };
    }
}

/// The capture of one window.
pub(super) struct Grab {
    conn: RustConnection,
    window: u32,
    shared: Option<Shared>,
    /// Whether XShm can be used, which a server on another machine can't.
    shm: bool,
    stop: Arc<AtomicBool>,
    scaled: Scaled,
}

impl Grab {
    pub(super) fn start(window: isize, wake: Sender<Wake>) -> Made<Grab> {
        let window = u32::try_from(window).map_err(say)?;
        let (conn, _) = x11rb::connect(None).map_err(say).map_err(failed("reaching the X server"))?;
        let version = conn.composite_query_version(0, 4).map_err(say)?.reply().map_err(say);
        let version = version.map_err(failed("asking for XComposite"))?;
        // Named pixmaps came with 0.2.
        if (version.major_version, version.minor_version) < (0, 2) {
            return Err(failed("finding XComposite 0.2 on this X server")("too old".into()));
        }
        let shm = conn.shm_query_version().ok().and_then(|asked| asked.reply().ok()).is_some();
        // Automatic: the window stays on the screen as before.
        conn.composite_redirect_window(window, Redirect::AUTOMATIC)
            .map_err(say)?
            .check()
            .map_err(say)
            .map_err(failed("asking for the game's window"))?;

        let stop = Arc::new(AtomicBool::new(false));
        watch(window, wake, stop.clone()).map_err(failed("waiting for pictures"))?;
        Ok(Grab { conn, window, shared: None, shm, stop, scaled: Scaled::default() })
    }

    /// The newest picture, if the window is one that can be read.
    pub(super) fn newest(&mut self) -> Made<Option<Shot>> {
        if away(self.window as isize) {
            return Ok(None);
        }
        Ok(Some(Shot { at_us: crate::coop::clock_us() }))
    }

    /// The window's content as a picture of `shape`, in the middle.
    pub(super) fn read(&mut self, _shot: &Shot, shape: Shape) -> Made<Nv12> {
        // Named anew for each picture. Under Xwayland a Vulkan or OpenGL game
        // shows each of its pictures by giving the window another pixmap, with
        // nothing that says so, and a name kept from before stays on the old
        // one: the friend would see the first, black picture for good.
        let id = self.conn.generate_id().map_err(say)?;
        self.conn.composite_name_window_pixmap(self.window, id).map_err(say)?.check().map_err(say)?;
        let read = self.read_pixmap(id, shape);
        let _ = self.conn.free_pixmap(id);
        read
    }

    fn read_pixmap(&mut self, id: u32, shape: Shape) -> Made<Nv12> {
        // The pixmap's own size, which holds the window's border.
        let size = self.conn.get_geometry(id).map_err(say)?.reply().map_err(say)?;
        let border = self.conn.get_geometry(self.window).map_err(say)?.reply().map_err(say)?.border_width;
        let inner = |side: u16| side.saturating_sub(border.saturating_mul(2));
        let (wide, high) = (inner(size.width), inner(size.height));
        let (width, height) = (usize::from(wide), usize::from(high));
        let deep = size.depth == 30;
        if !matches!(size.depth, 24 | 30 | 32) || width == 0 || height == 0 {
            return Err(format!("a window {width} by {height} with {} bits of colour", size.depth));
        }
        let (at, need) = (border as i16, width * height * 4);
        if self.shm && self.shared.as_ref().is_none_or(|shared| shared.size < need) {
            if let Some(old) = self.shared.take() {
                let _ = self.conn.shm_detach(old.segment);
            }
            match Shared::new(&self.conn, need) {
                Ok(shared) => self.shared = Some(shared),
                Err(why) => {
                    failed("sharing memory with the X server")(why);
                    self.shm = false;
                }
            }
        }
        let fetched;
        let pixels: &[u8] = match &self.shared {
            Some(shared) if self.shm => {
                self.conn
                    .shm_get_image(
                        id,
                        at,
                        at,
                        wide,
                        high,
                        !0,
                        ImageFormat::Z_PIXMAP.into(),
                        shared.segment,
                        0,
                    )
                    .map_err(say)?
                    .reply()
                    .map_err(say)?;
                shared.bytes()
            }
            _ => {
                let image = self
                    .conn
                    .get_image(ImageFormat::Z_PIXMAP, id, at, at, wide, high, !0)
                    .map_err(say)?
                    .reply()
                    .map_err(say)?;
                fetched = image.data;
                &fetched
            }
        };
        let pixels = pixels.get(..need).ok_or("a picture that is cut short")?;
        let source = Picture { bytes: pixels, width, height };
        let scaled = &mut self.scaled;
        Nv12::new(shape, |into| turn(source, deep, shape, scaled, into))
    }
}

impl Drop for Grab {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(shared) = self.shared.take() {
            let _ = self.conn.shm_detach(shared.segment);
        }
        let _ = self.conn.composite_unredirect_window(self.window, Redirect::AUTOMATIC);
        let _ = self.conn.flush();
    }
}

/// Listens to the window on a connection of its own, until `stop`, and wakes
/// the capture when it has drawn, changed or gone.
fn watch(window: u32, wake: Sender<Wake>, stop: Arc<AtomicBool>) -> Made<()> {
    let (conn, _) = x11rb::connect(None).map_err(say)?;
    conn.damage_query_version(1, 1).map_err(say)?.reply().map_err(say)?;
    let events = ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY);
    conn.change_window_attributes(window, &events).map_err(say)?.check().map_err(say)?;
    let damage = conn.generate_id().map_err(say)?;
    conn.damage_create(damage, window, ReportLevel::NON_EMPTY).map_err(say)?.check().map_err(say)?;
    std::thread::spawn(move || {
        go_first();
        let fd = conn.stream().as_raw_fd();
        let mut told = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            let mut drawn = false;
            loop {
                match conn.poll_for_event() {
                    Ok(Some(Event::DamageNotify(_))) => {
                        let _ = conn.damage_subtract(damage, x11rb::NONE, x11rb::NONE);
                        let _ = conn.flush();
                        drawn = true;
                    }
                    Ok(Some(Event::DestroyNotify(gone))) if gone.window == window => {
                        let _ = wake.send(Wake::Closed);
                        return;
                    }
                    // A window shown again or of another size is read anew.
                    Ok(Some(Event::MapNotify(_) | Event::UnmapNotify(_) | Event::ConfigureNotify(_) | Event::ReparentNotify(_))) => {
                        drawn = true;
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(_) => return,
                }
            }
            if drawn || told.elapsed() >= UNTOLD {
                told = Instant::now();
                if wake.send(Wake::Frame).is_err() {
                    return;
                }
                std::thread::sleep(APART);
                continue;
            }
            let mut ready = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            // SAFETY: one struct, and it says so.
            unsafe { libc::poll(&mut ready, 1, LOOK_MS) };
        }
        let _ = conn.damage_destroy(damage);
        let _ = conn.flush();
    });
    Ok(())
}

/// Pixels of four bytes, blue first, row after row.
#[derive(Clone, Copy)]
struct Picture<'a> {
    bytes: &'a [u8],
    width: usize,
    height: usize,
}

/// Room for a picture that is made smaller, kept from one to the next.
#[derive(Default)]
struct Scaled {
    sized: Vec<u8>,
    /// For every column: the two columns it is made of, and how much of the
    /// second, of 256.
    columns: Vec<(usize, usize, u32)>,
}

/// `source` half as wide and half as high, each pixel the mean of four.
fn halve(source: Picture, into: &mut Vec<u8>) -> (usize, usize) {
    let (width, height) = (source.width / 2, source.height / 2);
    into.resize(width * height * 4, 0);
    let stride = source.width * 4;
    for (row, two) in into.chunks_exact_mut(width * 4).zip(source.bytes.chunks_exact(stride * 2)) {
        let (top, bottom) = two.split_at(stride);
        for ((pixel, top), bottom) in row.chunks_exact_mut(4).zip(top.chunks_exact(8)).zip(bottom.chunks_exact(8)) {
            let (a, b) = top.split_at(4);
            let (c, d) = bottom.split_at(4);
            for ((((out, a), b), c), d) in pixel.iter_mut().zip(a).zip(b).zip(c).zip(d) {
                *out = ((u16::from(*a) + u16::from(*b) + u16::from(*c) + u16::from(*d) + 2) / 4) as u8;
            }
        }
    }
    (width, height)
}

/// `source` at `width` by `height`, each pixel made of the four around it.
fn resize(source: Picture, width: usize, height: usize, columns: &mut Vec<(usize, usize, u32)>, into: &mut Vec<u8>) {
    into.resize(width * height * 4, 0);
    // Where the middle of pixel `at` of `to` falls among `from` of them.
    let place = |at: usize, to: usize, from: usize| {
        let position = ((at as u64 * 2 + 1) * from as u64 * 128 / to as u64).saturating_sub(128);
        let first = (position / 256) as usize;
        (first.min(from - 1), (first + 1).min(from - 1), (position % 256) as u32)
    };
    columns.clear();
    columns.extend((0..width).map(|at| place(at, width, source.width)));
    let stride = source.width * 4;
    for (at, row) in into.chunks_exact_mut(width * 4).enumerate() {
        let (first, second, down) = place(at, height, source.height);
        let line = |row: usize| source.bytes.get(row * stride..(row + 1) * stride).unwrap_or_default();
        let (top, bottom) = (line(first), line(second));
        for (pixel, &(left, right, across)) in row.chunks_exact_mut(4).zip(columns.iter()) {
            let at = |line: &[u8], column: usize| {
                line.get(column * 4..).and_then(|rest| rest.first_chunk::<4>()).copied().unwrap_or_default()
            };
            let (a, b, c, d) = (at(top, left), at(top, right), at(bottom, left), at(bottom, right));
            for ((((out, a), b), c), d) in pixel.iter_mut().zip(a).zip(b).zip(c).zip(d) {
                let above = u32::from(a) * (256 - across) + u32::from(b) * across;
                let below = u32::from(c) * (256 - across) + u32::from(d) * across;
                *out = ((above * (256 - down) + below * down + 32_768) >> 16) as u8;
            }
        }
    }
}

/// A window of 30 bits of colour as one of 24, in place.
fn shallow(pixels: &mut [u8]) {
    for pixel in pixels.chunks_exact_mut(4) {
        if let Ok(four) = <&mut [u8; 4]>::try_from(pixel) {
            let value = u32::from_le_bytes(*four);
            *four = [(value >> 2) as u8, (value >> 12) as u8, (value >> 22) as u8, 0];
        }
    }
}

/// `source` as NV12 of `shape`, in the middle and as large as it fits, with
/// HD television's colours (ITU-R BT.709, 16 to 235).
fn turn(source: Picture, deep: bool, shape: Shape, scaled: &mut Scaled, into: &mut [u8]) {
    let whole = crate::win_types::RECT { left: 0, top: 0, right: source.width as i32, bottom: source.height as i32 };
    let at = fit(whole, shape);
    let (width, height) = ((at.right - at.left) as usize, (at.bottom - at.top) as usize);
    let (left, top) = (at.left as usize, at.top as usize);
    let Scaled { sized, columns } = scaled;
    let owned;
    let mut picture = source;
    if deep {
        let mut pixels = source.bytes.to_vec();
        shallow(&mut pixels);
        owned = pixels;
        picture = Picture { bytes: &owned, ..picture };
    }
    // Made smaller by more than half at once, pixels would be passed over.
    let mut halved: Option<(Vec<u8>, usize, usize)> = None;
    loop {
        let from = halved.as_ref().map_or(picture, |(bytes, width, height)| {
            Picture { bytes, width: *width, height: *height }
        });
        if from.width < width * 2 || from.height < height * 2 {
            break;
        }
        let mut into = Vec::new();
        let (width, height) = halve(from, &mut into);
        halved = Some((into, width, height));
    }
    if let Some((bytes, width, height)) = &halved {
        picture = Picture { bytes, width: *width, height: *height };
    }
    if (picture.width, picture.height) != (width, height) {
        resize(picture, width, height, columns, sized);
        picture = Picture { bytes: sized, width, height };
    }

    let stride = shape.width as usize;
    let (bright, colour) = into.split_at_mut(stride * shape.height as usize);
    bright.fill(16);
    colour.fill(128);
    for (row, from) in bright.chunks_exact_mut(stride).skip(top).zip(picture.bytes.chunks_exact(width * 4)) {
        for (out, pixel) in row.iter_mut().skip(left).zip(from.chunks_exact(4)) {
            let [blue, green, red, _] = pixel else { continue };
            let light = 11_966 * u32::from(*red) + 40_254 * u32::from(*green) + 4_064 * u32::from(*blue);
            *out = (16 + ((light + 32_768) >> 16)) as u8;
        }
    }
    let rows = picture.bytes.chunks_exact(width * 8);
    for (row, two) in colour.chunks_exact_mut(stride).skip(top / 2).zip(rows) {
        let (upper, lower) = two.split_at(width * 4);
        for ((out, a), b) in row.chunks_exact_mut(2).skip(left / 2).zip(upper.chunks_exact(8)).zip(lower.chunks_exact(8)) {
            let sum = |channel: usize| {
                [a.get(channel), a.get(channel + 4), b.get(channel), b.get(channel + 4)]
                    .into_iter()
                    .map(|value| value.map_or(0, |&value| i32::from(value)))
                    .sum::<i32>()
            };
            let (blue, green, red) = (sum(0), sum(1), sum(2));
            // Four pixels, so four times the sums for one.
            let u = -6_596 * red - 22_189 * green + 28_784 * blue;
            let v = 28_784 * red - 26_145 * green - 2_639 * blue;
            if let [first, second] = out {
                *first = (128 + ((u + 131_072) >> 18)).clamp(0, 255) as u8;
                *second = (128 + ((v + 131_072) >> 18)).clamp(0, 255) as u8;
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    const SHAPE: Shape = Shape { width: 1280, height: 720, fps: 30 };

    /// A colour as HD television has it (ITU-R BT.709, 16 to 235).
    fn hd([red, green, blue]: [u8; 3]) -> [i32; 3] {
        let [red, green, blue] = [red, green, blue].map(|value| f64::from(value) / 255.0);
        let light = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
        [16.0 + 219.0 * light, 128.0 + 224.0 * (blue - light) / 1.8556, 128.0 + 224.0 * (red - light) / 1.5748]
            .map(|value| value.round() as i32)
    }

    fn at(picture: &[u8], x: usize, y: usize) -> [i32; 3] {
        let colour = 1280 * 720 + y / 2 * 1280 + x / 2 * 2;
        [picture[y * 1280 + x].into(), picture[colour].into(), picture[colour + 1].into()]
    }

    fn turned(width: usize, height: usize, rgb: [u8; 3], deep: bool) -> Vec<u8> {
        let [red, green, blue] = rgb;
        let pixel = if deep {
            let ten = |value: u8| u32::from(value) << 2;
            (ten(red) << 20 | ten(green) << 10 | ten(blue)).to_le_bytes()
        } else {
            [blue, green, red, 0]
        };
        let bytes = pixel.repeat(width * height);
        let mut into = vec![0; 1280 * 720 * 3 / 2];
        turn(Picture { bytes: &bytes, width, height }, deep, SHAPE, &mut Scaled::default(), &mut into);
        into
    }

    #[test]
    fn colours_come_out_as_hd_television_has_them_at_every_size() {
        let colours = [[0; 3], [255; 3], [255, 0, 0], [0, 255, 0], [0, 0, 255], [30, 120, 200]];
        for colour in colours {
            for (width, height) in [(1280, 720), (1920, 1080), (640, 360), (3840, 2160), (801, 451), (6000, 3000)] {
                let picture = turned(width, height, colour, false);
                let found = at(&picture, 640, 360);
                assert!(
                    found.iter().zip(hd(colour)).all(|(one, other)| (one - other).abs() <= 2),
                    "{colour:?} from {width}x{height}: {found:?}, not {:?}",
                    hd(colour)
                );
            }
            let deep = at(&turned(1280, 720, colour, true), 640, 360);
            assert!(deep.iter().zip(hd(colour)).all(|(one, other)| (one - other).abs() <= 2), "30 bits: {deep:?}");
        }
    }

    #[test]
    fn a_window_of_another_shape_has_black_bars() {
        let picture = turned(1024, 768, [255; 3], false);
        let black = hd([0; 3]);
        assert_eq!((at(&picture, 100, 360), at(&picture, 159, 0)), (black, black), "at the sides");
        assert_eq!(at(&picture, 160, 0), hd([255; 3]));
        assert_eq!((at(&picture, 1119, 719), at(&picture, 1120, 719)), (hd([255; 3]), black));
        let wide = turned(2560, 1080, [255; 3], false);
        assert_eq!((at(&wide, 640, 89), at(&wide, 640, 90)), (black, hd([255; 3])), "above and below");
    }

    #[test]
    #[ignore = "a measurement, for a release build"]
    fn how_long_a_picture_takes_to_turn() {
        for (width, height) in [(1280, 720), (1920, 1080), (2560, 1440)] {
            let bytes: Vec<u8> = (0..width * height * 4).map(|at| (at % 251) as u8).collect();
            let mut into = vec![0; 1280 * 720 * 3 / 2];
            let mut scaled = Scaled::default();
            let began = Instant::now();
            for _ in 0..60 {
                turn(Picture { bytes: &bytes, width, height }, false, SHAPE, &mut scaled, &mut into);
            }
            println!("{width}x{height} to 720p: {:.1} ms", began.elapsed().as_secs_f64() * 1000.0 / 60.0);
        }
    }
}
