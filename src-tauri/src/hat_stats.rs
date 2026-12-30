//! What each hat adds to the Skylander wearing it.
//!
//! A figure's own file says which hat it wears and nothing of what the hat
//! does (core/figure_data.rs). The numbers come from the player's own copy of
//! a game, read by omoio-portraits beside the figures' pictures into
//! `hats.json` (its README, "Hats"). None of them is in Omoio: without that
//! file a hat has its name alone. The names are core/hats.rs's, since Trap
//! Team calls a few of the older hats something else.

use crate::core::figures::{self, Game};
use crate::core::hats;
use crate::core::library::{self, Library};
use crate::upgrades::{self, Source};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The file the reader writes, and the version of its format Omoio knows.
/// It goes up only when what reads the old one would get the new one wrong.
const FILE: &str = "hats.json";
const VERSION: u32 = 1;

/// Trap Team's 242 hats are 20 KB. What is far past anything a game holds
/// is a damaged file or not the reader's.
const MOST_BYTES: u64 = 1 << 20;
const MOST_HATS: usize = 1000;
/// The reader's own limit for a bonus, 100 in the game's script and two and a
/// half times that on the Skylander (its src/hats.rs).
const MOST_ADDED: u16 = 250;
const LONGEST_NAME: usize = 60;

#[derive(Deserialize)]
struct Read {
    version: u32,
    hats: Vec<ReadHat>,
}

#[derive(Deserialize)]
struct ReadHat {
    id: u16,
    name: String,
    bonuses: Vec<ReadBonus>,
}

#[derive(Deserialize)]
struct ReadBonus {
    stat: Stat,
    amount: u16,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Stat {
    Critical,
    Armor,
    Speed,
    Elemental,
}

/// What a hat adds to each stat, 0 where it adds nothing.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize)]
pub struct Bonuses {
    critical: u16,
    armor: u16,
    speed: u16,
    elemental: u16,
}

#[derive(Debug, PartialEq)]
struct Hat {
    name: String,
    bonuses: Bonuses,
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

#[derive(Debug, PartialEq, Serialize)]
struct Listed {
    id: u16,
    name: String,
    /// What it does in each game that has it, the newest first.
    read: Vec<InGame>,
}

/// Every hat Omoio has read, for the Skylanders page.
#[derive(Debug, PartialEq, Serialize)]
pub struct Overview {
    hats: Vec<Listed>,
    /// A game in the library to read hats from, newer than those read.
    read_from: Option<Source>,
}

fn bonuses(read: &[ReadBonus]) -> Option<Bonuses> {
    let mut found = Bonuses::default();
    for one in read {
        let stat = match one.stat {
            Stat::Critical => &mut found.critical,
            Stat::Armor => &mut found.armor,
            Stat::Speed => &mut found.speed,
            Stat::Elemental => &mut found.elemental,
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
        Some((hat.id, Hat { name, bonuses: bonuses(&hat.bonuses)? }))
    };
    Some(found.hats.into_iter().filter_map(hat).collect())
}

/// Notes that a game's pictures have been read and gave no hats, so the page
/// doesn't ask for them again. Only for a game the reader knows the hats of.
pub fn note_none(game: &library::Game, folder: &Path) {
    let file = folder.join(FILE);
    if upgrades::known(game).is_some() && !file.exists() {
        let _ = std::fs::write(file, format!(r#"{{"version":{VERSION},"hats":[]}}"#));
    }
}

/// The hats of every game they have been read from, the newest game first.
/// A game that has left the library isn't among them, since only the library
/// says which game a folder of pictures is.
pub struct Hats(Vec<(String, Game, BTreeMap<u16, Hat>)>);

impl Hats {
    pub fn load(data: &Path, library: &Library) -> Self {
        let pictures = data.join("figure-pictures");
        let mut all: Vec<_> = library
            .games()
            .iter()
            .filter(|game| library::is_plain_id(&game.title_id))
            .filter_map(|game| {
                let which = figures::game_from_title(&game.title)?;
                let hats = read(&pictures.join(&game.title_id)).filter(|hats| !hats.is_empty())?;
                Some((game.title_id.clone(), which, hats))
            })
            .collect();
        all.sort_by(|(_, a, _), (_, b, _)| b.cmp(a));
        Self(all)
    }

    /// The name a game gives a hat Omoio's own list leaves out.
    pub fn name(&self, hat: u16) -> Option<&str> {
        self.0.iter().find_map(|(_, _, hats)| hats.get(&hat)).map(|hat| hat.name.as_str())
    }

    /// What a hat does for a figure last used in `last`, as that game has it,
    /// or else as the newest one that has the hat does.
    pub fn of(&self, hat: u16, last: Option<&str>) -> Option<Does> {
        let own = self.0.iter().find(|(id, _, hats)| last == Some(id.as_str()) && hats.contains_key(&hat));
        let (_, game, hats) = own.or_else(|| self.0.iter().find(|(_, _, hats)| hats.contains_key(&hat)))?;
        Some(Does { bonuses: hats[&hat].bonuses, from: own.is_none().then_some(*game) })
    }

    fn listed(&self) -> Vec<Listed> {
        let ids: BTreeSet<u16> = self.0.iter().flat_map(|(_, _, hats)| hats.keys().copied()).collect();
        let one = |id: u16| {
            let mut read: Vec<InGame> = Vec::new();
            for (_, game, hats) in &self.0 {
                // Two copies of one game, such as a PS3's and a Wii U's, are one.
                if let Some(hat) = hats.get(&id).filter(|_| !read.iter().any(|had| had.game == *game)) {
                    read.push(InGame { game: *game, bonuses: hat.bonuses });
                }
            }
            Listed { id, name: self.name(id).unwrap_or_default().to_string(), read }
        };
        ids.into_iter().map(one).collect()
    }
}

/// `can_read` is whether the reader Omoio fetches writes hats at all.
pub fn overview(data: &Path, can_read: bool) -> Overview {
    let library = Library::load(&data.join("library.json"));
    let hats = Hats::load(data, &library);
    let newest = hats.0.first().map(|(_, game, _)| *game);
    let read_from = can_read
        .then(|| upgrades::source(data, &library, None, |which| newest.is_none_or(|newest| which > newest), |folder| read(folder).is_some()))
        .flatten();
    Overview { hats: hats.listed(), read_from }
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

        let all = overview(&data.0, true).hats;
        assert_eq!(all.iter().map(|hat| (hat.id, hat.name.as_str())).collect::<Vec<_>>(), [(12, "Viking Helmet"), (92, "Knight Helm")], "by Omoio's own names");
        assert_eq!(all[0].read, [InGame { game: Game::TrapTeam, bonuses: trap_team }, InGame { game: Game::Giants, bonuses: giants }]);
    }

    #[test]
    fn two_copies_of_a_game_are_one_and_a_hat_without_a_name_here_has_the_games() {
        let data = Data::new("copies");
        for id in ["WUD1", "BLES02055"] {
            data.write(&format!("figure-pictures/{id}/hats.json"), &file(&hat(230, "Made up", &[("armor", 1)])));
        }
        let all = overview(&data.0, true).hats;
        assert_eq!((all.len(), all[0].name.as_str(), all[0].read.len()), (1, "Made up", 1));
        assert_eq!(data.hats().name(230), Some("Made up"));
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
        for bad in ["{ cut off", "", "[]", &file(&good).replace(r#""version":1"#, r#""version":2"#), &file(&hat(1, "A", &[("health", 5)])), &file(&hat(1, "A", &[("armor", 70000)]))] {
            assert_eq!(count(bad), None, "{bad}");
        }
        assert_eq!(count(&format!("{}{}", file(&good), " ".repeat(1 << 20))), None, "far too large");
        assert_eq!(count(&file(&vec![good.clone(); 1001].join(","))), None, "far too many");
        let long = "x".repeat(61);
        for bad in [hat(2, "B", &[("armor", 251)]), hat(2, "B", &[("armor", 0)]), hat(2, "B", &[("armor", 1), ("armor", 1)]), hat(230, &long, &[]), hat(230, " ", &[])] {
            assert_eq!(count(&file(&[good.clone(), bad.clone()].join(","))), Some(1), "{bad}");
        }
    }

    #[test]
    fn pictures_from_before_ask_to_be_read_again_once() {
        let data = Data::new("again");
        let from = |can_read| overview(&data.0, can_read).read_from.map(|from| serde_json::to_value(from).unwrap());
        assert_eq!(from(false), None, "with a reader that has none to give");
        assert_eq!(from(true).unwrap()["title_id"], "BLES02055", "the newest, and the PS3's needs no copy");
        assert_eq!(from(true).unwrap()["again"], false);
        data.write("figure-pictures/BLES02055/4-0000.png", "");
        data.write("figure-pictures/BLES02055/upgrades.json", r#"{"version":1,"characters":[]}"#);
        assert_eq!(from(true).unwrap()["again"], true, "its pictures and upgrades are there and its hats aren't");

        data.write("figure-pictures/BLES01689/hats.json", &file(&hat(1, "A", &[])));
        assert_eq!(from(true).unwrap()["title_id"], "BLES02055", "a newer game has more");
        data.write("figure-pictures/BLES02055/hats.json", &file(&hat(1, "A", &[])));
        assert_eq!(from(true), None, "neither an older game nor another copy of the same");

        // Read again, and there were none: that game isn't asked for twice.
        data.write("figure-pictures/BLES01689/hats.json", "{ cut off");
        data.write("figure-pictures/BLES02055/hats.json", "{ cut off");
        let library = Library::load(&data.0.join("library.json"));
        for game in library.games() {
            let folder = data.0.join("figure-pictures").join(&game.title_id);
            let _ = std::fs::remove_file(folder.join(FILE));
            std::fs::create_dir_all(&folder).unwrap();
            note_none(game, &folder);
        }
        assert_eq!(from(true), None);
        assert!(!data.0.join("figure-pictures/BLES01860/hats.json").exists(), "a later reader may know its hats");
    }
}
