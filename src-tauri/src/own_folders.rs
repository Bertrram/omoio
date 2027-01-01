//! Games kept in a folder of Omoio's own, which goes when Omoio is
//! uninstalled and the user has its data deleted. None can be chosen for
//! games any more (`commands::set_games_folder`), but up to 0.4.0 any could,
//! and the games are still there. A file in each of those folders has the
//! uninstaller leave it whole (installer-hooks.nsh).

use crate::commands::settings::is_inside;
use crate::core::library::Library;
use crate::core::settings::Settings;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

const MARK: &str = "holds-your-games.txt";

const SAYS: &str = "There are games of yours in this folder, so uninstalling Omoio leaves it here.\r\n";

/// The folders the uninstaller deletes with everything in them, in
/// %LOCALAPPDATA%\Omoio and in %APPDATA%\Omoio.
const LOCAL: [&str; 6] = ["rpcs3", "cemu", "dolphin", "azahar", "tools", "picture-copy"];
const ROAMING: [&str; 8] = ["covers", "figure-pictures", "figures", "logs", "old-cards", "runs", "saves", "trophies-before"];

/// The part of RPCS3's folder that holds games without being marked: what
/// is installed into its storage goes with it, as its saves do, and the
/// uninstaller never empties the other.
const RPCS3S_OWN: [&str; 2] = ["rpcs3/dev_hdd0", "rpcs3/games"];

/// When Omoio starts, and when a game comes into the library where it lies.
/// On a thread of its own, as a game may be on a slow drive. A mark is never
/// taken away again: a game taken out of the library keeps its files.
pub fn mark(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let (Ok(local), Ok(roaming)) = (app.path().local_data_dir(), app.path().data_dir()) else {
            return;
        };
        let (local, roaming) = (local.join("Omoio"), roaming.join("Omoio"));
        let settings = Settings::load(&roaming.join("settings.json"));
        let library = Library::load(&roaming.join("library.json"));
        let games: Vec<PathBuf> = library
            .games()
            .iter()
            .filter(|game| game.is_set_up())
            .map(|game| game.path.clone())
            .chain(settings.games_folder)
            .collect();
        mark_in(&local, &LOCAL, &games);
        mark_in(&roaming, &ROAMING, &games);
    });
}

fn mark_in(own: &Path, folders: &[&str], games: &[PathBuf]) {
    let games: Vec<&PathBuf> = games
        .iter()
        .filter(|game| is_inside(game, own) && !RPCS3S_OWN.iter().any(|kept| is_inside(game, &own.join(kept))))
        .collect();
    for folder in folders.iter().map(|name| own.join(name)) {
        let mark = folder.join(MARK);
        if !mark.exists() && games.iter().any(|game| is_inside(game, &folder)) {
            if let Err(why) = crate::core::files::replace(&mark, SAYS) {
                crate::omoio_log::line(&format!("couldn't mark a folder with games in it: {why}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_of_omoios_own_with_games_in_it_is_marked() {
        let own = std::env::temp_dir().join(format!("omoio-own-games-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&own);
        let games = ["cemu/games/Trap Team", "rpcs3/dev_hdd0/game/NPEB00001", "rpcs3/games/Giants", "Games/Spyro"];
        let games: Vec<PathBuf> = games.iter().map(|game| own.join(game)).chain([PathBuf::from("Q:\\rpcs3")]).collect();
        for folder in games.iter().take(4).cloned().chain([own.join("dolphin")]) {
            std::fs::create_dir_all(folder).unwrap();
        }
        let marked = || -> Vec<&str> { LOCAL.into_iter().filter(|name| own.join(name).join(MARK).exists()).collect() };

        mark_in(&own, &LOCAL, &games);
        assert_eq!(marked(), ["cemu"]);
        assert!(!own.join("Games").join("Spyro").join(MARK).exists(), "nothing goes into a game's own folder");
        mark_in(&own, &LOCAL, &[own.join("rpcs3").join("PS3 games")]);
        assert_eq!(marked(), ["rpcs3", "cemu"], "the games folder counts too, and a mark stays");
        let _ = std::fs::remove_dir_all(&own);
    }

    /// The uninstaller may only empty folders Omoio makes, each by its name,
    /// since the install folder is one the user can type, and each only when
    /// it isn't marked. RPCS3's own games folder can hold games too, so its
    /// folder is emptied around that one.
    #[test]
    fn the_uninstaller_never_empties_a_folder_that_may_hold_games() {
        let hooks = include_str!("../installer-hooks.nsh");
        let lines = || hooks.lines().map(str::trim);
        assert!(hooks.contains(&format!("!define OMOIO_HOLDS_GAMES \"{MARK}\"")));
        assert!(hooks.contains("${AndIf} $1 != \"games\""));

        let outright: Vec<&str> = lines().filter(|line| line.starts_with("RMDir /r")).collect();
        let rpcs3 = [r#"RMDir /r "$LOCALAPPDATA\Omoio\rpcs3\games\shortcuts""#, r#"RMDir /r "$LOCALAPPDATA\Omoio\rpcs3\$1""#];
        assert_eq!(outright, [r#"RMDir /r "${folder}""#, rpcs3[0], rpcs3[1]]);
        let mut around = lines().skip_while(|line| *line != rpcs3[0]);
        assert!(around.any(|line| line == rpcs3[1]));
        let before: Vec<&str> = lines().take_while(|line| *line != rpcs3[0]).collect();
        assert_eq!(before.last(), Some(&r#"${IfNot} ${FileExists} "$LOCALAPPDATA\Omoio\rpcs3\${OMOIO_HOLDS_GAMES}""#));

        let emptied: Vec<&str> = lines().filter_map(|line| line.strip_prefix("!insertmacro OMOIO_REMOVE_FOLDER ")).collect();
        let known: Vec<String> = LOCAL
            .iter()
            .filter(|name| **name != "rpcs3")
            .map(|name| format!(r#""$LOCALAPPDATA\Omoio\{name}""#))
            .chain(ROAMING.iter().map(|name| format!(r#""$APPDATA\Omoio\{name}""#)))
            .collect();
        assert_eq!(emptied, known);
    }
}
