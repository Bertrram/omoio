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
use crate::core::community::PackChange;
use crate::core::console::Console;
use crate::core::files::{change_list, read_list};
use crate::core::game_settings::{Chosen, GameSettings, Lighter};
use crate::core::import_warning::{better_version, Imported};
use crate::core::library::{Game, Library};
use crate::core::picture::Picture;
use crate::hardware::{self, Power};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use tauri::AppHandle;

const BACK: &str = "back";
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
    /// Said below them: why there is so little, or that nothing is left.
    pub note: String,
    /// How the change just made went.
    pub said: String,
}

/// One thing changed here, with what it was and what Omoio made it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Eased {
    name: String,
    what: What,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum What {
    /// One of the game's settings. `None` is left on default.
    Setting { key: String, had: Option<String>, put: Option<String> },
    /// The picture, where it isn't one of them.
    Picture { had: String, put: String },
    /// A pack that was on with these choices, and is off.
    Pack { id: String, choices: BTreeMap<String, String> },
}

impl Eased {
    fn is_same_thing(&self, other: &Eased) -> bool {
        match (&self.what, &other.what) {
            (What::Setting { key, .. }, What::Setting { key: other, .. }) => key == other,
            (What::Picture { .. }, What::Picture { .. }) => true,
            (What::Pack { id, .. }, What::Pack { id: other, .. }) => id == other,
            _ => false,
        }
    }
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
    eased: Vec<Eased>,
}

fn look(app: &AppHandle, backend: &'static dyn EmulatorBackend, game: &Game) -> Now {
    let (settings, unread) = match backend.game_settings(app, game) {
        Ok(settings) => (Some(settings), String::new()),
        Err(why) => (None, why),
    };
    let library = library_path(app).map(|file| Library::load(&file));
    let better = better_version(&Imported::of(game), &compat_lists(app)).map(|(says, console)| {
        let is_it = |other: &&Game| other.console == console && other.is_set_up() && same_game(&other.title) == same_game(&game.title);
        let owned = library.iter().flat_map(|library| library.games()).find(is_it).map(|other| other.title_id.clone());
        (says, console, owned)
    });
    Now {
        emulator: backend.name(),
        power: hardware::power(),
        picture: hardware::screen(app).and_then(|screen| backend.picture(app, game, &screen)),
        lighter: settings.as_ref().map(|settings| backend.lighter(app, settings)).unwrap_or_default(),
        settings,
        unread,
        pack: backend.faster_pack(app, game),
        better,
        eased: kept_path(app).ok().and_then(|file| read_list::<Kept>(&file).ok()?.remove(&game.title_id)).unwrap_or_default(),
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
        None => What::Picture { had: picture.now.clone(), put: original.value.clone() },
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
    let done = format!("The picture is now Original, {}.", original.size);
    Some((row.clone(), Some(Move { eased: Eased { name: row.name.clone(), what }, row, done })))
}

fn pack_move(name: &str, pack: &PackChange) -> Move {
    Move {
        row: Row {
            id: format!("pack:{}", pack.id),
            name: "More frames a second".to_string(),
            now: name.to_string(),
            text: "More frames are more work for the PC. Without this pack the game runs as it was made.".to_string(),
            button: "Switch it off".to_string(),
            ..Row::default()
        },
        eased: Eased { name: name.to_string(), what: What::Pack { id: pack.id.clone(), choices: pack.choices.clone() } },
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
            name: lighter.name.to_string(),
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

    /// The names of the picture and processor settings the player changed
    /// for this game, less those with a row of their own and those changed
    /// here. One set to what every game has isn't a change.
    fn own_settings(&self) -> Vec<&str> {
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
            .map(|option| option.label.as_str())
            .collect()
    }

    fn answer(&self, said: String) -> Slow {
        let tells = |id: &str, name: &str, text: &str| Row { id: id.into(), name: name.into(), text: text.into(), ..Row::default() };
        let mut rows = Vec::new();
        if self.power.on_battery {
            rows.push(tells("battery", "This PC is running on battery", "Many laptops are slower on battery. Plug it in if you can."));
        }
        if self.power.saving {
            rows.push(tells("saver", "Energy saver is on in Windows", "Windows is saving power. Switch it off while you play."));
        }
        let moves = self.moves();
        let picture = self.picture.as_ref().and_then(|picture| picture_row(picture, self.settings.as_ref()));
        rows.extend(picture.map(|(row, _)| row));
        rows.extend(moves.iter().map(|each| &each.row).filter(|row| row.id != "picture").cloned());
        if let Some((says, console, owned)) = &self.better {
            let button = owned.as_ref().map(|_| format!("Open the {} version", console.short())).unwrap_or_default();
            rows.push(Row { button, opens: owned.clone().unwrap_or_default(), ..tells("version", "Another version", says) });
        }
        let own = self.own_settings();
        if !own.is_empty() {
            rows.push(Row {
                now: format!("{} changed", own.len()),
                button: "Open game settings".to_string(),
                opens: SETTINGS.to_string(),
                ..tells("own", "Settings you changed", &own.join(", "))
            });
        }
        if !self.eased.is_empty() {
            let names: Vec<&str> = self.eased.iter().map(|eased| eased.name.as_str()).collect();
            rows.push(Row { button: "Put everything back".to_string(), ..tells(BACK, "Changed here", &names.join(", ")) });
        }
        let note = if !self.unread.is_empty() {
            self.unread.clone()
        } else if moves.is_empty() {
            "There is nothing more to make lighter here. If it still runs slowly, save a report under Logs in Settings and send it to us.".to_string()
        } else {
            String::new()
        };
        let emulator = self.emulator;
        Slow {
            about: format!("A game can stutter the first time it shows something new, while {emulator} prepares the graphics for it. That gets better as you play."),
            rows,
            note,
            said,
        }
    }
}

/// Keeps what something was before it is changed. Pressed again after the
/// player changed it elsewhere, what they made it is what comes back.
fn remember(list: &mut Vec<Eased>, eased: Eased) {
    match list.iter_mut().find(|had| had.is_same_thing(&eased)) {
        Some(had) => *had = eased,
        None => list.push(eased),
    }
}

fn put(chosen: &mut Chosen, key: &str, value: Option<&String>) {
    match value {
        Some(value) => chosen.insert(key.to_string(), value.clone()),
        None => chosen.remove(key),
    };
}

/// Puts one setting back, unless the player changed it since.
fn put_back(chosen: &mut Chosen, key: &str, had: Option<&String>, ours: Option<&String>) -> bool {
    let stands = chosen.get(key) == ours;
    if stands {
        put(chosen, key, had);
    }
    stands
}

fn kept_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(settings_path(app)?.with_file_name("eased.json"))
}

fn keep(app: &AppHandle, title_id: &str, change: impl FnOnce(&mut Vec<Eased>)) -> Result<(), String> {
    change_list(&kept_path(app)?, |kept: &mut Kept| {
        let list = kept.entry(title_id.to_string()).or_default();
        change(list);
        if list.is_empty() {
            kept.remove(title_id);
        }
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
        What::Picture { put, .. } => backend.set_picture(app, game, put),
        What::Pack { id, .. } => backend.set_community_pack(app, game, &PackChange { id: id.clone(), ..PackChange::default() }),
    }
}

/// Whether it was put back. `false` when the player changed it since, or the
/// pack is gone.
fn undo(app: &AppHandle, backend: &dyn EmulatorBackend, game: &Game, what: &What) -> Result<bool, String> {
    match what {
        What::Setting { key, had, put } => {
            let mut chosen = backend.game_settings(app, game)?.chosen;
            let stands = put_back(&mut chosen, key, had.as_ref(), put.as_ref());
            if stands {
                backend.set_game_settings(app, game, &chosen)?;
            }
            Ok(stands)
        }
        What::Picture { had, put } => {
            let screen = hardware::screen(app).ok_or("Couldn't change that. Try again.")?;
            let stands = backend.picture(app, game, &screen).is_some_and(|picture| picture.now == *put);
            if stands {
                backend.set_picture(app, game, had)?;
            }
            Ok(stands)
        }
        What::Pack { id, choices } => {
            let packs = backend.community_packs(app, &game.title_id, Some(game)).packs;
            let stands = packs.iter().any(|pack| pack.id == *id && !pack.on);
            if stands {
                backend.set_community_pack(app, game, &PackChange { id: id.clone(), on: true, choices: choices.clone() })?;
            }
            Ok(stands)
        }
    }
}

fn change(app: &AppHandle, title_id: &str, id: &str) -> Result<Slow, String> {
    static CHANGING: Mutex<()> = Mutex::new(());
    let _turn = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let (backend, game) = game_and_emulator(app, title_id)?;
    let now = look(app, backend, &game);
    let said = if id == BACK {
        let mut all = true;
        for eased in &now.eased {
            all &= undo(app, backend, &game, &eased.what)?;
            // One at a time, so one that fails leaves the rest to try again.
            keep(app, title_id, |list| list.retain(|had| had != eased))?;
        }
        if all { "Everything changed here is back as it was." } else { "Everything changed here is back, except what you changed yourself since." }.to_string()
    } else {
        // Gone when it was changed meanwhile, which the new rows show.
        match now.moves().into_iter().find(|each| each.row.id == id) {
            Some(Move { eased, done, .. }) => {
                keep(app, title_id, |list| remember(list, eased.clone()))?;
                if let Err(why) = ease(app, backend, &game, &now, &eased.what) {
                    let _ = keep(app, title_id, |list| *list = now.eased.clone());
                    return Err(why);
                }
                done
            }
            None => String::new(),
        }
    };
    Ok(look(app, backend, &game).answer(said))
}

#[tauri::command]
pub async fn slow_steps(app: AppHandle, title_id: String) -> Result<Slow, String> {
    off_the_window(move || {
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
    use crate::core::game_settings::Setting;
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

    fn back(after: &mut Chosen, eased: &Eased) -> bool {
        let What::Setting { key, had, put } = &eased.what else { panic!("not a setting") };
        put_back(after, key, had.as_ref(), put.as_ref())
    }

    #[test]
    fn the_picture_goes_to_original_and_back_to_exactly_what_it_was() {
        for own in [&[][..], &[(SCALE, "150")], &[(SCALE, "150"), ("Video\nVSync Mode", "Full")], &[("Audio\nMaster Volume", "50")]] {
            let scale = chosen(own).get(SCALE).cloned().unwrap_or("200".into());
            let before = now(own, Some(picture(Some(SCALE), "200", &scale)));
            let (mut after, eased) = press(&before, "picture");
            assert_eq!(after.get(SCALE).map(String::as_str), Some("100"));
            assert!(back(&mut after, &eased));
            assert_eq!(after, chosen(own));
        }
    }

    #[test]
    fn original_is_no_setting_where_it_is_what_the_game_has_without_one() {
        let (mut after, eased) = press(&now(&[(SCALE, "300")], Some(picture(Some(SCALE), "100", "300"))), "picture");
        assert_eq!(after, Chosen::new());
        assert!(back(&mut after, &eased));
        assert_eq!(after, chosen(&[(SCALE, "300")]));
    }

    #[test]
    fn what_the_player_changed_since_is_left() {
        let (mut after, eased) = press(&now(&[], Some(picture(Some(SCALE), "200", "200"))), "picture");
        after.insert(SCALE.to_string(), "150".to_string());
        assert!(!back(&mut after, &eased));
        assert_eq!(after, chosen(&[(SCALE, "150")]));
    }

    #[test]
    fn a_step_that_is_done_cant_be_pressed_again() {
        let done = now(&[(SCALE, "100")], Some(picture(Some(SCALE), "200", "100")));
        assert!(done.moves().is_empty(), "so Omoio's own value is never kept as the player's");
        let answer = done.answer(String::new());
        let row = row(&answer, "picture");
        assert_eq!((row.now.as_str(), row.text.as_str(), row.button.as_str()), ("Original, 1280 x 720", "This is the lightest one.", ""));
        assert!(answer.note.starts_with("There is nothing more to make lighter here."));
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
        // LittleBigPlanet 3, whose scale Omoio holds, and a game RPCS3 has
        // no settings for yet.
        let answer = now(&[], None).answer(String::new());
        assert!(answer.rows.is_empty(), "{:?}", answer.rows);
        assert!(!answer.note.is_empty());
    }

    #[test]
    fn a_picture_that_isnt_a_setting_is_kept_as_its_size() {
        let mut wii_u = now(&[], Some(picture(None, "100", "200")));
        wii_u.settings = None;
        let step = wii_u.moves().remove(0);
        assert_eq!(step.eased.what, What::Picture { had: "200".into(), put: "100".into() });
        assert_eq!(step.done, "The picture is now Original, 1280 x 720.");
        assert_eq!(step.row.now, "Fits your screen, 2560 x 1440");
    }

    #[test]
    fn a_pack_is_kept_with_the_choices_made_in_it() {
        let choices: BTreeMap<String, String> = [("FPS".to_string(), "90 FPS".to_string())].into();
        let mut game = now(&[], None);
        game.pack = Some(("Unlock FPS".into(), PackChange { id: "fps".into(), on: true, choices: choices.clone() }));
        let step = game.moves().remove(0);
        assert_eq!(step.eased.what, What::Pack { id: "fps".into(), choices });
        assert_eq!(row(&game.answer(String::new()), "pack:fps").now, "Unlock FPS");
    }

    #[test]
    fn each_thing_changed_is_remembered_once() {
        let pack = |id: &str| Eased { name: id.into(), what: What::Pack { id: id.into(), choices: BTreeMap::new() } };
        let scale = |had: &str| Eased {
            name: "Picture".into(),
            what: What::Setting { key: SCALE.into(), had: Some(had.into()), put: Some("100".into()) },
        };
        let mut list = Vec::new();
        for eased in [scale("200"), pack("a"), pack("b"), pack("a"), scale("150")] {
            remember(&mut list, eased);
        }
        assert_eq!(list, [scale("150"), pack("a"), pack("b")]);
        // As it is kept in the file.
        let kept: Kept = [("BLES00001".to_string(), list)].into();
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
        assert_eq!((named.now.as_str(), named.text.as_str()), ("2 changed", "VSync, Adapter"));
        assert_eq!(named.opens, SETTINGS);
        // Not one Omoio changed here, nor one set to what every game has.
        game.eased = vec![Eased {
            name: "VSync".into(),
            what: What::Setting { key: "Video\nVSync Mode".into(), had: None, put: Some("Full".into()) },
        }];
        assert_eq!(game.own_settings(), ["Adapter"]);
        assert_eq!(row(&game.answer(String::new()), BACK).text, "VSync");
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
    }

    #[test]
    fn a_game_not_played_yet_says_why_there_is_so_little() {
        let mut game = now(&[], None);
        game.settings = None;
        game.unread = "Play this game once, and its settings can be changed here.".into();
        assert_eq!(game.answer(String::new()).note, game.unread);
    }
}
