//! What a Skylander's upgrades are, by name and with their pictures, as the
//! game's own upgrade menu shows them, each bought or not.
//!
//! The figure's own file says which are bought and which path it took, and
//! nothing of what they are (core/figure_data.rs). Their names, texts,
//! prices and icons come from the player's own copy of a game, read by
//! omoio-portraits beside the figures' pictures into `upgrades.json` and the
//! folder `upgrades` (its README, "Upgrades"). Nothing of them is in Omoio:
//! without that file the page shows the upgrades by number.

use crate::core::console::Console;
use crate::core::figure_data::{self, Path as Way, Progress};
use crate::core::figures::{self, Game};
use crate::core::library::{self, Library};
use crate::core::playlog;
use crate::core::library::is_plain_id;
use crate::portal_menu;
use serde::{Deserialize, Serialize};
use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The file the reader writes, and the version of its format Omoio knows.
/// It goes up only when what reads the old one would get the new one wrong.
pub const FILE: &str = "upgrades.json";
const VERSION: u32 = 1;

/// The games whose upgrades the reader knows (its README, "Upgrades").
const KNOWN: [(Console, Game); 4] = [
    (Console::Wii, Game::Spyro),
    (Console::Ps3, Game::Giants),
    (Console::Ps3, Game::TrapTeam),
    (Console::WiiU, Game::TrapTeam),
];

/// Which game each figure file was last on the portal of, by the file's
/// name, in Omoio's data folder. The figure keeps the day and not the game.
const LAST_GAMES: &str = "figure-games.json";

/// How long after a game has ended its emulator may still write a figure.
const LATE: u64 = 30;

#[derive(Deserialize)]
struct Read {
    version: u32,
    /// The reader's version. Those up to v0.7.0 don't say.
    reader: Option<String>,
    characters: Vec<Character>,
}

#[derive(Deserialize)]
struct Character {
    id: u16,
    paths: Vec<Words>,
    upgrades: Vec<Known>,
}

/// A name and what it is about. A button in it is `{attack1}`, `{attack2}`,
/// `{attack3}` or `{jump}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Words {
    name: String,
    description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Basic,
    Path,
    SoulGem,
    WowPow,
}

#[derive(Deserialize)]
struct Known {
    kind: Kind,
    path: Option<u8>,
    year: Option<u16>,
    order: usize,
    #[serde(flatten)]
    words: Words,
    price: Option<u32>,
    icon: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Upgrade {
    kind: Kind,
    path: Option<Way>,
    /// Its place among its kind, on its own path, from 1.
    order: usize,
    #[serde(flatten)]
    words: Words,
    /// In gold.
    price: Option<u32>,
    icon: Option<PathBuf>,
    bought: bool,
}

/// A game in the library to read the names and icons from.
#[derive(Debug, PartialEq, Serialize)]
pub struct Source {
    title_id: String,
    title: &'static str,
    /// Its pictures were read before, by a reader that left out what is
    /// looked for.
    again: bool,
    /// Some of what is looked for is there, and only the rest is missing.
    missing: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct SkylanderUpgrades {
    /// The left path and the right.
    paths: Vec<Words>,
    /// Empty when no game Omoio has read knows them, and the page numbers
    /// them as the figure's file does.
    upgrades: Vec<Upgrade>,
    /// While there are none, or an older reader left out some of their icons.
    read_from: Option<Source>,
}

fn way(path: u8) -> Option<Way> {
    match path {
        1 => Some(Way::Left),
        2 => Some(Way::Right),
        _ => None,
    }
}

/// An icon's file, when its path is one the reader writes: a file of its own
/// folder, named by numbers. Anything else in the file is no picture.
fn icon(folder: &Path, named: &str) -> Option<PathBuf> {
    let name = named.strip_prefix("upgrades/")?;
    let plain = name.strip_suffix(".png")?.chars().all(|c| c.is_ascii_digit() || c == '-');
    plain.then(|| folder.join("upgrades").join(name))
}

/// The Wow Pow a figure of this variant has, of those its character has had
/// over the years. Each is for the figures of one year's new poses. One
/// bought on any other figure is still named when there is no doubt which.
fn wow_pow(known: &[Known], variant: u16, bought: bool) -> Option<usize> {
    let year = figures::new_pose_year(variant);
    let mut all = known.iter().enumerate().filter(|(_, one)| one.kind == Kind::WowPow);
    let own = all.clone().find(|(_, one)| year.is_some() && one.year == year);
    own.or_else(|| all.next().filter(|_| bought && all.next().is_none())).map(|(at, _)| at)
}

/// The character's upgrades as this figure has them.
fn combined(folder: &Path, character: Character, variant: u16, progress: &Progress) -> SkylanderUpgrades {
    let bought = progress.upgrades.as_ref();
    let has = |all: Option<&Vec<bool>>, order: usize| {
        order.checked_sub(1).and_then(|at| all?.get(at).copied()).unwrap_or(false)
    };
    let pow = wow_pow(&character.upgrades, variant, bought.is_some_and(|bought| bought.wow_pow));
    let upgrades = character.upgrades.into_iter().enumerate().filter_map(|(at, one)| {
        let path = one.path.and_then(way);
        let bought = match one.kind {
            Kind::Basic => has(bought.map(|bought| &bought.basic), one.order),
            Kind::Path if progress.path.is_none() => false,
            Kind::Path if path == progress.path => has(bought.map(|bought| &bought.path), one.order),
            Kind::Path => has(bought.map(|bought| &bought.other_path), one.order),
            Kind::SoulGem => bought.is_some_and(|bought| bought.soul_gem),
            Kind::WowPow if pow != Some(at) => return None,
            Kind::WowPow => bought.is_some_and(|bought| bought.wow_pow),
        };
        Some(Upgrade {
            kind: one.kind,
            path,
            order: one.order,
            words: one.words,
            price: one.price,
            icon: one.icon.and_then(|named| icon(folder, &named)),
            bought,
        })
    });
    SkylanderUpgrades { paths: character.paths, upgrades: upgrades.collect(), read_from: None }
}

fn read(folder: &Path) -> Option<Read> {
    let found: Read = serde_json::from_slice(&std::fs::read(folder.join(FILE)).ok()?).ok()?;
    (found.version == VERSION).then_some(found)
}

/// Whether one of a character's icons is missing. Trap Team itself has none
/// for a few Wow Pows.
fn lacks_icons(character: &Character) -> bool {
    character.upgrades.iter().any(|one| one.kind != Kind::WowPow && one.icon.is_none())
}

/// Whether the reader knows this game's upgrades.
fn known(game: &library::Game) -> Option<Game> {
    figures::game_from_title(&game.title).filter(|&which| KNOWN.contains(&(game.console, which)))
}

/// Notes that a game's pictures have been read and gave no upgrades, so the
/// page doesn't ask for them again. Only for a game the reader knows the
/// upgrades of: another's may come with a later reader. `all_icons` is whether
/// this one leaves out nothing it could have, as its own file would say.
pub fn note_none(game: &library::Game, folder: &Path, all_icons: bool) {
    let file = folder.join(FILE);
    if known(game).is_some() && !file.exists() {
        let reader = if all_icons { r#""reader":"","# } else { "" };
        let _ = std::fs::write(file, format!(r#"{{"version":{VERSION},{reader}"characters":[]}}"#));
    }
}

fn last_games(data: &Path) -> BTreeMap<String, String> {
    std::fs::read(data.join(LAST_GAMES)).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default()
}

/// Remembers the game a figure file went on the portal of.
pub fn used_in(data: &Path, file: &str, title_id: &str) {
    let mut games = last_games(data);
    if games.insert(file.to_string(), title_id.to_string()).as_deref() != Some(title_id) {
        if let Ok(text) = serde_json::to_string(&games) {
            let _ = std::fs::write(data.join(LAST_GAMES), text);
        }
    }
}

/// A figure's file has another name, `to`, or with `None` is gone.
pub fn renamed(data: &Path, from: &str, to: Option<&str>) {
    let mut games = last_games(data);
    let Some(game) = games.remove(from) else { return };
    if let Some(to) = to {
        games.insert(to.to_string(), game);
    }
    if let Ok(text) = serde_json::to_string(&games) {
        let _ = std::fs::write(data.join(LAST_GAMES), text);
    }
}

/// Which game each figure was last used in, read once for as many figures as
/// are asked about.
pub(crate) struct LastUsed<'a> {
    data: &'a Path,
    games: BTreeMap<String, String>,
    /// Only read for a figure `games` hasn't got.
    sessions: OnceCell<Vec<playlog::Session>>,
}

impl<'a> LastUsed<'a> {
    pub(crate) fn load(data: &'a Path) -> Self {
        Self { data, games: last_games(data), sessions: OnceCell::new() }
    }

    fn sessions(&self) -> &[playlog::Session] {
        let read = || serde_json::from_slice(&std::fs::read(self.data.join("logs").join("sessions.json")).ok()?).ok();
        self.sessions.get_or_init(|| read().unwrap_or_default())
    }

    /// The game a figure was last used in. For one used before Omoio
    /// remembered that, it is the game that ran when its file was last
    /// written, while that session is still kept.
    pub(crate) fn game(&self, figure: &Path) -> Option<&str> {
        if let Some(title_id) = self.games.get(&*figure.file_name()?.to_string_lossy()) {
            return Some(title_id);
        }
        let written = figure.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
        // A session is stamped as it ends (session.rs, `keep_session_log`).
        let ran = |session: &&playlog::Session| {
            session.started.parse::<u64>().is_ok_and(|ended| (ended.saturating_sub(session.seconds)..=ended + LATE).contains(&written))
        };
        self.sessions().iter().find(ran).map(|session| session.title_id.as_str())
    }
}

/// The games in the library to read what is missing from: those `wanted`
/// takes, and says which they are, whose folder of pictures hasn't got it yet,
/// as `has` tells. The one last played first, then the newest. Beside them
/// those left out as their disc image is encrypted, in the same order.
pub(crate) fn sources(data: &Path, library: &Library, last: Option<&str>, wanted: impl Fn(&library::Game) -> Option<Game>, has: impl Fn(&Path) -> bool) -> (Vec<Source>, Vec<&'static str>) {
    let source = |game: &library::Game| {
        let which = wanted(game)?;
        let folder = is_plain_id(&game.title_id).then(|| data.join("figure-pictures").join(&game.title_id))?;
        if has(&folder) {
            return None;
        }
        // A PS3 disc image that needs its key gives no pictures either. Looked
        // at last, since its drive may have to wake first.
        let locked = game.console == Console::Ps3
            && crate::import::is_image(&game.path)
            && crate::backends::rpcs3::image_encrypted(&game.path);
        let own = Source { title_id: game.title_id.clone(), title: which.name(), again: folder.is_dir(), missing: false };
        // Of two of the same game, the one that needs no copy first.
        Some(((last == Some(&*game.title_id), which, game.console == Console::Ps3), locked, own))
    };
    let mut found: Vec<_> = library.games().iter().filter_map(source).collect();
    found.sort_by_key(|(rank, ..)| std::cmp::Reverse(*rank));
    let (locked, open): (Vec<_>, Vec<_>) = found.into_iter().partition(|(_, locked, _)| *locked);
    (open.into_iter().map(|(.., own)| own).collect(), locked.into_iter().map(|(.., own)| own.title).collect())
}

/// `sources` for games read before that gave only some of what is looked for.
fn the_rest(data: &Path, library: &Library, wanted: impl Fn(&library::Game) -> Option<Game>) -> Vec<Source> {
    let (found, _) = sources(data, library, None, wanted, |_| false);
    found.into_iter().map(|from| Source { missing: true, ..from }).collect()
}

/// The games an older reader left out pictures of that the one Omoio fetches
/// now has, as long as the page is without some of them (`lacks`): Trap Team
/// on the Wii U, of which the readers up to v0.7.0 drew 35 of the 242 hats, 2
/// of the 33 trinkets and no treasure. Its upgrades' file says which reader it
/// was, so each is asked for once. Any other game gives what it gave before.
pub(crate) fn left_out(data: &Path, library: &Library, lacks: impl Fn(&library::Game) -> bool) -> Vec<Source> {
    let older = |game: &library::Game| {
        let folder = data.join("figure-pictures").join(&game.title_id);
        is_plain_id(&game.title_id) && read(&folder).is_some_and(|read| read.reader.is_none())
    };
    the_rest(data, library, |game| known(game).filter(|&which| (game.console, which) == (Console::WiiU, Game::TrapTeam) && older(game) && lacks(game)))
}

/// The upgrades of a saved Skylander, by its file. Two can have one name, as
/// Spyro.sky and Spyro.bin. `None` for a figure that has none to
/// show: not a Skylander's, or one no game has written to.
/// `can_read` is whether the reader Omoio fetches writes upgrades at all, and
/// `all_icons` whether it has the icons the ones before it left out.
pub fn of(data: &Path, figure: &Path, can_read: bool, all_icons: bool) -> Option<SkylanderUpgrades> {
    // Looked for among the files rather than made into a path.
    let figure = std::fs::read_dir(data.join("figures"))
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| portal_menu::is_figure(path) && path.file_name() == figure.file_name())?;
    let bytes = portal_menu::as_it_was(&figure)?;
    let progress = figure_data::progress(&bytes).filter(|progress| progress.upgrades.is_some())?;
    let (id, variant) = (figure_data::id(&bytes), figure_data::variant(&bytes));

    let library = Library::load(&data.join("library.json"));
    let used = LastUsed::load(data);
    let last = used.game(&figure);
    let pictures = data.join("figure-pictures");
    // The game it was last used in first, then the newest.
    let mut folders: Vec<(bool, Option<Game>, PathBuf)> = std::fs::read_dir(&pictures)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| {
            let title_id = entry.file_name();
            let game = library.games().iter().find(|game| *game.title_id == *title_id);
            (last.is_some_and(|last| *last == *title_id), game.and_then(|game| figures::game_from_title(&game.title)), entry.path())
        })
        .collect();
    folders.sort_by(|a, b| b.cmp(a));
    for (_, _, folder) in &folders {
        let Some(Read { reader, characters, .. }) = read(folder) else { continue };
        let Some(character) = characters.into_iter().find(|character| character.id == id) else { continue };
        let left_out = all_icons && reader.is_none() && lacks_icons(&character);
        let mut found = combined(folder, character, variant, &progress);
        if left_out {
            let same = |game: &library::Game| known(game).filter(|_| folder.file_name().is_some_and(|name| *game.title_id == *name));
            found.read_from = the_rest(data, &library, same).into_iter().next();
        }
        return Some(found);
    }

    let read_from = can_read
        .then(|| sources(data, &library, last.as_deref(), |game| known(game).filter(|&which| figures::reads(which, id, variant)), |folder| read(folder).is_some()))
        .and_then(|(found, _)| found.into_iter().next());
    Some(SkylanderUpgrades { paths: Vec::new(), upgrades: Vec::new(), read_from })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::figure_data::tests::{encrypted, made, write};
    use crate::core::figure_data::Upgrades;

    /// A made-up character: number 9 has four basic upgrades, two paths of
    /// three, a Soul Gem and two years' Wow Pows. No game's words are here.
    fn character(id: u16) -> String {
        let one = |kind: &str, more: &str, order: usize| {
            format!(r#"{{"kind":"{kind}"{more},"order":{order},"name":"{kind} {order}","description":"Press {{attack1}}","price":{order}00,"icon":"upgrades/{id}-{order}.png"}}"#)
        };
        let mut all: Vec<String> = (1..=4).map(|order| one("basic", "", order)).collect();
        for path in 1..=2 {
            all.extend((1..=3).map(|order| one("path", &format!(r#","path":{path}"#), order)));
        }
        all.push(one("soul_gem", "", 1));
        all.push(one("wow_pow", r#","year":2012"#, 1));
        // The reader leaves out a price or an icon the game doesn't have.
        all.push(r#"{"kind":"wow_pow","year":2013,"order":1,"name":"later","description":""}"#.to_string());
        format!(
            r#"{{"id":{id},"language":"en","paths":[{{"name":"One way","description":"a"}},{{"name":"Another","description":"b"}}],"upgrades":[{}]}}"#,
            all.join(",")
        )
    }

    fn file(characters: &[String]) -> String {
        format!(r#"{{"version":1,"characters":[{}]}}"#, characters.join(","))
    }

    fn sample() -> Character {
        serde_json::from_str(&character(9)).unwrap()
    }

    fn progress(path: Option<Way>, other_path: Vec<bool>, wow_pow: bool) -> Progress {
        let upgrades = Upgrades { basic: vec![true, true, false, true], path: vec![true, false, false], soul_gem: true, other_path, wow_pow };
        Progress { path, upgrades: Some(upgrades), ..Progress::default() }
    }

    fn bought(found: &SkylanderUpgrades, kind: Kind, path: Option<Way>) -> Vec<bool> {
        found.upgrades.iter().filter(|one| one.kind == kind && one.path == path).map(|one| one.bought).collect()
    }

    #[test]
    fn each_upgrade_is_bought_as_the_figure_says() {
        let found = combined(Path::new("pictures"), sample(), 0, &progress(Some(Way::Right), vec![], false));
        assert_eq!(bought(&found, Kind::Basic, None), [true, true, false, true]);
        assert_eq!(bought(&found, Kind::Path, Some(Way::Left)), [false, false, false]);
        assert_eq!(bought(&found, Kind::Path, Some(Way::Right)), [true, false, false]);
        assert_eq!(bought(&found, Kind::SoulGem, None), [true]);
        assert_eq!(bought(&found, Kind::WowPow, None), [false; 0], "a first series figure has none");
        assert_eq!(found.paths.iter().map(|path| path.name.as_str()).collect::<Vec<_>>(), ["One way", "Another"]);
        assert_eq!(found.upgrades[0].icon.as_deref(), Some(Path::new("pictures").join("upgrades").join("9-1.png").as_path()));

        let none = combined(Path::new(""), sample(), 0, &progress(None, vec![], false));
        assert_eq!(bought(&none, Kind::Path, Some(Way::Left)), [false, false, false], "no way chosen yet");
        let both = combined(Path::new(""), sample(), 0, &progress(Some(Way::Right), vec![true, true, false], false));
        assert_eq!(bought(&both, Kind::Path, Some(Way::Left)), [true, true, false], "kept since SuperChargers");
    }

    #[test]
    fn a_figure_has_the_wow_pow_of_its_own_new_pose() {
        let pow = |variant, has| {
            let found = combined(Path::new(""), sample(), variant, &progress(None, vec![], has));
            found.upgrades.into_iter().find(|one| one.kind == Kind::WowPow).map(|one| (one.words.name, one.bought))
        };
        assert_eq!(pow(0x1801, false), Some(("wow_pow 1".to_string(), false)));
        assert_eq!(pow(0x2805, true), Some(("later".to_string(), true)));
        assert_eq!(pow(0x3805, false), None, "this one had none that year");
        assert_eq!(pow(0x1206, false), None, "a LightCore isn't a new pose");
        assert_eq!(pow(0x2810, false), None, "one of Eon's Elites has its character's first pose");
        assert_eq!(pow(0x1206, true), None, "bought, and either could be it");
        let known = &sample().upgrades[..12];
        assert_eq!(wow_pow(known, 0x1206, true), Some(11), "the only one it can be");
        assert_eq!(wow_pow(known, 0x1206, false), None);
    }

    #[test]
    fn an_icon_is_only_a_file_the_reader_names() {
        let folder = Path::new("pictures");
        assert_eq!(icon(folder, "upgrades/9999-12.png"), Some(folder.join("upgrades").join("9999-12.png")));
        for other in ["upgrades/../../settings.png", "9999-1.png", "upgrades/9-1.exe", "C:/secret/1.png", "upgrades/a.png", ""] {
            assert_eq!(icon(folder, other), None, "{other}");
        }
    }

    struct Data(PathBuf);

    impl Data {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("omoio-upgrades-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            let game = |console: &str, id: &str, title: &str| {
                format!(r#"{{"console":"{console}","title_id":"{id}","title":"{title}","version":null,"update_version":null,"path":"x","size_bytes":1}}"#)
            };
            let games = [
                game("ps3", "BLES01689", "Skylanders Giants"),
                game("ps3", "BLES02055", "Skylanders Trap Team"),
                game("ps3", "BLES01860", "Skylanders SWAP Force"),
                game("wiiu", "WUD1", "Skylanders - Trap Team"),
            ];
            let data = Data(folder);
            data.write("library.json", format!(r#"{{"games":[{}]}}"#, games.join(",")).as_bytes());
            // Bash, with his first upgrade, his right path and its first.
            let mut plain = made(4, 0x1801);
            let mut area = [0u8; 336];
            area[0x10] = 0b0100_0111;
            write(&mut plain, 8, 1, area);
            data.write("figures/My Bash.sky", &encrypted(&plain));
            data.write("figures/New Bash.sky", &made(4, 0));
            data
        }

        fn write(&self, path: &str, bytes: &[u8]) {
            let path = self.0.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }

        fn of(&self, name: &str) -> Option<SkylanderUpgrades> {
            of(&self.0, Path::new(&format!("{name}.sky")), true, true)
        }

        fn from(&self) -> Option<String> {
            let found = self.of("My Bash").unwrap();
            let icon = found.upgrades.first()?.icon.clone()?;
            Some(icon.parent()?.parent()?.file_name()?.to_string_lossy().into_owned())
        }
    }

    impl Drop for Data {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn names_come_from_the_game_last_played_with_it_then_the_newest() {
        let data = Data::new("which");
        for id in ["BLES01689", "BLES02055"] {
            data.write(&format!("figure-pictures/{id}/upgrades.json"), file(&[character(4)]).as_bytes());
        }
        assert_eq!(data.from().as_deref(), Some("BLES02055"), "the newest");
        used_in(&data.0, "My Bash.sky", "BLES01689");
        assert_eq!(data.from().as_deref(), Some("BLES01689"), "the one it was played in");
        used_in(&data.0, "My Bash.sky", "BLES01860");
        assert_eq!(data.from().as_deref(), Some("BLES02055"), "played in one with none to give");

        let found = data.of("My Bash").unwrap();
        assert_eq!(bought(&found, Kind::Basic, None), [true, false, false, false]);
        assert_eq!(bought(&found, Kind::Path, Some(Way::Right)), [true, false, false]);
        assert_eq!(bought(&found, Kind::WowPow, None), [false], "a figure of Giants' year");
        assert_eq!(found.read_from, None);
        assert!(data.of("New Bash").is_none(), "no game has written to it");
        assert!(data.of("..\\library").is_none(), "not one of the figures");

        // A second one of that name, and nothing bought.
        let mut other = made(4, 0x1801);
        write(&mut other, 8, 1, [0u8; 336]);
        data.write("figures/My Bash.bin", &encrypted(&other));
        assert!(bought(&data.of("My Bash").unwrap(), Kind::Basic, None)[0]);
        assert_eq!(bought(&of(&data.0, Path::new("My Bash.bin"), true, true).unwrap(), Kind::Basic, None), [false; 4]);
    }

    #[test]
    fn a_figure_from_before_goes_by_the_session_that_wrote_it() {
        let data = Data::new("session");
        let written = data.0.join("figures/My Bash.sky").metadata().unwrap().modified().unwrap();
        let written = written.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let session = |id: &str, ended: u64| {
            format!(r#"{{"title_id":"{id}","title":"","started":"{ended}","seconds":60,"ending":"closed","machine":{{}},"problems":[],"log_file":""}}"#)
        };
        let kept = [session("BLES02055", written + 500), session("BLES01689", written + 5), session("WUD1", written - 100)];
        data.write("logs/sessions.json", format!("[{}]", kept.join(",")).as_bytes());
        assert_eq!(LastUsed::load(&data.0).game(&data.0.join("figures/My Bash.sky")), Some("BLES01689"));
    }

    #[test]
    fn pictures_from_before_ask_to_be_read_again_once() {
        let data = Data::new("again");
        let source = |id: &str, game: Game, again| Some(Source { title_id: id.to_string(), title: game.name(), again, missing: false });
        let found = data.of("My Bash").unwrap();
        assert!(found.upgrades.is_empty() && found.paths.is_empty());
        assert_eq!(found.read_from, source("BLES02055", Game::TrapTeam, false), "the newest, and the PS3's needs no copy");
        assert_eq!(of(&data.0, Path::new("My Bash.sky"), false, true).unwrap().read_from, None, "with a reader that has none to give");

        data.write("figure-pictures/BLES01689/4-0000.png", b"");
        used_in(&data.0, "My Bash.sky", "BLES01689");
        assert_eq!(data.of("My Bash").unwrap().read_from, source("BLES01689", Game::Giants, true));

        // Read again, and there were none: that game isn't asked for twice.
        let library = Library::load(&data.0.join("library.json"));
        for game in library.games() {
            let folder = data.0.join("figure-pictures").join(&game.title_id);
            std::fs::create_dir_all(&folder).unwrap();
            note_none(game, &folder, false);
        }
        assert_eq!(data.of("My Bash").unwrap().read_from, None);
        assert!(!data.0.join("figure-pictures/BLES01860/upgrades.json").exists(), "a later reader may know its upgrades");
    }

    #[test]
    fn icons_an_older_reader_left_out_are_asked_for_again() {
        let data = Data::new("icons");
        let without = character(4).replace(r#","icon":"upgrades/4-2.png""#, "");
        let put = |text: String| data.write("figure-pictures/WUD1/upgrades.json", text.as_bytes());

        put(file(&[without.clone()]));
        let found = data.of("My Bash").unwrap();
        assert_eq!((found.upgrades[1].words.name.as_str(), &found.upgrades[1].icon), ("basic 2", &None), "its name is shown all the same");
        let same = Source { title_id: "WUD1".to_string(), title: Game::TrapTeam.name(), again: true, missing: true };
        assert_eq!(found.read_from, Some(same), "the game it was read from");
        assert_eq!(of(&data.0, Path::new("My Bash.sky"), true, false).unwrap().read_from, None, "with a reader that leaves them out too");

        put(file(&[without]).replace(r#""version":1"#, r#""version":1,"reader":"0.8.0""#));
        assert_eq!(data.of("My Bash").unwrap().read_from, None, "a newer reader found none either");
        put(file(&[character(4)]));
        assert_eq!(data.of("My Bash").unwrap().read_from, None, "only a Wow Pow has none, as in the game");
    }

    #[test]
    fn only_trap_team_on_the_wii_u_has_more_to_give_and_it_is_asked_once() {
        let data = Data::new("left-out");
        let library = Library::load(&data.0.join("library.json"));
        let asked = |lacks| left_out(&data.0, &library, |_| lacks).into_iter().map(|from| (from.title_id, from.again, from.missing)).collect::<Vec<_>>();
        assert!(asked(true).is_empty(), "never read, which is asked for as before");
        for game in library.games() {
            let folder = data.0.join("figure-pictures").join(&game.title_id);
            std::fs::create_dir_all(&folder).unwrap();
            note_none(game, &folder, false);
        }
        assert_eq!(asked(true), [("WUD1".to_string(), true, true)]);
        assert!(asked(false).is_empty(), "every picture is there");

        data.write("figure-pictures/WUD1/upgrades.json", file(&[character(4)]).replace(r#""version":1"#, r#""version":1,"reader":"0.7.1""#).as_bytes());
        assert!(asked(true).is_empty(), "read by the one that has them");
        let folder = data.0.join("figure-pictures/WUD1");
        std::fs::remove_file(folder.join(FILE)).unwrap();
        note_none(library.games().iter().find(|game| game.title_id == "WUD1").unwrap(), &folder, true);
        assert!(asked(true).is_empty(), "and that gave no upgrades");
    }

    #[test]
    fn a_format_omoio_doesnt_know_is_no_file() {
        let data = Data::new("format");
        data.write("figure-pictures/BLES02055/upgrades.json", file(&[character(4)]).replace(r#""version":1"#, r#""version":2"#).as_bytes());
        assert!(data.of("My Bash").unwrap().upgrades.is_empty());
        data.write("figure-pictures/BLES02055/upgrades.json", b"{ cut off");
        assert!(data.of("My Bash").unwrap().upgrades.is_empty());
    }

    /// Prints every saved Skylander's upgrades from a copy of Omoio's data
    /// folder, which OMOIO_DATA names, for looking at the page in a browser.
    #[test]
    #[ignore = "needs a copy of Omoio's data folder"]
    fn real_upgrades() {
        let data = PathBuf::from(std::env::var("OMOIO_DATA").unwrap());
        let names = std::fs::read_dir(data.join("figures")).unwrap().flatten();
        let all: BTreeMap<String, SkylanderUpgrades> =
            names.filter_map(|entry| Some((entry.file_name().to_string_lossy().into_owned(), of(&data, &entry.path(), true, true)?))).collect();
        println!("\nREAL {}", serde_json::to_string(&all).unwrap());
    }
}
