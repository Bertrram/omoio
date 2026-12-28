//! Where Windows itself says a player's own copy of an emulator is: a program
//! running now, a shortcut in the Start menu, or what its installer wrote to
//! the registry. No drive and no folder of the player's is looked through.

#[cfg(windows)]
use super::processes;
use std::path::{Path, PathBuf};
use tauri::AppHandle;
#[cfg(windows)]
use tauri::Manager;
#[cfg(windows)]
use windows::core::HSTRING;
#[cfg(windows)]
use windows::Win32::Foundation::ERROR_SUCCESS;
#[cfg(windows)]
use windows::Win32::System::Registry::{
    RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};

/// What stays behind in every emulator, and why.
pub const CONTROLLERS: &str = "Controllers. Omoio sets yours up itself.";
pub const SETTINGS: &str = "Settings. Omoio keeps its own, and you can change them on each game's page.";
pub const SAVE_STATES: &str =
    "Save states. They only work in the version that made them. Your saved games come over.";

/// Said when a drive with an old emulator's saves on it is away. Its usual
/// folder isn't looked in instead, as it may hold older ones.
pub fn saves_away(emulator: &str, place: &Path) -> String {
    let drive = drive(place);
    format!("{emulator} keeps its saves on drive {drive}, which isn't connected. Connect it, then look again.")
}

/// "E:", or a share's name.
pub fn drive(path: &Path) -> String {
    match path.components().next() {
        Some(std::path::Component::Prefix(prefix)) => prefix.as_os_str().to_string_lossy().trim_start_matches(r"\\?\").to_string(),
        _ => String::new(),
    }
}

/// The sentence for `count` things, and none for none of them.
pub fn counted(count: usize, one: &str, many: &str) -> Option<String> {
    match count {
        0 => None,
        1 => Some(one.to_string()),
        _ => Some(many.replace("{n}", &count.to_string())),
    }
}

/// A settings file as text, empty when there is none. One that is there and
/// can't be read is an error: it can say that the saves are somewhere else,
/// and the usual folder may hold older ones.
pub fn settings(emulator: &str, file: &Path) -> Result<String, String> {
    match std::fs::read(file) {
        Ok(held) => Ok(String::from_utf8_lossy(&held).trim_start_matches('\u{feff}').to_string()),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(why) => {
            crate::omoio_log::line(&format!("Bring over: couldn't read {}: {why}", file.display()));
            Err(format!(
                "Omoio couldn't read {emulator}'s settings, which say where its games and saves are. \
                 Another program may be using them. Close it, then look again."
            ))
        }
    }
}

/// The whole numbers in an ini file's `section`, by their keys.
pub fn numbers(text: &str, section: &str) -> Vec<(String, u64)> {
    let mut inside = false;
    let mut found = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[') {
            inside = name.trim_end_matches(']') == section;
        } else if let Some((key, number)) = line.split_once('=').filter(|(key, _)| inside && !key.trim().is_empty()) {
            found.extend(number.trim().parse().ok().map(|number| (key.trim().to_string(), number)));
        }
    }
    found
}

/// Said when one of these folders is there and can't be opened, so what is
/// in it isn't taken for nothing.
pub fn shut(emulator: &str, folders: &[PathBuf]) -> Option<String> {
    let is_shut = |folder: &&PathBuf| std::fs::read_dir(folder).is_err() && std::fs::symlink_metadata(folder).is_ok();
    let folder = folders.iter().find(is_shut)?;
    crate::omoio_log::line(&format!("Bring over: couldn't open {}", folder.display()));
    Some(format!("Omoio couldn't open a folder {emulator} keeps its saves in, so some of them aren't listed here."))
}

/// An emulator of the player's own isn't looked for on Linux yet, so none is
/// offered to bring over (bring_over.rs).
#[cfg(target_os = "linux")]
pub fn programs(_app: &AppHandle, _exe: &str, _name: &str, _emudeck: &str) -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(windows)]
/// The programs called `exe`, such as "rpcs3.exe". A shortcut is opened only
/// when it, or the folder it is in, has `name` in its own name. `emudeck` is
/// where EmuDeck puts the program among its emulators
/// (functions/helperFunctions.ps1 line 14, EmuDeck/emudeck-we).
pub fn programs(app: &AppHandle, exe: &str, name: &str, emudeck: &str) -> Vec<PathBuf> {
    let appdata = app.path().data_dir().ok();
    let menus = [appdata.clone(), std::env::var_os("ProgramData").map(PathBuf::from)];
    let menus = menus.into_iter().flatten().map(|data| data.join(r"Microsoft\Windows\Start Menu\Programs"));
    // What the player pinned to the taskbar.
    let pinned = appdata.iter().map(|data| data.join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"));
    let menus = menus.chain(pinned);
    let mut found = processes::named(exe);
    found.extend(appdata.iter().map(|data| data.join(r"EmuDeck\Emulators").join(emudeck).join(exe)));
    found.extend(menus.flat_map(|menu| in_menu(&menu, exe, name)));
    found.extend([HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().filter_map(|root| {
        let key = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{exe}");
        Some(PathBuf::from(registry_text(root, &key, "")?.trim_matches('"')))
    }));
    found.retain(|program| program.is_file());
    found
}

#[cfg(windows)]
fn in_menu(menu: &Path, exe: &str, name: &str) -> Vec<PathBuf> {
    let entries = |folder: &Path| std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
    let shortcut = |path: &PathBuf| path.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("lnk"));
    let target = |path: PathBuf| {
        let (target, _) = crate::start_game::shortcut::read(&path)?;
        (target.file_name().is_some_and(|file| file.eq_ignore_ascii_case(exe)) && target.is_file()).then_some(target)
    };
    let named = |path: &PathBuf| {
        path.file_name().is_some_and(|file| file.to_string_lossy().to_lowercase().contains(&name.to_lowercase()))
    };
    // A folder can hold a shortcut for each game, made by every copy there
    // has been (rpcs3qt/shortcut_utils.cpp line 179).
    let inside = |path: PathBuf| if path.is_dir() { entries(&path).collect() } else { vec![path] };
    let mut found: Vec<PathBuf> = entries(menu).filter(named).flat_map(inside).filter(shortcut).filter_map(target).collect();
    found.sort();
    found.dedup();
    found
}

#[cfg(windows)]
/// A text in the registry. An empty `value` is the key's own.
pub fn registry_text(root: HKEY, key: &str, value: &str) -> Option<String> {
    let mut text = [0u16; 1024];
    let mut size = std::mem::size_of_val(&text) as u32;
    // Fills in the buffer handed over, of the size given.
    let status = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            &HSTRING::from(value),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let held = &text[..text.iter().position(|&c| c == 0).unwrap_or(text.len())];
    (status == ERROR_SUCCESS && !held.is_empty()).then(|| String::from_utf16_lossy(held))
}

#[cfg(windows)]
pub fn registry_number(root: HKEY, key: &str, value: &str) -> Option<u32> {
    let mut number = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // Fills in the u32 handed over, of the size given.
    let status = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            &HSTRING::from(value),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut number as *mut u32).cast()),
            Some(&mut size),
        )
    };
    (status == ERROR_SUCCESS).then_some(number)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A folder of its own for a test, gone when it ends.
    pub(crate) struct Folder(pub PathBuf);

    impl Folder {
        pub(crate) fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("omoio-old-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Folder(root)
        }

        pub(crate) fn file(&self, at: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(at);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_the_numbers_under_their_heading_are_read() {
        let text = "[Users]\r\nBLES01689=5\r\n[Playtime]\r\nBLES01689=7200000\r\nBLUS30968=@Invalid()\r\n=9\r\n[Notes]\r\nBLUS1=3\r\n";
        assert_eq!(numbers(text, "Playtime"), [("BLES01689".to_string(), 7_200_000)]);
    }

    #[cfg(windows)]
    #[test]
    fn only_shortcuts_with_the_emulators_name_are_followed() {
        let dir = std::env::temp_dir().join(format!("omoio-old-places-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (menu, program) = (dir.join("Programs"), dir.join("D").join("rpcs3.exe"));
        for folder in [menu.join("RPCS3"), menu.join("Private"), dir.join("D")] {
            std::fs::create_dir_all(folder).unwrap();
        }
        std::fs::write(&program, "").unwrap();
        std::fs::write(dir.join("D").join("notes.exe"), "").unwrap();
        let link = |at: &str, to: &Path| crate::start_game::shortcut::write(&menu.join(at), to, "", "").unwrap();
        link(r"Private\A game.lnk", &program);
        assert!(in_menu(&menu, "rpcs3.exe", "rpcs3").is_empty());
        link("RPCS3 notes.lnk", &dir.join("D").join("notes.exe"));
        assert!(in_menu(&menu, "rpcs3.exe", "rpcs3").is_empty());
        link(r"RPCS3\A game.lnk", &program);
        let found = in_menu(&menu, "rpcs3.exe", "rpcs3");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].canonicalize().unwrap(), program.canonicalize().unwrap());

        // One of a copy that is gone, first by name, and one of a second copy.
        for copy in ["gone", "E"] {
            std::fs::create_dir_all(dir.join(copy)).unwrap();
            std::fs::write(dir.join(copy).join("rpcs3.exe"), "").unwrap();
        }
        link(r"RPCS3\A first.lnk", &dir.join("gone").join("rpcs3.exe"));
        link(r"RPCS3\B game.lnk", &dir.join("E").join("rpcs3.exe"));
        std::fs::remove_dir_all(dir.join("gone")).unwrap();
        assert_eq!(in_menu(&menu, "rpcs3.exe", "rpcs3").len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn what_the_registry_lacks_is_none() {
        assert!(registry_text(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "SystemRoot").is_some());
        assert_eq!(registry_text(HKEY_CURRENT_USER, r"Software\Omoio has no such key", ""), None);
        assert_eq!(registry_number(HKEY_CURRENT_USER, r"Software\Omoio has no such key", "Any"), None);
    }
}
