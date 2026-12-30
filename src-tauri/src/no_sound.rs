//! "No sound?": whether Windows lets a game be heard, for the game's page and
//! for the log.
//!
//! Windows keeps a volume and a mute for each program besides its own, and
//! remembers them for the next time the program runs (Microsoft Learn,
//! ISimpleAudioVolume and "Audio Sessions", read 30 December 2026). An
//! emulator turned down there once stays silent in every game after, and
//! neither its settings nor its log say so. A player wrote "I dont have sound
//! in the games" (Discord, kamin_1337, 29 December 2026), and the logs of the
//! day had nothing that could answer it.
//!
//! Looked at while a game runs, as Windows lists only programs with sound
//! open. The last look is kept until Omoio closes, since the page is behind
//! the game while it runs. Only a press changes anything: someone may have
//! turned the emulator down on purpose.

use crate::commands::{game_and_emulator, off_the_window};
use crate::session::Session;
use crate::slow::{Row, Slow};
use std::sync::{Mutex, PoisonError};
use tauri::{AppHandle, Manager};
use windows::core::Interface;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    eConsole, eRender, AudioSessionStateActive, AudioSessionStateExpired, AudioSessionStateInactive, IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume,
    MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED};

const TURN_UP: &str = "turn-up";

#[derive(Debug, Clone, Copy, PartialEq)]
struct Level {
    muted: bool,
    percent: u8,
}

impl Level {
    fn new(muted: bool, volume: f32) -> Self {
        Level { muted, percent: (volume.clamp(0.0, 1.0) * 100.0).round() as u8 }
    }

    /// Too low to be told from no sound. Where the line goes is Omoio's own
    /// judgement.
    fn is_silent(self) -> bool {
        self.muted || self.percent <= 5
    }

    fn words(self) -> String {
        if self.muted {
            "Muted".to_string()
        } else {
            format!("{} percent", self.percent)
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Sound {
    /// The device Windows plays on. `None` where there is none.
    windows: Option<Level>,
    /// The emulator in Windows' volume mixer, on whichever device it plays.
    /// `None` while it has no sound open.
    emulator: Option<Level>,
    /// Whether anything but silence came from the emulator.
    gave: bool,
}

/// Every sound device Windows has. Starts COM on this thread.
pub fn devices() -> Option<IMMDeviceEnumerator> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()
    }
}

fn windows_own(all: &IMMDeviceEnumerator) -> Option<Level> {
    unsafe {
        let device = all.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let volume = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()?;
        Some(Level::new(volume.GetMute().ok()?.as_bool(), volume.GetMasterVolumeLevelScalar().ok()?))
    }
}

/// What Windows calls a device, to tell whether two are one.
fn name_of(device: &IMMDevice) -> Option<String> {
    unsafe {
        let name = device.GetId().ok()?;
        let read = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const _));
        read
    }
}

/// The emulator on one device.
struct Open {
    level: Level,
    /// Sound goes through it now. Windows keeps the one on speakers the
    /// emulator has left too, with a mute of its own.
    active: bool,
    on_default: bool,
}

/// The one that counts: the one in use, or while none is, the one on the
/// device Windows plays on. Of two alike, the one that can be heard.
fn in_use(open: &[Open]) -> Option<Level> {
    open.iter().max_by_key(|one| (one.active, !one.active && one.on_default, !one.level.is_silent())).map(|one| one.level)
}

/// What the emulator has open on every device, and with `turn_up` each turned
/// all the way up first.
fn listen(all: &IMMDeviceEnumerator, pid: u32, turn_up: bool) -> Sound {
    let mut sound = Sound { windows: windows_own(all), ..Sound::default() };
    let mut found = Vec::new();
    let default = unsafe { all.GetDefaultAudioEndpoint(eRender, eConsole) }.ok().and_then(|device| name_of(&device));
    let mut on_each = || -> windows::core::Result<()> {
        unsafe {
            let devices = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for at in 0..devices.GetCount()? {
                // One device that won't answer doesn't hide the others.
                let device = devices.Item(at)?;
                let on_default = default.is_some() && name_of(&device) == default;
                let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                    continue;
                };
                let open = manager.GetSessionEnumerator()?;
                for nth in 0..open.GetCount()? {
                    let one = open.GetSession(nth)?;
                    if one.cast::<IAudioSessionControl2>()?.GetProcessId().ok() != Some(pid) {
                        continue;
                    }
                    let state = one.GetState().unwrap_or(AudioSessionStateInactive);
                    if state == AudioSessionStateExpired {
                        continue;
                    }
                    let volume = one.cast::<ISimpleAudioVolume>()?;
                    if turn_up {
                        volume.SetMute(false, std::ptr::null())?;
                        volume.SetMasterVolume(1.0, std::ptr::null())?;
                    }
                    let level = Level::new(volume.GetMute()?.as_bool(), volume.GetMasterVolume()?);
                    found.push(Open { level, active: state == AudioSessionStateActive, on_default });
                    let peak = one.cast::<IAudioMeterInformation>().and_then(|meter| meter.GetPeakValue());
                    sound.gave |= peak.is_ok_and(|peak| peak > 0.0);
                }
            }
            Ok(())
        }
    };
    // What was found before something failed still counts.
    let _ = on_each();
    sound.emulator = in_use(&found);
    sound
}

/// The last game looked at, by its title id.
static LAST: Mutex<Option<(String, Sound)>> = Mutex::new(None);

/// The game whose emulator is to be turned up once it has sound open.
static WANTED_UP: Mutex<Option<String>> = Mutex::new(None);

fn held<T>(what: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Looks at one game's sound for as long as it runs, asked every two seconds.
pub struct Watch {
    title_id: String,
    emulator: &'static str,
    rounds: u32,
    gave: bool,
    /// Whether the look before this one found nothing open.
    missed: bool,
    noted: Option<Sound>,
}

/// Every fifth round is ten seconds.
const EVERY: u32 = 5;

impl Watch {
    pub fn new(title_id: String, emulator: &'static str) -> Self {
        Watch { title_id, emulator, rounds: 0, gave: false, missed: false, noted: None }
    }

    /// What to write down, when it isn't as it was.
    pub fn look(&mut self, all: &IMMDeviceEnumerator, pid: u32) -> Option<String> {
        self.rounds += 1;
        if self.rounds % EVERY != 0 {
            return None;
        }
        let turn_up = held(&WANTED_UP).as_ref() == Some(&self.title_id);
        let sound = listen(all, pid, turn_up);
        if turn_up && sound.emulator.is_some() {
            *held(&WANTED_UP) = None;
        }
        let kept = self.take_in(sound)?;
        *held(&LAST) = Some((self.title_id.clone(), kept.clone()));
        if self.noted.as_ref() == Some(&kept) {
            return None;
        }
        self.noted = Some(kept.clone());
        Some(noted(self.emulator, &kept))
    }

    /// The sound with what was heard earlier in this game. An emulator has
    /// none open for a moment as it starts and as it closes, so that counts
    /// only when it was so the time before too.
    fn take_in(&mut self, sound: Sound) -> Option<Sound> {
        self.gave |= sound.gave;
        let missed = std::mem::replace(&mut self.missed, sound.emulator.is_none());
        (sound.emulator.is_some() || missed).then_some(Sound { gave: self.gave, ..sound })
    }
}

fn noted(emulator: &str, sound: &Sound) -> String {
    let windows = sound.windows.map_or("no sound device".to_string(), |level| level.words().to_lowercase());
    let own = sound.emulator.map_or("has no sound open".to_string(), |level| format!("is {} in its mixer", level.words().to_lowercase()));
    let gave = if sound.gave { "has given sound" } else { "has given only silence so far" };
    format!("Windows' volume: {windows}. {emulator} {own}, and {gave}")
}

/// The rows, from Windows' own volume as it is now and the last look at this
/// game, if there was one.
fn rows(emulator: &str, windows: Option<Level>, last: Option<&Sound>) -> Vec<Row> {
    let row = |id: &str, name: String, now: String, text: String| Row { id: id.to_string(), name, now, text, ..Row::default() };
    let all = match windows {
        None => row(
            "windows",
            "Windows' own volume".to_string(),
            "No sound device".to_string(),
            "Windows has nothing to play sound on. Connect speakers, headphones or a screen with sound.".to_string(),
        ),
        Some(level) => row(
            "windows",
            "Windows' own volume".to_string(),
            level.words(),
            if level.is_silent() {
                "Turn it up with the speaker by the clock in Windows.".to_string()
            } else {
                "The speaker by the clock in Windows also shows which speakers or headphones are in use.".to_string()
            },
        ),
    };
    let name = format!("{emulator} in Windows' volume mixer");
    let own = match last {
        None => row(
            TURN_UP,
            name,
            String::new(),
            "Windows keeps a volume for each program. Play this game for a minute, then look here again.".to_string(),
        ),
        Some(Sound { emulator: Some(level), .. }) if level.is_silent() => Row {
            button: "Turn it up".to_string(),
            ..row(
                TURN_UP,
                name,
                level.words(),
                format!("Windows keeps a volume for each program, and remembers it. This one keeps {emulator} from being heard."),
            )
        },
        Some(Sound { emulator: Some(level), gave: true, .. }) => row(
            TURN_UP,
            name,
            level.words(),
            "Windows got sound from the game the last time you played. If you heard nothing, it may have gone to other speakers or headphones.".to_string(),
        ),
        Some(Sound { emulator: Some(level), .. }) => {
            row(TURN_UP, name, level.words(), format!("{emulator} gave only silence the last time you played."))
        }
        Some(_) => row(TURN_UP, name, String::new(), format!("{emulator} had no sound open the last time you played.")),
    };
    let changed = row(
        "others",
        "Other speakers or headphones".to_string(),
        String::new(),
        "A game can lose its sound when you plug in headphones or switch on a TV while it runs. Stop the game and start it again.".to_string(),
    );
    vec![all, own, changed]
}

fn answer(app: &AppHandle, title_id: &str, turn_up: bool) -> Result<Slow, String> {
    let (backend, _) = game_and_emulator(app, title_id)?;
    let emulator = backend.name();
    let all = devices().ok_or("Windows didn't say how its sound is set. Try again in a moment.")?;
    let session = app.state::<Session>();
    let pid = session.playing().filter(|playing| playing.title_id == title_id).and_then(|_| session.pid());
    let mut said = String::new();
    if turn_up {
        let sound = pid.map(|pid| listen(&all, pid, true)).filter(|sound| sound.emulator.is_some());
        said = match sound {
            Some(sound) => {
                *held(&LAST) = Some((title_id.to_string(), sound));
                format!("{emulator} is turned up.")
            }
            None => {
                *held(&WANTED_UP) = Some(title_id.to_string());
                format!("{emulator} is turned up the next time you play this game. Keep Omoio open until then.")
            }
        };
    }
    let last = held(&LAST).clone().filter(|(of, _)| of == title_id).map(|(_, sound)| sound);
    Ok(Slow {
        about: String::new(),
        rows: rows(emulator, windows_own(&all), last.as_ref()),
        note: "If none of this helps, save a report under Logs in Omoio's settings on the desktop, and share it on Omoio's Discord."
            .to_string(),
        said,
    })
}

#[tauri::command]
pub async fn sound_steps(app: AppHandle, title_id: String) -> Result<Slow, String> {
    off_the_window(move || answer(&app, &title_id, false)).await?
}

/// Only one row has a button, so `id` says which for the page's sake alone.
#[tauri::command]
pub async fn sound_change(app: AppHandle, title_id: String, id: String) -> Result<Slow, String> {
    off_the_window(move || answer(&app, &title_id, id == TURN_UP)).await?
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOUD: Level = Level { muted: false, percent: 100 };
    const MUTED: Level = Level { muted: true, percent: 100 };

    fn sound(emulator: Option<Level>, gave: bool) -> Sound {
        Sound { windows: Some(LOUD), emulator, gave }
    }

    #[test]
    fn only_an_emulator_windows_keeps_silent_can_be_turned_up() {
        let button = |last: Option<Sound>| rows("Dolphin", Some(LOUD), last.as_ref())[1].button.clone();
        assert_eq!(button(Some(sound(Some(MUTED), false))), "Turn it up");
        assert_eq!(button(Some(sound(Some(Level::new(false, 0.01)), true))), "Turn it up");
        for other in [None, Some(sound(Some(LOUD), true)), Some(sound(Some(LOUD), false)), Some(sound(None, false))] {
            assert_eq!(button(other), "");
        }
    }

    #[test]
    fn speakers_the_emulator_has_left_say_nothing_of_the_ones_in_use() {
        let open = |level, active, on_default| Open { level, active, on_default };
        assert_eq!(in_use(&[]), None);
        assert_eq!(in_use(&[open(LOUD, false, false), open(MUTED, true, true)]), Some(MUTED));
        assert_eq!(in_use(&[open(MUTED, true, false), open(LOUD, false, true)]), Some(MUTED));
        assert_eq!(in_use(&[open(LOUD, true, false), open(MUTED, true, true)]), Some(LOUD), "one of two in use is heard");
        assert_eq!(in_use(&[open(LOUD, false, false), open(MUTED, false, true)]), Some(MUTED), "paused");
        assert_eq!(in_use(&[open(MUTED, false, true), open(LOUD, false, true)]), Some(LOUD));
    }

    /// Big Picture finds its place again by them.
    #[test]
    fn every_row_has_an_id_of_its_own() {
        for last in [None, Some(sound(Some(MUTED), false)), Some(sound(Some(LOUD), true)), Some(sound(Some(LOUD), false)), Some(sound(None, false))] {
            for windows in [None, Some(LOUD)] {
                let ids: Vec<String> = rows("Dolphin", windows, last.as_ref()).into_iter().map(|row| row.id).collect();
                assert_eq!(ids, ["windows", TURN_UP, "others"]);
            }
        }
    }

    #[test]
    fn windows_own_volume_is_told_with_no_game_played() {
        let now = |windows| rows("Cemu", windows, None)[0].now.clone();
        assert_eq!(now(None), "No sound device");
        assert_eq!(now(Some(MUTED)), "Muted");
        assert_eq!(now(Some(Level::new(false, 0.424))), "42 percent");
    }

    #[test]
    fn a_moment_without_sound_is_not_taken_for_none() {
        let mut watch = Watch::new("SSPP52".to_string(), "Dolphin");
        assert_eq!(watch.take_in(sound(None, false)), None, "still starting");
        assert_eq!(watch.take_in(sound(Some(LOUD), true)), Some(sound(Some(LOUD), true)));
        assert_eq!(watch.take_in(sound(Some(LOUD), false)), Some(sound(Some(LOUD), true)), "it did give sound");
        assert_eq!(watch.take_in(sound(None, false)), None, "closing");
        assert_eq!(watch.take_in(sound(None, false)), Some(sound(None, true)), "gone for good");
    }

    #[test]
    fn the_log_says_who_was_silent() {
        assert_eq!(
            noted("Dolphin", &sound(Some(MUTED), false)),
            "Windows' volume: 100 percent. Dolphin is muted in its mixer, and has given only silence so far"
        );
        assert_eq!(
            noted("Dolphin", &Sound::default()),
            "Windows' volume: no sound device. Dolphin has no sound open, and has given only silence so far"
        );
    }
}
