//! The Wii's Skylanders games at more frames a second than the console gave.
//!
//! Three things in Dolphin do it, all in the game's own file in
//! `User/GameSettings`:
//!
//! - A Gecko code that draws every picture instead of every second one
//!   (wiki_codes.rs). Trap Team has no such limit and takes none.
//! - The console's processor at 150%, which the wiki's pages ask for. Left as
//!   it is where the player has set a speed for the game.
//! - Above 60, Dolphin's "VBI Frequency Override" (`[Core] VIOverclock`), a
//!   factor on how often the console's screen asks for a picture. The time
//!   between two of them gets shorter (`GetTicksPerHalfLine`,
//!   Core/HW/VideoInterface.cpp) and the processor faster by the same factor,
//!   on top of the 150% (`CoreTimingManager::RefreshConfig`,
//!   Core/CoreTiming.cpp). The console's clock, its sound, the emulated Wii
//!   Remote's 200 reports a second and the portal's answers are counted in
//!   the console's own time and stay as they are (`ChangePPCClock` and
//!   `AudioDMACallback`, Core/HW/SystemTimers.cpp; `ScheduleTransferCompletion`,
//!   Core/IOS/USB/Common.cpp), so a game that goes by the clock keeps its
//!   speed. A European disc that runs at 50 is multiplied from there: 100 for
//!   120. All in Dolphin 2609a, read 26 December 2026.
//!
//! Spyro's Adventure, Giants and Trap Team stop at 120. Their makers wrote
//! them to run faster than real time above it. Cemu's packs take that out of
//! the Wii U versions (pull request 685 to cemu_graphic_packs), and nobody has
//! published the same for the Wii's.
//!
//! What was there before is noted in a section of Omoio's own, `[Omoio]`,
//! which Dolphin passes over (`MapINIToRealLocation`, Core/ConfigLoaders/
//! GameConfigLoader.cpp) and keeps when it writes the file. `taken_out` puts
//! it all back, and everything else that reads or changes the file goes by
//! what it gives (packs.rs), so nothing of Omoio's is taken for the player's.

use super::packs::{self, Files};
use super::{ini, wiki_codes};
use crate::core::picture::Smooth;
use std::path::Path;
use tauri::AppHandle;

const NOTES: &str = "Omoio";
const RATE: &str = "FramesASecond";
const HAD: &str = "Had";
const OFF: &str = "Off";

/// The code's name in the game's file, which no code of the player's has.
const NAME: &str = "Omoio frames a second";
const AUTHOR: &str = "SuperSamus";

const TO_120: &[u32] = &[60, 120];
const TO_240: &[u32] = &[60, 120, 144, 240];

/// Discs whose rate has been seen to hold in play: Spyro's Adventure, Europe,
/// at 60 on 26 December 2026.
const TRIED: &[&str] = &["SSPP52"];
const UNTRIED: &str = "This hasn't been tried in the game yet.";
const CAN_BREAK: &str =
    "Dolphin's makers warn that going above 60 can break a game. If something goes wrong, pick Original and start the game again.";
const STOPS_AT_120: &str = "Above 120 this game would run too fast, so that isn't offered.";
const JAPANS_CUTSCENES: &str = "A cutscene you skip plays fast and without speech instead.";
const HARDCORE: &str = "It needs a code that Dolphin leaves out while hardcore mode is on for RetroAchievements.";

/// What Omoio may write, in groups that go in and come out together.
const CHEATS: &[(&str, &str)] = &[("Core", "EnableCheats")];
const PROCESSOR: &[(&str, &str)] = &[("Core", "OverclockEnable"), ("Core", "Overclock")];
const SIGNALS: &[(&str, &str)] = &[("Core", "VIOverclockEnable"), ("Core", "VIOverclock")];
const VSYNC: &[(&str, &str)] = &[("Video_Hardware", "VSync")];
const GROUPS: [&[(&str, &str)]; 4] = [CHEATS, PROCESSOR, SIGNALS, VSYNC];

fn value(key: &str, rate: u32) -> String {
    match key {
        "Overclock" => "1.5".to_string(),
        // `{:?}` writes 2 as "2.0".
        "VIOverclock" => format!("{:?}", rate as f32 / 60.0),
        "VSync" => "False".to_string(),
        _ => "True".to_string(),
    }
}

/// What is known for one disc.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Known {
    code: &'static [&'static str],
    /// Needed above 60 as well.
    above: &'static [&'static str],
    rates: &'static [u32],
    japans: bool,
}

impl Known {
    fn lines(&self, rate: u32) -> Vec<&'static str> {
        let above = if rate > 60 { self.above } else { &[] };
        self.code.iter().chain(above).copied().collect()
    }
}

/// By the disc's id, and its revision where the wiki has a code for each. A
/// code for another disc would write over the wrong place, so a disc the
/// wiki doesn't name has no choice.
pub(super) fn known(id: &str, revision: Option<u16>) -> Option<Known> {
    let game = |code, rates| Some(Known { code, above: &[], rates, japans: false });
    let (series, rest) = (id.get(..3)?, id.get(3..)?);
    match (series, rest) {
        ("SSP", "E52" | "P52" | "X52" | "Y52") => game(wiki_codes::SPYROS_ADVENTURE, TO_120),
        ("SSP", "JGD") => Some(Known { japans: true, ..game(wiki_codes::SPYROS_ADVENTURE_JAPAN, TO_120)? }),
        ("SKY", "E52" | "P52" | "X52" | "Y52" | "Z52") => game(wiki_codes::GIANTS, TO_120),
        ("SVX", "E52" | "F52" | "I52" | "P52" | "X52" | "Y52") => match revision? {
            0 => game(wiki_codes::SWAP_FORCE_0, TO_240),
            1 => game(wiki_codes::SWAP_FORCE_1, TO_240),
            _ => None,
        },
        ("SK8", "D52" | "E52" | "I52" | "P52" | "V52" | "X52") => game(&[], TO_120),
        ("SKN", "E52") => {
            Some(Known { above: wiki_codes::SUPERCHARGERS_NTSC_NO_LIMIT, ..game(wiki_codes::SUPERCHARGERS_NTSC, TO_240)? })
        }
        ("SKN", "P52") => {
            Some(Known { above: wiki_codes::SUPERCHARGERS_PAL_NO_LIMIT, ..game(wiki_codes::SUPERCHARGERS_PAL, TO_240)? })
        }
        _ => None,
    }
}

/// The same for a change that doesn't say the disc's revision: the one whose
/// code is in the game's file, so the rate picked isn't lost.
pub(super) fn known_by_code(id: &str, text: &str) -> Option<Known> {
    let lines = ini::lines(text, "Gecko");
    let written = |known: &Known| known.code.iter().all(|code| lines.iter().any(|line| line.trim() == *code));
    known(id, None).or_else(|| [0, 1].into_iter().filter_map(|revision| known(id, Some(revision))).find(written))
}

/// As Dolphin's own window may have written it again.
fn same(found: &str, wanted: &str) -> bool {
    match (found.parse::<f32>(), wanted.parse::<f32>()) {
        (Ok(found), Ok(wanted)) => (found - wanted).abs() < 0.001,
        _ => found.eq_ignore_ascii_case(wanted),
    }
}

/// The groups this rate needs written, seen from what the player has.
fn needed(files: &Files, rate: u32, code: bool) -> Vec<&'static [(&'static str, &'static str)]> {
    let unset = |section, key| ini::get(files.own_text(), section, key).is_none();
    // Dolphin's window for one game writes only what is changed in it, so a
    // speed can be there alone, with the switch on for every game.
    let fast_or_theirs = || {
        let speed = files.value("Core", &files.settings, "Core", "Overclock").and_then(|speed| speed.parse::<f32>().ok());
        packs::is_on(files, "Core", &files.settings, "Core", "OverclockEnable")
            && (!unset("Core", "Overclock") || speed.is_some_and(|speed| speed >= 1.5))
    };
    // With it, a rate above the screen's holds the whole game back
    // (`SwapChain::Present`, VideoBackends/D3DCommon/SwapChain.cpp).
    let vsync = || packs::is_on(files, "Video_Hardware", &files.graphics, "Hardware", "VSync");
    let mut groups = Vec::new();
    if code && !packs::cheats_on(files) {
        groups.push(CHEATS);
    }
    if unset("Core", "OverclockEnable") && !fast_or_theirs() {
        groups.push(PROCESSOR);
    }
    if rate > 60 {
        groups.push(SIGNALS);
        if unset("Video_Hardware", "VSync") && vsync() {
            groups.push(VSYNC);
        }
    }
    groups
}

/// The game's file with this rate in it. `files` are without one.
pub(super) fn put_in(files: &Files, known: &Known, rate: u32) -> String {
    let own = files.own_text();
    let mut text = own.to_string();
    let mut notes = vec![(RATE.to_string(), rate.to_string())];
    let lines = known.lines(rate);
    if !lines.is_empty() {
        let title = format!("${NAME} [{AUTHOR}]");
        let body: Vec<&str> = std::iter::once(title.as_str()).chain(lines.iter().copied()).collect();
        text = ini::add_lines(&text, "Gecko", &body);
        text = ini::add_line(&text, "Gecko_Enabled", &format!("${NAME}"));
        // Codes that are on in the lists but don't run, as cheats are off,
        // would start to with them on.
        for (at, (list, line)) in packs::asleep(files).into_iter().enumerate() {
            text = ini::add_line(&text, &list, &line);
            notes.push((format!("{OFF}{}", at + 1), format!("{list}|{line}")));
        }
    }
    for (section, key) in needed(files, rate, !lines.is_empty()).into_iter().flatten() {
        notes.push((format!("{HAD}{key}"), ini::get(own, section, key).unwrap_or_default()));
        text = ini::set(&text, section, key, &value(key, rate));
    }
    notes.iter().fold(text, |text, (key, value)| ini::set(&text, NOTES, key, value))
}

/// The game's file as it is without what Omoio wrote for a frame rate, and
/// the rate. A setting changed in Dolphin since is the player's and stays, and
/// so do cheats once the player has switched a code on there: `put_in` left
/// none on but Omoio's (`packs::asleep`), and Dolphin's window showed cheats
/// as on.
pub(super) fn taken_out(text: &str) -> (String, Option<u32>) {
    let note = |key: &str| ini::get(text, NOTES, key);
    let Some(rate) = note(RATE).and_then(|rate| rate.parse::<u32>().ok()) else {
        return (text.to_string(), None);
    };
    let ours = |(section, key): &(&str, &str)| {
        note(&format!("{HAD}{key}")).is_some() && ini::get(text, section, key).is_some_and(|now| same(&now, &value(key, rate)))
    };
    let omoios = format!("${NAME}");
    let cheats_are_theirs = CHEATS.iter().all(ours) && packs::codes_left_on(text).iter().any(|(_, line)| *line != omoios);
    let mut plain = text.to_string();
    for group in GROUPS {
        if !group.iter().all(ours) || (group == CHEATS && cheats_are_theirs) {
            continue;
        }
        for (section, key) in group {
            plain = match note(&format!("{HAD}{key}")).filter(|had| !had.is_empty()) {
                Some(had) => ini::set(&plain, section, key, &had),
                None => ini::drop_if_empty(&ini::remove(&plain, section, key), section),
            };
        }
    }
    // With cheats still on, those that never ran are kept off.
    for entry in (1..).map_while(|at| note(&format!("{OFF}{at}"))) {
        if let Some((list, line)) = entry.split_once('|').filter(|_| !cheats_are_theirs) {
            plain = ini::remove_line(&plain, list, line);
        }
    }
    plain = ini::remove_code(&plain, "Gecko", NAME);
    for list in ["Gecko_Enabled", "Gecko_Disabled"] {
        plain = ini::remove_line(&plain, list, &omoios);
    }
    (ini::remove_section(&plain, NOTES), Some(rate))
}

fn about(id: &str, known: &Known, hardcore: bool) -> String {
    let mut says = if TRIED.contains(&id) { vec![CAN_BREAK] } else { vec![UNTRIED, CAN_BREAK] };
    if known.rates == TO_120 {
        says.push(STOPS_AT_120);
    }
    if known.japans {
        says.push(JAPANS_CUTSCENES);
    }
    if hardcore && !known.code.is_empty() {
        says.push(HARDCORE);
    }
    says.join(" ")
}

/// Whether Dolphin runs only codes RetroAchievements has approved
/// (`ShouldCodeBeActivated`, Core/AchievementManager.cpp). Hardcore mode is
/// on unless it is switched off (`RA_HARDCORE_ENABLED`,
/// Core/Config/AchievementSettings.cpp).
fn hardcore(config: &Path) -> bool {
    let text = ini::read(&config.join("RetroAchievements.ini")).unwrap_or_default();
    super::achievements::on(config) && ini::get(&text, "Achievements", "HardcoreEnabled").is_none_or(|value| packs::is_true(&value))
}

/// The choice for the game's settings. `None` for a disc nothing is known of.
pub fn smooth(app: &AppHandle, title_id: &str, revision: Option<u16>) -> Option<Smooth> {
    let id = super::controllers::game_id(title_id)?;
    let known = known(id, revision)?;
    let now = packs::rate(app, id).ok()?.filter(|rate| known.rates.contains(rate));
    let config = super::install::user_dir(app).ok()?.join("Config");
    Some(Smooth { now, own: None, rates: known.rates.to_vec(), screen: None, about: about(id, &known, hardcore(&config)) })
}

/// Runs the game at this rate from its next start, or at its own.
pub fn set(app: &AppHandle, title_id: &str, revision: Option<u16>, rate: Option<u32>) -> Result<(), String> {
    const NOT_FOR_THIS: &str = "This game can't run at that many frames a second.";
    let id = super::controllers::game_id(title_id).ok_or(NOT_FOR_THIS)?;
    if rate.is_some_and(|rate| !known(id, revision).is_some_and(|known| known.rates.contains(&rate))) {
        return Err(NOT_FOR_THIS.to_string());
    }
    packs::change_own_file(app, id, revision, |files| {
        files.rate = rate;
        Ok(files.own_text().to_string())
    })
}

/// Before the game starts: writes the rate picked afresh, as the player may
/// have changed Dolphin's settings since, or put in a disc of another
/// revision, whose code is another. A file that can't be read is left as it
/// is and the game starts, as it does with no rate picked.
pub fn prepare(app: &AppHandle, title_id: &str, revision: Option<u16>) -> Result<(), String> {
    let Some(id) = super::controllers::game_id(title_id) else {
        return Ok(());
    };
    if !matches!(packs::rate(app, id), Ok(Some(_))) {
        return Ok(());
    }
    packs::change_own_file(app, id, revision, |files| Ok(files.own_text().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_settings(own: &str, settings: &str, graphics: &str) -> Files {
        Files {
            shipped: vec![String::new(); 4],
            user: vec![String::new(), String::new(), own.to_string(), String::new()],
            own: 2,
            settings: settings.to_string(),
            graphics: graphics.to_string(),
            rate: None,
        }
    }

    fn files(own: &str) -> Files {
        with_settings(own, "", "")
    }

    fn at(files: &Files, id: &str, revision: u16, rate: u32) -> String {
        put_in(files, &known(id, Some(revision)).unwrap(), rate)
    }

    fn get(text: &str, key: &str) -> Option<String> {
        ini::get(text, "Core", key)
    }

    #[test]
    fn only_a_disc_the_wiki_names_has_the_choice() {
        let rates = |id: &str, revision: Option<u16>| known(id, revision).map(|known| known.rates.to_vec());
        let (to_120, to_240) = (Some(TO_120.to_vec()), Some(TO_240.to_vec()));
        for id in ["SSPE52", "SSPP52", "SSPX52", "SSPY52", "SSPJGD", "SKYE52", "SKYP52", "SK8E52", "SK8P52"] {
            assert_eq!(rates(id, None), to_120, "{id} speeds up above 120");
        }
        for id in ["SVXE52", "SVXP52"] {
            assert_eq!(rates(id, Some(0)), to_240);
            assert_eq!(rates(id, Some(1)), to_240);
            assert_eq!(rates(id, Some(2)), None, "a revision nobody has a code for");
            assert_eq!(rates(id, None), None, "one Omoio couldn't read");
        }
        assert_eq!(rates("SKNE52", Some(0)), to_240);
        assert_eq!(rates("SKNP52", Some(0)), to_240);
        for id in ["SQIE4Q", "SKNJ52", "SSPJ52", "SSPE5", "", "GZLE01"] {
            assert_eq!(rates(id, Some(0)), None, "{id}");
        }
    }

    #[test]
    fn each_disc_gets_its_own_code() {
        let first = |id: &str, revision| known(id, Some(revision)).unwrap().code.first().copied();
        assert_eq!(first("SSPP52", 2), Some("0402124C 38000000"));
        assert_eq!(first("SSPJGD", 0), Some("04027A00 38000000"));
        assert_eq!(first("SKYP52", 0), Some("040293EC 38000000"));
        assert_eq!(first("SVXP52", 0), Some("049963D0 60000000"));
        assert_eq!(first("SVXP52", 1), Some("0499655C 60000000"));
        assert_eq!(first("SKNE52", 0), Some("04155FBC 60000000"));
        assert_eq!(first("SKNP52", 0), Some("0414F51C 60000000"));
        assert_eq!(first("SK8P52", 0), None);
    }

    /// Two words of eight, and after a code that puts instructions in, `C2`,
    /// as many lines as it says.
    #[test]
    fn the_codes_are_whole() {
        for id in ["SSPP52", "SSPJGD", "SKYP52", "SVXP52", "SKNE52", "SKNP52"] {
            for revision in [0, 1] {
                let lines = known(id, Some(revision)).unwrap().lines(120);
                let mut at = 0;
                while at < lines.len() {
                    let (kind, count) = (&lines[at][..2], &lines[at][9..]);
                    at += 1 + if kind == "C2" { usize::from_str_radix(count, 16).unwrap() } else { 0 };
                }
                assert_eq!(at, lines.len(), "{id}");
                let hex = |word: &str| word.len() == 8 && word.bytes().all(|byte| byte.is_ascii_hexdigit());
                assert!(lines.iter().all(|line| line.split_once(' ').is_some_and(|(a, b)| hex(a) && hex(b))), "{id}");
            }
        }
    }

    #[test]
    fn sixty_is_the_code_and_the_processor() {
        let text = at(&files(""), "SSPP52", 2, 60);
        assert_eq!(ini::lines(&text, "Gecko"), ["$Omoio frames a second [SuperSamus]", "0402124C 38000000"]);
        assert_eq!(ini::lines(&text, "Gecko_Enabled"), ["$Omoio frames a second"]);
        assert_eq!(get(&text, "EnableCheats").as_deref(), Some("True"));
        assert_eq!(get(&text, "Overclock").as_deref(), Some("1.5"));
        assert_eq!(get(&text, "VIOverclockEnable"), None);
        assert_eq!(taken_out(&text), (String::new(), Some(60)), "nothing is left");
    }

    #[test]
    fn above_sixty_dolphin_asks_for_more_pictures() {
        for (rate, factor) in [(120, "2.0"), (144, "2.4"), (240, "4.0")] {
            let text = at(&files(""), "SKNP52", 0, rate);
            assert_eq!(get(&text, "VIOverclockEnable").as_deref(), Some("True"));
            assert_eq!(get(&text, "VIOverclock").as_deref(), Some(factor));
            assert!(text.contains("046F2F60 00000000"), "its own limit goes too");
            assert_eq!(taken_out(&text), (String::new(), Some(rate)));
        }
        assert!(!at(&files(""), "SKNP52", 0, 60).contains("046F2F60"));
    }

    #[test]
    fn trap_team_needs_no_code_and_no_cheats() {
        let text = at(&files(""), "SK8P52", 0, 60);
        assert!(!text.contains("Gecko") && get(&text, "EnableCheats").is_none());
        assert_eq!(get(&text, "Overclock").as_deref(), Some("1.5"));
        assert_eq!(taken_out(&text), (String::new(), Some(60)));
    }

    const PLAYERS: &str = "# mine\r\n[Core]\r\nOverclockEnable = True\r\nOverclock = 2.0\r\nVIOverclock = 1.2\r\n\r\n\
        [Gecko]\r\n$60 FPS\r\n0402124C 38000000\r\n$Moon jump [Me]\r\n04000000 00000001\r\n\r\n\
        [Gecko_Enabled]\r\n$Moon jump\r\n[Controls]\r\nWiimoteProfile1 = Omoio SSPP52 1\r\n";

    #[test]
    fn everything_of_the_players_is_as_it_was_after() {
        for (id, revision) in [("SSPP52", 2), ("SVXP52", 1), ("SK8P52", 0), ("SKNE52", 0)] {
            for &rate in known(id, Some(revision)).unwrap().rates {
                let text = at(&files(PLAYERS), id, revision, rate);
                assert_eq!(get(&text, "Overclock").as_deref(), Some("2.0"), "their own speed");
                assert_eq!(taken_out(&text), (PLAYERS.to_string(), Some(rate)), "{id} at {rate}");
            }
        }
        assert_eq!(taken_out(PLAYERS), (PLAYERS.to_string(), None));
    }

    /// The same line in the player's own copy of the code doesn't cost Omoio's
    /// its line.
    #[test]
    fn a_player_with_the_same_code_keeps_it() {
        let text = at(&files(PLAYERS), "SSPP52", 2, 60);
        assert_eq!(text.matches("0402124C 38000000").count(), 2);
    }

    #[test]
    fn a_code_that_was_off_stays_off() {
        // Moon jump is in the list of those on, but cheats are off, so it
        // never ran.
        let before = files(PLAYERS);
        let mut after = before.clone();
        after.user[2] = at(&before, "SSPP52", 2, 60);
        assert!(packs::cheats_on(&after));
        assert_eq!(packs::running(&after), ["Omoio frames a second"]);
        // One that did run still does.
        let mut before = files(&PLAYERS.replace("[Core]", "[Core]\r\nEnableCheats = True"));
        before.user[2] = at(&before, "SSPP52", 2, 60);
        assert_eq!(packs::running(&before), ["Moon jump", "Omoio frames a second"]);
        // Trap Team turns no cheats on, so nothing has to be kept off.
        assert!(!at(&files(PLAYERS), "SK8P52", 0, 60).contains("Gecko_Disabled"));
    }

    /// Dolphin's window shows cheats as on while a rate is picked, so a code
    /// switched on there is meant to run, now and at Original.
    #[test]
    fn a_code_switched_on_in_dolphin_since_runs() {
        let before = files(&format!("{PLAYERS}[ActionReplay_Enabled]\r\n$One Dolphin no longer has\r\n"));
        let text = at(&before, "SSPP52", 2, 60);
        assert_eq!(taken_out(&text).0, before.own_text(), "nothing was switched on");

        let new = ini::add_lines(&text, "Gecko", &["$Big heads [Me]", "04000000 00000002"]);
        let mut now = before.clone();
        now.user[2] = taken_out(&ini::add_line(&new, "Gecko_Enabled", "$Big heads")).0;
        assert_eq!(packs::running(&now), ["Big heads"], "Moon jump never ran, and still doesn't");
        // As at each start, and at Original after that.
        now.user[2] = at(&now, "SSPP52", 2, 60);
        assert_eq!(packs::running(&now), ["Big heads", "Omoio frames a second"]);
        now.user[2] = taken_out(&now.user[2]).0;
        assert_eq!(packs::running(&now), ["Big heads"]);

        // One of those Omoio kept off, as Dolphin writes its lists then.
        let mut now = before.clone();
        now.user[2] = taken_out(&ini::remove_line(&text, "Gecko_Disabled", "$Moon jump")).0;
        assert_eq!(packs::running(&now), ["Moon jump"]);
    }

    #[test]
    fn a_change_without_the_revision_keeps_the_code() {
        for (id, revision) in [("SVXP52", 0), ("SVXP52", 1), ("SK8P52", 0), ("SKNP52", 0)] {
            let text = at(&files(""), id, revision, 120);
            assert_eq!(known_by_code(id, &text), known(id, Some(revision)), "{id} {revision}");
        }
        assert_eq!(known_by_code("SVXP52", ""), None);
        assert_eq!(known_by_code("GZLE01", ""), None);
    }

    #[test]
    fn a_speed_set_for_the_game_with_the_switch_on_for_every_game_stays() {
        let every = "[Core]\nOverclockEnable = True\nOverclock = 2.0\n";
        let text = at(&with_settings("[Core]\nOverclock = 1.2\n", every, ""), "SK8P52", 0, 60);
        assert_eq!(get(&text, "Overclock").as_deref(), Some("1.2"));
        let off = at(&with_settings("[Core]\nOverclock = 1.2\n", "", ""), "SK8P52", 0, 60);
        assert_eq!(get(&off, "Overclock").as_deref(), Some("1.5"), "it wasn't in use");
        assert_eq!(taken_out(&off).0, "[Core]\nOverclock = 1.2\n");
    }

    #[test]
    fn cheats_the_player_switched_off_for_the_game_are_off_again() {
        let own = "[Core]\nEnableCheats = False\n";
        let text = at(&files(own), "SSPP52", 2, 120);
        assert_eq!(get(&text, "EnableCheats").as_deref(), Some("True"));
        assert_eq!(taken_out(&text).0, own);
    }

    #[test]
    fn a_processor_that_is_fast_for_every_game_is_left() {
        let speed = |settings: &str| get(&at(&with_settings("", settings, ""), "SK8P52", 0, 60), "Overclock");
        assert_eq!(speed("[Core]\nOverclockEnable = True\nOverclock = 2.0\n"), None);
        assert_eq!(speed("[Core]\nOverclockEnable = True\nOverclock = 1.2\n").as_deref(), Some("1.5"));
        assert_eq!(speed("[Core]\nOverclockEnable = False\nOverclock = 2.0\n").as_deref(), Some("1.5"));
    }

    #[test]
    fn vsync_for_every_game_is_off_for_this_one_above_sixty() {
        let vsync = |own: &str, rate| {
            let text = at(&with_settings(own, "", "[Hardware]\nVSync = True\n"), "SKNE52", 0, rate);
            assert_eq!(taken_out(&text).0, own);
            ini::get(&text, "Video_Hardware", "VSync")
        };
        assert_eq!(vsync("", 60), None);
        assert_eq!(vsync("", 120).as_deref(), Some("False"));
        let chosen = "[Video_Hardware]\nVSync = True\n";
        assert_eq!(vsync(chosen, 120).as_deref(), Some("True"), "picked for this game, it is the player's");
    }

    #[test]
    fn a_setting_changed_in_dolphin_since_is_the_players() {
        let text = at(&files(""), "SK8P52", 0, 120).replace("Overclock = 1.5", "Overclock = 1.75").replace("= 2.0", "= 2");
        assert_eq!(taken_out(&text).0, "[Core]\nOverclockEnable = True\nOverclock = 1.75\n");
    }

    #[test]
    fn the_row_says_what_is_known() {
        let says = |id: &str, hardcore| about(id, &known(id, Some(0)).unwrap(), hardcore);
        assert_eq!(says("SVXP52", false), format!("{UNTRIED} {CAN_BREAK}"));
        assert_eq!(says("SSPP52", false), format!("{CAN_BREAK} {STOPS_AT_120}"), "it was tried");
        assert_eq!(says("SK8P52", true), format!("{UNTRIED} {CAN_BREAK} {STOPS_AT_120}"), "it needs no code");
        assert_eq!(says("SSPJGD", true), format!("{UNTRIED} {CAN_BREAK} {STOPS_AT_120} {JAPANS_CUTSCENES} {HARDCORE}"));
    }
}
