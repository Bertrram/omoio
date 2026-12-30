//! Toy figures, as the emulators' own figure makers describe them, and the
//! facts Omoio keeps about each id to sort them: the element, what kind of
//! figure it is, and the game it came out with. The emulators list names and
//! numbers only. These facts were checked against Dolphin's figure list,
//! which has them for every figure; the table here is Omoio's own.

use crate::core::console::{Console, Features};
use crate::core::editions::{self, Edition};
use crate::core::imaginators::{self, BattleClass, Casing, Crystal};
use crate::core::loan;
use crate::core::traps;
use crate::core::vehicles::{self, Terrain};
use serde::{Deserialize, Serialize};

/// The element a figure belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Element {
    Air,
    Earth,
    Fire,
    Water,
    Life,
    Undead,
    Magic,
    Tech,
    Light,
    Dark,
    /// Kaos's own, which Imaginators gives the Kaos Sensei alone.
    Kaos,
}

/// What a figure is, which decides where the menu lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Character,
    Item,
    Trap,
    Adventure,
    Vehicle,
    Trophy,
    /// An Imaginators Creation Crystal, which an Imaginator is made in.
    Crystal,
}

/// The games in the order they came out. A game reads the figures of its own
/// year and of every earlier one, never those of a later one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Game {
    Spyro,
    Giants,
    SwapForce,
    TrapTeam,
    SuperChargers,
    Imaginators,
}

impl Game {
    /// The game's name as its box gives it, for a sentence about it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Spyro => "Skylanders Spyro's Adventure",
            Self::Giants => "Skylanders Giants",
            Self::SwapForce => "Skylanders SWAP Force",
            Self::TrapTeam => "Skylanders Trap Team",
            Self::SuperChargers => "Skylanders SuperChargers",
            Self::Imaginators => "Skylanders Imaginators",
        }
    }
}

/// Skylanders games are the ones with a portal to fill.
pub fn is_skylanders(title: &str) -> bool {
    title.to_lowercase().contains("skylanders")
}

/// The file in Omoio's data folder that keeps the characters a console's
/// emulator can make figures of (portal_menu.rs, `characters`).
pub fn characters_file(console: Console) -> String {
    let key = serde_json::to_string(&console).unwrap_or_default().replace('"', "");
    format!("characters-{key}.json")
}

/// The same for the game being played. Dolphin is asked about each figure
/// (backends/dolphin/portal.rs, `characters`), and Giants' figures only
/// while Giants runs, so the Wii keeps Giants' list beside the first
/// game's, and each menu takes the other's too (portal_menu.rs,
/// `from_the_others`). The later games share the whole list, read once.
pub fn characters_file_for(console: Console, game: Option<Game>) -> String {
    match (console, game) {
        (Console::Wii, Some(Game::Giants)) => "characters-wii-giants.json".to_string(),
        (Console::Wii, game) if read_whole_on_wii(game) => WII_WHOLE_LIST.to_string(),
        _ => characters_file(console),
    }
}

/// The file Dolphin's whole list is kept in.
pub const WII_WHOLE_LIST: &str = "characters-wii-list.json";

/// Whether the menu goes by Dolphin's whole list alone for a game, and never
/// falls back on asking about its figures one by one: from SWAP Force on,
/// whose 274 figures and more would take over a minute to ask about (fifty
/// took 15.3 seconds in Spyro's Adventure, 23 December 2026).
pub fn read_whole_on_wii(game: Option<Game>) -> bool {
    game >= Some(Game::SwapForce)
}

/// Every Wii U Skylanders release by its title id, from WiiUBrew's title
/// database (revision 4868, 24 October 2026) and GameTDB's, which agree,
/// as do the ids in Cemu's community packs for these games. The last is
/// named only in Imaginators' Signature Patch, which calls it a demo.
const WII_U: [(&str, Game); 12] = [
    ("0005000010142D00", Game::Spyro),
    ("000500001010D700", Game::Giants),
    ("0005000010116000", Game::Giants),
    ("0005000010139200", Game::SwapForce),
    ("0005000010140400", Game::SwapForce),
    ("000500001017C600", Game::TrapTeam),
    ("0005000010181F00", Game::TrapTeam),
    ("00050000101B8500", Game::SuperChargers),
    ("00050000101BFC00", Game::SuperChargers),
    ("00050000101F4D00", Game::Imaginators),
    ("00050000101FB100", Game::Imaginators),
    ("0005000010205E00", Game::Imaginators),
];

/// Every Wii U Skylanders disc by its product code, the four letters after
/// "WUP-P-" at the start of its image, from GameTDB's wiiutdb.xml (27
/// October 2026) and WiiUBrew's title database (revision 4868), which agree.
/// ASFP, BK7P, BS5P and BL6P were also read off Bertram's own images on 28
/// October 2026, Imaginators' BL6P as the retail game, though GameTDB calls
/// it a demo.
const WII_U_DISCS: [(&str, Game); 11] = [
    ("AS7J", Game::Spyro),
    ("ASLE", Game::Giants),
    ("ASLP", Game::Giants),
    ("ASFE", Game::SwapForce),
    ("ASFP", Game::SwapForce),
    ("BK7E", Game::TrapTeam),
    ("BK7P", Game::TrapTeam),
    ("BS5E", Game::SuperChargers),
    ("BS5P", Game::SuperChargers),
    ("BL6E", Game::Imaginators),
    ("BL6P", Game::Imaginators),
];

/// The name a Wii U Skylanders game goes by in Omoio when the name its
/// meta.xml gives doesn't say which game it is: the game's English name,
/// known by its title id. Spyro's Adventure came out on the Wii U in Japan
/// only, and Omoio knows a Skylanders game by its English name everywhere
/// (GitHub issue 27, October 2026: it stalled at its autosave notice in
/// Omoio, most likely for want of its portal). A translation that renames it
/// most likely keeps its title id. `None` for any other game, and for one
/// whose name already says it.
///
/// The Japanese PS3 disc of the same game is known by its serial, in case its
/// PARAM.SFO has the Japanese name alone: nobody has read one here. RPCS3's
/// compatibility list has the serial as this game. The western discs' names
/// all say Skylanders.
pub fn english_name(console: Console, title_id: &str, title: &str) -> Option<&'static str> {
    let releases: &[(&str, Game)] = match console {
        Console::WiiU => &WII_U,
        Console::Ps3 => &[("BLJM61044", Game::Spyro)],
        _ => return None,
    };
    let (_, game) = releases.iter().find(|(id, _)| id.eq_ignore_ascii_case(title_id))?;
    named_unless_said(*game, title)
}

/// The same for a Wii U disc image, known by its product code, as its title
/// id can't be read without decrypting it. Its name comes from its file's,
/// which may say nothing of the game.
pub fn disc_english_name(product_code: &str, title: &str) -> Option<&'static str> {
    let (_, game) = WII_U_DISCS.iter().find(|(code, _)| code.eq_ignore_ascii_case(product_code))?;
    named_unless_said(*game, title)
}

fn named_unless_said(game: Game, title: &str) -> Option<&'static str> {
    (!is_skylanders(title) || game_from_title(title) != Some(game)).then(|| game.name())
}

/// Which game a title is, from its name. `None` for one Omoio can't tell,
/// which then shows every figure.
pub fn game_from_title(title: &str) -> Option<Game> {
    let title = title.to_lowercase();
    [
        ("imaginators", Game::Imaginators),
        ("superchargers", Game::SuperChargers),
        ("trap team", Game::TrapTeam),
        ("swap force", Game::SwapForce),
        ("giants", Game::Giants),
        ("spyro", Game::Spyro),
    ]
    .into_iter()
    .find(|(name, _)| title.contains(name))
    .map(|(_, game)| game)
}

/// Where the portal menu stands in one version of a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Menu {
    /// Played with the menu, and it works.
    Works,
    /// Offered so players can say how it goes, and the game's page says that
    /// nobody has tested it (`portal_menu_note`).
    Untried,
}

/// Every version of a Skylanders game Omoio runs, with where the menu stands
/// in it.
const MENUS: [(Console, Game, Menu); 17] = [
    // In one test on 7 October 2026 a figure made new here, Voodood, left the
    // game on the portal screen. That was never settled, and the menu is
    // offered so players can say how it goes.
    (Console::Ps3, Game::Spyro, Menu::Works),
    (Console::Ps3, Game::Giants, Menu::Works),
    (Console::Ps3, Game::SwapForce, Menu::Works),
    (Console::Ps3, Game::TrapTeam, Menu::Works),
    // RPCS3 answers the game as Cemu does, where the menu works in it. After
    // its opening films it stopped on a black screen for some (RPCS3 issue
    // 15088). One of RPCS3's developers puts that down to a fault with a
    // processor's TSX, mended in pull request 17702 on 17 November 2025, so
    // 0.0.44 has it, but no player has said so. Not known: whether a driver
    // and a vehicle go through a Land gate.
    (Console::Ps3, Game::SuperChargers, Menu::Untried),
    // The same black screen. The Senseis and Creation Crystals an emulator
    // makes don't work here (`made_figures_note`), so none are offered
    // (`offers`). Skylanders from the earlier games do (RPCS3 issue 10713),
    // and Activision says any of them can finish the game (its Imaginators
    // Toy FAQ). Not known: whether the story starts with no crystal at all,
    // which `no_crystal_note` says.
    (Console::Ps3, Game::Imaginators, Menu::Untried),
    // Sold in Japan only, and nobody has played it with the menu yet (GitHub
    // issue 27, October 2026).
    (Console::WiiU, Game::Spyro, Menu::Untried),
    // Sold in America and Europe (`WII_U`); Cemu's list rates it Playable.
    (Console::WiiU, Game::Giants, Menu::Untried),
    (Console::WiiU, Game::SwapForce, Menu::Works),
    (Console::WiiU, Game::TrapTeam, Menu::Works),
    (Console::WiiU, Game::SuperChargers, Menu::Works),
    (Console::WiiU, Game::Imaginators, Menu::Works),
    (Console::Wii, Game::Spyro, Menu::Works),
    (Console::Wii, Game::Giants, Menu::Untried),
    // Dolphin 2609a lists every top and bottom half and holds sixteen
    // figures. Not known: whether the game takes a swapper from it. It loses
    // the portal when the console's processor runs at less than half its
    // speed (Dolphin issue 13282), which Omoio doesn't offer.
    (Console::Wii, Game::SwapForce, Menu::Untried),
    // Dolphin lists the traps and plays the portal's speaker. Not known:
    // whether a trap goes on and catches a villain. Dolphin keeps a trap's
    // file to itself while it is on, so the villain shows once it is off.
    (Console::Wii, Game::TrapTeam, Menu::Untried),
    // SuperChargers Racing, a game of its own, of races only. Dolphin lists
    // all twenty vehicles. The game lost the portal after each race (Dolphin
    // issue 13282), which Dolphin's pull request 13172 mended on 5 November
    // 2024, before the release Omoio installs. Not known: anything of how it
    // plays with the menu.
    (Console::Wii, Game::SuperChargers, Menu::Untried),
];

fn menu(console: Console, title: &str) -> Option<Menu> {
    let game = game_from_title(title).filter(|_| is_skylanders(title))?;
    MENUS.iter().find(|&&(on, of, _)| (on, of) == (console, game)).map(|&(.., menu)| menu)
}

/// Whether the portal menu is offered in this game on this console, played
/// or untried (`MENUS`).
pub fn has_portal_menu(console: Console, title: &str) -> bool {
    menu(console, title).is_some()
}

/// Whether the menu is offered in a version nobody has played with it yet.
pub fn menu_untried(console: Console, title: &str) -> bool {
    menu(console, title) == Some(Menu::Untried)
}

/// Whether the game modes fit a game: every Skylanders game but SuperChargers
/// Racing on the Wii, which is races only, and the modes go by chapters.
pub fn has_game_modes(console: Console, title: &str) -> bool {
    is_skylanders(title) && game_from_title(title).is_some_and(|game| (console, game) != (Console::Wii, Game::SuperChargers))
}

/// Whether a game turns away the Senseis and Creation Crystals an emulator
/// made, with nothing that changes it (`made_figures_note`).
pub fn turns_away_made(console: Console, game: Option<Game>) -> bool {
    (console, game) == (Console::Ps3, Some(Game::Imaginators))
}

/// Whether a game in the library shows the portal menu: its emulator fills
/// the portal, and the menu works in the game. The game's page and Big
/// Picture ask this, so neither guesses from the title.
pub fn offers_portal_menu(features: Features, console: Console, title: &str) -> bool {
    features.portal && has_portal_menu(console, title)
}

/// For a Skylanders game the portal menu doesn't work in on this console,
/// such as the 3DS, the consoles whose version of it the menu was played in,
/// which may be none. `None` for a game the menu is offered in, and for one
/// that isn't Skylanders, which has no portal. A version nobody has tried
/// isn't named, since the line says the menu works there.
pub fn portal_menu_elsewhere(console: Console, title: &str) -> Option<Vec<Console>> {
    if !is_skylanders(title) || has_portal_menu(console, title) {
        return None;
    }
    Some(Console::ALL.into_iter().filter(|&other| menu(other, title) == Some(Menu::Works)).collect())
}

/// "the Wii U version", "the PS3 and Wii U versions".
pub fn versions(consoles: &[Console]) -> String {
    let names: Vec<&str> = consoles.iter().map(|console| console.short()).collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => format!("the {one} version"),
        [rest @ .., last] => format!("the {} and {last} versions", rest.join(", ")),
    }
}

/// What a two player game's page says while only player 1 can play it here:
/// Cemu gets the GamePad alone in it (cemu/controllers.rs, `GAMEPAD_ONLY`).
pub fn one_player_note(console: Console, title: &str) -> Option<&'static str> {
    (console == Console::WiiU && is_skylanders(title) && game_from_title(title) == Some(Game::Giants))
        .then_some("Only player 1 can play it on the Wii U for now. Two can play the PS3 version.")
}

/// What Imaginators' page on the PS3 says beside `made_figures_note`: which
/// Skylanders to play it with, and what nobody has seen.
fn no_crystal_note(console: Console, title: &str) -> Option<&'static str> {
    (console == Console::Ps3 && is_skylanders(title) && game_from_title(title) == Some(Game::Imaginators))
        .then_some("Play it with Skylanders from the earlier games. Nobody knows yet whether the story starts without a Creation Crystal.")
}

/// The line a Skylanders game's page shows when the portal menu doesn't
/// work in it: "The portal menu doesn't work in this version yet. It works
/// in the Wii U version." `None` when the menu works, or there is no portal,
/// but for a version nobody has tried it in, whose page says so.
pub fn portal_menu_note(console: Console, title: &str) -> Option<String> {
    if menu_untried(console, title) {
        let untried = "Nobody has tested the portal menu in this version yet. Tell us how it goes.";
        return Some(match one_player_note(console, title).or_else(|| no_crystal_note(console, title)) {
            Some(more) => format!("{untried} {more}"),
            None => untried.to_string(),
        });
    }
    let elsewhere = portal_menu_elsewhere(console, title)?;
    Some(if elsewhere.is_empty() {
        "The portal menu doesn't work in this game yet.".to_string()
    } else {
        format!("The portal menu doesn't work in this version yet. It works in {}.", versions(&elsewhere))
    })
}

/// What the portal menu's key or button shows over a Skylanders game the
/// menu isn't offered in, instead of the menu: the game page's own line. A
/// player in Giants on the Wii opened the menu with Insert and found only
/// Spyro's Adventure's figures in it (reported on Discord, October 2026),
/// since the keys and the pad button opened it in any Skylanders game.
/// `None` where the menu is offered, for a game that isn't Skylanders,
/// where the key does nothing, and for a Skylanders game whose name doesn't
/// say which it is, such as a disc image named only Skylanders whose product
/// code Omoio doesn't know, where the menu opens with every figure as it
/// always has.
pub fn menu_note(features: Features, console: Console, title: &str) -> Option<String> {
    if !is_skylanders(title) || game_from_title(title).is_none() || offers_portal_menu(features, console, title) {
        return None;
    }
    Some(portal_menu_note(console, title).unwrap_or_else(|| "The portal menu doesn't work in this game yet.".to_string()))
}

/// What Imaginators' page and its import warning say about Senseis and
/// Creation Crystals an emulator made. The game checks a factory signature on
/// them that no emulator's figure maker writes (Cemu's
/// `SkylanderUSB::CreateSkylander`, Skylander.cpp lines 857 to 898, v2.6;
/// RPCS3's rpcs3qt/skylander_dialog.cpp lines 608 to 627) and calls one
/// without it broken (Cemu issue 1964, RPCS3 issue 10713). On the Wii U,
/// Cemu's Signature Patch turns the check off and Omoio switches it on; on
/// the PS3 nothing does. Said before anyone imports the game (Bertram, 22
/// October 2026, after players found their Senseis "corrupted").
pub fn made_figures_note(console: Console, title: &str) -> Option<&'static str> {
    if game_from_title(title) != Some(Game::Imaginators) {
        return None;
    }
    match console {
        Console::Ps3 => Some(
            "Senseis and Creation Crystals made in an emulator don't work in the PS3 version. The game checks for a factory signature only real figures have.",
        ),
        Console::WiiU => Some(
            "Senseis and Creation Crystals made in an emulator work only while the Signature Patch is on. Omoio switches it on, and you'll find it under Community packs.",
        ),
        Console::Wii | Console::GameCube | Console::N3ds => None,
    }
}

/// The game a figure id came out with. All eight sidekicks came out with
/// Giants, whose Collection screen shows them; Spyro's Adventure has no
/// pictures of them and doesn't take them. Four share ids with the minis of
/// Trap Team, so they count from Giants.
fn id_game(id: u16) -> Game {
    match id {
        505 | 514 | 519 | 526 | 540..=543 => Game::Giants,
        0..=99 | 200..=207 | 300..=304 | 400..=449 => Game::Spyro,
        100..=199 | 208..=209 => Game::Giants,
        // Trap Team stops at 599: 600 to 699 are Imaginators' own, its
        // Senseis from 601 (King Pen) and its Creation Crystals from 680.
        210..=299 | 305..=399 | 450..=599 => Game::TrapTeam,
        1000..=3219 | 3300..=3399 => Game::SwapForce,
        3220..=3299 | 3400..=3599 => Game::SuperChargers,
        _ => Game::Imaginators,
    }
}

/// The game a variant came out with, kept in the variant's top four bits:
/// 0x0000 for the first game, 0x1801 for a Giants re-release, 0x2805 for a
/// Swap Force one, and so on.
fn variant_game(variant: u16) -> Game {
    match variant >> 12 {
        0 => Game::Spyro,
        1 => Game::Giants,
        2 => Game::SwapForce,
        3 => Game::TrapTeam,
        4 => Game::SuperChargers,
        _ => Game::Imaginators,
    }
}

/// Whether `game` reads a figure with this id and variant.
pub fn reads(game: Game, id: u16, variant: u16) -> bool {
    own_game(id, variant) <= game
}

/// The game a figure was made for: the later of the two its numbers say, so
/// SWAP Force's new pose or LightCore of an older character is SWAP Force's.
pub fn own_game(id: u16, variant: u16) -> Game {
    id_game(id).max(variant_game(variant))
}

/// The series of a figure whose name doesn't say it. SWAP Force brought
/// older Skylanders back in new poses under new names ("Blizzard Chill"),
/// the third series, where the second series' names begin "Series 2". The
/// variant says so: the SWAP Force year in its top four bits, and the bit
/// for a new pose.
pub fn series(variant: u16) -> Option<u8> {
    (variant_game(variant) == Game::SwapForce && variant & 0x0800 != 0).then_some(3)
}

/// The year of a character's new pose, which its Wow Pow is for: 2012 for
/// one from Giants, 2013 for SWAP Force and 2014 for Trap Team. Checked
/// against every variant in RPCS3's figure list: each new pose of those years
/// has a Wow Pow of its year in Trap Team's own data, but for Eon's Elites,
/// which have the bit too (22 December 2026). Of those eight only Gill
/// Grunt's character has one of 2014, and that is Tidal Wave Gill Grunt's.
pub fn new_pose_year(variant: u16) -> Option<u16> {
    // The variant's low byte is the figure's look.
    const ELITE: u16 = 0x10;
    if variant & 0xff == ELITE {
        return None;
    }
    let year = match variant_game(variant) {
        Game::Giants => 2012,
        Game::SwapForce => 2013,
        Game::TrapTeam => 2014,
        _ => return None,
    };
    (variant & 0x0800 != 0).then_some(year)
}

pub fn kind(id: u16) -> Kind {
    match id {
        210..=229 => Kind::Trap,
        200..=299 | 3200..=3219 => Kind::Item,
        300..=399 | 3300..=3399 => Kind::Adventure,
        3220..=3299 => Kind::Vehicle,
        3500..=3599 => Kind::Trophy,
        _ if imaginators::is_crystal(id) => Kind::Crystal,
        _ => Kind::Character,
    }
}

pub fn element(id: u16) -> Option<Element> {
    use Element::*;
    // Swap Force numbers its bottom halves from 1000, its top halves from
    // 2000 and its whole figures from 3000, two to an element in one order.
    if (1..=3).contains(&(id / 1000)) && id % 1000 < 16 {
        return Some([Air, Earth, Fire, Life, Magic, Tech, Undead, Water][usize::from(id % 1000 / 2)]);
    }
    Some(match id {
        // Spyro's Adventure
        0..=3 => Air,
        4..=7 => Earth,
        8..=11 => Fire,
        12..=15 => Water,
        16..=18 | 23 | 28 => Magic,
        19..=22 => Tech,
        24..=27 => Life,
        29..=32 => Undead,
        // Giants, a giant and a core figure to each element
        100..=101 => Air,
        102..=103 => Earth,
        104..=105 => Fire,
        106..=107 => Water,
        108..=109 => Magic,
        110..=111 => Tech,
        112..=113 => Life,
        114..=115 => Undead,
        // Trap Team's traps, one id to an element
        210 => Magic,
        211 => Water,
        212 => Air,
        213 => Undead,
        214 => Tech,
        215 => Fire,
        216 => Earth,
        217 => Life,
        218 => Dark,
        219 => Light,
        // Legendary figures of the first game
        404 => Earth,
        416 => Magic,
        419 => Tech,
        430 => Undead,
        // Trap Team, four to an element and two each for Light and Dark
        450..=453 => Air,
        454..=457 => Earth,
        458..=461 => Fire,
        462..=465 => Water,
        466..=469 => Magic,
        470..=473 => Tech,
        474..=477 => Life,
        478..=481 => Undead,
        482..=483 => Light,
        484..=485 => Dark,
        // Minis and sidekicks
        502 | 505 => Earth,
        503 | 542 => Magic,
        504 | 543 => Undead,
        506 | 508 => Air,
        507 | 509 => Fire,
        510 | 519 => Tech,
        514 | 541 => Water,
        526 | 540 => Life,
        // SuperChargers vehicles
        3220 | 3232 | 3233 => Air,
        3221 | 3227 => Undead,
        3222 | 3231 => Water,
        3223 | 3224 => Fire,
        3225 | 3226 => Earth,
        3228 | 3241 => Life,
        3234 | 3235 | 3240 => Tech,
        3236 => Light,
        3237 => Dark,
        3238 | 3239 => Magic,
        // SuperChargers characters
        3400 | 3417 => Undead,
        3401 | 3414 => Tech,
        3402 | 3420 => Magic,
        3406 | 3413 => Air,
        3411 | 3416 => Earth,
        3412 | 3421 | 3424 => Fire,
        3415 | 3423 | 3428 => Life,
        3422 | 3425 => Water,
        3426 => Light,
        3427 => Dark,
        // Imaginators' Senseis and Creation Crystals
        _ => return imaginators::element(id),
    })
}

/// The characters Windows-1252 has for the bytes 0x80 to 0x9F. The rest of
/// its top half is the same as Unicode's.
const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘',
    '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// A name as Cemu meant it. Cemu's figure list has a few names whose UTF-8
/// was read as Windows-1252, such as "Dragonâ€™s Peak": turned back into
/// those bytes, they read as the name. Any other name is left as it is.
pub fn repaired(name: &str) -> String {
    let bytes: Option<Vec<u8>> = name
        .chars()
        .map(|c| match u32::from(c) {
            0..=0x7f | 0xa0..=0xff => Some(c as u8),
            _ => WINDOWS_1252.iter().position(|&known| known == c).map(|at| 0x80 + at as u8),
        })
        .collect();
    bytes.and_then(|bytes| String::from_utf8(bytes).ok()).unwrap_or_else(|| name.to_string())
}

/// The name the menu and the portal show for a name in an emulator's list:
/// `repaired`, and without the " (Nintendo Only)" Cemu puts after Nintendo's
/// SuperChargers figures. Which figures those are is kept by id in
/// `vehicles::NINTENDO_ONLY`, not read from the name. Cemu's list (v2.6-2,
/// Skylander.cpp lines 83 and 84) spells Drill Sergeant "Drill Seargeant".
pub fn named(name: &str) -> String {
    let name = repaired(name).replace("Drill Seargeant", "Drill Sergeant");
    name.strip_suffix(" (Nintendo Only)").unwrap_or(&name).to_string()
}

/// A character an emulator can make a figure of: the name it shows, and the
/// id and variant the figure carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Character {
    pub name: String,
    pub id: u16,
    pub variant: u16,
}

impl Character {
    /// From the number Cemu's figure maker keeps with each name in its list:
    /// the id in the high half and the variant in the low one. `None` for
    /// its "---Select---" line, which carries 0xFFFFFFFF.
    pub fn from_item(name: &str, data: u64) -> Option<Self> {
        if data >= 0xFFFF_FFFF || name.trim().is_empty() {
            return None;
        }
        Some(Self {
            name: name.trim().to_string(),
            id: (data >> 16) as u16,
            variant: (data & 0xFFFF) as u16,
        })
    }
}

/// Which half of a Swap Force swapper a figure is. A swapper is two figures,
/// a top and a bottom, each with its own id: bottoms from 1000, tops from
/// 2000, in the same order. Both go on the portal together, and a top of one
/// character works with the bottom of another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Half {
    Top,
    Bottom,
}

pub fn half(id: u16) -> Option<Half> {
    match id {
        1000..=1999 => Some(Half::Bottom),
        2000..=2999 => Some(Half::Top),
        _ => None,
    }
}

/// How a swapper gets about, which its bottom half decides. Each of Swap
/// Force's Swap Zones lets in one of the eight, and two swappers have each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Movement {
    Bounce,
    Climb,
    Dig,
    Rocket,
    Sneak,
    Speed,
    Spin,
    Teleport,
}

/// The movement a bottom half gives its swapper; `None` for every other
/// figure. Checked against Activision's fact sheet for the game and the
/// Skylanders wiki.
pub fn movement(id: u16) -> Option<Movement> {
    use Movement::*;
    // The bottoms from 1000 in order: Boom Jet, Free Ranger, Rubble Rouser,
    // Doom Stone, Blast Zone, Fire Kraken, Stink Bomb, Grilla Drilla, Hoot
    // Loop, Trap Shadow, Magna Charge, Spy Rise, Night Shift, Rattle Shake,
    // Freeze Blade, Wash Buckler.
    const BOTTOMS: [Movement; 16] = [
        Rocket, Spin, Dig, Spin, Rocket, Bounce, Sneak, Dig, Teleport, Sneak, Speed, Climb, Teleport, Bounce, Speed, Climb,
    ];
    BOTTOMS.get(usize::from(id.checked_sub(1000)?)).copied()
}

/// The kinds of Skylander the games' own checklists mark apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    /// The Giants of Skylanders Giants, twice the size of the rest.
    Giant,
    /// Trap Team's Trap Masters, who carry a Traptanium weapon.
    TrapMaster,
    /// The small ones: Trap Team's Minis, and the Sidekicks of Giants they
    /// came back as.
    Mini,
    /// SuperChargers' own Skylanders, each with a vehicle of its own.
    #[serde(rename = "supercharger")]
    SuperCharger,
    /// Imaginators' Senseis, each with a battle class (`imaginators`).
    Sensei,
    /// The Senseis who are villains, one to an element, and Kaos.
    VillainSensei,
}

/// Which marked kind a figure is, from its id, variants included (Cemu
/// 2.6's list). Giants' new figures alternate between a core figure and a
/// Giant from 100; Trap Masters are the first two of each element's four
/// from 450, then Knight Light and Knight Mare. SuperChargers are the
/// vehicles' drivers, whose ids from 3400 have gaps. Senseis are 601 to 631,
/// marked villain or not in `imaginators::SENSEIS`.
pub fn class(id: u16) -> Option<Class> {
    match id {
        101 | 102 | 104 | 107 | 109 | 110 | 112 | 114 => Some(Class::Giant),
        450..=481 if (id - 450) % 4 < 2 => Some(Class::TrapMaster),
        482 | 484 => Some(Class::TrapMaster),
        502..=510 | 514 | 519 | 526 | 540..=543 => Some(Class::Mini),
        _ if vehicles::VEHICLES.iter().any(|vehicle| vehicle.driver == id) => Some(Class::SuperCharger),
        _ => imaginators::sensei(id).map(|sensei| if sensei.villain { Class::VillainSensei } else { Class::Sensei }),
    }
}

/// Figures Cemu's figure maker lists with a variant the games don't use:
/// name, id, Cemu's variant, the game's. RPCS3's list has the same mistakes.
///
/// Seven traps, which Trap Team reads as another trap or not at all (Cemu
/// issue #1816). The game's own Collection pictures, named by id and variant,
/// and a list made from real figures agree on the game's, and so does
/// Dolphin's list.
///
/// Three Trap Team variants, listed as 0x3805. Trap Team's Collection
/// pictures, SuperChargers' toy data and Dolphin's list all give 0x3809 for
/// Tidal Wave Gill Grunt and 0x3801 for the other two, and no game has a
/// picture for 0x3805 (read from Bertram's copies, 7 October 2026).
const WRONG_VARIANTS: [(&str, u16, u16, u16); 10] = [
    ("Rune Rocket", 210, 0x3014, 0x3015),
    ("Tempest Timer", 212, 0x300D, 0x300E),
    ("Tech Totem", 214, 0x3000, 0x3001),
    ("Banded Boulder", 216, 0x3000, 0x3004),
    ("Spinning Sandstorm", 216, 0x3013, 0x3012),
    ("Dark Dagger", 218, 0x3000, 0x3018),
    ("Shining Ship", 219, 0x3000, 0x3015),
    ("Tidal Wave Gill Grunt", 14, 0x3805, 0x3809),
    ("Sure Shot Shroomboom", 113, 0x3805, 0x3801),
    ("Hog Wild Fryno", 3004, 0x3805, 0x3801),
];

/// Items, adventure and location pieces and trophies whose real figures
/// carry their game's own variant, where Cemu's list has 0x0000 for every
/// one and RPCS3's for some: name, id, the game's variant. Made with
/// 0x0000, SWAP Force unlocks none of its location pieces and lists none of
/// its items in Other Toys (GitHub issue #40, 7 December 2026); made with
/// these, from Dolphin's maker, they unlock. Texthead1's Skylander-IDs list,
/// made from real figures, and Dolphin's list (2609a) agree on every one;
/// RPCS3's (10714e5) has 208, 209, 3200 to 3203 and 3300 to 3303 the same.
/// Read 9 December 2026. Midnight Museum also came out as 0x3000 without
/// the light; the LightCore one is the one Dolphin makes.
const ITEM_VARIANTS: [(&str, u16, u16); 23] = [
    ("Dragonfire Cannon", 208, 0x1206),
    ("Scorpion Striker", 209, 0x1206),
    ("Hand of Fate", 230, 0x3000),
    ("Piggy Bank", 231, 0x3000),
    ("Rocket Ram", 232, 0x3000),
    ("Tiki Speaky", 233, 0x3000),
    ("Mirror of Mystery", 305, 0x3000),
    ("Nightmare Express", 306, 0x3000),
    ("Sunscraper Spire", 307, 0x3206),
    ("Midnight Museum", 308, 0x3206),
    ("Battle Hammer", 3200, 0x2000),
    ("Sky Diamond", 3201, 0x2000),
    ("Platinum Sheep", 3202, 0x2000),
    ("Groove Machine", 3203, 0x2000),
    ("UFO Hat", 3204, 0x2000),
    ("Sheep Wreck Island", 3300, 0x2000),
    ("Tower of Time", 3301, 0x2000),
    ("Fiery Forge", 3302, 0x2206),
    ("Arkeyan Crossbow", 3303, 0x2206),
    ("Sky Trophy", 3500, 0x4000),
    ("Land Trophy", 3501, 0x4000),
    ("Sea Trophy", 3502, 0x4000),
    ("Kaos Trophy", 3503, 0x4000),
];

/// The game's own variant for an item, adventure or location piece or
/// trophy an emulator lists with 0x0000. Only those kinds: a character made
/// with 0x0000 plays and keeps its progress, and nothing shows a game
/// treating it differently.
pub fn item_variant(id: u16, variant: u16) -> Option<u16> {
    if variant != 0x0000 || !matches!(kind(id), Kind::Item | Kind::Adventure | Kind::Trophy) {
        return None;
    }
    ITEM_VARIANTS.iter().find(|&&(_, figure, _)| figure == id).map(|&(.., right)| right)
}

/// The variant the game itself gives a figure. Only the figures above
/// change, and only while an emulator still lists them wrongly; and a
/// Sensei, which the emulators list with 0x0000 where a real one carries
/// `imaginators::SENSEI_VARIANT`. Changed here, beside the wrong variants,
/// rather than in the offers, so a figure is made the same way whichever
/// game asks for it.
pub fn game_variant(name: &str, id: u16, variant: u16) -> u16 {
    if variant == 0x0000 && imaginators::sensei(id).is_some() {
        return imaginators::SENSEI_VARIANT;
    }
    if let Some(right) = item_variant(id, variant) {
        return right;
    }
    WRONG_VARIANTS
        .iter()
        .find(|&&(figure, figure_id, listed, _)| figure == name && figure_id == id && listed == variant)
        .map_or(variant, |&(.., right)| right)
}

/// The variant the toy of a character, a swapper's half or a vehicle carries
/// when it is the plain one. Cemu's and RPCS3's lists give most of them
/// 0x0000 instead, where Dolphin's has the toy's own (`list_skylanders`,
/// Skylander.cpp, 2609a, read 22 December 2026, checked against every
/// 0x0000 in the other two). `None` for a piece, whose variant is put right
/// (`item_variant`), and for Imaginators' figures, which Omoio makes with
/// their own (`game_variant`).
pub fn plain_variant(id: u16) -> Option<u16> {
    match (kind(id), id_game(id)) {
        (Kind::Vehicle, _) => Some(0x4000),
        (Kind::Character, Game::Spyro) => Some(0x0000),
        // Four of the sidekicks were given out with 0x0000.
        (Kind::Character, Game::Giants) if matches!(id, 505 | 514 | 519 | 526) => Some(0x0000),
        (Kind::Character, Game::Giants) if class(id) == Some(Class::Giant) => Some(0x1206),
        (Kind::Character, Game::Giants) => Some(0x1000),
        (Kind::Character, Game::SwapForce) => Some(0x2000),
        (Kind::Character, Game::TrapTeam) => Some(0x3000),
        (Kind::Character, Game::SuperChargers) => Some(0x4100),
        _ => None,
    }
}

/// Whether a figure is its character's plain one, whichever of the two
/// numbers it carries, so a figure made in one emulator is known as the
/// same character in another. The eight sidekicks came back as Trap Team's
/// Minis under the same ids with 0x3000.
pub fn is_plain(id: u16, variant: u16) -> bool {
    plain_variant(id).is_some_and(|plain| {
        variant == 0x0000 || variant == plain || (variant == 0x3000 && id_game(id) == Game::Giants && class(id) == Some(Class::Mini))
    })
}

/// The game's own variant for a figure kept with an emulator's wrong one:
/// an item (`item_variant`), or one of `WRONG_VARIANTS`, made by a version
/// before 0.3.0 or whose name isn't at hand. No other figure has any of
/// those ids with the listed variant.
pub fn right_variant(id: u16, variant: u16) -> Option<u16> {
    item_variant(id, variant).or_else(|| {
        WRONG_VARIANTS
            .iter()
            .find(|&&(_, figure, listed, _)| figure == id && listed == variant)
            .map(|&(.., right)| right)
    })
}

/// Which of those figures a figure is, from its id and the game's own
/// variant, which an emulator's list can't name. A Sensei made with the
/// variant real ones carry is one too.
pub fn fixed_name(id: u16, variant: u16) -> Option<&'static str> {
    WRONG_VARIANTS
        .iter()
        .find(|&&(_, figure_id, _, right)| figure_id == id && right == variant)
        .map(|&(name, ..)| name)
        .or_else(|| {
            ITEM_VARIANTS
                .iter()
                .find(|&&(_, figure, right)| figure == id && right == variant)
                .map(|&(name, ..)| name)
        })
        .or_else(|| {
            imaginators::sensei(id)
                .filter(|_| variant == imaginators::SENSEI_VARIANT)
                .map(|sensei| sensei.name)
        })
}

/// The name of a figure Omoio had made that the emulator's list can't name:
/// one of those above, a special edition, a Sensei in another form, a
/// Creation Crystal, which no list has, one lent for a duel, or a plain one
/// made on RPCS3 or Cemu as 0x0000, which Dolphin lists only with the toy's
/// own variant.
pub fn unlisted_name(id: u16, variant: u16) -> Option<String> {
    fixed_name(id, variant)
        .or_else(|| editions::name(id, variant))
        .or_else(|| imaginators::sensei_variant(id, variant))
        .map(str::to_string)
        .or_else(|| imaginators::crystal(id, variant).map(Crystal::name))
        .or_else(|| {
            let own = plain_variant(id).filter(|_| variant == 0x0000);
            loan::plain_toy(id, own.unwrap_or(variant))
        })
}

/// A character as the menu lists it, with where it belongs.
#[derive(Debug, Clone, Serialize)]
pub struct Offer {
    #[serde(flatten)]
    pub character: Character,
    pub game: Game,
    /// The character's plain figure (`is_plain`), which a saved one with the
    /// other number is too.
    pub plain: bool,
    pub element: Option<Element>,
    pub kind: Kind,
    pub half: Option<Half>,
    pub series: Option<u8>,
    pub movement: Option<Movement>,
    pub class: Option<Class>,
    /// A vehicle's terrain, or a trophy's.
    pub terrain: Option<Terrain>,
    /// A vehicle's own SuperCharger, or a SuperCharger's own vehicle.
    pub partner: Option<u16>,
    /// A Sensei's battle class.
    pub battle_class: Option<BattleClass>,
    /// A Creation Crystal's casing.
    pub casing: Option<Casing>,
    pub edition: Option<Edition>,
    /// A special edition that looks like the ordinary figure in the game.
    pub same_look: bool,
    /// What a SuperChargers trophy unlocks, left out for every other figure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unlocks: Option<&'static vehicles::Trophy>,
}

fn offer(character: Character) -> Offer {
    let (id, variant) = (character.id, character.variant);
    Offer {
        game: own_game(id, variant),
        plain: is_plain(id, variant),
        element: element(id),
        kind: kind(id),
        half: half(id),
        series: series(variant),
        movement: movement(id),
        class: class(id),
        terrain: vehicles::terrain(id),
        partner: vehicles::partner(id),
        battle_class: imaginators::battle_class(id),
        casing: imaginators::crystal(id, variant).map(|crystal| crystal.casing),
        edition: editions::edition(id, variant),
        same_look: editions::same_look(id, variant),
        unlocks: vehicles::trophy(id),
        character,
    }
}

/// The characters `game` reads on `console`, each with its element and
/// kind. Every one when the game isn't known, but for Nintendo's figures
/// away from the Wii U and the Wii. A figure made from an offer carries the game's own
/// variant, so a trap Cemu lists wrongly is made right, and a trap has the
/// name on its box, whatever the list calls it. The portal has to call it
/// that too, or the menu doesn't know it is on: Cemu's and RPCS3's lists
/// have those names, and Dolphin's are changed in backends/dolphin/portal.rs
/// (`shown`).
///
/// Imaginators also gets every Creation Crystal, which no emulator's list
/// has (Cemu 2.6). One a later list has is offered once, under the list's
/// name, which is the one its slot will show. On the PS3 it gets neither
/// those nor the Senseis, since the game takes none that an emulator made
/// (`made_figures_note`).
///
/// A character is offered once. Dolphin's own list has Tree Rex as 0x1206
/// where the lists beside it have 0x0000, and an item's variant put right
/// can be one another list has already, so Giants on the Wii showed them
/// twice (reported December 2026).
pub fn offers(characters: Vec<Character>, game: Option<Game>, console: Console) -> Vec<Offer> {
    let turned_away = turns_away_made(console, game);
    let mut offered: Vec<Offer> = characters
        .into_iter()
        .filter(|c| game.is_none_or(|game| reads(game, c.id, c.variant)))
        .filter(|c| vehicles::plays_on(console, c.id))
        .filter(|c| !turned_away || (imaginators::sensei(c.id).is_none() && kind(c.id) != Kind::Crystal))
        .filter(|c| console != Console::Wii || !editions::not_in_racing(c.id, c.variant))
        .map(|character| {
            let name = named(&character.name);
            let variant = game_variant(&name, character.id, character.variant);
            let name = traps::box_name(character.id, variant).map_or(name, str::to_string);
            offer(Character { name, id: character.id, variant })
        })
        .collect();
    let mut listed = std::collections::HashSet::new();
    offered.retain(|o| listed.insert((o.character.id, o.character.variant)));
    offered.retain(|o| {
        let id = o.character.id;
        o.character.variant != 0x0000 || !plain_variant(id).is_some_and(|plain| plain != 0x0000 && listed.contains(&(id, plain)))
    });
    if game == Some(Game::Imaginators) && !turned_away {
        let crystals: Vec<Offer> = imaginators::CRYSTALS
            .iter()
            .filter(|crystal| {
                !offered.iter().any(|o| (o.character.id, o.character.variant) == (crystal.id, crystal.variant))
            })
            .map(|crystal| offer(Character { name: crystal.name(), id: crystal.id, variant: crystal.variant }))
            .collect();
        offered.extend(crystals);
        let forms: Vec<Offer> = imaginators::SENSEI_VARIANTS
            .iter()
            .filter(|&&(_, id, variant)| !offered.iter().any(|o| (o.character.id, o.character.variant) == (id, variant)))
            .map(|&(name, id, variant)| offer(Character { name: name.to_string(), id, variant }))
            .collect();
        offered.extend(forms);
    }
    offered
}

/// A file name for a new figure that is not taken yet: the character's
/// name, then " 2", " 3" and so on. Characters Windows does not allow in a
/// file name are left out.
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let clean = file_safe(name);
    let base = if clean.is_empty() { "Figure".to_string() } else { clean };
    let first = format!("{base}.sky");
    if !taken(&first) {
        return first;
    }
    (2..)
        .map(|n| format!("{base} {n}.sky"))
        .find(|file| !taken(file))
        .unwrap_or(first)
}

/// A name as a file may carry it: without the characters Windows does not
/// allow in a file name, without spaces around it or dots at its end, and
/// with a line in front of a name Windows keeps for a device, such as NUL,
/// with or without an extension (Naming Files, Paths, and Namespaces,
/// Microsoft Learn). Empty when nothing is left.
pub fn file_safe(name: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        .collect();
    let clean = clean.trim_start().trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    if is_device(clean) {
        format!("_{clean}")
    } else {
        clean.to_string()
    }
}

fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let numbered = |rest: &str| matches!(rest, "\u{b9}" | "\u{b2}" | "\u{b3}") || (rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit());
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT")).is_some_and(numbered)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_gives_its_id_and_variant() {
        let whirlwind = Character::from_item("Whirlwind", 0).unwrap();
        assert_eq!((whirlwind.id, whirlwind.variant), (0, 0));
        let dark = Character::from_item("Dark Spyro", (404 << 16) | 0x1206).unwrap();
        assert_eq!((dark.id, dark.variant), (404, 0x1206));
        assert!(Character::from_item("---Select---", 0xFFFF_FFFF).is_none());
    }

    #[test]
    fn a_new_figure_never_takes_a_name_already_used() {
        let taken = ["Spyro.sky", "Spyro 2.sky"];
        assert_eq!(free_name("Spyro", |f| taken.contains(&f)), "Spyro 3.sky");
        assert_eq!(free_name("Whirlwind", |_| false), "Whirlwind.sky");
        assert_eq!(free_name("Who?: Me*", |_| false), "Who Me.sky");
        assert_eq!(free_name("???", |_| false), "Figure.sky");
    }

    #[test]
    fn a_name_windows_would_change_or_keep_for_itself_is_put_right() {
        assert_eq!(file_safe(" a . . "), "a");
        assert_eq!(file_safe("... "), "");
        assert_eq!(file_safe("nul"), "_nul");
        assert_eq!(file_safe("COM1"), "_COM1");
        assert_eq!(file_safe("Lpt9.old"), "_Lpt9.old");
        assert_eq!(file_safe("com\u{b2}"), "_com\u{b2}");
        for fine in ["Conquertron", "COM", "COM12", "Console", "Mr. Incredible", "Æble"] {
            assert_eq!(file_safe(fine), fine);
        }
    }

    #[test]
    fn figures_are_sorted_by_their_element_and_kind() {
        assert_eq!(element(0), Some(Element::Air)); // Whirlwind
        assert_eq!(element(23), Some(Element::Magic)); // Wrecking Ball
        assert_eq!(element(28), Some(Element::Magic)); // Dark Spyro
        assert_eq!(element(101), Some(Element::Air)); // Swarm
        assert_eq!(element(1007), Some(Element::Life)); // Grilla Drilla, bottom half
        assert_eq!(element(2015), Some(Element::Water)); // Wash Buckler, top half
        assert_eq!(element(3000), Some(Element::Air)); // Scratch
        assert_eq!(element(3012), Some(Element::Undead)); // Roller Brawl
        assert_eq!(element(482), Some(Element::Light)); // Knight Light
        assert_eq!(element(485), Some(Element::Dark)); // Blackout
        assert_eq!(element(201), None); // Hidden Treasure
        assert_eq!(kind(201), Kind::Item);
        assert_eq!(kind(203), Kind::Item); // Ghost Pirate Swords
        assert_eq!(kind(3200), Kind::Item); // Battle Hammer
        assert_eq!(kind(220), Kind::Trap); // Kaos
        assert_eq!(kind(300), Kind::Adventure); // Dragon's Peak
        assert_eq!(kind(3300), Kind::Adventure); // Sheep Wreck Island
        assert_eq!(kind(3220), Kind::Vehicle); // Jet Stream
        assert_eq!(kind(3500), Kind::Trophy); // Sky Trophy
        assert_eq!(kind(16), Kind::Character); // Spyro
    }

    #[test]
    fn a_figure_is_of_the_later_of_its_characters_game_and_its_own() {
        for (id, variant, game) in [
            (16, 0x0000, Game::Spyro),            // Spyro
            (16, 0x1801, Game::Giants),           // Series 2 Spyro
            (16, 0x2805, Game::SwapForce),        // Mega Ram Spyro
            (404, 0x0000, Game::Spyro),           // Legendary Bash
            (201, 0x0000, Game::Spyro),           // Hidden Treasure
            (300, 0x0000, Game::Spyro),           // Dragon's Peak
            (208, 0x1206, Game::Giants),          // Dragonfire Cannon
            (505, 0x0000, Game::Giants),          // Terrabite, the sidekick
            (505, 0x3000, Game::TrapTeam),        // Terrabite, the Mini
            (1000, 0x2000, Game::SwapForce),      // Boom Jet's bottom half
            (3200, 0x2000, Game::SwapForce),      // Battle Hammer
            (3300, 0x2000, Game::SwapForce),      // Sheep Wreck Island
            (212, 0x300E, Game::TrapTeam),        // Tempest Timer
            (230, 0x3000, Game::TrapTeam),        // Hand of Fate
            (305, 0x3000, Game::TrapTeam),        // Mirror of Mystery
            (3220, 0x4000, Game::SuperChargers),  // Jet Stream
            (3500, 0x4000, Game::SuperChargers),  // Sky Trophy
            (601, imaginators::SENSEI_VARIANT, Game::Imaginators),
            (imaginators::CRYSTALS[0].id, imaginators::CRYSTALS[0].variant, Game::Imaginators),
        ] {
            assert_eq!(own_game(id, variant), game, "{id} {variant:#06x}");
        }
        // One emulator's 0x0000 for a plain figure is of the same game as
        // another's own number for it.
        for id in (0..700).chain(1000..1016).chain(2000..2016).chain(3000..3600) {
            if let Some(plain) = plain_variant(id) {
                assert_eq!(own_game(id, 0x0000), own_game(id, plain), "{id}");
            }
        }
        // And an item listed as 0x0000 is of the same game once put right.
        for (name, id, right) in ITEM_VARIANTS {
            assert_eq!(own_game(id, 0x0000), own_game(id, right), "{name}");
        }
    }

    #[test]
    fn a_character_two_lists_number_differently_is_offered_once() {
        let named = |name: &str, id, variant| Character { name: name.into(), id, variant };
        // Dolphin's own first, then Cemu's and RPCS3's, as Giants on the Wii
        // gets them.
        let lists = vec![
            named("Tree Rex", 112, 0x1206),
            named("Tree Rex (Gnarly)", 112, 0x1602),
            named("Jet-Vac", 100, 0x1000),
            named("Dragonfire Cannon", 208, 0x1206),
            named("Terrabite (Sidekick)", 505, 0x0000),
            named("Tree Rex", 112, 0x0000),
            named("Jet Vac", 100, 0x0000),
            named("Hot Dog", 105, 0x0000),
            named("Dragonfire Cannon", 208, 0x0000),
            named("Whirlwind", 0, 0x0000),
        ];
        let offered: Vec<(u16, u16)> = offers(lists, Some(Game::Giants), Console::Wii)
            .iter()
            .map(|o| (o.character.id, o.character.variant))
            .collect();
        // Hot Dog, which Dolphin gave no answer for, is still there.
        assert_eq!(
            offered,
            [(112, 0x1206), (112, 0x1602), (100, 0x1000), (208, 0x1206), (505, 0), (105, 0), (0, 0)]
        );
    }

    #[test]
    fn a_figure_is_plain_under_either_number() {
        for (id, variant) in [(112, 0x1206), (100, 0x1000), (16, 0), (2004, 0x2000), (450, 0x3000), (3220, 0x4000), (3400, 0x4100), (540, 0x3000)] {
            assert!(is_plain(id, variant) && is_plain(id, 0), "{id}");
        }
        assert!(!is_plain(112, 0x1602), "Gnarly Tree Rex");
        assert!(!is_plain(100, 0x1206), "LightCore Jet-Vac");
        assert!(!is_plain(208, 0), "an item made with 0x0000 stays locked, so it isn't the right one");
        assert!(!is_plain(601, 0), "a Sensei");
    }

    #[test]
    fn a_game_reads_its_own_figures_and_older_ones_only() {
        let swap = Game::SwapForce;
        assert!(reads(swap, 0, 0x0000)); // Whirlwind
        assert!(reads(swap, 0, 0x2805)); // Horn Blast Whirlwind
        assert!(!reads(swap, 0, 0x3810)); // Eon's Elite Whirlwind, from Trap Team
        assert!(reads(swap, 3000, 0x2000)); // Scratch
        assert!(reads(swap, 505, 0x0000)); // Terrabite, a sidekick of Giants
        assert!(!reads(swap, 505, 0x3000)); // Terrabite, the Trap Team mini
        assert!(!reads(Game::Spyro, 505, 0x0000)); // Spyro's Adventure takes no sidekicks
        assert!(reads(Game::Giants, 505, 0x0000));
        assert!(!reads(swap, 450, 0x3000)); // Gusto
        assert!(!reads(swap, 230, 0x3000)); // Hand of Fate
        assert!(!reads(Game::Giants, 3000, 0x2000));
        assert!(reads(Game::SuperChargers, 3400, 0x4100)); // Fiesta
        assert!(reads(Game::TrapTeam, 450, 0x0000)); // Gusto
        assert!(!reads(Game::TrapTeam, 601, 0x0000)); // King Pen, an Imaginators Sensei
        assert!(!reads(Game::SuperChargers, 630, 0x0000)); // Crash Bandicoot, also Imaginators
    }

    #[test]
    fn a_name_cemu_garbled_is_put_back() {
        assert_eq!(repaired("Dragonâ€™s Peak"), "Dragon’s Peak");
        assert_eq!(repaired("Spyro"), "Spyro");
        assert_eq!(repaired("Pokémon"), "Pokémon");
        assert_eq!(repaired("Eon's Elite Spyro"), "Eon's Elite Spyro");
    }

    #[test]
    fn nintendos_figures_are_named_without_cemus_note() {
        assert_eq!(named("Hammer Slam Bowser (Nintendo Only)"), "Hammer Slam Bowser");
        assert_eq!(named("Dark Turbo Charge Donkey Kong (Nintendo Only)"), "Dark Turbo Charge Donkey Kong");
        assert_eq!(named("Clown Cruiser (Nintendo Only)"), "Clown Cruiser");
        assert_eq!(named("Dragonâ€™s Peak"), "Dragon’s Peak");
        assert_eq!(named("Spitfire"), "Spitfire");
        assert_eq!(named("(Nintendo Only) Spitfire"), "(Nintendo Only) Spitfire");
    }

    #[test]
    fn swap_force_reposes_are_the_third_series() {
        assert_eq!(series(0x2805), Some(3)); // Blizzard Chill
        assert_eq!(series(0x2c02), Some(3)); // Dark Mega Ram Spyro
        assert_eq!(series(0x1801), None); // Series 2 Spyro says it already
        assert_eq!(series(0x0000), None); // Spyro
        assert_eq!(series(0x2402), None); // Dark Blast Zone, new in SWAP Force
        assert_eq!(series(0x2206), None); // LightCore Smolderdash
    }

    #[test]
    fn the_game_is_told_by_its_title() {
        assert_eq!(game_from_title("Skylanders - Swap Force"), Some(Game::SwapForce));
        assert_eq!(game_from_title("Skylanders SWAP Force"), Some(Game::SwapForce));
        assert_eq!(game_from_title("Skylanders Spyro's Adventure"), Some(Game::Spyro));
        assert_eq!(game_from_title("Skylanders Giants"), Some(Game::Giants));
        assert_eq!(game_from_title("Skylanders: Trap Team"), Some(Game::TrapTeam));
        assert_eq!(game_from_title("Skylanders SuperChargers"), Some(Game::SuperChargers));
        assert_eq!(game_from_title("Skylanders: Imaginators"), Some(Game::Imaginators));
        assert_eq!(game_from_title("LittleBigPlanet 3"), None);
    }

    #[test]
    fn games_are_written_the_way_the_menu_reads_them() {
        let written = [
            Game::Spyro,
            Game::Giants,
            Game::SwapForce,
            Game::TrapTeam,
            Game::SuperChargers,
            Game::Imaginators,
        ]
        .map(|game| serde_json::to_value(game).unwrap());
        assert_eq!(written, ["spyro", "giants", "swapforce", "trapteam", "superchargers", "imaginators"]);
    }

    #[test]
    fn giants_trap_masters_minis_and_superchargers_are_told_by_their_id() {
        let giant = Some(Class::Giant);
        let master = Some(Class::TrapMaster);
        let mini = Some(Class::Mini);
        let supercharger = Some(Class::SuperCharger);
        assert_eq!(class(112), giant); // Tree Rex, and Gnarly Tree Rex
        assert_eq!(class(101), giant); // Swarm
        assert_eq!(class(114), giant); // Eye Brawl
        assert_eq!(class(100), None); // Jet Vac
        assert_eq!(class(113), None); // Shroomboom
        assert_eq!(class(450), master); // Gusto
        assert_eq!(class(451), master); // Thunderbolt
        assert_eq!(class(452), None); // Fling Kong
        assert_eq!(class(470), master); // Jawbreaker, and Legendary Jawbreaker
        assert_eq!(class(481), None); // Funny Bone
        assert_eq!(class(482), master); // Knight Light
        assert_eq!(class(483), None); // Spotlight
        assert_eq!(class(484), master); // Knight Mare
        assert_eq!(class(485), None); // Blackout
        assert_eq!(class(503), mini); // Spry
        assert_eq!(class(542), mini); // Mini Jini
        assert_eq!(class(108), None); // Pop Fizz
        assert_eq!(class(3400), supercharger); // Fiesta, and Frightful Fiesta
        assert_eq!(class(3406), supercharger); // Stormblade
        assert_eq!(class(3424), supercharger); // Hammer Slam Bowser
        assert_eq!(class(3428), supercharger); // Thrillipede
        assert_eq!(class(3403), None); // no figure
        assert_eq!(class(3220), None); // Jet Stream, a vehicle
        assert_eq!(class(3500), None); // Sky Trophy
        assert_eq!((3400..3500).filter(|&id| class(id) == supercharger).count(), 20);
        assert_eq!(serde_json::to_value(Class::SuperCharger).unwrap(), "supercharger");
        assert_eq!(serde_json::to_value(Class::TrapMaster).unwrap(), "trap_master");
    }

    #[test]
    fn swap_force_halves_are_told_apart() {
        assert_eq!(half(1000), Some(Half::Bottom)); // Boom Jet (Bottom)
        assert_eq!(half(2015), Some(Half::Top)); // Wash Buckler (Top)
        assert_eq!(half(3000), None); // Scratch, a whole figure
        assert_eq!(half(16), None); // Spyro
    }

    #[test]
    fn a_swapper_moves_as_its_bottom_half_does() {
        assert_eq!(movement(1000), Some(Movement::Rocket)); // Boom Jet (Bottom)
        assert_eq!(movement(1003), Some(Movement::Spin)); // Doom Stone (Bottom)
        assert_eq!(movement(1005), Some(Movement::Bounce)); // Fire Kraken (Bottom)
        assert_eq!(movement(1010), Some(Movement::Speed)); // Magna Charge (Bottom)
        assert_eq!(movement(1015), Some(Movement::Climb)); // Wash Buckler (Bottom)
        assert_eq!(movement(2000), None); // Boom Jet (Top)
        assert_eq!(movement(1016), None);
        assert_eq!(movement(16), None); // Spyro
        use Movement::*;
        for each in [Bounce, Climb, Dig, Rocket, Sneak, Speed, Spin, Teleport] {
            assert_eq!((1000..1016).filter(|&id| movement(id) == Some(each)).count(), 2, "{each:?}");
        }
    }

    #[test]
    fn traps_cemu_lists_wrongly_are_made_with_the_games_variant() {
        assert_eq!(game_variant("Tempest Timer", 212, 0x300D), 0x300E);
        assert_eq!(game_variant("Rune Rocket", 210, 0x3014), 0x3015);
        assert_eq!(game_variant("Tech Totem", 214, 0x3000), 0x3001);
        assert_eq!(game_variant("Banded Boulder", 216, 0x3000), 0x3004);
        assert_eq!(game_variant("Spinning Sandstorm", 216, 0x3013), 0x3012);
        assert_eq!(game_variant("Dark Dagger", 218, 0x3000), 0x3018);
        assert_eq!(game_variant("Shining Ship", 219, 0x3000), 0x3015);
        // The traps Cemu has right, and the seven once Cemu fixes its list.
        assert_eq!(game_variant("Breezy Bird", 212, 0x3003), 0x3003);
        assert_eq!(game_variant("Rock Hawk", 216, 0x3003), 0x3003);
        assert_eq!(game_variant("Tempest Timer", 212, 0x300E), 0x300E);
        // Another figure that happens to share an id and variant.
        assert_eq!(game_variant("Whirlwind", 216, 0x3000), 0x3000);
        let made = offers(
            vec![Character { name: "Tempest Timer".into(), id: 212, variant: 0x300D }],
            Some(Game::TrapTeam),
            Console::WiiU,
        );
        assert_eq!((made[0].character.id, made[0].character.variant), (212, 0x300E));
    }

    #[test]
    fn items_pieces_and_trophies_listed_with_0x0000_are_made_with_the_games() {
        assert_eq!(named("Series 2 Drill Seargeant"), "Series 2 Drill Sergeant");
        assert_eq!(game_variant("Sheep Wreck Island", 3300, 0x0000), 0x2000);
        assert_eq!(game_variant("Fiery Forge", 3302, 0x0000), 0x2206);
        assert_eq!(game_variant("Battle Hammer", 3200, 0x0000), 0x2000);
        assert_eq!(game_variant("UFO Hat", 3204, 0x0000), 0x2000);
        assert_eq!(game_variant("Dragonfire Cannon", 208, 0x0000), 0x1206);
        assert_eq!(game_variant("Hand of Fate", 230, 0x0000), 0x3000);
        assert_eq!(game_variant("Midnight Museum", 308, 0x0000), 0x3206);
        assert_eq!(game_variant("Kaos Trophy", 3503, 0x0000), 0x4000);
        // What the lists already have right stays as it is.
        assert_eq!(game_variant("Fiery Forge", 3302, 0x2206), 0x2206);
        assert_eq!(game_variant("Golden Dragonfire Cannon", 208, 0x1602), 0x1602);
        assert_eq!(game_variant("Legendary Hand of Fate", 230, 0x3403), 0x3403);
        assert_eq!(game_variant("Anvil Rain", 200, 0x0000), 0x0000);
        assert_eq!(game_variant("Dragon's Peak", 300, 0x0000), 0x0000);
        // Characters are left as listed.
        assert_eq!(game_variant("Whirlwind", 0, 0x0000), 0x0000);
        assert_eq!(game_variant("Gusto", 450, 0x0000), 0x0000);
        // Named right in every menu, where Cemu says "Unknown (3302 8710)".
        assert_eq!(unlisted_name(3302, 0x2206).as_deref(), Some("Fiery Forge"));
        assert_eq!(unlisted_name(3500, 0x4000).as_deref(), Some("Sky Trophy"));
        assert_eq!(unlisted_name(3302, 0x0000), None);
        let made = offers(
            vec![Character { name: "Tower of Time".into(), id: 3301, variant: 0x0000 }],
            Some(Game::SwapForce),
            Console::WiiU,
        );
        assert_eq!((made[0].character.id, made[0].character.variant), (3301, 0x2000));
        assert!(ITEM_VARIANTS.iter().all(|&(_, id, _)| matches!(kind(id), Kind::Item | Kind::Adventure | Kind::Trophy)));
    }

    #[test]
    fn three_trap_team_variants_cemu_lists_as_3805_are_made_with_the_games() {
        assert_eq!(game_variant("Tidal Wave Gill Grunt", 14, 0x3805), 0x3809);
        assert_eq!(game_variant("Sure Shot Shroomboom", 113, 0x3805), 0x3801);
        assert_eq!(game_variant("Hog Wild Fryno", 3004, 0x3805), 0x3801);
        // Their other variants, which the lists have right.
        assert_eq!(game_variant("Gill Grunt", 14, 0x0000), 0x0000);
        assert_eq!(game_variant("Anchors Away Gill Grunt", 14, 0x2805), 0x2805);
        assert_eq!(fixed_name(14, 0x3809), Some("Tidal Wave Gill Grunt"));
        assert_eq!(fixed_name(3004, 0x3801), Some("Hog Wild Fryno"));
        assert_eq!(fixed_name(14, 0x3805), None);
        // A figure kept from before, and one that was right all along.
        assert_eq!(right_variant(14, 0x3805), Some(0x3809));
        assert_eq!(right_variant(216, 0x3013), Some(0x3012));
        assert_eq!(right_variant(3302, 0x0000), Some(0x2206));
        assert_eq!(right_variant(14, 0x3809), None);
        assert_eq!(right_variant(212, 0x3003), None);
    }

    #[test]
    fn a_trap_made_with_the_games_variant_is_named() {
        assert_eq!(fixed_name(212, 0x300E), Some("Tempest Timer"));
        assert_eq!(fixed_name(210, 0x3015), Some("Rune Rocket"));
        assert_eq!(fixed_name(219, 0x3015), Some("Shining Ship"));
        // The variant the emulators list, and a trap they have right.
        assert_eq!(fixed_name(212, 0x300D), None);
        assert_eq!(fixed_name(212, 0x3003), None);
    }

    #[test]
    fn only_skylanders_games_have_a_portal() {
        assert!(is_skylanders("Skylanders SWAP Force"));
        assert!(is_skylanders("Skylanders Giants"));
        assert!(!is_skylanders("LittleBigPlanet 3"));
    }

    #[test]
    fn the_portal_menu_works_in_the_games_played_with_on_each_console() {
        assert!(has_portal_menu(Console::Ps3, "Skylanders: Spyro's Adventure"));
        assert!(has_portal_menu(Console::Ps3, "Skylanders Giants™"));
        assert!(has_portal_menu(Console::Ps3, "Skylanders SWAP Force"));
        assert!(has_portal_menu(Console::Ps3, "Skylanders Trap Team"));
        assert!(has_portal_menu(Console::WiiU, "Skylanders: Swap Force"));
        assert!(has_portal_menu(Console::WiiU, "Skylanders - Trap Team"));
        assert!(has_portal_menu(Console::WiiU, "Skylanders SuperChargers"));
        assert!(has_portal_menu(Console::WiiU, "Skylanders: SuperChargers"));
        assert!(has_portal_menu(Console::WiiU, "Skylanders Imaginators"));
        assert!(has_portal_menu(Console::WiiU, "Skylanders: Imaginators"));
        assert!(has_portal_menu(Console::Wii, "Skylanders Spyro's Adventure"));
        assert!(has_portal_menu(Console::WiiU, "Skylanders Spyro's Adventure"), "untested, sold in Japan only");

        assert!(has_portal_menu(Console::WiiU, "Skylanders: Giants"), "untested");
        assert!(has_portal_menu(Console::Wii, "Skylanders SuperChargers Racing"), "untested");
        assert!(!has_portal_menu(Console::N3ds, "Skylanders Giants"), "no portal in Azahar");
        assert!(!has_portal_menu(Console::GameCube, "Skylanders Spyro's Adventure"), "no such release");
        assert!(!has_portal_menu(Console::Ps3, "Giants: Citizen Kabuto"), "not a Skylanders game");
    }

    #[test]
    fn every_version_is_in_the_table_once_and_offered() {
        let mut seen = std::collections::HashSet::new();
        assert!(MENUS.iter().all(|&(console, game, _)| seen.insert((console.short(), game.name()))));
        for (console, game, menu) in MENUS {
            assert!(has_portal_menu(console, game.name()), "{console:?} {game:?}");
            assert_eq!(menu_untried(console, game.name()), menu == Menu::Untried, "{console:?} {game:?}");
        }
        for (console, game) in [
            (Console::Ps3, Game::SuperChargers),
            (Console::Ps3, Game::Imaginators),
            (Console::Wii, Game::SwapForce),
            (Console::Wii, Game::TrapTeam),
            (Console::Wii, Game::SuperChargers),
        ] {
            assert!(menu_untried(console, game.name()), "nobody has played {console:?} {game:?} with the menu");
        }
    }

    #[test]
    fn game_modes_fit_every_game_but_the_one_of_races() {
        assert!(!has_game_modes(Console::Wii, "Skylanders SuperChargers Racing"));
        assert!(has_game_modes(Console::WiiU, "Skylanders SuperChargers"));
        assert!(has_game_modes(Console::Wii, "Skylanders Giants"));
        assert!(!has_game_modes(Console::Ps3, "Giants: Citizen Kabuto"), "not a Skylanders game");
    }

    #[test]
    fn a_trap_is_offered_by_the_name_on_its_box() {
        let list = vec![
            Character { name: "Air Hourglass".into(), id: 212, variant: 0x300E },
            Character { name: "Whirlwind".into(), id: 0, variant: 0 },
        ];
        let offered = offers(list, Some(Game::TrapTeam), Console::Wii);
        let names: Vec<_> = offered.iter().map(|each| each.character.name.as_str()).collect();
        assert_eq!(names, ["Tempest Timer", "Whirlwind"]);
    }

    #[test]
    fn the_wiis_later_games_share_the_whole_list() {
        for game in [Game::SwapForce, Game::TrapTeam, Game::SuperChargers] {
            assert_eq!(characters_file_for(Console::Wii, Some(game)), WII_WHOLE_LIST);
            assert_eq!(characters_file_for(Console::WiiU, Some(game)), "characters-wiiu.json");
        }
        assert_eq!(characters_file_for(Console::Wii, Some(Game::Giants)), "characters-wii-giants.json");
        assert_eq!(characters_file_for(Console::Wii, Some(Game::Spyro)), "characters-wii.json");
        assert_eq!(characters_file_for(Console::Wii, None), "characters-wii.json");
    }

    #[test]
    fn racing_leaves_out_the_tablets_figures() {
        let list = vec![
            Character { name: "Hot Streak".into(), id: 3224, variant: 0x4000 },
            Character { name: "Hot Streak (Instant)".into(), id: 3224, variant: 0x450F },
            Character { name: "Hot Streak (Event Exclusive)".into(), id: 3224, variant: 0x4004 },
            Character { name: "Hot Streak (Golden)".into(), id: 3224, variant: 0x441E },
        ];
        let made = |console| -> Vec<u16> {
            offers(list.clone(), Some(Game::SuperChargers), console).iter().map(|o| o.character.variant).collect()
        };
        assert_eq!(made(Console::Wii), [0x4000, 0x441E]);
        assert_eq!(made(Console::Ps3).len(), 4);
    }

    #[test]
    fn titles_are_read_whatever_their_case() {
        assert!(has_portal_menu(Console::WiiU, "SKYLANDERS SWAP FORCE"));
        assert!(has_portal_menu(Console::WiiU, "Skylanders Trap Team™"));
        assert!(has_portal_menu(Console::Ps3, "skylanders giants"));
    }

    #[test]
    fn the_portal_menu_is_offered_only_where_the_emulator_fills_the_portal() {
        let portal = Features { portal: true, ..Features::default() };
        let none = Features::default();

        assert!(offers_portal_menu(portal, Console::Ps3, "Skylanders Giants"));
        assert!(offers_portal_menu(portal, Console::WiiU, "Skylanders SWAP Force"));
        assert!(!offers_portal_menu(none, Console::Ps3, "Skylanders Giants"));
        assert!(!offers_portal_menu(portal, Console::N3ds, "Skylanders SuperChargers"));
        assert!(!offers_portal_menu(portal, Console::WiiU, "Mario Kart 8"));
    }

    #[test]
    fn a_game_without_the_menu_names_every_version_it_was_played_in() {
        use Console::*;
        let elsewhere = |console, title| portal_menu_elsewhere(console, title);
        assert_eq!(elsewhere(N3ds, "Skylanders SuperChargers™"), Some(vec![WiiU]));
        assert_eq!(elsewhere(N3ds, "Skylanders Giants"), Some(vec![Ps3]), "nobody has tried the others");
        assert_eq!(elsewhere(N3ds, "Skylanders SWAP Force"), Some(vec![Ps3, WiiU]));
        assert_eq!(elsewhere(Wii, "Skylanders Giants"), None);
        assert_eq!(elsewhere(WiiU, "Skylanders Giants"), None);
        assert_eq!(elsewhere(Ps3, "Skylanders Battlecast"), Some(vec![]), "a game Omoio can't tell");

        // Where the menu works, or there is no portal, there is nothing to say.
        assert_eq!(elsewhere(Ps3, "Skylanders Trap Team"), None);
        assert_eq!(elsewhere(Ps3, "Skylanders Spyro's Adventure"), None);
        assert_eq!(elsewhere(WiiU, "Skylanders Imaginators"), None);
        assert_eq!(elsewhere(Wii, "Skylanders Spyro's Adventure"), None);
        assert_eq!(elsewhere(WiiU, "Skylanders: Spyro's Adventure"), None);
        assert_eq!(elsewhere(Ps3, "LittleBigPlanet 3"), None);
    }

    #[test]
    fn a_wii_u_skylanders_game_is_known_by_its_title_id_whatever_its_name() {
        let japanese = "スカイランダーズ　スパイロの大冒険";
        assert_eq!(
            english_name(Console::WiiU, "0005000010142D00", japanese),
            Some("Skylanders Spyro's Adventure")
        );
        assert_eq!(english_name(Console::WiiU, "0005000010142d00", ""), Some("Skylanders Spyro's Adventure"));
        // A name that says neither "Skylanders" nor the game is replaced too.
        assert_eq!(
            english_name(Console::WiiU, "0005000010142D00", "Spyro's Adventure (English)"),
            Some("Skylanders Spyro's Adventure")
        );
        // One that says it is kept, and so is every other game.
        assert_eq!(english_name(Console::WiiU, "0005000010142D00", "Skylanders: Spyro's Adventure"), None);
        assert_eq!(english_name(Console::WiiU, "0005000010181F00", "Skylanders Trap Team"), None);
        assert_eq!(english_name(Console::WiiU, "0005000010181F00", "SKYLANDERS"), Some("Skylanders Trap Team"));
        assert_eq!(english_name(Console::WiiU, "0005000010145D00", japanese), None, "not Skylanders");
        assert_eq!(english_name(Console::Wii, "0005000010142D00", japanese), None, "a Wii U id only");
        assert!(has_portal_menu(Console::WiiU, english_name(Console::WiiU, "0005000010142D00", japanese).unwrap()));
    }

    #[test]
    fn the_japanese_ps3_disc_has_its_portal_whatever_its_name() {
        let name = english_name(Console::Ps3, "BLJM61044", "スカイランダーズ スパイロの大冒険").unwrap();
        assert_eq!(name, "Skylanders Spyro's Adventure");
        assert!(has_portal_menu(Console::Ps3, name));
        assert_eq!(english_name(Console::Ps3, "BLJM61044", "Skylanders: Spyro's Adventure"), None);
        assert_eq!(english_name(Console::Ps3, "BLES02055", "Skylanders Trap Team"), None);
        assert_eq!(english_name(Console::Ps3, "BCES00850", "LittleBigPlanet 2"), None);
    }

    #[test]
    fn a_wii_u_skylanders_disc_is_known_by_its_product_code_whatever_its_file_is_called() {
        let japanese = "スカイランダーズ　スパイロの大冒険";
        assert_eq!(disc_english_name("AS7J", japanese), Some("Skylanders Spyro's Adventure"));
        assert_eq!(disc_english_name("as7j", "game"), Some("Skylanders Spyro's Adventure"));
        assert_eq!(disc_english_name("BK7P", "Skylanders_Trap_Team"), Some("Skylanders Trap Team"));
        // A name that says the game is kept, and so is every other disc.
        assert_eq!(disc_english_name("BK7P", "Skylanders - Trap Team"), None);
        assert_eq!(disc_english_name("ASFP", "Skylanders - Swap Force"), None);
        assert_eq!(disc_english_name("ARKE", japanese), None, "not Skylanders");
        // A game has a disc for each release known by title id at most, so a
        // code given the wrong game shows.
        for (code, game) in WII_U_DISCS {
            assert!(code.len() == 4 && code.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()), "{code}");
            let discs = WII_U_DISCS.iter().filter(|(_, other)| *other == game).count();
            let releases = WII_U.iter().filter(|(_, other)| *other == game).count();
            assert!(discs <= releases, "{code}: {game:?}");
        }
    }

    #[test]
    fn the_game_page_says_where_the_menu_works() {
        assert_eq!(
            portal_menu_note(Console::N3ds, "Skylanders SuperChargers").as_deref(),
            Some("The portal menu doesn't work in this version yet. It works in the Wii U version.")
        );
        assert_eq!(
            portal_menu_note(Console::N3ds, "Skylanders SWAP Force").as_deref(),
            Some("The portal menu doesn't work in this version yet. It works in the PS3 and Wii U versions.")
        );
        assert_eq!(
            portal_menu_note(Console::Ps3, "Skylanders Battlecast").as_deref(),
            Some("The portal menu doesn't work in this game yet.")
        );
        assert_eq!(portal_menu_note(Console::WiiU, "Skylanders SuperChargers"), None);
        assert_eq!(
            portal_menu_note(Console::WiiU, "Skylanders: Giants").as_deref(),
            Some(
                "Nobody has tested the portal menu in this version yet. Tell us how it goes. \
                 Only player 1 can play it on the Wii U for now. Two can play the PS3 version."
            )
        );
        for (console, title) in [
            (Console::WiiU, "Skylanders Spyro's Adventure"),
            (Console::Wii, "Skylanders Giants"),
            (Console::Wii, "Skylanders SWAP Force"),
            (Console::Wii, "Skylanders Trap Team"),
            (Console::Wii, "Skylanders SuperChargers Racing"),
            (Console::Ps3, "Skylanders SuperChargers"),
        ] {
            assert_eq!(
                portal_menu_note(console, title).as_deref(),
                Some("Nobody has tested the portal menu in this version yet. Tell us how it goes."),
                "{console:?} {title}"
            );
        }
        assert_eq!(
            portal_menu_note(Console::Ps3, "Skylanders Imaginators").as_deref(),
            Some(
                "Nobody has tested the portal menu in this version yet. Tell us how it goes. \
                 Play it with Skylanders from the earlier games. \
                 Nobody knows yet whether the story starts without a Creation Crystal."
            )
        );
        assert_eq!(portal_menu_note(Console::Wii, "Skylanders Spyro's Adventure"), None);
        assert_eq!(portal_menu_note(Console::WiiU, "Mario Kart 8"), None);
        assert_eq!(
            versions(&[Console::Ps3, Console::WiiU, Console::Wii]),
            "the PS3, Wii U and Wii versions"
        );
    }

    #[test]
    fn the_menu_key_shows_the_game_pages_line_where_the_menu_isnt_offered() {
        let portal = Features { portal: true, ..Features::default() };
        assert_eq!(
            menu_note(portal, Console::N3ds, "Skylanders SWAP Force").as_deref(),
            Some("The portal menu doesn't work in this version yet. It works in the PS3 and Wii U versions.")
        );
        assert_eq!(
            menu_note(portal, Console::N3ds, "Skylanders SuperChargers").as_deref(),
            Some("The portal menu doesn't work in this version yet. It works in the Wii U version.")
        );
        // An emulator that can't fill the portal has no menu to offer either.
        assert_eq!(
            menu_note(Features::default(), Console::Ps3, "Skylanders Giants").as_deref(),
            Some("The portal menu doesn't work in this game yet.")
        );
        // Where the menu works nothing changes, and outside Skylanders the
        // key does nothing.
        assert_eq!(menu_note(portal, Console::Wii, "Skylanders Spyro's Adventure"), None);
        assert_eq!(menu_note(portal, Console::WiiU, "Skylanders SWAP Force"), None);
        assert_eq!(menu_note(portal, Console::WiiU, "Skylanders Giants"), None);
        for (console, title) in [
            (Console::Wii, "Skylanders Giants"),
            (Console::Wii, "Skylanders SWAP Force"),
            (Console::Wii, "Skylanders Trap Team"),
            (Console::Wii, "Skylanders SuperChargers Racing"),
            (Console::Ps3, "Skylanders SuperChargers"),
            (Console::Ps3, "Skylanders Imaginators"),
        ] {
            assert_eq!(menu_note(portal, console, title), None, "{console:?} {title}");
        }
        assert_eq!(menu_note(portal, Console::WiiU, "Mario Kart 8"), None);
        // A name that doesn't say which game keeps the menu with every figure.
        assert_eq!(menu_note(portal, Console::WiiU, "Skylanders_Trap_Team"), None);
    }

    #[test]
    fn the_menu_gets_what_the_game_reads_with_its_element() {
        let list = vec![
            Character { name: "Whirlwind".into(), id: 0, variant: 0 },
            Character { name: "Gusto".into(), id: 450, variant: 0x3000 },
        ];
        let offered = offers(list.clone(), Some(Game::SwapForce), Console::Ps3);
        assert_eq!(offered.len(), 1);
        let json = serde_json::to_value(&offered[0]).unwrap();
        assert_eq!(json["name"], "Whirlwind");
        assert_eq!(json["element"], "air");
        assert_eq!(json["kind"], "character");
        assert_eq!(offers(list, None, Console::Ps3).len(), 2);
    }

    #[test]
    fn nintendos_figures_are_offered_on_nintendos_consoles_only() {
        let list = vec![
            Character { name: "Hammer Slam Bowser (Nintendo Only)".into(), id: 3424, variant: 0 },
            Character { name: "Dark Turbo Charge Donkey Kong (Nintendo Only)".into(), id: 3423, variant: 0x4502 },
            Character { name: "Clown Cruiser (Nintendo Only)".into(), id: 3233, variant: 0 },
            Character { name: "Dark Barrel Blaster (Nintendo Only)".into(), id: 3240, variant: 0x4402 },
            Character { name: "Spitfire".into(), id: 3412, variant: 0 },
        ];
        let names = |console| -> Vec<String> {
            offers(list.clone(), Some(Game::SuperChargers), console)
                .into_iter()
                .map(|offer| offer.character.name)
                .collect()
        };
        assert_eq!(names(Console::Ps3), ["Spitfire"]);
        assert_eq!(names(Console::Wii), names(Console::WiiU), "SuperChargers Racing takes them too");
        assert_eq!(
            names(Console::WiiU),
            [
                "Hammer Slam Bowser",
                "Dark Turbo Charge Donkey Kong",
                "Clown Cruiser",
                "Dark Barrel Blaster",
                "Spitfire"
            ]
        );
        assert_eq!(offers(list, None, Console::Ps3).len(), 1, "whatever the game");
    }

    #[test]
    fn a_vehicle_and_its_supercharger_are_offered_as_partners() {
        let list = vec![
            Character { name: "Dark Hot Streak".into(), id: 3224, variant: 0x4402 },
            Character { name: "Dark Spitfire".into(), id: 3412, variant: 0x4502 },
            Character { name: "Sea Trophy".into(), id: 3502, variant: 0 },
            Character { name: "Whirlwind".into(), id: 0, variant: 0 },
        ];
        let json = serde_json::to_value(offers(list, Some(Game::SuperChargers), Console::Ps3)).unwrap();
        assert_eq!(json[0]["kind"], "vehicle");
        assert_eq!(json[0]["terrain"], "land");
        assert_eq!(json[0]["partner"], 3412);
        assert_eq!(json[1]["class"], "supercharger");
        assert!(json[1]["terrain"].is_null(), "a SuperCharger goes by its vehicle's");
        assert_eq!(json[1]["partner"], 3224);
        assert_eq!(json[2]["terrain"], "sea");
        assert!(json[2]["partner"].is_null());
        assert_eq!(json[2]["unlocks"]["villains"][0], "Golden Queen");
        assert_eq!(json[2]["unlocks"]["tracks"][1], "The Golden Temple");
        assert!(json[3]["terrain"].is_null() && json[3]["partner"].is_null());
        assert!(json[0].get("unlocks").is_none() && json[3].get("unlocks").is_none(), "only a trophy has it");
    }

    #[test]
    fn senseis_and_crystals_are_sorted_by_their_element_and_kind() {
        assert_eq!(element(601), Some(Element::Water)); // King Pen
        assert_eq!(element(627), Some(Element::Kaos)); // Kaos
        assert_eq!(element(631), Some(Element::Tech)); // Dr. Neo Cortex
        assert_eq!(element(680), Some(Element::Magic)); // a Magic Creation Crystal
        assert_eq!(element(689), Some(Element::Light));
        assert_eq!(element(600), None);
        assert_eq!(kind(601), Kind::Character);
        assert_eq!(kind(685), Kind::Crystal);
        assert_eq!(class(601), Some(Class::Sensei));
        assert_eq!(class(610), Some(Class::VillainSensei)); // Dr. Krankcase
        assert_eq!(class(680), None);
        assert!(reads(Game::Imaginators, 680, 0x5208));
        assert!(reads(Game::Imaginators, 3400, 0x4100), "and every older figure");
        assert!(!reads(Game::SuperChargers, 680, 0x5208));
        assert!(!reads(Game::SuperChargers, 601, 0x5000));
    }

    #[test]
    fn a_sensei_is_made_with_the_variant_real_ones_carry() {
        assert_eq!(game_variant("King Pen", 601, 0x0000), 0x5000);
        assert_eq!(game_variant("King Pen", 601, 0x5000), 0x5000);
        assert_eq!(game_variant("Whirlwind", 0, 0x0000), 0x0000);
        assert_eq!(fixed_name(601, 0x5000), Some("King Pen"));
        assert_eq!(fixed_name(631, 0x5000), Some("Dr. Neo Cortex"));
        assert_eq!(fixed_name(601, 0x0000), None, "Cemu names that one itself");
    }

    #[test]
    fn a_figure_no_list_names_is_named() {
        assert_eq!(unlisted_name(680, 0x5208).as_deref(), Some("Magic Lantern Crystal"));
        assert_eq!(unlisted_name(689, 0x5616).as_deref(), Some("Legendary Light Fanged Crystal"));
        assert_eq!(unlisted_name(601, 0x5000).as_deref(), Some("King Pen"));
        assert_eq!(unlisted_name(212, 0x300E).as_deref(), Some("Tempest Timer"));
        assert_eq!(unlisted_name(682, 0x5212), None, "Air Acorn was never sold");
        assert_eq!(unlisted_name(16, 0x0000), None);
        // Lent for a duel, which Cemu's list has without a variant.
        assert_eq!(unlisted_name(2013, 0x2000).as_deref(), Some("Rattle Shake (Top)"));
        assert_eq!(unlisted_name(1013, 0x2000).as_deref(), Some("Rattle Shake (Bottom)"));
        assert_eq!(unlisted_name(112, 0x1206).as_deref(), Some("Tree Rex"));
        assert_eq!(unlisted_name(112, 0x2000), None);
        // Tree Rex and Pop Fizz as RPCS3 and Cemu make them.
        assert_eq!(unlisted_name(112, 0x0000).as_deref(), Some("Tree Rex"));
        assert_eq!(unlisted_name(108, 0x0000).as_deref(), Some("Pop Fizz"));
        assert_eq!(unlisted_name(999, 0x0000), None);
        assert_eq!(unlisted_name(999, 0x2000), None);
    }

    #[test]
    fn older_games_are_offered_what_they_were_before_imaginators() {
        let list = vec![
            Character { name: "Whirlwind".into(), id: 0, variant: 0 },
            Character { name: "Tempest Timer".into(), id: 212, variant: 0x300D },
            Character { name: "Gusto".into(), id: 450, variant: 0x3000 },
            Character { name: "Dark Hot Streak".into(), id: 3224, variant: 0x4402 },
            Character { name: "Hammer Slam Bowser (Nintendo Only)".into(), id: 3424, variant: 0 },
            Character { name: "King Pen".into(), id: 601, variant: 0 },
            Character { name: "Crash Bandicoot".into(), id: 630, variant: 0 },
        ];
        let made = |game, console| -> Vec<String> {
            offers(list.clone(), Some(game), console)
                .into_iter()
                .map(|offer| format!("{} {} {:#06X}", offer.character.name, offer.character.id, offer.character.variant))
                .collect()
        };
        let trap_team = ["Whirlwind 0 0x0000", "Tempest Timer 212 0x300E", "Gusto 450 0x3000"];
        assert_eq!(made(Game::TrapTeam, Console::WiiU), trap_team);
        assert_eq!(made(Game::TrapTeam, Console::Ps3), trap_team);
        let superchargers = [&trap_team[..], &["Dark Hot Streak 3224 0x4402"][..]].concat();
        assert_eq!(made(Game::SuperChargers, Console::Ps3), superchargers);
        let wii_u = [&superchargers[..], &["Hammer Slam Bowser 3424 0x0000"][..]].concat();
        assert_eq!(made(Game::SuperChargers, Console::WiiU), wii_u);

        for game in [Game::TrapTeam, Game::SuperChargers] {
            let json = serde_json::to_value(offers(list.clone(), Some(game), Console::WiiU)).unwrap();
            for offer in json.as_array().unwrap() {
                assert!(offer["battle_class"].is_null() && offer["casing"].is_null(), "{offer}");
            }
        }
    }

    /// A friend's Omoio makes its offers of the host's, and asks for one by
    /// the numbers it has then.
    #[test]
    fn offers_made_of_offers_have_the_same_numbers() {
        let listed = WRONG_VARIANTS.iter().map(|&(name, id, variant, _)| Character { name: name.to_string(), id, variant });
        let items = ITEM_VARIANTS.iter().map(|&(name, id, _)| Character { name: name.to_string(), id, variant: 0 });
        let list = editions::completed(listed.chain(items).collect(), None);
        for console in [Console::Ps3, Console::WiiU, Console::Wii] {
            for game in [Game::Spyro, Game::Giants, Game::SwapForce, Game::TrapTeam, Game::SuperChargers, Game::Imaginators] {
                let numbers = |offers: &[Offer]| offers.iter().map(|offer| (offer.character.id, offer.character.variant)).collect::<Vec<_>>();
                let hosts = offers(list.clone(), Some(game), console);
                let friends = offers(hosts.iter().map(|offer| offer.character.clone()).collect(), Some(game), console);
                assert_eq!(numbers(&hosts), numbers(&friends), "{game:?} on {console:?}");
            }
        }
    }
}
