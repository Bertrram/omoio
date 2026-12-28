//! Per-game emulator settings.
//!
//! RPCS3 keeps these in `config/custom_configs/config_<TITLE_ID>.yml`, and it
//! merges what it finds there over its defaults. That was checked rather than
//! assumed: a three-line file naming only a renderer changed the renderer and
//! left everything else alone.
//!
//! So Omoio writes only what the user actually chose. Nothing is invented and
//! nothing is defaulted on their behalf: guessing at these makes games
//! slower, and only a setting someone asked for has a source behind it.
//!
//! The exception is what RPCS3's own settings database has for the game. RPCS3
//! runs a game with those settings only while it has no file of its own
//! ("Found custom config. Ignoring database config", Emu/System.cpp lines
//! 1812 to 1852, RPCS3/rpcs3 7172747, read 22 December 2026), so the file
//! Omoio writes has to carry them, or changing one setting would undo them.
//! A note at the top of the file says which came from there, so they are never
//! taken for the player's choices and follow the database when it changes.
//!
//! The list of settings is not ours either. It is read out of RPCS3's own
//! `config.yml`, so every setting the installed build has is one Omoio can set,
//! and a build that gains a setting next week gains it here too. A handful get
//! a friendlier name and an explanation on top of that; the rest are shown
//! under the names RPCS3 uses, which are the names anyone advising you will
//! use as well.

use std::path::PathBuf;
use tauri::AppHandle;

/// Settings nest, and one of RPCS3's own section names contains a slash
/// ("Input/Output"), so paths are joined on a character that cannot appear in
/// one rather than on any kind of punctuation.
const SEP: &str = "\n";

pub use crate::core::game_settings::{Chosen, Setting};
use crate::core::picture::{Picture, Screen};

/// Starts the line that says what a file has from RPCS3's database, as JSON.
/// A comment, which RPCS3's reader (yaml-cpp) passes over.
const FROM_DATABASE: &str = "# From RPCS3's settings database: ";

pub const RESOLUTION: &str = "Video\nResolution Scale";

struct Curated {
    section: &'static str,
    key: &'static str,
    label: &'static str,
    hint: &'static str,
    choices: &'static [&'static str],
    min: i64,
    max: i64,
}

const fn choice(
    section: &'static str,
    key: &'static str,
    label: &'static str,
    hint: &'static str,
    choices: &'static [&'static str],
) -> Curated {
    Curated { section, key, label, hint, choices, min: 0, max: 0 }
}

const fn number(
    section: &'static str,
    key: &'static str,
    label: &'static str,
    hint: &'static str,
    min: i64,
    max: i64,
) -> Curated {
    Curated { section, key, label, hint, choices: &[], min, max }
}

const fn switch(
    section: &'static str,
    key: &'static str,
    label: &'static str,
    hint: &'static str,
) -> Curated {
    Curated { section, key, label, hint, choices: &[], min: 0, max: 0 }
}

/// The settings worth putting in front of someone who just wants a game to
/// behave. Everything else is still reachable, one tab over. Every option list
/// here comes from RPCS3's own system_config_types.cpp, and a test checks that
/// each of these keys exists in the installed build.
const CURATED: &[Curated] = &[
    choice("Video", "Renderer", "Renderer", "Vulkan suits nearly everything. OpenGL is worth trying when a game will not draw.", &["Vulkan", "OpenGL", "Null"]),
    number("Video", "Resolution Scale", "Resolution scale", "Percent of native. Above 100 sharpens the picture and costs GPU. If a game is as slow at 50, the processor is what holds it back.", 50, 300),
    choice("Video", "Frame limit", "Frame limit", "Some games misbehave when they run faster than they expect.", &["Off", "30", "50", "60", "120", "Display", "Auto", "PS3 Native", "Infinite"]),
    choice("Video", "VSync Mode", "VSync", "Full stops the picture tearing, with a little more delay, and can slow a game that runs below full speed. Adaptive keeps the speed better but can still tear.", &["Disabled", "Adaptive", "Full"]),
    choice("Video", "Aspect ratio", "Aspect ratio", "What the game is told the screen shape is.", &["16:9", "4:3"]),
    choice("Video", "Shader Mode", "Shader mode", "The interpreter variants stutter less on first run and cost speed.", &["Async Recompiler with Shader Interpreter", "Async Recompiler (multi-threaded)", "Legacy Recompiler (single-threaded)", "Shader Interpreter only"]),
    choice("Video", "Output Scaling Mode", "Output scaling", "How the picture is stretched to your window.", &["FidelityFX Super Resolution", "Bilinear", "Nearest"]),
    choice("Video", "MSAA", "Anti-aliasing", "Smooths edges. Turn off if a game shows artefacts.", &["Auto", "Disabled"]),
    // The only values RPCS3 acts on. Any other leaves it to the game, as 0
    // does (Emu/RSX/RSXTexture.cpp, `max_aniso`, read 25 December 2026).
    choice("Video", "Anisotropic Filter Override", "Anisotropic filtering", "Sharpens textures seen at an angle. 0 leaves it to the game.", &["0", "1", "2", "4", "6", "8", "10", "12", "16"]),
    switch("Video", "Write Color Buffers", "Write colour buffers", "Needed by some games for effects to appear. Costs speed."),
    switch("Video", "Read Color Buffers", "Read colour buffers", "Needed by some games whose effects read back the picture. Costs speed."),
    switch("Video", "Strict Rendering Mode", "Strict rendering", "Slow, but fixes games that render wrongly otherwise."),
    switch("Video", "Multithreaded RSX", "Multithreaded RSX", "Can help on many-core machines and hurt on few."),
    choice("Core", "PPU Decoder", "PPU decoder", "The recompiler is far faster. Interpreters are for when a game will not run at all.", &["Recompiler (LLVM)", "Interpreter (static)"]),
    choice("Core", "SPU Decoder", "SPU decoder", "As above, for the PS3's other processors.", &["Recompiler (LLVM)", "Recompiler (ASMJIT)", "Interpreter (dynamic)", "Interpreter (static)"]),
    choice("Core", "SPU Block Size", "SPU block size", "Larger blocks can be faster and can break games.", &["Safe", "Mega", "Giga"]),
    choice("Core", "SPU XFloat Accuracy", "SPU float accuracy", "Lower accuracy is faster and can corrupt graphics or physics.", &["Accurate", "Approximate", "Relaxed", "Inaccurate"]),
    // RPCS3 reads it as it prepares the game, after the game's own file
    // (Emu/Cell/PPUThread.cpp `jit_core_allocator` line 3879, Emu/System.cpp
    // lines 1828 and 2077, RPCS3/rpcs3 7172747, read 22 December 2026).
    number("Core", "Max LLVM Compile Threads", "Threads for preparing the game", "0 uses the whole processor, which makes a first start as short as it gets. If the PC gets too hot, try half its threads. A PC that switches itself off has a cooling or power problem of its own.", 0, 32),
    number("Core", "Preferred SPU Threads", "Preferred SPU threads", "0 lets RPCS3 decide, which is usually right.", 0, 6),
    switch("Core", "SPU loop detection", "SPU loop detection", "Occasionally helps games that stutter."),
    #[cfg(windows)]
    choice("Audio", "Renderer", "Audio backend", "Try another if sound crackles or is silent.", &["Cubeb", "XAudio2", "FAudio", "Null"]),
    #[cfg(target_os = "linux")]
    choice("Audio", "Renderer", "Audio backend", "Try another if sound crackles or is silent.", &["Cubeb", "FAudio", "Null"]),
    number("Audio", "Master Volume", "Volume", "Percent.", 0, 200),
    switch("Audio", "Enable Buffering", "Audio buffering", "Smoother sound, slightly more delay."),
    switch("Audio", "Enable Time Stretching", "Time stretching", "Keeps audio pitch steady when the game runs slow."),
];

fn curated_for(key: &str) -> Option<&'static Curated> {
    CURATED.iter().find(|c| {
        key.strip_prefix(c.section)
            .and_then(|rest| rest.strip_prefix(SEP))
            .is_some_and(|leaf| leaf == c.key)
    })
}

fn config_path(app: &AppHandle, title_id: &str) -> Result<PathBuf, String> {
    Ok(super::config_dir(&super::install_dir(app)?)
        .join("custom_configs")
        .join(format!("config_{title_id}.yml")))
}

fn defaults_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(super::config_dir(&super::install_dir(app)?).join("config.yml"))
}

/// Every setting the installed RPCS3 has, in the order it lists them.
///
/// Empty when RPCS3 has not written its config yet, which happens only before
/// it has ever run. The interface says so rather than showing a bare list.
pub fn catalogue(app: &AppHandle) -> Vec<Setting> {
    let Ok(text) = defaults_path(app).and_then(|p| std::fs::read_to_string(p).map_err(|e| e.to_string()))
    else {
        return Vec::new();
    };

    entries(&text)
        .into_iter()
        .map(|(key, default)| {
            let curated = curated_for(&key);
            let mut parts: Vec<&str> = key.split(SEP).collect();
            let name = parts.pop().unwrap_or_default().to_string();
            let group = parts.join(" / ");

            let kind = if curated.is_some_and(|c| !c.choices.is_empty()) {
                "choice"
            } else if default == "true" || default == "false" {
                "switch"
            } else if default.parse::<i64>().is_ok() {
                "number"
            } else {
                "text"
            };

            Setting {
                label: curated.map_or_else(|| name.clone(), |c| c.label.to_string()),
                hint: curated.map_or(String::new(), |c| c.hint.to_string()),
                choices: curated.map(|c| c.choices).unwrap_or(&[]),
                min: curated.map_or(0, |c| c.min),
                max: curated.map_or(0, |c| c.max),
                common: curated.is_some(),
                kind: kind.to_string(),
                key,
                group,
                name,
                default,
            }
        })
        .collect()
}

/// How large this game is drawn, as one choice over the scale. `None` before
/// RPCS3 has written its settings, and for a game whose scale Omoio sets to
/// fix it.
pub fn picture(app: &AppHandle, title_id: &str, screen: &Screen) -> Option<Picture> {
    if super::fixes::setting_reasons(title_id).iter().any(|(key, _)| *key == RESOLUTION) {
        return None;
    }
    let shipped = std::fs::read_to_string(defaults_path(app).ok()?).ok()?;
    // RPCS3's database counts for a game without a value of its own.
    let standard = database(app, title_id).and_then(|mut database| database.remove(RESOLUTION));
    let standard = standard.or_else(|| Some(entries(&shipped).into_iter().find(|(key, _)| key == RESOLUTION)?.1))?;
    picture_of(standard, read(app, title_id).remove(RESOLUTION), screen)
}

fn picture_of(standard: String, own: Option<String>, screen: &Screen) -> Option<Picture> {
    let now = own.unwrap_or_else(|| standard.clone());
    let size = super::graphics::size(now.parse().ok()?);
    Some(Picture {
        key: Some(RESOLUTION.to_string()),
        standard,
        now,
        now_size: format!("{} x {}", size.width, size.height),
        choices: super::graphics::sizes(screen).choices(),
        to_original: None,
    })
}

/// What was chosen for this game. A setting that is only there because
/// RPCS3's database has it for the game is RPCS3's default for it, not a
/// choice. Lists are left out, as they can't be changed in Omoio.
pub fn read(app: &AppHandle, title_id: &str) -> Chosen {
    let text = std::fs::read_to_string(config_path(app, title_id).unwrap_or_default()).unwrap_or_default();
    let mut chosen = split(&text).0;
    chosen.retain(|_, value| !value.starts_with('\n'));
    chosen
}

/// A game's file as what was chosen and what came from RPCS3's database. The
/// second is `None` for a file without the note, one RPCS3 or an Omoio before
/// 0.5.0 wrote, where everything counts as chosen.
fn split(text: &str) -> (Chosen, Option<Chosen>) {
    // 0.4.0 took the note for a setting and quoted it.
    let copied: Option<Chosen> = text
        .lines()
        .find_map(|line| line.strip_prefix(FROM_DATABASE))
        .and_then(|note| serde_json::from_str(note).or_else(|_| serde_json::from_str(&unquote(note))).ok());
    let mut chosen: Chosen = entries(text).into_iter().chain(lists(text)).collect();
    if let Some(copied) = &copied {
        chosen.retain(|key, value| copied.get(key) != Some(value));
    }
    (chosen, copied)
}

/// The file for what was chosen, over what RPCS3's database has.
fn joined(mut database: Chosen, chosen: &Chosen) -> Result<String, String> {
    database.retain(|key, _| !chosen.contains_key(key));
    let note = serde_json::to_string(&database).map_err(|e| e.to_string())?;
    database.extend(chosen.clone());
    Ok(format!("{FROM_DATABASE}{note}\n{}", render(&database)))
}

/// Brings what a game's file has from RPCS3's database up to date before the
/// game starts, since RPCS3 leaves its database out for a game with a file.
pub fn refresh(app: &AppHandle, title_id: &str) -> Result<(), String> {
    let Ok(text) = std::fs::read_to_string(config_path(app, title_id)?) else {
        return Ok(());
    };
    match split(&text) {
        (chosen, Some(_)) => write(app, title_id, &chosen),
        _ => Ok(()),
    }
}

/// The settings RPCS3 runs this game with.
pub fn in_use(app: &AppHandle, title_id: &str) -> Chosen {
    let read = |path: Result<PathBuf, String>| std::fs::read_to_string(path.ok()?).ok();
    let mut all: Chosen = entries(&read(defaults_path(app)).unwrap_or_default()).into_iter().collect();
    all.extend(match read(config_path(app, title_id)) {
        Some(own) => entries(&own).into_iter().collect(),
        None => database(app, title_id).unwrap_or_default(),
    });
    all
}

/// What RPCS3's own settings database has for this game, from the copy RPCS3
/// keeps (rpcs3qt/config_database.cpp, `{ "games": { "<title id>": {
/// "config": "<yaml>" } } }`). Empty when it has nothing for the game, `None`
/// when there is no copy to read.
fn database(app: &AppHandle, title_id: &str) -> Option<Chosen> {
    let dir = super::install_dir(app).ok()?.join("GuiConfigs");
    in_database(&std::fs::read_to_string(dir.join("config_database.dat")).ok()?, title_id)
}

fn in_database(text: &str, title_id: &str) -> Option<Chosen> {
    let database: serde_json::Value = serde_json::from_str(text).ok()?;
    let config = database.get("games")?.get(title_id).and_then(|game| game.get("config")?.as_str()).unwrap_or_default();
    Some(entries(config).into_iter().chain(lists(config)).collect())
}

/// The lists `entries` leaves out, such as the libraries a game needs loaded
/// from the firmware, each as the lines below its key, starting with a line
/// break, which `emit` writes back as they are.
fn lists(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut stack: Vec<&str> = Vec::new();
    for line in text.lines() {
        let body = line.trim();
        if body.starts_with('#') {
            continue;
        }
        if !body.starts_with("- ") {
            stack.truncate((line.len() - line.trim_start().len()) / 2);
            stack.push(body.trim_end_matches(':'));
            continue;
        }
        let key = stack.join(SEP);
        match out.last_mut() {
            Some((last, items)) if *last == key => items.push_str(&format!("\n{line}")),
            _ => out.push((key, format!("\n{line}"))),
        }
    }
    out
}

/// Reads the subset of YAML that RPCS3 writes: nested maps of scalars, two
/// spaces per level. Lists and matrices are skipped rather than half-understood,
/// so Omoio never rewrites something it cannot faithfully represent.
fn entries(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack: Vec<String> = Vec::new();

    for line in text.lines() {
        let body = line.trim();
        if body.is_empty() || body.starts_with('#') {
            continue;
        }
        let depth = (line.len() - line.trim_start().len()) / 2;

        // A bare [] or {} is the value of the key above it, which is a list.
        if body == "[]" || body == "{}" {
            stack.truncate(depth.saturating_sub(1));
            continue;
        }

        stack.truncate(depth);
        match body.split_once(": ") {
            Some((key, value)) => {
                stack.push(key.trim().to_string());
                out.push((stack.join(SEP), unquote(value.trim())));
                stack.pop();
            }
            None => stack.push(body.trim_end_matches(':').to_string()),
        }
    }
    out
}

fn unquote(value: &str) -> String {
    value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .map(|v| v.replace("\\\"", "\""))
        .unwrap_or_else(|| value.to_string())
}

/// Writes what was chosen, over what RPCS3's database has for the game, or
/// had when the file was last written if the database can't be read. An empty
/// set removes the file entirely, so the game goes back to being run
/// exactly as RPCS3 would run it, unless the player made a list in RPCS3
/// itself, which Omoio never shows and so never takes away.
pub fn write(app: &AppHandle, title_id: &str, chosen: &Chosen) -> Result<(), String> {
    let path = config_path(app, title_id)?;
    // Read before it is replaced, so one that can't be opened is left alone.
    let held = crate::core::files::read_text(&path).map_err(|_| "Couldn't read this game's settings.".to_string())?;
    let (own, copied) = split(&held);
    let chosen = with_lists(own, chosen);

    if chosen.is_empty() {
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    let database = database(app, title_id).or(copied).unwrap_or_default();
    crate::core::files::replace(&path, joined(database, &chosen)?).map_err(|e| e.to_string())
}

/// What was chosen, with the lists among the player's `own` settings, which
/// `read` leaves out.
fn with_lists(mut own: Chosen, chosen: &Chosen) -> Chosen {
    own.retain(|_, value| value.starts_with('\n'));
    own.extend(chosen.clone());
    own
}

fn render(chosen: &Chosen) -> String {
    let paths: Vec<(Vec<&str>, &String)> = chosen
        .iter()
        .map(|(key, value)| (key.split(SEP).collect(), value))
        .collect();
    let mut out = String::new();
    emit(&mut out, &paths, 0);
    out
}

fn emit(out: &mut String, entries: &[(Vec<&str>, &String)], depth: usize) {
    let mut i = 0;
    while i < entries.len() {
        let head = entries[i].0[depth];
        let mut end = i;
        while end < entries.len() && entries[end].0[depth] == head {
            end += 1;
        }
        let pad = "  ".repeat(depth);
        if entries[i].0.len() == depth + 1 {
            match entries[i].1 {
                list if list.starts_with('\n') => out.push_str(&format!("{pad}{head}:{list}\n")),
                value => out.push_str(&format!("{pad}{head}: {}\n", quote_if_needed(value))),
            }
        } else {
            out.push_str(&format!("{pad}{head}:\n"));
            emit(out, &entries[i..end], depth + 1);
        }
        i = end;
    }
}

/// Numbers and booleans go bare; anything else is quoted so a value like "Null"
/// stays a string rather than becoming YAML's null.
fn quote_if_needed(value: &str) -> String {
    let bare = value == "true"
        || value == "false"
        || (!value.is_empty() && value.chars().all(|c| c.is_ascii_digit()));
    if bare {
        value.to_string()
    } else {
        format!("\"{}\"", value.replace('"', "\\\""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(pairs: &[(&str, &str)]) -> Chosen {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    /// What 0.4.0 makes of a file of ours when a setting is saved there: the
    /// note quoted, as any value was, and the lists gone.
    #[test]
    fn a_note_that_0_4_0_quoted_is_still_read() {
        let database = chosen(&[
            ("Core\nPPU Threads", "2"),
            ("Core\nLibraries Control", "\n    - libvdec.sprx:lle"),
            ("Video\nRenderer", "Vulkan"),
        ]);
        let own = chosen(&[("Video\nResolution Scale", "150")]);
        let ours = joined(database.clone(), &own).unwrap();
        let theirs: String = ours
            .lines()
            .filter(|line| !line.trim_start().starts_with("- "))
            .map(|line| match line.strip_prefix(FROM_DATABASE) {
                Some(note) => format!("{FROM_DATABASE}{}\n", quote_if_needed(note)),
                None => format!("{line}\n"),
            })
            .collect();
        assert_ne!(ours, theirs);
        assert_eq!(split(&theirs), (own, Some(database)));
    }

    #[test]
    fn reads_back_what_it_writes() {
        let text = "Video:\n  Renderer: \"OpenGL\"\n  Resolution Scale: 150\nCore:\n  SPU Block Size: \"Mega\"\n";
        let map: Chosen = entries(text).into_iter().collect();
        assert_eq!(map["Video\nRenderer"], "OpenGL");
        assert_eq!(map["Video\nResolution Scale"], "150");
        assert_eq!(map["Core\nSPU Block Size"], "Mega");
    }

    #[test]
    fn leaves_numbers_and_booleans_bare_and_quotes_words() {
        assert_eq!(quote_if_needed("150"), "150");
        assert_eq!(quote_if_needed("true"), "true");
        assert_eq!(quote_if_needed("false"), "false");
        // Unquoted, YAML would read this as nothing at all.
        assert_eq!(quote_if_needed("Null"), "\"Null\"");
        assert_eq!(quote_if_needed("Recompiler (LLVM)"), "\"Recompiler (LLVM)\"");
    }

    #[test]
    fn keeps_values_that_contain_a_colon() {
        // "Aspect ratio: 16:9" and "GDB Server: 127.0.0.1:2345" both appear in
        // RPCS3's own config.
        let map: Chosen = entries("Video:\n  Aspect ratio: 16:9\n").into_iter().collect();
        assert_eq!(map["Video\nAspect ratio"], "16:9");
    }

    #[test]
    fn reaches_settings_nested_below_a_section() {
        let map: Chosen =
            entries("Video:\n  Renderer: Vulkan\n  Vulkan:\n    Adapter: NVIDIA\n    Use Re-BAR for GPU uploads: true\n")
                .into_iter()
                .collect();
        assert_eq!(map["Video\nVulkan\nAdapter"], "NVIDIA");
        assert_eq!(map["Video\nVulkan\nUse Re-BAR for GPU uploads"], "true");
        assert_eq!(map["Video\nRenderer"], "Vulkan");
    }

    #[test]
    fn skips_lists_without_swallowing_what_follows() {
        let map: Chosen =
            entries("Core:\n  Libraries Control:\n    []\n  HLE lwmutex: false\n").into_iter().collect();
        assert!(!map.keys().any(|k| k.contains("Libraries Control")));
        assert_eq!(map["Core\nHLE lwmutex"], "false");
    }

    #[test]
    fn round_trips_through_the_file_format() {
        let start = chosen(&[
            ("Video\nRenderer", "OpenGL"),
            ("Video\nVulkan\nAdapter", "NVIDIA RTX A4500"),
            ("Core\nSPU Block Size", "Mega"),
        ]);
        let map: Chosen = entries(&render(&start)).into_iter().collect();
        assert_eq!(map, start);
    }

    #[test]
    fn nests_the_file_the_way_rpcs3_nests_its_own() {
        let out = render(&chosen(&[
            ("Video\nRenderer", "OpenGL"),
            ("Video\nVulkan\nAdapter", "NVIDIA"),
        ]));
        assert_eq!(out, "Video:\n  Renderer: \"OpenGL\"\n  Vulkan:\n    Adapter: \"NVIDIA\"\n");
    }

    #[test]
    fn what_rpcs3s_database_has_for_a_game_is_kept_under_what_was_chosen() {
        let text = r#"{ "return_code": 0, "games": { "BLES00012": { "config":
            "Core:\n  Libraries Control:\n    - libvdec.sprx:lle\n    - libdmux.sprx:lle\nVideo:\n  Frame limit: PS3 Native\n  Write Color Buffers: true" } } }"#;
        assert_eq!(in_database(text, "BLES01689"), Some(Chosen::new()));
        assert_eq!(in_database("not a database", "BLES00012"), None);

        let mut all = in_database(text, "BLES00012").unwrap();
        all.extend(chosen(&[("Video\nResolution Scale", "100"), ("Video\nWrite Color Buffers", "false")]));
        assert_eq!(
            render(&all),
            "Core:\n  Libraries Control:\n    - libvdec.sprx:lle\n    - libdmux.sprx:lle\n\
             Video:\n  Frame limit: \"PS3 Native\"\n  Resolution Scale: 100\n  Write Color Buffers: false\n"
        );
    }

    #[test]
    fn what_came_from_rpcs3s_database_never_becomes_the_players_choice() {
        let then = chosen(&[
            ("Core\nLibraries Control", "\n    - libvdec.sprx:lle"),
            ("Video\nFrame limit", "PS3 Native"),
            ("Video\nWrite Color Buffers", "true"),
        ]);
        // Frame limit is picked by the player too, the same as RPCS3 has it.
        let picked = chosen(&[("Video\nFrame limit", "PS3 Native"), ("Video\nResolution Scale", "100")]);
        let file = joined(then.clone(), &picked).unwrap();
        let (read, copied) = split(&file);
        assert_eq!(read, picked);
        assert_eq!(copied.unwrap().len(), 2);

        // RPCS3 dropped the entry: only what the player picked is left.
        let after = joined(Chosen::new(), &read).unwrap();
        assert_eq!(entries(&after).into_iter().collect::<Chosen>(), picked);
        assert_eq!(split(&after), (picked, Some(Chosen::new())));

        // Changed by hand below the note, a setting is the player's.
        let by_hand = file.replace("Write Color Buffers: true", "Write Color Buffers: false");
        assert_eq!(split(&by_hand).0["Video\nWrite Color Buffers"], "false");

        // A file from before the note is all the player's.
        assert_eq!(split(&render(&then)), (then, None));
    }

    #[test]
    fn a_list_made_in_rpcs3_outlives_a_change_in_omoio() {
        let list = ("Core\nLibraries Control", "\n    - libvdec.sprx:lle\n    - libdmux.sprx:lle");
        // RPCS3's own file, and the one Omoio then makes of it.
        let theirs = render(&chosen(&[list, ("Video\nRenderer", "OpenGL")]));
        let ours = joined(Chosen::new(), &split(&theirs).0).unwrap();
        for held in [theirs, ours] {
            let scale = ("Video\nResolution Scale", "150");
            assert_eq!(with_lists(split(&held).0, &chosen(&[scale])), chosen(&[list, scale]));
            assert_eq!(with_lists(split(&held).0, &Chosen::new()), chosen(&[list]), "everything reset");
        }
        // One that came from RPCS3's database is no choice, so it doesn't
        // hold the file there.
        let from_database = joined(chosen(&[list]), &chosen(&[("Video\nRenderer", "OpenGL")])).unwrap();
        assert!(with_lists(split(&from_database).0, &Chosen::new()).is_empty());
    }

    #[test]
    fn a_scale_picked_before_stays_what_it_was() {
        let screen = Screen { width: 2560, height: 1440, graphics_memory: 20 << 30 };
        let picture = |own: Option<&str>| picture_of("200".to_string(), own.map(str::to_string), &screen).unwrap();
        let is = |picture: &Picture| picture.choices.iter().find(|choice| choice.value == picture.now).map(|c| c.id);
        // Left alone, the one Omoio sized for the machine.
        assert_eq!(is(&picture(None)), Some("fits"));
        // What Lighter wrote up to 0.4.0.
        assert_eq!(is(&picture(Some("100"))), Some("original"));
        assert_eq!(is(&picture(Some("50"))), None);
        assert_eq!(picture(Some("50")).now_size, "640 x 360");
        assert_eq!(is(&picture(Some("300"))), Some("best"));
        assert_eq!(picture_of("not a number".to_string(), None, &screen), None);
        // A card with nothing larger to choose still says what is set, for
        // "Runs slowly?" to make lighter.
        let small = Screen { graphics_memory: 2 << 30, ..screen };
        let large = picture_of("100".to_string(), Some("200".to_string()), &small).unwrap();
        assert_eq!((large.now_size.as_str(), large.choices.len()), ("2560 x 1440", 1));
    }

    #[test]
    fn curated_entries_are_matched_by_their_whole_path() {
        assert!(curated_for("Video\nRenderer").is_some());
        assert!(curated_for("Audio\nRenderer").is_some());
        // Same leaf name, different section: must not borrow Video's wording.
        assert_eq!(curated_for("Audio\nRenderer").unwrap().label, "Audio backend");
        assert!(curated_for("Video\nVulkan\nAdapter").is_none());
    }

    /// The whole point of reading RPCS3's own config is that we stop guessing.
    /// This checks the curated names against the installed build; set
    /// OMOIO_RPCS3_CONFIG to its config.yml to run it.
    #[test]
    #[ignore]
    fn every_curated_key_exists_in_the_installed_build() {
        let path = std::env::var("OMOIO_RPCS3_CONFIG").expect("set OMOIO_RPCS3_CONFIG");
        let text = std::fs::read_to_string(path).expect("read config.yml");
        let keys: Vec<String> = entries(&text).into_iter().map(|(k, _)| k).collect();
        for c in CURATED {
            let want = format!("{}{}{}", c.section, SEP, c.key);
            assert!(keys.contains(&want), "{} / {} is not a setting RPCS3 has", c.section, c.key);
        }
    }
}
