//! Dolphin's settings files, changed one value at a time.
//!
//! Dolphin keeps its settings in INI files: `[Section]` lines, then
//! `Key = Value` lines. It matches section names and keys without regard to
//! case, trims the spaces around both, takes quotes off a value and skips a
//! line starting with `#` (`IniFile::Load` and `IniFile::ParseLine` in
//! Source/Core/Common/IniFile.cpp, Dolphin 2609a, read 8 October 2026).
//! Omoio sets only the values it means to and leaves every other line as it
//! was, so whatever the user changed in Dolphin itself stays.

use std::io;
use std::path::Path;

/// The line ending a file already uses, so an edited file keeps its own.
fn line_ending(text: &str) -> &'static str {
    if text.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// The section a `[Name]` line opens, if it is one.
fn section_name(line: &str) -> Option<&str> {
    let line = line.trim();
    let inside = line.strip_prefix('[')?;
    Some(&inside[..inside.find(']')?])
}

/// The key and value of a `Key = Value` line.
fn key_value(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.starts_with('#') {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    let value = value.trim();
    let value = value
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(value);
    Some((key.trim(), value))
}

/// The value of `key` in `section`, as Dolphin would read it.
pub fn get(text: &str, section: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in text.lines() {
        if let Some(name) = section_name(line) {
            inside = name.eq_ignore_ascii_case(section);
        } else if inside {
            if let Some((found, value)) = key_value(line) {
                if found.eq_ignore_ascii_case(key) {
                    return Some(value.to_string());
                }
            }
        }
    }
    None
}

/// The text with `key` in `section` set to `value`: the line replaced where
/// it is, added at the end of its section, or added with a new section at
/// the end of the file.
pub fn set(text: &str, section: &str, key: &str, value: &str) -> String {
    let ending = line_ending(text);
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let wanted = format!("{key} = {value}");

    let start = lines
        .iter()
        .position(|line| section_name(line).is_some_and(|name| name.eq_ignore_ascii_case(section)));
    match start {
        Some(start) => {
            let end = lines[start + 1..]
                .iter()
                .position(|line| section_name(line).is_some())
                .map_or(lines.len(), |at| start + 1 + at);
            let found = lines[start + 1..end]
                .iter()
                .position(|line| key_value(line).is_some_and(|(found, _)| found.eq_ignore_ascii_case(key)));
            match found {
                Some(at) => lines[start + 1 + at] = wanted,
                None => {
                    // After the section's last value, ahead of any blank
                    // lines that part it from the next section.
                    let mut at = end;
                    while at > start + 1 && lines[at - 1].trim().is_empty() {
                        at -= 1;
                    }
                    lines.insert(at, wanted);
                }
            }
        }
        None => {
            lines.push(format!("[{section}]"));
            lines.push(wanted);
        }
    }
    let mut out = lines.join(ending);
    out.push_str(ending);
    out
}

/// The text without `key` in `section`, so Dolphin falls back to its own
/// default for it.
pub fn remove(text: &str, section: &str, key: &str) -> String {
    let ending = line_ending(text);
    let mut inside = false;
    let kept: Vec<&str> = text
        .lines()
        .filter(|line| {
            if let Some(name) = section_name(line) {
                inside = name.eq_ignore_ascii_case(section);
                return true;
            }
            !(inside && key_value(line).is_some_and(|(found, _)| found.eq_ignore_ascii_case(key)))
        })
        .collect();
    if kept.is_empty() {
        return String::new();
    }
    let mut out = kept.join(ending);
    out.push_str(ending);
    out
}

/// Whether Dolphin keeps a line of a section as it is rather than as a
/// value: one starting with `$`, `+` or `*`, a comment, or one with nothing
/// on either side of an `=` (`IniFile::Load`). Patches, codes and the lists
/// of which are on are kept this way.
fn is_kept_whole(line: &str) -> bool {
    if line.starts_with(['$', '+', '*', '#']) {
        return true;
    }
    key_value(line).is_none_or(|(key, value)| key.is_empty() && value.is_empty())
}

/// The lines Dolphin keeps whole in `section`, untrimmed and in the order
/// they come, from every `[section]` of that name in the file. Dolphin
/// skips a byte order mark at the start and empty lines, and opens a
/// section only with a `[` at the very start of a line.
pub fn lines(text: &str, section: &str) -> Vec<String> {
    let mut inside = false;
    let mut found = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            if let Some(name) = section_name(line) {
                inside = name.eq_ignore_ascii_case(section);
            }
        } else if inside && is_kept_whole(line) {
            found.push(line.to_string());
        }
    }
    found
}

/// The text with `line` added at the end of `section`, unless the section
/// has it already. A section that isn't there is added at the end of the
/// file.
pub fn add_line(text: &str, section: &str, line: &str) -> String {
    if lines(text, section).iter().any(|kept| kept.trim() == line.trim()) {
        return text.to_string();
    }
    add_lines(text, section, &[line])
}

/// The same for lines that belong together, such as a code, added whichever
/// of them the section already has.
pub fn add_lines(text: &str, section: &str, lines: &[&str]) -> String {
    let ending = line_ending(text);
    let mut all: Vec<String> = text.lines().map(str::to_string).collect();
    let start = all
        .iter()
        .position(|kept| section_name(kept).is_some_and(|name| name.eq_ignore_ascii_case(section)));
    match start {
        Some(start) => {
            let mut at = all[start + 1..]
                .iter()
                .position(|kept| section_name(kept).is_some())
                .map_or(all.len(), |next| start + 1 + next);
            while at > start + 1 && all[at - 1].trim().is_empty() {
                at -= 1;
            }
            all.splice(at..at, lines.iter().map(|line| line.to_string()));
        }
        None => {
            all.push(format!("[{section}]"));
            all.extend(lines.iter().map(|line| line.to_string()));
        }
    }
    let mut out = all.join(ending);
    out.push_str(ending);
    out
}

/// The text without any line in `section` that reads `line`, spaces aside,
/// and without the section once nothing is left in it.
pub fn remove_line(text: &str, section: &str, line: &str) -> String {
    let ending = line_ending(text);
    let mut kept: Vec<&str> = Vec::new();
    // Where the section's heading is in `kept`, while inside it.
    let mut heading: Option<usize> = None;
    let drop_if_empty = |kept: &mut Vec<&str>, heading: Option<usize>| {
        if let Some(at) = heading {
            if kept[at + 1..].iter().all(|rest| rest.trim().is_empty()) {
                kept.truncate(at);
            }
        }
    };
    for each in text.lines() {
        if let Some(name) = section_name(each) {
            drop_if_empty(&mut kept, heading);
            heading = name.eq_ignore_ascii_case(section).then_some(kept.len());
        } else if heading.is_some() && each.trim() == line.trim() {
            continue;
        }
        kept.push(each);
    }
    drop_if_empty(&mut kept, heading);
    if kept.iter().all(|rest| rest.trim().is_empty()) {
        return String::new();
    }
    let mut out = kept.join(ending);
    out.push_str(ending);
    out
}

/// The text without the sections `goes` picks by their name and the lines
/// under it.
fn without_sections(text: &str, goes: impl Fn(&str, &[&str]) -> bool) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut kept: Vec<&str> = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let next = lines[at + 1..].iter().position(|line| section_name(line).is_some()).map_or(lines.len(), |next| at + 1 + next);
        if !section_name(lines[at]).is_some_and(|name| goes(name, &lines[at + 1..next])) {
            kept.extend(&lines[at..next]);
        }
        at = next;
    }
    if kept.is_empty() {
        return String::new();
    }
    let ending = line_ending(text);
    kept.join(ending) + ending
}

/// The text without `section`.
pub fn remove_section(text: &str, section: &str) -> String {
    without_sections(text, |name, _| name.eq_ignore_ascii_case(section))
}

/// The text without `section` if nothing is in it.
pub fn drop_if_empty(text: &str, section: &str) -> String {
    without_sections(text, |name, lines| name.eq_ignore_ascii_case(section) && lines.iter().all(|line| line.trim().is_empty()))
}

/// The text without the code of this name in `section`: its `$Name` line,
/// whoever is named as its maker after it, and the lines under it up to the
/// next code or empty line.
pub fn remove_code(text: &str, section: &str, name: &str) -> String {
    let ending = line_ending(text);
    let (mut inside, mut going) = (false, false);
    let mut kept: Vec<&str> = Vec::new();
    for line in text.lines() {
        if let Some(found) = section_name(line) {
            inside = found.eq_ignore_ascii_case(section);
            going = false;
        } else if inside && line.starts_with(['$', '+']) {
            let title = line.trim_start_matches(['$', '+']);
            going = title.split('[').next().unwrap_or_default().trim() == name;
        } else if line.trim().is_empty() {
            going = false;
        }
        if !going {
            kept.push(line);
        }
    }
    drop_if_empty(&(kept.join(ending) + ending), section)
}

/// The text with each of `sections`, a name and its lines, written afresh in
/// place of the section of that name, or added at the end, and every other
/// section as it was. A second section of a replaced one's name goes, since
/// Dolphin would read its values over the new ones (`IniFile::Load` adds a
/// section of a name it has met to that one). A new file gets Windows' line
/// endings, as Dolphin writes its files there.
pub fn replace_sections(text: &str, sections: &[(String, Vec<String>)]) -> String {
    let ending = if text.contains('\n') { line_ending(text) } else { "\r\n" };
    let wanted = |name: &str| sections.iter().position(|(wanted, _)| wanted.eq_ignore_ascii_case(name));
    let mut written = vec![false; sections.len()];
    let mut out: Vec<String> = Vec::new();
    // Whether the lines met now belong to a section being replaced.
    let mut replacing = false;
    let add = |out: &mut Vec<String>, at: usize, written: &mut Vec<bool>| {
        if !written[at] {
            written[at] = true;
            out.push(format!("[{}]", sections[at].0));
            out.extend(sections[at].1.iter().cloned());
        }
    };
    for line in text.lines() {
        if let Some(name) = section_name(line) {
            replacing = match wanted(name) {
                Some(at) => {
                    add(&mut out, at, &mut written);
                    true
                }
                None => false,
            };
            if replacing {
                continue;
            }
        } else if replacing {
            continue;
        }
        out.push(line.to_string());
    }
    for at in 0..sections.len() {
        add(&mut out, at, &mut written);
    }
    let mut out = out.join(ending);
    out.push_str(ending);
    out
}

/// Reads a settings file, sets every value in `values` as (section, key,
/// value), and writes it back only if anything changed. A file that isn't
/// there yet is made; one that can't be read is left alone (`read`).
pub fn update(path: &Path, values: &[(&str, &str, &str)]) -> io::Result<()> {
    let before = read(path)?;
    let after = values
        .iter()
        .fold(before.clone(), |text, (section, key, value)| set(&text, section, key, value));
    if after == before {
        return Ok(());
    }
    write(path, &after)
}

/// Where a byte that isn't UTF-8 is kept while a file is read and changed:
/// as the character this far into Unicode's private use area, which `write`
/// turns back into the byte. Dolphin reads its files as bytes
/// (`IniFile::Load`, Common/IniFile.cpp, reads each line into a
/// `std::string`), so a line saved in another encoding, such as a name with
/// an ø from an editor that saves in the Windows code page, is one Dolphin
/// reads as it is, and changing another line must leave it so.
const RAW_BYTES: u32 = 0xF700;

fn is_raw(character: char) -> bool {
    (RAW_BYTES..RAW_BYTES + 0x100).contains(&u32::from(character))
}

/// The text of a file's bytes, with any that aren't UTF-8 kept as
/// `RAW_BYTES`. `None` when the text itself holds one of those characters,
/// which couldn't then be told from a kept byte.
fn decode(bytes: &[u8]) -> Option<String> {
    let mut text = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        if chunk.valid().chars().any(is_raw) {
            return None;
        }
        text.push_str(chunk.valid());
        text.extend(chunk.invalid().iter().filter_map(|&byte| char::from_u32(RAW_BYTES + u32::from(byte))));
    }
    Some(text)
}

/// The bytes `decode` read the text from, with Omoio's own changes in
/// UTF-8, as Dolphin writes its files.
fn encode(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len());
    for character in text.chars() {
        if is_raw(character) {
            bytes.push((u32::from(character) - RAW_BYTES) as u8);
        } else {
            bytes.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
        }
    }
    bytes
}

/// A settings file's text, to read or change. A file that isn't there is
/// empty. Any other failure to read it is an error, so a file Omoio couldn't
/// read is never written over as if it held nothing, the user's settings
/// with it. Bytes that aren't UTF-8 are kept (`RAW_BYTES`).
pub fn read(path: &Path) -> io::Result<String> {
    match std::fs::read(path) {
        Ok(bytes) => decode(&bytes).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "unexpected characters")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error),
    }
}

/// Writes a settings file read with `read`, its bytes put back as they
/// were, whole or not at all (`files::replace`), as Dolphin writes its own
/// (`IniFile::Save` and `File::RenameSync`, Common/IniFile.cpp and
/// Common/FileUtil.cpp).
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    crate::core::files::replace(path, encode(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOLPHIN_INI: &str = "[General]\r\nISOPaths = 0\r\n[Interface]\r\nConfirmStop = True\r\n\r\n[Core]\r\nGFXBackend = D3D\r\n";

    #[test]
    fn values_are_read_the_way_dolphin_reads_them() {
        assert_eq!(get(DOLPHIN_INI, "interface", "confirmstop").as_deref(), Some("True"));
        assert_eq!(get("[A]\nName = \"spaced value\"\n", "A", "Name").as_deref(), Some("spaced value"));
        assert_eq!(get("[A]\n# Name = 1\n", "A", "Name"), None, "a comment");
        assert_eq!(get(DOLPHIN_INI, "Core", "ConfirmStop"), None, "another section's key");
    }

    #[test]
    fn a_value_is_changed_where_it_is() {
        let text = set(DOLPHIN_INI, "Interface", "ConfirmStop", "False");
        assert_eq!(
            text,
            "[General]\r\nISOPaths = 0\r\n[Interface]\r\nConfirmStop = False\r\n\r\n[Core]\r\nGFXBackend = D3D\r\n"
        );
    }

    #[test]
    fn a_new_value_goes_at_the_end_of_its_section() {
        let text = set(DOLPHIN_INI, "interface", "PauseOnFocusLost", "False");
        assert_eq!(
            text,
            "[General]\r\nISOPaths = 0\r\n[Interface]\r\nConfirmStop = True\r\nPauseOnFocusLost = False\r\n\r\n[Core]\r\nGFXBackend = D3D\r\n"
        );
    }

    #[test]
    fn a_new_section_goes_at_the_end() {
        assert_eq!(set("", "Input", "BackgroundInput", "False"), "[Input]\nBackgroundInput = False\n");
        let text = set("[Core]\nGFXBackend = D3D\n", "Input", "BackgroundInput", "False");
        assert_eq!(text, "[Core]\nGFXBackend = D3D\n[Input]\nBackgroundInput = False\n");
    }

    #[test]
    fn setting_the_same_value_changes_nothing() {
        assert_eq!(set(DOLPHIN_INI, "Core", "GFXBackend", "D3D"), DOLPHIN_INI);
    }

    #[test]
    fn a_value_can_be_taken_out() {
        let text = remove(DOLPHIN_INI, "core", "gfxbackend");
        assert_eq!(text, "[General]\r\nISOPaths = 0\r\n[Interface]\r\nConfirmStop = True\r\n\r\n[Core]\r\n");
        assert_eq!(remove(DOLPHIN_INI, "General", "Missing"), DOLPHIN_INI);
    }

    /// A made-up game file in the shape Dolphin's own come in.
    const GAME_INI: &str = "\u{feff}# GAME01 - A game\n\n[Core]\nCPUThread = False\n\n[OnFrame]\n# Add patches here.\n$Fix hang\n0x80001234:dword:0x60000000\n\n[Gecko]\n$Speed = 2x [Someone]\n*Runs faster.\n04001234 00000001\n";

    #[test]
    fn whole_lines_are_read_the_way_dolphin_keeps_them() {
        assert_eq!(
            lines(GAME_INI, "onframe"),
            ["# Add patches here.", "$Fix hang", "0x80001234:dword:0x60000000"]
        );
        // A name with an `=` in it is still a whole line, not a value.
        assert_eq!(lines(GAME_INI, "Gecko"), ["$Speed = 2x [Someone]", "*Runs faster.", "04001234 00000001"]);
        assert!(lines(GAME_INI, "Core").is_empty(), "values are not whole lines");
        assert!(lines(GAME_INI, "Missing").is_empty());
        // Every section of the same name counts, in order.
        assert_eq!(lines("[A]\n$One\n[B]\n$Two\n[a]\n$Three\n", "A"), ["$One", "$Three"]);
    }

    #[test]
    fn a_line_goes_at_the_end_of_its_section_once() {
        let text = add_line(GAME_INI, "OnFrame", "$Other");
        assert!(text.contains("0x80001234:dword:0x60000000\n$Other\n\n[Gecko]"), "{text}");
        assert_eq!(add_line(&text, "OnFrame", "$Other"), text, "already there");
        assert_eq!(add_line("", "Gecko_Enabled", "$Speed"), "[Gecko_Enabled]\n$Speed\n");
        assert_eq!(
            add_line("[Controls]\r\nWiimoteSource0 = 1\r\n", "OnFrame_Enabled", "$Fix hang"),
            "[Controls]\r\nWiimoteSource0 = 1\r\n[OnFrame_Enabled]\r\n$Fix hang\r\n"
        );
    }

    #[test]
    fn a_line_is_taken_out_and_an_empty_section_with_it() {
        let text = "[Controls]\nWiimoteSource0 = 1\n[OnFrame_Enabled]\n$One\n$Two\n[Gecko_Enabled]\n$One\n";
        assert_eq!(
            remove_line(text, "OnFrame_Enabled", "$One"),
            "[Controls]\nWiimoteSource0 = 1\n[OnFrame_Enabled]\n$Two\n[Gecko_Enabled]\n$One\n",
            "only that section's line goes"
        );
        let text = remove_line(text, "OnFrame_Enabled", "$One");
        let text = remove_line(&text, "OnFrame_Enabled", "$Two");
        assert_eq!(text, "[Controls]\nWiimoteSource0 = 1\n[Gecko_Enabled]\n$One\n");
        assert_eq!(remove_line("[Gecko_Enabled]\n$One\n\n", "Gecko_Enabled", "$One"), "");
    }

    #[test]
    fn whole_sections_are_written_afresh_and_the_rest_kept() {
        let text = "# A comment\r\n[A]\r\nOld = 1\r\n\r\n[B]\r\nMine = 2\r\n[a]\r\nOld = 3\r\n";
        let sections = [
            ("A".to_string(), vec!["New = 1".to_string()]),
            ("C".to_string(), vec!["Added = 1".to_string()]),
        ];
        assert_eq!(
            replace_sections(text, &sections),
            "# A comment\r\n[A]\r\nNew = 1\r\n[B]\r\nMine = 2\r\n[C]\r\nAdded = 1\r\n",
            "the second [a] would have been read over the new one"
        );
        assert_eq!(replace_sections("", &sections[..1]), "[A]\r\nNew = 1\r\n");
        assert_eq!(replace_sections("[B]\nMine = 2\n", &sections[..1]), "[B]\nMine = 2\n[A]\nNew = 1\n");
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("omoio-dolphin-ini-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn bytes_that_arent_utf8_are_written_back_as_they_were() {
        let dir = scratch("bytes");
        let path = dir.join("Dolphin.ini");
        // A path with an ø saved in the Windows code page, as one byte.
        let before = b"[General]\r\nISOPath0 = C:\\Spil\\R\xF8d\r\n[Interface]\r\nConfirmStop = True\r\n";
        std::fs::write(&path, before).unwrap();
        update(&path, &[("Interface", "ConfirmStop", "False")]).unwrap();
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"[General]\r\nISOPath0 = C:\\Spil\\R\xF8d\r\n[Interface]\r\nConfirmStop = False\r\n"
        );
        // Omoio's own values go in as UTF-8, as Dolphin writes them.
        update(&path, &[("General", "SkylandersCollectionPath", "C:\\Brugere\\Søren")]).unwrap();
        let after = std::fs::read(&path).unwrap();
        assert!(after.windows(2).any(|pair| pair == "ø".as_bytes()));
        assert!(after.starts_with(b"[General]\r\nISOPath0 = C:\\Spil\\R\xF8d\r\n"));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing left beside it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_cant_be_read_is_left_alone() {
        let dir = scratch("unreadable");
        // A folder in the file's place can't be read as one.
        let path = dir.join("GFX.ini");
        std::fs::create_dir_all(path.join("inside")).unwrap();
        assert!(read(&path).is_err());
        assert!(update(&path, &[("Settings", "InternalResolution", "3")]).is_err());
        assert!(path.join("inside").is_dir());
        // A file that isn't there is empty, and made.
        let missing = dir.join("Logger.ini");
        assert_eq!(read(&missing).unwrap(), "");
        update(&missing, &[("Options", "WriteToFile", "True")]).unwrap();
        assert_eq!(std::fs::read_to_string(&missing).unwrap(), "[Options]\nWriteToFile = True\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_character_omoio_keeps_bytes_as_is_refused_rather_than_misread() {
        assert_eq!(decode("a\u{F7F8}b".as_bytes()), None);
        assert_eq!(decode(b"plain").as_deref(), Some("plain"));
        assert_eq!(encode(&decode(b"R\xF8d \xC3\xB8").unwrap()), b"R\xF8d \xC3\xB8");
    }

    #[test]
    fn a_code_and_its_section_come_out_as_they_went_in() {
        let before = "[Gecko]\r\n$Mine\r\n04000000 00000001\r\n\r\n[Core]\r\nEnableCheats = True\r\n";
        let code = ["$Omoio's [Someone]", "04000000 00000001", "04000004 00000002"];
        let with = add_lines(before, "Gecko", &code);
        assert_eq!(lines(&with, "Gecko").len(), 5, "also the line the other code has");
        assert_eq!(remove_code(&with, "Gecko", "Omoio's"), before);
        assert_eq!(remove_code(before, "Gecko", "Omoio's"), before);
        assert_eq!(remove_code(&add_lines("", "Gecko", &code), "Gecko", "Omoio's"), "");
        assert_eq!(remove_code(&with, "Gecko", "Mine").matches('$').count(), 1);
    }

    #[test]
    fn a_section_goes_whole_and_an_empty_one_only_when_empty() {
        let text = "# top\n[A]\nx = 1\n[B]\n\n[C]\ny = 2\n";
        assert_eq!(remove_section(text, "a"), "# top\n[B]\n\n[C]\ny = 2\n");
        assert_eq!(drop_if_empty(text, "B"), "# top\n[A]\nx = 1\n[C]\ny = 2\n");
        assert_eq!(drop_if_empty(text, "A"), text);
        assert_eq!(remove_section("[A]\nx = 1\n", "A"), "");
    }
}
