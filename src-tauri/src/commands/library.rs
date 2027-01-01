//! The list of games: what each one shows, its cover, trophies and how well it runs.

use crate::backends::rpcs3;
use crate::core::import_warning::{self, Imported, List, Warning};
use crate::core::library::{Game, Kept, Library};
use crate::core::settings::Settings;
use crate::core::types::GameEntry;
use std::sync::atomic::Ordering;
use super::{InstallState, game_and_emulator, library_path, off_the_window, omoio_data_dir, settings_path};
use tauri::{AppHandle, Emitter, State};

/// The game's own picture, kept under our own folder. A game imported before
/// its picture could be read gets it here, on a later load of the library.
fn cached_cover(app: &AppHandle, game: &Game) -> Option<String> {
    let covers = omoio_data_dir(app).ok()?.join("covers");
    let backend = crate::backends::for_console(game.console)?;
    let kept = crate::covers::keep_own(&covers, &game.title_id, || backend.icon(app, game))?;
    Some(kept.to_string_lossy().into_owned())
}

/// The picture for a game: RAWG's cover when the user has switched that on
/// and one was found, otherwise the dump's own picture.
fn cover_for(app: &AppHandle, settings: &Settings, game: &Game) -> (Option<String>, Option<&'static str>) {
    if settings.covers {
        if let Ok(dir) = omoio_data_dir(app) {
            if let Some(path) = crate::covers::cached(&dir.join("covers"), &game.title_id) {
                return (Some(path.to_string_lossy().into_owned()), Some("rawg"));
            }
        }
    }
    let own = cached_cover(app, game);
    let source = own.as_ref().map(|_| "dump");
    (own, source)
}

pub(super) fn entry(app: &AppHandle, game: Game) -> GameEntry {
    let played = played_totals(app).get(&game.title_id).copied().unwrap_or_default();
    entry_with(app, &crate::own_portal::kept(app), game, played)
}

/// Adds what was played in an earlier Omoio, before a game can add to the
/// totals here.
pub fn count_missed_sessions(app: &AppHandle) {
    if let Err(why) = omoio_data_dir(app).and_then(|dir| crate::core::playtime::catch_up(&dir)) {
        crate::omoio_log::line(&format!("couldn't add earlier sessions to the play time: {why}"));
    }
}

fn played_totals(app: &AppHandle) -> crate::core::playtime::Totals {
    omoio_data_dir(app).and_then(|dir| crate::core::playtime::read(&dir)).unwrap_or_default()
}

fn entry_with(app: &AppHandle, settings: &Settings, game: Game, played: crate::core::playtime::Played) -> GameEntry {
    let (cover, cover_source) = cover_for(app, settings, &game);
    let backend = crate::backends::for_console(game.console);
    let mut features = backend.map(|backend| backend.features()).unwrap_or_default();
    features.saves &= backend.is_some_and(|backend| backend.knows_saves_of(&game));
    // Read now, each time the list is asked for, so the page follows an
    // update put in through the emulator's own window too.
    let running_version = match backend {
        Some(backend) => backend.running_version(app, &game),
        None => game.running_version().map(str::to_string),
    };
    let own_portal = has_own_portal(settings, &game);
    let portal_menu =
        !own_portal && crate::core::figures::offers_portal_menu(features, game.console, &game.title);
    // Asked once: a drive that is slow to answer is slow every time.
    let there = game.is_set_up() && game.path.exists();
    let missing = game.is_set_up() && !there;
    GameEntry {
        running_version,
        played_seconds: played.seconds,
        last_played: played.last,
        set_up: game.is_set_up(),
        // A folder for most games, a single file for a Wii U disc image.
        available: there,
        looked_in: missing.then(|| crate::core::types::where_it_was(&game.path)),
        drive_away: missing && crate::core::types::drive_is_away(&game.path),
        cover,
        cover_source,
        features,
        portal_menu,
        portal_note: if own_portal {
            Some(crate::own_portal::page_note(game.console, &game.title))
        } else {
            crate::core::figures::portal_menu_note(game.console, &game.title)
        },
        figures_note: crate::core::figures::made_figures_note(game.console, &game.title),
        toy: crate::core::toys::toy_of(game.console, &game.title_id, &game.title),
        toy_menu: !own_portal && crate::core::toys::offers_menu(features, game.console, &game.title_id, &game.title),
        toy_note: crate::core::toys::page_note(game.console, &game.title_id, &game.title),
        figure_pictures: crate::figure_pictures::offered(features, game.console, &game.title_id, &game.title),
        tested: crate::core::tested::played(game.console, &game.title),
        advice: crate::core::which_version::of_owned(game.console, &game.title_id, &game.title, own_portal),
        friend: crate::core::coop::shown::with_friend(game.console, &game.title, portal_menu),
        game,
    }
}

fn has_own_portal(settings: &Settings, game: &Game) -> bool {
    crate::core::figures::is_skylanders(&game.title) && crate::own_portal::picks(settings, &game.title_id)
}

/// Whether Omoio's own portal menu works in this game.
pub(crate) fn has_portal_menu(app: &AppHandle, backend: &dyn crate::backends::EmulatorBackend, game: &Game) -> bool {
    !crate::own_portal::in_use(app, backend.features(), game)
        && crate::core::figures::offers_portal_menu(backend.features(), game.console, &game.title)
}

#[tauri::command]
pub async fn list_games(app: AppHandle) -> Result<Vec<GameEntry>, String> {
    off_the_window(move || {
        let library = Library::load(&library_path(&app)?);
        // Read once: each file is parsed whole each time, which adds up over
        // a big library.
        let totals = played_totals(&app);
        let settings = crate::own_portal::kept(&app);
        let played = |game: &Game| totals.get(&game.title_id).copied().unwrap_or_default();
        Ok(library.games().iter().map(|game| entry_with(&app, &settings, game.clone(), played(game))).collect())
    })
    .await?
}

/// Said once over the library when loading it had to keep a copy of the file
/// or take one back, so a list that came back short is never a mystery.
#[tauri::command]
pub fn library_notice() -> Option<String> {
    let list = Library::take_notice().map(|kept| match kept {
        Kept::Restored => "Your game list was missing, so Omoio brought it back from the copy it kept.",
        Kept::Partly => "Omoio couldn't read part of your game list, so it kept a copy and loaded what it could.",
        Kept::Whole => "Omoio couldn't read your game list, so it kept a copy and started a new one.",
        Kept::Unopened => "Omoio couldn't open your game list, so none of it shows for now. It's left as it was. Restart Omoio to see your games.",
    });
    let settings = Settings::take_notice().then_some(
        "Part of Omoio's settings couldn't be read. It kept a copy of them, and what it couldn't read is back to how it was at first. \
         Look through Settings.",
    );
    let played = crate::session::take_unkept_play().then_some(
        "Omoio couldn't save how long you just played. Check that the drive with Omoio's data has room. Omoio's log says what went wrong.",
    );
    let said: Vec<&str> = [list, settings, played].into_iter().flatten().collect();
    for words in &said {
        crate::omoio_log::line(&format!("said: {words}"));
    }
    (!said.is_empty()).then(|| said.join(" "))
}

/// Every console's compatibility list, from the copies Omoio keeps. A list
/// never downloaded is empty, so nothing here waits on the network.
pub(crate) fn compat_lists(app: &AppHandle) -> Vec<List> {
    crate::backends::all()
        .iter()
        .filter(|backend| backend.catalogue_source().is_some())
        .map(|backend| List::new(backend.console(), backend.name(), backend.catalogue(app).unwrap_or_default()))
        .collect()
}

/// What to say about a game that is in or about to go in: about the game, and
/// about this copy of it.
pub(super) fn warning_for(game: &Game, lists: &[List]) -> Option<Warning> {
    let about = Imported::of(game);
    let files = crate::backends::for_console(game.console).and_then(|backend| backend.missing_file(game));
    import_warning::with_files(import_warning::warning(&about, lists), &about, files)
}

/// The same warning for a game already in the library, for an archive that
/// could only be told once it was unpacked, and for several imported at once.
#[tauri::command]
pub async fn game_warning(app: AppHandle, title_id: String) -> Result<Option<Warning>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let library = Library::load(&library_path(&app)?);
        Ok(library
            .games()
            .iter()
            .find(|game| game.title_id == title_id)
            .and_then(|game| warning_for(game, &compat_lists(&app))))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Empties the library list. The games themselves are the user's and are never
/// touched; this only forgets them.
#[tauri::command]
pub fn forget_all_games(app: AppHandle) -> Result<(), String> {
    Library::edit(&library_path(&app)?, |library| {
        library.forget_all();
        Ok(())
    })
}

#[tauri::command]
pub fn remove_game(app: AppHandle, title_id: String) -> Result<(), String> {
    // Only the entry goes; the user's files are theirs and stay where they are.
    Library::edit(&library_path(&app)?, |library| {
        library.remove(&title_id);
        Ok(())
    })
}

/// What we can say about a game's compatibility, already turned into words.
/// The interface never sees a raw status string it would have to interpret.
#[derive(serde::Serialize)]
pub struct CompatView {
    pub known: bool,
    pub label: String,
    pub tone: String,
    pub explanation: String,
    pub checked: String,
    /// True when we have never downloaded the list, or the copy is old.
    pub stale: bool,
    pub have_list: bool,
}

#[tauri::command]
pub async fn game_compatibility(app: AppHandle, title_id: String) -> Result<CompatView, String> {
    off_the_window(move || compat_view(rpcs3::compat::look_up(&app, &title_id))).await
}

fn compat_view(rpcs3::compat::Found { entry, stale, have_list }: rpcs3::compat::Found) -> CompatView {
    match entry.as_ref().and_then(|e| {
        rpcs3::compat::describe(&e.status).map(|d| (e, d))
    }) {
        Some((entry, (label, tone, explanation))) => CompatView {
            known: true,
            label: label.into(),
            tone: tone.into(),
            explanation: explanation.into(),
            checked: entry.date.clone(),
            stale,
            have_list,
        },
        None => CompatView {
            known: false,
            label: if have_list { "No result".into() } else { "Not checked".into() },
            tone: "mute".into(),
            explanation: if have_list {
                "Nobody has reported on this game yet.".into()
            } else {
                "Get the compatibility list to see how well this game runs.".into()
            },
            checked: String::new(),
            stale,
            have_list,
        },
    }
}

/// Getting RPCS3's list means an export plus a page-at-a-time pass for the
/// names, around 22 seconds, and the Cemu wiki's and the Dolphin wiki's take
/// a few more, so it reports progress and can be stopped. `console` narrows
/// it to one list.
#[tauri::command]
pub async fn refresh_compatibility(
    app: AppHandle,
    state: State<'_, InstallState>,
    console: Option<crate::core::console::Console>,
) -> Result<usize, String> {
    state.cancel_compat.store(false, Ordering::Relaxed);
    let cancel = state.cancel_compat.clone();
    let mut count = 0;
    let mut failed = None;
    for backend in crate::backends::all() {
        if console.is_some_and(|wanted| wanted != backend.console()) || backend.catalogue_source().is_none() {
            continue;
        }
        match backend.refresh_catalogue(&app, &cancel).await {
            Ok(found) => count += found,
            Err(err) if err == "cancelled" => return Err(err),
            // One list failing is no reason to throw away the others.
            Err(err) => {
                failed.get_or_insert(err);
            }
        }
    }
    match failed {
        Some(err) if count == 0 => Err(err),
        _ => Ok(count),
    }
}

#[tauri::command]
pub fn cancel_compatibility(state: State<'_, InstallState>) {
    state.cancel_compat.store(true, Ordering::Relaxed);
}

/// The game's trophies, for its page. Off the window's thread, since a disc
/// image may be on a slow drive.
#[tauri::command]
pub async fn game_trophies(app: AppHandle, title_id: String) -> Result<crate::core::trophies::Trophies, String> {
    let (backend, game) = game_and_emulator(&app, &title_id)?;
    tauri::async_runtime::spawn_blocking(move || backend.trophies(&app, &game)).await.map_err(|e| e.to_string())
}

/// The picture a `trophy:` address names: "BLES01689.NPWR03657_00.12", the
/// game, the set and the trophy.
pub fn trophy_picture(app: &AppHandle, address: &str) -> Option<Vec<u8>> {
    let mut parts = address.split('.');
    let (title_id, set, trophy) = (parts.next()?, parts.next()?, parts.next()?.parse().ok()?);
    let (backend, game) = game_and_emulator(app, title_id).ok()?;
    backend.trophy_picture(app, &game, set, trophy)
}

#[tauri::command]
pub fn set_covers(app: AppHandle, on: bool) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.covers = on)
}

#[tauri::command]
pub fn set_rawg_key(app: AppHandle, key: String) -> Result<(), String> {
    let file = settings_path(&app)?;
    let key = key.trim().to_string();
    Settings::edit(&file, |settings| settings.rawg_key = (!key.is_empty()).then_some(key))
}

/// Looks up a cover for every game in the library. Each is asked about once,
/// found or not, so calling this again only asks about new games. The
/// library calls it whenever a game appears, so nothing is asked while
/// covers are off. One look-up at a time: a second waits for the first and
/// then finds its answers.
#[tauri::command]
pub async fn fetch_covers(app: AppHandle) -> Result<usize, String> {
    static LOOKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _turn = LOOKING.lock().await;
    let settings = Settings::load(&settings_path(&app)?);
    if !settings.covers {
        return Ok(0);
    }
    let key = settings
        .rawg_key
        .filter(|key| !key.is_empty())
        .ok_or("Add a RAWG key first.")?;
    let covers = omoio_data_dir(&app)?.join("covers");
    let games: Vec<(String, String, crate::core::console::Console)> = Library::load(&library_path(&app)?)
        .games()
        .iter()
        .map(|game| (game.title_id.clone(), game.title.clone(), game.console))
        .collect();

    let client = crate::net::client();
    let (client, key, covers) = (&client, &key, &covers);
    crate::covers::each(
        games,
        |(title_id, ..)| crate::covers::known(covers, title_id),
        |(title_id, title, console)| async move { crate::covers::fetch(client, key, covers, &title_id, &title, console).await },
        || {
            let _ = app.emit("library-changed", ());
        },
    )
    .await
}
