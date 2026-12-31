//! What the Skylanders page shows: every figure Omoio knows of, the files
//! the user has saved of each, and its picture. It asks no running game,
//! so it has only what Omoio already keeps: the lists read from the
//! emulators' figure makers and the pictures read from the user's games.

use crate::core::figure_data;
use crate::core::figures::{self, Character, Game, Half, Offer};
use crate::core::library::{self, Library};
use crate::core::{console::Console, editions, imaginators, roster, vehicles};
use crate::figure_pictures::png_names;
use crate::portal_menu;
use crate::runs::figure_name;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Serialize)]
pub struct Collection {
    /// The Skylanders games in the library, the oldest first.
    games: Vec<Game>,
    /// How far the user is through the Skylanders of each of those.
    used: Vec<UsedOf>,
    figures: Vec<Collected>,
    /// The pictures that are of no figure, by name: elements, classes and
    /// villains.
    pictures: BTreeMap<String, PathBuf>,
}

#[derive(Debug, PartialEq, Serialize)]
struct UsedOf {
    game: Game,
    used: usize,
    of: usize,
}

#[derive(Serialize)]
struct Collected {
    #[serde(flatten)]
    figure: Offer,
    /// The games that read it, the oldest first.
    games: Vec<Game>,
    /// Only the Wii U versions of those read it.
    nintendo_only: bool,
    picture: Option<PathBuf>,
    saved: Vec<Saved>,
}

#[derive(Debug, PartialEq, Serialize)]
struct Saved {
    /// The file's name without its extension.
    name: String,
    /// The file, which the calls that change it take.
    file: PathBuf,
    /// When it was last written, in seconds since the epoch.
    at: u64,
    /// A game has saved time, experience or gold to it. Kept in a swapper's
    /// top half, and not read from a Creation Crystal.
    #[serde(skip)]
    used: bool,
}

const GAMES: [Game; 6] =
    [Game::Spyro, Game::Giants, Game::SwapForce, Game::TrapTeam, Game::SuperChargers, Game::Imaginators];

/// How well a game's pictures show a figure large. SWAP Force and Spyro's
/// Adventure draw the whole figure on nothing, 256 pixels wide or more. The
/// others have its face in a frame, from Giants' 256 down to SuperChargers'
/// 88 (measured on the pictures read from Bertram's copies). Spyro's magic
/// items and adventure packs are the exception, see `is_icon`.
fn size_of(game: Option<Game>) -> u8 {
    match game {
        Some(Game::SwapForce) => 6,
        Some(Game::Spyro) => 5,
        Some(Game::Giants) => 4,
        Some(Game::Imaginators) => 3,
        Some(Game::TrapTeam) => 2,
        Some(Game::SuperChargers) => 1,
        None => 0,
    }
}

/// Whether a game's picture is only an icon. Spyro's Adventure draws its
/// magic items (200 up) and adventure packs (300 up) 64 pixels wide, where
/// every later game that has them draws them larger.
fn is_icon(game: Option<Game>, name: &str) -> bool {
    let id = name.split('-').next().and_then(|id| id.parse::<u16>().ok());
    game == Some(Game::Spyro) && id.is_some_and(|id| (200..400).contains(&id))
}

/// The picture name of a swapper's bottom half, from its top's, which is
/// numbered 1,000 higher. Trap Team shows a swapper by its top alone, and
/// pictures read from it by an older reader have none for the bottoms, which
/// stood without one in Big Picture (December 2026).
fn bottom_of(name: &str) -> Option<String> {
    let rest = name.strip_prefix("20").filter(|rest| rest.find('-') == Some(2))?;
    Some(format!("10{rest}"))
}

/// Every picture read out of any of the games, by name: a figure's from the
/// game that shows it best, and a symbol's from the newest that draws them
/// as the older games do. Imaginators draws the elements heavier, with their
/// holes closed when small, so only what no other game has, such as Kaos,
/// comes from it.
pub(crate) fn pictures(
    data: &Path,
    library: &[library::Game],
) -> (BTreeMap<String, PathBuf>, BTreeMap<String, PathBuf>) {
    let mut folders: Vec<(Option<Game>, PathBuf, Vec<String>)> = std::fs::read_dir(data.join("figure-pictures"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| {
            let id = entry.file_name();
            let game = library.iter().find(|game| *game.title_id == *id);
            (game.and_then(|game| figures::game_from_title(&game.title)), entry.path(), png_names(&entry.path()))
        })
        .collect();
    let (mut of_figures, mut others) = (BTreeMap::new(), BTreeMap::new());
    let figure = |name: &str| name.starts_with(|first: char| first.is_ascii_digit());
    folders.sort_by_key(|(game, ..)| size_of(*game));
    for (game, folder, names) in &folders {
        for name in names.iter().filter(|name| figure(name)) {
            if is_icon(*game, name) && of_figures.contains_key(name) {
                continue;
            }
            let file = folder.join(format!("{name}.png"));
            if let Some(bottom) = bottom_of(name).filter(|bottom| !names.contains(bottom)) {
                of_figures.insert(bottom, file.clone());
            }
            of_figures.insert(name.clone(), file);
        }
    }
    folders.sort_by_key(|(game, ..)| game.filter(|game| *game != Game::Imaginators));
    for (_, folder, names) in &folders {
        for name in names.iter().filter(|name| !figure(name)) {
            others.insert(name.clone(), folder.join(format!("{name}.png")));
        }
    }
    (of_figures, others)
}

/// A figure's own picture, or its plain version's, or any version's. A
/// Creation Crystal's variant is its casing, so for one only its own will do.
pub(crate) fn picture(pictures: &BTreeMap<String, PathBuf>, id: u16, variant: u16) -> Option<PathBuf> {
    let own = pictures.get(&format!("{id}-{variant:04x}"));
    if own.is_some() || imaginators::is_crystal(id) {
        return own.cloned();
    }
    let any = format!("{id}-");
    pictures.range(any.clone()..).next().filter(|(name, _)| name.starts_with(&any)).map(|(_, file)| file.clone())
}

/// The number of the listed figure a saved one is: its own, or its
/// character's plain figure under the other number (`figures::is_plain`). Of
/// a sidekick and its Mini, which are both plain, the sidekick.
fn listed_as(offers: &[Offer], id: u16, variant: u16) -> Option<(u16, u16)> {
    let same = || offers.iter().filter(|offer| offer.character.id == id);
    let own = same().find(|offer| offer.character.variant == variant);
    let plain = || same().filter(|offer| offer.plain && figures::is_plain(id, variant)).min_by_key(|offer| offer.character.variant);
    own.or_else(plain).map(|offer| (id, offer.character.variant))
}

/// The user's figure files, each by what its own first blocks say it is,
/// which no game encrypts.
fn saved(folder: &Path) -> Vec<((u16, u16), Saved)> {
    let read = |path: PathBuf| {
        let about = path.metadata().ok()?;
        if !portal_menu::is_figure(&path) || !about.is_file() || about.len() != figure_data::SIZE as u64 {
            return None;
        }
        let figure = portal_menu::as_it_was(&path)?;
        let at = about.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
        let name = path.file_stem()?.to_string_lossy().into_owned();
        figure_data::number_ok(&figure)
            .then(|| ((figure_data::id(&figure), figure_data::variant(&figure)), Saved { name, file: path, at, used: is_used(&figure) }))
    };
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut found: Vec<_> = files.filter_map(|entry| read(entry.path())).collect();
    found.sort_by(|(_, a), (_, b)| b.at.cmp(&a.at).then_with(|| a.name.cmp(&b.name)));
    found
}

fn is_used(figure: &[u8; figure_data::SIZE]) -> bool {
    figure_data::progress(figure).is_some_and(|far| far.seconds > Some(0) || far.experience > Some(0) || far.gold > Some(0))
}

/// How many of the Skylanders in `game` are among `used`, which goes by each
/// one's first number: a variant or a rerelease is the same Skylander.
fn used_of(game: Game, used: &BTreeSet<u16>) -> UsedOf {
    let all: BTreeSet<u16> = roster::pool(game).iter().map(|one| roster::family(one.id)).collect();
    UsedOf { game, used: all.intersection(used).count(), of: all.len() }
}

/// A completed list with every plain Skylander and vehicle it is missing after
/// it. Dolphin's figures are read game by game, so a player who has opened the
/// menu only in Spyro's Adventure on the Wii has a list of that game's alone,
/// and the page showed the later games' special editions without the Skylanders
/// they are of (issue 47).
fn with_everyone(mut listed: Vec<Character>) -> Vec<Character> {
    let everyone: BTreeSet<u16> = GAMES.into_iter().flat_map(roster::pool).map(|one| one.id).collect();
    let bottoms = everyone.iter().filter(|&&id| figures::half(id) == Some(Half::Top)).map(|id| id - 1000);
    let characters = everyone.iter().copied().chain(bottoms).map(|id| (id, figure_name(id)));
    let vehicles = vehicles::VEHICLES.iter().map(|vehicle| (vehicle.id, vehicle.name.to_string()));
    let missing: Vec<Character> = characters
        .chain(vehicles)
        .filter(|&(id, _)| !listed.iter().any(|one| one.id == id && figures::is_plain(id, one.variant)))
        .map(|(id, name)| Character { name, id, variant: 0x0000 })
        .collect();
    listed.extend(missing);
    listed
}

pub fn collect(data: &Path) -> Collection {
    let library = Library::load(&data.join("library.json"));
    let (of_figures, others) = pictures(data, library.games());
    // Every game's figures, as the newest offers them on the console that
    // takes them all. Before any list is read there would be only the ones
    // no list has, so there are none.
    let every = |listed| figures::offers(listed, Some(Game::Imaginators), Console::WiiU);
    // With what the menu adds to those lists. Giants gets all of it: the
    // later games leave its sidekicks out.
    let completed = |listed| editions::completed(listed, Some(Game::Giants));
    let mut offers = portal_menu::from_the_others(data, "").map(completed).map(with_everyone).map(every).unwrap_or_default();

    let mut used = BTreeSet::new();
    let mut files: BTreeMap<(u16, u16), Vec<Saved>> = BTreeMap::new();
    for ((id, variant), file) in saved(&data.join("figures")) {
        let number = listed_as(&offers, id, variant).unwrap_or_else(|| {
            // One no list has goes by its file's name.
            offers.extend(every(vec![Character { name: file.name.clone(), id, variant }]).into_iter().take(1));
            (id, variant)
        });
        if file.used {
            used.insert(roster::family(id));
        }
        files.entry(number).or_default().push(file);
    }

    let figures = offers
        .into_iter()
        .map(|figure| {
            let (id, variant) = (figure.character.id, figure.character.variant);
            Collected {
                games: GAMES.into_iter().filter(|&game| figures::reads(game, id, variant)).collect(),
                nintendo_only: vehicles::nintendo_only(id),
                picture: picture(&of_figures, id, variant),
                saved: files.remove(&(id, variant)).unwrap_or_default(),
                figure,
            }
        })
        .collect();
    let skylanders = library.games().iter().filter(|game| figures::is_skylanders(&game.title));
    let mut games: Vec<Game> = skylanders.filter_map(|game| figures::game_from_title(&game.title)).collect();
    games.sort();
    games.dedup();
    let used = games.iter().map(|&game| used_of(game, &used)).collect();
    Collection { games, used, figures, pictures: others }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn figure(id: u16, variant: u16) -> [u8; figure_data::SIZE] {
        let mut figure = [0u8; figure_data::SIZE];
        figure[0x10..0x12].copy_from_slice(&id.to_le_bytes());
        figure[0x1C..0x1E].copy_from_slice(&variant.to_le_bytes());
        let crc = figure_data::crc16(&figure[..0x1E]);
        figure[0x1E..0x20].copy_from_slice(&crc.to_le_bytes());
        figure
    }

    #[test]
    fn a_skylander_used_in_two_versions_is_one_of_its_game() {
        let used = |ids: &[u16], game| used_of(game, &ids.iter().map(|&id| roster::family(id)).collect());
        // Spyro, Dark Spyro and Legendary Spyro.
        let spyros = [16, 28, 416];
        assert_eq!(used(&spyros, Game::Spyro).used, 1);
        assert_eq!(used(&spyros, Game::Imaginators).used, 1);
        // A bottom half, a Creation Crystal and a trap are none.
        assert_eq!(used(&[1015, 680, 211], Game::Imaginators).used, 0);
        assert_eq!(used(&[2015], Game::Giants).used, 0, "a later game's");
        assert_eq!(used(&[2015], Game::SwapForce).used, 1);
        assert_eq!(used_of(Game::Spyro, &BTreeSet::new()), UsedOf { game: Game::Spyro, used: 0, of: 32 });
    }

    #[test]
    fn a_figure_is_used_once_a_game_has_saved_to_it() {
        use figure_data::tests::one_played;
        assert!(is_used(&one_played(16)) && is_used(&one_played(2015)));
        assert!(!is_used(&figure(16, 0)), "a new one");
        assert!(!is_used(&one_played(1015)), "a bottom half, whose top has it all");
        assert!(!is_used(&one_played(211)), "a trap");
    }

    #[test]
    fn spyros_icons_stand_aside_for_a_larger_picture() {
        assert!(is_icon(Some(Game::Spyro), "205-0000"));
        assert!(is_icon(Some(Game::Spyro), "302-0000"));
        assert!(!is_icon(Some(Game::Spyro), "16-0000"));
        assert!(!is_icon(Some(Game::Giants), "205-0000"));
    }

    #[test]
    fn a_swappers_bottom_takes_its_tops_picture_where_its_game_has_none() {
        assert_eq!(bottom_of("2015-2402").as_deref(), Some("1015-2402"));
        assert_eq!([bottom_of("200-0000"), bottom_of("1015-2402"), bottom_of("20-1801")], [None, None, None]);
        let data = std::env::temp_dir().join(format!("omoio-collection-bottoms-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        for picture in ["TRAP/2015-2402", "SWAP/2004-0000", "SWAP/1004-0000"] {
            let path = data.join(format!("figure-pictures/{picture}.png"));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"").unwrap();
        }
        let (figures, _) = pictures(&data, &[]);
        assert!(figures["1015-2402"].ends_with("TRAP/2015-2402.png"));
        assert!(figures["1004-0000"].ends_with("SWAP/1004-0000.png"), "its own");
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_figure_gets_its_own_picture_or_its_plain_ones() {
        let names = ["1-1801", "16-0000", "16-1801", "160-0000", "680-0002"];
        let pictures = names.map(|name| (name.to_string(), PathBuf::from(name))).into();
        let of = |id, variant| picture(&pictures, id, variant).map(|file| file.to_string_lossy().into_owned());
        assert_eq!(of(16, 0x1801).as_deref(), Some("16-1801"));
        assert_eq!(of(16, 0x2805).as_deref(), Some("16-0000"));
        assert_eq!(of(1, 0).as_deref(), Some("1-1801"));
        assert_eq!(of(17, 0), None);
        assert_eq!(of(680, 3), None, "a crystal's variant is its casing");
    }

    #[test]
    fn every_known_figure_comes_with_its_files_games_and_best_picture() {
        let data = std::env::temp_dir().join(format!("omoio-collection-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let write = |path: &str, bytes: &[u8]| {
            let path = data.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        };
        assert!(collect(&data).figures.is_empty(), "no list read yet");

        let game = |console: &str, id: &str, title: &str| {
            format!(r#"{{"console":"{console}","title_id":"{id}","title":"{title}","version":null,"update_version":null,"path":"x","size_bytes":1}}"#)
        };
        let library = [
            game("wiiu", "WUD1", "Skylanders - Imaginators"),
            game("ps3", "BLES01860", "Skylanders SWAP Force"),
            game("ps3", "BLES01002", "Another game"),
        ];
        write("library.json", format!(r#"{{"games":[{}]}}"#, library.join(",")).as_bytes());
        write(
            "characters-ps3.json",
            br#"{"version":"1","characters":[{"name":"Spyro","id":16,"variant":0},{"name":"Bash","id":4,"variant":0},{"name":"Hammer Slam Bowser","id":3424,"variant":0}]}"#,
        );
        for picture in ["WUD1/16-0000", "WUD1/16-1801", "BLES01860/16-0000", "WUD1/element-magic", "WUD1/element-kaos", "BLES01860/element-magic"] {
            write(&format!("figure-pictures/{picture}.png"), b"");
        }
        write("figures/Spyro.sky", &figure(16, 0));
        write("figures/Spyro 2.sky", &figure(16, 0));
        write("figures/My own Bash.sky", &figure(4, 0x1801));
        write("figures/Not a figure.sky", b"short");

        let found = collect(&data);
        assert_eq!(found.games, [Game::SwapForce, Game::Imaginators]);
        let of = |name: &str| found.figures.iter().find(|each| each.figure.character.name == name).unwrap();
        let mut files: Vec<&str> = of("Spyro").saved.iter().map(|file| file.name.as_str()).collect();
        files.sort();
        assert_eq!(files, ["Spyro", "Spyro 2"]);
        assert_eq!(of("Spyro").games, GAMES);
        assert!(of("Spyro").picture.as_ref().unwrap().starts_with(data.join("figure-pictures/BLES01860")), "the larger");
        assert!(found.pictures["element-magic"].starts_with(data.join("figure-pictures/BLES01860")), "not Imaginators'");
        assert!(found.pictures["element-kaos"].starts_with(data.join("figure-pictures/WUD1")), "only Imaginators has it");
        assert_eq!((of("Bash").saved.len(), &of("Bash").picture), (0, &None));
        assert_eq!(of("My own Bash").saved.len(), 1);
        assert_eq!(of("My own Bash").games, GAMES[1..], "a Giants version");
        assert!(of("Hammer Slam Bowser").nintendo_only);
        assert_eq!(found.figures.iter().filter(|each| !each.saved.is_empty()).count(), 2);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_plain_figure_is_one_under_either_number() {
        let data = std::env::temp_dir().join(format!("omoio-collection-plain-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(data.join("figures")).unwrap();
        let list = |file: &str, figures: &str| {
            std::fs::write(data.join(file), format!(r#"{{"version":"1","characters":[{figures}]}}"#)).unwrap();
        };
        let save = |name: &str, id, variant| std::fs::write(data.join("figures").join(name), figure(id, variant)).unwrap();
        let of = |id: u16| -> Vec<(u16, usize)> {
            let found = collect(&data).figures.into_iter().filter(|each| each.figure.character.id == id);
            found.map(|each| (each.figure.character.variant, each.saved.len())).collect()
        };
        // Cemu's list with a figure made in Dolphin, then Dolphin's beside
        // it with one made in Cemu too.
        list("characters-wiiu.json", r#"{"name":"Tree Rex","id":112,"variant":0},{"name":"Gnarly Tree Rex","id":112,"variant":5634}"#);
        save("Tree Rex.sky", 112, 0x1206);
        assert_eq!(of(112), [(0x0000, 1), (0x1602, 0)]);
        list("characters-wii-giants.json", r#"{"name":"Tree Rex","id":112,"variant":4614}"#);
        save("Tree Rex 2.sky", 112, 0x0000);
        assert_eq!(of(112), [(0x1206, 2), (0x1602, 0)]);
        // One no list has, saved under both.
        save("Swarm.sky", 101, 0x0000);
        save("Swarm 2.sky", 101, 0x1206);
        assert_eq!(of(101).iter().map(|(_, files)| files).sum::<usize>(), 2);
        assert_eq!(of(101).iter().filter(|(_, files)| *files == 2).count(), 1);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn what_the_menu_adds_to_a_list_is_on_the_page_too() {
        let data = std::env::temp_dir().join(format!("omoio-collection-editions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        let listed = Character { name: "Whirlwind".into(), id: 0, variant: 0 };
        std::fs::write(data.join("characters-wiiu.json"), r#"{"version":"1","characters":[{"name":"Whirlwind","id":0,"variant":0}]}"#).unwrap();
        let shown: Vec<(u16, u16)> =
            collect(&data).figures.iter().map(|each| (each.figure.character.id, each.figure.character.variant)).collect();
        for game in GAMES {
            for offer in figures::offers(editions::completed(vec![listed.clone()], Some(game)), Some(game), Console::WiiU) {
                let number = (offer.character.id, offer.character.variant);
                assert_eq!(shown.iter().filter(|each| **each == number).count(), 1, "{} in {game:?}", offer.character.name);
            }
        }
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A player who had opened the menu only in Spyro's Adventure on the Wii
    /// saw no Giant but two in odd colours (issue 47).
    #[test]
    fn everyone_is_on_the_page_whichever_list_was_read() {
        let data = std::env::temp_dir().join(format!("omoio-collection-everyone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        let list = |file: &str, figures: &str| {
            std::fs::write(data.join(file), format!(r#"{{"version":"1","characters":[{figures}]}}"#)).unwrap();
        };
        let named = |id: u16| -> Vec<String> {
            let found = collect(&data).figures.into_iter().map(|each| each.figure);
            found.filter(|each| each.character.id == id && each.plain).map(|each| each.character.name).collect()
        };
        list("characters-wii.json", r#"{"name":"Whirlwind","id":0,"variant":0}"#);
        assert_eq!(named(0), ["Whirlwind"]);
        assert_eq!(named(112), ["Tree Rex"]);
        assert_eq!((named(2004), named(1004)), (vec!["Blast Zone (Top)".into()], vec!["Blast Zone (Bottom)".into()]));
        assert_eq!(named(3220), ["Jet Stream"]);
        let ids: BTreeSet<u16> = collect(&data).figures.iter().map(|each| each.figure.character.id).collect();
        for one in GAMES.into_iter().flat_map(roster::pool) {
            assert!(ids.contains(&one.id), "{}", one.name);
        }

        // One the list has keeps the list's name, under either number.
        list("characters-wii-giants.json", r#"{"name":"Eye-Brawl","id":114,"variant":4614}"#);
        assert_eq!(named(114), ["Eye-Brawl"]);
        // Nor is one listed under the toy's own number there twice.
        list("characters-ps3.json", r#"{"name":"Bop","id":502,"variant":12288}"#);
        assert_eq!(collect(&data).figures.iter().filter(|each| each.figure.character.id == 502 && each.figure.character.variant == 0).count(), 0);
        let _ = std::fs::remove_dir_all(&data);
    }

    /// Prints what the page gets from a copy of Omoio's data folder, which
    /// OMOIO_DATA names, for looking at the page in a browser.
    #[test]
    #[ignore = "needs a copy of Omoio's data folder"]
    fn a_real_collection() {
        let data = std::env::var("OMOIO_DATA").unwrap();
        println!("{}", serde_json::to_string(&collect(Path::new(&data))).unwrap());
    }
}
