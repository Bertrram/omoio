//! Which window may call which command: `permissions/` lists them and
//! `capabilities/` gives each window its list. These tests ask the lists as
//! they were built into Omoio, the way Tauri does for every call: once the
//! app has lists of its own, a command `resolve_access` finds nothing for is
//! rejected before it runs (`Webview::on_message`, tauri 2.11.5).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use tauri::ipc::{Origin, RuntimeAuthority};

struct Windows(tauri::Context);

impl Windows {
    fn new() -> Windows {
        Windows(tauri::generate_context!())
    }

    fn reaches(&mut self, window: &str, command: &str) -> bool {
        let lists: &mut RuntimeAuthority = self.0.runtime_authority_mut();
        lists.resolve_access(command, window, window, &Origin::Local).is_some()
    }
}

/// The commands lib.rs gives Tauri.
fn every_command() -> Vec<&'static str> {
    let handler = include_str!("lib.rs").split_once("generate_handler![").unwrap().1.split_once(']').unwrap().0;
    handler.split(',').filter_map(|path| path.trim().rsplit_once("::")).map(|(_, name)| name).collect()
}

/// What each function in api.ts calls.
fn api(src: &Path) -> BTreeMap<String, Vec<String>> {
    let text = std::fs::read_to_string(src.join("api.ts")).unwrap();
    let calls = |chunk: &str| {
        let called = chunk.split("invoke").skip(1).filter_map(|rest| rest.split_once("(\"")?.1.split('"').next());
        called.map(str::to_string).collect()
    };
    text.split("\nexport ")
        .filter_map(|chunk| {
            let name = chunk.split_once("function ")?.1.split('(').next()?;
            Some((name.to_string(), calls(chunk)))
        })
        .collect()
}

/// The commands a page can come to call: those behind every function it, or
/// a file it takes in, takes from api.ts.
fn called_from(src: &Path, page: &str) -> BTreeSet<String> {
    let api = api(src);
    let (mut left, mut seen, mut called) = (vec![src.join(page)], BTreeSet::new(), BTreeSet::new());
    while let Some(file) = left.pop() {
        if !seen.insert(file.clone()) {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        for import in format!("\n{text}").split("\nimport ").skip(1) {
            let Some((names, from)) = import.split(';').next().unwrap().split_once("from \"") else { continue };
            let from = from.trim_end_matches('"');
            if !from.starts_with('.') || Path::new(from).extension().is_some() {
                continue;
            }
            let taken: PathBuf = file.parent().unwrap().join(format!("{from}.ts"));
            let taken = taken.canonicalize().unwrap();
            if taken.file_name().unwrap() == "api.ts" {
                let names = names.split(|c: char| !c.is_alphanumeric());
                called.extend(names.filter_map(|name| api.get(name)).flatten().cloned());
            } else {
                left.push(taken);
            }
        }
    }
    called
}

#[test]
fn a_window_with_a_friends_game_in_it_reaches_none_of_omoios_commands() {
    let mut omoio = Windows::new();
    // Without any lists Tauri lets every window call everything.
    assert!(omoio.reaches("main", "launch_game"), "there are lists");
    for command in ["launch_game", "add_figures", "read_session_log"] {
        assert!(!omoio.reaches("visit", command), "{command}");
    }
    for command in every_command().into_iter().filter(|name| !name.starts_with("visit_") && *name != "language") {
        assert!(!omoio.reaches("visit", command), "{command}");
    }
    // Its own, and only it: Omoio's window has no use for them.
    for command in every_command().into_iter().filter(|name| name.starts_with("visit_")) {
        assert!(omoio.reaches("visit", command), "{command} isn't in permissions/visit.toml");
        assert!(!omoio.reaches("main", command) && !omoio.reaches("portal", command), "{command}");
    }
    let called = called_from(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("src"), "visit.ts");
    assert!(called.contains("visit_open"), "visit.ts is read right: {called:?}");
    for command in called {
        assert!(omoio.reaches("visit", &command), "visit.ts calls {command}, which its window can't");
    }
    assert!(!omoio.reaches("visit", "plugin:updater|check") && !omoio.reaches("visit", "plugin:dialog|open"));
}

#[test]
fn omoios_own_window_reaches_every_command() {
    let mut omoio = Windows::new();
    let commands = every_command();
    assert!(commands.len() > 100 && commands.contains(&"launch_game"), "lib.rs is read right");
    for command in commands.into_iter().filter(|name| !name.starts_with("visit_")) {
        assert!(omoio.reaches("main", command), "{command} isn't in permissions/main.toml, so Omoio's window can't call it");
    }
    assert!(!omoio.reaches("main", "no_such_command"));
}

/// src/language.ts asks for it as every page loads, and shows English in a
/// window that may not.
#[test]
fn every_window_can_ask_for_omoios_language() {
    let mut omoio = Windows::new();
    for window in ["main", "place", "portal", "strip", "visit"] {
        assert!(omoio.reaches(window, "language"), "{window}");
        assert_eq!(omoio.reaches(window, "set_language"), window == "main", "{window}");
    }
}

/// It lies over the game and only shows, so it can do nothing.
#[test]
fn the_strip_over_a_game_only_reads() {
    let mut omoio = Windows::new();
    let reads = ["coop_state", "language", "portal_button", "portal_menu_family"];
    for command in every_command() {
        assert_eq!(omoio.reaches("strip", command), reads.contains(&command), "{command}");
    }
    assert!(omoio.reaches("strip", "plugin:event|listen"), "it hears what changes");
}

/// So does the line over a game that asks for a figure.
#[test]
fn the_line_over_a_game_only_reads() {
    let mut omoio = Windows::new();
    let reads = ["language", "place_line"];
    for command in every_command() {
        assert_eq!(omoio.reaches("place", command), reads.contains(&command), "{command}");
    }
    assert!(omoio.reaches("place", "plugin:event|listen"), "it hears what changes");
}

#[test]
fn the_menus_over_a_game_reach_what_they_call_and_not_the_rest() {
    let mut omoio = Windows::new();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("src");
    for (page, command) in [("portal.ts", "portal_load"), ("infinity.ts", "toy_load"), ("toypad.ts", "toypad_move")] {
        let called = called_from(&src, page);
        assert!(called.contains(command) && called.contains("pads_held"), "{page} is read right: {called:?}");
        for command in called {
            assert!(omoio.reaches("portal", &command), "{command} isn't in permissions/portal.toml, and {page} calls it");
        }
    }
    for command in ["launch_game", "read_session_log", "reveal_folder", "forget_all_games"] {
        assert!(!omoio.reaches("portal", command), "{command}");
    }
}
