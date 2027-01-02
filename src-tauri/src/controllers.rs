//! Each player's pad and layout, kept by Omoio in controllers.json and handed
//! to every emulator in its own form. What a layout is lives in
//! core/pad_layout.rs; this is keeping it and passing it on.

use crate::backends::EmulatorBackend;
use crate::core::console::Console;
use crate::core::coop::turns::Way;
use crate::core::files;
use crate::core::pad_layout::{self, Layouts, Pad, Player, PLAYERS};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use tauri::{AppHandle, Manager};

fn omoio_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let data = app.path().data_dir().map_err(|e| e.to_string())?;
    Ok(data.join("Omoio"))
}

fn path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(omoio_dir(app)?.join("controllers.json"))
}

/// What is kept. Until something is, what the emulators already had is read
/// in, so a layout set up before Omoio kept its own is not lost. An error when
/// it can't be opened now, so it is never saved over.
fn load(app: &AppHandle) -> Result<Layouts, String> {
    let kept = Layouts::load(&path(app)?).map_err(|_| COULDNT_SAVE.to_string())?;
    Ok(kept.unwrap_or_else(|| from_emulators(app)))
}

fn from_emulators(app: &AppHandle) -> Layouts {
    let mut layouts = Layouts::default();
    for backend in crate::backends::all() {
        for (title_id, players) in backend.existing_layouts(app) {
            if layouts.get(&title_id).is_none() {
                layouts.set(&title_id, players);
            }
        }
    }
    layouts
}

const COULDNT_SAVE: &str = "Couldn't save the controller settings.";

fn store(app: &AppHandle, layouts: &Layouts) -> Result<(), String> {
    layouts
        .save(&path(app)?)
        .map_err(|_| COULDNT_SAVE.to_string())
}

/// Hands a layout to every emulator. One failing does not stop the others;
/// the first failure is what is reported.
fn hand_over(app: &AppHandle, title_id: &str, players: &[Player]) -> Result<(), String> {
    let mut failed = None;
    for backend in crate::backends::all() {
        if let Err(err) = backend.write_layout(app, title_id, players) {
            failed.get_or_insert(err);
        }
    }
    failed.map_or(Ok(()), Err)
}

/// Keeps the players of `title_id`, or with an empty one every game's, and
/// hands them over. An emulator whose file for the game isn't Omoio's yet
/// keeps a copy of it first.
fn keep(app: &AppHandle, title_id: &str, players: &[Player]) -> Result<(), String> {
    let mut layouts = load(app)?;
    if !title_id.is_empty() && !layouts.games.contains_key(title_id) {
        for backend in crate::backends::all() {
            backend.keep_layout(app, title_id)?;
        }
    }
    layouts.set(title_id, players.to_vec());
    store(app, &layouts)?;
    hand_over(app, title_id, players)
}

/// Whether Omoio keeps a layout of this game's own. Yes when that can't be
/// read now, so its own file is never taken for one made in the emulator.
pub fn keeps(app: &AppHandle, title_id: &str) -> bool {
    load(app).map_or(true, |layouts| layouts.games.contains_key(title_id))
}

/// Layouts made in the emulators, back as they were before a game.
pub fn give_back(app: &AppHandle) {
    for backend in crate::backends::all() {
        backend.give_back_layouts(app);
    }
}

pub struct Current {
    pub players: Vec<Player>,
    /// Whether this game has a layout of its own.
    pub own: bool,
    /// Every game that has one, by title id.
    pub own_layouts: Vec<String>,
    /// Whether the players shown have been kept, rather than being who
    /// pressing Play would set up.
    pub saved: bool,
    /// Whether player 1 took the only pad plugged in (`give_lone_pad`),
    /// which is kept once Play is pressed or a player is changed.
    pub lone: bool,
}

/// The four players a game plays with: its own layout, else the one for
/// every game, else who pressing Play would set up. A lone PlayStation or
/// Switch pad is player 1 here already, so the Controller screen shows it
/// there rather than leaving it to be picked. Nothing is kept from just
/// looking: a pad seen for a moment while it is switched on or off must not
/// change the layout.
pub fn current(app: &AppHandle, title_id: &str, connected: &[Pad]) -> Current {
    let layouts = load(app).unwrap_or_else(|_| from_emulators(app));
    let own = !title_id.is_empty() && layouts.games.contains_key(title_id);
    let found = layouts.get(if own { title_id } else { "" }).cloned();
    let saved = found.is_some();
    let spare = crate::pads::xinput_slots();
    let connected = &crate::pads::awake(connected);
    // A joystick no hand holds, such as vJoy, is given to a player only when
    // someone picks it (pads.rs, `seatable`).
    let seatable = crate::pads::seatable(connected);
    let mut players = match found {
        Some(players) => pad_layout::fill(players.into_iter().map(Some).collect(), &spare),
        None => pad_layout::default_players(&seatable, &spare),
    };
    pad_layout::refresh(&mut players, connected);
    // Only when the one pad plugged in is one Omoio may seat: with vJoy
    // plugged in as well, the pad isn't alone, and player 1 may have chosen
    // vJoy by hand.
    let lone = seatable.len() == connected.len() && pad_layout::give_lone_pad(&mut players, connected);
    Current { players, own, own_layouts: layouts.games.into_keys().collect(), saved, lone }
}

/// Gives player `number`, counted from 1, this pad and layout, and the mouse
/// this speed. With no speed, the player keeps theirs, so a screen that only
/// changes buttons, such as Big Picture's, leaves it alone. A game's first
/// change starts from the layout for every game, which is what it was
/// playing with until then.
pub fn save_player(
    app: &AppHandle,
    title_id: &str,
    number: usize,
    player: Player,
    mouse: Option<u32>,
) -> Result<(), String> {
    let at = number
        .checked_sub(1)
        .filter(|at| *at < PLAYERS)
        .ok_or(COULDNT_SAVE)?;
    let mut players = current(app, title_id, &crate::pads::connected()).players;
    let kept = players.get(at).map_or(crate::core::keys::DEFAULT_MOUSE, |p| p.mouse);
    let player = player.with_mouse(mouse.unwrap_or(kept));
    pad_layout::give(&mut players, at, player);
    keep(app, title_id, &players)
}

/// Gives all four players of every game back what they had, for a change that
/// is undone. One at a time through `save_player` they could swap on the way.
pub fn undo(app: &AppHandle, players: Vec<Player>) -> Result<(), String> {
    if players.len() != PLAYERS {
        return Err(COULDNT_SAVE.to_string());
    }
    let players: Vec<Player> =
        players.into_iter().map(|had| Player::with_buttons(had.pad, had.buttons).with_mouse(had.mouse)).collect();
    keep(app, "", &players)
}

/// Gives all four players their pad's own layout, pads plugged in first.
pub fn restore_defaults(app: &AppHandle, title_id: &str) -> Result<(), String> {
    let connected = crate::pads::awake(&crate::pads::connected());
    let players = pad_layout::default_players(&crate::pads::seatable(&connected), &crate::pads::xinput_slots());
    keep(app, title_id, &players)
}

/// Takes a game's own layout away, so it goes back to the one for every game.
pub fn forget(app: &AppHandle, title_id: &str) -> Result<(), String> {
    if title_id.is_empty() {
        return Err("Couldn't remove that.".to_string());
    }
    let mut layouts = load(app)?;
    layouts.games.remove(title_id);
    store(app, &layouts)?;
    for backend in crate::backends::all() {
        backend.forget_layout(app, title_id)?;
    }
    Ok(())
}

/// Hands out the pads plugged in, as pressing Play does. Says whether anyone
/// moved.
fn seat(players: &mut [Player], connected: &[Pad]) -> bool {
    let connected = &crate::pads::awake(connected);
    pad_layout::seat_past(players, &crate::pads::unusable(connected), connected, &crate::pads::seatable(connected))
}

/// The players once seated, with the only pad plugged in on player 1 when it
/// is another player's and player 1's isn't here. A game answers nobody but
/// player 1 at its title screen, and Omoio may have given the pads out itself
/// on a day when both were on. Never kept (`pad_layout::player_one_first`).
///
/// With a `friend`, the host is player 1 and whoever is player 2 may have to
/// sit out, so then it is done with any number of pads plugged in: the host
/// would otherwise be left with none that the game hears.
fn lone_pad_first(players: &[Player], connected: &[Pad], friend: bool) -> Vec<Player> {
    let connected = &crate::pads::awake(connected);
    let seatable = crate::pads::seatable(connected);
    let offered = if friend || seatable.len() == 1 { &seatable[..] } else { &[] };
    pad_layout::player_one_first(players, connected, offered)
}

/// The players with player 1 on `pressed`, the pad the host pressed as they and
/// the friend tried theirs (`hosts_pad`). That pad may be another player's in the
/// layout, such as player 2's, whose place the friend has, or nobody's. Its
/// light came on all the same, and then the game heard neither of them: the
/// host's pad wasn't in it, and most games answer only player 1 at their
/// title. For one start only, and never kept.
fn pressed_first(mut players: Vec<Player>, pressed: Option<Pad>) -> Vec<Player> {
    if let (Some(pad), Some(first)) = (pressed, players.first().cloned()) {
        if first.pad.device != pad.device {
            // A key means nothing on a pad.
            let player = if first.pad.is_keyboard() { Player::on(pad) } else { Player { pad, ..first } };
            pad_layout::give(&mut players, 0, player);
        }
    }
    players
}

/// The pad the host pressed (`coop::hosts_pad`), where this start can use it:
/// it is plugged in, or it sleeps and the emulator hears it once it wakes.
fn hosts_pad(app: &AppHandle, title_id: &str, connected: &[Pad]) -> Option<Pad> {
    let pad = crate::coop::hosts_pad(app, title_id)?;
    if let Some(here) = connected.iter().find(|other| other.device == pad.device) {
        return Some(here.clone());
    }
    let (backend, _) = crate::commands::game_and_emulator(app, title_id).ok()?;
    waits_for(app, backend, title_id, &pad).then_some(pad)
}

/// Whether the emulator hears player 1 on `pad` when it comes during the game.
fn waits_for(app: &AppHandle, backend: &dyn EmulatorBackend, title_id: &str, pad: &Pad) -> bool {
    !backend.hears_later(app, title_id, &[Player::on(pad.clone())]).is_empty()
}

/// Why the game would start with nobody to play player 1, set up as
/// `before_launch` would set the players up, or `None`. A game on a layout
/// made in the emulator is not asked about, since it isn't these players who
/// play it. Nor is one two players take turns in: Omoio plays player 1's pad
/// there, and a host with none can still give the friend the controller.
pub fn launch_warning(app: &AppHandle, backend: &dyn EmulatorBackend, title_id: &str) -> Option<String> {
    if crate::coop::seating(app).is_some_and(|seating| seating.way == Way::Turns)
        || backend.made_layout_types(app, title_id).is_some()
    {
        return None;
    }
    crate::pads::rescan();
    let connected = crate::pads::connected();
    let friend = crate::coop::plays_in(app, title_id).is_some();
    let pressed = hosts_pad(app, title_id, &connected);
    warning(current(app, title_id, &connected), &connected, friend, |players, connected| {
        backend.missing_first_player(app, &pressed_first(players.to_vec(), pressed), connected)
    })
}

/// Which pad a friend about to play as player 2 leaves out of the game, worded
/// for the host about to press Play, or `None`. It may be the one the host
/// plays on: with player 1 on the keyboard, a pad plugged in goes to player 2,
/// and Skylanders gives its one figure to whoever presses first, so alone they
/// never noticed (Discord, ticket 85, 26 December 2026). A host who has pressed
/// the pad they play on has it.
pub fn left_out_by_friend(app: &AppHandle, title_id: &str) -> Option<String> {
    if crate::coop::plays_in(app, title_id) != Some(Way::Two) {
        return None;
    }
    crate::pads::rescan();
    let players = about_to_play(app, title_id);
    let pressed = crate::coop::hosts_pad(app, title_id);
    if pressed.is_some_and(|pad| players.first().is_some_and(|first| first.pad.device == pad.device)) {
        return None;
    }
    left_out(&players, &crate::pads::connected())
}

fn left_out(players: &[Player], connected: &[Pad]) -> Option<String> {
    let pad = &players.get(pad_layout::friends_place(Way::Two))?.pad;
    connected.iter().any(|other| other.device == pad.device).then(|| {
        format!(
            "Your friend takes player 2's place, so player 2's controller, {}, won't do anything in this game. \
             If you want to play on it, choose it for player 1 in Settings, under Controllers.",
            pad.name
        )
    })
}

/// `launch_warning` once the players are known: `ask` is the emulator's
/// question about the players as they would start.
fn warning(
    current: Current,
    connected: &[Pad],
    friend: bool,
    ask: impl FnOnce(&[Player], &[Pad]) -> Option<String>,
) -> Option<String> {
    let mut players = current.players;
    seat(&mut players, connected);
    ask(&lone_pad_first(&players, connected, friend), connected)
}

/// Whether someone on this PC plays this game on the keyboard and mouse,
/// with the players `before_launch` set up, or those of a layout made in the
/// emulator. A player whose place a friend has sits out.
pub fn keyboard_plays(app: &AppHandle, backend: &dyn EmulatorBackend, title_id: &str) -> bool {
    if let Some(types) = backend.made_layout_types(app, title_id) {
        return types;
    }
    types(&about_to_play(app, title_id), crate::coop::seating(app).map(|seating| seating.way))
}

fn types(players: &[Player], way: Option<Way>) -> bool {
    let sits_out = way.filter(|&way| way == Way::Two).map(pad_layout::friends_place);
    players.iter().enumerate().any(|(at, player)| player.pad.is_keyboard() && Some(at) != sits_out)
}

/// The host's own players as `before_launch` is about to seat them, for an
/// emulator that has to know who plays before that, to serve their pads
/// (`dsu::seats`), and for what is asked and read for playing with a friend.
/// Nothing is kept.
pub fn about_to_play(app: &AppHandle, title_id: &str) -> Vec<Player> {
    crate::game_buttons::on_top(app, title_id, without_picked(app, title_id))
}

/// `about_to_play` on their layout alone, without the buttons they picked for
/// this game.
pub fn without_picked(app: &AppHandle, title_id: &str) -> Vec<Player> {
    pressed_first(by_the_layout(app, title_id), hosts_pad(app, title_id, &crate::pads::connected()))
}

/// `about_to_play` whatever the host pressed, for telling which pad that is.
pub fn by_the_layout(app: &AppHandle, title_id: &str) -> Vec<Player> {
    let connected = crate::pads::connected();
    let mut players = current(app, title_id, &connected).players;
    seat(&mut players, &connected);
    lone_pad_first(&players, &connected, true)
}

/// The players an emulator is given for one start, from the host's own as
/// they are kept, with a friend on `pad` when there is one. `apart` is the
/// XInput slot of the pad Omoio plugged in for the friend: a player waiting
/// on that slot has no pad here now, and would otherwise hear the friend's.
/// When that is player 1, they get the pad of the player who sits out where
/// the emulator `waits` for it, or the lowest slot left, where Windows puts
/// their own once it is switched on. With none they would be out of the game
/// whatever they switch on.
fn for_this_start(
    players: &[Player],
    friend: Option<(Way, Pad)>,
    apart: Option<usize>,
    waits: impl Fn(&Pad) -> bool,
) -> Vec<Player> {
    let Some((way, pad)) = friend else {
        return players.to_vec();
    };
    let taken = apart.map(|slot| crate::pads::xinput_slot(slot).device);
    let mut players = players.to_vec();
    let sits_out = players.get(pad_layout::friends_place(Way::Two)).map(|player| player.pad.clone());
    let sits_out = sits_out.filter(|pad| pad.is_keyboard() || pad.handler == "XInput" || waits(pad));
    let slot = || crate::pads::xinput_slots().into_iter().find(|pad| Some(&pad.device) != taken.as_ref());
    if let (Way::Two, Some(first), Some(spare)) = (way, players.first().cloned(), sits_out.or_else(slot)) {
        if Some(&first.pad.device) == taken.as_ref() {
            pad_layout::give(&mut players, 0, Player { pad: spare, ..first });
        }
    }
    for player in players.iter_mut().filter(|player| Some(&player.pad.device) == taken.as_ref()) {
        player.pad = Pad::none();
    }
    pad_layout::with_friend(&players, way, pad)
}

/// The pad an emulator hears the friend on: the one plugged in for them
/// where there is one (`pads::keep_apart`), and one Omoio serves otherwise.
fn friends_pad(way: Way) -> Pad {
    match crate::pads::apart() {
        Some(slot) => crate::pads::xinput_slot(slot),
        None => Pad::omoio(crate::dsu::slot_for(way)),
    }
}

/// The players the running game was started with, as its emulator was told.
static GIVEN: Mutex<Vec<Player>> = Mutex::new(Vec::new());

pub fn given() -> Vec<Player> {
    GIVEN.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The XInput slot player 2 of the running game waits on with nothing changed
/// about its buttons, counted from zero. An emulator that hears a pad arrive
/// hears one plugged in there as player 2's.
pub fn player_two_waits_on() -> Option<usize> {
    waits_on(given().get(pad_layout::friends_place(Way::Two))?)
}

fn waits_on(player: &Player) -> Option<usize> {
    let slot = (0..4).find(|&slot| crate::pads::xinput_slot(slot).device == player.pad.device);
    slot.filter(|_| player.buttons.is_empty())
}

/// The game an emulator's files have a friend in, kept while they do, so the
/// host's own players are put back even after Omoio was ended in the middle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct FriendSeat {
    console: Console,
    title_id: String,
    /// Whether the friend was written into the layout for every game, which
    /// this one played on as it started.
    #[serde(default)]
    every_game: bool,
}

impl FriendSeat {
    /// The layouts to write again, each a game's id or empty for every
    /// game's: the one the friend went into, and the one the game plays on
    /// now, which the player may have made or taken away meanwhile.
    fn scopes(&self, own: bool) -> Vec<&str> {
        let every_game = (self.every_game || !own).then_some("");
        every_game.into_iter().chain(own.then_some(self.title_id.as_str())).collect()
    }

    fn read(path: &Path) -> Option<FriendSeat> {
        serde_json::from_str(&files::read_text(path).ok()?).ok()
    }

    fn write(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        files::replace(path, text).map_err(|_| COULDNT_SAVE.to_string())
    }
}

fn seat_note(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(omoio_dir(app)?.join("friend-seat.json"))
}

/// Whether this Omoio put a friend in an emulator's files and hasn't put the
/// host's own players back yet. Held while either is done.
static SEATED: Mutex<bool> = Mutex::new(false);

/// Gives the emulator the host's own players again, once the game a friend
/// was in has ended, or never started. After the emulator has gone, since
/// Cemu and Dolphin write their own files as they close. Does nothing when no
/// friend was in it. When it fails it is done at the next start of a game or
/// of Omoio.
pub fn put_back(app: &AppHandle) -> Result<(), String> {
    let mut seated = SEATED.lock().unwrap_or_else(PoisonError::into_inner);
    put_back_now(app, &mut seated)
}

fn put_back_now(app: &AppHandle, seated: &mut bool) -> Result<(), String> {
    if std::mem::take(seated) {
        // The files would name its pads otherwise, for a keyboard player.
        crate::dsu::stop();
    }
    let note = seat_note(app)?;
    if !note.exists() {
        return Ok(());
    }
    if let Some((seat, backend)) =
        FriendSeat::read(&note).and_then(|seat| Some((seat.clone(), crate::backends::for_console(seat.console)?)))
    {
        let connected = crate::pads::connected();
        let own = current(app, &seat.title_id, &connected).own;
        for scope in seat.scopes(own) {
            let players = current(app, scope, &connected).players;
            backend.write_layout_to_start(app, &seat.title_id, scope, &players)?;
        }
    }
    // One that can't be read names no game. The next start of any writes its
    // files afresh.
    std::fs::remove_file(&note).map_err(|_| COULDNT_SAVE.to_string())
}

/// `put_back` as Omoio starts, for a friend Omoio was ended with. An emulator
/// still running from then is waited for, on a thread of its own.
pub fn put_back_left_behind(app: &AppHandle) {
    give_back(app);
    let Some(backend) =
        seat_note(app).ok().and_then(|note| FriendSeat::read(&note)).and_then(|seat| crate::backends::for_console(seat.console))
    else {
        return;
    };
    let app = app.clone();
    std::thread::spawn(move || loop {
        if !backend.is_running(&app) {
            let mut seated = SEATED.lock().unwrap_or_else(PoisonError::into_inner);
            // A game started since with a friend in it has the files, and
            // puts them back itself.
            if !*seated {
                if let Err(err) = put_back_now(&app, &mut seated) {
                    crate::omoio_log::line(&format!("The players from before a friend joined aren't back: {err}"));
                }
            }
            return;
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    });
}

/// Called before a game starts, so plugging in and pressing Play is enough.
/// A pad plugged in that no player has takes the place of one whose pad is
/// not there, buttons someone chose never change, and the layout goes to the
/// game's emulator. Says when the emulator couldn't be given the layout:
/// it then plays on whatever layout it had, which for Dolphin with none of
/// Omoio's is its own keyboard and mouse (`InputConfig::LoadConfig`,
/// InputCommon/InputConfig.cpp, Dolphin 2609a), and up to 0.3.1 that went
/// unsaid (Discord, support-0016, 14 October 2026).
///
/// With a friend in the session, the host's own layout is kept as always and
/// the emulator is given it with the friend in their place, until `put_back`.
/// An error then means the friend isn't in the game.
pub fn before_launch(app: &AppHandle, backend: &dyn EmulatorBackend, title_id: &str) -> Result<(), String> {
    crate::pads::rescan();
    let connected = crate::pads::connected();
    crate::pads::note_steam();
    let Current { mut players, own, saved, lone, .. } = current(app, title_id, &connected);
    let moved = seat(&mut players, &connected);
    let scope = if own { title_id } else { "" };
    if moved || lone || !saved {
        if let Ok(mut layouts) = load(app) {
            layouts.set(scope, players.clone());
            let _ = store(app, &layouts);
        }
    }
    let friend = crate::coop::seating(app).map(|seating| (seating.way, friends_pad(seating.way)));
    let players = lone_pad_first(&players, &connected, friend.is_some());
    let pressed = hosts_pad(app, title_id, &connected);
    if let (None, Some(pad)) = (&pressed, crate::coop::hosts_pad(app, title_id)) {
        crate::omoio_log::line(&format!("With a friend, {} isn't here as the game starts, and the emulator wouldn't hear it later", pad.device));
    }
    let players = crate::game_buttons::on_top(app, title_id, pressed_first(players, pressed));
    let mut seated = SEATED.lock().unwrap_or_else(PoisonError::into_inner);
    // The pads being served by now are this game's, so what is left from the
    // last one no longer stops them.
    *seated = false;
    // Its own end may not have managed it, and on another console this start
    // wouldn't write those files.
    let _ = put_back_now(app, &mut seated);
    let noted = match &friend {
        // Said first, so that whatever happens after it is put right.
        Some(_) => FriendSeat { console: backend.console(), title_id: title_id.to_string(), every_game: scope.is_empty() }
            .write(&seat_note(app)?),
        None => Ok(()),
    };
    if noted.is_err() {
        backend.write_layout_to_start(app, title_id, scope, &players)?;
        return noted;
    }
    *seated = friend.is_some();
    let given = for_this_start(&players, friend, crate::pads::apart(), |pad| waits_for(app, backend, title_id, pad));
    if *seated {
        let pads: Vec<&str> = given.iter().map(|player| player.pad.device.as_str()).collect();
        crate::omoio_log::line(&format!("With a friend, the players are on [{}]", pads.join(", ")));
    }
    GIVEN.lock().unwrap_or_else(PoisonError::into_inner).clone_from(&given);
    // Someone playing alone on the keyboard isn't moved to a pad that comes,
    // though it may play as another player.
    let types = given.first().is_some_and(|first| first.pad.is_keyboard());
    let later = if types { Vec::new() } else { backend.hears_later(app, title_id, &given) };
    let pads: Vec<&Pad> = given.iter().map(|player| &player.pad).collect();
    crate::pads::note_start(&connected, &pads, &later);
    backend.write_layout_to_start(app, title_id, scope, &given)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With an emulator that waits for no pad but Xbox ones.
    fn for_this_start(players: &[Player], friend: Option<(Way, Pad)>, apart: Option<usize>) -> Vec<Player> {
        super::for_this_start(players, friend, apart, |_| false)
    }

    #[test]
    fn a_friend_can_come_in_only_where_player_two_waits_on_an_xinput_slot() {
        let mut two = Player::on(crate::pads::xinput_slot(1));
        assert_eq!(waits_on(&two), Some(1));
        two.buttons.insert("South".into(), "East".into());
        assert_eq!(waits_on(&two), None, "the friend's own buttons were changed on their PC");
        for pad in [Pad::none(), Pad::keyboard(), pad("DualSense Pad #2", "DualSense")] {
            assert_eq!(waits_on(&Player::on(pad)), None);
        }
    }

    fn pad(device: &str, handler: &str) -> Pad {
        Pad {
            device: device.to_string(),
            name: device.to_string(),
            handler: handler.to_string(),
            family: "generic".to_string(),
        }
    }

    fn on_a_ps5_pad(own: bool) -> Current {
        Current {
            players: vec![Player::on(pad("PS5 Controller 0", "SDL"))],
            own,
            own_layouts: Vec::new(),
            saved: true,
            lone: false,
        }
    }

    #[test]
    fn a_game_with_its_own_layout_is_asked_about_too() {
        let asked = warning(on_a_ps5_pad(true), &[], false, |_, _| Some("no pad".to_string()));
        assert_eq!(asked.as_deref(), Some("no pad"));
    }

    #[test]
    fn the_emulator_is_asked_about_the_players_as_they_would_start() {
        // A pad nobody has takes the place of player 1, whose pad is not
        // plugged in, as `before_launch` would seat it.
        let plugged = [pad("XInput Pad #2", "XInput")];
        let asked = warning(on_a_ps5_pad(false), &plugged, false, |players, connected| {
            assert_eq!(connected, &plugged[..]);
            Some(players[0].pad.device.clone())
        });
        assert_eq!(asked.as_deref(), Some("XInput Pad #2"));
    }

    const DUALSENSE: &str = "PS5 Controller 0";

    #[test]
    fn the_only_pad_plugged_in_plays_as_player_one() {
        let (xbox, dualsense) = (crate::pads::xinput_slot(0), pad(DUALSENSE, "SDL"));
        // As Omoio seated them with only the DualSense on, and with both.
        for (first, second) in [(&dualsense, &xbox), (&xbox, &dualsense)] {
            let mut kept = slots();
            (kept[0], kept[1]) = (Player::on(first.clone()), Player::on(second.clone()));
            let alone = std::slice::from_ref(second);
            assert!(!seat(&mut kept, alone), "nothing to keep");
            let given = lone_pad_first(&kept, alone, false);
            assert_eq!((&given[0].pad, &given[1].pad), (second, first));
            assert_eq!(lone_pad_first(&kept, &[xbox.clone(), dualsense.clone()], false), kept, "both are on");
            assert_eq!(lone_pad_first(&kept, &[], false), kept);

            // A friend has player 2's place, and the host still has a pad.
            let beside = for_this_start(&given, Some((Way::Two, Pad::omoio(1))), None);
            assert_eq!(devices(&beside)[..2], [second.device.as_str(), "Omoio 1"]);
        }
        let mut chosen = slots();
        chosen[0] = Player::on(Pad::keyboard());
        assert_eq!(lone_pad_first(&chosen, &[crate::pads::xinput_slot(1)], false), chosen);
    }

    #[test]
    fn with_a_friend_the_host_has_a_pad_that_is_here_wherever_the_friends_lands() {
        // Player 1's Xbox pad is off, and two others are on.
        let on = [pad("PS4 Controller 0", "SDL"), pad(DUALSENSE, "SDL")];
        for first in 0..4 {
            let mut kept = slots();
            kept[0] = Player::on(crate::pads::xinput_slot(first));
            (kept[1], kept[2]) = (Player::on(on[0].clone()), Player::on(on[1].clone()));
            kept[3] = Player::on(Pad::none());
            assert_eq!(lone_pad_first(&kept, &on, false), kept, "alone, everyone stays in their place");
            for slot in 0..4 {
                let friend = crate::pads::xinput_slot(slot);
                let given = for_this_start(&lone_pad_first(&kept, &on, true), Some((Way::Two, friend.clone())), Some(slot));
                assert_eq!(devices(&given)[..3], ["PS4 Controller 0", friend.device.as_str(), DUALSENSE]);
            }
        }
    }

    #[test]
    fn the_pad_the_host_pressed_plays_as_player_one_and_no_other_does() {
        let (xbox, ps4) = (crate::pads::xinput_slot(0), pad("PS4 Controller 0", "SDL"));
        let friend = |players: Vec<Player>| for_this_start(&players, Some((Way::Two, Pad::omoio(1))), None);
        // Another pad that is here is player 1's, and the host's is player 2's,
        // whose place the friend has.
        let mut kept = slots();
        kept[0].buttons.insert("South".into(), "East".into());
        kept[1] = Player::on(ps4.clone());
        assert_eq!(devices(&friend(kept.clone()))[..2], [xbox.device.as_str(), "Omoio 1"]);
        let given = pressed_first(kept.clone(), Some(ps4.clone()));
        assert_eq!((&given[0].pad, &given[1].pad), (&ps4, &xbox));
        assert_eq!(given[0].buttons, kept[0].buttons, "each player keeps their buttons");
        assert_eq!(devices(&friend(given))[..2], ["PS4 Controller 0", "Omoio 1"]);

        // Player 1 is on the keyboard, and the pad is player 2's or nobody's.
        for second in [ps4.clone(), Pad::none()] {
            let mut kept = slots();
            (kept[0], kept[1]) = (Player::on(Pad::keyboard()), Player::on(second));
            kept[0].buttons.insert("South".into(), "K".into());
            let given = pressed_first(kept, Some(ps4.clone()));
            assert_eq!(given[0], Player::on(ps4.clone()));
            assert!(!types(&given, Some(Way::Two)), "the keyboard is out of the game");
        }

        assert_eq!(pressed_first(kept.clone(), None), kept);
        assert_eq!(pressed_first(kept.clone(), Some(xbox)), kept);
    }

    #[test]
    fn a_pad_the_friend_leaves_out_is_told_of() {
        let ps4 = pad("PS4 Controller 0", "SDL");
        let on = [ps4.clone()];
        // Player 1 chose the keyboard once, and the pad came later.
        let mut players = slots();
        players[0] = Player::on(Pad::keyboard());
        assert!(seat(&mut players, &on));
        let players = lone_pad_first(&players, &on, true);
        assert_eq!((&players[0].pad, &players[1].pad), (&Pad::keyboard(), &ps4));
        assert!(left_out(&players, &on).is_some_and(|text| text.contains("PS4 Controller 0")));
        assert_eq!(left_out(&players, &[]), None, "nobody holds it");

        let mut alone = slots();
        seat(&mut alone, &on);
        assert_eq!(alone[0].pad, ps4);
        assert_eq!(left_out(&alone, &on), None);
    }

    fn devices(players: &[Player]) -> Vec<&str> {
        players.iter().map(|player| player.pad.device.as_str()).collect()
    }

    fn slots() -> Vec<Player> {
        crate::pads::xinput_slots().into_iter().map(Player::on).collect()
    }

    #[test]
    fn a_friend_takes_player_twos_place_whatever_was_there() {
        for second in [pad("XInput Pad #2", "XInput"), pad(DUALSENSE, "SDL"), Pad::keyboard(), Pad::none()] {
            let mut kept = slots();
            kept[1] = Player::on(second);
            let before = kept.clone();
            let given = for_this_start(&kept, Some((Way::Two, Pad::omoio(1))), None);
            assert_eq!(devices(&given), ["XInput Pad #1", "Omoio 1", "XInput Pad #3", "XInput Pad #4"]);
            assert!(given[1].buttons.is_empty(), "her layout is on her own PC");
            assert_eq!(kept, before);
        }
        assert_eq!(for_this_start(&slots(), None, None), slots(), "with no friend, everyone as they are kept");
    }

    #[test]
    fn a_player_waiting_on_the_friends_slot_never_hears_the_friend() {
        for slot in 0..4 {
            let friend = crate::pads::xinput_slot(slot);
            let given = for_this_start(&slots(), Some((Way::Two, friend.clone())), Some(slot));
            assert_eq!(given.iter().filter(|player| player.pad == friend).count(), 1, "slot {slot}");
            assert_eq!(given[1].pad, friend);
            match slot {
                0 => assert_eq!(given[0].pad, crate::pads::xinput_slot(1), "the pad nobody plays on now"),
                1 => assert_eq!(given[0].pad, crate::pads::xinput_slot(0)),
                _ => assert!(given[slot].pad.is_none()),
            }
            let turns = for_this_start(&slots(), Some((Way::Turns, friend.clone())), Some(slot));
            assert_eq!(turns.iter().filter(|player| player.pad == friend).count(), 1, "slot {slot}");
            assert_eq!(turns[0].pad, friend);
        }
    }

    #[test]
    fn a_host_whose_slot_the_friend_took_waits_on_another() {
        let friend = crate::pads::xinput_slot(0);
        // Player 2 has no pad, or one that isn't here.
        for second in [Pad::none(), pad("PS4 Controller 0", "SDL")] {
            let mut kept = slots();
            kept[1] = Player::on(second);
            (kept[2], kept[3]) = (Player::on(crate::pads::xinput_slot(1)), Player::on(crate::pads::xinput_slot(2)));
            let given = for_this_start(&kept, Some((Way::Two, friend.clone())), Some(0));
            assert_eq!(devices(&given), ["XInput Pad #2", "XInput Pad #1", "", "XInput Pad #3"]);
        }
        // RPCS3 has a slot for a PlayStation pad that sleeps.
        let mut kept = slots();
        kept[1] = Player::on(pad(DUALSENSE, "SDL"));
        let given = super::for_this_start(&kept, Some((Way::Two, friend)), Some(0), |pad| pad.device == DUALSENSE);
        assert_eq!(devices(&given)[..2], [DUALSENSE, "XInput Pad #1"]);
    }

    #[test]
    fn the_keyboard_plays_unless_the_friend_has_its_place() {
        let mut players = slots();
        assert!(!types(&players, None));
        players[1] = Player::on(Pad::keyboard());
        assert!(types(&players, None));
        assert!(!types(&players, Some(Way::Two)));
        players.swap(0, 1);
        assert!(types(&players, Some(Way::Two)));
        assert!(types(&players, Some(Way::Turns)), "the host's keys go through Omoio on their turn");
    }

    #[test]
    fn the_layout_a_friend_went_into_is_put_back_though_the_game_got_its_own_meanwhile() {
        let seat = |every_game| FriendSeat { console: Console::Ps3, title_id: "BLES01689".to_string(), every_game };
        assert_eq!(seat(true).scopes(false), [""]);
        assert_eq!(seat(true).scopes(true), ["", "BLES01689"], "made while the friend played");
        assert_eq!(seat(false).scopes(true), ["BLES01689"]);
        assert_eq!(seat(false).scopes(false), [""], "taken away while the friend played, and its file with it");
    }

    #[test]
    fn the_note_names_the_game_and_a_damaged_one_names_none() {
        let dir = std::env::temp_dir().join(format!("omoio-friend-seat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("friend-seat.json");
        assert_eq!(FriendSeat::read(&path), None);
        let seat = FriendSeat { console: Console::WiiU, title_id: "WUD87E51FD0F7F95".to_string(), every_game: true };
        seat.write(&path).unwrap();
        assert_eq!(FriendSeat::read(&path), Some(seat));
        std::fs::write(&path, "{").unwrap();
        assert_eq!(FriendSeat::read(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
