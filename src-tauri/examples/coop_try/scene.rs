//! A window with a moving picture in it, in place of a game. It draws the
//! way games do, with Direct3D 11.
//!
//! On top of the picture is the time each one was drawn, as 32 squares that
//! are black or white, so whoever sees it can tell how old it is, and six
//! squares in known colours. No part of it is anything like magenta, which
//! is left for a window that shouldn't be in the picture.
//!
//! With a friend it also has a square the friend's stick moves, one that is
//! white while the friend holds a button, and a bar that flashes at the start
//! of every second, when the beep is (beep.rs).
//!
//! The example and the tests in src/coop/capture.rs both read this file.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::sync_channel;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::core::{w, Interface, Result};
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// A square of the clock, and the side of a coloured one, in pixels.
pub const BIT: usize = 16;
pub const PATCH: usize = 40;
/// Where the coloured squares start.
pub const PATCHES_AT: (usize, usize) = (640, 8);
/// Red, green and blue of each.
pub const PATCHES: [[u8; 3]; 6] = [[220, 30, 30], [30, 200, 30], [30, 30, 220], [255, 255, 255], [0, 0, 0], [128, 128, 128]];

/// Where the friend's buttons show, and the bar that flashes.
pub const HELD_AT: (usize, usize) = (896, 8);
const FLASH_AT: (u32, u32) = (640, 56);
const FLASH: (u32, u32) = (296, 16);

/// The friend's square: its side, its place at rest, how far it goes either
/// way, and its colour as red, green and blue.
const FRIEND: u32 = 56;
const FRIEND_AT: (i32, i32) = (180, 560);
const FRIEND_GOES: (i32, i32) = (150, 80);
const FRIEND_IS: [u8; 3] = [240, 150, 40];

/// The friend's buttons and left stick as in a pad packet, and whether the
/// beep is on.
#[derive(Clone, Copy)]
pub struct Friend {
    pub buttons: u16,
    pub stick: [u8; 2],
    pub beeps: bool,
}

/// The picture it scrolls over.
const WIDE: usize = 4096;
const HIGH: usize = 2048;

pub struct Scene {
    pub window: isize,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// What a scene looks like.
#[derive(Clone, Copy)]
pub struct Look {
    pub at: (i32, i32),
    /// Of the picture, without the frame.
    pub size: (i32, i32),
    /// Whether it has a title bar and a border.
    pub framed: bool,
    /// Whether it draws every pixel of the screen, or lets Windows enlarge
    /// it where the screen is at more than 100%, as an old game does.
    pub sharp: bool,
    pub fps: u32,
}

impl Scene {
    /// Opens one, which draws `clock` on each picture as it goes out.
    #[allow(dead_code)]
    pub fn open(look: Look, clock: impl Fn() -> u32 + Send + 'static) -> Scene {
        Scene::open_with(look, clock, || None)
    }

    /// Whether its window was closed.
    #[allow(dead_code)]
    pub fn over(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// `open` with what `friend` says of a friend's pad in it.
    pub fn open_with(look: Look, clock: impl Fn() -> u32 + Send + 'static, friend: impl Fn() -> Option<Friend> + Send + 'static) -> Scene {
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let (say, opened) = sync_channel(1);
        let thread = std::thread::spawn(move || unsafe {
            timeBeginPeriod(1);
            SetThreadDpiAwarenessContext(if look.sharp { DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 } else { DPI_AWARENESS_CONTEXT_UNAWARE });
            let window = make(look).unwrap();
            let mut drawing = Drawing::new(window).unwrap();
            say.send(window.0 as isize).unwrap();
            let began = Instant::now();
            let mut turn = 0u32;
            while !stopping.load(Ordering::Relaxed) && IsWindow(Some(window)).as_bool() {
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
                let _ = drawing.draw(turn, &clock, friend());
                turn += 1;
                let due = began + Duration::from_secs_f64(f64::from(turn) / f64::from(look.fps));
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
            }
            let _ = DestroyWindow(window);
            timeEndPeriod(1);
        });
        Scene { window: opened.recv().unwrap(), stop, thread: Some(thread) }
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.thread.take().map(JoinHandle::join);
    }
}

unsafe extern "system" fn proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Makes the window without taking the keyboard from whatever has it.
unsafe fn make(look: Look) -> Result<HWND> {
    unsafe {
        let class = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("OmoioCoopScene"), ..Default::default() };
        RegisterClassW(&class);
        let style = if look.framed { WS_OVERLAPPEDWINDOW } else { WS_POPUP };
        let above = WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        let mut whole = RECT { left: 0, top: 0, right: look.size.0, bottom: look.size.1 };
        AdjustWindowRectExForDpi(&mut whole, style, false, above, GetDpiForSystem())?;
        let (width, height) = (whole.right - whole.left, whole.bottom - whole.top);
        let title = w!("Omoio test picture");
        let window = CreateWindowExW(above, w!("OmoioCoopScene"), title, style, look.at.0, look.at.1, width, height, None, None, None, None)?;
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        Ok(window)
    }
}

struct Drawing {
    window: HWND,
    context: ID3D11DeviceContext,
    chain: IDXGISwapChain1,
    size: (u32, u32),
    /// The picture that scrolls, and the grain that changes each time.
    wide: ID3D11Texture2D,
    grain: u32,
}

impl Drawing {
    unsafe fn new(window: HWND) -> Result<Drawing> {
        unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
            let (device, context) = (device.unwrap(), context.unwrap());
            let factory: IDXGIFactory2 = device.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            let about = DXGI_SWAP_CHAIN_DESC1 {
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                ..Default::default()
            };
            let chain = factory.CreateSwapChainForHwnd(&device, window, &about, None, None)?;
            let made = chain.GetDesc1()?;

            let mut random = 12_345u32;
            let mut pixels = vec![0u8; WIDE * HIGH * 4];
            for (at, pixel) in pixels.chunks_exact_mut(4).enumerate() {
                let (x, y) = (at % WIDE, at / WIDE);
                random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let light = 40 + (x / 40 + y / 40) % 2 * 50 + (x * 7 / 13 + y) % 90 + (random >> 29) as usize;
                pixel.copy_from_slice(&[light as u8, (light * 7 / 8) as u8, (light * (20 + y / 40 % 5) / 32) as u8, 255]);
            }
            let about = D3D11_TEXTURE2D_DESC {
                Width: WIDE as u32,
                Height: HIGH as u32,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                ..Default::default()
            };
            let first = D3D11_SUBRESOURCE_DATA { pSysMem: pixels.as_ptr().cast(), SysMemPitch: WIDE as u32 * 4, SysMemSlicePitch: 0 };
            let mut wide = None;
            device.CreateTexture2D(&about, Some(&first), Some(&mut wide))?;
            Ok(Drawing { window, context, chain, size: (made.Width, made.Height), wide: wide.unwrap(), grain: 1 })
        }
    }

    unsafe fn draw(&mut self, turn: u32, clock: &impl Fn() -> u32, friend: Option<Friend>) -> Result<()> {
        unsafe {
            let mut client = RECT::default();
            GetClientRect(self.window, &mut client)?;
            let size = (client.right as u32, client.bottom as u32);
            if size.0 < 1024 || size.1 < 128 {
                return Ok(()); // minimised, or too small for what is on it
            }
            if size != self.size {
                self.chain.ResizeBuffers(0, 0, 0, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
                self.size = size;
            }
            let back: ID3D11Texture2D = self.chain.GetBuffer(0)?;
            let half = size.1 / 2;
            // Two halves at two speeds, and a square that is new each time.
            for (top, speed) in [(0, 6), (half, 11)] {
                let left = turn * speed % (WIDE as u32 - size.0);
                let from = D3D11_BOX { left, top, front: 0, right: left + size.0, bottom: if top == 0 { half } else { size.1 }, back: 1 };
                self.context.CopySubresourceRegion(&back, 0, 0, top, 0, &self.wide, 0, Some(&from));
            }
            let mut noise = vec![255u8; 256 * 144 * 4];
            for pixel in noise.chunks_exact_mut(4) {
                self.grain = self.grain.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let light = 60 + (self.grain >> 25) as u8;
                pixel[..3].copy_from_slice(&[light, light, light]);
            }
            self.put(&back, (320, half - 72), (256, 144), &noise);

            for (at, [red, green, blue]) in PATCHES.iter().enumerate() {
                self.fill(&back, ((PATCHES_AT.0 + at * PATCH) as u32, PATCHES_AT.1 as u32), (PATCH as u32, PATCH as u32), [*red, *green, *blue]);
            }
            if let Some(friend) = friend {
                let moved = |at: usize, rest: i32, goes: i32, way: i32| (rest + way * (i32::from(friend.stick[at]) - 128) * goes / 128) as u32;
                // A stick's second number grows upwards.
                let (x, y) = (moved(0, FRIEND_AT.0, FRIEND_GOES.0, 1), moved(1, FRIEND_AT.1, FRIEND_GOES.1, -1));
                if y + FRIEND <= size.1 {
                    self.fill(&back, (x, y), (FRIEND, FRIEND), if friend.buttons == 0 { FRIEND_IS } else { [255; 3] });
                }
                self.fill(&back, (HELD_AT.0 as u32, HELD_AT.1 as u32), (PATCH as u32, PATCH as u32), if friend.buttons == 0 { [0; 3] } else { [255; 3] });
                self.fill(&back, FLASH_AT, FLASH, if friend.beeps { [255; 3] } else { [40; 3] });
            }
            // Last, so it is as late as can be.
            let mut bits = vec![0u8; 32 * BIT * BIT * 4];
            let now = clock();
            for (at, pixel) in bits.chunks_exact_mut(4).enumerate() {
                pixel.fill(if now >> (at / BIT % 32) & 1 == 1 { 255 } else { 0 });
            }
            self.put(&back, (0, 0), (32 * BIT as u32, BIT as u32), &bits);
            self.chain.Present(0, DXGI_PRESENT(0)).ok()
        }
    }

    unsafe fn fill(&self, back: &ID3D11Texture2D, at: (u32, u32), size: (u32, u32), [red, green, blue]: [u8; 3]) {
        unsafe { self.put(back, at, size, &[blue, green, red, 255].repeat((size.0 * size.1) as usize)) };
    }

    unsafe fn put(&self, back: &ID3D11Texture2D, at: (u32, u32), size: (u32, u32), pixels: &[u8]) {
        let to = D3D11_BOX { left: at.0, top: at.1, front: 0, right: at.0 + size.0, bottom: at.1 + size.1, back: 1 };
        unsafe { self.context.UpdateSubresource(back, 0, Some(&to), pixels.as_ptr().cast(), size.0 * 4, 0) };
    }
}
