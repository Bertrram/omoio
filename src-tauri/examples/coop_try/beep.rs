//! The sound of the test picture: a beep at the start of every second of the
//! clock, while the picture flashes, or more often where asked. Whoever hears it can tell how late it is,
//! and an eye and an ear can tell whether the two belong together.

use std::time::Duration;
use windows::core::Result;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::*;

const RATE: u32 = 48_000;
const HERTZ: f32 = 880.0;
/// How long one is at most, in frames, and how much of it the start and the end
/// take.
const LONG: u32 = 4_800;
const IN: f32 = 48.0;
const OUT: f32 = 960.0;

/// Beeps every `every_us` by `now_us` on a thread of its own for as long as the process runs.
/// Without a sound device it waits for one.
pub fn start(volume: f32, every_us: u64, now_us: fn() -> u64) {
    std::thread::spawn(move || loop {
        let _ = unsafe { play(volume, every_us, now_us) };
        std::thread::sleep(Duration::from_secs(1));
    });
}

/// Ends only when the device is gone.
unsafe fn play(volume: f32, every_us: u64, now_us: fn() -> u64) -> Result<()> {
    // The page needs 43 ms of silence between two to tell them apart.
    let long = LONG.min((every_us * u64::from(RATE) / 1_000_000 * 3 / 10) as u32);
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let client: IAudioClient = all.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)?;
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
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 400_000, 0, &format, None)?;
        let size = client.GetBufferSize()?;
        let fill: IAudioRenderClient = client.GetService()?;
        client.Start()?;
        let mut beep = None;
        loop {
            let waits = client.GetCurrentPadding()?;
            // When the first of these is heard.
            let first = now_us() + u64::from(waits) * 1_000_000 / u64::from(RATE);
            let into = fill.GetBuffer(size - waits)?.cast::<[f32; 2]>();
            for frame in 0..size - waits {
                // Counted from its start on, since `first` wavers a little.
                let since = (first + u64::from(frame) * 1_000_000 / u64::from(RATE)) % every_us;
                beep = match beep {
                    Some(at) if at + 1 < long => Some(at + 1),
                    None if since < 20_000 => Some(0),
                    _ => None,
                };
                let sound = beep.map_or(0.0, |at| {
                    let edge = (at as f32 / IN).min((long - at) as f32 / OUT).min(1.0);
                    (std::f32::consts::TAU * HERTZ * at as f32 / RATE as f32).sin() * edge * volume
                });
                into.add(frame as usize).write([sound; 2]);
            }
            fill.ReleaseBuffer(size - waits, 0)?;
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
