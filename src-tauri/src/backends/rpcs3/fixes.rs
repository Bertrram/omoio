//! The short list of fixes Omoio switches on by itself.
//!
//! Only a fix tied to named games, with its reason written down, may be on
//! without being asked. Anything that changes a game rather than fixing it waits for
//! the user. Every entry here was measured on a real session, reported by
//! players and in RPCS3's own issue for the game, or is in RPCS3's own
//! settings or patch notes for it, and its reason says what was seen. Omoio's
//! own patches are the exception: they come from reading the game's program, and
//! their reasons say what they are meant to do. A fix is applied once per game,
//! and not at all once the user has switched it themselves, so one they switch
//! off stays off.

use crate::session::Session;
use tauri::{AppHandle, Manager};

/// What a fix changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Switches on a patch from RPCS3's own patch list, or one Omoio made
    /// itself (`OWN` in patches.rs).
    Patch {
        hash: &'static str,
        name: &'static str,
        /// Said while the game doesn't run a version the patch is for: how
        /// it gets there. Empty for a patch made for every version, or for one
        /// the game doesn't get back to.
        waits: &'static str,
    },
    /// Sets one of the game's own RPCS3 settings, keyed the way
    /// `game_config` keys them.
    Setting {
        key: &'static str,
        value: &'static str,
    },
}

#[derive(Debug)]
pub struct Fix {
    /// Recorded per game once applied, so it is never applied twice.
    pub id: &'static str,
    pub serials: &'static [&'static str],
    pub change: Change,
    /// Only once the picture is drawn larger than the PS3's own, for a fault
    /// that isn't there at 100%.
    pub scaled_up: bool,
    /// Shown beside the patch or setting, so nobody has to wonder why it is on.
    /// A patch's says when Omoio turns it on, as it shows while it is off too.
    pub reason: &'static str,
}

/// Every release of LittleBigPlanet 3 that RPCS3's patch list names, from its
/// `lbp3_126title` anchor.
const LBP3: &[&str] = &[
    "BCES01663", "BCES02068", "BCUS81138", "BCUS98362", "BCAS20322", "NPEA00515", "NPUA81116",
    "NPHA80277",
];

/// Every Disney Infinity 1.0 disc (core/infinity.rs), then the releases of
/// 2.0 and 3.0 that RPCS3's own settings database names. Their picture comes
/// out far too bright unless RPCS3 writes and reads the colour and depth
/// buffers (RPCS3/rpcs3 issue 14572, which says so of all three games;
/// players on Omoio's Discord, December 2026). A later comment there adds
/// Strict Rendering Mode, which is left out: it costs speed and nobody
/// showed it was needed. The database has the same four, with Handle RSX
/// Memory Tiling as a fifth, for every release here but BLES01843 and
/// BLES01844 (api.rpcs3.net/config, read 24 December 2026). It has nothing
/// for the other releases of 2.0 and 3.0, so neither has this list.
///
/// For 3.0 the database also has PPU Decoder on its interpreter. That stays
/// the database's (game_config.rs), so a player gets the faster one the day
/// RPCS3 drops it.
const INFINITY: &[&str] = &[
    "BLUS30977", "BLES01842", "BLES01843", "BLES01844", "BLUS31418", "BLES02064", "BLUS31522",
    "BLES02147", "BLJS10323", "NPUB31657",
];
const INFINITY_BRIGHT: &str = "Without it this game's picture comes out far too bright.";

/// LittleBigPlanet 2 as RPCS3's patch list names it for update 01.33, then
/// LittleBigPlanet 3 as above. The MLAA patch's own notes name both games.
const LBP2_AND_3: &[&str] = &[
    "BCES00850", "BCES01086", "BCES01345", "BCES01346", "BCES01693", "BCES01694", "BCUS98245",
    "BCUS98372", "BCAS20113", "BCAS20201", "BCJS30058", "NPEA00324", "NPEA00437", "NPUA80662",
    "BCES01663", "BCES02068", "BCUS81138", "BCUS98362", "BCAS20322", "NPEA00515", "NPUA81116",
    "NPHA80277",
];

/// SWAP Force's mesh patch is written for each disc's own program (RPCS3's
/// patch list, read 24 December 2026): the American by Alex Shaffer, whose
/// notes name the fault, "When the resolution scale exceeds 100%, mesh
/// trimming causes complex models like NPCs to be partially rendered at
/// greater distances", and the European by Yahfz.
const WHOLE_CHARACTERS: &str = "Omoio turns this on once the game is drawn above 100% resolution, where it leaves out \
     parts of characters seen from a distance.";

/// Sony's update server has never had an update for either disc: its answer
/// for both is an empty file from October 2013. Version 01.01 is a package
/// on the disc itself, `PS3_GAME/INSDIR/DATA000.PKG`, which RPCS3 installs
/// the first time the disc is started (Emu/System.cpp lines 2355 to 2455,
/// RPCS3/rpcs3 7172747; the logs in RPCS3's issues 12271 and 13315 show it
/// going in and 01.01 running after it).
const UPDATE_ON_THE_DISC: &str = "That update is on the game's disc, and RPCS3 installs it the first time you play. \
     Above 100% resolution, Omoio turns this on at the start after that. If the game stays on 01.00, the update is \
     missing from your copy of the disc.";

/// The program of Skylanders Giants 01.00, as RPCS3 names it in its log. The
/// European disc, BLES01689, and the American one, BLUS30968, have the same:
/// RPCS3 gave a player's American disc this name too, and its code at the
/// places the patches change is what they were written for (28 December 2026).
///
/// Two of Omoio's own patches for it are for races in the game's code that a
/// PS3's strict order of threads hides (read in the program under RPCS3
/// 0.0.44-20783, 26 December 2026). For the load, the mark was still on in a
/// stuck game whose load was over, and the game went on once it was taken off
/// by hand, on both discs. On the American one the load was the 1 ms that lets
/// go of the objectives screen, as a level ended. The other is read in the
/// code only.
///
/// The third is for a change of figures (31 December 2026). In all 10 stuck
/// games looked at, the game's figure reader was at its last step with the last
/// figure's marks, and putting it back to its first step was enough in 6 of 6.
/// With no wait between the figures it came to that in 10 of 34 changes on the
/// European disc, and in none of 82 with the patch.
///
/// An update of the game would be another program, and RPCS3 leaves a patch
/// out where the program isn't the one it names.
const GIANTS: &str = "PPU-0ba976e132c1f2625dbe2202a4bcabbf5d6d3639";

pub const FIXES: &[Fix] = &[
    // Their ids are from when only the European disc had them. Libraries keep
    // them, so they stay.
    Fix {
        id: "giants-load-mark-eu",
        serials: &["BLES01689", "BLUS30968"],
        change: Change::Patch { hash: GIANTS, name: "Mark a load as running before it starts", waits: "" },
        scaled_up: false,
        reason: "Omoio made this patch and turns it on for this game. It is meant to stop loads that never end while \
                 the picture still moves. The game can mark a load as running when it is already over, and then wait \
                 for it for good.",
    },
    Fix {
        id: "giants-wake-spus-eu",
        serials: &["BLES01689", "BLUS30968"],
        change: Change::Patch { hash: GIANTS, name: "Wake the SPUs again while waiting", waits: "" },
        scaled_up: false,
        reason: "Omoio made this patch and turns it on for this game. It is meant to stop the picture standing still \
                 for good. The notice of a new job can get lost in the game, which then waits for a job that never \
                 starts.",
    },
    Fix {
        id: "giants-read-new-figure",
        serials: &["BLES01689", "BLUS30968"],
        change: Change::Patch { hash: GIANTS, name: "Read every new figure from the start", waits: "" },
        scaled_up: false,
        reason: "Omoio made this patch and turns it on for this game. It stops one way the game can get stuck when \
                 you change figures. If a figure leaves the portal while the game is still reading it, the game can \
                 take the next one for read, and then never load it.",
    },
    Fix {
        id: "swap-force-mesh-trimming",
        serials: &["BLUS31076"],
        change: Change::Patch {
            hash: "PPU-3c5e08635d6768c273395b9c19e099b25050927b",
            name: "Disable mesh trimming",
            waits: UPDATE_ON_THE_DISC,
        },
        scaled_up: true,
        reason: WHOLE_CHARACTERS,
    },
    Fix {
        id: "swap-force-mesh-trimming-eu",
        serials: &["BLES01860"],
        change: Change::Patch {
            hash: "PPU-e4996b3dde924372f97b4f928771a2896aadf3b4",
            name: "Disable mesh trimming",
            waits: UPDATE_ON_THE_DISC,
        },
        scaled_up: true,
        reason: WHOLE_CHARACTERS,
    },
    Fix {
        id: "lbp-disable-spu-mlaa",
        serials: LBP2_AND_3,
        change: Change::Patch {
            hash: "SPU-702d0205a89d445d15dc0f96548546c4e2e7a59f",
            name: "Disable SPU MLAA - LittleBigPlanet 2, LittleBigPlanet 3, LittleBigPlanet Hub",
            waits: "",
        },
        scaled_up: false,
        reason: "Omoio turns this on for this game. Stops LittleBigPlanet 3 freezing at a cutscene, where the picture \
                 waited on the game's edge smoothing.",
    },
    Fix {
        id: "lbp3-resolution-100",
        serials: LBP3,
        change: Change::Setting {
            key: "Video\nResolution Scale",
            value: "100",
        },
        scaled_up: false,
        reason: "Above 100% the emulator refuses the game's own image copies, which shows as dotted characters.",
    },
    // Named after the first game they were for. A game's settings remember
    // these ids, so they stay as they are.
    Fix {
        id: "infinity1-write-color-buffers",
        serials: INFINITY,
        change: Change::Setting { key: "Video\nWrite Color Buffers", value: "true" },
        scaled_up: false,
        reason: INFINITY_BRIGHT,
    },
    Fix {
        id: "infinity1-read-color-buffers",
        serials: INFINITY,
        change: Change::Setting { key: "Video\nRead Color Buffers", value: "true" },
        scaled_up: false,
        reason: INFINITY_BRIGHT,
    },
    Fix {
        id: "infinity1-write-depth-buffer",
        serials: INFINITY,
        change: Change::Setting { key: "Video\nWrite Depth Buffer", value: "true" },
        scaled_up: false,
        reason: INFINITY_BRIGHT,
    },
    Fix {
        id: "infinity1-read-depth-buffer",
        serials: INFINITY,
        change: Change::Setting { key: "Video\nRead Depth Buffer", value: "true" },
        scaled_up: false,
        reason: INFINITY_BRIGHT,
    },
    Fix {
        id: "infinity1-memory-tiling",
        serials: INFINITY,
        change: Change::Setting { key: "Video\nHandle RSX Memory Tiling", value: "true" },
        scaled_up: false,
        reason: "RPCS3's own settings for this game have it on.",
    },
];

/// The fixes written for this game.
pub fn for_game(title_id: &str) -> Vec<&'static Fix> {
    FIXES
        .iter()
        .filter(|fix| fix.serials.iter().any(|serial| *serial == title_id))
        .collect()
}

/// Why Omoio switches this patch on for this game, when it does, or what it
/// waits for where the patch isn't for the version that runs.
pub fn patch_reason(title_id: &str, hash: &str, name: &str, applies: bool) -> Option<&'static str> {
    for_game(title_id).into_iter().find_map(|fix| match fix.change {
        Change::Patch { hash: h, name: n, waits } if h == hash && n == name => {
            Some(if applies { fix.reason } else { waits })
        }
        _ => None,
    })
}

/// The fix that switches this patch on for this game, if there is one.
pub fn id_of(title_id: &str, hash: &str, name: &str) -> Option<&'static str> {
    let is_it = |fix: &&Fix| matches!(fix.change, Change::Patch { hash: h, name: n, .. } if h == hash && n == name);
    for_game(title_id).into_iter().find(is_it).map(|fix| fix.id)
}

/// The settings Omoio sets for this game, each with its reason, keyed the way
/// `game_config` keys them.
pub fn setting_reasons(title_id: &str) -> Vec<(&'static str, &'static str)> {
    for_game(title_id)
        .into_iter()
        .filter_map(|fix| match fix.change {
            Change::Setting { key, .. } => Some((key, fix.reason)),
            Change::Patch { .. } => None,
        })
        .collect()
}

/// The fixes for this game that have not been applied yet, at the resolution
/// scale it is drawn at.
pub fn due(title_id: &str, applied: &[String], scale: u32) -> Vec<&'static Fix> {
    for_game(title_id)
        .into_iter()
        .filter(|fix| !applied.iter().any(|id| id == fix.id) && (scale > 100 || !fix.scaled_up))
        .collect()
}

/// Whether the fix is a patch from RPCS3's list, which has to be downloaded.
fn needs_the_list(title_id: &str, fix: &Fix) -> bool {
    matches!(fix.change, Change::Patch { hash, name, .. } if !super::patches::is_own(title_id, hash, name))
}

/// How long the start of a game waits for the patch list, unless the player
/// stops it first.
const LIST_WAIT: std::time::Duration = std::time::Duration::from_secs(15);

/// Applies the fixes due for this game and returns the ids it applied.
///
/// A patch is only switched on when the patch list is downloaded and the
/// patch covers the version that runs. Otherwise it is left for the next
/// launch rather than recorded as done. RPCS3 comes without the list, so a
/// game with a patch due fetches it here if nobody has yet. Omoio's own
/// patches need no list, and are written again at each start, so RPCS3 has
/// them as this version of Omoio does.
pub fn apply(app: &AppHandle, title_id: &str, app_version: &str, applied: &[String]) -> Vec<&'static str> {
    let scale = super::game_config::in_use(app, title_id).remove(super::game_config::RESOLUTION);
    let due = due(title_id, applied, scale.and_then(|scale| scale.parse().ok()).unwrap_or(100));
    if due.iter().any(|fix| needs_the_list(title_id, fix)) && !super::patches::have_catalogue(app) {
        let _ = app.state::<Session>().wait_for(LIST_WAIT, super::patches::refresh(app));
    }
    // One that can't be written is tried again when its patch is switched on.
    let _ = super::patches::put_own(app, title_id);
    let mut done = Vec::new();
    for fix in due {
        let ok = match fix.change {
            Change::Patch { hash, name, .. } => super::patches::for_title(app, title_id, app_version)
                .into_iter()
                .find(|patch| patch.hash == hash && patch.name == name && patch.applies)
                .is_some_and(|patch| {
                    // One the player has on stays on: Omoio never takes
                    // the place of a choice of theirs.
                    super::patches::set_enabled(app, &[], &patch, title_id, app_version, true).is_ok()
                }),
            Change::Setting { key, value } => {
                let mut chosen = super::game_config::read(app, title_id);
                chosen.insert(key.to_string(), value.to_string());
                super::game_config::write(app, title_id, &chosen).is_ok()
            }
        };
        if ok {
            done.push(fix.id);
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(fixes: &[&Fix]) -> Vec<&'static str> {
        fixes.iter().map(|fix| fix.id).collect()
    }

    #[test]
    fn lbp2_and_lbp3_get_the_mlaa_patch_and_lbp1_gets_nothing() {
        assert!(ids(&for_game("BCES01663")).contains(&"lbp-disable-spu-mlaa"));
        assert!(ids(&for_game("BCES00850")).contains(&"lbp-disable-spu-mlaa"));
        assert!(for_game("BCES00141").is_empty(), "LittleBigPlanet 1 needed no fix");
    }

    #[test]
    fn only_lbp3_gets_its_resolution_back_to_100() {
        assert!(ids(&for_game("NPEA00515")).contains(&"lbp3-resolution-100"));
        assert!(!ids(&for_game("BCES00850")).contains(&"lbp3-resolution-100"));
        assert_eq!(setting_reasons("BCES01663").len(), 1);
        assert_eq!(setting_reasons("BCES01663")[0].0, "Video\nResolution Scale");
    }

    #[test]
    fn disney_infinity_gets_the_bright_picture_fix_where_it_has_a_source() {
        use crate::core::infinity::{InfinityGame, PS3};
        // The releases of 2.0 and 3.0 in neither RPCS3's database nor its issue.
        const UNNAMED: [&str; 6] = ["BLES02065", "BLES02066", "BLES02100", "BLES02148", "NPEB02230", "NPEB02231"];
        for (serial, game) in PS3 {
            let fixes = setting_reasons(serial).len();
            assert_eq!(fixes, if UNNAMED.contains(&serial) { 0 } else { 5 }, "{serial}");
            assert!(fixes == 5 || game != InfinityGame::One, "{serial}");
        }
        assert!(INFINITY.iter().all(|serial| PS3.iter().any(|(known, _)| known == serial)));
    }

    #[test]
    fn a_fix_applied_once_is_not_due_again() {
        let applied = vec!["lbp-disable-spu-mlaa".to_string()];
        assert_eq!(ids(&due("BCES01663", &applied, 200)), ["lbp3-resolution-100"]);
        let both = vec!["lbp-disable-spu-mlaa".to_string(), "lbp3-resolution-100".to_string()];
        assert!(due("BCES01663", &both, 200).is_empty());
    }

    #[test]
    fn a_patch_is_matched_by_both_its_hash_and_its_name() {
        let hash = "SPU-702d0205a89d445d15dc0f96548546c4e2e7a59f";
        let name = "Disable SPU MLAA - LittleBigPlanet 2, LittleBigPlanet 3, LittleBigPlanet Hub";
        assert!(patch_reason("BCES01663", hash, name, true).is_some());
        assert!(patch_reason("BCES01663", hash, "Something else", true).is_none());
        assert!(patch_reason("BCES00141", hash, name, true).is_none(), "not for LittleBigPlanet 1");
    }

    #[test]
    fn swap_force_gets_its_whole_characters_only_when_scaled_up() {
        for (disc, id) in [("BLUS31076", "swap-force-mesh-trimming"), ("BLES01860", "swap-force-mesh-trimming-eu")] {
            assert!(due(disc, &[], 100).is_empty(), "{disc}");
            assert_eq!(ids(&due(disc, &[], 150)), [id]);
            assert!(due(disc, &[id.to_string()], 150).is_empty(), "switched off afterwards, it stays off");
        }
    }

    #[test]
    fn giants_gets_omoios_own_patches_without_the_list_on_the_european_and_the_american_disc() {
        for disc in ["BLES01689", "BLUS30968"] {
            let all = due(disc, &[], 100);
            assert_eq!(ids(&all), ["giants-load-mark-eu", "giants-wake-spus-eu", "giants-read-new-figure"], "{disc}");
            assert!(all.iter().all(|fix| !needs_the_list(disc, fix)), "{disc}");
            let rest = due(disc, &["giants-load-mark-eu".to_string()], 100);
            assert_eq!(ids(&rest), ["giants-wake-spus-eu", "giants-read-new-figure"], "each stays off by itself");
            assert_eq!(id_of(disc, GIANTS, "Wake the SPUs again while waiting"), Some("giants-wake-spus-eu"));
        }
        assert!(needs_the_list("BLUS31076", for_game("BLUS31076")[0]), "RPCS3's own");
    }

    #[test]
    fn every_fix_has_its_own_id_and_a_plain_reason() {
        let mut seen = std::collections::HashSet::new();
        for fix in FIXES {
            assert!(seen.insert(fix.id), "{} is listed twice", fix.id);
            assert!(!fix.serials.is_empty(), "{} names no game", fix.id);
            assert!(fix.reason.ends_with('.'), "{} should read as a sentence", fix.id);
            assert!(!fix.reason.contains('\u{2014}'), "{} uses an em dash", fix.id);
        }
    }
}
