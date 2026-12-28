//! The patch that takes the lag out of SWAP Force's menus on the Wii.
//!
//! The game waits for each picture in a loop Dolphin can't tell from work,
//! so the processor runs flat out for nothing. Dolphin has a patch for it
//! since 1 October 2026 (SuperSamus, pull request 14717, which measured 60
//! pictures a second becoming 73 at the start of Chapter 2), on by itself.
//! It is in `Sys/GameSettings/SVX.ini`, for every region, with a line for
//! each of the disc's two revisions that goes in only where the game's own
//! code is found (`ApplyPatches`, Core/PatchEngine.cpp). The release Omoio
//! installs is older and has no file of that name.
//!
//! So Omoio fetches that one file from Dolphin's own repository, as it is
//! there, and puts it where a newer Dolphin has it. It is GPL like the rest
//! of Dolphin, so it is never copied into Omoio, and Dolphin reads it, and
//! packs.rs lists it with a switch, as any file Dolphin comes with. A newer
//! Dolphin brings its own over it, and what a player has set for the game is
//! in another folder, `User/GameSettings`, which this never touches.

use super::install;
use crate::core::community::Pack;
use crate::session::Session;
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// The release Omoio installs, which is without the file, as 2609 and 2609b
/// are.
const WITHOUT_IT: &str = "2609a";

const FILE: &str = "SVX.ini";

/// The file as it was merged, at a commit, so it never changes.
const DOWNLOAD: &str = "https://raw.githubusercontent.com/dolphin-emu/dolphin/\
    0b4ebbfb94ff630963a3c94c1a6b47f991b68975/Data/Sys/GameSettings/SVX.ini";

/// SHA-256 of `DOWNLOAD`, as hex. 650 bytes, read 24 December 2026.
const SHA256: &str = "b5e835ddb5a368bc075945bbd020c696234fe97ab0dc1d56fd5f20720e672768";

/// How long the start of the game waits for 650 bytes, unless the player
/// stops it first.
const WAIT: Duration = Duration::from_secs(5);

/// SWAP Force, by the first three characters every region's disc shares.
fn is_swap_force(id: &str) -> bool {
    id.starts_with("SVX")
}

fn wanted(id: &str, dolphin: Option<&str>, have_file: bool) -> bool {
    is_swap_force(id) && dolphin == Some(WITHOUT_IT) && !have_file
}

/// Fetches the file before the game starts, once. Without it the game plays
/// as it did, and the next start tries again.
pub fn prepare(app: &AppHandle, id: &str) {
    let Ok(dir) = install::install_dir(app) else {
        return;
    };
    let file = install::sys_dir(&dir).join("GameSettings").join(FILE);
    if !wanted(id, install::detect_version(app).as_deref(), file.exists()) {
        return;
    }
    if let Some(Some(text)) = app.state::<Session>().wait_for(WAIT, fetch()) {
        let _ = crate::core::files::replace(&file, text);
    }
}

/// The file, if it is the one Omoio knows.
async fn fetch() -> Option<Vec<u8>> {
    use sha2::{Digest, Sha256};
    let request = crate::net::client().get(DOWNLOAD).header("User-Agent", "Omoio");
    let answer = crate::net::answer("GitHub", "Dolphin's patch for SWAP Force", request).await.ok()?;
    let bytes = answer.bytes().await.ok()?;
    let got: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    (got == SHA256).then(|| bytes.to_vec())
}

/// Says what the patch does, which Dolphin's file has only as a comment.
pub fn describe(id: &str, packs: &mut [Pack]) {
    for pack in packs.iter_mut().filter(|pack| is_swap_force(id) && pack.id == "OnFrame|Idle loop speed hack") {
        pack.about = "Takes the lag out of the menus, and makes the rest of the game a little faster.".to_string();
        pack.by = "by SuperSamus".to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_swap_force_in_a_dolphin_without_the_file_gets_it() {
        for id in ["SVXE52", "SVXF52", "SVXI52", "SVXP52", "SVXX52", "SVXY52"] {
            assert!(wanted(id, Some("2609a"), false), "{id}");
        }
        assert!(!wanted("SVXP52", Some("2609a"), true), "a file already there is left alone");
        assert!(!wanted("SVXP52", Some("2612"), false), "a newer Dolphin has its own say");
        assert!(!wanted("SVXP52", None, false), "no Dolphin");
        assert!(!wanted("SK8P52", Some("2609a"), false), "Trap Team");
    }

    /// Linux installs a later release, which has the file of its own.
    #[cfg(windows)]
    #[test]
    fn this_goes_when_dolphin_has_the_patch() {
        assert_eq!(super::super::release::VERSION, WITHOUT_IT, "take swap_force.rs out if the new release has SVX.ini");
    }

    /// Asks GitHub, so it runs only by hand.
    #[test]
    #[ignore]
    fn the_file_is_still_there() {
        let text = tauri::async_runtime::block_on(fetch()).expect("the file");
        assert!(String::from_utf8(text).unwrap().contains("$Idle loop speed hack"));
    }
}
