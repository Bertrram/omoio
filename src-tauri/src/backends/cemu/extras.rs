//! Wii U updates and add-ons the player has, unpacked into code, content and
//! meta as a game is. Cemu's own "Install game title, update or DLC" copies
//! those three folders to `usr/title/<first 8>/<last 8>` of the title id in
//! its storage and nothing more (GameUpdateWindow.cpp, `ThreadWork`;
//! TitleInfo.cpp, `GetInstallPath`), and Cemu looks through `usr/title` at
//! every start (TitleList.cpp, `ScanMLCPath`). So Omoio makes the same copy
//! (game_extras.rs). All read in Cemu v2.6, 25 December 2026. The files are
//! decrypted already, and nothing here opens a ticket or a key.

use super::{element, find_root, is_archive, is_disc_image, is_wua, mlc_folder, parse_meta, readable_meta, title_id_for, title_in, title_type, wua, wua_title};
use crate::backends::{Extra, ExtraKind};
use crate::core::console::Console;
use crate::core::library::Game;
use std::path::{Path, PathBuf};
use tauri::AppHandle;

/// What an update or add-on is, and the title id of its game: the same id
/// with 00 where it has 0E or 0C (TitleId.h; TitleList.cpp, `GetGameInfo`).
fn whose(title_id: &str) -> Option<(ExtraKind, String)> {
    let id = title_id.trim().to_ascii_uppercase();
    if id.len() != 16 || !id.starts_with("000500") || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let kind = match title_type(&id)? {
        0x0E => ExtraKind::Update,
        0x0C => ExtraKind::AddOns,
        _ => return None,
    };
    Some((kind, format!("{}00{}", &id[..6], &id[8..])))
}

/// app.xml gives the version in hexadecimal, where meta.xml has it as a
/// plain number (TitleInfo.cpp, `ParseAppXml`).
fn app_version(app: &str) -> Option<u16> {
    u16::from_str_radix(element(app, "title_version")?.trim(), 16).ok()
}

/// `app` is code/app.xml, which Cemu takes the id and the version from.
fn read(root: PathBuf, meta: &str, app: Option<&str>) -> Option<Extra> {
    let meta = parse_meta(meta);
    let (kind, game_id) = whose(&meta.title_id)?;
    let same_id = |app: &&str| element(app, "title_id").is_some_and(|id| id.trim().eq_ignore_ascii_case(&meta.title_id));
    Some(Extra { root, kind, title: title_in(&meta, &game_id), game_id, version: app.filter(same_id).and_then(app_version) })
}

fn is_image(name: &str) -> bool {
    (is_archive(name) || is_disc_image(name)) && !crate::archive::is_mac_leftover(name)
}

/// Whether the folder picked holds an update or add-ons and, beside them, a
/// game that is one file. Neither may be taken for the whole of it.
pub fn beside_a_game(picked: &Path) -> bool {
    find_in(picked).is_some_and(|extra| extra.root != picked) && crate::backends::names_in(picked).iter().any(|name| is_image(name))
}

/// The update or add-ons in a folder that holds no game.
pub fn find(picked: &Path) -> Option<Extra> {
    find_in(picked).filter(|_| !beside_a_game(picked))
}

/// Without a version Cemu passes over it: it wants code/app.xml, code/cos.xml
/// and meta/meta.xml (TitleInfo.cpp, `ParseXmlInfo`).
fn find_in(picked: &Path) -> Option<Extra> {
    let root = find_root(picked)?;
    let text = |folder: &str, name: &str| std::fs::read(root.join(folder).join(name)).ok();
    let meta = text("meta", "meta.xml")?;
    let app = text("code", "app.xml").filter(|_| root.join("code").join("cos.xml").is_file());
    let app = app.as_deref().map(String::from_utf8_lossy);
    read(root.clone(), &String::from_utf8_lossy(&meta), app.as_deref())
}

fn depth(name: &str) -> usize {
    name.split(['/', '\\']).filter(|part| !part.is_empty()).count()
}

fn image_packed(names: &[String]) -> bool {
    names.iter().any(|name| depth(name) <= 2 && is_image(name))
}

/// The same from the small files of an archive, where `identify_packed`
/// looks. The version is left out when reaching it would take unpacking.
pub fn find_packed(names: &[String], read_file: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<Extra> {
    read_packed(names, read_file).filter(|_| !image_packed(names))
}

/// Whether an archive holds a game and an update side by side, or two titles,
/// which is refused once it is unpacked too. Said before the wait.
pub fn several_packed(names: &[String], read_file: &dyn Fn(&str) -> Option<Vec<u8>>) -> bool {
    let plain: Vec<String> = names.iter().map(|name| name.replace('\\', "/").to_ascii_lowercase()).collect();
    let titles: Vec<&str> = plain.iter().filter(|name| depth(name) <= 3).filter_map(|name| name.strip_suffix("meta/meta.xml")).collect();
    let whole = |title: &&&str| ["code/", "content/"].iter().all(|part| plain.iter().any(|name| name.starts_with(&format!("{title}{part}"))));
    // A title at the top is the one that counts, whatever lies beside it.
    if titles.iter().any(|title| title.is_empty()) {
        return false;
    }
    match image_packed(names) {
        true => read_packed(names, read_file).is_some(),
        false => titles.iter().filter(whole).count() > 1,
    }
}

fn read_packed(names: &[String], read_file: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<Extra> {
    let mut metas = names.iter().filter(|name| readable_meta(name) && depth(name) <= 3);
    let (meta, None) = (metas.next()?, metas.next()) else {
        return None;
    };
    let app = format!("{}code/app.xml", meta[..meta.len() - "meta/meta.xml".len()].replace('\\', "/"));
    let app = names.iter().find(|name| name.replace('\\', "/").eq_ignore_ascii_case(&app)).and_then(|name| read_file(name));
    let app = app.as_deref().map(String::from_utf8_lossy);
    read(PathBuf::new(), &String::from_utf8_lossy(&read_file(meta)?), app.as_deref())
}

fn portable(app: &AppHandle) -> Option<PathBuf> {
    Some(super::install_dir(app).ok()?.join("portable"))
}

/// Where Omoio's Cemu keeps the Wii U's storage.
fn storage(app: &AppHandle) -> Option<PathBuf> {
    let portable = portable(app)?;
    // A folder of its own in the settings stays as it is.
    Some(portable.join(mlc_folder(&portable)))
}

/// Why Omoio leaves the taking out to Cemu, when the storage is a folder
/// chosen in Cemu's settings: another Cemu may play from it too.
pub fn elsewhere(app: &AppHandle) -> Option<&'static str> {
    let portable = portable(app)?;
    (mlc_folder(&portable) != portable.join("mlc01")).then_some(
        "These are in a storage folder chosen in Cemu, which another Cemu may use too. To remove them, open Cemu, then Tools and Title Manager.",
    )
}

/// Takes a removed update or add-ons out of Cemu's own list of what it has
/// found. Cemu starts with that list as it was and starts a game without
/// waiting for its new look through the storage, so an update still on it
/// would stop the game with "Unable to mount title" (TitleList.cpp,
/// `LoadCacheFile` and `Refresh`; CafeSystem.cpp,
/// `LoadAndMountForegroundTitle`). The rest of the list stays, since other
/// games' updates are found by it.
pub fn forget(app: &AppHandle, extra: &Extra) {
    let Some(list) = portable(app).map(|portable| portable.join("title_list_cache.xml")) else {
        return;
    };
    let Ok(text) = std::fs::read_to_string(&list) else {
        return;
    };
    let left = without(&text, extra);
    if left != text {
        if let Err(why) = crate::core::files::replace(&list, left) {
            crate::omoio_log::line(&format!("couldn't take a removed update off Cemu's list: {why}"));
        }
    }
}

/// The list without this title, as `StoreCacheFile` writes one.
fn without(list: &str, extra: &Extra) -> String {
    let id = extra.game_id.to_ascii_lowercase();
    let title = format!("<title titleId=\"{}{}{}\"", &id[..6], digits(extra.kind), &id[8..]);
    let mut left = list.to_string();
    while let Some(from) = left.find(&title) {
        let Some(end) = left[from..].find("</title>") else {
            break;
        };
        left.replace_range(from..from + end + "</title>".len(), "");
    }
    left
}

/// The two digits of a title id that say what it is.
fn digits(kind: ExtraKind) -> &'static str {
    match kind {
        ExtraKind::Update => "0e",
        ExtraKind::AddOns => "0c",
    }
}

/// Where Cemu looks for this kind of extra of a game.
fn place(storage: &Path, kind: ExtraKind, game_id: &str) -> PathBuf {
    let id = game_id.to_ascii_lowercase();
    storage.join("usr").join("title").join(format!("{}{}", &id[..6], digits(kind))).join(&id[8..])
}

/// The updates and add-ons in Cemu's storage for a game.
fn there(storage: &Path, game_id: &str) -> Vec<Extra> {
    [ExtraKind::Update, ExtraKind::AddOns]
        .into_iter()
        .filter_map(|kind| {
            let root = place(storage, kind, game_id);
            let found = find(&root).filter(|found| found.kind == kind && found.root == root);
            root.is_dir().then(|| {
                found.unwrap_or(Extra { root, kind, game_id: game_id.to_string(), title: String::new(), version: None })
            })
        })
        .collect()
}

pub fn added(app: &AppHandle, game: &Game) -> Vec<Extra> {
    match (storage(app), title_id_for(app, game)) {
        (Some(storage), Some(id)) => there(&storage, &id),
        _ => Vec::new(),
    }
}

/// The version Cemu runs a game as: its update's whenever it has one, also
/// when the game itself is newer, since the update's files go over the
/// game's (GameInfo.h, `GetVersion`; CafeSystem.cpp,
/// `LoadAndMountForegroundTitle`).
pub fn running_version(app: &AppHandle, game: &Game) -> Option<String> {
    update_version(&added(app, game)).map(|version| version.to_string()).or_else(|| game.version.clone())
}

fn update_version(added: &[Extra]) -> Option<u16> {
    added.iter().find(|extra| extra.kind == ExtraKind::Update)?.version
}

/// The version in a game's own files. A disc image's is the one its last
/// play ran, which can be an update's.
fn own_version(game: &Game) -> Option<u16> {
    let readable = game.path.is_dir() || is_archive(&game.path.to_string_lossy());
    game.version.as_deref().filter(|_| readable)?.parse().ok()
}

/// The version of the same extra inside a .wua, whose folders are named
/// `<title id>_v<version>`.
fn in_wua(folders: &[String], extra: &Extra) -> Option<u16> {
    folders
        .iter()
        .filter(|folder| wua_title(folder).and_then(whose).is_some_and(|(kind, id)| kind == extra.kind && id == extra.game_id))
        .filter_map(|folder| folder.rsplit_once("_v")?.1.parse().ok())
        .max()
}

/// Which game in the library the extra is for, by its place in `known`, the
/// Wii U games there with the title id Cemu knows each by. A disc image's is
/// known only once it has been played.
fn owner(extra: &Extra, known: &[(&Game, Option<String>)]) -> Result<usize, String> {
    let title = &extra.title;
    let update = extra.kind == ExtraKind::Update;
    if let Some(at) = known.iter().position(|(_, id)| id.as_ref().is_some_and(|id| id.eq_ignore_ascii_case(&extra.game_id))) {
        return Ok(at);
    }
    if known.iter().any(|(game, id)| id.is_some() && game.title.to_lowercase() == title.to_lowercase()) {
        return Err(if update {
            format!("This update is for another release of {title} than the one in your library, so Cemu can't use it.")
        } else {
            format!("These add-ons are for another release of {title} than the one in your library, so Cemu can't use them.")
        });
    }
    if known.iter().any(|(_, id)| id.is_none()) {
        return Err(if update {
            format!("If {title} is one of the disc images in your library, play it once, then import this update again. If it isn't, import the game first.")
        } else {
            format!("If {title} is one of the disc images in your library, play it once, then import these add-ons again. If it isn't, import the game first.")
        });
    }
    Err(if update {
        format!("This is an update for {title}, which isn't in your library. Import the game first, then this update.")
    } else {
        format!("These are add-ons for {title}, which isn't in your library. Import the game first, then these add-ons.")
    })
}

/// Why the extra has nothing to give beside the version there already.
fn no_newer(extra: &Extra, title: &str, have: Option<u16>) -> Result<(), String> {
    let (Some(new), Some(have)) = (extra.version, have) else {
        return Ok(());
    };
    let update = extra.kind == ExtraKind::Update;
    match new.cmp(&have) {
        std::cmp::Ordering::Greater => Ok(()),
        std::cmp::Ordering::Equal if update => Err(format!("{title} already has this update.")),
        std::cmp::Ordering::Equal => Err(format!("{title} already has these add-ons.")),
        std::cmp::Ordering::Less if update => Err(format!("{title} is already on version {have}, which is newer than this update.")),
        std::cmp::Ordering::Less => Err(format!("{title} already has newer add-ons, version {have}.")),
    }
}

/// The library's game an extra is for and where Cemu looks for it, or why it
/// can't go in.
pub fn target(app: &AppHandle, extra: &Extra, library: &[Game]) -> Result<(Game, PathBuf), String> {
    let known: Vec<(&Game, Option<String>)> = library
        .iter()
        .filter(|game| game.console == Console::WiiU && game.is_set_up())
        .map(|game| (game, title_id_for(app, game)))
        .collect();
    let game = known[owner(extra, &known)?].0;
    let storage = storage(app).ok_or("Couldn't find Cemu's folder. Restart Omoio, then try again.")?;
    let installed = there(&storage, &extra.game_id).into_iter().find(|had| had.kind == extra.kind).and_then(|had| had.version);
    let packed = is_wua(&game.path)
        .then(|| wua::Archive::open(&game.path).ok())
        .flatten()
        .and_then(|archive| in_wua(&archive.folders(), extra));
    let own = own_version(game).filter(|_| extra.kind == ExtraKind::Update);
    no_newer(extra, &game.title, installed.max(packed).max(own))?;
    Ok((game.clone(), place(&storage, extra.kind, &extra.game_id)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const META: &str = r#"<menu><title_version type="unsignedInt" length="4">208</title_version>
<title_id type="hexBinary" length="8">0005000E10abcd00</title_id>
<longname_en type="string" length="512">Example
Game</longname_en></menu>"#;
    const APP: &str = r#"<app type="complex"><title_id type="hexBinary" length="8">0005000E10ABCD00</title_id>
<title_version type="hexBinary" length="2">00D0</title_version></app>"#;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("omoio-extras-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn folder(at: &Path, meta: &str, app: &str) {
        for part in ["code", "content", "meta"] {
            std::fs::create_dir_all(at.join(part)).unwrap();
        }
        std::fs::write(at.join("meta/meta.xml"), meta).unwrap();
        std::fs::write(at.join("code/app.xml"), app).unwrap();
        std::fs::write(at.join("code/cos.xml"), "<app/>").unwrap();
    }

    fn game(title_id: &str, title: &str) -> Game {
        Game { path: PathBuf::from("D:\\Game"), ..Game::not_set_up(Console::WiiU, title_id.into(), title.into()) }
    }

    fn update(version: Option<u16>) -> Extra {
        Extra {
            root: PathBuf::new(),
            kind: ExtraKind::Update,
            game_id: "0005000010ABCD00".into(),
            title: "Example Game".into(),
            version,
        }
    }

    #[test]
    fn an_update_and_add_ons_say_which_game_they_are_for() {
        let id = "0005000010ABCD00".to_string();
        assert_eq!(whose("0005000e10abcd00"), Some((ExtraKind::Update, id.clone())));
        assert_eq!(whose("0005000C10ABCD00"), Some((ExtraKind::AddOns, id)));
        for other in ["0005000010ABCD00", "0005000210ABCD00", "0005001010ABCD0E", "0005000E", "", "æøå5000E10ABCD"] {
            assert_eq!(whose(other), None, "{other}");
        }
    }

    #[test]
    fn a_whole_update_is_read_and_one_cemu_would_pass_over_has_no_version() {
        let dir = scratch("read");
        let root = dir.join("Example Game (UPD)");
        folder(&root, META, APP);
        let read = Extra { root: root.clone(), ..update(Some(208)) };
        assert_eq!(find(&dir), Some(read.clone()));
        assert_eq!(find(&root), Some(read));

        std::fs::remove_file(root.join("code/cos.xml")).unwrap();
        assert_eq!(find(&root).unwrap().version, None, "no cos.xml");
        folder(&root, META, &APP.replace("10ABCD00", "10ABCE00"));
        assert_eq!(find(&root).unwrap().version, None, "another title's app.xml");
        folder(&root, &META.replace("0005000E", "00050000"), APP);
        assert_eq!(find(&root), None, "a game");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_archives_update_is_told_before_it_is_unpacked() {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        let files = |name: &str| match name {
            "Update\\meta\\meta.xml" => Some(META.as_bytes().to_vec()),
            "Update/code/app.xml" => Some(APP.as_bytes().to_vec()),
            _ => None,
        };
        let packed = names(&["Update\\meta\\meta.xml", "Update/code/app.xml"]);
        assert_eq!(find_packed(&packed, &files), Some(update(Some(208))));
        assert_eq!(find_packed(&packed[..1], &files), Some(update(None)), "app.xml is out of reach");
        assert_eq!(find_packed(&names(&["a/meta/meta.xml", "b/meta/meta.xml"]), &files), None);
        assert_eq!(find_packed(&names(&["game.wux"]), &files), None);
    }

    #[test]
    fn an_extra_finds_its_game_or_says_why_not() {
        let (mine, other) = (game("0005000010ABCD00", "Example Game"), game("0005000010ABCE00", "EXAMPLE game"));
        let id = |game: &Game| Some(game.title_id.to_lowercase());
        assert_eq!(owner(&update(None), &[(&other, id(&other)), (&mine, id(&mine))]), Ok(1));
        let why = |known: &[(&Game, Option<String>)]| owner(&update(None), known).unwrap_err();
        assert!(why(&[(&other, id(&other))]).contains("another release"));
        let (disc, elsewhere) = (game("WUD87E51FD0F7F95", "Disc"), game("0005000010000000", "Elsewhere"));
        assert!(why(&[(&disc, None), (&elsewhere, id(&elsewhere))]).contains("is one of the disc images in your library, play it once"));
        assert!(why(&[(&elsewhere, id(&elsewhere))]).contains("isn't in your library"));
        // A played disc image's id is known, whatever Omoio calls it.
        assert_eq!(owner(&update(None), &[(&disc, id(&mine))]), Ok(0));
    }

    #[test]
    fn only_a_newer_one_goes_in() {
        let said = |new, have| no_newer(&update(new), "Example Game", have);
        assert_eq!(said(Some(208), None), Ok(()));
        assert_eq!(said(Some(208), Some(192)), Ok(()));
        assert_eq!(said(None, Some(192)), Ok(()), "told once it is unpacked");
        assert_eq!(said(Some(208), Some(208)).unwrap_err(), "Example Game already has this update.");
        assert_eq!(said(Some(192), Some(208)).unwrap_err(), "Example Game is already on version 208, which is newer than this update.");

        let folders: Vec<String> =
            ["0005000010abcd00_v0", "0005000e10abcd00_v208", "0005000c10abcd00_v80"].map(str::to_string).into();
        assert_eq!(in_wua(&folders, &update(None)), Some(208));
        assert_eq!(in_wua(&folders, &Extra { kind: ExtraKind::AddOns, ..update(None) }), Some(80));
        assert_eq!(in_wua(&folders[..1], &update(None)), None);
    }

    #[test]
    fn what_was_added_is_where_cemu_looks_and_gives_the_version_it_runs() {
        let mlc = scratch("there");
        let at = place(&mlc, ExtraKind::Update, "0005000010ABCD00");
        assert_eq!(at, mlc.join("usr").join("title").join("0005000e").join("10abcd00"));
        assert!(there(&mlc, "0005000010abcd00").is_empty());

        folder(&at, META, APP);
        let added = there(&mlc, "0005000010abcd00");
        assert_eq!(added, [Extra { root: at.clone(), ..update(Some(208)) }]);
        assert_eq!(update_version(&added), Some(208));
        let version = |path: &Path| own_version(&Game { path: path.into(), version: Some("300".into()), ..game("0005000010ABCD00", "") });
        assert_eq!(version(&mlc), Some(300));
        assert_eq!(version(&mlc.join("game.wux")), None, "what its last play ran");

        // A damaged one is still there to take away.
        std::fs::remove_file(at.join("meta/meta.xml")).unwrap();
        let added = there(&mlc, "0005000010abcd00");
        assert_eq!((added.len(), added[0].version), (1, None));
        std::fs::remove_dir_all(mlc).unwrap();
    }

    #[test]
    fn a_game_beside_its_update_is_not_taken_for_the_update() {
        use crate::backends::{EmulatorBackend, SEVERAL_GAMES};
        for image in ["game.wua", "Disc/game.wux"] {
            let dir = scratch("beside");
            folder(&dir.join("Update"), META, APP);
            assert!(find(&dir).is_some());
            std::fs::create_dir_all(dir.join("Disc")).unwrap();
            std::fs::write(dir.join(image), b"game").unwrap();
            assert_eq!(find(&dir), None, "{image}");
            assert_eq!(super::super::Cemu.identify(&dir).unwrap_err(), SEVERAL_GAMES);
            assert!(find(&dir.join("Update")).is_some(), "the update alone still goes in");
            std::fs::remove_dir_all(dir).unwrap();
        }

        let files = |name: &str| match name.to_ascii_lowercase().as_str() {
            "update/meta/meta.xml" => Some(META.as_bytes().to_vec()),
            _ => None,
        };
        let several = |list: &[&str]| several_packed(&list.iter().map(|name| name.to_string()).collect::<Vec<_>>(), &files);
        let update = ["Update/meta/meta.xml", "Update/code/app.xml", "Update/content/a"];
        assert!(!several(&update));
        assert!(several(&[&update[..], &["game.wua"]].concat()));
        assert!(!several(&["Game/meta/meta.xml", "Game/code/a", "Game/content/a", "game.wux"]), "a game beside its own image");
        assert!(several(&[&update[..], &["Game\\meta\\meta.xml", "Game\\code\\a", "Game\\content\\a"]].concat()));
        assert!(!several(&[&update[..], &["meta/meta.xml", "code/a", "content/a"]].concat()), "the game at the top is taken");
        assert!(!several(&[&update[..], &["Half/meta/meta.xml"]].concat()));
    }

    #[test]
    fn cemus_list_loses_only_what_was_removed() {
        let title = |id: &str| format!(" <title titleId=\"{id}\" version=\"208\">\n  <name>A &amp; B</name>\n </title>\n");
        let list = |ids: &[&str]| format!("<title_list>\n{}</title_list>", ids.iter().map(|id| title(id)).collect::<String>());
        let all = ["0005000010abcd00", "0005000e10abcd00", "0005000c10abcd00", "0005000e10abce00"];
        let left = without(&list(&all), &update(None));
        assert_eq!(left.matches("<title ").count(), 3);
        assert_eq!(left.matches("</title>").count(), 3);
        assert!(!left.contains(all[1]) && [0, 2, 3].iter().all(|at| left.contains(all[*at])));
        let none = list(&[all[0]]);
        assert_eq!(without(&none, &update(None)), none);
    }
}
