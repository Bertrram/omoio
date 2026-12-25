//! Dolphin's settings for one game, for the settings sheet: the ones players
//! ask for, kept in the game's own file in `User/GameSettings`, which
//! Community packs edits too (packs.rs).
//!
//! That file wins over Dolphin's settings for every game (`SEARCH_ORDER`,
//! Common/Config/Enums.h). It has GFX.ini's `[Settings]` as
//! `[Video_Settings]`, its `[Hardware]` as `[Video_Hardware]`, and
//! Dolphin.ini's `[Core]` under its own name (`GetINIToSectionMap`,
//! Core/ConfigLoaders/GameConfigLoader.cpp lines 106 to 121). Dolphin's own
//! window for one game writes these same settings there (DolphinQt/Config/
//! Graphics/GeneralWidget.cpp and EnhancementsWidget.cpp, `m_game_layer`).
//! The keys and values are in Core/Config/GraphicsSettings.cpp lines 16, 69,
//! 89 to 91, 110, 144 and 213, and Core/Config/MainSettings.cpp lines 243, 244 and
//! 250. All in Dolphin 2609a, read 22, 24 and 25 December 2026.

use super::{ini, packs};
use crate::core::game_settings::{Chosen, GameSettings, Lighter, Setting};
use crate::core::picture::{card_limit, Picture, Screen};
use crate::core::types::GpuInfo;
use std::collections::BTreeMap;
use tauri::AppHandle;

/// A setting on offer. Each choice is the word the sheet shows and what is
/// written for it, a value for each of `keys` in order.
struct Offered {
    group: &'static str,
    section: &'static str,
    keys: &'static [&'static str],
    label: &'static str,
    hint: &'static str,
    choices: &'static [&'static str],
    values: &'static [&'static [&'static str]],
}

const OFFERED: [Offered; 9] = [
    Offered {
        group: GROUP,
        section: "Video_Settings",
        keys: &["InternalResolution"],
        label: "Resolution",
        hint: "How many times the console's own resolution the game is drawn at. Left on default, it is the one \
               Omoio picked for your screen. If the picture has seams in it, try 1x. For lines in cutscenes, try \
               Manual texture sampling.",
        choices: &["1x", "2x", "3x", "4x", "5x", "6x", "7x", "8x"],
        values: &[&["1"], &["2"], &["3"], &["4"], &["5"], &["6"], &["7"], &["8"]],
    },
    Offered {
        group: GROUP,
        section: "Video_Hardware",
        keys: &["VSync"],
        label: "VSync",
        hint: "Waits for the screen before showing each picture, which stops the picture tearing. It can slow a \
               game that already runs below full speed.",
        choices: &["Off", "On"],
        values: &[&["False"], &["True"]],
    },
    // As `ShaderCompilationMode` numbers them (VideoCommon/VideoConfig.h
    // lines 43 to 49), named as Dolphin's window names them.
    Offered {
        group: GROUP,
        section: "Video_Settings",
        keys: &["ShaderCompilationMode"],
        label: "Shader compilation",
        hint: "For a game that stutters when something new comes on screen. Hybrid ubershaders is the one to try \
               first. Exclusive needs a fast graphics card, and Skip drawing leaves things out until they are \
               ready.",
        choices: &["Specialized", "Exclusive ubershaders", "Hybrid ubershaders", "Skip drawing"],
        values: &[&["0"], &["1"], &["2"], &["3"]],
    },
    // The samples, and whether they are shaded one by one. A count the
    // graphics card can't do is played without
    // (`VideoConfig::VerifyValidity`, VideoCommon/VideoConfig.cpp line 213).
    Offered {
        group: GROUP,
        section: "Video_Settings",
        keys: &["MSAA", "SSAA"],
        label: "Anti-aliasing",
        hint: "Smooths jagged edges. SSAA looks better than MSAA and is much heavier on the graphics card.",
        choices: &["None", "2x MSAA", "4x MSAA", "8x MSAA", "2x SSAA", "4x SSAA", "8x SSAA"],
        values: &[
            &["1", "False"],
            &["2", "False"],
            &["4", "False"],
            &["8", "False"],
            &["2", "True"],
            &["4", "True"],
            &["8", "True"],
        ],
    },
    // As `AnisotropicFilteringMode` numbers them (VideoCommon/VideoConfig.h
    // line 58). Dolphin's window says it "might cause issues in a small number
    // of games" and is "disabled when Manual Texture Sampling is enabled"
    // (DolphinQt/Config/Graphics/EnhancementsWidget.cpp lines 457 on).
    Offered {
        group: GROUP,
        section: "Video_Enhancements",
        keys: &["MaxAnisotropy"],
        label: "Anisotropic filtering",
        hint: "Sharpens ground and walls seen at an angle. It does nothing while Manual texture sampling is on. If \
               something in the picture looks wrong with it, go back to default.",
        choices: &["1x", "2x", "4x", "8x", "16x"],
        values: &[&["0"], &["1"], &["2"], &["3"], &["4"]],
    },
    // Dolphin's "Load Custom Textures". They are read as the game starts, from
    // the folder textures.rs gives.
    Offered {
        group: GROUP,
        section: "Video_Settings",
        keys: &["HiresTextures"],
        label: "Your own textures",
        hint: "Draws the game with texture files of your own in place of its own. They go in a folder for this \
               game, which its settings in Omoio's window open. Omoio comes with none. Large ones can make the \
               game stutter.",
        choices: &["Off", "On"],
        values: &[&["False"], &["True"]],
    },
    // Dolphin's window has this the other way round from its file: Manual
    // Texture Sampling ticked is `FastTextureSampling = False`, and "can fix
    // graphical issues in some games on certain GPUs, most commonly vertical
    // lines on FMVs" (DolphinQt/Config/Graphics/AdvancedWidget.cpp lines 226
    // and 383).
    Offered {
        group: GROUP,
        section: "Video_Hacks",
        keys: &["FastTextureSampling"],
        label: "Manual texture sampling",
        hint: "For lines across a game's cutscenes, which some graphics cards draw. On can slow a game down, most \
               of all at a high resolution.",
        choices: &["Off", "On"],
        values: &[&["True"], &["False"]],
    },
    // By each backend's `CONFIG_NAME` (VideoBackends/*/VideoBackend.h).
    // Direct3D 11 is Dolphin's default on Windows (`GetDefaultVideoBackend`,
    // VideoCommon/VideoBackendBase.cpp).
    Offered {
        group: GROUP,
        section: "Core",
        keys: &["GFXBackend"],
        label: "Graphics backend",
        hint: "What Dolphin draws with. Direct3D 11 is its default. Another is worth trying when a game won't \
               draw or draws wrong.",
        choices: &["Direct3D 11", "Direct3D 12", "Vulkan", "OpenGL"],
        values: &[&["D3D"], &["D3D12"], &["Vulkan"], &["OGL"]],
    },
    // Dolphin's "Emulated CPU Clock Override", whose slider goes from 1% to
    // 500% (DolphinQt/Settings/AdvancedPane.cpp line 159, its words from line
    // 179 on). Only for a faster one: a slower one makes the console itself
    // slow, and Dolphin's warning is the same for both.
    Offered {
        group: PROCESSOR,
        section: "Core",
        keys: &["OverclockEnable", "Overclock"],
        label: "Console's CPU speed",
        hint: "A faster one can help a game that drops frames while Dolphin runs at full speed, but it asks more of \
               your PC, and it can break the game or make it glitch.",
        choices: &["125%", "150%", "200%"],
        values: &[&["True", "1.25"], &["True", "1.5"], &["True", "2.0"]],
    },
];

/// The sheet's groups for them.
pub const GROUP: &str = "Graphics";
pub const PROCESSOR: &str = "CPU";

/// The Wii games Omoio starts with manual texture sampling on, on a card that
/// needs it and can carry it (`draws_lines`), by the first three characters of
/// their ids, which every region's disc shares: Spyro's Adventure, Giants and
/// Trap Team. Dolphin's wiki asks for it for each of them ("Required to remove artifacts from FMVs on some GPUs"), and pull
/// request 12059 to Dolphin shows the lines in Trap Team's cutscenes going
/// away with it. It was closed since the setting costs speed on every card,
/// so Dolphin leaves it to the player, in a window Omoio doesn't show. Not
/// SWAP Force, whose wiki page doesn't ask for it.
const LINES_IN_CUTSCENES: [&str; 3] = ["SSP", "SKY", "SK8"];

/// Whether the game is one of those, and the PC's best card one that draws the
/// lines and has speed to spare. Dolphin asks laptops for that card
/// (`NvOptimusEnablement`, DolphinQt/Main.cpp). The lines were seen on
/// NVIDIA's and Intel's, while a developer of Dolphin's recalled AMD's drawing
/// these videos right (pull request 12059). A built-in or small card, by
/// Omoio's lowest step for a picture's size, is left as Dolphin has it: how
/// much speed the setting costs there is unknown, and the sheet has it.
fn draws_lines(title_id: &str, card: Option<&GpuInfo>) -> bool {
    const NVIDIA: u32 = 0x10DE;
    const INTEL: u32 = 0x8086;
    LINES_IN_CUTSCENES.iter().any(|start| title_id.starts_with(start))
        && card.is_some_and(|card| {
            [NVIDIA, INTEL].contains(&card.vendor_id) && card_limit(card.dedicated_memory_bytes, [0, 1, 1, 1]) > 0
        })
}

/// Dolphin's arguments that start such a game with manual texture sampling
/// on. For that run alone and below the game's own file, as `language_args`
/// (mod.rs) says, so nothing is written and Off in the sheet wins.
pub fn sampling_args(title_id: &str, card: Option<&GpuInfo>) -> Vec<String> {
    if !draws_lines(title_id, card) {
        return Vec::new();
    }
    vec!["--config".to_string(), "Graphics.Hacks.FastTextureSampling=False".to_string()]
}

/// Why Omoio sets any of these for this game, by the setting's key.
pub fn reasons(title_id: &str, card: Option<&GpuInfo>) -> BTreeMap<String, String> {
    let why = "Omoio's choice is on, because a graphics card like yours can draw lines across this game's \
               cutscenes without it. If the game runs slowly, try Off.";
    draws_lines(title_id, card)
        .then(|| ("Video_Hacks\nFastTextureSampling".to_string(), why.to_string()))
        .into_iter()
        .collect()
}

const NOT_SAVED: &str = "Couldn't save this game's settings.";

impl Offered {
    fn id(&self) -> String {
        format!("{}\n{}", self.section, self.keys[0])
    }

    /// The choice the file holds. `None` when it holds none, or a value that
    /// isn't on offer, which is the user's own from Dolphin.
    fn read(&self, text: &str) -> Option<&'static str> {
        let found: Vec<Option<String>> = self.keys.iter().map(|key| ini::get(text, self.section, key)).collect();
        found[0].as_ref()?;
        let at = self.values.iter().position(|values| {
            values.iter().zip(&found).all(|(value, found)| {
                // Left out, SSAA is off, as Dolphin ships.
                same(found.as_deref().unwrap_or("False"), value)
            })
        })?;
        Some(self.choices[at])
    }
}

/// Whether the file's value is the one on offer. Dolphin writes some numbers
/// in hex, such as `MSAA = 0x00000004`, when a setting is changed in its own
/// window (`ValueToString(u32)`, Common/StringUtil.cpp), and reads both.
fn same(found: &str, offered: &str) -> bool {
    match (number(found), number(offered)) {
        (Some(found), Some(offered)) => found == offered,
        _ => found.eq_ignore_ascii_case(offered),
    }
}

fn number(text: &str) -> Option<u32> {
    match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

pub fn options() -> Vec<Setting> {
    OFFERED
        .iter()
        .map(|offered| Setting {
            key: offered.id(),
            group: offered.group.to_string(),
            name: offered.keys[0].to_string(),
            label: offered.label.to_string(),
            hint: offered.hint.to_string(),
            kind: "choice".to_string(),
            choices: offered.choices,
            default: String::new(),
            min: 0,
            max: 0,
            common: true,
        })
        .collect()
}

fn chosen_in(text: &str) -> Chosen {
    OFFERED.iter().filter_map(|offered| Some((offered.id(), offered.read(text)?.to_string()))).collect()
}

/// The game's file with what was chosen in it. A setting left on default is
/// taken out, unless it holds a value that isn't on offer. Every other line
/// stays, the game's patches, codes and controllers among them.
fn with(text: &str, chosen: &Chosen) -> String {
    let mut text = text.to_string();
    for offered in &OFFERED {
        let wanted = chosen.get(&offered.id()).and_then(|wanted| offered.choices.iter().position(|c| c == wanted));
        match wanted {
            Some(at) => {
                for (key, value) in offered.keys.iter().zip(offered.values[at]) {
                    text = ini::set(&text, offered.section, key, value);
                }
            }
            None if offered.read(&text).is_some() => {
                for key in offered.keys {
                    text = ini::remove(&text, offered.section, key);
                }
            }
            None => {}
        }
    }
    text
}

/// What this game is set to. A game whose id Dolphin has no file for has
/// nothing chosen.
pub fn read(app: &AppHandle, title_id: &str) -> Result<Chosen, String> {
    let Some(id) = super::controllers::game_id(title_id) else {
        return Ok(Chosen::new());
    };
    Ok(chosen_in(&packs::own_file(app, id)?))
}

/// How large this game is drawn, as one choice over its Resolution.
pub fn picture(app: &AppHandle, title_id: &str, screen: &Screen) -> Option<Picture> {
    let own = packs::own_file(app, super::controllers::game_id(title_id)?).ok()?;
    let every = ini::read(&super::install::user_dir(app).ok()?.join("Config").join("GFX.ini")).ok()?;
    picture_of(&own, &every, screen)
}

/// From the game's own file and the GFX.ini of every game.
fn picture_of(own: &str, every: &str, screen: &Screen) -> Option<Picture> {
    let resolution = &OFFERED[0];
    let (section, key) = (resolution.section, resolution.keys[0]);
    // Without either Dolphin draws at the console's own size.
    let every = ini::get(every, "Settings", key).and_then(|value| number(&value)).unwrap_or(1);
    let own = ini::get(own, section, key).and_then(|value| number(&value));
    let size = super::settings::size(own.unwrap_or(every));
    // One of Dolphin's that isn't on offer stays when the setting is left on
    // default (`with`), so what is left alone is that.
    let kept = own.filter(|own| !resolution.choices.contains(&format!("{own}x").as_str()));
    Some(Picture {
        key: Some(resolution.id()),
        standard: super::settings::size(kept.unwrap_or(every)).value,
        now_size: format!("{} x {}", size.width, size.height),
        now: size.value,
        choices: super::settings::sizes(screen).choices(),
        to_original: None,
    })
}

/// The settings that can make this game lighter as it is set now.
pub fn lighter(app: &AppHandle, settings: &GameSettings) -> Vec<Lighter> {
    let every = super::install::user_dir(app).ok().and_then(|dir| ini::read(&dir.join("Config").join("GFX.ini")).ok());
    let by_omoio = |key: &str| settings.reasons.contains_key(key);
    lighter_of(&settings.chosen, by_omoio, &every.unwrap_or_default())
}

/// Manual texture sampling has "potentially worse performance, especially at
/// higher internal resolution" (DolphinQt/Config/Graphics/AdvancedWidget.cpp
/// line 390). Specialized shaders, Dolphin's default, stutter as they are
/// made, and Hybrid "in the best case" takes that away "while having minimal
/// performance impact, but results depend on video driver behavior"
/// (GeneralWidget.cpp lines 287 on, 2609a, read 25 December 2026).
fn lighter_of(chosen: &Chosen, by_omoio: impl Fn(&str) -> bool, every: &str) -> Vec<Lighter> {
    // The game's own, then what Omoio starts it with, then every game's.
    let now = |offered: &Offered, section: &str, standard: &'static str| -> String {
        let of_every = || {
            let value = ini::get(every, section, offered.keys[0])?;
            Some(offered.choices[offered.values.iter().position(|values| same(&value, values[0]))?])
        };
        let own = chosen.get(&offered.id()).map(String::as_str);
        own.or_else(|| by_omoio(&offered.id()).then_some("On")).or_else(of_every).unwrap_or(standard).to_string()
    };
    let mut found = Vec::new();
    for offered in &OFFERED {
        match offered.keys[0] {
            "FastTextureSampling" if now(offered, "Hacks", "Off") == "On" => found.push(Lighter {
                id: "cutscenes",
                key: offered.id(),
                to: "Off",
                name: "Fix for lines in cutscenes",
                now: "On",
                text: "It can slow the game down. Without it, some graphics cards draw lines across the cutscenes.",
                button: "Switch it off",
                done: "The fix is off.",
            }),
            "ShaderCompilationMode" if now(offered, "Settings", "Specialized") == "Specialized" => found.push(Lighter {
                id: "shaders",
                key: offered.id(),
                to: "Hybrid ubershaders",
                name: "Shader compilation",
                now: "Specialized (Dolphin's default)",
                text: "If the game stutters when something new appears, Hybrid ubershaders can take that away. How well it works depends on the graphics card's driver.",
                button: "Try it",
                done: "Hybrid ubershaders are on.",
            }),
            _ => {}
        }
    }
    found
}

pub fn write(app: &AppHandle, title_id: &str, chosen: &Chosen) -> Result<(), String> {
    let id = super::controllers::game_id(title_id).ok_or(NOT_SAVED)?;
    let _turn = packs::own_file_turn();
    let before = packs::own_file(app, id)?;
    let after = with(&before, chosen);
    if after == before {
        return Ok(());
    }
    packs::save_own_file(app, id, &after).map_err(|_| NOT_SAVED.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(pairs: &[(&str, &str)]) -> Chosen {
        pairs.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect()
    }

    #[test]
    fn every_choice_has_its_values() {
        for offered in &OFFERED {
            assert_eq!(offered.choices.len(), offered.values.len(), "{}", offered.label);
            assert!(offered.values.iter().all(|values| values.len() == offered.keys.len()), "{}", offered.label);
        }
    }

    #[test]
    fn only_a_setting_that_would_change_something_is_offered_as_lighter() {
        const SHADERS: &str = "Video_Settings\nShaderCompilationMode";
        const SAMPLING: &str = "Video_Hacks\nFastTextureSampling";
        let ids = |own: &[(&str, &str)], by_omoio: bool, every: &str| {
            let found = lighter_of(&chosen(own), |key| by_omoio && key == SAMPLING, every);
            for each in &found {
                let offered = OFFERED.iter().find(|offered| offered.id() == each.key).unwrap();
                assert!(offered.choices.contains(&each.to), "{}", each.to);
            }
            found.into_iter().map(|each| each.id).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(ids(&[], false, ""), "shaders");
        assert_eq!(ids(&[], true, ""), "shaders cutscenes");
        assert_eq!(ids(&[(SAMPLING, "On")], false, ""), "shaders cutscenes");
        assert_eq!(ids(&[(SAMPLING, "Off")], true, ""), "shaders", "the player's Off wins over Omoio's choice");
        assert_eq!(ids(&[(SHADERS, "Hybrid ubershaders")], false, ""), "");
        assert_eq!(ids(&[(SHADERS, "Specialized")], false, ""), "shaders");
        // Set for every game in Dolphin's own window.
        assert_eq!(ids(&[], false, "[Settings]\nShaderCompilationMode = 2\n[Hacks]\nFastTextureSampling = False\n"), "cutscenes");
    }

    #[test]
    fn every_choice_reads_back_as_itself() {
        for offered in &OFFERED {
            for choice in offered.choices {
                let picked = chosen(&[(&offered.id(), choice)]);
                assert_eq!(chosen_in(&with("", &picked)), picked);
            }
        }
    }

    #[test]
    fn games_with_lines_in_their_cutscenes_start_without_them() {
        let nvidia = Some(card(0x10DE, 8));
        let nvidia = nvidia.as_ref();
        for id in ["SSPE52", "SSPP52", "SKYE52", "SK8E52"] {
            assert_eq!(sampling_args(id, nvidia), ["--config", "Graphics.Hacks.FastTextureSampling=False"], "{id}");
            // The sheet says so beside the setting itself.
            let said = reasons(id, nvidia);
            assert!(options().iter().any(|option| said.contains_key(&option.key)), "{id}");
        }
        for id in ["SVXE52", "SK7E52", "GALE01", "RMCP01"] {
            assert!(sampling_args(id, nvidia).is_empty() && reasons(id, nvidia).is_empty(), "{id}");
        }
    }

    fn card(vendor_id: u32, gib: u64) -> GpuInfo {
        GpuInfo { name: String::new(), vendor_id, dedicated_memory_bytes: gib << 30 }
    }

    #[test]
    fn a_card_without_the_lines_or_the_speed_is_left_as_dolphin_has_it() {
        let on = |card: Option<GpuInfo>| {
            let on = !sampling_args("SK8E52", card.as_ref()).is_empty();
            assert_eq!(on, !reasons("SK8E52", card.as_ref()).is_empty(), "the sheet says so exactly then");
            on
        };
        assert!(on(Some(card(0x8086, 8))), "an Intel card of its own");
        assert!(!on(Some(card(0x1002, 16))), "AMD");
        assert!(!on(Some(card(0x8086, 0))), "built in");
        assert!(!on(Some(card(0x10DE, 2))), "a small one");
        assert!(!on(None));
    }

    #[test]
    fn manual_sampling_is_dolphins_fast_sampling_the_other_way_round() {
        let with_it = |choice: &str| with("", &chosen(&[("Video_Hacks\nFastTextureSampling", choice)]));
        assert_eq!(ini::get(&with_it("On"), "Video_Hacks", "FastTextureSampling").as_deref(), Some("False"));
        assert_eq!(ini::get(&with_it("Off"), "Video_Hacks", "FastTextureSampling").as_deref(), Some("True"));
    }

    #[test]
    fn the_picture_is_the_games_own_or_the_one_for_every_game() {
        let screen = Screen { width: 2560, height: 1440, graphics_memory: 20 << 30 };
        let picture = |own: &str, every: &str| picture_of(own, every, &screen).unwrap();
        let every = "[Settings]\nInternalResolution = 4\n";
        let own = |scale: &str| format!("[Video_Settings]\nInternalResolution = {scale}\n");
        let is = |picture: &Picture| picture.choices.iter().find(|choice| choice.value == picture.now).map(|c| c.id);
        assert_eq!(is(&picture("", every)), Some("fits"));
        assert_eq!(is(&picture("", "")), Some("original"));
        assert_eq!(is(&picture(&own("0x00000006"), every)), Some("best"));
        assert_eq!(picture(&own("2"), every).now_size, "1280 x 1056");
        assert_eq!(is(&picture(&own("2"), every)), None);
        // One set in Dolphin that the setting doesn't offer: picking a
        // choice has to write it, since default leaves that one alone.
        let odd = picture(&own("12"), every);
        assert_eq!((is(&odd), odd.standard.as_str()), (None, "12x"));
        // Every choice is one the setting has.
        for choice in &odd.choices {
            assert!(OFFERED[0].choices.contains(&choice.value.as_str()), "{}", choice.value);
        }
    }

    #[test]
    fn the_cpu_runs_as_the_console_did_until_a_speed_is_picked() {
        const SPEED: &str = "Core\nOverclockEnable";
        let before = "[Core]\nEnableCheats = True\n";
        assert!(chosen_in(before).is_empty());
        let after = with(before, &chosen(&[(SPEED, "150%")]));
        assert_eq!(ini::get(&after, "Core", "OverclockEnable").as_deref(), Some("True"));
        assert_eq!(ini::get(&after, "Core", "Overclock").as_deref(), Some("1.5"));
        assert_eq!(with(&after, &Chosen::new()), before, "both are gone again");
        // One the player wrote that isn't on offer, or switched off, is theirs.
        for own in ["[Core]\nOverclockEnable = True\nOverclock = 0.75\n", "[Core]\nOverclockEnable = False\nOverclock = 1.5\n"] {
            assert!(chosen_in(own).is_empty());
            assert_eq!(with(own, &Chosen::new()), own);
        }
    }

    #[test]
    fn packs_and_controllers_in_the_same_file_stay() {
        let before = "[Controls]\r\nWiimoteProfile1 = Omoio SSPP52 1\r\n[OnFrame_Enabled]\r\n$Fix startup hang\r\n[Core]\r\nEnableCheats = True\r\n[Video_Settings]\r\nEnableMods = True\r\n";
        let picked = chosen(&[
            ("Video_Settings\nInternalResolution", "2x"),
            ("Video_Settings\nMSAA", "4x SSAA"),
            ("Core\nGFXBackend", "Vulkan"),
        ]);
        let after = with(before, &picked);
        assert_eq!(ini::get(&after, "Core", "GFXBackend").as_deref(), Some("Vulkan"));
        assert_eq!(ini::get(&after, "Core", "EnableCheats").as_deref(), Some("True"));
        assert_eq!(ini::get(&after, "Video_Settings", "SSAA").as_deref(), Some("True"));
        assert_eq!(chosen_in(&after), picked);
        assert_eq!(with(&after, &Chosen::new()), before, "back on default, the file is as it was");
    }

    #[test]
    fn textures_of_the_players_own_wait_for_the_player() {
        const TEXTURES: &str = "Video_Settings\nHiresTextures";
        assert!(!with("", &Chosen::new()).contains("HiresTextures"));
        let on = with("", &chosen(&[(TEXTURES, "On")]));
        assert_eq!(ini::get(&on, "Video_Settings", "HiresTextures").as_deref(), Some("True"));
        assert_eq!(chosen_in(&on), chosen(&[(TEXTURES, "On")]));
        assert!(!with(&on, &Chosen::new()).contains("HiresTextures"));
    }

    #[test]
    fn filtering_is_written_as_dolphin_numbers_it() {
        const FILTERING: &str = "Video_Enhancements\nMaxAnisotropy";
        for (choice, value) in [("1x", "0"), ("2x", "1"), ("4x", "2"), ("8x", "3"), ("16x", "4")] {
            let after = with("", &chosen(&[(FILTERING, choice)]));
            assert_eq!(ini::get(&after, "Video_Enhancements", "MaxAnisotropy").as_deref(), Some(value));
        }
        // Dolphin's own default, written out, is no choice.
        let default = "[Video_Enhancements]\nMaxAnisotropy = -1\n";
        assert!(chosen_in(default).is_empty());
        assert_eq!(with(default, &Chosen::new()), default);
    }

    #[test]
    fn a_number_dolphin_wrote_in_hex_is_read() {
        let read = |text: &str| chosen_in(&format!("[Video_Settings]\n{text}\n"));
        assert_eq!(read("MSAA = 0x00000004"), chosen(&[("Video_Settings\nMSAA", "4x MSAA")]));
        assert_eq!(read("MSAA = 0x00000002\nSSAA = True"), chosen(&[("Video_Settings\nMSAA", "2x SSAA")]));
        assert!(read("MSAA = 0x00000010").is_empty(), "16 samples isn't on offer");
        assert_eq!(with("[Video_Settings]\nMSAA = 0x00000004\n", &Chosen::new()).contains("MSAA"), false);
    }

    #[test]
    fn a_value_set_in_dolphin_that_isnt_on_offer_is_kept() {
        let before = "[Video_Settings]\nInternalResolution = 12\n";
        assert!(chosen_in(before).is_empty());
        assert_eq!(with(before, &Chosen::new()), before);
    }
}
