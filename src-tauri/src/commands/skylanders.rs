//! The player's own Skylanders: their files, pictures, upgrades and hats.

use crate::core::library::Library;
use crate::session::Session;
use std::path::Path;
use super::{game_and_emulator, library_path, off_the_window, omoio_data_dir};
use tauri::{AppHandle, Manager};

/// The user's figure files, the ones used lately first. With `playable`, only
/// those the running game reads, for the portal menu: a figure from a later
/// game does nothing in an earlier one, and Nintendo's SuperChargers figures
/// do nothing away from the Wii U and the Wii. A file the user brought is kept whatever
/// it is, so none of their own go missing, except a Creation Crystal, which
/// only Imaginators has a place for.
#[tauri::command]
pub async fn figures(app: AppHandle, playable: Option<bool>) -> Result<Vec<crate::portal_menu::Figure>, String> {
    off_the_window(move || read_figures(&app, playable.unwrap_or(false))).await
}

fn read_figures(app: &AppHandle, playable: bool) -> Vec<crate::portal_menu::Figure> {
    use crate::core::figures::{game_from_title, reads};
    use crate::core::vehicles::plays_on;
    let playing = playable.then(|| app.state::<Session>().playing()).flatten();
    let game = playing.as_ref().and_then(|playing| game_from_title(&playing.title));
    let console = playing.map(|playing| playing.console);
    crate::portal_menu::list(app)
        .into_iter()
        .filter(|figure| {
            if figure.brought && figure.kind != Some(crate::core::figures::Kind::Crystal) {
                return true;
            }
            let character = figure.id.zip(figure.variant);
            game.is_none_or(|game| character.is_none_or(|(id, variant)| reads(game, id, variant)))
                && console.is_none_or(|console| figure.id.is_none_or(|id| plays_on(console, id)))
        })
        .collect()
}

/// Trap Team's villains: which the user has caught, and the trap holding each.
#[tauri::command]
pub async fn villains(app: AppHandle) -> Result<Vec<crate::portal_menu::VillainState>, String> {
    off_the_window(move || crate::portal_menu::villains(&app)).await
}

/// Moves one of the user's saved figures to the Recycle Bin.
#[tauri::command]
pub fn delete_figure(app: AppHandle, path: String) -> Result<(), String> {
    crate::portal_menu::delete(&app, &path)
}

/// The earlier copies of one of the user's saved figures, the newest first.
#[tauri::command]
pub fn figure_copies(app: AppHandle, path: String) -> Result<Vec<crate::portal_menu::FigureCopy>, String> {
    crate::portal_menu::copies(&app, &path)
}

/// Puts an earlier copy of a saved figure back in its place. `left` is for one
/// that undoes a change.
#[tauri::command]
pub fn restore_figure(app: AppHandle, path: String, copy: String, left: Option<String>) -> Result<(), String> {
    crate::portal_menu::restore(&app, &path, &copy, left.as_deref())
}

/// The figures' pictures a game has so far: the running game's when no
/// title id is given, which is how the portal menu asks, and the base and
/// Toy Pad menus.
#[tauri::command]
pub async fn figure_pictures(
    app: AppHandle,
    title_id: Option<String>,
) -> Result<crate::figure_pictures::Pictures, String> {
    off_the_window(move || {
        let title_id = match title_id {
            Some(id) => id,
            None => app.state::<Session>().playing().ok_or("Start a game first.")?.title_id,
        };
        let library = Library::load(&library_path(&app)?);
        let game = library.games().iter().find(|game| game.title_id == title_id);
        crate::figure_pictures::pictures(&app, &title_id, game)
    })
    .await?
}

/// Reads the figures' pictures out of the user's own copy of the game.
/// Resolves to how many were kept, or, for a copy that can't be read as it
/// is, to what a temporary copy would take until `copy` says to make one.
#[tauri::command]
pub async fn get_figure_pictures(
    app: AppHandle,
    title_id: String,
    copy: Option<bool>,
) -> Result<crate::figure_pictures::Got, String> {
    let (backend, game) = game_and_emulator(&app, &title_id)?;
    crate::figure_pictures::get(app, backend, game, copy.unwrap_or(false)).await
}

/// The Skylanders the user has played, for their overview.
#[tauri::command]
pub async fn used_skylanders(app: AppHandle) -> Result<Vec<crate::portal_menu::UsedSkylander>, String> {
    off_the_window(move || crate::portal_menu::used_skylanders(&app)).await
}

/// One saved Skylander's upgrades by name, with their icons, each bought or
/// not. By its file, as `used_skylanders` gives it. `None` for one with no upgrades to show.
#[tauri::command]
pub async fn skylander_upgrades(app: AppHandle, path: String) -> Result<Option<crate::upgrades::SkylanderUpgrades>, String> {
    Ok(crate::upgrades::of(&omoio_data_dir(&app)?, Path::new(&path), crate::figure_pictures::READS_UPGRADES))
}

/// What every hat read from the user's games does, for the Skylanders page.
#[tauri::command]
pub async fn skylander_hats(app: AppHandle) -> Result<crate::hat_stats::Overview, String> {
    off_the_window(move || Ok(crate::hat_stats::overview(&omoio_data_dir(&app)?, crate::figure_pictures::READS_HATS))).await?
}

/// Which hats, trinkets and Legendary Treasures the player has in each of
/// their Skylanders games, from the games' own saves. `null` for a game whose
/// saves can't tell. `worn` is what their figures wear, which the page has
/// from `used_skylanders`: going through every figure file again for it took
/// as long as that did.
#[tauri::command]
pub async fn collected_hats(app: AppHandle, worn: crate::collected_hats::Worn) -> Result<Vec<crate::collected_hats::InGame>, String> {
    off_the_window(move || Ok(crate::collected_hats::of_library(&app, &Library::load(&library_path(&app)?), &worn))).await?
}

#[tauri::command]
pub fn stop_figure_pictures() {
    crate::figure_pictures::stop();
}

/// Every Skylanders figure and which of them are saved, for the Skylanders
/// page.
#[tauri::command]
pub async fn skylanders_collection(app: AppHandle) -> Result<crate::collection::Collection, String> {
    off_the_window(move || Ok(crate::collection::collect(&omoio_data_dir(&app)?))).await?
}
