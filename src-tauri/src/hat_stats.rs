//! What each hat looks like and adds to the Skylander wearing it.
//!
//! A figure's own file says which hat it wears and nothing of what the hat
//! does (core/figure_data.rs). The numbers come from the player's own copy of
//! a game, read by omoio-portraits beside the figures' pictures into
//! `hats.json`, with a picture of each hat in the folder `hats` (its README,
//! "Hats"). None of it is in Omoio: without them a
//! hat has its name alone. The names are core/hats.rs's, since Trap Team calls
//! a few of the older hats something else.

use crate::core::console::Console;
use crate::core::figures::{self, Game};
use crate::core::hats;
use crate::core::library::{self, Library};
use crate::figure_pictures::{png_names, READS_FINDS};
use crate::finds;
use crate::upgrades::{self, Source};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The file the reader writes, and the version of its format Omoio knows.
/// It goes up only when what reads the old one would get the new one wrong.
const FILE: &str = "hats.json";
const VERSION: u32 = 1;
/// The folder of their pictures beside it, `<number>.png` each.
const PICTURES: &str = "hats";

/// The games whose hats the reader knows (its README, "Hats").
const KNOWN: [(Console, Game); 8] = [
    (Console::Wii, Game::Spyro),
    (Console::Ps3, Game::Giants),
    (Console::Ps3, Game::SwapForce),
    (Console::WiiU, Game::SwapForce),
    (Console::Ps3, Game::TrapTeam),
    (Console::WiiU, Game::TrapTeam),
    (Console::WiiU, Game::SuperChargers),
    (Console::WiiU, Game::Imaginators),
];

/// Trap Team's 242 hats are 20 KB. What is far past anything a game holds
/// is a damaged file or not the reader's.
const MOST_BYTES: u64 = 1 << 20;
const MOST_HATS: usize = 1000;
/// The reader's own limit for a bonus, 100 in the game's script and two and a
/// half times that on the Skylander (its src/hats.rs).
const MOST_ADDED: u16 = 250;
const LONGEST_NAME: usize = 60;
const LONGEST_SENTENCE: usize = 500;

#[derive(Deserialize)]
struct Read {
    version: u32,
    hats: Vec<ReadHat>,
}

#[derive(Deserialize)]
struct ReadHat {
    id: u16,
    name: String,
    /// Left out where the game's numbers couldn't be read, which isn't the
    /// same as a hat that adds nothing.
    bonuses: Option<Vec<ReadBonus>>,
    /// The stats only the later games' hats add to. A hat with these alone
    /// has no `bonuses`.
    more: Option<Vec<ReadBonus>>,
    /// The game's own sentence on where it is found.
    #[serde(rename = "where")]
    place: Option<String>,
}

#[derive(Deserialize)]
struct ReadBonus {
    stat: Stat,
    amount: u16,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Stat {
    Critical,
    Armor,
    Speed,
    Elemental,
    Health,
    CriticalDamage,
}

/// What a hat adds to each stat, 0 where it adds nothing.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize)]
pub struct Bonuses {
    critical: u16,
    armor: u16,
    speed: u16,
    elemental: u16,
    health: u16,
    /// How much harder a critical hit is.
    critical_damage: u16,
}

#[derive(Debug, PartialEq)]
struct Hat {
    name: String,
    bonuses: Option<Bonuses>,
    place: Option<String>,
}

/// What a figure's hat does for it.
#[derive(Debug, PartialEq, Serialize)]
pub struct Does {
    bonuses: Bonuses,
    /// The game the numbers are from, when that isn't the one the figure was
    /// last used in: another game may give the same hat other bonuses.
    from: Option<Game>,
}

#[derive(Debug, PartialEq, Serialize)]
struct InGame {
    game: Game,
    bonuses: Bonuses,
}

/// Where a game says a hat is found, in the language it was read in.
#[derive(Debug, PartialEq, Serialize)]
struct Said {
    game: Game,
    text: String,
}

#[derive(Debug, PartialEq, Serialize)]
struct Listed {
    id: u16,
    name: String,
    /// From the newest game that has one.
    picture: Option<PathBuf>,
    /// The games read that have it, the newest first.
    games: Vec<Game>,
    /// What it does in each of those, where that was read.
    read: Vec<InGame>,
    /// Where it is found, by those that say so.
    #[serde(rename = "where")]
    places: Vec<Said>,
}

/// Every hat Omoio has read, for the Skylanders page.
#[derive(Debug, PartialEq, Serialize)]
pub struct Overview {
    hats: Vec<Listed>,
    /// The names of all Omoio knows, for one collected and not read.
    names: BTreeMap<u16, &'static str>,
    /// The games in the library to read hats from, newer than those read. The
    /// newest first, and the next in case that one can't be read. Then those an
    /// older reader left out pictures of (`upgrades::left_out`).
    read_from: Vec<Source>,
    /// The newest left out of those because its disc image is encrypted.
    locked: Option<&'static str>,
}

fn bonuses<'a>(read: impl Iterator<Item = &'a ReadBonus>) -> Option<Bonuses> {
    let mut found = Bonuses::default();
    for one in read {
        let stat = match one.stat {
            Stat::Critical => &mut found.critical,
            Stat::Armor => &mut found.armor,
            Stat::Speed => &mut found.speed,
            Stat::Elemental => &mut found.elemental,
            Stat::Health => &mut found.health,
            Stat::CriticalDamage => &mut found.critical_damage,
        };
        if *stat != 0 || !(1..=MOST_ADDED).contains(&one.amount) {
            return None;
        }
        *stat = one.amount;
    }
    Some(found)
}

/// The hats read from a game, by number. `None` when they haven't been, or
/// the file is damaged. One hat that makes no sense is left out.
fn read(folder: &Path) -> Option<BTreeMap<u16, Hat>> {
    let file = folder.join(FILE);
    if file.metadata().ok()?.len() > MOST_BYTES {
        return None;
    }
    let found: Read = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    if found.version != VERSION || found.hats.len() > MOST_HATS {
        return None;
    }
    let hat = |hat: ReadHat| {
        let own = hat.name.trim();
        let sound = !own.is_empty() && own.chars().count() <= LONGEST_NAME && !own.contains(char::is_control);
        let name = hats::name(hat.id).or(sound.then_some(own))?.to_string();
        let bonuses = match (&hat.bonuses, &hat.more) {
            (None, None) => None,
            (read, more) => Some(bonuses(read.iter().chain(more).flatten())?),
        };
        let place = hat.place.and_then(|place| finds::line(&place, LONGEST_SENTENCE));
        Some((hat.id, Hat { name, bonuses, place }))
    };
    Some(found.hats.into_iter().filter_map(hat).collect())
}

/// The hats a game's folder has a picture of. Only a file named by a hat's
/// number, as the reader writes it, is one.
fn pictured(folder: &Path) -> BTreeSet<u16> {
    let number = |name: String| name.parse::<u16>().ok().filter(|hat| *hat > 0 && hat.to_string() == name);
    png_names(&folder.join(PICTURES)).into_iter().filter_map(number).collect()
}

fn picture(folder: &Path, hat: u16) -> PathBuf {
    folder.join(PICTURES).join(format!("{hat}.png"))
}

/// Whether the reader knows this game's hats. SWAP Force's came with the
/// trinkets and treasures: noted as having none before that, it would never
/// be asked for them again.
fn known(game: &library::Game) -> Option<Game> {
    figures::game_from_title(&game.title).filter(|&which| KNOWN.contains(&(game.console, which)) && (READS_FINDS || which != Game::SwapForce))
}

/// Before the pictures read anew take the place of the ones from before:
/// what of the hats this read didn't get is kept.
pub fn keep(before: &Path, fresh: &Path) {
    if read(fresh).is_none() && read(before).is_some() {
        let _ = std::fs::copy(before.join(FILE), fresh.join(FILE));
    }
    finds::keep_pictures(before, fresh, PICTURES);
}

/// Notes that a game's pictures have been read and gave no hats, or none of
/// their pictures, so the page doesn't ask for them again. Only for a game
/// the reader knows the hats of.
pub fn note_none(game: &library::Game, folder: &Path) {
    if known(game).is_none() {
        return;
    }
    let file = folder.join(FILE);
    if !file.exists() {
        let _ = std::fs::write(file, format!(r#"{{"version":{VERSION},"hats":[]}}"#));
    }
    let _ = std::fs::create_dir_all(folder.join(PICTURES));
}

/// What was read of one game's hats.
struct OfGame {
    title_id: String,
    game: Game,
    folder: PathBuf,
    hats: BTreeMap<u16, Hat>,
    pictures: BTreeSet<u16>,
}

impl OfGame {
    fn bonuses(&self, hat: u16) -> Option<Bonuses> {
        self.hats.get(&hat)?.bonuses
    }
}

/// The hats of every game they have been read from, the newest game first.
/// A game that has left the library isn't among them, since only the library
/// says which game a folder of pictures is.
pub struct Hats(Vec<OfGame>);

impl Hats {
    pub fn load(data: &Path, library: &Library) -> Self {
        let mut all: Vec<_> = library
            .games()
            .iter()
            .filter(|game| library::is_plain_id(&game.title_id))
            .filter_map(|game| {
                let which = figures::game_from_title(&game.title)?;
                let folder = data.join("figure-pictures").join(&game.title_id);
                let (hats, pictures) = (read(&folder).unwrap_or_default(), pictured(&folder));
                let any = !hats.is_empty() || !pictures.is_empty();
                any.then(|| OfGame { title_id: game.title_id.clone(), game: which, folder, hats, pictures })
            })
            .collect();
        all.sort_by_key(|one| std::cmp::Reverse(one.game));
        Self(all)
    }

    /// The name a game gives a hat Omoio's own list leaves out.
    pub fn name(&self, hat: u16) -> Option<&str> {
        self.0.iter().find_map(|one| one.hats.get(&hat)).map(|hat| hat.name.as_str())
    }

    /// A hat's picture, from the newest game that has one.
    pub fn picture(&self, hat: u16) -> Option<PathBuf> {
        self.0.iter().find(|one| one.pictures.contains(&hat)).map(|one| picture(&one.folder, hat))
    }

    /// What a hat does for a figure last used in `last`, as that game has it,
    /// or else as the newest one that has the hat does.
    pub fn of(&self, hat: u16, last: Option<&str>) -> Option<Does> {
        let does = |one: &OfGame| one.bonuses(hat).map(|bonuses| (one.game, bonuses));
        let own = self.0.iter().filter(|one| last == Some(one.title_id.as_str())).find_map(does);
        let (game, bonuses) = own.or_else(|| self.0.iter().find_map(does))?;
        Some(Does { bonuses, from: own.is_none().then_some(game) })
    }

    fn listed(&self) -> Vec<Listed> {
        let ids: BTreeSet<u16> = self.0.iter().flat_map(|one| one.hats.keys().chain(&one.pictures).copied()).collect();
        let one = |id: u16| {
            let mut read: Vec<InGame> = Vec::new();
            let mut games: Vec<Game> = Vec::new();
            let mut places: Vec<Said> = Vec::new();
            // Two copies of one game, such as a PS3's and a Wii U's, are one.
            for one in &self.0 {
                if !games.contains(&one.game) && (one.hats.contains_key(&id) || one.pictures.contains(&id)) {
                    games.push(one.game);
                }
                if let Some(bonuses) = one.bonuses(id).filter(|_| !read.iter().any(|had| had.game == one.game)) {
                    read.push(InGame { game: one.game, bonuses });
                }
                if let Some(text) = one.hats.get(&id).and_then(|hat| hat.place.clone()).filter(|_| !places.iter().any(|had| had.game == one.game)) {
                    places.push(Said { game: one.game, text });
                }
            }
            // One with a picture and no name anywhere would be a number.
            let name = self.name(id).or(hats::name(id))?.to_string();
            Some(Listed { id, name, picture: self.picture(id), games, read, places })
        };
        ids.into_iter().filter_map(one).collect()
    }

    /// The newest game something of the hats has been read from.
    fn newest(&self, has: impl Fn(&OfGame) -> bool) -> Option<Game> {
        self.0.iter().find(|one| has(one)).map(|one| one.game)
    }
}

/// `can_read` is whether the reader Omoio fetches writes hats at all, and
/// `all_pictures` whether it has the pictures the ones before it left out.
pub fn overview(data: &Path, can_read: bool, all_pictures: bool) -> Overview {
    let library = Library::load(&data.join("library.json"));
    let hats = Hats::load(data, &library);
    // Worth reading as long as it is newer than what there is, be it of the
    // pictures or of the numbers: one game may have given only one of them.
    let had = hats.newest(|one| !one.pictures.is_empty()).min(hats.newest(|one| one.hats.values().any(|hat| hat.bonuses.is_some())));
    let wanted = |game: &library::Game| known(game).filter(|&which| had.is_none_or(|had| which > had));
    let has = |folder: &Path| read(folder).is_some() && folder.join(PICTURES).is_dir();
    let (mut read_from, locked) = if can_read { upgrades::sources(data, &library, None, wanted, has) } else { Default::default() };
    if all_pictures {
        // One another game has the picture of isn't missing.
        let lacks = |game: &library::Game| hats.0.iter().any(|one| one.title_id == game.title_id && one.hats.keys().any(|&hat| hats.picture(hat).is_none()));
        read_from.extend(upgrades::left_out(data, &library, lacks));
    }
    Overview { hats: hats.listed(), names: hats::all().collect(), read_from, locked: locked.first().copied() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Made-up hats with real numbers, and no game's bonuses.
    fn file(hats: &str) -> String {
        format!(r#"{{"version":1,"language":"en","hats":[{hats}]}}"#)
    }

    fn hat(id: u16, name: &str, bonuses: &[(&str, u32)]) -> String {
        let bonuses: Vec<String> = bonuses.iter().map(|(stat, amount)| format!(r#"{{"stat":"{stat}","amount":{amount}}}"#)).collect();
        format!(r#"{{"id":{id},"name":"{name}","bonuses":[{}]}}"#, bonuses.join(","))
    }

    struct Data(PathBuf);

    impl Data {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("omoio-hats-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            let game = |console: &str, id: &str, title: &str| {
                format!(r#"{{"console":"{console}","title_id":"{id}","title":"{title}","version":null,"update_version":null,"path":"x","size_bytes":1}}"#)
            };
            let games = [
                game("ps3", "BLES01689", "Skylanders Giants"),
                game("wiiu", "WUD1", "Skylanders - Trap Team"),
                game("ps3", "BLES02055", "Skylanders Trap Team"),
                game("ps3", "BLES01860", "Skylanders SWAP Force"),
            ];
            let data = Data(folder);
            data.write("library.json", &format!(r#"{{"games":[{}]}}"#, games.join(",")));
            data
        }

        fn write(&self, path: &str, text: &str) {
            let path = self.0.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        /// Drawings that aren't any game's.
        fn draw(&self, title_id: &str, names: &[&str]) {
            for name in names {
                self.write(&format!("figure-pictures/{title_id}/hats/{name}"), "");
            }
        }

        fn hats(&self) -> Hats {
            Hats::load(&self.0, &Library::load(&self.0.join("library.json")))
        }
    }

    impl Drop for Data {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_hat_does_what_the_game_last_played_says_or_names_the_one_it_is_from() {
        let data = Data::new("which");
        assert_eq!(data.hats().of(12, None), None, "nothing read");
        data.write("figure-pictures/BLES01689/hats.json", &file(&[hat(12, "A", &[("critical", 3), ("armor", 7)]), hat(92, "B", &[])].join(",")));
        data.write("figure-pictures/BLES02055/hats.json", &file(&hat(12, "Another", &[("speed", 9)])));
        let hats = data.hats();
        let giants = Bonuses { critical: 3, armor: 7, ..Bonuses::default() };
        let trap_team = Bonuses { speed: 9, ..Bonuses::default() };
        assert_eq!(hats.of(12, Some("BLES01689")), Some(Does { bonuses: giants, from: None }));
        assert_eq!(hats.of(12, Some("BLES02055")), Some(Does { bonuses: trap_team, from: None }));
        assert_eq!(hats.of(12, Some("BLES01860")), Some(Does { bonuses: trap_team, from: Some(Game::TrapTeam) }), "a game with none to give");
        assert_eq!(hats.of(12, None), Some(Does { bonuses: trap_team, from: Some(Game::TrapTeam) }));
        assert_eq!(hats.of(92, Some("BLES02055")), Some(Does { bonuses: Bonuses::default(), from: Some(Game::Giants) }), "not in the last one");
        assert_eq!(hats.of(5, None), None, "in none of them");

        let all = overview(&data.0, true, true).hats;
        assert_eq!(all.iter().map(|hat| (hat.id, hat.name.as_str())).collect::<Vec<_>>(), [(12, "Viking Helmet"), (92, "Knight Helm")], "by Omoio's own names");
        assert_eq!(all[0].read, [InGame { game: Game::TrapTeam, bonuses: trap_team }, InGame { game: Game::Giants, bonuses: giants }]);
    }

    #[test]
    fn two_copies_of_a_game_are_one_and_a_hat_without_a_name_here_has_the_games() {
        let data = Data::new("copies");
        for id in ["WUD1", "BLES02055"] {
            data.write(&format!("figure-pictures/{id}/hats.json"), &file(&hat(231, "Made up", &[("armor", 1)])));
        }
        let all = overview(&data.0, true, true).hats;
        assert_eq!((all.len(), all[0].name.as_str(), all[0].read.len()), (1, "Made up", 1));
        assert_eq!(data.hats().name(231), Some("Made up"));
    }

    #[test]
    fn a_hats_picture_is_the_newest_games_that_has_one() {
        let data = Data::new("pictures");
        data.draw("BLES01689", &["12.png", "92.png"]);
        let of = |hat| data.hats().picture(hat).map(|file| file.strip_prefix(data.0.join("figure-pictures")).unwrap().to_path_buf());
        let file = |game: &str, name: &str| Some(Path::new(game).join("hats").join(name));
        assert_eq!(of(12), file("BLES01689", "12.png"), "the only one there is");
        data.draw("BLES02055", &["12.png"]);
        assert_eq!(of(12), file("BLES02055", "12.png"), "Trap Team over Giants");
        assert_eq!(of(92), file("BLES01689", "92.png"), "one only the older game has");
        assert_eq!(of(5), None);

        // SWAP Force came between them.
        data.draw("BLES01860", &["12.png", "92.png"]);
        assert_eq!((of(12), of(92)), (file("BLES02055", "12.png"), file("BLES01860", "92.png")));

        let all = overview(&data.0, true, true).hats;
        assert_eq!(all.iter().map(|hat| (hat.id, hat.name.as_str(), hat.read.len())).collect::<Vec<_>>(), [(12, "Viking Helmet", 0), (92, "Knight Helm", 0)]);
        assert_eq!(all[0].games, [Game::TrapTeam, Game::SwapForce, Game::Giants]);
    }

    #[test]
    fn only_a_file_named_by_a_hats_number_is_a_picture() {
        let data = Data::new("numbers");
        data.draw("BLES02055", &["7.png", "007.png", "+8.png", "0.png", "70000.png", "12-0000.png", "9.txt", "x.png", "999.png"]);
        assert_eq!(pictured(&data.0.join("figure-pictures/BLES02055")).into_iter().collect::<Vec<_>>(), [7, 999]);
        assert_eq!(overview(&data.0, true, true).hats.len(), 1, "one with no name isn't listed");
    }

    #[test]
    fn a_game_without_the_numbers_gives_the_names_alone() {
        let data = Data::new("unnumbered");
        data.write("figure-pictures/BLES02055/hats.json", &file(r#"{"id":12,"name":"Another"},{"id":231,"name":"Made up"}"#));
        data.write("figure-pictures/BLES01689/hats.json", &file(&hat(12, "A", &[("critical", 3)])));
        let giants = Bonuses { critical: 3, ..Bonuses::default() };
        assert_eq!(data.hats().of(12, Some("BLES02055")), Some(Does { bonuses: giants, from: Some(Game::Giants) }));
        assert_eq!(data.hats().of(231, None), None, "not a hat that adds nothing");
        let all = overview(&data.0, true, true).hats;
        assert_eq!((all[0].games.len(), all[0].read.len()), (2, 1));
    }

    #[test]
    fn a_read_that_gives_less_loses_nothing_from_before() {
        let data = Data::new("keep");
        let (before, fresh) = (data.0.join("figure-pictures/BLES02055"), data.0.join("figure-pictures/BLES02055.new"));
        data.write("figure-pictures/BLES02055/hats.json", &file(&hat(1, "A", &[])));
        data.write("figure-pictures/BLES02055/hats/1.png", "old");
        data.write("figure-pictures/BLES02055/hats/2.png", "old");
        data.write("figure-pictures/BLES02055.new/16-0000.png", "new");
        keep(&before, &fresh);
        assert_eq!(read(&fresh).map(|hats| hats.len()), Some(1));
        assert_eq!(pictured(&fresh).len(), 2);

        // What was read this time wins.
        data.write("figure-pictures/BLES02055.new/hats.json", &file(&[hat(1, "A", &[]), hat(2, "B", &[])].join(",")));
        data.write("figure-pictures/BLES02055.new/hats/1.png", "new");
        keep(&before, &fresh);
        assert_eq!(read(&fresh).map(|hats| hats.len()), Some(2));
        assert_eq!(std::fs::read_to_string(fresh.join("hats/1.png")).unwrap(), "new");
        keep(&data.0.join("nothing"), &fresh);
        assert_eq!(pictured(&fresh).len(), 2, "nothing from before");
    }

    #[test]
    fn imaginators_comes_before_every_other_game() {
        let data = Data::new("imaginators");
        let game = |id: &str, title: &str| format!(r#"{{"console":"wiiu","title_id":"{id}","title":"{title}","version":null,"update_version":null,"path":"x","size_bytes":1}}"#);
        data.write("library.json", &format!(r#"{{"games":[{},{}]}}"#, game("WUD1", "Skylanders - Trap Team"), game("WUD2", "Skylanders Imaginators")));
        let from = || overview(&data.0, true, true).read_from.iter().map(|from| serde_json::to_value(from).unwrap()["title_id"].clone()).collect::<Vec<_>>();
        assert_eq!(from(), ["WUD2", "WUD1"]);
        for id in ["WUD1", "WUD2"] {
            data.write(&format!("figure-pictures/{id}/hats.json"), &file(&hat(12, "A", &[("armor", 1)])));
            data.draw(id, &["12.png"]);
            assert_eq!(from(), if id == "WUD1" { vec!["WUD2"] } else { vec![] }, "Trap Team's are taken over by it");
        }
        assert!(data.hats().picture(12).unwrap().to_string_lossy().contains("WUD2"));
    }

    #[test]
    fn a_game_with_an_encrypted_image_is_named() {
        let data = Data::new("locked");
        let mut image = vec![0; 0x1000];
        image[0xF70..0xF80].copy_from_slice(b"Encrypted 3K BLD");
        std::fs::write(data.0.join("Trap Team.iso"), image).unwrap();
        let path = serde_json::to_string(&data.0.join("Trap Team.iso")).unwrap();
        let game = |id: &str, title: &str, path: &str| format!(r#"{{"console":"ps3","title_id":"{id}","title":"{title}","version":null,"update_version":null,"path":{path},"size_bytes":1}}"#);
        let trap_team = game("BLES02055", "Skylanders Trap Team", &path);
        data.write("library.json", &format!(r#"{{"games":[{trap_team}]}}"#));
        let found = overview(&data.0, true, true);
        assert_eq!((found.read_from.len(), found.locked), (0, Some(Game::TrapTeam.name())));
        assert_eq!(overview(&data.0, false, true).locked, None, "with a reader that has none to give");
        data.write("library.json", &format!(r#"{{"games":[{trap_team},{}]}}"#, game("BLES01689", "Skylanders Giants", r#""x""#)));
        assert_eq!(overview(&data.0, true, true).read_from.len(), 1, "the one that can be read");
    }

    #[test]
    fn a_damaged_file_or_hat_is_left_out() {
        let data = Data::new("damaged");
        let count = |text: &str| {
            data.write("figure-pictures/BLES02055/hats.json", text);
            read(&data.0.join("figure-pictures/BLES02055")).map(|hats| hats.len())
        };
        let good = hat(1, "A", &[("armor", 250)]);
        assert_eq!(count(&file(&good)), Some(1));
        assert_eq!(count(&file("")), Some(0), "read, and there were none");
        for bad in ["{ cut off", "", "[]", &file(&good).replace(r#""version":1"#, r#""version":2"#), &file(&hat(1, "A", &[("luck", 5)])), &file(&hat(1, "A", &[("armor", 70000)]))] {
            assert_eq!(count(bad), None, "{bad}");
        }
        assert_eq!(count(&format!("{}{}", file(&good), " ".repeat(1 << 20))), None, "far too large");
        assert_eq!(count(&file(&vec![good.clone(); 1001].join(","))), None, "far too many");
        let long = "x".repeat(61);
        for bad in [hat(2, "B", &[("armor", 251)]), hat(2, "B", &[("armor", 0)]), hat(2, "B", &[("armor", 1), ("armor", 1)]), hat(231, &long, &[]), hat(231, " ", &[])] {
            assert_eq!(count(&file(&[good.clone(), bad.clone()].join(","))), Some(1), "{bad}");
        }
    }

    #[test]
    fn pictures_from_before_ask_to_be_read_again_once() {
        let data = Data::new("again");
        let from = |can_read| overview(&data.0, can_read, true).read_from.first().map(|from| serde_json::to_value(from).unwrap());
        let all = overview(&data.0, true, true).read_from.iter().map(|from| serde_json::to_value(from).unwrap()["title_id"].clone()).collect::<Vec<_>>();
        let every: &[&str] = if READS_FINDS { &["BLES02055", "WUD1", "BLES01860", "BLES01689"] } else { &["BLES02055", "WUD1", "BLES01689"] };
        assert_eq!(all, every, "the next one, should that not be read");
        assert_eq!(from(false), None, "with a reader that has none to give");
        assert_eq!(from(true).unwrap()["title_id"], "BLES02055", "the newest, and the PS3's needs no copy");
        assert_eq!(from(true).unwrap()["again"], false);
        data.write("figure-pictures/BLES02055/4-0000.png", "");
        data.write("figure-pictures/BLES02055/upgrades.json", r#"{"version":1,"characters":[]}"#);
        assert_eq!(from(true).unwrap()["again"], true, "its pictures and upgrades are there and its hats aren't");
        data.write("figure-pictures/BLES02055/hats.json", &file(&hat(1, "A", &[("armor", 1)])));
        assert_eq!(from(true).unwrap()["title_id"], "BLES02055", "its numbers are there and its hats' pictures aren't");
        std::fs::remove_file(data.0.join("figure-pictures/BLES02055/hats.json")).unwrap();

        data.write("figure-pictures/BLES01689/hats.json", &file(&hat(1, "A", &[])));
        data.draw("BLES01689", &["1.png"]);
        assert_eq!(from(true).unwrap()["title_id"], "BLES02055", "a newer game has more");
        data.write("figure-pictures/BLES02055/hats.json", &file(&hat(1, "A", &[])));
        data.draw("BLES02055", &["1.png"]);
        assert_eq!(from(true), None, "neither an older game nor another copy of the same");

        // Read again, and there were none: that game isn't asked for twice.
        data.write("figure-pictures/BLES01689/hats.json", "{ cut off");
        data.write("figure-pictures/BLES02055/hats.json", "{ cut off");
        let library = Library::load(&data.0.join("library.json"));
        for game in library.games() {
            let folder = data.0.join("figure-pictures").join(&game.title_id);
            let _ = std::fs::remove_file(folder.join(FILE));
            let _ = std::fs::remove_dir_all(folder.join(PICTURES));
            std::fs::create_dir_all(&folder).unwrap();
            note_none(game, &folder);
        }
        assert_eq!(from(true), None);
        assert_eq!(data.0.join("figure-pictures/BLES01860/hats.json").exists(), READS_FINDS, "the reader before that has none of its hats");
    }

    #[test]
    fn hats_an_older_reader_drew_no_picture_of_are_asked_for_until_every_one_has_one() {
        let data = Data::new("left-out");
        let asked = |all| overview(&data.0, true, all).read_from.iter().map(|from| serde_json::to_value(from).unwrap()).map(|from| (from["title_id"].clone(), from["missing"].clone())).collect::<Vec<_>>();
        let of = |hats: &[u16]| file(&hats.iter().map(|&id| hat(id, "A", &[("armor", 1)])).collect::<Vec<_>>().join(","));
        data.write("figure-pictures/WUD1/upgrades.json", r#"{"version":1,"characters":[]}"#);
        data.write("figure-pictures/WUD1/hats.json", &of(&[1, 2]));
        data.draw("WUD1", &["1.png"]);
        assert_eq!(asked(true), [("WUD1".into(), true.into())]);
        assert!(asked(false).is_empty(), "with a reader that leaves them out too");

        // Giants has the one that is missing.
        data.write("figure-pictures/BLES01689/hats.json", &of(&[2]));
        data.draw("BLES01689", &["2.png"]);
        assert!(asked(true).is_empty());
        std::fs::remove_file(data.0.join("figure-pictures/BLES01689/hats/2.png")).unwrap();
        assert_eq!(asked(true).len(), 1);
        data.write("figure-pictures/WUD1/upgrades.json", r#"{"version":1,"reader":"0.7.1","characters":[]}"#);
        assert!(asked(true).is_empty(), "the newer one found none either");
    }

    #[test]
    fn what_only_the_later_games_hats_add_to_counts_too() {
        let data = Data::new("more");
        let made = r#"{"id":12,"name":"A","more":[{"stat":"health","amount":20}]},{"id":13,"name":"B","bonuses":[{"stat":"armor","amount":4}],"more":[{"stat":"critical_damage","amount":10}]},{"id":14,"name":"C","more":[{"stat":"health","amount":1},{"stat":"health","amount":2}]}"#;
        data.write("figure-pictures/BLES01860/hats.json", &file(made));
        let of = |hat| data.hats().of(hat, None).map(|does| does.bonuses);
        assert_eq!(of(12), Some(Bonuses { health: 20, ..Bonuses::default() }));
        assert_eq!(of(13), Some(Bonuses { armor: 4, critical_damage: 10, ..Bonuses::default() }));
        assert_eq!(of(14), None, "the same stat twice");
    }

    #[test]
    fn a_game_says_where_its_hats_are_found() {
        let data = Data::new("where");
        data.write("figure-pictures/BLES01860/hats.json", &file(r#"{"id":12,"name":"A","where":"In a\nmade-up level."},{"id":13,"name":"B","where":" "}"#));
        data.write("figure-pictures/BLES02055/hats.json", &file(&hat(12, "A", &[])));
        let all = overview(&data.0, true, true).hats;
        assert_eq!(all[0].places, [Said { game: Game::SwapForce, text: "In a made-up level.".into() }]);
        assert!(all[1].places.is_empty());
        assert_eq!(serde_json::to_value(&all[0]).unwrap()["where"][0]["game"], "swapforce");
    }
}
