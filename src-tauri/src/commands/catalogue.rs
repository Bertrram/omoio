//! The catalogue of games there are, whether the player has them or not.

use crate::core::library::{Game, Library};
use crate::core::settings::Settings;
use super::{library_path, off_the_window, omoio_data_dir, settings_path};
use tauri::AppHandle;

/// Notes down a game the user says they own, without files behind it yet.
///
/// Nothing is downloaded and nothing is looked for. It is a placeholder that
/// says what to do next, which is to import the game's own files.
#[tauri::command]
pub fn add_to_library(
    app: AppHandle,
    console: crate::core::console::Console,
    title_id: String,
    title: String,
) -> Result<(), String> {
    if !crate::core::library::is_plain_id(&title_id) {
        return Err("Couldn't add that game.".to_string());
    }
    Library::edit(&library_path(&app)?, |library| {
        if library.games().iter().any(|g| g.title_id == title_id) {
            return Err("That game is already in your library.".into());
        }
        library.upsert(Game::not_set_up(console, title_id, title));
        Ok(())
    })
}

/// Which version of each toy game to play, for set-up.
#[tauri::command]
pub fn toy_versions() -> Vec<crate::core::which_version::Suggestion> {
    crate::core::which_version::suggestions()
}

#[derive(serde::Serialize)]
pub struct CatalogueConsole {
    pub console: crate::core::console::Console,
    pub name: &'static str,
}

#[derive(serde::Serialize)]
pub struct CatalogueSource {
    pub label: &'static str,
    pub url: &'static str,
}

#[derive(serde::Serialize)]
pub struct CatalogueView {
    /// False until at least one console's list has been downloaded.
    pub have_list: bool,
    /// Every console Omoio runs, to choose between.
    pub consoles: Vec<CatalogueConsole>,
    /// Consoles whose list has not been downloaded yet.
    pub missing: Vec<crate::core::console::Console>,
    pub total: usize,
    pub shown: Vec<crate::core::catalogue::Listing>,
    /// Who published the lists on screen, for the credit under them.
    pub sources: Vec<CatalogueSource>,
}

/// Every console's list, put together and narrowed by the filter.
#[tauri::command]
pub async fn catalogue(app: AppHandle, filter: crate::core::catalogue::Filter) -> Result<CatalogueView, String> {
    off_the_window(move || narrowed(&app, &filter)).await?
}

fn narrowed(app: &AppHandle, filter: &crate::core::catalogue::Filter) -> Result<CatalogueView, String> {
    use crate::core::catalogue::{fold, group, pick};

    let mut entries = Vec::new();
    let mut consoles = Vec::new();
    let mut missing = Vec::new();
    let mut sources = Vec::new();
    // An emulator with no list Omoio may use is left out altogether.
    for backend in crate::backends::all() {
        let Some((label, url)) = backend.catalogue_source() else {
            continue;
        };
        consoles.push(CatalogueConsole {
            console: backend.console(),
            name: backend.console().short(),
        });
        match backend.catalogue(app) {
            Some(found) => {
                entries.extend(found);
                sources.push(CatalogueSource { label, url });
            }
            None => missing.push(backend.console()),
        }
    }

    let (total, mut shown) = pick(group(entries), filter);

    // A game counts as owned through any of its releases, or by its name
    // where the list carries no ids.
    let library = Library::load(&library_path(app)?);
    for listing in &mut shown {
        listing.features = crate::backends::for_console(listing.console)
            .map(|backend| backend.features())
            .unwrap_or_default();
        let name = fold(&listing.name);
        listing.owned = library.games().iter().any(|game| {
            game.console == listing.console
                && (listing.releases.iter().any(|r| r.title_id == game.title_id)
                    || fold(&game.title) == name)
        });
    }

    Ok(CatalogueView {
        have_list: !sources.is_empty(),
        consoles,
        missing,
        total,
        shown,
        sources,
    })
}

/// A cover for one catalogue game, fetched if it has not been asked about
/// before. Nothing when covers are off, there is no key, or RAWG had none.
#[tauri::command]
pub async fn catalogue_cover(
    app: AppHandle,
    key: String,
    name: String,
    console: crate::core::console::Console,
) -> Option<String> {
    let settings = Settings::load(&settings_path(&app).ok()?);
    if !settings.covers {
        return None;
    }
    let rawg_key = settings.rawg_key.filter(|k| !k.is_empty())?;
    let covers = omoio_data_dir(&app).ok()?.join("covers");
    let client = crate::net::client();
    // One already here shows though RAWG couldn't be asked about it again.
    let _ = crate::covers::fetch(&client, &rawg_key, &covers, &key, &name, console).await;
    Some(crate::covers::cached(&covers, &key)?.to_string_lossy().into_owned())
}
