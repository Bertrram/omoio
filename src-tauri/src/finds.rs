//! The trinkets and Legendary Treasures of the player's Skylanders games, for
//! the Skylanders page: what each is called, looks like and adds.
//!
//! All of it comes from the player's own copy of a game, read by
//! omoio-portraits beside the figures' pictures into `trinkets.json` and
//! `treasures.json`, with a picture of each in a folder of the same name (its
//! README). None of it is in Omoio. Unlike a hat, each belongs to one game,
//! so every game with some that aren't read yet is offered, not only the
//! newest. Which of them the player has is collected_hats.rs's.

use crate::commands::{library_path, omoio_data_dir};
use crate::core::console::Console;
use crate::core::figures::{self, Game};
use crate::core::library::{self, Library};
use crate::figure_pictures::{png_names, READS_ALL_ICONS, READS_FINDS};
use crate::upgrades::{self, Source};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use tauri::AppHandle;

/// The version of the files' format Omoio knows. It goes up only when what
/// reads the old one would get the new one wrong.
const VERSION: u32 = 1;

/// SuperChargers' 60 treasures are some 5 KB. What is far past anything a
/// game holds is a damaged file or not the reader's.
const MOST_BYTES: u64 = 1 << 20;
const MOST: usize = 1000;
const LONGEST_NAME: usize = 80;
const LONGEST_SENTENCE: usize = 500;
const MOST_ADDED: u16 = 1000;

/// The games whose trinkets and treasures the reader knows.
const KNOWN: [(Console, Game); 6] = [
    (Console::Ps3, Game::Giants),
    (Console::Ps3, Game::SwapForce),
    (Console::WiiU, Game::SwapForce),
    (Console::Ps3, Game::TrapTeam),
    (Console::WiiU, Game::TrapTeam),
    (Console::WiiU, Game::SuperChargers),
];

/// The two kinds, each with the name of its file and its folder of pictures.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Trinkets,
    Treasures,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Trinkets => "trinkets",
            Self::Treasures => "treasures",
        }
    }

    fn is_in(self, game: Game) -> bool {
        match self {
            Self::Trinkets => has_trinkets(game),
            Self::Treasures => has_treasures(game),
        }
    }

    fn of(game: Game) -> impl Iterator<Item = Self> {
        [Self::Trinkets, Self::Treasures].into_iter().filter(move |kind| kind.is_in(game))
    }
}

pub fn has_trinkets(game: Game) -> bool {
    game == Game::TrapTeam
}

/// Spyro's Adventure has treasures too, which nothing reads yet.
pub fn has_treasures(game: Game) -> bool {
    matches!(game, Game::Giants | Game::SwapForce | Game::TrapTeam | Game::SuperChargers)
}

#[derive(Deserialize)]
struct Read {
    version: u32,
    /// Whichever of the two the file is of.
    #[serde(alias = "trinkets", alias = "treasures")]
    finds: Vec<ReadFind>,
}

#[derive(Deserialize)]
struct ReadFind {
    id: u32,
    name: String,
    level: Option<String>,
    #[serde(rename = "where")]
    place: Option<String>,
    #[serde(default)]
    adds: Vec<Added>,
    price: Option<u32>,
    rank: Option<u32>,
}

/// What a treasure adds, by the reader's word for the stat. There are more of
/// them than a hat has, so the page leaves out one it has no words for.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
struct Added {
    stat: String,
    amount: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Find {
    /// A trinket's place from 0, a treasure's level in Trap Team, its place in
    /// Giants, and in the later games a number made from its name there.
    id: u32,
    name: String,
    picture: Option<PathBuf>,
    /// The level it is in and the game's own sentence on where it is found,
    /// where it has them.
    level: Option<String>,
    #[serde(rename = "where")]
    place: Option<String>,
    adds: Vec<Added>,
    /// For one that is sold.
    price: Option<u32>,
    rank: Option<u32>,
}

#[derive(Debug, PartialEq, Serialize)]
struct InGame {
    game: Game,
    /// `None` for a game without them, and empty until they have been read.
    trinkets: Option<Vec<Find>>,
    treasures: Option<Vec<Find>>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Overview {
    /// The games in the library that have any, the newest first.
    games: Vec<InGame>,
    /// Those with some to read, the newest first, and then those an older
    /// reader left out pictures of (`upgrades::left_out`).
    read_from: Vec<Source>,
    /// Those left out of those because their disc image is encrypted, the
    /// newest first.
    locked: Vec<&'static str>,
}

/// A line of the game's text as it can be shown, with a line break in it as a
/// space.
pub(crate) fn line(text: &str, longest: usize) -> Option<String> {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let sound = !line.is_empty() && line.chars().count() <= longest && !line.contains(char::is_control);
    sound.then_some(line)
}

/// What was read of one kind, in the reader's order. `None` when it hasn't
/// been, or the file is damaged. One that makes no sense is left out.
fn read(folder: &Path, kind: Kind) -> Option<Vec<Find>> {
    let file = folder.join(format!("{}.json", kind.name()));
    if file.metadata().ok()?.len() > MOST_BYTES {
        return None;
    }
    let read: Read = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    if read.version != VERSION || read.finds.len() > MOST {
        return None;
    }
    let mut seen = BTreeSet::new();
    let find = |mut find: ReadFind| {
        find.adds.retain(|added| (1..=MOST_ADDED).contains(&added.amount));
        Some(Find {
            id: find.id,
            name: line(&find.name, LONGEST_NAME)?,
            picture: None,
            level: find.level.and_then(|level| line(&level, LONGEST_NAME)),
            place: find.place.and_then(|place| line(&place, LONGEST_SENTENCE)),
            adds: find.adds,
            price: find.price.filter(|&price| price > 0),
            rank: find.rank.filter(|&rank| rank > 0),
        })
    };
    Some(read.finds.into_iter().filter_map(find).filter(|find| seen.insert(find.id)).collect())
}

/// What the folders of one game's copies have of one kind: the list from the
/// first with any, and each picture from the first that has it.
fn list(folders: &[PathBuf], kind: Kind) -> Vec<Find> {
    let mut found = folders.iter().filter_map(|folder| read(folder, kind)).find(|list| !list.is_empty()).unwrap_or_default();
    let pictures: Vec<(PathBuf, BTreeSet<String>)> = folders.iter().map(|folder| folder.join(kind.name())).map(|folder| (folder.clone(), png_names(&folder).into_iter().collect())).collect();
    for find in &mut found {
        let name = find.id.to_string();
        find.picture = pictures.iter().find(|(_, names)| names.contains(&name)).map(|(folder, _)| folder.join(format!("{name}.png")));
    }
    found
}

/// Whether the reader knows what this game has of them.
fn known(game: &library::Game) -> Option<Game> {
    figures::game_from_title(&game.title).filter(|&which| KNOWN.contains(&(game.console, which)))
}

/// Whether a game's folder has all that is read of it.
fn is_read(folder: &Path, game: Game) -> bool {
    Kind::of(game).all(|kind| read(folder, kind).is_some() && folder.join(kind.name()).is_dir())
}

/// `can_read` is whether the reader Omoio fetches writes them at all, and
/// `all_pictures` whether it has the pictures the ones before it left out.
fn overview(data: &Path, library: &Library, can_read: bool, all_pictures: bool) -> Overview {
    let pictures = data.join("figure-pictures");
    let folder = |game: &library::Game| library::is_plain_id(&game.title_id).then(|| pictures.join(&game.title_id));
    let present: BTreeSet<Game> = library.games().iter().filter_map(known).collect();
    let games = present.into_iter().rev().map(|which| {
        let folders: Vec<PathBuf> = library.games().iter().filter(|game| known(game) == Some(which)).filter_map(folder).collect();
        let of = |kind: Kind| kind.is_in(which).then(|| list(&folders, kind));
        InGame { game: which, trinkets: of(Kind::Trinkets), treasures: of(Kind::Treasures) }
    });
    let games: Vec<InGame> = games.collect();
    // One copy of a game that gave some of each leaves the others nothing to
    // give, and one that gave none leaves them to be tried.
    let gave = |folder: &Path, which| is_read(folder, which) && Kind::of(which).all(|kind| read(folder, kind).is_some_and(|list| !list.is_empty()));
    let had: BTreeSet<Game> = library.games().iter().filter_map(|game| known(game).filter(|&which| folder(game).is_some_and(|folder| gave(&folder, which)))).collect();
    let wanted = |game: &library::Game| known(game).filter(|which| !had.contains(which) && !folder(game).is_some_and(|folder| is_read(&folder, *which)));
    let (mut read_from, locked) = if can_read { upgrades::sources(data, library, None, wanted, |_| false) } else { Default::default() };
    if all_pictures {
        // One the game's other copy has the picture of isn't missing. A game
        // with a kind unread is asked for that already.
        let drawn = |list: &Option<Vec<Find>>| list.as_ref().is_none_or(|list| list.iter().all(|find| find.picture.is_some()));
        let lacks = |game: &library::Game| wanted(game).is_none() && games.iter().any(|one| known(game) == Some(one.game) && !(drawn(&one.trinkets) && drawn(&one.treasures)));
        read_from.extend(upgrades::left_out(data, library, lacks));
    }
    Overview { games, read_from, locked }
}

/// Before the pictures read anew take the place of the ones from before:
/// what of the trinkets and treasures this read didn't get is kept.
pub fn keep(before: &Path, fresh: &Path) {
    for kind in [Kind::Trinkets, Kind::Treasures] {
        if read(fresh, kind).is_none_or(|list| list.is_empty()) && read(before, kind).is_some() {
            let file = format!("{}.json", kind.name());
            let _ = std::fs::copy(before.join(&file), fresh.join(&file));
        }
        keep_pictures(before, fresh, kind.name());
    }
}

/// `keep` for one folder of pictures beside the figures', by name.
pub fn keep_pictures(before: &Path, fresh: &Path, of: &str) {
    let (before, fresh) = (before.join(of), fresh.join(of));
    let had: BTreeSet<String> = png_names(&fresh).into_iter().collect();
    let missing: Vec<String> = png_names(&before).into_iter().filter(|name| !had.contains(name)).collect();
    if !missing.is_empty() && std::fs::create_dir_all(&fresh).is_ok() {
        for name in missing {
            let file = format!("{name}.png");
            let _ = std::fs::copy(before.join(&file), fresh.join(&file));
        }
    }
}

/// Notes that a game's pictures have been read and gave none of these, so the
/// page doesn't ask for them again. Only for a game the reader knows them of.
pub fn note_none(game: &library::Game, folder: &Path) {
    let Some(which) = known(game) else { return };
    for kind in Kind::of(which) {
        if read(folder, kind).is_none() {
            let _ = std::fs::write(folder.join(format!("{}.json", kind.name())), format!(r#"{{"version":{VERSION},"{}":[]}}"#, kind.name()));
        }
        let _ = std::fs::create_dir_all(folder.join(kind.name()));
    }
}

/// The trinkets and Legendary Treasures of every game in the library that has
/// them, as read from the player's own copies.
#[tauri::command]
pub async fn skylander_finds(app: AppHandle) -> Result<Overview, String> {
    crate::commands::off_the_window(move || Ok(overview(&omoio_data_dir(&app)?, &Library::load(&library_path(&app)?), READS_FINDS, READS_ALL_ICONS))).await?
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRINKETS: &str = include_str!("../../test/finds/trinkets.json");
    const TREASURES: &str = include_str!("../../test/finds/treasures.json");

    const GAMES: [(&str, &str, &str); 7] = [
        ("wii", "SSPE52", "Skylanders Spyro's Adventure"),
        ("ps3", "BLES01689", "Skylanders Giants"),
        ("wiiu", "WUD3", "Skylanders SWAP Force"),
        ("wiiu", "WUD1", "Skylanders - Trap Team"),
        ("ps3", "BLES02055", "Skylanders Trap Team"),
        ("wiiu", "WUD4", "Skylanders SuperChargers"),
        ("wiiu", "WUD5", "Skylanders Imaginators"),
    ];

    struct Data(PathBuf);

    impl Data {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("omoio-finds-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            let data = Data(folder);
            data.library(&GAMES);
            data
        }

        fn library(&self, games: &[(&str, &str, &str)]) {
            let game = |(console, id, title): &(&str, &str, &str)| {
                format!(r#"{{"console":"{console}","title_id":"{id}","title":"{title}","version":null,"update_version":null,"path":"x","size_bytes":1}}"#)
            };
            self.write("library.json", &format!(r#"{{"games":[{}]}}"#, games.iter().map(game).collect::<Vec<_>>().join(",")));
        }

        fn write(&self, path: &str, text: &str) {
            let path = self.0.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        fn read(&self, title_id: &str, file: &str, text: &str) {
            self.write(&format!("figure-pictures/{title_id}/{file}"), text);
        }

        fn folder(&self, title_id: &str) -> PathBuf {
            self.0.join("figure-pictures").join(title_id)
        }

        fn overview(&self) -> Overview {
            overview(&self.0, &self.loaded(), true, true)
        }

        fn loaded(&self) -> Library {
            Library::load(&self.0.join("library.json"))
        }

        fn asks(&self) -> Vec<String> {
            let id = |from: &Source| serde_json::to_value(from).unwrap()["title_id"].as_str().unwrap().to_string();
            self.overview().read_from.iter().map(id).collect()
        }

        fn note_none(&self) {
            for game in self.loaded().games() {
                let folder = self.folder(&game.title_id);
                std::fs::create_dir_all(&folder).unwrap();
                note_none(game, &folder);
            }
        }
    }

    impl Drop for Data {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn each_game_has_its_own_and_an_unread_one_has_none_yet() {
        let data = Data::new("own");
        let shape = |found: &Overview| found.games.iter().map(|one| (one.game, one.trinkets.as_ref().map(Vec::len), one.treasures.as_ref().map(Vec::len))).collect::<Vec<_>>();
        assert_eq!(
            shape(&data.overview()),
            [(Game::SuperChargers, None, Some(0)), (Game::TrapTeam, Some(0), Some(0)), (Game::SwapForce, None, Some(0)), (Game::Giants, None, Some(0))]
        );
        data.read("BLES02055", "trinkets.json", TRINKETS);
        data.read("WUD3", "treasures.json", TREASURES);
        assert_eq!(
            shape(&data.overview()),
            [(Game::SuperChargers, None, Some(0)), (Game::TrapTeam, Some(3), Some(0)), (Game::SwapForce, None, Some(3)), (Game::Giants, None, Some(0))]
        );
        data.library(&[GAMES[0], GAMES[6]]);
        assert_eq!(data.overview(), Overview { games: vec![], read_from: vec![], locked: vec![] });
    }

    /// The page's tests take their answer from the same file, so what they
    /// are given is what Omoio sends.
    #[test]
    fn the_page_gets_what_its_tests_are_given() {
        let data = Data::new("page");
        data.library(&[GAMES[3], GAMES[1]]);
        data.read("WUD1", "trinkets.json", TRINKETS);
        data.read("WUD1", "treasures.json", TREASURES);
        for picture in ["trinkets/0.png", "trinkets/32.png", "treasures/314.png"] {
            data.read("WUD1", picture, "");
        }
        let pictures = format!("{}{}", data.0.join("figure-pictures").display(), std::path::MAIN_SEPARATOR);
        let sent = serde_json::to_string(&data.overview()).unwrap();
        let sent = sent.replace(&serde_json::to_string(&pictures).unwrap().replace('"', ""), "").replace("\\\\", "/");
        let sent: serde_json::Value = serde_json::from_str(&sent).unwrap();
        let given: serde_json::Value = serde_json::from_str(include_str!("../../test/finds/skylander_finds.json")).unwrap();
        assert_eq!(sent, given, "{sent}");
    }

    #[test]
    fn every_game_with_an_encrypted_image_is_named() {
        let data = Data::new("locked");
        let mut image = vec![0; 0x1000];
        image[0xF70..0xF80].copy_from_slice(b"Encrypted 3K BLD");
        std::fs::write(data.0.join("game.iso"), image).unwrap();
        let path = serde_json::to_string(&data.0.join("game.iso")).unwrap();
        let library = std::fs::read_to_string(data.0.join("library.json")).unwrap().replace(r#""path":"x""#, &format!(r#""path":{path}"#));
        data.write("library.json", &library);
        let found = data.overview();
        assert_eq!(found.locked, [Game::TrapTeam.name(), Game::Giants.name()], "the PS3's, the newest first");
        assert_eq!(data.asks(), ["WUD4", "WUD1", "WUD3"]);
    }

    #[test]
    fn two_copies_of_a_game_are_one() {
        let data = Data::new("copies");
        data.read("WUD1", "trinkets.json", r#"{"version":1,"trinkets":[]}"#);
        data.read("WUD1", "trinkets/1.png", "");
        data.read("BLES02055", "trinkets.json", TRINKETS);
        data.read("BLES02055", "trinkets/0.png", "");
        data.read("BLES02055", "trinkets/1.png", "");
        let found = data.overview();
        let trinkets = found.games.iter().find(|one| one.game == Game::TrapTeam).unwrap().trinkets.as_ref().unwrap();
        let from: Vec<_> = trinkets.iter().map(|one| one.picture.as_ref().map(|file| file.strip_prefix(data.0.join("figure-pictures")).unwrap().to_path_buf())).collect();
        let at = |game: &str, file: &str| Some(Path::new(game).join("trinkets").join(file));
        assert_eq!(from, [at("BLES02055", "0.png"), at("WUD1", "1.png"), None]);
    }

    #[test]
    fn every_game_with_some_unread_is_asked_for_and_only_once() {
        let data = Data::new("asks");
        assert_eq!(data.asks(), ["WUD4", "BLES02055", "WUD1", "WUD3", "BLES01689"], "the newest first, and the PS3's needs no copy");
        // What 0.6.1 left: pictures and hats, and none of these.
        data.read("BLES02055", "4-0000.png", "");
        data.read("BLES02055", "hats.json", r#"{"version":1,"hats":[]}"#);
        assert_eq!(data.asks().len(), 5);
        data.read("BLES02055", "trinkets.json", TRINKETS);
        data.read("BLES02055", "trinkets/0.png", "");
        assert_eq!(data.asks().len(), 5, "its treasures are still unread");
        data.read("BLES02055", "treasures.json", TREASURES);
        data.read("BLES02055", "treasures/314.png", "");
        assert_eq!(data.asks(), ["WUD4", "WUD3", "BLES01689"], "nor its other copy");

        data.note_none();
        assert_eq!(data.asks(), Vec::<String>::new());
        assert_eq!(read(&data.folder("BLES02055"), Kind::Trinkets).unwrap().len(), 3, "what was read stays");
        assert!(!data.folder("WUD5").join("treasures.json").exists() && !data.folder("BLES01689").join("trinkets.json").exists(), "a later reader may know them");
        assert!(overview(&data.0, &data.loaded(), false, false).read_from.is_empty());
    }

    #[test]
    fn a_copy_that_gave_none_leaves_the_games_other_copy_to_be_tried() {
        let data = Data::new("other-copy");
        data.library(&GAMES[3..5]);
        let library = data.loaded();
        let ps3 = library.games().iter().find(|game| game.title_id == "BLES02055").unwrap();
        std::fs::create_dir_all(data.folder("BLES02055")).unwrap();
        note_none(ps3, &data.folder("BLES02055"));
        assert_eq!(data.asks(), ["WUD1"]);
    }

    #[test]
    fn those_an_older_reader_drew_no_picture_of_are_asked_for_once() {
        let data = Data::new("left-out");
        data.library(&GAMES[3..5]);
        data.read("WUD1", "upgrades.json", r#"{"version":1,"characters":[]}"#);
        data.read("WUD1", "trinkets.json", TRINKETS);
        data.read("WUD1", "trinkets/0.png", "");
        data.read("WUD1", "treasures.json", TREASURES);
        data.read("WUD1", "treasures/314.png", "");
        assert_eq!(data.asks(), ["WUD1"]);
        assert_eq!(serde_json::to_value(&data.overview().read_from[0]).unwrap()["missing"], true);
        assert!(overview(&data.0, &data.loaded(), true, false).read_from.is_empty(), "with a reader that leaves them out too");

        let found = data.overview();
        for (kind, list) in [("trinkets", &found.games[0].trinkets), ("treasures", &found.games[0].treasures)] {
            for find in list.as_ref().unwrap() {
                data.read("BLES02055", &format!("{kind}/{}.png", find.id), "");
            }
        }
        assert!(data.asks().is_empty(), "the other copy has them all");
        std::fs::remove_file(data.folder("BLES02055").join("trinkets/1.png")).unwrap();
        assert_eq!(data.asks(), ["WUD1"]);
        data.read("WUD1", "upgrades.json", r#"{"version":1,"reader":"0.7.1","characters":[]}"#);
        assert!(data.asks().is_empty(), "the newer one found none either");
    }

    #[test]
    fn a_reader_that_has_none_to_give_isnt_asked() {
        let data = Data::new("older");
        let found = overview(&data.0, &data.loaded(), false, false);
        assert_eq!((found.read_from.len(), found.games.len()), (0, 4));
    }

    #[test]
    fn a_read_that_gives_less_loses_nothing_from_before() {
        let data = Data::new("keep");
        data.read("BLES02055", "trinkets.json", TRINKETS);
        data.read("BLES02055", "trinkets/0.png", "old");
        data.read("BLES02055", "trinkets/1.png", "old");
        data.read("BLES02055.new", "treasures.json", TREASURES);
        data.read("BLES02055.new", "trinkets/1.png", "new");
        let (before, fresh) = (data.folder("BLES02055"), data.folder("BLES02055.new"));
        keep(&before, &fresh);
        assert_eq!((read(&fresh, Kind::Trinkets).unwrap().len(), read(&fresh, Kind::Treasures).unwrap().len()), (3, 3));
        let picture = |name: &str| std::fs::read_to_string(fresh.join("trinkets").join(name)).unwrap();
        assert_eq!((picture("0.png"), picture("1.png")), ("old".to_string(), "new".to_string()));
        assert!(!fresh.join("treasures").exists(), "there were none before");

        // The list read this time wins, unless it is empty.
        data.read("BLES02055.new", "trinkets.json", r#"{"version":1,"trinkets":[{"id":4,"name":"New"}]}"#);
        keep(&before, &fresh);
        assert_eq!(read(&fresh, Kind::Trinkets).unwrap().len(), 1);
        data.read("BLES02055.new", "trinkets.json", r#"{"version":1,"trinkets":[]}"#);
        keep(&before, &fresh);
        assert_eq!(read(&fresh, Kind::Trinkets).unwrap().len(), 3);
        keep(&data.folder("nothing"), &fresh);
        assert_eq!(png_names(&fresh.join("trinkets")).len(), 2);
    }

    #[test]
    fn a_damaged_file_or_find_is_left_out() {
        let data = Data::new("damaged");
        let read = |text: &str| {
            data.read("WUD3", "treasures.json", text);
            read(&data.folder("WUD3"), Kind::Treasures)
        };
        assert_eq!(read(TREASURES).unwrap().len(), 3);
        for cut in 0..TREASURES.trim_end().len() {
            assert_eq!(read(&TREASURES[..cut]), None, "cut off at {cut}");
        }
        let file = |finds: &str| format!(r#"{{"version":1,"treasures":[{finds}]}}"#);
        assert_eq!(read(&file("")), Some(vec![]), "read, and there were none");
        for bad in ["[]".to_string(), TREASURES.replace(r#""version":1"#, r#""version":2"#), file(r#"{"id":-1,"name":"A"}"#), file(r#"{"name":"A"}"#), format!("{TREASURES}{}", " ".repeat(1 << 20)), file(&vec![r#"{"id":1,"name":"A"}"#; 1001].join(","))] {
            assert_eq!(read(&bad), None, "{:.60}", bad);
        }
        let good = r#"{"id":1,"name":"A"}"#;
        for bad in [r#"{"id":2,"name":" "}"#, r#"{"id":2,"name":"\u0007"}"#, r#"{"id":1,"name":"Again"}"#, &format!(r#"{{"id":2,"name":"{}"}}"#, "x".repeat(81))] {
            assert_eq!(read(&file(&format!("{good},{bad}"))).unwrap().len(), 1, "{bad}");
        }
        let odd = r#"{"id":1,"name":"A\r\nline","level":"","where":"\u0007","adds":[{"stat":"luck","amount":0},{"stat":"new_one","amount":2}],"price":0,"rank":0}"#;
        let odd = read(&file(odd)).unwrap().remove(0);
        assert_eq!((odd.name.as_str(), odd.level, odd.place, odd.price, odd.rank), ("A line", None, None, None, None));
        assert_eq!(odd.adds, [Added { stat: "new_one".into(), amount: 2 }]);
    }
}
