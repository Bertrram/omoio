//! The game modes' runs on this computer (core/runs.rs): where each is
//! kept, its own figures, what the menu asks for, and the timer that brings
//! someone new in Surprise.
//!
//! A run has figures of its own, new at level 1, in its own folder, so no
//! saved figure is touched by a run played with new ones. They never go
//! through the menu's own commands (`portal_load`, `portal_create`), which
//! note a figure by its file's name and would take a run's Eruptor for the
//! player's. What is out in a run is a line in run.json; its figure's file
//! stays as the game left it.

use crate::backends::EmulatorBackend;
use crate::commands::{game_and_emulator, make_aside, note_portal, running_emulator, take_off};
use crate::core::community::Check;
use crate::core::draws::{self, DailyRule};
use crate::core::figure_data;
use crate::core::figures::{self, half, Character, Element, Game, Half};
use crate::core::roster;
use crate::core::runs::{self, Action, Group, Member, Mode, Pickable, Picks, PlayedIn, Run, RunView, Setup, State};
use crate::own_portal;
use crate::portal_lock;
use crate::portal_menu;
use crate::session::Session;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

const DAY: u64 = 24 * 60 * 60 * 1000;

/// Around every read and write of the runs' files.
static FILES: Mutex<()> = Mutex::new(());

/// A run's figure Omoio put on, and the name its slot showed then. A slot
/// that shows another name has been changed since.
#[derive(Clone)]
struct Placed {
    slot: usize,
    id: u16,
    name: String,
}

static PLACED: Mutex<Vec<Placed>> = Mutex::new(Vec::new());

/// Held while the timer changes who is on the portal, so a menu opened in
/// the middle of it waits and then sees how it ended.
static SWAPPING: Mutex<()> = Mutex::new(());

fn hold<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64)
}

fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(portal_menu::data_dir(app)?.join("runs"))
}

/// A run's id becomes a folder name here, so only digits pass.
fn run_dir(runs: &Path, id: &str) -> Result<PathBuf, String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err(GONE.to_string());
    }
    Ok(runs.join(id))
}

const GONE: &str = "That game mode isn't there any more.";

/// A run's file, the one being written, and the one before it.
const FILE: &str = "run.json";
const NEW: &str = "run.json.new";
const OLD: &str = "run.json.old";

/// The run in `folder`, from the newest of its files that is whole, since a
/// power cut can spoil the last one written. `None` where there is no run,
/// and `Err` for one that can't be read. That one is left as it is and
/// nothing older is taken in its place: a newer Omoio may have written it.
fn in_folder(folder: &Path) -> Option<Result<Run, ()>> {
    let mut found = None;
    for name in [FILE, NEW, OLD] {
        let bytes = match std::fs::read(folder.join(name)) {
            Ok(bytes) => bytes,
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return Some(Err(())),
        };
        found = Some(Err(()));
        let Ok(whole) = serde_json::from_slice::<serde_json::Value>(&bytes) else { continue };
        let run = serde_json::from_value::<Run>(whole).ok();
        return Some(run.filter(|run| folder.file_name().is_some_and(|name| name == run.id.as_str())).ok_or(()));
    }
    found
}

/// Every run kept, the newest first, and how many more can't be read.
fn list(runs: &Path) -> (Vec<Run>, usize) {
    let folders = std::fs::read_dir(runs).into_iter().flatten().flatten();
    let (mut found, mut unread) = (Vec::new(), 0);
    for run in folders.filter_map(|entry| in_folder(&entry.path())) {
        match run {
            Ok(run) => found.push(run),
            Err(()) => unread += 1,
        }
    }
    found.sort_by_key(|run: &Run| std::cmp::Reverse(run.id.parse::<u64>().unwrap_or(0)));
    (found, unread)
}

fn all(runs: &Path) -> Vec<Run> {
    list(runs).0
}

/// Written whole and onto the disk beside the old one before it takes its
/// place, and the old one is kept, so a crash or a power cut costs no run.
fn save(runs: &Path, run: &Run) -> Result<(), String> {
    use std::io::Write;
    let dir = run_dir(runs, &run.id)?;
    let written = || -> std::io::Result<()> {
        std::fs::create_dir_all(&dir)?;
        let mut new = std::fs::File::create(dir.join(NEW))?;
        new.write_all(&serde_json::to_vec_pretty(run)?)?;
        new.sync_all()?;
        drop(new);
        // Fails for a run's first, which has nothing before it.
        let _ = std::fs::rename(dir.join(FILE), dir.join(OLD));
        std::fs::rename(dir.join(NEW), dir.join(FILE))
    };
    written().map_err(|_| "Couldn't save the game mode. Check that the drive has room.".to_string())
}

/// Reads a run, changes it and saves it, with nobody else in between.
fn change<T>(runs: &Path, id: &str, with: impl FnOnce(&mut Run) -> Result<T, String>) -> Result<T, String> {
    let _held = hold(&FILES);
    let mut run = all(runs).into_iter().find(|run| run.id == id).ok_or(GONE)?;
    let done = with(&mut run)?;
    save(runs, &run)?;
    Ok(done)
}

fn read(runs: &Path, id: &str) -> Result<Run, String> {
    let _held = hold(&FILES);
    all(runs).into_iter().find(|run| run.id == id).ok_or_else(|| GONE.to_string())
}

/// A run as the pages show it.
fn shown(run: &Run, all: &[Run]) -> RunView {
    let view = runs::view(run);
    // Only a day's first run that ended counts.
    let started = |run: &Run| run.id.parse::<u64>().unwrap_or(0);
    let practice = run.day.is_some()
        && all.iter().any(|other| other.day == run.day && started(other) < started(run) && runs::view(other).ended.is_some());
    RunView { practice, ..view }
}

/// The run on in the running game, the slots its figures are in, and every
/// other run.
#[derive(Serialize)]
pub struct Here {
    run: Option<RunView>,
    /// Slot, figure and the name the slot showed, a swapper's two halves
    /// both under its top's id.
    slots: Vec<(usize, u16, String)>,
    others: Vec<RunView>,
    /// How many runs there are whose file can't be read.
    unread: usize,
    /// Whether two play now, as far as Omoio can tell.
    two: bool,
}

/// Whether a friend plays along as player 2, or a second controller was given
/// to a player as the game started and is still here.
fn two_play(app: &AppHandle) -> bool {
    crate::coop::plays_along(app) || crate::pads::several_play()
}

fn playing(app: &AppHandle) -> Result<(crate::session::Playing, Game), String> {
    let playing = app.state::<Session>().playing().ok_or("Start a game first.")?;
    let game = figures::game_from_title(&playing.title).ok_or("Game modes don't work in this game.")?;
    Ok((playing, game))
}

fn here(app: &AppHandle) -> Result<Here, String> {
    let title_id = playing(app)?.0.title_id;
    let _held = hold(&FILES);
    let (all, unread) = list(&dir(app)?);
    let (on, others): (Vec<&Run>, Vec<&Run>) = all.iter().partition(|run| run.on_in.as_deref() == Some(&title_id));
    let run = on.first().map(|run| shown(run, &all));
    let slots = if run.is_some() { hold(&PLACED).iter().map(|one| (one.slot, one.id, one.name.clone())).collect() } else { Vec::new() };
    Ok(Here { run, slots, others: others.into_iter().map(|run| shown(run, &all)).collect(), unread, two: two_play(app) })
}

/// Runs work that reads files or waits on an emulator off the interface
/// thread.
async fn aside<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

/// The same, once a swap by the timer under way is over.
async fn after_a_swap<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    aside(move || {
        let _held = hold(&SWAPPING);
        work()
    })
    .await
}

/// What a game's page shows of its game modes.
#[derive(Serialize)]
pub struct Modes {
    offered: bool,
    /// The one the game starts in. One that has ended decides nothing more.
    on: Option<RunView>,
    /// With none on, the one left last in this game, to go back to.
    paused: Option<RunView>,
}

/// Which run the game `title_id` starts in, or else the one left last in it.
fn on_or_paused(runs: &Path, title_id: &str) -> (Option<Run>, Option<Run>) {
    let goes_on = |run: &Run| runs::view(run).ended.is_none();
    let all = all(runs);
    if let Some(on) = all.iter().find(|&run| run.on_in.as_deref() == Some(title_id) && goes_on(run)) {
        return (Some(on.clone()), None);
    }
    // Leaving one writes its file, so the newest file is the one left last.
    // When that one is over, an older one isn't brought up in its place.
    let left_at = |run: &Run| std::fs::metadata(runs.join(&run.id).join(FILE)).and_then(|file| file.modified()).ok();
    let here = all.into_iter().filter(|run| run.games.last().is_some_and(|played| played.title_id == title_id));
    (None, here.max_by_key(left_at).filter(goes_on))
}

#[tauri::command]
pub async fn game_modes(app: AppHandle, title_id: String) -> Result<Modes, String> {
    aside(move || {
        let (backend, game) = game_and_emulator(&app, &title_id)?;
        let offered = figures::offers_portal_menu(backend.features(), game.console, &game.title)
            && crate::core::toys::not_on_linux(game.console, &game.title_id, &game.title).is_none()
            && figures::has_game_modes(game.console, &game.title);
        // A mode needs the portal menu. One that is on waits, untouched,
        // until the game is on Omoio's portal again.
        if own_portal::runs_on_it(&app, &title_id).unwrap_or_else(|| own_portal::picked(&app, &title_id)) {
            return Ok(Modes { offered: false, on: None, paused: None });
        }
        let _held = hold(&FILES);
        let runs = dir(&app)?;
        let all = all(&runs);
        let (on, paused) = on_or_paused(&runs, &title_id);
        let shown = |run: Option<Run>| run.map(|run| shown(&run, &all));
        Ok(Modes { offered, on: shown(on), paused: shown(paused) })
    })
    .await
}

/// Leaves the run a game would start in, or goes back to the one left last,
/// from the game's page. While the game runs, the portal menu does it, since
/// the run's figures have to come off the portal.
#[tauri::command]
pub async fn set_mode_on(app: AppHandle, title_id: String, on: bool) -> Result<(), String> {
    after_a_swap(move || {
        if app.state::<Session>().playing().is_some_and(|playing| playing.title_id == title_id) {
            return Err("The game is running. Do this in the portal menu, under Game modes.".to_string());
        }
        // A mode picked before this doesn't open the menu after it.
        *hold(&ASKED) = None;
        let _held = hold(&FILES);
        switch(&dir(&app)?, &title_id, on)
    })
    .await
}

fn switch(runs: &Path, title_id: &str, on: bool) -> Result<(), String> {
    if !on {
        return pause_others(runs, title_id, "");
    }
    if let (_, Some(mut run)) = on_or_paused(runs, title_id) {
        // Back in the game it was left in, so nobody new joins it.
        let (game, pool) = run.games.last().map(|played| (played.clone(), played.game)).ok_or(GONE)?;
        runs::go_on_in(&mut run, game, pool, now());
        save(runs, &run)?;
        pause_others(runs, title_id, &run.id)?;
    }
    Ok(())
}

/// A mode picked on a game's page, to be opened once the game is up.
struct Asked {
    title_id: String,
    mode: Option<Mode>,
    /// Asked about leaving the run that is on.
    leave: bool,
    at: Instant,
    opened: bool,
}

static ASKED: Mutex<Option<Asked>> = Mutex::new(None);

/// How long a mode picked on a page waits for its game. The player may be
/// asked about pictures or a warning first, or turn away from both, and then
/// the menu mustn't open by itself another day.
const ASKED_FOR: Duration = Duration::from_secs(10 * 60);

/// Opens the menu at `mode`, or at the run that is on, when the game runs, and
/// with `leave` at the question about leaving that run.
/// `false` when it doesn't: the page starts it, and the menu opens by itself
/// once the game's window is up.
#[tauri::command]
pub async fn start_modes(app: AppHandle, title_id: String, mode: Option<Mode>, leave: bool) -> Result<bool, String> {
    aside(move || {
        let runs_now = app.state::<Session>().playing().is_some_and(|playing| playing.title_id == title_id);
        *hold(&ASKED) = Some(Asked { title_id, mode, leave, at: Instant::now(), opened: runs_now });
        if runs_now {
            portal_menu::open_by_button(&app)?;
        }
        Ok(runs_now)
    })
    .await
}

/// Whether a mode picked on the page of `title_id` waits for the menu.
pub fn asked_for(title_id: &str) -> bool {
    hold(&ASKED).as_ref().is_some_and(|asked| asked.title_id == title_id && !asked.opened && asked.at.elapsed() < ASKED_FOR)
}

/// The menu is opening for the mode that waited, and doesn't again.
pub fn opened_for() {
    if let Some(asked) = hold(&ASKED).as_mut() {
        asked.opened = true;
    }
}

/// What the menu was opened for. Told once.
#[derive(Serialize)]
pub struct Opening {
    mode: Option<Mode>,
    leave: bool,
}

#[tauri::command]
pub fn modes_opening(app: AppHandle) -> Option<Opening> {
    let playing = app.state::<Session>().playing()?;
    let asked = hold(&ASKED).take()?;
    (asked.title_id == playing.title_id && asked.at.elapsed() < ASKED_FOR).then_some(Opening { mode: asked.mode, leave: asked.leave })
}

/// The game whose Skylanders a new run in the running game can draw: its
/// own, but for Imaginators, whose Senseis go in only with the pack that
/// lets made figures through, and never on the PS3.
fn pool_game(app: &AppHandle, backend: &dyn EmulatorBackend, title: &str, game: Game) -> Game {
    pool_with(game, backend.made_figures(app, title).check)
}

fn pool_with(game: Game, check: Check) -> Game {
    if game == Game::Imaginators && !matches!(check, Check::None | Check::Passed) {
        return Game::SuperChargers;
    }
    game
}

/// The ids of the player's saved figures.
fn saved_ids(app: &AppHandle) -> Vec<u16> {
    portal_menu::list(app).into_iter().filter_map(|figure| figure.id).collect()
}

/// The day by UTC, the same for everyone, counted from 1 January 1970.
fn today(at: u64) -> u32 {
    (at / DAY) as u32
}

#[derive(Serialize)]
pub struct Daily {
    /// Which day it is, so a page left open over midnight can tell.
    day: u32,
    rule: DailyRule,
    /// When the next one comes.
    next_at: u64,
    /// Whether today's has been played to its end.
    tried: bool,
}

/// One group a run can be drawn from alone.
#[derive(Serialize)]
pub struct GroupFacts {
    group: Group,
    all: usize,
    saved: usize,
}

fn groups(game: Game, saved: &[u16]) -> Vec<GroupFacts> {
    draws::GROUPS
        .into_iter()
        .map(|group| GroupFacts { group, all: draws::pool(game, Some(group)).len(), saved: runs::drawable(saved, game, Some(group)) })
        .filter(|one| one.all > 0)
        .collect()
}

/// What can be set up in the running game.
#[derive(Serialize)]
pub struct Facts {
    game: Game,
    /// Imaginators without its Senseis, which need the Signature Patch, or
    /// with `never_senseis` don't work on this console at all.
    without_senseis: bool,
    never_senseis: bool,
    elements: &'static [Element],
    /// How many can be drawn from the player's saved figures.
    saved: usize,
    /// The groups the game has.
    groups: Vec<GroupFacts>,
    /// Everyone the player can pick for a team of their own.
    pickable: Vec<Pickable>,
    /// Whether Surprise can bring someone new by itself.
    timed: bool,
    /// `Here::two`.
    two: bool,
    daily: Daily,
}

#[tauri::command]
pub async fn modes_setup(app: AppHandle) -> Result<Facts, String> {
    aside(move || {
        let (backend, pid) = running_emulator(&app)?;
        let (playing, running) = playing(&app)?;
        let game = pool_game(&app, backend, &playing.title, running);
        let at = now();
        let day = today(at);
        let rule = draws::daily(day).1;
        let tried = {
            let _held = hold(&FILES);
            all(&dir(&app)?).iter().any(|run| run.day == Some(day) && runs::view(run).ended.is_some())
        };
        let saved = saved_ids(&app);
        Ok(Facts {
            game,
            without_senseis: game != running,
            never_senseis: figures::turns_away_made(playing.console, Some(running)),
            elements: draws::elements(game),
            saved: runs::drawable(&saved, game, None),
            groups: groups(game, &saved),
            pickable: runs::pickable(game, &saved),
            timed: backend.portal_is_quiet(pid),
            two: two_play(&app),
            daily: Daily {
                day,
                rule,
                next_at: (u64::from(day) + 1) * DAY,
                tried,
            },
        })
    })
    .await
}

#[tauri::command]
pub async fn run_here(app: AppHandle) -> Result<Here, String> {
    after_a_swap(move || here(&app)).await
}

/// Reads a friend's code, for a game that reads the Skylanders in it.
#[tauri::command]
pub async fn run_read_code(app: AppHandle, text: String) -> Result<Setup, String> {
    aside(move || {
        let setup = draws::read_code(&text).map_err(|bad| bad.words().to_string())?;
        let (backend, _) = running_emulator(&app)?;
        let (playing, game) = playing(&app)?;
        if setup.game > game {
            return Err(format!("This code needs {} or a later game.", setup.game.name()));
        }
        if setup.game > pool_game(&app, backend, &playing.title, game) {
            if figures::turns_away_made(playing.console, Some(game)) {
                return Err("This code can draw Senseis, and those made in an emulator don't work in the PS3 version.".to_string());
            }
            return Err("This code can draw Senseis, which need the Signature Patch. See Community packs.".to_string());
        }
        Ok(setup)
    })
    .await
}

/// Pauses every other run that is on in `title_id`: a game plays one.
fn pause_others(runs: &Path, title_id: &str, but: &str) -> Result<(), String> {
    for mut run in all(runs) {
        if run.id != but && run.on_in.as_deref() == Some(title_id) {
            runs::act(&mut run, Action::Pause, now())?;
            save(runs, &run)?;
        }
    }
    Ok(())
}

/// Starts a run with the `team` the player picked, or with one drawn when
/// that is empty.
#[tauri::command]
pub async fn run_start(app: AppHandle, setup: Setup, team: Vec<Member>, picks: Picks, own: bool, guests: bool) -> Result<Here, String> {
    after_a_swap(move || {
        let (playing, game) = playing(&app)?;
        let at = now();
        let daily = setup.mode == Mode::Daily;
        // The timer never swaps a saved figure while its game may be writing
        // to it.
        let minutes = setup.minutes.filter(|_| !own);
        let run = Run {
            id: at.to_string(),
            setup: Setup { minutes, ..setup },
            day: daily.then(|| today(at)),
            picks,
            own: own && !daily,
            saved: if own { saved_ids(&app) } else { Vec::new() },
            guests: guests && !daily,
            own_team: false,
            on_in: None,
            games: Vec::new(),
            seconds: 0,
            kept: false,
            steps: Vec::new(),
            versions: Vec::new(),
        };
        let title_id = playing.title_id.clone();
        let played = PlayedIn { title_id: playing.title_id, title: playing.title, game };
        let run = if team.is_empty() { runs::start(run, played, at)? } else { runs::start_with(run, &team, played, at)? };
        {
            let _held = hold(&FILES);
            let dir = dir(&app)?;
            save(&dir, &run)?;
            pause_others(&dir, &title_id, &run.id)?;
        }
        hold(&PLACED).clear();
        here(&app)
    })
    .await
}

/// Goes on with a paused run, or one from another game, in the running one.
/// `None`, with nothing changed, when nobody in it could play here and the
/// player hasn't said they are `sure`.
#[tauri::command]
pub async fn run_move_here(app: AppHandle, run: String, sure: bool) -> Result<Option<Here>, String> {
    after_a_swap(move || {
        let (backend, _) = running_emulator(&app)?;
        let (playing, game) = playing(&app)?;
        let pool = pool_game(&app, backend, &playing.title, game);
        let dir = dir(&app)?;
        let title_id = playing.title_id.clone();
        let played = PlayedIn { title_id: playing.title_id, title: playing.title, game };
        if !sure {
            let mut moved = read(&dir, &run)?;
            runs::go_on_in(&mut moved, played.clone(), pool, 0);
            if !runs::can_play(&moved) {
                return Ok(None);
            }
        }
        change(&dir, &run, |run| {
            if run.on_in.as_ref() != Some(&title_id) {
                runs::emptied(run, now());
            }
            runs::go_on_in(run, played, pool, now());
            Ok(())
        })?;
        let _held = hold(&FILES);
        pause_others(&dir, &title_id, &run)?;
        drop(_held);
        hold(&PLACED).clear();
        here(&app).map(Some)
    })
    .await
}

/// Every press that changes a run and nothing on the portal.
#[tauri::command]
pub async fn run_do(app: AppHandle, run: String, action: Action) -> Result<Here, String> {
    after_a_swap(move || {
        change(&dir(&app)?, &run, |run| Ok(runs::act(run, action.clone(), now())?))?;
        match action {
            Action::Off { id } => hold(&PLACED).retain(|one| one.id != id),
            Action::Pause => hold(&PLACED).clear(),
            _ => {}
        }
        here(&app)
    })
    .await
}

/// Notes that one of the player's own saved figures went on for a run, which
/// the menu puts on as it always does.
#[tauri::command]
pub async fn run_went_on(app: AppHandle, run: String, id: u16, seat: u8, slots: Vec<usize>, names: Vec<String>) -> Result<Here, String> {
    after_a_swap(move || {
        change(&dir(&app)?, &run, |run| Ok(runs::act(run, Action::On { id, seat }, now())?))?;
        remember(id, &slots, &names);
        here(&app)
    })
    .await
}

fn remember(id: u16, slots: &[usize], names: &[String]) {
    let mut placed = hold(&PLACED);
    placed.retain(|one| one.id != id && !slots.contains(&one.slot));
    placed.extend(slots.iter().map(|&slot| Placed { slot, id, name: names.get(slot).cloned().unwrap_or_default() }));
}

/// The name a figure goes by in the emulators' lists, a swapper's half with
/// which half it is.
pub(crate) fn figure_name(id: u16) -> String {
    let half = match half(id) {
        Some(Half::Top) => " (Top)",
        Some(Half::Bottom) => " (Bottom)",
        None => "",
    };
    format!("{}{half}", roster::name(id))
}

fn figure_file(folder: &Path, id: u16) -> PathBuf {
    folder.join("figures").join(format!("{id} {}.sky", figures::file_safe(&figure_name(id))))
}

/// A figure of a run's that isn't a plain Skylander, by both its numbers.
fn character_file(folder: &Path, character: &Character) -> PathBuf {
    let Character { id, variant, name } = character;
    folder.join("figures").join(format!("{id} {variant:04x} {}.sky", figures::file_safe(name)))
}

/// The file of a version of `of` (`runs::version`). The plain one's is the
/// same whichever emulator made it.
fn version_file(folder: &Path, of: u16, version: Option<&Character>) -> PathBuf {
    version.map_or_else(|| figure_file(folder, of), |figure| character_file(folder, figure))
}

/// A version of `of` ready to go on (`kept_file`).
fn kept_version(folder: &Path, of: u16, version: Option<&Character>) -> Option<PathBuf> {
    kept_file(folder, version_file(folder, of, version), version.map_or(of, |figure| figure.id))
}

/// The version of `of` among the figures the player `picked`, `None` inside
/// for the plain one, and `None` when they picked none that `game` reads.
fn picked_version(folder: &Path, of: u16, picked: &[Character], game: Game) -> Option<Option<Character>> {
    let fits = |one: &&Character| {
        roster::family(one.id) == roster::family(of) && half(one.id) == half(of) && figures::reads(game, one.id, one.variant)
    };
    let picked = picked.iter().find(fits)?;
    // A Skylander of which there are only variants, such as a Sensei, has one
    // of those as its plain figure.
    let made_so = || kept_figure(folder, of).and_then(|file| variant_of(&file)) == Some(picked.variant);
    let plain = picked.id == of && (figures::is_plain(of, picked.variant) || made_so());
    Some((!plain).then(|| picked.clone()))
}

fn variant_of(file: &Path) -> Option<u16> {
    let bytes = std::fs::read(file).ok()?;
    <[u8; figure_data::SIZE]>::try_from(bytes).ok().map(|figure| figure_data::variant(&figure))
}

/// Whether a file is still a figure of `id`, as the emulator wrote it.
fn is_whole(file: &Path, id: u16) -> bool {
    std::fs::read(file)
        .ok()
        .and_then(|bytes| <[u8; figure_data::SIZE]>::try_from(bytes).ok())
        .is_some_and(|figure| figure_data::number_ok(&figure) && figure_data::id(&figure) == id)
}

/// Whether a figure's file is there but can't be read, as while Dolphin has it
/// on the portal.
fn is_held(file: &Path) -> bool {
    std::fs::read(file).is_err_and(|error| error.kind() != std::io::ErrorKind::NotFound)
}

/// A run's Skylander ready to go on (`kept_file`).
fn kept_figure(folder: &Path, id: u16) -> Option<PathBuf> {
    kept_file(folder, figure_file(folder, id), id)
}

/// A figure of a run's as it is, or its newest good copy when the file is
/// gone or broken. `None` when it has to be made.
fn kept_file(folder: &Path, file: PathBuf, id: u16) -> Option<PathBuf> {
    if is_whole(&file, id) {
        return Some(file);
    }
    let copies = portal_menu::copies_in(&folder.join("Backups").join(file.file_name()?));
    if let Some(copy) = copies.iter().rev().find(|copy| is_whole(copy, id)) {
        std::fs::create_dir_all(file.parent()?).ok()?;
        std::fs::copy(copy, &file).ok()?;
        return Some(file);
    }
    None
}

/// The emulator's own plain figure of `id`, for its figure maker.
fn plain_character(offers: &[figures::Offer], id: u16) -> Option<Character> {
    // Of two numbers for a plain figure, the higher is the one real figures
    // carry (figures::is_plain); of repaints alone, the first is the oldest.
    let plain = offers.iter().filter(|offer| offer.character.id == id && offer.plain).max_by_key(|offer| offer.character.variant);
    plain
        .or_else(|| offers.iter().filter(|offer| offer.character.id == id).min_by_key(|offer| offer.character.variant))
        .map(|offer| offer.character.clone())
}

fn character(app: &AppHandle, backend: &dyn EmulatorBackend, pid: u32, id: u16) -> Result<Character, String> {
    let (playing, game) = playing(app)?;
    let listed = portal_menu::characters(app, backend, playing.console, Some(game), pid)?;
    plain_character(&figures::offers(listed, Some(game), playing.console), id)
        .ok_or_else(|| format!("{} can't make {}.", backend.name(), roster::name(id)))
}

/// Puts a run's Skylander on (`put_file`), in the version the run has.
fn put_figure(app: &AppHandle, folder: &Path, of: u16, version: Option<&Character>, slot: usize) -> Result<(Vec<String>, bool), String> {
    let file = version_file(folder, of, version);
    let id = version.map_or(of, |figure| figure.id);
    put_file(app, folder, file, id, slot, |backend, pid| version.map_or_else(|| character(app, backend, pid, of), |figure| Ok(figure.clone())))
}

/// Puts a run's figure on, or has the emulator make `character` there.
/// Whether it was made comes with what the portal holds.
fn put_file(
    app: &AppHandle,
    folder: &Path,
    file: PathBuf,
    id: u16,
    slot: usize,
    character: impl FnOnce(&dyn EmulatorBackend, u32) -> Result<Character, String>,
) -> Result<(Vec<String>, bool), String> {
    let (backend, pid) = running_emulator(app)?;
    let asked = Instant::now();
    if let Some(file) = kept_file(folder, file.clone(), id) {
        let _ = portal_menu::back_up_into(&file, &folder.join("Backups"), now() / 1000);
        let names = portal_lock::host_puts(pid, slot, &file, Some([id, 0]), || backend.portal_load(pid, slot, &file));
        note_portal(app, &format!("put a run's {} on slot {slot}", figure_name(id)), asked, &names);
        return Ok((names?, false));
    }
    let character = character(backend, pid)?;
    make_room(folder, &file)?;
    let numbers = Some([character.id, character.variant]);
    let names = portal_lock::host_puts(pid, slot, &file, numbers, || backend.portal_create(pid, slot, &character, &file));
    note_portal(app, &format!("made a run's {} on slot {slot}", character.name), asked, &names);
    Ok((names?, true))
}

/// The figures of every run with figures of its own, and whether each is of
/// the one on now in the running game, for the villains in its traps.
pub fn figures_of_runs(app: &AppHandle) -> Vec<(PathBuf, bool)> {
    let title_id = app.state::<Session>().playing().map(|playing| playing.title_id);
    dir(app).map(|runs| figures_in(&runs, title_id.as_deref())).unwrap_or_default()
}

fn figures_in(runs: &Path, title_id: Option<&str>) -> Vec<(PathBuf, bool)> {
    let _held = hold(&FILES);
    let mut found = Vec::new();
    for run in all(runs) {
        let on = title_id.is_some() && run.on_in.as_deref() == title_id;
        let files = std::fs::read_dir(runs.join(&run.id).join("figures")).into_iter().flatten().flatten();
        found.extend(files.map(|file| (file.path(), on)));
    }
    found
}

/// The file a new Skylander of a run is made into.
fn new_file(folder: &Path, id: u16) -> Result<PathBuf, String> {
    let file = figure_file(folder, id);
    make_room(folder, &file)?;
    Ok(file)
}

/// Makes way for a new figure at `file`. A broken one there is set aside
/// among the copies, never thrown away: an emulator won't make a figure over
/// a file.
fn make_room(folder: &Path, file: &Path) -> Result<(), String> {
    let making = || -> std::io::Result<()> {
        std::fs::create_dir_all(folder.join("figures"))?;
        if file.exists() {
            portal_menu::back_up_into(file, &folder.join("Backups"), now() / 1000)?;
            std::fs::remove_file(file)?;
        }
        Ok(())
    };
    making().map_err(|_| "Couldn't make room for the figure.".to_string())
}

#[derive(Serialize)]
pub struct PutOn {
    names: Vec<String>,
    here: Here,
    /// Said when a figure that had been played with had to be made again.
    note: Option<String>,
}

/// Puts a run's Skylander on in `slots`, a swapper's two halves in two. The
/// figures `picked` say in which version, and with none it is the last one.
#[tauri::command]
pub async fn run_put_on(app: AppHandle, run: String, id: u16, seat: u8, slots: Vec<usize>, picked: Vec<Character>) -> Result<PutOn, String> {
    let handle = app.clone();
    let done = after_a_swap(move || {
        let runs = dir(&app)?;
        let folder = run_dir(&runs, &run)?;
        let read = read(&runs, &run)?;
        let view = shown(&read, &[]);
        let member = view
            .members
            .iter()
            .find(|one| one.member.id == id && one.state == State::Ready)
            .map(|one| one.member)
            .ok_or("That Skylander can't go on now.")?;
        let ids = member.figures();
        if ids.len() != slots.len() {
            return Err("The portal is full. Take a figure off first.".to_string());
        }
        let game = playing(&app)?.1;
        let versions: Vec<(u16, Option<Character>)> = ids
            .iter()
            .map(|&of| (of, picked_version(&folder, of, &picked, game).unwrap_or_else(|| runs::version(&read, of, game).cloned())))
            .collect();
        let mut names = Vec::new();
        let mut made_again = false;
        for (at, ((of, version), &slot)) in versions.iter().zip(&slots).enumerate() {
            match put_figure(&app, &folder, *of, version.as_ref(), slot) {
                Ok((now, new)) => {
                    names = now;
                    made_again |= new && runs::had_on(&read, id, *of, version.as_ref());
                }
                Err(why) => {
                    // Half a swapper is nobody.
                    let (backend, pid) = running_emulator(&app)?;
                    for &slot in &slots[..at] {
                        let _ = portal_lock::clears(pid, slot, || backend.portal_clear(pid, slot));
                    }
                    return Err(why);
                }
            }
        }
        change(&runs, &run, |run| {
            for (of, version) in versions {
                runs::goes_on_as(run, id, of, version);
            }
            Ok(runs::act(run, Action::On { id, seat }, now())?)
        })?;
        remember(id, &slots, &names);
        let note = made_again.then(|| format!("{} starts again at level 1. Its figure's file was gone.", member.name()));
        Ok(PutOn { names: portal_lock::as_shown(names), here: here(&app)?, note })
    })
    .await;
    // The emulator's own windows may have taken the front.
    portal_menu::take_front(&handle);
    done
}

/// Puts anything but a Skylander on for a run with new figures, such as a
/// trap: one of the run's own, since a game writes to it, and a villain
/// caught in the run would take the place of the one in the player's.
#[tauri::command]
pub async fn run_put_other(app: AppHandle, run: String, character: Character, slot: usize) -> Result<PutOn, String> {
    let handle = app.clone();
    let done = after_a_swap(move || {
        let runs = dir(&app)?;
        let folder = run_dir(&runs, &run)?;
        read(&runs, &run)?;
        let id = character.id;
        let file = character_file(&folder, &character);
        let (names, _) = put_file(&app, &folder, file, id, slot, |_, _| Ok(character))?;
        remember(id, &[slot], &names);
        Ok(PutOn { names: portal_lock::as_shown(names), here: here(&app)?, note: None })
    })
    .await;
    portal_menu::take_front(&handle);
    done
}

/// How many figures take turns where a new one can't be made unseen.
const AHEAD: usize = 4;

/// Makes the figures a timed Surprise takes turns with, where the emulator
/// can only make one by putting it on: each comes and goes once, now, rather
/// than in the middle of a fight. Does nothing for a run that needs none.
#[tauri::command]
pub async fn run_make_ahead(app: AppHandle, run: String, slot: usize) -> Result<(), String> {
    let handle = app.clone();
    let done = aside(move || {
        let runs = dir(&app)?;
        let folder = run_dir(&runs, &run)?;
        let mut run = read(&runs, &run)?;
        let (backend, pid) = running_emulator(&app)?;
        if run.setup.minutes.is_none() || !backend.portal_is_quiet(pid) {
            return Ok(());
        }
        // Asked with someone who never goes on, so nothing here is recorded.
        for _ in 0..AHEAD {
            let Some(next) = runs::next_for(&run, None, |one| one.bottom.is_none()) else {
                return Ok(());
            };
            runs::came_in(&mut run, next, 0);
            if kept_figure(&folder, next.id).is_some() {
                continue;
            }
            let character = character(&app, backend, pid, next.id)?;
            let file = new_file(&folder, next.id)?;
            make_aside(backend, pid, slot, &character, &file)?;
        }
        Ok(())
    })
    .await;
    portal_menu::take_front(&handle);
    done
}

/// Copies the figures a run played with into the player's saved ones, with
/// all they earned, each under a name not taken.
#[tauri::command]
pub async fn run_keep(app: AppHandle, run: String) -> Result<usize, String> {
    aside(move || {
        let runs = dir(&app)?;
        let folder = run_dir(&runs, &run)?;
        let mut copies = Vec::new();
        let kept = change(&runs, &run, |run| {
            if run.own || run.kept {
                return Err("These Skylanders are among your saved ones already.".to_string());
            }
            let played: &Run = run;
            for (of, version) in played_with(played).into_iter().flat_map(|of| runs::versions_played(played, of).into_iter().map(move |version| (of, version))) {
                let Some(file) = kept_version(&folder, of, version) else {
                    if is_held(&version_file(&folder, of, version)) {
                        return Err("Take the Skylanders off the portal first, then keep them.".to_string());
                    }
                    continue;
                };
                crate::duel_loans::turn_away(&file)?;
                let (id, name) = version.map_or_else(|| (of, figure_name(of)), |figure| (figure.id, figure.name.clone()));
                let copy = portal_menu::new_figure(&app, &name)?;
                copies.push(copy.clone());
                std::fs::copy(&file, &copy).map_err(|_| "Couldn't copy the figures. Check that the drive has room.".to_string())?;
                let variant = variant_of(&copy).unwrap_or(0);
                portal_menu::made(&app, &copy, &Character { name, id, variant });
            }
            run.kept = !copies.is_empty();
            Ok(())
        });
        // All of them or none, so trying again adds nobody twice.
        if kept.is_err() {
            for copy in copies.iter().filter(|copy| copy.exists()) {
                let _ = portal_menu::delete(&app, &copy.to_string_lossy());
            }
        }
        kept.map(|()| copies.len())
    })
    .await
}

/// The figures of everyone who has been on the portal in a run.
fn played_with(run: &Run) -> Vec<u16> {
    let on = |id: u16| run.steps.iter().any(|step| matches!(step.did, runs::Did::On { id: on, .. } if on == id));
    let mut figures = Vec::new();
    for step in &run.steps {
        let members: Vec<Member> = match &step.did {
            runs::Did::Drew(members) | runs::Did::Chapter { pack: members } => members.clone(),
            runs::Did::Again { member, .. } | runs::Did::Next(member) | runs::Did::Swapped(member) => vec![*member],
            runs::Did::Joined { member } => member.iter().copied().collect(),
            _ => continue,
        };
        for id in members.iter().filter(|member| on(member.id)).flat_map(Member::figures) {
            if !figures.contains(&id) {
                figures.push(id);
            }
        }
    }
    figures
}

#[tauri::command]
pub async fn run_delete(app: AppHandle, run: String) -> Result<(), String> {
    aside(move || {
        let _held = hold(&FILES);
        let folder = run_dir(&dir(&app)?, &run)?;
        portal_menu::to_recycle_bin(&folder).map_err(|_| "Couldn't move that to the Recycle Bin.".to_string())
    })
    .await
}

/// The most a result picture may take: many times what one does.
const LARGEST_PICTURE: usize = 20 << 20;

/// Saves the result's picture, which the page drew, in Pictures, and says
/// what it is called there. The PNG comes as it is, since a picture as text
/// takes seconds to pass.
#[tauri::command]
pub async fn run_save_picture(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(png) = request.body() else {
        return Err("That isn't a picture.".to_string());
    };
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") || png.len() > LARGEST_PICTURE {
        return Err("That isn't a picture.".to_string());
    }
    let png = png.clone();
    aside(move || {
        let folder = app.path().picture_dir().map_err(|e| e.to_string())?.join("Omoio");
        let name = format!("Omoio game mode {}.png", now() / 1000);
        std::fs::create_dir_all(&folder)
            .and_then(|()| std::fs::write(folder.join(&name), png))
            .map_err(|_| "Couldn't save the picture in your Pictures folder.".to_string())?;
        Ok(name)
    })
    .await
}

/// A picture of a figure, and how wide it is.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Picture {
    file: String,
    width: u32,
}

/// The largest picture of each Skylander among the player's games, since
/// they run from 88 to 512 pixels: the running game's when two are as large.
/// A swapper's two halves come from one game, so they fit each other.
#[tauri::command]
pub async fn run_pictures(app: AppHandle, members: Vec<Member>) -> Result<Vec<Vec<Picture>>, String> {
    aside(move || {
        let own = playing(&app).map(|(playing, _)| playing.title_id).unwrap_or_default();
        let folder = portal_menu::data_dir(&app)?.join("figure-pictures");
        Ok(largest(&folder, &own, &members))
    })
    .await
}

fn largest(folder: &Path, own: &str, members: &[Member]) -> Vec<Vec<Picture>> {
    let mut games: Vec<(PathBuf, Vec<(u16, u16, String)>)> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .map(|game| {
                    let names = std::fs::read_dir(game.path())
                        .map(|files| files.flatten().filter_map(|file| file.file_name().into_string().ok()).collect())
                        .unwrap_or_else(|_| Vec::<String>::new());
                    (game.path(), names.into_iter().filter_map(numbered).collect())
                })
                .collect()
        })
        .unwrap_or_default();
    games.sort_by_key(|(game, _)| (game.file_name().and_then(|name| name.to_str()) != Some(own), game.clone()));
    let in_game = |(game, names): &(PathBuf, Vec<(u16, u16, String)>), id: u16| {
        // The plain figure's, which some games number and others don't.
        let (_, _, name) = names
            .iter()
            .filter(|(known, ..)| *known == id)
            .min_by_key(|(_, variant, _)| (!figures::is_plain(id, *variant), *variant))?;
        let file = game.join(name);
        Some(Picture { width: png_width(&file)?, file: file.to_string_lossy().into_owned() })
    };
    members
        .iter()
        .map(|member| {
            let mut best: Vec<Picture> = Vec::new();
            for game in &games {
                let Some(found) = member.figures().into_iter().map(|id| in_game(game, id)).collect::<Option<Vec<_>>>() else {
                    continue;
                };
                if best.first().is_none_or(|best| found[0].width > best.width) {
                    best = found;
                }
            }
            best
        })
        .collect()
}

/// `<id>-<variant>.png`, the variant as four hex digits (figure_pictures.rs).
fn numbered(name: String) -> Option<(u16, u16, String)> {
    let (id, variant) = name.strip_suffix(".png")?.split_once('-')?;
    Some((id.parse().ok()?, u16::from_str_radix(variant, 16).ok()?, name.clone()))
}

/// A PNG says how wide it is right after its signature and the first
/// chunk's length and name.
fn png_width(file: &Path) -> Option<u32> {
    use std::io::Read;
    let mut start = [0u8; 20];
    std::fs::File::open(file).ok()?.read_exact(&mut start).ok()?;
    (start.starts_with(b"\x89PNG") && &start[12..16] == b"IHDR").then(|| u32::from_be_bytes([start[16], start[17], start[18], start[19]]))
}

/// How often a run's time is written down.
const TICK: Duration = Duration::from_secs(10);

/// How long the timer waits after someone new didn't come, rather than take
/// the one who plays off and put them back over and over.
const TRY_AGAIN: Duration = Duration::from_secs(3 * 60);

/// While a Skylanders game runs, counts the time of the run that is on in it
/// and brings someone new when a Surprise with a timer says so. The portal
/// starts and ends empty, which the run is told without anybody counting as
/// taken off. On the player's own portal nothing of the run is in the game,
/// so it waits, and a mode picked before the start is forgotten.
pub fn watch(app: AppHandle, pid: u32) {
    if own_portal::note_in_this_game().is_some() {
        *hold(&ASKED) = None;
        return;
    }
    let Ok((playing, _)) = playing(&app) else { return };
    let Ok(runs) = dir(&app) else { return };
    let title_id = playing.title_id;
    std::thread::spawn(move || {
        let empty = || {
            hold(&PLACED).clear();
            on_in(&runs, &title_id, |run| runs::emptied(run, now()));
        };
        empty();
        let mut counted = Instant::now();
        let mut failed: Option<Instant> = None;
        while app.state::<Session>().pid() == Some(pid) {
            std::thread::sleep(Duration::from_secs(1));
            if counted.elapsed() < TICK {
                continue;
            }
            let seconds = counted.elapsed().as_secs();
            counted = Instant::now();
            on_in(&runs, &title_id, |run| {
                let counts = runs::begun(run) && runs::view(run).ended.is_none();
                if counts {
                    // A computer that slept wasn't played on.
                    run.seconds += seconds.min(2 * TICK.as_secs());
                }
                counts
            });
            if failed.is_some_and(|at| at.elapsed() < TRY_AGAIN) {
                continue;
            }
            failed = None;
            if let Err(why) = bring_someone_new(&app, &runs, &title_id, pid) {
                crate::omoio_log::line(&format!("runs: nobody new came in: {why}"));
                failed = Some(Instant::now());
            }
        }
        // The next game may be up already, with figures of its own on.
        if app.state::<Session>().pid().is_none() {
            empty();
        }
    });
}

/// Changes the run that is on in a game, if one is and `with` says it did.
fn on_in(runs: &Path, title_id: &str, with: impl FnOnce(&mut Run) -> bool) {
    let _held = hold(&FILES);
    if let Some(mut run) = all(runs).into_iter().find(|run| run.on_in.as_deref() == Some(title_id)) {
        if with(&mut run) {
            let _ = save(runs, &run);
        }
    }
}

/// Whether a Surprise's timer has run out since anything last happened in
/// the run, so whoever goes on, after a pause or an Undo too, gets the whole
/// of their time.
fn is_due(run: &Run) -> bool {
    let last = run.steps.last().map_or(0, |step| step.seconds);
    run.setup.minutes.is_some_and(|minutes| run.seconds.saturating_sub(last) >= u64::from(minutes) * 60)
}

/// The timed swap: the one on comes off, the next goes on, as by hand. It
/// waits while a menu is up, and leaves a slot alone that holds anything but
/// what the run put there.
fn bring_someone_new(app: &AppHandle, runs: &Path, title_id: &str, pid: u32) -> Result<(), String> {
    let _held = hold(&SWAPPING);
    let Some(run) = ({
        let _held = hold(&FILES);
        all(runs).into_iter().find(|run| run.on_in.as_deref() == Some(title_id))
    }) else {
        return Ok(());
    };
    let view = shown(&run, &[]);
    if view.ended.is_some() || run.own || !is_due(&run) || portal_menu::showing(app) || app.state::<Session>().is_hidden() {
        return Ok(());
    }
    let (backend, now_running) = running_emulator(app)?;
    if now_running != pid || !backend.portal_is_quiet(pid) {
        return Ok(());
    }
    let folder = run_dir(runs, &run.id)?;
    let names = portal_lock::with(pid, |portal| portal.read(|| backend.portal_figures(pid)))?;
    for old in view.members.iter().filter(|one| one.state == State::Ready && one.on) {
        let placed: Vec<Placed> = hold(&PLACED).iter().filter(|one| one.id == old.member.id).cloned().collect();
        let Some(slot) = placed.first().map(|one| one.slot) else { continue };
        if placed.iter().any(|one| names.get(one.slot) != Some(&one.name)) {
            continue;
        }
        let run = read(runs, &run.id)?;
        let whole = |one: &draws::Drawn| one.bottom.is_none();
        let game = playing(app)?.1;
        let version = |id: u16| runs::version(&run, id, game);
        let made = |one: &draws::Drawn| whole(one) && kept_version(&folder, one.id, version(one.id)).is_some();
        // The next one drawn, where it can be made unseen, else one that is
        // made already.
        let mut next = runs::next_for(&run, old.member.seat, whole);
        if let Some(wanted) = next.filter(|next| kept_version(&folder, next.id, version(next.id)).is_none()) {
            let picked = version(wanted.id);
            let character = picked.map_or_else(|| character(app, backend, pid, wanted.id), |figure| Ok(figure.clone()))?;
            let file = version_file(&folder, wanted.id, picked);
            make_room(&folder, &file)?;
            if !backend.portal_make(pid, &character, &file)? {
                next = runs::next_for(&run, old.member.seat, made);
            }
        }
        let Some(next) = next else { continue };
        for one in &placed {
            let asked = Instant::now();
            let (names, saved) = take_off(backend, pid, one.slot);
            note_portal(app, &format!("took slot {} off for a run{}", one.slot, if saved { "" } else { ", not saved" }), asked, &names);
            if !saved {
                // The menu is away, so it is said where a missing pad is.
                let _ = app.emit("pad-not-found", format!("Couldn't save {}'s figure. Check the drive it's on.", old.member.name()));
            }
            names?;
        }
        match put_figure(app, &folder, next.id, version(next.id), slot) {
            Ok((names, _)) => {
                change(runs, &run.id, |run| {
                    let at = now();
                    runs::emptied(run, at);
                    runs::came_in(run, next, at);
                    let seat = next.seat.unwrap_or(0);
                    Ok(runs::act(run, Action::On { id: next.id, seat }, at)?)
                })?;
                hold(&PLACED).retain(|one| one.id != old.member.id);
                remember(next.id, &[slot], &names);
            }
            Err(why) => {
                let back = old.member.figures().into_iter().zip(&placed).all(|(id, one)| put_figure(app, &folder, id, version(id), one.slot).is_ok());
                if !back {
                    hold(&PLACED).retain(|one| one.id != old.member.id);
                    change(runs, &run.id, |run| Ok(runs::emptied(run, now())))?;
                }
                return Err(why);
            }
        }
    }
    let _ = app.emit("run-changed", ());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mode_picked_on_a_page_waits_until_the_menu_opens_for_it() {
        *hold(&ASKED) = Some(Asked { title_id: "BLES01689".into(), mode: None, leave: false, at: Instant::now(), opened: false });
        assert!(!asked_for("BLES01272"), "another game");
        assert!(asked_for("BLES01689"));
        assert!(asked_for("BLES01689"), "still waiting, as the player may be in another program");
        opened_for();
        assert!(!asked_for("BLES01689"), "once");
        *hold(&ASKED) = None;
    }
    use crate::core::runs::{Falls, Players};

    #[test]
    fn a_runs_figures_say_whether_it_is_on_in_the_game_played() {
        let runs = Folder::new("figures-of");
        for (id, on_in) in [("1000", Some("WIIU-TT")), ("2000", None)] {
            save(&runs.0, &Run { on_in: on_in.map(str::to_string), ..run(id, Mode::Surprise, None) }).unwrap();
            std::fs::create_dir_all(runs.0.join(id).join("figures")).unwrap();
            std::fs::write(runs.0.join(id).join("figures").join("211 300b Aqua Axe.sky"), "x").unwrap();
        }
        let on = |title: Option<&str>| {
            let mut found: Vec<_> = figures_in(&runs.0, title).into_iter().map(|(file, on)| (file.starts_with(runs.0.join("1000")), on)).collect();
            found.sort_unstable();
            found
        };
        assert_eq!(on(Some("WIIU-TT")), [(false, false), (true, true)]);
        assert_eq!(on(Some("BLES01689")), [(false, false), (true, false)]);
        assert_eq!(on(None), [(false, false), (true, false)]);
    }

    /// A folder of its own for one test, gone when the test is.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("omoio-runs-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn run(id: &str, mode: Mode, minutes: Option<u8>) -> Run {
        let setup = Setup {
            mode,
            game: Game::Giants,
            element: None,
            group: None,
            team: 6,
            falls: Falls::Out,
            minutes,
            players: Players::One,
            seed: 7,
        };
        let run = Run {
            id: id.to_string(),
            setup,
            day: (mode == Mode::Daily).then_some(20809),
            picks: Picks::You,
            own: false,
            saved: Vec::new(),
            guests: true,
            own_team: false,
            on_in: None,
            games: Vec::new(),
            seconds: 0,
            kept: false,
            steps: Vec::new(),
            versions: Vec::new(),
        };
        let game = PlayedIn { title_id: "BLES01689".to_string(), title: "Skylanders Giants".to_string(), game: Game::Giants };
        runs::start(run, game, 0).unwrap()
    }

    fn figure(id: u16) -> Vec<u8> {
        let mut bytes = vec![0u8; figure_data::SIZE];
        bytes[0x10..0x12].copy_from_slice(&id.to_le_bytes());
        let number = figure_data::crc16(&bytes[..0x1E]).to_le_bytes();
        bytes[0x1E..0x20].copy_from_slice(&number);
        bytes
    }

    #[test]
    fn a_run_is_read_back_as_it_was_saved() {
        let folder = Folder::new("saved");
        let first = run("1000", Mode::LastStanding, None);
        let mut second = run("2000", Mode::Unboxing, None);
        save(&folder.0, &first).unwrap();
        save(&folder.0, &second).unwrap();
        change(&folder.0, "2000", |run| Ok(runs::act(run, Action::Chapter, 5)?)).unwrap();
        runs::act(&mut second, Action::Chapter, 5).unwrap();
        assert_eq!(all(&folder.0), [second, first]);
        assert!(!folder.0.join("1000").join(NEW).exists());
    }

    #[test]
    fn a_spoiled_file_gives_the_run_as_it_was_before() {
        let folder = Folder::new("spoiled");
        let first = run("1000", Mode::LastStanding, None);
        save(&folder.0, &first).unwrap();
        change(&folder.0, "1000", |run| Ok(runs::act(run, Action::Chapter, 5)?)).unwrap();
        let file = folder.0.join("1000").join(FILE);
        for spoiled in [vec![0; 900], b"{\"id\":\"10".to_vec()] {
            std::fs::write(&file, spoiled).unwrap();
            assert_eq!(list(&folder.0), (vec![first.clone()], 0));
        }
        // Cut off between the two renames, the new one is whole.
        change(&folder.0, "1000", |run| Ok(runs::act(run, Action::Chapter, 6)?)).unwrap();
        std::fs::rename(&file, folder.0.join("1000").join(NEW)).unwrap();
        assert_eq!(runs::view(&all(&folder.0)[0]).chapters, 1);
        change(&folder.0, "1000", |run| Ok(runs::act(run, Action::Chapter, 7)?)).unwrap();
        assert_eq!(runs::view(&all(&folder.0)[0]).chapters, 2);
    }

    #[test]
    fn a_run_of_a_newer_omoio_is_told_of_and_left_as_it_is() {
        let folder = Folder::new("newer");
        for id in ["1000", "2000"] {
            save(&folder.0, &run(id, Mode::LastStanding, None)).unwrap();
            change(&folder.0, id, |run| Ok(runs::act(run, Action::Chapter, 5)?)).unwrap();
        }
        let file = folder.0.join("1000").join(FILE);
        let newer = std::fs::read_to_string(&file).unwrap().replace("last_standing", "something_new");
        std::fs::write(&file, &newer).unwrap();
        let (found, unread) = list(&folder.0);
        assert_eq!((found.len(), found[0].id.as_str(), unread), (1, "2000", 1));
        assert!(change(&folder.0, "1000", |_| Ok(())).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), newer);
    }

    #[test]
    fn a_run_from_before_a_field_came_still_reads() {
        let old = r#"{"id":"1000","setup":{"mode":"last_standing","game":"giants","element":null,"team":3,"falls":"out",
            "minutes":null,"players":"one","seed":5},"steps":[{"at":1,"seconds":0,"did":{"drew":[{"id":9},{"id":2004,"bottom":1015}]}}]}"#;
        let folder = Folder::new("old");
        std::fs::create_dir_all(folder.0.join("1000")).unwrap();
        std::fs::write(folder.0.join("1000").join("run.json"), old).unwrap();
        let shown = shown(&all(&folder.0)[0], &[]);
        assert_eq!(shown.members.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["Eruptor", "Blast Buckler"]);
    }

    #[test]
    fn a_runs_name_never_leads_out_of_its_folder() {
        for id in ["", "..", "../figures", "1000/..", "C:"] {
            assert!(run_dir(Path::new("runs"), id).is_err(), "{id}");
        }
    }

    #[test]
    fn a_game_plays_one_run_and_the_others_wait() {
        let folder = Folder::new("one");
        for id in ["1000", "2000"] {
            save(&folder.0, &run(id, Mode::LastStanding, None)).unwrap();
        }
        pause_others(&folder.0, "BLES01689", "2000").unwrap();
        let on: Vec<Option<String>> = all(&folder.0).into_iter().map(|run| run.on_in).collect();
        assert_eq!(on, [Some("BLES01689".to_string()), None]);
    }

    #[test]
    fn a_mode_is_left_from_the_games_page_and_gone_back_to() {
        let folder = Folder::new("page");
        for id in ["1000", "2000", "3000"] {
            save(&folder.0, &run(id, Mode::LastStanding, None)).unwrap();
            // The files' times tell which was left last.
            std::thread::sleep(Duration::from_millis(30));
            switch(&folder.0, "BLES01689", false).unwrap();
        }
        let now = |title_id: &str| {
            let (on, paused) = on_or_paused(&folder.0, title_id);
            (on.map(|run| run.id), paused.map(|run| run.id))
        };
        let id = |id: &str| Some(id.to_string());
        assert_eq!(now("BLES01689"), (None, id("3000")));
        assert_eq!(now("BLES01272"), (None, None), "left in another game");
        let before = all(&folder.0)[0].steps.clone();
        switch(&folder.0, "BLES01689", true).unwrap();
        assert_eq!(now("BLES01689"), (id("3000"), None));
        assert_eq!(all(&folder.0)[0].steps, before, "nothing in it is lost or changed");
        // One that has ended starts nothing and is nothing to go back to, and
        // the one before it isn't offered in its place.
        change(&folder.0, "3000", |run| Ok(runs::act(run, Action::End(runs::How::Stopped), 0)?)).unwrap();
        assert_eq!(now("BLES01689"), (None, None));
        switch(&folder.0, "BLES01689", false).unwrap();
        switch(&folder.0, "BLES01689", true).unwrap();
        assert_eq!(now("BLES01689"), (None, None));
        assert!(all(&folder.0).iter().all(|run| run.on_in.is_none()));
    }

    /// As Dolphin has it on the portal, which must not read as a figure nobody
    /// played with.
    #[cfg(windows)]
    #[test]
    fn a_figure_on_the_portal_is_told_from_one_that_is_gone() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = Folder::new("held");
        let file = figure_file(&folder.0, 2004);
        assert!(!is_held(&file));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, figure(2004)).unwrap();
        portal_menu::back_up_into(&file, &folder.0.join("Backups"), 1).unwrap();
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&file).unwrap();
        assert!(kept_figure(&folder.0, 2004).is_none() && is_held(&file));
        drop(held);
        assert!(kept_figure(&folder.0, 2004).is_some() && !is_held(&file));
    }

    #[test]
    fn a_lost_figure_comes_back_from_its_newest_good_copy() {
        let folder = Folder::new("lost");
        let file = figure_file(&folder.0, 2004);
        assert_eq!(file.file_name().unwrap(), "2004 Blast Zone (Top).sky");
        assert_eq!(kept_figure(&folder.0, 2004), None);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, figure(2004)).unwrap();
        let mut played = figure(2004);
        played[0x100] = 9;
        for (bytes, at) in [(figure(2004), 1), (played.clone(), 2), (vec![1, 2, 3], 3)] {
            std::fs::write(&file, bytes).unwrap();
            portal_menu::back_up_into(&file, &folder.0.join("Backups"), at).unwrap();
        }
        assert_eq!(kept_figure(&folder.0, 2004), Some(file.clone()));
        assert_eq!(std::fs::read(&file).unwrap(), played);
        // Another Skylander's file isn't it, and is set aside, not lost.
        std::fs::write(figure_file(&folder.0, 9), figure(4)).unwrap();
        assert_eq!(kept_figure(&folder.0, 9), None);
        let made = new_file(&folder.0, 9).unwrap();
        assert!(!made.exists());
        assert_eq!(portal_menu::copies_in(&folder.0.join("Backups").join("9 Eruptor.sky")).len(), 1);
    }

    fn figure_of(id: u16, variant: u16) -> Vec<u8> {
        let mut bytes = figure(id);
        bytes[0x1C..0x1E].copy_from_slice(&variant.to_le_bytes());
        let number = figure_data::crc16(&bytes[..0x1E]).to_le_bytes();
        bytes[0x1E..0x20].copy_from_slice(&number);
        bytes
    }

    #[test]
    fn a_picked_series_has_a_figure_of_its_own_and_the_plain_one_keeps_its_file() {
        let folder = Folder::new("series");
        let character = |name: &str, id, variant| Character { name: name.to_string(), id, variant };
        let series_2 = character("Series 2 Spyro", 16, 0x1801);
        let version = |of, picked: &[Character], game| picked_version(&folder.0, of, picked, game);
        assert_eq!(version(16, &[], Game::Giants), None, "nothing picked");
        assert_eq!(version(16, &[character("Spyro", 16, 0)], Game::Giants), Some(None));
        assert_eq!(version(16, &[series_2.clone()], Game::Giants), Some(Some(series_2.clone())));
        assert_eq!(version(16, &[series_2.clone()], Game::Spyro), None, "a game that doesn't read it");
        assert_eq!(version(9, &[series_2.clone()], Game::Giants), None, "another Skylander");
        // A rerelease with an id of its own is a version of the same one.
        let legendary = character("Legendary Bash", 404, 0);
        assert_eq!(version(4, &[legendary.clone()], Game::Giants), Some(Some(legendary)));
        // Each half of a swapper is picked by itself.
        let halves = [character("Fire Kraken (Top)", 2005, 0x2000), character("Jade Fire Kraken (Bottom)", 1005, 0x2402)];
        assert_eq!(version(2005, &halves, Game::SwapForce), Some(None));
        assert_eq!(version(1005, &halves, Game::SwapForce), Some(Some(halves[1].clone())));

        assert_eq!(version_file(&folder.0, 16, None), figure_file(&folder.0, 16));
        assert_eq!(version_file(&folder.0, 16, Some(&series_2)).file_name().unwrap(), "16 1801 Series 2 Spyro.sky");
        // A Sensei the run has already goes on as that figure, not a new one.
        let sensei = character("King Pen", 601, 0x5000);
        assert_eq!(version(601, &[sensei.clone()], Game::Imaginators), Some(Some(sensei.clone())));
        let file = figure_file(&folder.0, 601);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, figure_of(601, 0x5000)).unwrap();
        assert_eq!(version(601, &[sensei], Game::Imaginators), Some(None));
    }

    #[test]
    fn only_a_days_first_try_that_ended_counts() {
        let mut first = run("1000", Mode::Daily, None);
        let second = run("2000", Mode::Daily, None);
        let all = [second.clone(), first.clone()];
        assert!(!shown(&second, &all).practice);
        runs::act(&mut first, Action::End(runs::How::Finished), 0).unwrap();
        let all = [second.clone(), first.clone()];
        assert!(shown(&second, &all).practice);
        assert!(!shown(&first, &all).practice);
    }

    #[test]
    fn the_timer_counts_from_the_last_thing_that_happened() {
        let mut run = run("1000", Mode::Surprise, Some(3));
        run.seconds = 179;
        assert!(!is_due(&run));
        run.seconds = 180;
        assert!(is_due(&run));
        runs::act(&mut run, Action::Chapter, 0).unwrap();
        assert!(!is_due(&run));
        run.seconds = 360;
        assert!(is_due(&run));
        // The first goes on after three minutes of the game starting.
        let id = runs::view(&run).members[0].member.id;
        runs::act(&mut run, Action::Undo, 0).unwrap();
        runs::act(&mut run, Action::On { id, seat: 0 }, 0).unwrap();
        assert!(!is_due(&run));
        run.seconds = 540;
        assert!(is_due(&run));
        run.setup.minutes = None;
        assert!(!is_due(&run));
    }

    #[test]
    fn only_those_played_with_are_kept_both_halves_of_a_swapper() {
        let mut run = run("1000", Mode::LastStanding, None);
        let runs::Did::Drew(members) = &mut run.steps[0].did else { panic!() };
        members[2] = Member { id: 2004, bottom: Some(1015), seat: None };
        run.setup.game = Game::SwapForce;
        let other = members[0].id;
        assert!(played_with(&run).is_empty());
        for id in [2004, other] {
            runs::act(&mut run, Action::On { id, seat: 0 }, 0).unwrap();
        }
        assert_eq!(played_with(&run), [other, 2004, 1015]);
    }

    #[test]
    fn senseis_are_drawn_only_where_the_game_takes_made_ones() {
        assert_eq!(pool_with(Game::Imaginators, Check::Passed), Game::Imaginators);
        for check in [Check::Off, Check::Missing, Check::Never] {
            assert_eq!(pool_with(Game::Imaginators, check), Game::SuperChargers);
        }
        assert_eq!(pool_with(Game::Giants, Check::None), Game::Giants);
        // Everyone drawn on the PS3 is one the menu can make there.
        let every = crate::core::roster::pool(pool_with(Game::Imaginators, Check::Never));
        assert!(every.iter().all(|one| crate::core::imaginators::sensei(one.id).is_none()));
    }

    #[test]
    fn a_game_offers_only_the_groups_it_has() {
        let offered = |game, saved: &[u16]| groups(game, saved).iter().map(|one| (one.group, one.all, one.saved)).collect::<Vec<_>>();
        assert!(offered(Game::Spyro, &[]).is_empty());
        assert_eq!(offered(Game::Giants, &[112, 9]), [(Group::Giants, 8, 1)]);
        // A top without a bottom to go with it can't be drawn.
        assert_eq!(offered(Game::SwapForce, &[2000, 2001, 1004]), [(Group::Giants, 8, 0), (Group::Swappers, 16, 1)]);
        assert_eq!(offered(Game::Imaginators, &[]).len(), 5);
    }

    #[test]
    fn a_plain_figure_is_made_with_the_number_real_ones_carry() {
        let character = |name: &str, id, variant| Character { name: name.to_string(), id, variant };
        let offers = figures::offers(
            vec![
                character("Legendary Tree Rex", 112, 0x1403),
                character("Tree Rex", 112, 0x1206),
                character("Repaint", 9, 0x1801),
                character("Eruptor", 9, 0x0000),
            ],
            Some(Game::Giants),
            crate::core::console::Console::Ps3,
        );
        assert_eq!(plain_character(&offers, 112).unwrap().name, "Tree Rex");
        assert_eq!(plain_character(&offers, 9).unwrap().name, "Eruptor");
        assert_eq!(plain_character(&offers, 16), None);
    }

    #[test]
    fn the_largest_picture_is_taken_and_halves_come_from_one_game() {
        let folder = Folder::new("pictures");
        let png = |game: &str, name: &str, width: u32| {
            let dir = folder.0.join(game);
            std::fs::create_dir_all(&dir).unwrap();
            let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
            bytes.extend(width.to_be_bytes());
            std::fs::write(dir.join(format!("{name}.png")), bytes).unwrap();
        };
        png("OLD", "9-0000", 88);
        png("OWN", "9-0000", 256);
        png("OWN", "9-1801", 256);
        png("BIG", "9-0000", 256);
        png("OWN", "2004-0000", 128);
        png("OWN", "1015-0000", 128);
        png("BIG", "2004-2000", 512);
        std::fs::write(folder.0.join("OLD").join("112-0000.png"), b"not one").unwrap();
        let members = [(9, None), (2004, Some(1015)), (112, None)].map(|(id, bottom)| Member { id, bottom, seat: None });
        let found = largest(&folder.0, "OWN", &members);
        assert!(found[0][0].file.ends_with(&format!("OWN{}9-0000.png", std::path::MAIN_SEPARATOR)));
        assert_eq!(found[1].iter().map(|one| one.width).collect::<Vec<_>>(), [128, 128]);
        assert!(found[2].is_empty());
        assert!(largest(&folder.0.join("none"), "OWN", &members).iter().all(Vec::is_empty));
    }
}
