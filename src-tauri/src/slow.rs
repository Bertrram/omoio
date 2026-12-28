//! "Runs slowly?": what can make one game lighter on this PC, in one place.
//! Everything on it is a setting, a pack or a fact Omoio has elsewhere too.
//! Here each is offered only where it would change something, one press
//! changes one thing, and what was there before is kept so it can be put
//! back.
//!
//! No row says a game gets faster: what holds it back may be the processor,
//! or the emulator itself. The sources for what a row does say:
//!
//! - Picture: "The base resolution is always 1280x720" and "Values below
//!   100% will usually not improve performance" (RPCS3, rpcs3qt/tooltips.h
//!   line 204, 127867be), "the lower the internal resolution, the better
//!   performance will be" (Dolphin, DolphinQt/Config/Graphics/
//!   EnhancementsWidget.cpp lines 445 on, 2609a).
//! - Stutter the first time: "Stuttering will occur during shader
//!   compilation" (Dolphin, GeneralWidget.cpp). RPCS3 makes what isn't in
//!   its cache as the game runs (tooltips.h lines 212 to 214).
//! - Power: Windows keeps a power mode for battery and one for plugged in
//!   (support.microsoft.com, "Change the power mode for your Windows PC").
//! - Each emulator's own settings: beside its `lighter`.
//!
//! All read on 25 December 2026. Not tried on a weak PC yet.

use crate::backends::EmulatorBackend;
use crate::commands::{compat_lists, game_and_emulator, library_path, off_the_window, settings_path};
use crate::core::catalogue::same_game;
use crate::core::community::{Pack, PackChange};
use crate::core::console::Console;
use crate::core::files::{change_list, read_list};
use crate::core::game_settings::{Chosen, GameSettings, Lighter, Setting};
use crate::core::import_warning::{better_version, Imported};
use crate::core::library::{Game, Library};
use crate::core::picture::Picture;
use crate::hardware::{self, Power};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use tauri::AppHandle;

const BACK: &str = "back";
const PUT_BACK: &str = "Put it back";
/// Cemu's own words for the same (backends/cemu).
const NOT_PLAYED_YET: &str = "Play this game once, and its settings can be changed here.";
/// What `Row::opens` holds for the game's settings.
const SETTINGS: &str = "settings";

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Row {
    /// Handed back to `slow_change` by a row with a button that opens
    /// nothing.
    pub id: String,
    pub name: String,
    /// What it is set to now, empty where there is nothing to say.
    pub now: String,
    pub text: String,
    /// Empty for a row that only tells.
    pub button: String,
    /// What the button opens in place of changing anything: "settings", or
    /// another game by its title id.
    pub opens: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Slow {
    /// Said above the rows for every game.
    pub about: String,
    pub rows: Vec<Row>,
    /// Said below them: why there is so little, or what to do if it all fails.
    pub note: String,
    /// How the change just made went.
    pub said: String,
}

/// One thing changed here, with what it was and what Omoio made it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Eased {
    /// The id of the row that changed it, which puts it back too.
    id: String,
    name: String,
    /// What it is set to since.
    now: String,
    what: What,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum What {
    /// One of the game's settings. `None` is left on default.
    Setting { key: String, had: Option<String>, put: Option<String> },
    /// A pack, switched off or with other choices made in it.
    Pack { had: PackChange, put: PackChange },
}

impl What {
    /// Whether it is still as Omoio put it. What can't be looked up now,
    /// such as a pack missing from the download, counts as it: nobody is
    /// known to have changed it, and putting it back says what is wrong.
    fn stands(&self, settings: Option<&GameSettings>, packs: &[Pack]) -> bool {
        match self {
            What::Setting { key, put, .. } => settings.is_none_or(|settings| settings.chosen.get(key) == put.as_ref()),
            What::Pack { had, put } => packs.iter().find(|pack| pack.id == put.id).is_none_or(|pack| {
                let ours = |(name, was): (&String, &String)| {
                    let to = put.choices.get(name);
                    to == Some(was) || choices_of(pack).get(name) == to
                };
                pack.on == put.on && (!put.on || had.choices.iter().all(ours))
            }),
        }
    }
}

fn choices_of(pack: &Pack) -> BTreeMap<String, String> {
    pack.choices.iter().map(|choice| (choice.name.clone(), choice.chosen.clone())).collect()
}

/// The pack as it was before Omoio changed it. In one that is still on, what
/// the player chose in it since, other than what Omoio changed, stays.
fn before(pack: Option<&Pack>, had: &PackChange, put: &PackChange) -> PackChange {
    let Some(pack) = pack.filter(|_| put.on) else {
        return had.clone();
    };
    let mut choices = choices_of(pack);
    choices.extend(had.choices.clone().into_iter().filter(|(name, was)| put.choices.get(name) != Some(was)));
    PackChange { choices, ..had.clone() }
}

/// What was changed in each game, by its title id. In a file of its own, as
/// an older Omoio drops what it doesn't know from settings.json.
type Kept = BTreeMap<String, Vec<Eased>>;

/// A row that can be pressed, and what pressing it does.
#[derive(Debug, Clone, PartialEq)]
struct Move {
    row: Row,
    eased: Eased,
    done: String,
}

/// Everything the rows are made from.
struct Now {
    emulator: &'static str,
    power: Power,
    settings: Option<GameSettings>,
    /// Why the settings can't be read, such as a game not played yet.
    unread: String,
    picture: Option<Picture>,
    lighter: Vec<Lighter>,
    pack: Option<(String, PackChange)>,
    /// The words, the version's console, and that version's title id where it
    /// is in the library.
    better: Option<(String, Console, Option<String>)>,
    /// What was changed here and still stands. One the player has changed
    /// since is theirs.
    eased: Vec<Eased>,
}

/// Held while what was changed here is looked at or changed, so nothing is
/// forgotten between being kept and being done.
static CHANGING: Mutex<()> = Mutex::new(());

/// What was changed in a game and still stands. The rest is forgotten, or it
/// would be put back over a value the player came to later by themselves.
fn standing(file: &Path, title_id: &str, stands: impl Fn(&What) -> bool) -> Vec<Eased> {
    let mut eased = read_list::<Kept>(file).ok().and_then(|mut kept| kept.remove(title_id)).unwrap_or_default();
    let had = eased.len();
    eased.retain(|eased| stands(&eased.what));
    if eased.len() < had {
        let _ = keep(file, title_id, eased.clone());
    }
    eased
}

fn still_eased(app: &AppHandle, backend: &dyn EmulatorBackend, game: &Game, settings: Option<&GameSettings>) -> Vec<Eased> {
    let Ok(file) = kept_path(app) else {
        return Vec::new();
    };
    let packs = std::cell::OnceCell::new();
    standing(&file, &game.title_id, |what| {
        let packs = match what {
            What::Pack { .. } => packs.get_or_init(|| backend.community_packs(app, &game.title_id, Some(game)).packs).as_slice(),
            What::Setting { .. } => &[],
        };
        what.stands(settings, packs)
    })
}

/// Called when the player has changed a game's settings or packs elsewhere in
/// Omoio.
pub fn changed_elsewhere(app: &AppHandle, backend: &dyn EmulatorBackend, game: &Game) {
    let _turn = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let known = kept_path(app).ok().and_then(|file| read_list::<Kept>(&file).ok()).is_some_and(|kept| kept.contains_key(&game.title_id));
    if known {
        still_eased(app, backend, game, backend.game_settings(app, game).ok().as_ref());
    }
}

/// Only with `CHANGING` held.
fn look(app: &AppHandle, backend: &'static dyn EmulatorBackend, game: &Game) -> Now {
    let (settings, unread) = match backend.game_settings(app, game) {
        Ok(settings) => (Some(settings), String::new()),
        Err(why) => (None, why),
    };
    let library = library_path(app).map(|file| Library::load(&file));
    // It is recommended for Omoio's menu, which a game on the player's own
    // portal doesn't use (`which_version::of_owned`).
    let own_portal = crate::own_portal::picked(app, &game.title_id);
    let better = (!own_portal).then(|| better_version(&Imported::of(game), &compat_lists(app))).flatten();
    let better = better.map(|(says, console)| {
        let is_it = |other: &&Game| other.console == console && other.is_set_up() && same_game(&other.title) == same_game(&game.title);
        let owned = library.iter().flat_map(|library| library.games()).find(is_it).map(|other| other.title_id.clone());
        (says, console, owned)
    });
    let eased = still_eased(app, backend, game, settings.as_ref());
    Now {
        emulator: backend.name(),
        power: hardware::power(),
        picture: hardware::screen(app).and_then(|screen| backend.picture(app, game, &screen)),
        lighter: settings.as_ref().map(|settings| backend.lighter(app, settings)).unwrap_or_default(),
        settings,
        unread,
        pack: backend.faster_pack(app, game),
        better,
        eased,
    }
}

/// The picture's row, and what its button does while it isn't at the
/// console's own size.
fn picture_row(picture: &Picture, settings: Option<&GameSettings>) -> Option<(Row, Option<Move>)> {
    let original = picture.choices.iter().find(|choice| choice.id == "original")?;
    let name = match picture.choices.iter().find(|choice| choice.value == picture.now).map(|choice| choice.id) {
        Some("original") => "Original",
        Some("fits") => "Fits your screen",
        Some("best") => "Best",
        _ => "Your own",
    };
    let mut row = Row {
        id: "picture".to_string(),
        name: "Picture".to_string(),
        now: format!("{name}, {}", picture.now_size),
        ..Row::default()
    };
    if picture.now == original.value {
        row.text = "This is the lightest one.".to_string();
        return Some((row, None));
    }
    let height = |size: &str| size.rsplit(' ').next().and_then(|lines| lines.parse::<u32>().ok());
    if height(&picture.now_size) < height(&original.size) {
        row.text = "This is smaller than Original already.".to_string();
        return Some((row, None));
    }
    row.text = format!("At {} the graphics card has less to draw. The picture gets softer.", original.size);
    let what = match &picture.key {
        None => {
            let (had, put) = picture.to_original.clone()?;
            What::Pack { had, put }
        }
        Some(key) => {
            let settings = settings?;
            let had = settings.chosen.get(key).cloned();
            // A size set in the emulator that its settings here don't have
            // couldn't be put back, so it is the player's to change.
            let known = settings.options.iter().any(|option| {
                option.key == *key && (option.choices.is_empty() || option.choices.contains(&picture.now.as_str()))
            });
            if had.is_none() && !known {
                row.button = "Open game settings".to_string();
                row.opens = SETTINGS.to_string();
                return Some((row, None));
            }
            What::Setting { key: key.clone(), had, put: (original.value != picture.standard).then(|| original.value.clone()) }
        }
    };
    row.button = "Use Original".to_string();
    let size = format!("Original, {}", original.size);
    let done = format!("The picture is now {size}.");
    let eased = Eased { id: row.id.clone(), name: row.name.clone(), now: size, what };
    Some((row.clone(), Some(Move { row, eased, done })))
}

fn pack_move(name: &str, pack: &PackChange) -> Move {
    let id = format!("pack:{}", pack.id);
    let put = PackChange { on: false, ..pack.clone() };
    Move {
        eased: Eased { id: id.clone(), name: name.to_string(), now: "Off".to_string(), what: What::Pack { had: pack.clone(), put } },
        row: Row {
            id,
            name: "More frames a second".to_string(),
            now: name.to_string(),
            text: "More frames are more work for the PC. Without this pack the game runs as it was made.".to_string(),
            button: "Switch it off".to_string(),
            ..Row::default()
        },
        done: "The pack is off.".to_string(),
    }
}

fn setting_move(lighter: &Lighter, chosen: &Chosen) -> Move {
    Move {
        row: Row {
            id: lighter.id.to_string(),
            name: lighter.name.to_string(),
            now: lighter.now.to_string(),
            text: lighter.text.to_string(),
            button: lighter.button.to_string(),
            ..Row::default()
        },
        eased: Eased {
            id: lighter.id.to_string(),
            name: lighter.name.to_string(),
            now: lighter.to.to_string(),
            what: What::Setting {
                key: lighter.key.clone(),
                had: chosen.get(&lighter.key).cloned(),
                put: Some(lighter.to.to_string()),
            },
        },
        done: lighter.done.to_string(),
    }
}

impl Now {
    fn chosen(&self) -> Chosen {
        self.settings.as_ref().map(|settings| settings.chosen.clone()).unwrap_or_default()
    }

    fn moves(&self) -> Vec<Move> {
        let picture = self.picture.as_ref().and_then(|picture| picture_row(picture, self.settings.as_ref())?.1);
        let pack = self.pack.as_ref().map(|(name, pack)| pack_move(name, pack));
        let chosen = self.chosen();
        picture.into_iter().chain(pack).chain(self.lighter.iter().map(|lighter| setting_move(lighter, &chosen))).collect()
    }

    /// The picture and processor settings the player changed for this game,
    /// less those with a row of their own and those changed here. One set to
    /// what every game has isn't a change.
    fn own_settings(&self) -> Vec<&Setting> {
        let Some(settings) = &self.settings else {
            return Vec::new();
        };
        let has_row = |key: &str| {
            self.picture.as_ref().is_some_and(|picture| picture.key.as_deref() == Some(key))
                || self.lighter.iter().any(|lighter| lighter.key == key)
                || self.eased.iter().any(|eased| matches!(&eased.what, What::Setting { key: ours, .. } if ours == key))
        };
        let counts = |group: &str| ["Video", "Core", "Graphics", "CPU"].contains(&group.split(" / ").next().unwrap_or_default());
        settings
            .options
            .iter()
            .filter(|option| counts(&option.group) && !has_row(&option.key) && !settings.reasons.contains_key(&option.key))
            .filter(|option| settings.chosen.get(&option.key).is_some_and(|value| *value != option.default))
            .collect()
    }

    fn answer(&self, said: String) -> Slow {
        let tells = |id: &str, name: &str, text: &str| Row { id: id.into(), name: name.into(), text: text.into(), ..Row::default() };
        let mut rows = Vec::new();
        if self.power.on_battery {
            rows.push(tells("battery", "This PC is running on battery", "Many laptops are slower on battery. Plug it in if you can."));
        }
        if self.power.saving {
            #[cfg(windows)]
            let saver = tells("saver", "Energy saver is on in Windows", "Windows is saving power. Switch it off while you play.");
            #[cfg(target_os = "linux")]
            let saver = tells("saver", "Power saver is on", "This computer is saving power. Switch it off while you play.");
            rows.push(saver);
        }
        let moves = self.moves();
        let picture = self.picture.as_ref().and_then(|picture| picture_row(picture, self.settings.as_ref()));
        rows.extend(picture.map(|(row, _)| row));
        rows.extend(moves.iter().map(|each| &each.row).filter(|row| row.id != "picture").cloned());
        // One that isn't a pack's is changed where it was picked.
        let picked = self.settings.as_ref().and_then(|settings| settings.smooth.as_ref()?.now).filter(|rate| *rate >= 60);
        if let (Some(rate), None) = (picked, &self.pack) {
            rows.push(Row {
                now: rate.to_string(),
                button: "Open game settings".to_string(),
                opens: SETTINGS.to_string(),
                ..tells("frames", "More frames a second", "More frames are more work for the PC. At Original the game runs as it was made.")
            });
        }
        for eased in &self.eased {
            match rows.iter_mut().find(|row| row.id == eased.id) {
                Some(row) if row.button.is_empty() => row.button = PUT_BACK.to_string(),
                Some(_) => {}
                None => rows.push(Row {
                    now: eased.now.clone(),
                    button: PUT_BACK.to_string(),
                    ..tells(&eased.id, &eased.name, "You changed this here.")
                }),
            }
        }
        if let Some((says, console, owned)) = &self.better {
            let button = owned.as_ref().map(|_| format!("Open the {} version", console.short())).unwrap_or_default();
            rows.push(Row { button, opens: owned.clone().unwrap_or_default(), ..tells("version", "Another version", says) });
        }
        let own = self.own_settings();
        if !own.is_empty() {
            let names = own.iter().map(|option| option.label.as_str()).collect::<Vec<_>>().join(", ");
            // Big Picture's settings leave those out.
            let text = if own.iter().any(|option| !option.common) {
                format!("{names}. If the game ran better before you changed these, change them back. Some are under Advanced in Game settings on the desktop.")
            } else {
                format!("{names}. If the game ran better before you changed these, change them back.")
            };
            rows.push(Row {
                now: format!("{} changed", own.len()),
                button: "Open game settings".to_string(),
                opens: SETTINGS.to_string(),
                ..tells("own", "Settings you changed", &text)
            });
        }
        if self.eased.len() > 1 {
            rows.push(Row {
                button: "Put everything back".to_string(),
                ..tells(BACK, "Everything changed here", "Each goes back to what it was before.")
            });
        }
        let note = if !self.unread.is_empty() {
            self.unread.as_str()
        } else if self.settings.as_ref().is_some_and(|settings| settings.options.is_empty()) {
            // RPCS3 has none before its first start, nor has a Wii U disc
            // image.
            NOT_PLAYED_YET
        } else if !moves.is_empty() {
            ""
        } else if rows.iter().any(|row| row.id != "picture" || !row.button.is_empty()) {
            "If none of this helps, save a report under Logs in Omoio's settings on the desktop, and share it on Omoio's Discord."
        } else {
            "Omoio has nothing more to offer here. If the game still runs slowly, save a report under Logs in Omoio's settings on the desktop, and share it on Omoio's Discord."
        };
        let note = note.to_string();
        let emulator = self.emulator;
        Slow {
            about: format!("A game can stutter the first time it shows something new, while {emulator} prepares the graphics for it. That gets better as you play."),
            rows,
            note,
            said,
        }
    }
}

fn put(chosen: &mut Chosen, key: &str, value: Option<&String>) {
    match value {
        Some(value) => chosen.insert(key.to_string(), value.clone()),
        None => chosen.remove(key),
    };
}

fn kept_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(settings_path(app)?.with_file_name("eased.json"))
}

fn keep(file: &Path, title_id: &str, list: Vec<Eased>) -> Result<(), String> {
    change_list(file, |kept: &mut Kept| {
        match list.is_empty() {
            true => kept.remove(title_id),
            false => kept.insert(title_id.to_string(), list),
        };
        true
    })
    .map_err(|_| "Omoio couldn't keep what this was set to, so nothing was changed. Try again in a moment.".to_string())
}

fn ease(app: &AppHandle, backend: &dyn EmulatorBackend, game: &Game, now: &Now, what: &What) -> Result<(), String> {
    match what {
        What::Setting { key, put: value, .. } => {
            let mut chosen = now.chosen();
            put(&mut chosen, key, value.as_ref());
            backend.set_game_settings(app, game, &chosen)
        }
        What::Pack { put, .. } => backend.set_community_pack(app, game, put),
    }
}

fn undo(app: &AppHandle, backend: &dyn EmulatorBackend, game: &Game, what: &What) -> Result<(), String> {
    match what {
        What::Setting { key, had, .. } => {
            let mut chosen = backend.game_settings(app, game)?.chosen;
            put(&mut chosen, key, had.as_ref());
            backend.set_game_settings(app, game, &chosen)
        }
        What::Pack { had, put } => {
            let packs = backend.community_packs(app, &game.title_id, Some(game)).packs;
            let pack = packs.iter().find(|pack| pack.id == had.id);
            backend.set_community_pack(app, game, &before(pack, had, put))
        }
    }
}

fn change(app: &AppHandle, title_id: &str, id: &str) -> Result<Slow, String> {
    let _turn = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let (backend, game) = game_and_emulator(app, title_id)?;
    let file = kept_path(app)?;
    let now = look(app, backend, &game);
    let mut list = now.eased.clone();
    // What is put back is forgotten. Where that fails it no longer stands,
    // so it isn't offered again.
    let mut put_back = |eased: &Eased| {
        undo(app, backend, &game, &eased.what)?;
        list.retain(|had| had.id != eased.id);
        let _ = keep(&file, title_id, list.clone());
        Ok::<(), String>(())
    };
    let said = if id == BACK {
        // One that fails keeps its row, and the rest are put back.
        let failed = now.eased.iter().filter_map(|eased| put_back(eased).err()).last();
        failed.unwrap_or_else(|| "Everything changed here is back as it was.".to_string())
    } else if let Some(Move { eased, done, .. }) = now.moves().into_iter().find(|each| each.row.id == id) {
        list.retain(|had| had.id != eased.id);
        list.push(eased.clone());
        keep(&file, title_id, list)?;
        if let Err(why) = ease(app, backend, &game, &now, &eased.what) {
            let _ = keep(&file, title_id, now.eased);
            return Err(why);
        }
        done
    } else if let Some(eased) = now.eased.iter().find(|eased| eased.id == id) {
        put_back(eased)?;
        "That is back as it was.".to_string()
    } else {
        // Gone when it was changed meanwhile, which the new rows show.
        String::new()
    };
    Ok(look(app, backend, &game).answer(said))
}

#[tauri::command]
pub async fn slow_steps(app: AppHandle, title_id: String) -> Result<Slow, String> {
    off_the_window(move || {
        let _turn = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
        let (backend, game) = game_and_emulator(&app, &title_id)?;
        Ok(look(&app, backend, &game).answer(String::new()))
    })
    .await?
}

/// Does what the button of the row with this id says, and answers with the
/// rows as they are after it.
#[tauri::command]
pub async fn slow_change(app: AppHandle, title_id: String, id: String) -> Result<Slow, String> {
    off_the_window(move || change(&app, &title_id, &id)).await?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::community::PackChoice;
    use crate::core::picture::PictureChoice;

    const SCALE: &str = "Video\nResolution Scale";

    fn option(key: &str, label: &str, default: &str, choices: &'static [&'static str]) -> Setting {
        let (group, name) = key.rsplit_once('\n').unwrap();
        Setting {
            key: key.to_string(),
            group: group.replace('\n', " / "),
            name: name.to_string(),
            label: label.to_string(),
            hint: String::new(),
            kind: String::new(),
            choices,
            default: default.to_string(),
            min: 0,
            max: 0,
            common: true,
        }
    }

    fn chosen(pairs: &[(&str, &str)]) -> Chosen {
        pairs.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect()
    }

    fn picture(key: Option<&str>, standard: &str, now: &str) -> Picture {
        let choice = |id, value: &str, size: &str| PictureChoice {
            id,
            value: value.into(),
            size: size.into(),
            hint: String::new(),
            what: String::new(),
        };
        let lines = now.parse::<u32>().unwrap() * 720 / 100;
        Picture {
            key: key.map(str::to_string),
            standard: standard.into(),
            now: now.into(),
            now_size: format!("{} x {lines}", lines * 16 / 9),
            choices: vec![choice("original", "100", "1280 x 720"), choice("fits", "200", "2560 x 1440")],
            to_original: None,
        }
    }

    fn change_of(id: &str, on: bool, choices: &[(&str, &str)]) -> PackChange {
        PackChange { id: id.into(), on, choices: chosen(choices) }
    }

    fn pack_as(change: &PackChange) -> Pack {
        let choice = |(name, chosen): (&String, &String)| PackChoice { name: name.clone(), options: Vec::new(), chosen: chosen.clone() };
        Pack {
            id: change.id.clone(),
            name: "A pack".into(),
            kind: "Mods".into(),
            about: String::new(),
            by: String::new(),
            on: change.on,
            applies: true,
            needs: None,
            on_because: None,
            warning: None,
            added: false,
            choices: change.choices.iter().map(choice).collect(),
        }
    }

    fn now(own: &[(&str, &str)], picture: Option<Picture>) -> Now {
        let options = vec![
            option(SCALE, "Resolution scale", "200", &[]),
            option("Video\nVSync Mode", "VSync", "Disabled", &[]),
            option("Video\nVulkan\nAdapter", "Adapter", "", &[]),
            option("Video\nWrite Color Buffers", "Write colour buffers", "false", &[]),
            option("Audio\nMaster Volume", "Volume", "100", &[]),
            option("Controls\nGamePad", "GamePad", "", &[]),
        ];
        Now {
            emulator: "RPCS3",
            power: Power::default(),
            settings: Some(GameSettings {
                emulator: "RPCS3".to_string(),
                options,
                chosen: chosen(own),
                reasons: [("Video\nWrite Color Buffers".to_string(), "It fixes the game.".to_string())].into(),
                omoio_defaults: Vec::new(),
                common_groups: Vec::new(),
                picture: None,
                smooth: None,
            }),
            unread: String::new(),
            picture,
            lighter: Vec::new(),
            pack: None,
            better: None,
            eased: Vec::new(),
        }
    }

    fn row(answer: &Slow, id: &str) -> Row {
        answer.rows.iter().find(|row| row.id == id).cloned().unwrap_or_else(|| panic!("no {id}: {:?}", answer.rows))
    }

    /// Presses a row, and gives the settings after it and the memory of it.
    fn press(now: &Now, id: &str) -> (Chosen, Eased) {
        let eased = now.moves().into_iter().find(|each| each.row.id == id).unwrap().eased;
        let mut after = now.chosen();
        let What::Setting { key, put: value, .. } = &eased.what else { panic!("not a setting") };
        put(&mut after, key, value.as_ref());
        (after, eased)
    }

    /// The settings as they are after putting that back.
    fn back(mut after: Chosen, eased: &Eased) -> Chosen {
        let What::Setting { key, had, .. } = &eased.what else { panic!("not a setting") };
        put(&mut after, key, had.as_ref());
        after
    }

    fn stands(after: &Chosen, eased: &Eased) -> bool {
        let settings = GameSettings { chosen: after.clone(), ..now(&[], None).settings.unwrap() };
        eased.what.stands(Some(&settings), &[])
    }

    #[test]
    fn the_picture_goes_to_original_and_back_to_exactly_what_it_was() {
        for own in [&[][..], &[(SCALE, "150")], &[(SCALE, "150"), ("Video\nVSync Mode", "Full")], &[("Audio\nMaster Volume", "50")]] {
            let scale = chosen(own).get(SCALE).cloned().unwrap_or("200".into());
            let before = now(own, Some(picture(Some(SCALE), "200", &scale)));
            let (after, eased) = press(&before, "picture");
            assert_eq!(after.get(SCALE).map(String::as_str), Some("100"));
            assert!(stands(&after, &eased));
            assert_eq!(back(after, &eased), chosen(own));
        }
    }

    #[test]
    fn original_is_no_setting_where_it_is_what_the_game_has_without_one() {
        let (after, eased) = press(&now(&[(SCALE, "300")], Some(picture(Some(SCALE), "100", "300"))), "picture");
        assert_eq!(after, Chosen::new());
        assert!(stands(&after, &eased));
        assert_eq!(back(after, &eased), chosen(&[(SCALE, "300")]));
    }

    #[test]
    fn what_the_player_changed_since_is_theirs() {
        let (mut after, eased) = press(&now(&[], Some(picture(Some(SCALE), "200", "200"))), "picture");
        after.insert(SCALE.to_string(), "150".to_string());
        assert!(!stands(&after, &eased));

        let (had, put) = (change_of("size", true, &[("Size", "4K"), ("Shadows", "Low")]), change_of("size", true, &[("Size", "720p"), ("Shadows", "Low")]));
        let sized = What::Pack { had: had.clone(), put: put.clone() };
        let stands = |pack: &PackChange| sized.stands(None, &[pack_as(pack)]);
        assert!(stands(&put));
        assert!(!stands(&change_of("size", true, &[("Size", "1080p"), ("Shadows", "Low")])));
        assert!(!stands(&change_of("size", false, &[("Size", "720p"), ("Shadows", "Low")])));
        // A choice Omoio didn't touch stays as the player made it since.
        let since = change_of("size", true, &[("Size", "720p"), ("Shadows", "High")]);
        assert!(stands(&since));
        assert_eq!(before(Some(&pack_as(&since)), &had, &put), change_of("size", true, &[("Size", "4K"), ("Shadows", "High")]));
        // Missing from the download, it is kept until it is there again.
        assert!(sized.stands(None, &[]));
        assert_eq!(before(None, &had, &put), had);
    }

    #[test]
    fn what_the_player_changed_is_forgotten_even_when_they_come_back_to_it() {
        let file = std::env::temp_dir().join(format!("omoio-eased-{}.json", std::process::id()));
        let (after, eased) = press(&now(&[], Some(picture(Some(SCALE), "200", "200"))), "picture");
        keep(&file, "A", vec![eased.clone()]).unwrap();
        keep(&file, "B", vec![eased.clone()]).unwrap();
        let look = |title: &str, chosen: &Chosen| standing(&file, title, |what| stands(chosen, &Eased { what: what.clone(), ..eased.clone() }));
        assert_eq!(look("A", &after), [eased.clone()]);
        let mut own = after.clone();
        own.insert(SCALE.to_string(), "150".to_string());
        assert!(look("A", &own).is_empty());
        assert!(look("A", &after).is_empty(), "the player's own by now");
        assert_eq!(look("B", &after), [eased.clone()], "another game keeps its own");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn a_step_that_is_done_cant_be_pressed_again() {
        let done = now(&[(SCALE, "100")], Some(picture(Some(SCALE), "200", "100")));
        assert!(done.moves().is_empty(), "so Omoio's own value is never kept as the player's");
        let answer = done.answer(String::new());
        let row = row(&answer, "picture");
        assert_eq!((row.now.as_str(), row.text.as_str(), row.button.as_str()), ("Original, 1280 x 720", "This is the lightest one.", ""));
        assert!(answer.note.starts_with("Omoio has nothing more to offer here."));
        // Half the size, which only the player can have set.
        let half = now(&[(SCALE, "50")], Some(picture(Some(SCALE), "200", "50")));
        assert!(half.moves().is_empty());
    }

    #[test]
    fn a_size_that_couldnt_be_put_back_is_left_to_game_settings() {
        let mut far = now(&[], Some(picture(Some(SCALE), "900", "900")));
        far.settings.as_mut().unwrap().options[0].choices = &["100", "200"];
        assert!(far.moves().is_empty());
        assert_eq!(row(&far.answer(String::new()), "picture").opens, SETTINGS);
    }

    #[test]
    fn a_game_without_a_picture_to_choose_gets_no_row_for_it() {
        // LittleBigPlanet 3, whose scale Omoio holds.
        let answer = now(&[], None).answer(String::new());
        assert!(answer.rows.is_empty(), "{:?}", answer.rows);
        assert!(!answer.note.is_empty());
    }

    #[test]
    fn a_picture_too_large_for_a_small_card_can_be_made_original() {
        let mut large = picture(Some(SCALE), "100", "200");
        large.choices.truncate(1);
        let small = now(&[(SCALE, "200")], Some(large));
        let row = row(&small.answer(String::new()), "picture");
        assert_eq!((row.now.as_str(), row.button.as_str()), ("Your own, 2560 x 1440", "Use Original"));
    }

    #[test]
    fn a_picture_that_isnt_a_setting_is_kept_as_its_pack() {
        let (had, put) = (change_of("size", true, &[("", "4K")]), change_of("size", true, &[("", "720p")]));
        let to_original = Some((had.clone(), put.clone()));
        let mut wii_u = now(&[], Some(Picture { to_original, ..picture(None, "100", "200") }));
        wii_u.settings = None;
        let step = wii_u.moves().remove(0);
        assert_eq!(step.eased.what, What::Pack { had, put });
        assert_eq!(step.done, "The picture is now Original, 1280 x 720.");
        assert_eq!(step.row.now, "Fits your screen, 2560 x 1440");
    }

    #[test]
    fn a_pack_is_kept_with_the_choices_made_in_it() {
        let choices: BTreeMap<String, String> = [("FPS".to_string(), "90 FPS".to_string())].into();
        let mut game = now(&[], None);
        game.pack = Some(("Unlock FPS".into(), PackChange { id: "fps".into(), on: true, choices: choices.clone() }));
        let step = game.moves().remove(0);
        let had = PackChange { id: "fps".into(), on: true, choices };
        assert_eq!(step.eased.what, What::Pack { had: had.clone(), put: change_of("fps", false, &[("FPS", "90 FPS")]) });
        assert_eq!(row(&game.answer(String::new()), "pack:fps").now, "Unlock FPS");
        // Off, whatever its choices then are, and back on with its own.
        let off = pack_as(&change_of("fps", false, &[("FPS", "60 FPS")]));
        assert!(step.eased.what.stands(None, std::slice::from_ref(&off)));
        assert_eq!(before(Some(&off), &had, &change_of("fps", false, &[])), had);
    }

    #[test]
    fn each_thing_changed_here_has_its_own_way_back() {
        let mut game = now(&[(SCALE, "100")], Some(picture(Some(SCALE), "200", "100")));
        let scale = What::Setting { key: SCALE.into(), had: None, put: Some("100".into()) };
        game.eased.push(Eased { id: "picture".into(), name: "Picture".into(), now: "Original, 1280 x 720".into(), what: scale });
        let answer = game.answer(String::new());
        assert_eq!(row(&answer, "picture").button, PUT_BACK, "on the row it has already");
        assert_eq!(answer.rows.len(), 1);
        assert!(answer.note.starts_with("If none of this helps"), "{}", answer.note);

        let fps = What::Pack { had: change_of("fps", true, &[]), put: change_of("fps", false, &[]) };
        game.eased.push(Eased { id: "pack:fps".into(), name: "Unlock FPS".into(), now: "Off".into(), what: fps });
        let answer = game.answer(String::new());
        let off = row(&answer, "pack:fps");
        assert_eq!((off.name.as_str(), off.now.as_str(), off.button.as_str()), ("Unlock FPS", "Off", PUT_BACK));
        assert_eq!(row(&answer, BACK).button, "Put everything back");
        // As it is kept in the file.
        let kept: Kept = [("BLES00001".to_string(), game.eased)].into();
        assert_eq!(serde_json::from_slice::<Kept>(&serde_json::to_vec(&kept).unwrap()).unwrap(), kept);
    }

    #[test]
    fn only_the_players_own_picture_and_processor_settings_are_named() {
        let own = [
            (SCALE, "150"),
            ("Video\nVSync Mode", "Full"),
            ("Video\nVulkan\nAdapter", "A card"),
            ("Video\nWrite Color Buffers", "true"),
            ("Audio\nMaster Volume", "50"),
            ("Controls\nGamePad", "Player 2"),
        ];
        let mut game = now(&own, Some(picture(Some(SCALE), "200", "150")));
        let answer = game.answer(String::new());
        let named = row(&answer, "own");
        assert_eq!((named.now.as_str(), named.text.as_str()), ("2 changed", "VSync, Adapter. If the game ran better before you changed these, change them back."));
        assert_eq!(named.opens, SETTINGS);
        // One that Big Picture doesn't show is said to be on the desktop.
        game.settings.as_mut().unwrap().options[2].common = false;
        assert!(row(&game.answer(String::new()), "own").text.ends_with("under Advanced in Game settings on the desktop."));
        // Not one Omoio changed here, nor one set to what every game has.
        game.eased = vec![Eased {
            id: "vsync".into(),
            name: "VSync".into(),
            now: "Full".into(),
            what: What::Setting { key: "Video\nVSync Mode".into(), had: None, put: Some("Full".into()) },
        }];
        let named: Vec<&str> = game.own_settings().iter().map(|option| option.label.as_str()).collect();
        assert_eq!(named, ["Adapter"]);
        assert_eq!(row(&game.answer(String::new()), "vsync").now, "Full");
        assert!(now(&[("Video\nVSync Mode", "Disabled")], None).own_settings().is_empty());
    }

    #[test]
    fn another_version_is_opened_only_where_there_is_one() {
        let mut game = now(&[], None);
        game.better = Some(("The Wii U version is rated Playable in Cemu.".into(), Console::WiiU, None));
        assert_eq!(row(&game.answer(String::new()), "version").button, "");
        game.better.as_mut().unwrap().2 = Some("WUD87E51FD0F7F95".into());
        let there = row(&game.answer(String::new()), "version");
        assert_eq!((there.button.as_str(), there.opens.as_str()), ("Open the Wii U version", "WUD87E51FD0F7F95"));
    }

    #[test]
    fn a_pc_on_battery_is_told_so_first() {
        let mut game = now(&[], Some(picture(Some(SCALE), "200", "200")));
        game.power = Power { on_battery: true, saving: true };
        let ids: Vec<String> = game.answer(String::new()).rows.into_iter().map(|row| row.id).collect();
        assert_eq!(ids, ["battery", "saver", "picture"]);
        // Told to plug it in, nobody is told there is nothing to do.
        game.picture = None;
        assert!(game.answer(String::new()).note.starts_with("If none of this helps"));
    }

    #[test]
    fn a_game_not_played_yet_says_why_there_is_so_little() {
        let mut game = now(&[], None);
        game.settings = None;
        game.unread = "Play this game once, and its settings can be changed here.".into();
        assert_eq!(game.answer(String::new()).note, game.unread);
        // RPCS3 and Cemu answer with none instead.
        let mut game = now(&[], None);
        game.settings.as_mut().unwrap().options.clear();
        assert_eq!(game.answer(String::new()).note, NOT_PLAYED_YET);
    }
}
