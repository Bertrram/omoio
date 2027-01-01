//! One file to send when asking for help: which versions, which hardware,
//! one session's log and Omoio's own. The user's names, folders, internet
//! addresses and anything shaped like a key are taken out of all of it
//! (`clean`), and Omoio's settings and Cemu's keys file are never read into
//! it.

use crate::core::pad_layout::{Pad, Player};
use crate::core::playlog::Session;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

/// The most of one log a report holds, from its start and from its end
/// each. An hour's RPCS3 log can pass 15 MB, more than a chat takes, and
/// what matters sits at the two ends.
const HALF: usize = 2 * 1024 * 1024;

/// `title_id` is the game the report is about. A session's is that session's.
pub fn write(app: &AppHandle, title_id: Option<&str>, session: Option<&Session>, to: &Path) -> Result<(), String> {
    let text = clean(&compose(app, title_id, session), &mine(app));
    std::fs::write(to, text).map_err(|e| {
        crate::omoio_log::line(&format!("couldn't save a report: {e}"));
        "Couldn't save the report there. Pick another folder.".to_string()
    })
}

fn compose(app: &AppHandle, title_id: Option<&str>, session: Option<&Session>) -> String {
    let hardware = crate::hardware::detect();
    let gb = |bytes: u64| bytes.div_ceil(1 << 30);
    // What is asked first of nearly everyone comes first.
    let mut lines = vec!["Omoio report".to_string()];
    match title_id.and_then(|title_id| crate::commands::game_and_emulator(app, title_id).ok()) {
        Some((backend, game)) => lines.extend(game_lines(app, backend, &game)),
        // Gone from the library since.
        None => lines.extend(session.map(|session| format!("Game: {} ({}, {:?})", session.title, session.title_id, session.console))),
    }
    lines.extend([
        format!("Omoio: {}", env!("CARGO_PKG_VERSION")),
        system_line(),
        format!("Processor: {}, {} threads", hardware.cpu.brand, hardware.cpu.logical_cores),
        format!("Memory: {} GB", gb(hardware.memory.total_bytes)),
        match &hardware.gpu {
            Some(gpu) => format!("Graphics: {}, {} GB", gpu.name, gb(gpu.dedicated_memory_bytes)),
            None => "Graphics: not detected".into(),
        },
    ]);
    if let Some(display) = &hardware.display {
        lines.push(format!("Display: {}x{} at {} Hz", display.width, display.height, display.refresh_hz));
    }
    lines.extend(machine_lines(&machine(app)));
    let mut named = Vec::new();
    for backend in crate::backends::all() {
        // Dolphin is listed once for each of its consoles.
        if named.contains(&backend.name()) {
            continue;
        }
        named.push(backend.name());
        let version = backend.detect_version(app).unwrap_or_else(|| "not installed".into());
        lines.push(format!("{}: {version}", backend.name()));
    }
    let firmware = crate::backends::rpcs3::firmware::detect_version(app);
    lines.push(format!("PS3 firmware: {}", firmware.unwrap_or_else(|| "not installed".into())));

    if let Some(session) = session {
        let ended = session.started.parse::<u64>().map(|at| crate::omoio_log::stamp(at.saturating_mul(1000)));
        lines.push(String::new());
        lines.push(format!(
            "Session: {} UTC, {} seconds, {}",
            ended.unwrap_or_default(),
            session.seconds,
            session.ending.describe().to_lowercase()
        ));
        lines.extend(session.summary.clone());
        lines.push(format!("\n==== The session's log ====\n{}", read(Path::new(&session.log_file))));
    }
    let ours = crate::omoio_log::read().map(|log| ends(&log, HALF)).unwrap_or_default();
    lines.push(format!("\n==== Omoio's log ====\n{ours}"));
    lines.join("\n")
}

/// Which copy of which game, in which emulator, with whose controllers.
fn game_lines(app: &AppHandle, backend: &dyn crate::backends::EmulatorBackend, game: &crate::core::library::Game) -> Vec<String> {
    let running = backend.running_version(app, game).map(|version| format!(", version {version}")).unwrap_or_default();
    let connected = crate::pads::connected();
    let players = crate::controllers::current(app, &game.title_id, &connected).players;
    vec![
        format!("Game: {} ({}, {:?}{running})", game.title, game.title_id, game.console),
        format!("Played in: {} {}", backend.name(), backend.detect_version(app).unwrap_or_else(|| "not installed".into())),
        format!("Controllers: {}", player_words(&players, &connected)),
        format!("Picture now: {}", picture_line(app, backend, game)),
    ]
}

/// Who plays with what, and what is plugged in besides.
fn player_words(players: &[Player], connected: &[Pad]) -> String {
    let is_in = |pad: &Pad| connected.iter().any(|each| each.device == pad.device);
    let mut words: Vec<String> = players
        .iter()
        .enumerate()
        .filter(|(_, player)| !player.pad.is_none())
        .map(|(at, Player { pad, .. })| {
            let away = if is_in(pad) || pad.is_keyboard() { "" } else { " (not plugged in)" };
            format!("player {} has {}{away}", at + 1, pad.name)
        })
        .collect();
    let spare = connected.iter().filter(|pad| !players.iter().any(|player| player.pad.device == pad.device));
    words.extend(spare.map(|pad| format!("nobody has {}", pad.name)));
    if words.is_empty() { "none".to_string() } else { words.join(", ") }
}

/// What decides how large and how fast a game is drawn, less what the lines
/// above it in a report already say.
struct Machine {
    /// Every screen's size, and whether Omoio is on it.
    screens: Vec<(u32, u32, bool)>,
    shares_memory: Option<bool>,
    power: crate::hardware::Power,
}

fn machine(app: &AppHandle) -> Machine {
    let window = app.get_webview_window("main");
    let on = window.as_ref().and_then(|window| window.current_monitor().ok().flatten());
    let on = on.map(|monitor| *monitor.position());
    let screens = window.and_then(|window| window.available_monitors().ok()).unwrap_or_default();
    Machine {
        screens: screens
            .iter()
            .map(|screen| (screen.size().width, screen.size().height, Some(*screen.position()) == on))
            .collect(),
        shares_memory: crate::hardware::shares_memory(),
        power: crate::hardware::power(),
    }
}

fn machine_lines(machine: &Machine) -> Vec<String> {
    let screens: Vec<String> = machine
        .screens
        .iter()
        .map(|(width, height, on)| format!("{width}x{height}{}", if *on { " (Omoio is on it)" } else { "" }))
        .collect();
    vec![
        format!("Screens: {}", if screens.is_empty() { "not detected".into() } else { screens.join(", ") }),
        format!(
            "Graphics memory: {}",
            match machine.shares_memory {
                Some(true) => "shared with the processor",
                Some(false) => "the card's own",
                None => "not known whether shared",
            }
        ),
        format!(
            "Power: {}, energy saver {}",
            if machine.power.on_battery { "on battery" } else { "not on battery" },
            if machine.power.saving { "on" } else { "off" }
        ),
    ]
}

/// A game's picture as it is set now, and the size Omoio gave its emulator.
fn picture_line(app: &AppHandle, backend: &dyn crate::backends::EmulatorBackend, game: &crate::core::library::Game) -> String {
    let picture = crate::hardware::screen(app).and_then(|screen| backend.picture(app, game, &screen));
    let settings = crate::commands::settings_path(app).map(|file| crate::core::settings::Settings::load(&file)).unwrap_or_default();
    let set = if backend.console() == crate::core::console::Console::Ps3 {
        settings.tuned_scale.map(|scale| format!("{scale}%"))
    } else {
        settings.tuned_for.iter().any(|name| name == backend.name()).then(|| "once".to_string())
    };
    picture_words(picture.as_ref().map(|picture| (picture.now_size.as_str(), picture.now.as_str())), set.as_deref())
}

fn picture_words(now: Option<(&str, &str)>, set: Option<&str>) -> String {
    let now = now.map_or("not known".to_string(), |(size, value)| format!("{size}, set to {value}"));
    format!("{now}. Sized by Omoio: {}", set.unwrap_or("no"))
}

/// What Omoio's log says as a game starts, so a report of a slow or blurry
/// game has it as it was then.
pub fn start_line(app: &AppHandle, backend: &dyn crate::backends::EmulatorBackend, game: &crate::core::library::Game) -> String {
    let mut parts = vec![format!("Starting {} in {}", game.title_id, backend.name()), format!("Picture: {}", picture_line(app, backend, game))];
    parts.extend(machine_lines(&machine(app)));
    parts.join(". ")
}

#[cfg(windows)]
fn system_line() -> String {
    format!(
        "Windows: {}, build {}",
        sysinfo::System::long_os_version().unwrap_or_else(|| "unknown".into()),
        sysinfo::System::kernel_version().unwrap_or_else(|| "unknown".into())
    )
}

#[cfg(not(windows))]
use crate::linux::system_line;

fn read(log: &Path) -> String {
    crate::core::files::read_ends(log, HALF as u64).unwrap_or_else(|_| "This log isn't there any more.".into())
}

/// The first and last `half` bytes of a log, in whole lines.
fn ends(text: &str, half: usize) -> String {
    if text.len() <= half * 2 {
        return text.to_string();
    }
    let first = text[..text.floor_char_boundary(half)].rfind('\n').map_or(0, |at| at + 1);
    let from = text.ceil_char_boundary(text.len() - half);
    let last = text[from..].find('\n').map_or(text.len(), |at| from + at + 1);
    format!("{}[{} KB in the middle left out]\n{}", &text[..first], (last - first) / 1024, &text[last..])
}

/// What of this user's may turn up in a log.
struct Mine {
    /// Folders every Omoio has, and what to call them.
    folders: Vec<(String, &'static str)>,
    names: Vec<String>,
    secrets: Vec<String>,
}

fn mine(app: &AppHandle) -> Mine {
    let folder = |path: tauri::Result<PathBuf>| path.ok().map(|path| path.join("Omoio").to_string_lossy().into_owned());
    let mut folders = Vec::new();
    folders.extend(folder(app.path().data_dir()).map(|path| (path, "<Omoio's data>")));
    folders.extend(folder(app.path().local_data_dir()).map(|path| (path, "<Omoio>")));
    folders.extend(std::env::var("SystemRoot").ok().map(|path| (path, "<Windows>")));

    let mut names: Vec<String> =
        ["USERNAME", "COMPUTERNAME", "USERDOMAIN"].iter().filter_map(|name| std::env::var(name).ok()).collect();
    names.extend(app.path().home_dir().ok().and_then(|home| Some(home.file_name()?.to_string_lossy().into_owned())));
    names.push(crate::backends::rpcs3::account::read(app).username);
    // Too short to be told from other words, or RPCS3's own name for its
    // user (its log says "user" throughout).
    names.retain(|name| name.chars().count() > 1 && !name.eq_ignore_ascii_case("user"));
    // Nor the one every Steam Deck has, which is in its controller's name too.
    names.retain(|name| cfg!(windows) || name != "deck");
    // The longest first, so a name inside another doesn't leave the rest.
    names.sort_by_key(|name| std::cmp::Reverse(name.len()));
    names.dedup();

    let settings = app.path().data_dir().map(|dir| dir.join("Omoio").join("settings.json"));
    let secrets = settings.ok().and_then(|file| crate::core::settings::Settings::load(&file).rawg_key);
    Mine { folders, names, secrets: secrets.into_iter().filter(|key| !key.is_empty()).collect() }
}

/// A text with this user's names, folders, addresses and keys taken out, as
/// in a report. Omoio's own log names full paths, which hold the user's name.
pub fn without_whose(app: &AppHandle, text: &str) -> String {
    clean(text, &mine(app))
}

fn clean(text: &str, mine: &Mine) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let mut line = without_paths(line, &mine.folders);
        for secret in &mine.secrets {
            line = line.replace(secret, "<key>");
        }
        line = without_addresses(&without_keys(&line));
        for name in &mine.names {
            line = without_name(&line, name);
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

fn is_slash(c: char) -> bool {
    c == '\\' || c == '/'
}

/// Every full path in a line, less what is said of it: which of `folders`
/// it is in, with the rest of it, or else only what kind of file it was.
/// Where a path ends can't always be told, as they hold spaces, so it is
/// taken to run on to a character no path has or to the next path, and some
/// of the line may go with it.
fn without_paths(line: &str, folders: &[(String, &'static str)]) -> String {
    let mut out = String::with_capacity(line.len());
    let mut at = 0;
    while at < line.len() {
        let rest = &line[at..];
        let before = line[..at].chars().next_back();
        let Some(root) = path_root(rest, before) else {
            let c = rest.chars().next().unwrap_or_default();
            out.push(c);
            at += c.len_utf8();
            continue;
        };
        if let Some((label, len)) = folders.iter().find_map(|(folder, label)| Some((label, within(rest, folder)?))) {
            out.push_str(label);
            at += len;
            continue;
        }
        let ends = |c: char| "\"<>|*?:\u{201c}\u{201d}".contains(c);
        let mut len = rest[root..].find(ends).map_or(rest.len(), |found| root + found);
        // The next path's drive letter would go with this one, and leave the
        // rest of it looking like no path. A plain share (2) holds nothing
        // that ends a path, so it goes with this one whole.
        let next = rest[root..len].char_indices().map(|(at, _)| root + at).find(|&at| {
            path_root(&rest[at..], rest[..at].chars().next_back()).is_some_and(|root| root > 2)
        });
        len = next.unwrap_or(len);
        // An apostrophe may be part of a quoted path, so the last one ends it.
        if before == Some('\'') {
            len = rest[..len].rfind('\'').unwrap_or(len);
        }
        out.push_str("<path>");
        out.push_str(kind_of_file(&rest[..len]));
        at += len;
    }
    out
}

/// How long the start of a full path is here: a drive, or a share on
/// another PC.
fn path_root(rest: &str, before: Option<char>) -> Option<usize> {
    let mut chars = rest.chars();
    let (first, second, third) = (chars.next()?, chars.next()?, chars.next()?);
    let inside_word = before.is_some_and(|c| c.is_alphanumeric());
    if first.is_ascii_alphabetic() && second == ':' && is_slash(third) && !inside_word {
        return Some(3);
    }
    if rest.starts_with("\\\\?\\UNC\\") {
        return Some(8);
    }
    let share = is_slash(first) && second == first && third.is_alphanumeric();
    // Not an address on the web, nor a slash doubled inside a path.
    (share && !inside_word && before.is_none_or(|c| c != ':' && !is_slash(c))).then_some(2)
}

/// How much of `path` the folder is, whichever way and however many times
/// its slashes are written, when the path is in it.
fn within(path: &str, folder: &str) -> Option<usize> {
    let mut left = path;
    for c in folder.trim_end_matches(is_slash).chars() {
        if is_slash(c) {
            let after = left.trim_start_matches(is_slash);
            if after.len() == left.len() {
                return None;
            }
            left = after;
        } else {
            let next = left.chars().next()?;
            if !next.to_lowercase().eq(c.to_lowercase()) {
                return None;
            }
            left = &left[next.len_utf8()..];
        }
    }
    left.chars().next().is_none_or(|c| is_slash(c) || "'\"".contains(c)).then_some(path.len() - left.len())
}

/// The ending of a file's name, for the kinds a report is about. Any other
/// may be part of a name, as in a folder called after `first.last`.
fn kind_of_file(path: &str) -> &'static str {
    const KINDS: [&str; 29] = [
        ".iso", ".wua", ".wux", ".wud", ".rvz", ".wbfs", ".gcz", ".ciso", ".wia", ".gcm", ".tgc", ".3ds", ".cci",
        ".cxi", ".3dsx", ".cia", ".rpx", ".elf", ".dol", ".bin", ".pkg", ".pup", ".sky", ".zip", ".7z", ".exe", ".dll",
        ".yml", ".ini",
    ];
    let path = path.trim_end().to_ascii_lowercase();
    KINDS.into_iter().find(|kind| path.ends_with(kind)).unwrap_or("")
}

/// Anything written as the 16 bytes of a disc's or title's key: 32 hex
/// digits in a row, or 16 pairs of them with a space, dash or colon between.
fn without_keys(line: &str) -> String {
    let bytes = line.as_bytes();
    let hex = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_hexdigit);
    let run = |from: usize| (from..).take_while(|&at| hex(at)).count();
    let mut out = String::with_capacity(line.len());
    let (mut at, mut kept) = (0, 0);
    while at < bytes.len() {
        let digits = run(at);
        let mut end = at + digits;
        let mut key = digits == 32;
        if digits == 2 && bytes.get(end).is_some_and(|between| b" -:".contains(between)) {
            let between = bytes[end];
            let mut pairs = 1;
            while pairs < 16 && bytes.get(end) == Some(&between) && run(end + 1) == 2 {
                end += 3;
                pairs += 1;
            }
            key = pairs == 16;
            if !key {
                end = at + digits;
            }
        }
        if key {
            out.push_str(&line[kept..at]);
            out.push_str("<key>");
            kept = end;
        }
        at = end.max(at + 1);
    }
    out.push_str(&line[kept..]);
    out
}

/// Every internet address in a text, with its port when it has one: a log
/// may hold this PC's or a friend's. A version of four numbers, 0.3.6.1, is
/// written the same way and goes too.
pub fn without_addresses(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let (mut at, mut kept) = (0, 0);
    while at < bytes.len() {
        let Some(len) = address(bytes, at) else {
            at += 1;
            continue;
        };
        out.push_str(&text[kept..at]);
        out.push_str("<address>");
        at += len;
        kept = at;
    }
    out.push_str(&text[kept..]);
    out
}

/// How long the internet address that starts here is, with its port.
fn address(text: &[u8], at: usize) -> Option<usize> {
    let bracketed = text[at] == b'[';
    let len = match ipv4(text, at) {
        Some(len) => len,
        None if bracketed => {
            let len = ipv6(text, at + 1)?;
            (text.get(at + 1 + len) == Some(&b']')).then_some(len + 2)?
        }
        // An IPv6 address holds colons itself, so only one in brackets is
        // written with a port.
        None => return ipv6(text, at),
    };
    let port = &text[at + len..];
    let digits = port.iter().skip(1).take_while(|b| b.is_ascii_digit()).count();
    Some(if port.first() == Some(&b':') && digits > 0 { len + 1 + digits } else { len })
}

/// Four numbers up to 255 with a dot between, which end there.
fn ipv4(text: &[u8], at: usize) -> Option<usize> {
    if at > 0 && text[at - 1].is_ascii_digit() {
        return None;
    }
    let mut end = at;
    for part in 0..4 {
        if part > 0 {
            (text.get(end) == Some(&b'.')).then_some(())?;
            end += 1;
        }
        let digits = text[end..].iter().take_while(|b| b.is_ascii_digit()).count();
        let number = text[end..end + digits].iter().fold(0u32, |n, b| n.saturating_mul(10).saturating_add(u32::from(b - b'0')));
        (1..=3).contains(&digits).then_some(())?;
        (number <= 255).then_some(())?;
        end += digits;
    }
    Some(end - at)
}

/// The longest IPv6 address from here to the end of a word, and the network
/// it is on (`%12`) when that is written after it.
fn ipv6(text: &[u8], at: usize) -> Option<usize> {
    /// Eight groups, the last two as an IPv4 address.
    const LONGEST: usize = 45;
    let in_word = |at: usize| text.get(at).is_some_and(u8::is_ascii_alphanumeric);
    if at > 0 && in_word(at - 1) {
        return None;
    }
    let part = |b: &&u8| b.is_ascii_hexdigit() || b":.".contains(b);
    let run = text[at..].iter().take(LONGEST).take_while(part).count();
    let written = std::str::from_utf8(&text[at..at + run]).ok()?;
    // Cheap to rule out: most of a log is words, times and numbers.
    if !written.contains("::") && written.matches(':').count() < 6 {
        return None;
    }
    let len = (2..=run).rev().find(|&len| {
        let found = &written[..len];
        !in_word(at + len) && found.contains(|c: char| c != ':') && found.parse::<std::net::Ipv6Addr>().is_ok()
    })?;
    let zone = text[at + len..].iter().skip(1).take_while(|b| b.is_ascii_alphanumeric()).count();
    Some(if text.get(at + len) == Some(&b'%') { len + 1 + zone } else { len })
}

/// A name wherever it stands as a word, in any case.
fn without_name(line: &str, name: &str) -> String {
    let part_of_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::with_capacity(line.len());
    let mut at = 0;
    while at < line.len() {
        let rest = &line[at..];
        let starts = !line[..at].chars().next_back().is_some_and(part_of_word);
        if let Some(len) = starts.then(|| starts_with_name(rest, name)).flatten() {
            if !rest[len..].chars().next().is_some_and(part_of_word) {
                out.push_str("<user>");
                at += len;
                continue;
            }
        }
        let c = rest.chars().next().unwrap_or_default();
        out.push(c);
        at += c.len_utf8();
    }
    out
}

fn starts_with_name(text: &str, name: &str) -> Option<usize> {
    let mut chars = text.char_indices();
    for wanted in name.chars() {
        let (_, c) = chars.next()?;
        if !c.to_lowercase().eq(wanted.to_lowercase()) {
            return None;
        }
    }
    Some(chars.next().map_or(text.len(), |(at, _)| at))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bob() -> Mine {
        Mine {
            folders: vec![
                ("C:\\Users\\Bob Smith\\AppData\\Roaming\\Omoio".into(), "<Omoio's data>"),
                ("C:\\Users\\Bob Smith\\AppData\\Local\\Omoio".into(), "<Omoio>"),
                ("C:\\WINDOWS".into(), "<Windows>"),
            ],
            names: vec!["Bob Smith".into(), "BOBS-PC".into(), "Åse".into()],
            secrets: vec!["not-hex-rawg-key".into()],
        }
    }

    #[test]
    fn the_machine_is_told_in_three_lines() {
        let mut machine = Machine {
            screens: vec![(3840, 2160, false), (1920, 1080, true)],
            shares_memory: Some(true),
            power: crate::hardware::Power { on_battery: true, saving: true },
        };
        assert_eq!(
            machine_lines(&machine),
            [
                "Screens: 3840x2160, 1920x1080 (Omoio is on it)",
                "Graphics memory: shared with the processor",
                "Power: on battery, energy saver on",
            ]
        );
        machine.screens.clear();
        machine.shares_memory = None;
        machine.power = Default::default();
        assert_eq!(
            machine_lines(&machine),
            ["Screens: not detected", "Graphics memory: not known whether shared", "Power: not on battery, energy saver off"]
        );
        // Nothing in it reads as an address or a key.
        let line = picture_words(Some(("2560 x 1440", "200")), Some("150%"));
        assert_eq!(line, "2560 x 1440, set to 200. Sized by Omoio: 150%");
        assert_eq!(cleaned(&line), line);
        assert_eq!(picture_words(None, None), "not known. Sized by Omoio: no");
    }

    #[test]
    fn the_controllers_are_told_with_who_has_them() {
        let pad = |device: &str, name: &str, handler: &str| Pad {
            device: device.into(),
            name: name.into(),
            handler: handler.into(),
            family: "generic".into(),
        };
        let player = |pad: Pad| Player { pad, buttons: Default::default(), mouse: 100 };
        let (xbox, sony) = (pad("XInput Pad #1", "Xbox controller 1", "XInput"), pad("DualSense 0", "DualSense", "SDL"));
        let nobody = player(pad("", "No controller", crate::core::pad_layout::NO_PAD));
        assert_eq!(
            player_words(&[player(xbox.clone()), nobody.clone()], &[sony]),
            "player 1 has Xbox controller 1 (not plugged in), nobody has DualSense"
        );
        assert_eq!(player_words(&[nobody.clone(), player(xbox.clone())], &[xbox]), "player 2 has Xbox controller 1");
        assert_eq!(player_words(&[nobody], &[]), "none");
    }

    fn cleaned(line: &str) -> String {
        clean(line, &bob()).trim_end_matches('\n').to_string()
    }

    #[test]
    fn omoios_own_folders_keep_what_is_in_them() {
        for (line, want) in [
            // As RPCS3, Cemu and Dolphin write them.
            ("CFG: Loading gem config: C:/Users/Bob Smith/AppData/Local/Omoio/rpcs3/config/gem.yml", "CFG: Loading gem config: <Omoio>/rpcs3/config/gem.yml"),
            ("[01:49] mlc01 path: C:\\Users\\bob smith\\AppData\\Local\\Omoio\\cemu\\portable\\mlc01", "[01:49] mlc01 path: <Omoio>\\cemu\\portable\\mlc01"),
            ("\"C:\\\\Users\\\\Bob Smith\\\\AppData\\\\Roaming\\\\Omoio\\\\logs\"", "\"<Omoio's data>\\\\logs\""),
            ("C:\\Windows\\system32\\Shader@0x0244(70,20-52): warning X3570", "<Windows>\\system32\\Shader@0x0244(70,20-52): warning X3570"),
        ] {
            assert_eq!(cleaned(line), want);
        }
        // A folder that only begins like one of them.
        assert_eq!(cleaned("at C:/Users/Bob Smith/AppData/Local/Omoio games/x.iso"), "at <path>.iso");
    }

    #[test]
    fn any_other_path_goes_whatever_is_in_it() {
        for (line, want) in [
            ("SYS: Disc: C:/Users/Bob Smith/My games/Trap Team (Europe) (En,Fr)/x.iso", "SYS: Disc: <path>.iso"),
            ("open('D:\\Bob's games\\a.wux', 3) failed", "open('<path>.wux', 3) failed"),
            ("path=\"E:\\Smith, Bob\\a b.rvz\" size=3", "path=\"<path>.rvz\" size=3"),
            ("Failed to obtain loader for D:\\Games\\Game.3ds", "Failed to obtain loader for <path>.3ds"),
            ("file:///C:/Users/Bob%20Smith/x", "file:///<path>"),
            ("\\\\?\\C:\\Users\\bob.smith", "\\\\?\\<path>"),
            ("from \\\\bobs-nas\\games\\a.iso", "from <path>.iso"),
            ("from //bobs-nas/games/a.iso", "from <path>.iso"),
            ("\\\\?\\UNC\\bobs-nas\\games", "<path>"),
            // Two on one line.
            ("copied C:\\games\\x.iso to D:\\Anna Jensen\\secret\\x.iso", "copied <path><path>.iso"),
            ("C:\\a\\b.iso;D:\\Anna Jensen\\y.iso", "<path><path>.iso"),
            ("C:\\a D:/Anna/y E:\\Anna\\z", "<path><path><path>"),
            ("C:\\a \\\\?\\D:\\Anna\\y.iso", "<path>?\\<path>.iso"),
            ("C:\\a \\\\?\\UNC\\annas-nas\\y.iso", "<path><path>.iso"),
            ("C:\\a \\\\annas-nas\\y.iso", "<path>.iso"),
            ("C:\\\\my games (EU)\\\\x.iso", "<path>.iso"),
            ("'C:\\Bob's\\a.iso' to 'D:\\Anna\\b.iso'", "'<path>'<path>.iso'"),
            ("C:\\a to C:\\Users\\Bob Smith\\AppData\\Local\\Omoio\\b", "<path><Omoio>\\b"),
        ] {
            assert_eq!(cleaned(line), want);
        }
    }

    #[test]
    fn what_isnt_a_path_stays() {
        for line in [
            "GET http://news.wapp.wii.com/v2/1/094/news.bin.08: Could not resolve host",
            "sys_fs_open(path=/dev_bdvd/PS3_GAME/USRDIR/EBOOT.BIN)",
            "PPU: 0:00:02.546755 {PPU[0x1000000] Thread (main_thread) [0x02172090]}",
            "PPU executable hash: PPU-0123456789abcdef0123456789abcdef01234567 (<- 3)",
            "Title ID: 00050000-10181f00",
            "",
        ] {
            assert_eq!(cleaned(line), line);
        }
    }

    #[test]
    fn names_go_only_as_whole_words() {
        assert_eq!(cleaned("host bobs-pc, user BOB SMITH."), "host <user>, user <user>.");
        assert_eq!(cleaned("hej åse"), "hej <user>");
        assert_eq!(cleaned("Bob Smithers BOBS-PC_2"), "Bob Smithers BOBS-PC_2");
    }

    #[test]
    fn nothing_shaped_like_a_key_is_left() {
        assert_eq!(cleaned("key 0x00112233445566778899AABBCCDDEEFF # disc"), "key 0x<key> # disc");
        assert_eq!(cleaned("00 11 22 33 44 55 66 77 88 99 aa bb cc dd ee ff"), "<key>");
        assert_eq!(cleaned("GET /games?key=not-hex-rawg-key&x"), "GET /games?key=<key>&x");
        assert_eq!(cleaned("mac 00:11:22:33:44:55"), "mac 00:11:22:33:44:55");
    }

    #[test]
    fn no_internet_address_is_left() {
        for (line, want) in [
            ("asked 203.0.113.7, then 198.51.100.24:3478.", "asked <address>, then <address>."),
            ("from 192.168.1.14:51820 to 10.0.0.1", "from <address> to <address>"),
            ("ip=203.0.113.7;x203.0.113.7/24 203.000.113.007", "ip=<address>;x<address>/24 <address>"),
            ("http://203.0.113.7:8080/a", "http://<address>/a"),
            ("203.0.113.7.", "<address>."),
            ("at 2001:db8::8a2e:370:7334, gone", "at <address>, gone"),
            ("at:2001:DB8:0:0:8:800:200C:417A: gone", "at:<address>: gone"),
            ("[2001:db8::1]:51820 and [fe80::1%12]:80", "<address> and <address>"),
            ("fe80::1c2d:3e4f%eth0 fd00::", "<address> <address>"),
            ("::ffff:203.0.113.7 (::1)", "<address> (<address>)"),
            ("2001:db8:1:2:3:4:203.0.113.7", "<address>"),
            ("SocketAddr { V6([2001:db8::1]:443) }", "SocketAddr { V6(<address>) }"),
            ("æ203.0.113.7ø", "æ<address>ø"),
            // Written the same way as an address.
            ("Omoio 0.3.6.1", "Omoio <address>"),
        ] {
            assert_eq!(cleaned(line), want);
            assert_eq!(without_addresses(line), want, "Copy");
        }
    }

    #[test]
    fn what_isnt_an_address_stays() {
        for line in [
            "RPCS3 v0.0.43-20395, Cemu 2.6-2, Dolphin 2609a, Omoio 0.5.0",
            "Operating system: Windows, Major: 10, Minor: 0, Build: 26300, 10.0.26300.1 driver 32.0.15.7688",
            "[12:34:56.789] 0:00:02.546755 {PPU[0x1000000] Thread (main_thread)}",
            "mac 00:11:22:33:44:55, 1:2:3, 16:9",
            "std::vector, Cafe::GX2, Dvd::Read(), :: and a::open",
            "PPU-0123456789abcdef0123456789abcdef01234567",
            "1.2.3 1.2.3.4000 256.1.1.1",
            "[1] [::] 5.",
            "",
        ] {
            assert_eq!(without_addresses(line), line);
        }
        assert_eq!(without_addresses("1.2.3.4\r\n\n5"), "<address>\r\n\n5", "the lines are kept as they are");
    }

    /// Every way of writing an address Rust has, for many addresses.
    #[test]
    fn any_address_goes_however_it_is_written() {
        use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
        let mut seed = 0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C835_u128;
        for n in 0..20_000u32 {
            seed = seed.wrapping_mul(0x2360_ED05_1FC6_5DA4_4385_DF64_9FCC_F645).wrapping_add(1);
            // Some groups all zero, as in most real addresses.
            let bits = (0..8).fold(seed, |bits, group| if n >> group & 1 == 1 { bits & !(0xffff << (group * 16)) } else { bits });
            let (four, six) = (Ipv4Addr::from((seed >> 64) as u32), Ipv6Addr::from(bits));
            if six.is_unspecified() {
                continue;
            }
            let port = (seed >> 100) as u16;
            for written in [
                four.to_string(),
                SocketAddr::from((four, port)).to_string(),
                six.to_string(),
                six.to_string().to_uppercase(),
                SocketAddr::from((six, port)).to_string(),
                six.segments().map(|group| format!("{group:04x}")).join(":"),
            ] {
                assert_eq!(without_addresses(&format!("to {written}, sent")), "to <address>, sent", "{written}");
            }
        }
    }

    #[test]
    fn a_long_log_keeps_its_two_ends_in_whole_lines() {
        let log: String = (0..1000).map(|n| format!("linje {n:04} æ\n")).collect();
        let kept = ends(&log, 100);
        assert!(kept.starts_with("linje 0000 æ\n") && kept.ends_with("linje 0999 æ\n"));
        assert!(kept.len() < 300 && kept.contains("left out]\nlinje 0"));
        assert_eq!(ends("short\n", 100), "short\n");
    }

    /// OMOIO_LOGS=<a folder of kept logs>: no path or name of this user is
    /// left in any of them.
    #[test]
    #[ignore = "needs real logs"]
    fn real_logs_come_out_clean() {
        let var = |name: &str| std::env::var(name).unwrap();
        let user = var("USERNAME");
        let mine = Mine {
            folders: vec![
                (format!("{}\\Omoio", var("APPDATA")), "<Omoio's data>"),
                (format!("{}\\Omoio", var("LOCALAPPDATA")), "<Omoio>"),
                (var("SystemRoot"), "<Windows>"),
            ],
            names: vec![user.clone(), var("COMPUTERNAME")],
            secrets: vec![],
        };
        for log in std::fs::read_dir(var("OMOIO_LOGS")).unwrap().flatten() {
            let text = clean(&read(&log.path()), &mine);
            let lower = text.to_lowercase();
            assert!(!lower.contains(":/users") && !lower.contains(":\\users"), "{:?}", log.path());
            assert!(!lower.contains(&format!("users/{}", user.to_lowercase())), "{:?}", log.path());
            println!("{:?}\n{}", log.file_name(), text.lines().filter(|l| l.contains('<')).take(12).collect::<Vec<_>>().join("\n"));
        }
    }
}
