//! What the user has told us, kept between runs. Only the games folder for
//! now: the place archives are unpacked into.

use crate::core::{files, library};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

#[derive(Debug, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub games_folder: Option<PathBuf>,
    /// Start games filling the screen rather than sitting in the content area.
    #[serde(default)]
    pub start_fullscreen: bool,
    /// Open Omoio in Big Picture, for a machine that lives under a TV.
    #[serde(default)]
    pub start_in_big_picture: bool,
    /// Copy a game's saves each time it was played (auto_saves.rs).
    #[serde(default = "on")]
    pub copy_saves_after_play: bool,
    /// How large Big Picture is drawn: "standard", "large" or "larger".
    /// Anything else is shown as standard.
    #[serde(default = "default_big_picture_text")]
    pub big_picture_text: String,
    /// The emulators' own counter of frames a second over every game
    /// (fps_counter.rs).
    #[serde(default)]
    pub show_fps: bool,
    /// Look for and download new versions of Omoio without being asked.
    #[serde(default = "on")]
    pub auto_update: bool,
    /// The same for the emulators, which are also installed without asking.
    #[serde(default = "on")]
    pub auto_update_emulators: bool,
    /// The official Cemu was chosen over Omoio's own build of it
    /// (backends/cemu/release.rs).
    #[serde(default)]
    pub official_cemu: bool,
    /// And so was the faster build of its own that is still being tested.
    #[serde(default)]
    pub faster_cemu: bool,
    /// Or the build before the usual one, which stays until they switch.
    #[serde(default)]
    pub earlier_cemu: bool,
    /// The player went back to an earlier RPCS3, which stays until they ask
    /// for the newest one.
    #[serde(default)]
    pub hold_rpcs3: bool,
    /// Skylanders among the places at the top, once a Skylanders game has
    /// been played (toys.rs, `shows_skylanders`).
    #[serde(default = "on")]
    pub show_skylanders: bool,
    /// How many played sessions to keep logs for.
    #[serde(default = "default_keep_sessions")]
    pub keep_sessions: usize,
    /// Whether the first-run questions have been answered. Asked once, then
    /// never again; both answers stay changeable in Settings.
    #[serde(default)]
    pub set_up: bool,
    /// Where Omoio's window was (window_place.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowPlace>,
    /// The version whose news the player was last shown (whats_new.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen_version: Option<String>,
    /// The version whose installer was started last, until the next start has
    /// seen whether it went in (self_update.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updating_to: Option<String>,
    /// Set once Omoio has sized RPCS3's picture for this machine. It happens
    /// once, so a scale the user picks afterwards is never put back. Kept
    /// from before each emulator was sized on its own, so RPCS3 is not sized
    /// a second time.
    #[serde(default)]
    pub tuned: bool,
    /// RPCS3's scale that was, for the System screen.
    #[serde(default)]
    pub tuned_scale: Option<u32>,
    /// The other emulators Omoio has sized the picture for, by name, each
    /// once, for the same reason as `tuned`.
    #[serde(default)]
    pub tuned_for: Vec<String>,
    /// Real covers from RAWG in place of the generated tiles. Off until the
    /// user turns it on.
    #[serde(default)]
    pub covers: bool,
    /// The user's own RAWG key. Kept in this file on their machine, never
    /// shipped with the app.
    #[serde(default)]
    pub rawg_key: Option<String>,
    /// The known fixes already applied, or switched by the user, by title id.
    /// Each is applied once, so one the user switches off stays off.
    #[serde(default)]
    pub applied_fixes: std::collections::BTreeMap<String, Vec<String>>,
    /// Figure files put on a portal lately, newest first, by file name, so
    /// the Skylanders menu lists them first.
    #[serde(default)]
    pub recent_figures: Vec<String>,
    /// The same for the Disney Infinity base menu's figures, kept apart so
    /// neither menu pushes the other's out (toy_menu.rs, `used`). Left out
    /// of the file while empty, so a Skylanders player's settings stay as
    /// they were.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent_infinity: Vec<String>,
    /// The same for the LEGO Dimensions Toy Pad menu's tags.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent_toypad: Vec<String>,
    /// The pad button that opens the portal menu over a Skylanders game, as
    /// a place on the pad. The home button unless the user picks another.
    #[serde(default = "default_portal_button")]
    pub portal_button: String,
    /// Say which button opens the menu while a game asks for a figure
    /// (place_line.rs).
    #[serde(default = "on")]
    pub place_line: bool,
    /// Leave the toy menus out of streams, recordings and screenshots.
    #[serde(default)]
    pub hide_menu_from_capture: bool,
    /// Keep the portal menu's tabs to the figures made for the game being
    /// played, with the earlier games' in one tab of their own.
    #[serde(default)]
    pub own_figures_only: bool,
    /// Leave the special editions out of the portal menu, but for the ones
    /// the player has saved.
    #[serde(default)]
    pub hide_special_editions: bool,
    /// What this player's friends see them called, once they have said
    /// (coop/).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friends_see: Option<String>,
    /// The toys whose first-time guide has been shown, by `Toy`'s name in
    /// JSON. Text rather than `Toy`, since a name this version doesn't know
    /// would make the whole file unreadable, and with it every setting.
    #[serde(default)]
    pub toy_guides_seen: Vec<String>,
    /// Whether Omoio asks to get a real portal ready when it finds one that
    /// isn't. Off once the player said not to or put Windows' driver back.
    #[serde(default = "on")]
    pub ask_about_portal: bool,
    /// Whether the player has been asked to support Omoio, which is once.
    #[serde(default)]
    pub support_asked: bool,
    /// What the mouse turns for a keyboard-and-mouse player, by title id,
    /// in the words the game settings sheet shows. Only games someone chose
    /// for; any other has the one keyboard_pad.rs picks for it.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub mouse_aims: std::collections::BTreeMap<String, String>,
    /// Cemu's VSync for a Wii U game, by title id, in the words the game
    /// settings sheet shows. Only games someone chose for.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub vsyncs: std::collections::BTreeMap<String, String>,
    /// How the Wii Remote is held in a Wii game, by title id, in the words
    /// the game settings sheet shows. Only games someone chose for.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub wii_remotes: std::collections::BTreeMap<String, String>,
    /// Whose portal a Skylanders game is played on, by title id, in the
    /// words the game settings sheet shows. Only games someone chose for.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub portals: std::collections::BTreeMap<String, String>,
    /// What was chosen there before every game was set to the player's own
    /// at once, for when that is switched off again.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub portals_before: std::collections::BTreeMap<String, String>,
    /// Who has the GamePad in a Wii U game, by title id, in the words the
    /// game settings sheet shows. Only games someone chose for.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub gamepads: std::collections::BTreeMap<String, String>,
    /// How loud Windows plays a game, in percent, by title id. Only games
    /// someone chose for (no_sound.rs).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub volumes: std::collections::BTreeMap<String, u8>,
    /// How loud each emulator was on each sound device before a game's own
    /// volume, put back for the next game that has none.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub volumes_before: std::collections::BTreeMap<String, u8>,
    /// Cemu's own VSync from before Omoio changed it for a game, put back
    /// for the next game that has none chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vsync_kept: Option<String>,
    /// What Omoio wrote over it, so one the player picks in Cemu since is told
    /// from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vsync_put: Option<String>,
    /// The language games start in on every console but the 3DS, by core::language's
    /// id. None leaves every emulator as it is and writes nothing anywhere,
    /// so nothing changes for someone who never picks one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_language: Option<String>,
    /// The language Omoio itself is in, by own_language.rs' id, or "windows".
    /// None until it was picked, offered or settled by set-up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub omoio_language: Option<String>,
    /// What the emulators' own files held before a game language first
    /// replaced it, by emulator ("rpcs3": config.yml's Language, "cemu":
    /// settings.xml's console_language), put back once the setting is on its
    /// default again and then forgotten. Those files keep what is written in
    /// them; Dolphin's language is given for one run and needs nothing kept.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub language_kept: std::collections::BTreeMap<String, String>,
    /// The region last picked, by its id in rpcs3/account.rs. With a game
    /// language set, RPCS3's License Area and Language together no longer
    /// name it, so it is remembered here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    /// The controller setups made in RPCS3 the player was told a game plays
    /// on, by their file among RPCS3's (rpcs3/controllers.rs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rpcs3_setups_told: Vec<String>,
    /// The kind of pad every pad's buttons are named and drawn as: "xbox",
    /// "playstation" or "nintendo". None goes by the pad Windows reports,
    /// which DS4Windows and Steam make an Xbox one whatever is in the hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buttons_shown_as: Option<String>,
    /// The file is there but couldn't be opened, as while something else has
    /// it locked. These are then the defaults for now, and nothing is saved
    /// over the file.
    #[serde(skip)]
    pub unopened: bool,
}

/// Omoio's window when it is neither maximised nor minimised, in real pixels,
/// and whether it was maximised.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowPlace {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
}

fn on() -> bool {
    true
}

/// One change at a time, from loading the settings to saving them (`edit`).
static EDITING: Mutex<()> = Mutex::new(());

/// Settings load on several threads at once. Without this two of them could
/// each set aside the same damaged file.
static LOADING: Mutex<()> = Mutex::new(());

fn default_keep_sessions() -> usize {
    20
}

fn default_big_picture_text() -> String {
    "standard".to_string()
}

fn default_portal_button() -> String {
    "Guide".to_string()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            games_folder: None,
            start_fullscreen: false,
            start_in_big_picture: false,
            copy_saves_after_play: true,
            big_picture_text: default_big_picture_text(),
            show_fps: false,
            auto_update: true,
            auto_update_emulators: true,
            official_cemu: false,
            faster_cemu: false,
            earlier_cemu: false,
            hold_rpcs3: false,
            show_skylanders: true,
            keep_sessions: default_keep_sessions(),
            set_up: false,
            window: None,
            seen_version: None,
            updating_to: None,
            tuned: false,
            tuned_scale: None,
            tuned_for: Vec::new(),
            covers: false,
            rawg_key: None,
            applied_fixes: Default::default(),
            recent_figures: Vec::new(),
            recent_infinity: Vec::new(),
            recent_toypad: Vec::new(),
            portal_button: default_portal_button(),
            place_line: true,
            hide_menu_from_capture: false,
            own_figures_only: false,
            hide_special_editions: false,
            friends_see: None,
            toy_guides_seen: Vec::new(),
            ask_about_portal: true,
            support_asked: false,
            mouse_aims: Default::default(),
            vsyncs: Default::default(),
            wii_remotes: Default::default(),
            portals: Default::default(),
            portals_before: Default::default(),
            gamepads: Default::default(),
            volumes: Default::default(),
            volumes_before: Default::default(),
            vsync_kept: None,
            vsync_put: None,
            game_language: None,
            omoio_language: None,
            language_kept: Default::default(),
            region: None,
            rpcs3_setups_told: Vec::new(),
            buttons_shown_as: None,
            unopened: false,
        }
    }
}

impl Settings {
    /// Settings that can't be read never stop the app. A damaged file is
    /// copied aside, what can still be read in it is kept, and the player is
    /// told (`take_notice`).
    pub fn load(path: &Path) -> Self {
        let (settings, damaged) = Self::load_keeping(path);
        if damaged {
            DAMAGED.store(true, Ordering::Relaxed);
        }
        settings
    }

    /// Whether a load met a damaged file, once.
    pub fn take_notice() -> bool {
        DAMAGED.swap(false, Ordering::Relaxed)
    }

    fn load_keeping(path: &Path) -> (Self, bool) {
        let _turn = LOADING.lock().unwrap_or_else(PoisonError::into_inner);
        let unopened = || Self { unopened: true, ..Self::default() };
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return (Self::default(), false),
            Err(_) => return (unopened(), false),
        };
        if let Ok(settings) = serde_json::from_slice(&bytes) {
            return (settings, false);
        }
        let mut settings = readable(&bytes);
        // Someone with games has been through set-up, whether or not that
        // was among what could be read.
        settings.set_up |= path.with_file_name("library.json").exists();
        if std::fs::copy(path, library::aside(path)).is_err() || settings.save(path).is_err() {
            return (unopened(), false);
        }
        (settings, true)
    }

    /// Loads the settings at `path`, lets `change` change them and saves
    /// them, with no other change of Omoio's in between.
    pub fn edit<T>(path: &Path, change: impl FnOnce(&mut Self) -> T) -> Result<(), String> {
        let _turn = EDITING.lock().unwrap_or_else(PoisonError::into_inner);
        let mut settings = Self::load(path);
        change(&mut settings);
        settings.save(path)
    }

    fn save(&self, path: &Path) -> Result<(), String> {
        if self.unopened {
            return Err("Omoio couldn't open its settings, so it left them as they were. Try again in a moment.".to_string());
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        files::replace(path, text).map_err(|_| "Omoio couldn't save its settings.".to_string())
    }
}

/// Set once a damaged file was met, until the player is told.
static DAMAGED: AtomicBool = AtomicBool::new(false);

/// The settings of a file up to where it stops making sense, as in one that
/// was only written in part.
struct Fields(Map<String, Value>);

impl<'de> serde::de::Visitor<'de> for &mut Fields {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("settings")
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some((name, value)) = map.next_entry()? {
            self.0.insert(name, value);
        }
        Ok(())
    }
}

/// Every setting in a damaged file that reads on its own, the defaults for
/// the rest.
fn readable(bytes: &[u8]) -> Settings {
    let mut read = Fields(Map::new());
    // Fails where the damage is, with what came before it in `read`.
    let _ = serde::Deserializer::deserialize_map(&mut serde_json::Deserializer::from_slice(bytes), &mut read);
    let mut fields = read.0;
    fields.retain(|name, value| {
        let alone = Map::from_iter([(name.clone(), value.clone())]);
        serde_json::from_value::<Settings>(Value::Object(alone)).is_ok()
    });
    serde_json::from_value(Value::Object(fields)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("omoio-settings-{}-{name}.json", std::process::id()))
    }

    #[test]
    fn round_trips_what_the_user_chose() {
        let path = temp_path("roundtrip");
        let settings = Settings {
            games_folder: Some(PathBuf::from("D:\\PS3")),
            start_fullscreen: true,
            start_in_big_picture: true,
            copy_saves_after_play: false,
            big_picture_text: "larger".to_string(),
            show_fps: true,
            auto_update: false,
            auto_update_emulators: false,
            official_cemu: true,
            faster_cemu: true,
            earlier_cemu: true,
            hold_rpcs3: true,
            show_skylanders: false,
            keep_sessions: 5,
            set_up: true,
            window: Some(WindowPlace { x: -1700, y: 100, width: 1280, height: 820, maximized: true }),
            seen_version: Some("0.5.0".to_string()),
            updating_to: Some("0.6.1".to_string()),
            tuned: true,
            tuned_scale: Some(200),
            tuned_for: vec!["Dolphin".to_string()],
            covers: true,
            rawg_key: Some("k".to_string()),
            applied_fixes: Default::default(),
            recent_figures: vec!["Whirlwind.sky".to_string()],
            recent_infinity: vec!["Mr. Incredible.bin".to_string()],
            recent_toypad: Vec::new(),
            portal_button: "Back".to_string(),
            place_line: false,
            hide_menu_from_capture: true,
            own_figures_only: true,
            hide_special_editions: true,
            friends_see: Some("Mia".to_string()),
            toy_guides_seen: vec!["skylanders".to_string()],
            ask_about_portal: false,
            support_asked: true,
            mouse_aims: [("0005000010181f00".to_string(), "Right stick".to_string())].into(),
            vsyncs: [("0005000010181f00".to_string(), "On".to_string())].into(),
            wii_remotes: [("SUKE01".to_string(), "Remote held sideways".to_string())].into(),
            portals: [("SSPP52".to_string(), "My own portal".to_string())].into(),
            portals_before: [("SSPP52".to_string(), "Omoio's portal".to_string())].into(),
            gamepads: [("0005000010181f00".to_string(), "Player 2".to_string())].into(),
            volumes: [("SSPP52".to_string(), 40)].into(),
            volumes_before: [("Dolphin {0.0.0.00000000}.{1}".to_string(), 100)].into(),
            vsync_kept: Some("0".to_string()),
            vsync_put: Some("1".to_string()),
            game_language: Some("de".to_string()),
            omoio_language: Some("de".to_string()),
            language_kept: [("rpcs3".to_string(), "English (UK)".to_string())].into(),
            region: Some("eu-en".to_string()),
            rpcs3_setups_told: vec!["global/Wheel.yml".to_string()],
            buttons_shown_as: Some("playstation".to_string()),
            unopened: false,
        };
        settings.save(&path).unwrap();

        let loaded = Settings::load(&path);
        assert_eq!(loaded.games_folder, Some(PathBuf::from("D:\\PS3")));
        assert!(loaded.start_fullscreen);
        assert!(loaded.start_in_big_picture);
        assert!(!loaded.copy_saves_after_play);
        assert_eq!(loaded.window, settings.window);
        assert_eq!(loaded.big_picture_text, "larger");
        assert_eq!(loaded.seen_version.as_deref(), Some("0.5.0"));
        assert_eq!(loaded.updating_to.as_deref(), Some("0.6.1"));
        assert!(loaded.show_fps);
        assert_eq!(loaded.buttons_shown_as.as_deref(), Some("playstation"));
        assert!(!loaded.place_line);
        assert!(loaded.hide_menu_from_capture);
        assert!(loaded.own_figures_only);
        assert!(loaded.hide_special_editions);
        assert_eq!(loaded.friends_see.as_deref(), Some("Mia"));
        assert_eq!(loaded.toy_guides_seen, ["skylanders"]);
        assert!(!loaded.ask_about_portal);
        assert!(loaded.support_asked);
        assert!(!loaded.auto_update);
        assert!(!loaded.auto_update_emulators);
        assert!(loaded.official_cemu);
        assert!(loaded.faster_cemu);
        assert!(loaded.earlier_cemu);
        assert!(loaded.hold_rpcs3);
        assert!(!loaded.show_skylanders);
        assert_eq!(loaded.keep_sessions, 5);
        assert!(loaded.tuned);
        assert_eq!(loaded.tuned_scale, Some(200));
        assert_eq!(loaded.mouse_aims["0005000010181f00"], "Right stick");
        assert_eq!(loaded.wii_remotes["SUKE01"], "Remote held sideways");
        assert_eq!(loaded.portals["SSPP52"], "My own portal");
        assert_eq!(loaded.portals_before["SSPP52"], "Omoio's portal");
        assert_eq!(loaded.vsync_put.as_deref(), Some("1"));
        assert_eq!(loaded.gamepads["0005000010181f00"], "Player 2");
        assert_eq!(loaded.volumes["SSPP52"], 40);
        assert_eq!(loaded.volumes_before["Dolphin {0.0.0.00000000}.{1}"], 100);
        assert_eq!(loaded.recent_figures, ["Whirlwind.sky"]);
        assert_eq!(loaded.recent_infinity, ["Mr. Incredible.bin"], "each menu's own");
        assert_eq!(loaded.game_language.as_deref(), Some("de"));
        assert_eq!(loaded.omoio_language.as_deref(), Some("de"));
        assert_eq!(loaded.language_kept["rpcs3"], "English (UK)");
        assert_eq!(loaded.region.as_deref(), Some("eu-en"));
        assert_eq!(loaded.rpcs3_setups_told, ["global/Wheel.yml"]);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("recent_toypad"), "an empty list isn't written");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn no_game_language_writes_nothing_new() {
        let path = temp_path("language");
        Settings::default().save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("\"game_language\""));
        assert!(!text.contains("\"language_kept\""));
        assert!(!text.contains("\"region\""));
        assert!(!text.contains("\"buttons_shown_as\""));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_settings_file_from_an_older_build_still_loads() {
        // Written before start_fullscreen and keep_sessions existed.
        let path = temp_path("older");
        std::fs::write(&path, r#"{"games_folder":"D:\\PS3"}"#).unwrap();

        let loaded = Settings::load(&path);
        assert_eq!(loaded.games_folder, Some(PathBuf::from("D:\\PS3")));
        assert!(!loaded.start_fullscreen);
        assert!(!loaded.start_in_big_picture);
        assert!(loaded.copy_saves_after_play, "on until switched off");
        assert!(loaded.place_line, "on until switched off");
        assert!(!loaded.hide_menu_from_capture);
        assert!(!loaded.own_figures_only, "off until switched on");
        assert!(!loaded.hide_special_editions, "off until switched on");
        assert_eq!(loaded.friends_see, None);
        assert!(loaded.toy_guides_seen.is_empty());
        assert!(loaded.ask_about_portal, "on until switched off");
        assert!(!loaded.support_asked);
        assert!(loaded.auto_update && loaded.auto_update_emulators, "on until switched off");
        assert!(!loaded.official_cemu && !loaded.faster_cemu && !loaded.earlier_cemu, "Omoio's usual build unless chosen otherwise");
        assert!(!loaded.hold_rpcs3);
        assert!(loaded.show_skylanders, "on until switched off");
        assert_eq!(loaded.keep_sessions, 20, "missing values fall back to the default");
        assert_eq!(loaded.buttons_shown_as, None);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn missing_or_unreadable_settings_fall_back_to_defaults() {
        assert!(Settings::load(Path::new("no-such-settings.json")).games_folder.is_none());

        let dir = scratch("corrupt");
        let path = dir.join("settings.json");
        std::fs::write(&path, "not json at all").unwrap();
        assert!(Settings::load(&path).games_folder.is_none());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "the damaged file is kept beside it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A folder of its own for one test, emptied first.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("omoio-settings-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn one_damaged_setting_keeps_the_others() {
        let dir = scratch("one-damaged");
        let path = dir.join("settings.json");
        let damaged = r#"{"games_folder":"D:\\PS3","keep_sessions":"many","applied_fixes":{"BCES01663":["mlaa"]},"set_up":true}"#;
        std::fs::write(&path, damaged).unwrap();
        Settings::edit(&path, |settings| settings.covers = true).unwrap();
        let loaded = Settings::load(&path);
        assert_eq!(loaded.games_folder, Some(PathBuf::from("D:\\PS3")));
        assert_eq!(loaded.applied_fixes["BCES01663"], ["mlaa"], "a fix switched off stays off");
        assert!(loaded.set_up && loaded.covers);
        assert_eq!(loaded.keep_sessions, 20);
        let kept = std::fs::read_dir(&dir).unwrap().flatten().find(|entry| entry.file_name() != "settings.json").unwrap();
        assert_eq!(std::fs::read_to_string(kept.path()).unwrap(), damaged, "the file as it was is kept");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_written_only_in_part_keeps_what_is_in_it_and_is_told_of() {
        let dir = scratch("cut");
        let path = dir.join("settings.json");
        Settings::edit(&path, |settings| {
            settings.games_folder = Some(PathBuf::from("D:\\PS3"));
            settings.set_up = true;
        })
        .unwrap();
        let whole = std::fs::read(&path).unwrap();
        let after_folder = whole.windows(3).position(|at| at == b"PS3").unwrap() + 8;
        for cut in [0, 1, after_folder, whole.len() / 2, whole.len() - 2] {
            std::fs::write(&path, &whole[..cut]).unwrap();
            let (loaded, damaged) = Settings::load_keeping(&path);
            assert!(damaged && !loaded.unopened, "cut at {cut}");
            assert_eq!(loaded.games_folder.is_some(), cut >= after_folder, "cut at {cut}");
            assert!(!Settings::load_keeping(&path).1, "told once");
        }
        // Set-up doesn't start over for someone with games.
        std::fs::write(&path, "{").unwrap();
        assert!(!Settings::load_keeping(&path).0.set_up);
        std::fs::write(dir.join("library.json"), "{}").unwrap();
        std::fs::write(&path, "{").unwrap();
        assert!(Settings::load_keeping(&path).0.set_up);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn settings_that_cant_be_opened_are_not_saved_over() {
        let dir = scratch("locked");
        let path = dir.join("settings.json");
        Settings::edit(&path, |settings| settings.games_folder = Some(PathBuf::from("D:\\PS3"))).unwrap();
        let locked = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 0)
            .open(&path)
            .unwrap();
        assert!(Settings::load(&path).unopened);
        assert!(Settings::edit(&path, |settings| settings.covers = true).is_err());
        drop(locked);
        assert_eq!(Settings::load(&path).games_folder, Some(PathBuf::from("D:\\PS3")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn changes_made_at_once_are_all_kept() {
        let dir = scratch("at-once");
        let path = dir.join("settings.json");
        Settings::default().save(&path).unwrap();
        std::thread::scope(|scope| {
            // Read all the while, as the portal menu's watch does.
            scope.spawn(|| (0..200).for_each(|_| assert!(!Settings::load(&path).unopened)));
            for n in 0..8 {
                let path = &path;
                scope.spawn(move || {
                    for m in 0..5 {
                        Settings::edit(path, |settings| settings.tuned_for.push(format!("{n}-{m}"))).unwrap();
                    }
                });
            }
        });
        assert_eq!(Settings::load(&path).tuned_for.len(), 40);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
