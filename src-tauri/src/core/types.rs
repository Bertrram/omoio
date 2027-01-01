use serde::Serialize;

#[derive(Serialize)]
pub struct HardwareInfo {
    pub cpu: CpuInfo,
    pub memory: MemoryInfo,
    pub gpu: Option<GpuInfo>,
    pub display: Option<DisplayInfo>,
}

#[derive(Serialize)]
pub struct CpuInfo {
    pub brand: String,
    pub physical_cores: Option<usize>,
    pub logical_cores: usize,
}

#[derive(Serialize)]
pub struct MemoryInfo {
    pub total_bytes: u64,
}

#[derive(Serialize)]
pub struct GpuInfo {
    pub name: String,
    /// Its maker's PCI vendor id.
    pub vendor_id: u32,
    pub dedicated_memory_bytes: u64,
}

#[derive(Serialize)]
pub struct DisplayInfo {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
}

/// A library entry as the interface needs it.
///
/// Two different absences, told apart on purpose. `set_up` is false for a game
/// added from the catalogue that has no files yet. `available` is false for a
/// game that does have files, on a drive that is not plugged in right now,
/// which is normal rather than broken.
#[derive(Serialize)]
pub struct GameEntry {
    #[serde(flatten)]
    pub game: crate::core::library::Game,
    /// How it can be played with a friend, or `None` while its console can't
    /// (core/coop/shown.rs).
    pub friend: Option<crate::core::coop::shown::WithFriend>,
    /// The version the emulator runs, read from its own files where it keeps
    /// updates of its own (`EmulatorBackend::running_version`), so the pages
    /// show the one the patches are matched against.
    pub running_version: Option<String>,
    /// How long it has been played in Omoio and when it was last, in Unix
    /// seconds (core/playtime.rs). 0 for never.
    pub played_seconds: u64,
    pub last_played: u64,
    pub available: bool,
    /// Where an unavailable game was looked for, said without its whole
    /// path: the drive, and the folder or file's own name (`where_it_was`).
    pub looked_in: Option<String>,
    /// Whether the drive an unavailable game is on is out. When it is there,
    /// the game was moved or deleted, and reconnecting a drive is no help.
    pub drive_away: bool,
    pub set_up: bool,
    /// The dump's own tile art, copied somewhere we control so it still shows
    /// when the drive holding the game is unplugged.
    pub cover: Option<String>,
    /// "dump" for the game's own icon, "rawg" for a RAWG cover.
    pub cover_source: Option<&'static str>,
    /// What this game's emulator can do, so the interface shows only what
    /// applies.
    pub features: crate::core::console::Features,
    /// Whether the portal menu works in this game. The emulator offering a
    /// portal is not enough: the menu has been played through with three
    /// games only, so the interface asks this rather than the title.
    pub portal_menu: bool,
    /// For a Skylanders game the menu doesn't work in, the line its page
    /// shows: "The portal menu doesn't work in this version yet. It works in
    /// the Wii U version." Where the menu is
    /// offered untested, that it is.
    pub portal_note: Option<String>,
    /// For Imaginators, what works of the figures an emulator makes
    /// (`figures::made_figures_note`).
    pub figures_note: Option<&'static str>,
    /// The toy the game is played with, which picks the menu over it.
    /// `None` for a game played without one.
    pub toy: Option<crate::core::toys::Toy>,
    /// Whether the toy's menu works in this game, the portal menu among
    /// them (`toys::offers_menu`), for what opens it: the Portal button and
    /// Big Picture's button setting. The same as `portal_menu` for a
    /// Skylanders game, which keeps its own Skylanders things on that.
    pub toy_menu: bool,
    /// For a Disney Infinity or LEGO Dimensions game the menu doesn't work
    /// in, the line its page shows: "The base menu doesn't work in this
    /// version yet. It works in the PS3 version." (`toys::page_note`). A
    /// Skylanders game's line is `portal_note`.
    pub toy_note: Option<String>,
    /// Whether the game's page offers to get its figures' pictures
    /// (`figure_pictures::offered`): a Skylanders game's where `portal_menu`
    /// is, and a Disney Infinity or LEGO Dimensions game's where its menu
    /// works and the picture reader knows the game.
    pub figure_pictures: bool,
    /// For a game played in Omoio, what its pages say beside the list's
    /// rating, with or without one shown (`tested::played`).
    pub tested: Option<crate::core::tested::Played>,
    /// What this version of a toy game is known to do wrong, and the version
    /// to play instead (`which_version::of_owned`).
    pub advice: Option<crate::core::which_version::Advice>,
}

#[derive(Clone, Serialize)]
pub struct Progress {
    pub stage: String,
    pub bytes: u64,
    pub total: u64,
}

/// Where a game was, for a player whose game isn't there: the drive, and
/// the name of its folder or file, such as `drive E:, "Skylanders Giants"`.
/// Never the whole path, which names a player's own folders. Players were
/// told to reconnect a drive with nothing unplugged that they knew of
/// (Discord, tyler_durden100, December 2026).
pub fn where_it_was(path: &std::path::Path) -> String {
    let drive = match path.components().next() {
        Some(std::path::Component::Prefix(prefix)) => Some(prefix.as_os_str().to_string_lossy().into_owned()),
        _ => None,
    };
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned());
    match (drive, name) {
        (Some(drive), Some(name)) => format!("drive {drive}, \"{name}\""),
        (Some(drive), None) => format!("drive {drive}"),
        (None, Some(name)) => format!("\"{name}\""),
        (None, None) => String::new(),
    }
}

/// Whether the drive or share `path` is on can't be reached.
pub fn drive_is_away(path: &std::path::Path) -> bool {
    path.ancestors().last().is_some_and(|root| !root.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_gone_from_a_drive_that_is_there_is_told_from_a_drive_that_is_out() {
        assert!(!drive_is_away(&std::env::temp_dir().join("no such game")));
        let free = (b'D'..=b'Z').map(|letter| format!("{}:\\", letter as char)).find(|root| !std::path::Path::new(root).exists());
        assert!(drive_is_away(&std::path::Path::new(&free.unwrap()).join("Games")));
    }

    #[test]
    fn a_missing_game_is_placed_by_its_drive_and_name_only() {
        assert_eq!(where_it_was(std::path::Path::new("/media/a player/Skylanders Giants")), "\"Skylanders Giants\"");
        #[cfg(windows)]
        {
            let path = std::path::Path::new(r"E:\Games\PS3\Skylanders Giants");
            assert_eq!(where_it_was(path), "drive E:, \"Skylanders Giants\"");
            assert_eq!(where_it_was(std::path::Path::new(r"D:\Spyro.iso")), "drive D:, \"Spyro.iso\"");
        }
    }
}
