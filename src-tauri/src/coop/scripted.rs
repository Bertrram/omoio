//! A friend who isn't there: the seat, the pads and the start of the game are
//! the real ones, and what the friend presses is read from a file, with no
//! network, no code and no picture. For trying in a real emulator whether a
//! game takes a friend at all, before anyone has to join. Only in a debug
//! build, and only when asked for:
//!
//! - `OMOIO_FRIEND_SCRIPT` names the file. It is played from the top when the
//!   game starts and again each time it changes, so it can be written to
//!   while the game runs. What is played is in Omoio's log.
//! - `OMOIO_FRIEND_WAY` is `two`, as without it, or `turns`.
//!
//! One step on a line, or several with `;` between them:
//!
//! | | |
//! |---|---|
//! | `A`, `BACK+START`, `RT 1500` | pressed for 200 ms, or for so many |
//! | `stick 0 1 800`, `rstick -1 0 800` | a stick, right and up from -1 to 1, for so many ms |
//! | `stick 0 1 800 RT+A` | the same with buttons held, and no rest after it, as in a race |
//! | `wait 1000` | nothing held |
//! | `silent 2000` | nothing is heard from the friend, as when the line is cut |
//! | `turn friend`, `turn host` | who has the controller, when it is passed |
//! | `again 20` | everything above it, 20 times in all |
//!
//! What only a session does isn't there: the card, the strip, and the
//! controller coming back by itself from a friend who fell silent.
//!
//! In an Omoio that joins a friend, the same file is that player's own pad,
//! whatever window is in front. Two of them on one PC can then play a whole
//! session: only one window has the front, and some emulators need it.

use super::{hold, Coop, Seated, Sitting};
use crate::core::coop::pad;
use crate::core::coop::turns::{Turn, Way};
use crate::core::library::Game;
use crate::core::pad_state::PadState;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// As the friend's page sends its pad while nothing changes (link.ts).
const EVERY: Duration = Duration::from_millis(8);
const LOOK_EVERY: Duration = Duration::from_millis(250);

const PRESS: u64 = 200;
const BETWEEN: u64 = 150;
const MOST: usize = 10_000;

/// By the letters on an Xbox pad, in the order of `PadState::buttons`.
const BUTTONS: [&str; 16] =
    ["BACK", "LS", "RS", "START", "UP", "RIGHT", "DOWN", "LEFT", "LT", "RT", "LB", "RB", "Y", "B", "A", "X"];

#[derive(Clone, Debug, PartialEq)]
enum Step {
    Hold(PadState, u64),
    Silent(u64),
    Turn(Turn),
}

fn read(script: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    for line in script.split(['\n', ';']).map(str::trim).filter(|line| !line.is_empty()) {
        read_line(line, &mut steps).ok_or_else(|| format!("{line:?} is no step"))?;
        if steps.len() > MOST {
            return Err(format!("more than {MOST} steps"));
        }
    }
    Ok(steps)
}

fn read_line(line: &str, steps: &mut Vec<Step>) -> Option<()> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let ms = |text: &str| text.parse::<u64>().ok();
    match words.as_slice() {
        ["wait", time] => steps.push(Step::Hold(PadState::rest(), ms(time)?)),
        ["silent", time] => steps.push(Step::Silent(ms(time)?)),
        ["turn", "friend"] => steps.push(Step::Turn(Turn::Friend)),
        ["turn", "host"] => steps.push(Step::Turn(Turn::Host)),
        ["again", times] => {
            let (all, times) = (steps.clone(), times.parse::<usize>().ok()?);
            if all.len().saturating_mul(times) > MOST {
                return None;
            }
            for _ in 1..times {
                steps.extend_from_slice(&all);
            }
        }
        [stick @ ("stick" | "rstick"), across, up, time, held @ ..] if held.len() <= 1 => {
            let pushed = |text: &str| {
                let way: f32 = text.parse().ok()?;
                (-1.0..=1.0).contains(&way).then_some((128.0 + way * 127.0).round() as u8)
            };
            let (across, up) = (pushed(across)?, pushed(up)?);
            let sticks = if *stick == "stick" { [across, up, 128, 128] } else { [128, 128, across, up] };
            let buttons = held.first().map_or(Some(PadState::rest()), |names| pressed(names))?;
            steps.push(Step::Hold(PadState { sticks, ..buttons }, ms(time)?));
            if held.is_empty() {
                steps.push(Step::Hold(PadState::rest(), BETWEEN));
            }
        }
        [names, time @ ..] if time.len() <= 1 => {
            steps.push(Step::Hold(pressed(names)?, time.first().map_or(Some(PRESS), |time| ms(time))?));
            steps.push(Step::Hold(PadState::rest(), BETWEEN));
        }
        _ => return None,
    }
    Some(())
}

/// A pad with these buttons held, named as in `BACK+START`.
fn pressed(names: &str) -> Option<PadState> {
    let mut buttons = 0;
    for name in names.split('+') {
        buttons |= 1 << BUTTONS.iter().position(|button| *button == name)?;
    }
    let full = |name| if names.split('+').any(|held| held == name) { 255 } else { 0 };
    Some(PadState { buttons, triggers: [full("LT"), full("RT")], ..PadState::rest() })
}

/// The steps as they are played.
#[derive(Default)]
struct Script {
    left: VecDeque<Step>,
    until: Option<Instant>,
}

impl Script {
    fn new(steps: Vec<Step>) -> Script {
        Script { left: steps.into(), until: None }
    }

    /// The friend's pad at `now`, or nothing while they are silent. Whose
    /// turn it becomes goes to `pass`, and each step as it begins to `begins`.
    fn play(&mut self, now: Instant, mut pass: impl FnMut(Turn), mut begins: impl FnMut(&Step)) -> Option<PadState> {
        loop {
            if self.until.is_some_and(|until| now >= until) {
                self.left.pop_front();
                self.until = None;
            }
            let Some(step) = self.left.front() else { return Some(PadState::rest()) };
            if self.until.is_none() {
                begins(step);
            }
            let (state, ms) = match step {
                Step::Turn(to) => {
                    pass(*to);
                    self.left.pop_front();
                    continue;
                }
                Step::Hold(state, ms) => (Some(*state), *ms),
                Step::Silent(ms) => (None, *ms),
            };
            self.until.get_or_insert(now + Duration::from_millis(ms));
            return state;
        }
    }
}

fn file() -> Option<PathBuf> {
    std::env::var_os("OMOIO_FRIEND_SCRIPT").map(PathBuf::from)
}

fn way() -> Result<Way, String> {
    match std::env::var("OMOIO_FRIEND_WAY").as_deref() {
        Err(_) | Ok("two") => Ok(Way::Two),
        Ok("turns") => Ok(Way::Turns),
        Ok(other) => Err(format!("OMOIO_FRIEND_WAY is two or turns, not {other}.")),
    }
}

/// Gives the made-up friend a place in the game about to start, when one is
/// asked for. The game's emulator is asked first, as before a real invite.
pub(super) fn sit(app: &AppHandle, game: &Game) -> Result<(), String> {
    let Some(file) = file() else { return Ok(()) };
    let way = way()?;
    let backend = crate::backends::for_console(game.console).ok_or("No emulator runs this game.")?;
    let seat = backend.takes_a_friend(app, game, way)?;
    say(&format!("in {}, {way:?}. {}", game.title, seat.plays_with));
    let place = Sitting { way, pad: Arc::default(), turns: Arc::default() };
    hold(&app.state::<Coop>().on).seat = Some(Seated::new(&game.title_id, place.clone()));
    let app = app.clone();
    std::thread::spawn(move || play(&app, file, &place));
    Ok(())
}

/// The file, played from the top each time what is in it changes.
pub(super) struct Played {
    file: PathBuf,
    text: String,
    script: Script,
    looked: Option<Instant>,
}

impl Played {
    fn new(file: PathBuf) -> Played {
        Played { file, text: String::new(), script: Script::default(), looked: None }
    }

    /// For the player who joins, when a file is their pad.
    pub fn as_own_pad() -> Option<Played> {
        file().map(Played::new)
    }

    /// The pad now, or nothing while the script is silent.
    pub fn pad(&mut self, now: Instant, pass: impl FnMut(Turn)) -> Option<PadState> {
        if self.looked.is_none_or(|looked| now.saturating_duration_since(looked) >= LOOK_EVERY) {
            self.looked = Some(now);
            // One that is being written is read at the next look.
            let new = std::fs::read_to_string(&self.file).unwrap_or_else(|_| self.text.clone());
            if new != self.text {
                self.text = new;
                self.script = Script::new(read(&self.text).unwrap_or_else(|why| {
                    say(&format!("doesn't understand the script: {why}"));
                    Vec::new()
                }));
            }
        }
        self.script.play(now, pass, |step| say(&format!("{step:?}")))
    }
}

/// Until the game has ended and the place in it with it.
fn play(app: &AppHandle, file: PathBuf, place: &Sitting) {
    let mut script = Played::new(file);
    let mut number = 0u32;
    while hold(&app.state::<Coop>().on).seat.as_ref().is_some_and(|seat| Arc::ptr_eq(&seat.place.pad, &place.pad)) {
        let now = Instant::now();
        let state = script.pad(now, |to| hold(&place.turns).pass(to));
        if let Some(state) = state {
            number = number.wrapping_add(1);
            place.pad.hear(&pad::write(&state, false, number), now);
        }
        std::thread::sleep(EVERY);
    }
    say("gone with the game");
}

fn say(what: &str) {
    crate::omoio_log::line(&format!("the made-up friend: {what}"));
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::core::coop::pad::FriendPad;

    const REST: PadState = PadState { buttons: 0, sticks: [128; 4], triggers: [0; 2], accel: crate::core::tilt::LEVEL, gyro: [0.0; 3] };

    #[test]
    fn a_script_is_read_a_step_at_a_time() {
        let steps = read("A\n stick 0 1 800; BACK+RT 50\nsilent 9;turn friend\n\n").unwrap();
        assert_eq!(steps[0], Step::Hold(PadState { buttons: 1 << 14, ..REST }, 200));
        assert_eq!(steps[2], Step::Hold(PadState { sticks: [128, 255, 128, 128], ..REST }, 800));
        assert_eq!(steps[4], Step::Hold(PadState { buttons: 1 | 1 << 9, triggers: [0, 255], ..REST }, 50));
        assert_eq!(steps[6..], [Step::Silent(9), Step::Turn(Turn::Friend)]);
        let driven = PadState { buttons: 1 << 9 | 1 << 14, sticks: [255, 128, 128, 128], triggers: [0, 255], ..REST };
        assert_eq!(read("stick 1 0 700 RT+A").unwrap(), [Step::Hold(driven, 700)]);
        assert_eq!(read("turn friend; turn host; again 20").unwrap().len(), 40);
        for wrong in ["GUIDE", "a", "stick 0 2 5", "stick 0 1", "stick 0 1 5 GUIDE", "turn", "wait", "A B", "A; again 99999", "A 1 2"] {
            assert!(read(wrong).is_err(), "{wrong}");
        }
        assert!(read("").unwrap().is_empty());
    }

    /// From the file to what the game sees, by the clock.
    #[test]
    fn the_script_reaches_the_game_through_the_friends_own_pad() {
        let mut script = Script::new(read("B 100; silent 400; turn friend; X 100").unwrap());
        let (friend, began) = (FriendPad::default(), Instant::now());
        let (mut turned, mut seen) = (None, Vec::new());
        for ms in (0..1_000).step_by(8) {
            let now = began + Duration::from_millis(ms);
            if let Some(state) = script.play(now, |to| turned = Some((to, ms)), |_| {}) {
                assert!(friend.hear(&pad::write(&state, false, ms as u32 + 1), now));
            }
            let buttons = friend.state(now).buttons;
            if seen.last().is_none_or(|&(_, last)| last != buttons) {
                seen.push((ms, buttons));
            }
        }
        let held: Vec<u16> = seen.iter().map(|&(_, buttons)| buttons).collect();
        assert_eq!(held, [1 << 13, 0, 1 << 15, 0], "{seen:?}");
        let (to, at) = turned.unwrap();
        assert_eq!(to, Turn::Friend);
        assert!((650..700).contains(&at), "{at}");
    }
}
