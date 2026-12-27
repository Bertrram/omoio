//! Community packs: what an emulator's community publishes for a game, such
//! as RPCS3's patches and Cemu's graphic packs, in one shape for the
//! interface. Each emulator says where its packs come from and fills these
//! in; nothing here reads a file.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pack {
    /// The emulator's own key for the pack, handed back unchanged to switch it.
    pub id: String,
    pub name: String,
    /// What kind of pack it is, such as Graphics, Mods or Fixes, for grouping.
    pub kind: String,
    /// What it does, in its makers' words.
    pub about: String,
    /// Who made it, and its version, in a line.
    pub by: String,
    pub on: bool,
    /// Whether it can be switched on for the copy of the game installed.
    pub applies: bool,
    /// Why it can't, when it can't.
    pub needs: Option<String>,
    /// Why it is on without being asked, when it is.
    pub on_because: Option<String>,
    /// What to know before it is switched on: what it can do that switching it
    /// off doesn't undo, or what it needs and was seen to do.
    #[serde(default)]
    pub warning: Option<String>,
    /// Whether the player added it through Omoio, which can then remove it.
    #[serde(default)]
    pub added: bool,
    /// Choices within the pack, such as a frame rate.
    pub choices: Vec<PackChoice>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackChoice {
    /// The choice's own name, empty when the pack gives it none.
    pub name: String,
    pub options: Vec<String>,
    pub chosen: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Packs {
    /// False until the packs have been downloaded.
    pub have_list: bool,
    /// Who makes them, for the line at the top: "the RPCS3 community".
    pub source: String,
    /// Why there are none to show, when the emulator knows: a game that has
    /// to be played once first, for instance.
    pub waiting: Option<String>,
    /// Whether the packs come with the emulator itself, as Dolphin's do:
    /// there is nothing to download and no newer list to look for, so the
    /// interface offers neither.
    #[serde(default)]
    pub with_emulator: bool,
    /// Whether the player can add a pack of their own to this game.
    #[serde(default)]
    pub can_add: bool,
    /// Whether an update kept the player's old packs in a folder of their own
    /// and they haven't been told yet.
    #[serde(default)]
    pub kept_aside: bool,
    pub packs: Vec<Pack>,
}

/// Whether a pack's name says it runs the game at more frames a second than
/// it was made for. RPCS3's list has hundreds of "Unlock FPS" and "60 FPS",
/// and also "30 FPS" and "High FPS Fixes", which leave the game as fast as it
/// was or put something right (patch.yml, read 25 December 2026).
pub fn is_more_frames(name: &str) -> bool {
    let name: String = name.to_lowercase().split_whitespace().collect();
    ["60fps", "120fps", "unlockfps"].iter().any(|more| name.contains(more))
        && !["30fps", "fix"].iter().any(|other| name.contains(other))
}

/// A pack among what was dropped on the window.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct DroppedPack {
    /// Empty when it can't be told before it is unpacked.
    pub name: String,
    /// The games in the library it is for.
    pub games: Vec<String>,
    /// Which game it is for shows only once it is unpacked.
    pub game_unknown: bool,
    /// Why it can't be added, when it can't.
    pub why: Option<String>,
}

/// A pack that was added, and one of the games it is for.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AddedPack {
    pub name: String,
    pub title_id: String,
    pub title: String,
    pub console: super::console::Console,
}

/// A pack switched on or off, with the choices made within it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PackChange {
    pub id: String,
    pub on: bool,
    #[serde(default)]
    pub choices: BTreeMap<String, String>,
}

/// Whether a game takes the figures an emulator's figure maker makes for it.
/// Imaginators checks a factory signature on the figures released for it,
/// which a made figure doesn't carry, and a community pack can switch that
/// check off.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MadeFigures {
    pub check: Check,
    /// The pack that switches the check off, as the Community packs list
    /// names it. Empty when the game checks nothing.
    pub pack: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    /// The game takes made figures as they are.
    #[default]
    None,
    /// The pack is on in the game running now.
    Passed,
    /// The pack is on, and counts from the game's next start.
    NextStart,
    /// The user switched the pack off.
    Off,
    /// The emulator's packs aren't downloaded.
    NotDownloaded,
    /// The packs are downloaded, but this one isn't among them.
    Missing,
    /// The game checks, and nothing switches it off.
    Never,
}

#[cfg(test)]
mod tests {
    use super::is_more_frames;

    #[test]
    fn a_pack_for_more_frames_is_told_by_its_name() {
        for name in ["60 FPS", "Unlock FPS", "Full 60FPS", "120 fps"] {
            assert!(is_more_frames(name), "{name}");
        }
        for name in ["30 FPS", "High FPS Fixes", "60FPS Fix", "Lock to 30 FPS instead of 60 FPS", "Disable SPU MLAA", ""] {
            assert!(!is_more_frames(name), "{name}");
        }
    }
}
