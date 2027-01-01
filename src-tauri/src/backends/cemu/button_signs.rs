//! Shows a player's own buttons where a game has a picture of the Wii U's.
//!
//! The pictures a game has of its buttons are a few in its memory: the
//! letters' sheets, the title screen's button and the sign over a person. The
//! build of Cemu made for Omoio can show another picture in the place of one,
//! known by its fingerprint, while the game's memory stays as it is. Omoio
//! knows only numbers about a game's pictures (`GAMES`): their fingerprints,
//! sizes and where each button sits in them. The pictures themselves come
//! from the player's own game: the first time one starts, Cemu saves those on
//! the list, and no others, to a folder of Omoio's on this PC. Omoio paints
//! its own symbols (core/button_symbols.rs) into a copy and has Cemu show it.
//! Nothing of that leaves the PC or comes with Omoio.
//!
//! All of it is asked over the portal server's connection (portal.rs), a line
//! each, answered "ok" with more after it or "error" and why:
//!
//! - `icons`: whether it shows any. A Cemu without this has no such command.
//! - `icons <file>`: show the set in the file (`gx2::set`).
//! - `icons save <folder> <fingerprint>,<fingerprint>...`: save those
//!   pictures, each as `<fingerprint>.tex` (`gx2::Texture::read`), at once
//!   when the game has it loaded and else the next time it is.
//!
//! It happens beside the game, on a thread of its own. Whatever fails, the
//! game runs on and shows the Wii U's buttons.
//!
//! Read in Skylanders Trap Team's European disc while it ran, 1 January 2027.
//! The American disc hasn't been here: the same pictures are looked for in
//! it, and when they aren't found the game keeps its own.

use super::gx2::{self, Texture};
use crate::backends::portal_ipc::{Failed, Server};
use crate::core::button_symbols::{symbol, Colour, RIM};
use crate::core::files;
use crate::core::game_buttons::{inputs, stick_symbol_name, symbol_name, Action, Actions, ButtonPictures};
use crate::core::pad_layout::Player;
use crate::process_watch::Watched;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// A box in a picture: its left and top edge and the first pixel past its
/// right and bottom edge.
type Area = [usize; 4];

/// What is drawn in a picture of the game's.
#[derive(Debug)]
enum Drawn {
    /// The letters' two sheets, one of shapes and one of colours, with the
    /// buttons among them. A shape's fill is in red, its outline in green and
    /// its shadow in blue. Each button's box is given in the colours, and is
    /// `lower` further down in the shapes.
    Letters { shapes: u64, colours: u64, lower: usize, buttons: &'static [(Spot, Area)] },
    /// A button alone, kept upside down.
    Button { picture: u64, place: &'static str },
    /// A light plate with the button's letters in dark, kept mirrored. The
    /// letters are somewhere in `cleared`, and ours go in `written`.
    Plate { picture: u64, place: &'static str, cleared: Area, written: Area },
}

/// What a button in the sheets stands for.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Spot {
    Button(&'static str),
    /// A whole stick, its ways in the order up, left, down, right.
    Stick([&'static str; 4]),
}

/// What is known of a picture before it is taken for the one meant.
#[derive(Debug)]
struct Known {
    fingerprint: u64,
    width: u32,
    height: u32,
    format: u32,
    levels: usize,
}

/// A game whose buttons Omoio knows.
struct Game {
    title_ids: &'static [&'static str],
    actions: Actions,
    pictures: &'static [Known],
    drawn: &'static [Drawn],
}

const LEFT_STICK: [&str; 4] = ["LS Y+", "LS X-", "LS Y-", "LS X+"];
const RIGHT_STICK: [&str; 4] = ["RS Y+", "RS X-", "RS Y-", "RS X+"];

const SHAPES: u64 = 0x968c_eaa2_0bc4_46e6;
const COLOURS: u64 = 0x0e17_7a5f_02ca_d580;
/// The title turns between two pictures of A, a small letter and a large.
const TITLE_SMALL_A: u64 = 0x4399_b80c_69b8_0a06;
const TITLE_LARGE_A: u64 = 0xa251_4907_33f5_c6fb;
const SIGN_ZR: u64 = 0x9f88_4c75_54ec_f5c5;

/// Skylanders Trap Team, European and American.
///
/// The game has one picture of A and one of B, and each does two jobs, so
/// each is one action here: with the two split, the game would show one of
/// them wrong. L and R do what X and A do in a fight.
const TRAP_TEAM: Game = Game {
    title_ids: &["0005000010181f00", "000500001017c600"],
    actions: Actions {
        players: 2,
        list: &[
            Action { id: "attack1", name: "Attack 1", button: "Y", places: &["West"] },
            Action { id: "attack2", name: "Attack 2 and confirm", button: "A", places: &["East"] },
            Action { id: "attack3", name: "Attack 3", button: "X", places: &["North"] },
            Action { id: "jump", name: "Jump and back", button: "B", places: &["South"] },
            Action { id: "interact", name: "Interact", button: "ZR", places: &["RT"] },
            Action { id: "swap", name: "Swap with villain", button: "ZL", places: &["LT"] },
            Action { id: "move", name: "Move", button: "Left stick", places: &LEFT_STICK },
            Action { id: "pause", name: "Pause", button: "Plus", places: &["Start"] },
            Action { id: "skylander", name: "Skylander menu", button: "Minus", places: &["Back"] },
        ],
        beside: &[("LB", "L"), ("RB", "R")],
    },
    pictures: &[
        Known { fingerprint: SHAPES, width: 1024, height: 862, format: gx2::RGB565, levels: 1 },
        Known { fingerprint: COLOURS, width: 1024, height: 252, format: gx2::RGB565, levels: 1 },
        Known { fingerprint: TITLE_SMALL_A, width: 43, height: 43, format: gx2::BC3, levels: 1 },
        Known { fingerprint: TITLE_LARGE_A, width: 64, height: 64, format: gx2::BC3, levels: 1 },
        Known { fingerprint: SIGN_ZR, width: 128, height: 128, format: gx2::BC1, levels: 3 },
    ],
    drawn: &[
        Drawn::Letters {
            shapes: SHAPES,
            colours: COLOURS,
            lower: 611,
            buttons: &[
                (Spot::Button("South"), [1, 0, 81, 80]),
                (Spot::Button("West"), [87, 1, 168, 81]),
                (Spot::Button("East"), [175, 0, 256, 81]),
                (Spot::Button("North"), [262, 1, 343, 81]),
                (Spot::Button("Up"), [353, 7, 419, 75]),
                (Spot::Button("Down"), [434, 8, 500, 76]),
                (Spot::Button("Right"), [512, 10, 578, 76]),
                (Spot::Button("Left"), [590, 8, 656, 76]),
                (Spot::Stick(LEFT_STICK), [669, 0, 750, 81]),
                (Spot::Stick(RIGHT_STICK), [757, 0, 838, 81]),
                (Spot::Button("Start"), [849, 0, 929, 81]),
                (Spot::Button("RT"), [0, 84, 89, 162]),
                (Spot::Button("LT"), [94, 84, 184, 162]),
                (Spot::Button("Back"), [189, 84, 269, 164]),
                (Spot::Button("RB"), [83, 187, 172, 231]),
                (Spot::Button("LB"), [173, 188, 262, 231]),
            ],
        },
        Drawn::Button { picture: TITLE_SMALL_A, place: "East" },
        Drawn::Button { picture: TITLE_LARGE_A, place: "East" },
        Drawn::Plate { picture: SIGN_ZR, place: "RT", cleared: [39, 44, 91, 108], written: [42, 47, 88, 93] },
    ],
};

const GAMES: [&Game; 1] = [&TRAP_TEAM];

/// What stands over a person in the dark ink of the game's own letters.
const DARK: Colour = [40, 44, 54];
const WHITE: Colour = [255, 255, 255];

fn known(title: &str, title_id: Option<&str>) -> Option<&'static Game> {
    use crate::core::figures::{game_from_title, Game::TrapTeam};
    GAMES.into_iter().find(|game| match title_id {
        Some(id) => game.title_ids.contains(&id),
        // A disc image's id is known only once Cemu has run it.
        None => game_from_title(title) == Some(TrapTeam),
    })
}

pub fn actions(title: &str, title_id: Option<&str>) -> Option<&'static Actions> {
    known(title, title_id).map(|game| &game.actions)
}

/// What each button in the game's pictures is to show, by place, as the
/// names of our symbols.
struct Names<'a> {
    player: &'a Player,
    family: &'a str,
    prints: &'a dyn Fn(&str) -> Option<char>,
    /// Whether the d-pad is taken from the stick (`controllers::seat_in`).
    stick_dpad: bool,
}

impl Names<'_> {
    fn of(&self, spot: Spot) -> String {
        let input = |place| inputs(self.player, place).first().copied().unwrap_or_default();
        match spot {
            Spot::Button(place) => {
                let place = if self.stick_dpad { super::controllers::dpad_from_stick(place) } else { place };
                symbol_name(self.family, input(place), self.prints)
            }
            Spot::Stick(places) => stick_symbol_name(self.family, places.map(input), self.prints),
        }
    }

    /// `None` for a button nothing is on, which then keeps the game's own.
    fn shown(&self, spot: Spot) -> Option<String> {
        let places = match spot {
            Spot::Button(place) => vec![place],
            Spot::Stick(places) => places.to_vec(),
        };
        places.iter().all(|place| !inputs(self.player, place).is_empty()).then(|| self.of(spot))
    }
}

/// A picture of the game's with what to put in it, as names, so two that
/// would come out the same are known without painting them.
type Plan = Vec<(&'static Drawn, Vec<(Spot, String)>)>;

fn plan(game: &Game, names: &Names) -> Plan {
    let drawn: &'static [Drawn] = game.drawn;
    drawn
        .iter()
        .map(|drawn| {
            let spots = match drawn {
                Drawn::Letters { buttons, .. } => buttons.iter().map(|(spot, _)| *spot).collect(),
                Drawn::Button { place, .. } | Drawn::Plate { place, .. } => vec![Spot::Button(place)],
            };
            (drawn, spots.into_iter().filter_map(|spot| Some((spot, names.shown(spot)?))).collect())
        })
        .collect()
}

/// The pictures of `plan` that can be made of the ones there are, each with
/// the fingerprint of the one it takes the place of.
fn paint(plan: &Plan, own: &BTreeMap<u64, Texture>) -> Vec<(u64, Texture)> {
    let mut out = Vec::new();
    for (drawn, names) in plan.iter().filter(|(_, names)| !names.is_empty()) {
        match drawn {
            Drawn::Letters { shapes, colours, lower, buttons } => {
                if let (Some(shape), Some(colour)) = (own.get(shapes), own.get(colours)) {
                    let (shape, colour) = letters(shape.clone(), colour.clone(), *lower, buttons, names);
                    out.extend([(*shapes, shape), (*colours, colour)]);
                }
            }
            Drawn::Button { picture, .. } => {
                out.extend(own.get(picture).map(|own| (*picture, button(own.clone(), &names[0].1))));
            }
            Drawn::Plate { picture, cleared, written, .. } => {
                out.extend(own.get(picture).map(|own| (*picture, on_plate(own.clone(), *cleared, *written, &names[0].1))));
            }
        }
    }
    out
}

fn letters(
    mut shapes: Texture,
    mut colours: Texture,
    lower: usize,
    buttons: &[(Spot, Area)],
    names: &[(Spot, String)],
) -> (Texture, Texture) {
    let (mut shape, mut colour) = (shapes.rows(0), colours.rows(0));
    let (shape_wide, colour_wide) = (shapes.width as usize, colours.width as usize);
    for ([left, top, right, bottom], name) in
        buttons.iter().filter_map(|(spot, area)| Some((area, &names.iter().find(|(of, _)| of == spot)?.1)))
    {
        let (wide, high) = (right - left, bottom - top);
        let square = wide * 4 < high * 5;
        // Room for the shadow, which falls three pixels down and right.
        let drawn = symbol(name, square).raster(wide - 5, high - 5);
        let solid = |x: usize, y: usize| match (x.checked_sub(1), y.checked_sub(1)) {
            (Some(x), Some(y)) if x < drawn.width && y < drawn.height => u32::from(drawn.covered[y * drawn.width + x]),
            _ => 0,
        };
        let shade = |x: usize, y: usize| {
            let under = (0..3).flat_map(|dy| (0..3).map(move |dx| (dx, dy)));
            // One pixel of blur around the spot three up and to the left.
            let all: u32 = under.filter_map(|(dx, dy)| Some(solid((x + dx).checked_sub(4)?, (y + dy).checked_sub(4)?))).sum();
            (all / 9) * (255 - solid(x, y)) / 255
        };
        for y in 0..high {
            for x in 0..wide {
                let at = ((top + lower + y) * shape_wide + left + x) * 2;
                shape[at..at + 2].copy_from_slice(&gx2::to_565([solid(x, y) as u8, 0, shade(x, y) as u8]));
                let inside = (1..=drawn.width).contains(&x) && (1..=drawn.height).contains(&y);
                let ink = if inside { drawn.colour[(y - 1) * drawn.width + x - 1] } else { RIM };
                let at = ((top + y) * colour_wide + left + x) * 2;
                colour[at..at + 2].copy_from_slice(&gx2::to_565(ink));
            }
        }
    }
    shapes.set_rows(0, &shape);
    colours.set_rows(0, &colour);
    (shapes, colours)
}

/// The pixels of one block of a picture `wide` by `high`, by its column and
/// row, those past the edge as `None`.
fn in_block(x: usize, y: usize, wide: usize, high: usize) -> [Option<usize>; 16] {
    std::array::from_fn(|at| {
        let (x, y) = (x * 4 + at % 4, y * 4 + at / 4);
        (x < wide && y < high).then_some(y * wide + x)
    })
}

fn button(mut picture: Texture, name: &str) -> Texture {
    for (at, level) in picture.levels.clone().iter().enumerate() {
        let drawn = symbol(name, level.width * 4 < level.height * 5).raster(level.width, level.height);
        // Upside down, as the game keeps it.
        let upside = |at: usize| (level.height - 1 - at / level.width) * level.width + at % level.width;
        let rows: Vec<u8> = (0..level.across * level.down)
            .flat_map(|block| {
                let pixels = in_block(block % level.across, block / level.across, level.width, level.height);
                let colours = pixels.map(|pixel| pixel.map_or(RIM, |pixel| drawn.colour[upside(pixel)]));
                let solid = pixels.map(|pixel| pixel.map_or(0, |pixel| drawn.covered[upside(pixel)]));
                gx2::to_bc3(&colours, &solid)
            })
            .collect();
        picture.set_rows(at, &rows);
    }
    picture
}

/// Only the blocks the letters were or are in are made again, so the rest of
/// the plate stays exactly the game's own.
fn on_plate(mut picture: Texture, cleared: Area, written: Area, name: &str) -> Texture {
    let [left, top, right, bottom] = written;
    let drawn = symbol(name, true).in_ink(DARK, right - left, bottom - top);
    let painted = |x: usize, y: usize| -> [u32; 3] {
        let within = (left..right).contains(&x) && (top..bottom).contains(&y);
        // Mirrored, as the game keeps it.
        let at = within.then(|| (y - top) * drawn.width + (right - 1 - x));
        let over = at.map_or(0, |at| u32::from(drawn.covered[at]));
        let ink = at.map_or(WHITE, |at| drawn.colour[at]);
        std::array::from_fn(|channel| (u32::from(WHITE[channel]) * (255 - over) + u32::from(ink[channel]) * over) / 255)
    };
    for (at, level) in picture.levels.clone().iter().enumerate() {
        let mut rows = picture.rows(at);
        let [x0, y0, x1, y1] = [cleared[0] >> at, cleared[1] >> at, cleared[2] >> at, cleared[3] >> at];
        for (place, block) in rows.as_chunks_mut::<8>().0.iter_mut().enumerate() {
            let mut colours = gx2::from_bc1(*block);
            let mut changed = false;
            for (colour, pixel) in colours.iter_mut().zip(in_block(place % level.across, place / level.across, level.width, level.height)) {
                let Some((x, y)) = pixel.map(|pixel| (pixel % level.width, pixel / level.width)) else { continue };
                if (x0..x1).contains(&x) && (y0..y1).contains(&y) {
                    // One pixel of a smaller level stands for a square of the
                    // largest.
                    let side = 1 << at;
                    let mut sum = [0u32; 3];
                    for (dx, dy) in (0..side * side).map(|one| (one % side, one / side)) {
                        let one = painted(x * side + dx, y * side + dy);
                        (0..3).for_each(|channel| sum[channel] += one[channel]);
                    }
                    *colour = sum.map(|all| (all / (side * side) as u32) as u8);
                    changed = true;
                }
            }
            if changed {
                *block = gx2::to_bc1(&colours, |_| true);
            }
        }
        picture.set_rows(at, &rows);
    }
    picture
}

/// Counts up when the same names would be painted another way, so a set made
/// before is made again.
const PAINTER: u32 = 1;

/// What a set is kept as: the same for the same symbols in the same pictures.
fn set_name(plan: &Plan, own: &BTreeMap<u64, Texture>) -> String {
    let mut all = format!("{PAINTER}");
    for (_, names) in plan {
        names.iter().for_each(|(spot, name)| all.push_str(&format!("|{spot:?}={name}")));
    }
    own.keys().for_each(|picture| all.push_str(&format!("|{picture:016x}")));
    format!("set-{:016x}.oicn", gx2::fingerprint(all.as_bytes()))
}

fn file_of(folder: &Path, picture: u64) -> PathBuf {
    folder.join(format!("{picture:016x}.tex"))
}

/// The pictures already saved for this game. One that isn't what its name
/// says, such as one Cemu hasn't finished writing, isn't there yet.
fn saved(game: &Game, folder: &Path, have: &mut BTreeMap<u64, Texture>) -> bool {
    let before = have.len();
    for known in game.pictures {
        if have.contains_key(&known.fingerprint) {
            continue;
        }
        let Some(read) = std::fs::read(file_of(folder, known.fingerprint)).ok().and_then(|file| Texture::read(&file)) else {
            continue;
        };
        let as_known = (read.width, read.height, read.format, read.levels.len())
            == (known.width, known.height, known.format, known.levels);
        if as_known && gx2::fingerprint(&read.image) == known.fingerprint {
            have.insert(known.fingerprint, read);
        }
    }
    have.len() > before
}

/// The set for `plan`, painted unless it is there from last time. Only the
/// last one is kept.
fn ready(plan: &Plan, own: &BTreeMap<u64, Texture>, folder: &Path) -> std::io::Result<PathBuf> {
    let name = set_name(plan, own);
    let file = folder.join(&name);
    if !file.is_file() {
        for old in std::fs::read_dir(folder)?.flatten().map(|entry| entry.path()) {
            if old.extension().is_some_and(|ending| ending == "oicn") {
                let _ = std::fs::remove_file(old);
            }
        }
        files::replace(&file, gx2::set(&paint(plan, own)))?;
    }
    Ok(file)
}

/// What earlier starts showed, kept beside the pictures.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Seen {
    /// The Cemu that last answered whether it can show other pictures, and
    /// what it said.
    cemu: Option<(String, bool)>,
    /// The games that ran without any of the pictures looked for, by their
    /// ids in the library: Cemu's id for a disc image isn't known at first.
    unknown: BTreeSet<String>,
}

fn home(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().data_dir().map_err(|e| e.to_string())?.join("Omoio").join("button-pictures"))
}

fn seen_file(home: &Path) -> PathBuf {
    home.join("seen.json")
}

fn note(home: &Path, change: impl FnOnce(&mut Seen)) {
    let file = seen_file(home);
    let mut seen: Seen = files::read_list(&file).unwrap_or_default();
    change(&mut seen);
    if let Ok(text) = serde_json::to_string(&seen) {
        let _ = files::replace(&file, text);
    }
}

/// What the game's pictures of its buttons will show the next time it starts,
/// or `None` for one Omoio knows no buttons of. They are kept by the library's
/// id, the only one that is the same from the first start on.
pub fn next_time(app: &AppHandle, title: &str, library_id: &str, title_id: Option<&str>) -> Option<ButtonPictures> {
    let game = known(title, title_id)?;
    let home = home(app).ok()?;
    let seen: Seen = files::read_list(&seen_file(&home)).unwrap_or_default();
    let installed = super::detect_version(app);
    let mut have = BTreeMap::new();
    saved(game, &home.join(library_id), &mut have);
    // The letters are in every menu and hint. The rest, such as a sign over a
    // person the player hasn't met, may come much later.
    let letters = game.drawn.iter().any(
        |drawn| matches!(drawn, Drawn::Letters { shapes, colours, .. } if have.contains_key(shapes) && have.contains_key(colours)),
    );
    Some(foreseen(&seen, installed.as_deref(), letters, library_id))
}

fn foreseen(seen: &Seen, installed: Option<&str>, letters: bool, library_id: &str) -> ButtonPictures {
    let can = match &seen.cemu {
        Some((cemu, can)) if Some(cemu.as_str()) == installed => *can,
        _ => super::release::shows_buttons(installed),
    };
    if !can {
        ButtonPictures::OtherEmulator
    } else if seen.unknown.contains(library_id) {
        ButtonPictures::OtherEdition
    } else if !letters {
        ButtonPictures::FirstStart
    } else {
        ButtonPictures::Yours
    }
}

/// How long after the game starts Cemu's server is waited for.
const ANSWER_WITHIN: Duration = Duration::from_secs(120);
const LOOK_AGAIN: Duration = Duration::from_millis(500);
/// How long a game runs before none of its pictures means they are others.
/// The letters are loaded before the title screen, which a slow PC has taken
/// minutes to reach the first time.
const SHOULD_BE_THERE: Duration = Duration::from_secs(300);

/// The Cemu just started, for showing the player's buttons in it.
pub struct Started {
    pub title: String,
    pub library_id: String,
    pub title_id: Option<String>,
    pub process: Watched,
    /// Whether player 1's d-pad is taken from the stick.
    pub stick_dpad: bool,
}

/// What the thread goes by, all of it read as the game starts.
struct Showing {
    game: &'static Game,
    started: Started,
    plan: Plan,
    home: PathBuf,
    version: Option<String>,
}

/// Shows player 1's buttons in the game just started, on a thread of its own
/// that ends when they are all shown or the game does.
pub fn show(app: &AppHandle, started: Started) {
    let title = started.title.clone();
    let own = move |why: String| crate::omoio_log::line(&format!("{title} shows its own buttons: {why}"));
    match to_show(app, started) {
        Ok(None) => {}
        Ok(Some(showing)) => {
            std::thread::spawn(move || showing.run().unwrap_or_else(own));
        }
        Err(why) => own(why),
    }
}

/// `None` for a game Omoio knows no buttons of.
fn to_show(app: &AppHandle, started: Started) -> Result<Option<Showing>, String> {
    let Some(game) = known(&started.title, started.title_id.as_deref()) else { return Ok(None) };
    let Some(first) = crate::game_buttons::shown_in_game(app, &started.library_id) else {
        return Err("the player chose so, or player 1 has no controller".to_string());
    };
    let names = Names { player: &first.player, family: &first.family, prints: &crate::game_buttons::prints, stick_dpad: started.stick_dpad };
    Ok(Some(Showing { game, plan: plan(game, &names), home: home(app)?, version: super::detect_version(app), started }))
}

impl Showing {
    fn run(self) -> Result<(), String> {
        let Showing { game, started, plan, home, version } = self;
        let folder = home.join(&started.library_id);
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let server = answering(&started.process)?;
        let can = can_show(&server, &|| started.process.running())?;
        if let Some(version) = version {
            note(&home, |seen| seen.cemu = Some((version, can)));
        }
        if !can {
            return Err("this Cemu can't show others".to_string());
        }
        serve(game, &plan, &folder, &server, &started.title, &|| started.process.running(), &|known| {
            let id = &started.library_id;
            note(&home, |seen| {
                if known {
                    seen.unknown.remove(id);
                } else {
                    seen.unknown.insert(id.clone());
                }
            });
        })
    }
}

/// The server of the Cemu that runs as `process`, once it answers.
fn answering(process: &Watched) -> Result<Server, String> {
    let since = Instant::now();
    while process.running() {
        if let Some(server) = super::portal::answered_late(process.pid) {
            return Ok(server);
        }
        if since.elapsed() >= ANSWER_WITHIN {
            return Err("Cemu didn't answer".to_string());
        }
        std::thread::sleep(LOOK_AGAIN);
    }
    Err("the game ended first".to_string())
}

/// The longest to wait before asking again.
const ASK_AGAIN: Duration = Duration::from_secs(10);

/// Asks until there is an answer or the game ends, and gives back why when
/// Cemu turns it down. Its server takes one connection at a time, so one
/// asked while another has it may hear nothing. Each of these commands can be
/// done twice without harm, as when only the answer was lost.
fn ask(server: &Server, command: &str, running: &dyn Fn() -> bool) -> Result<Result<(), String>, String> {
    let mut wait = LOOK_AGAIN;
    loop {
        match server.ask(command) {
            Ok(_) => return Ok(Ok(())),
            Err(Failed::Refused(why)) => return Ok(Err(why)),
            Err(why) if !running() => return Err(format!("the game ended first ({why:?})")),
            Err(_) => std::thread::sleep(wait),
        }
        wait = (wait * 2).min(ASK_AGAIN);
    }
}

/// Whether this Cemu can show other pictures.
fn can_show(server: &Server, running: &dyn Fn() -> bool) -> Result<bool, String> {
    Ok(ask(server, "icons", running)?.is_ok())
}

/// Has the server show what there are pictures for, and save the rest, shown
/// as they come. `known` is told whether the game has the pictures at all.
fn serve(
    game: &Game,
    plan: &Plan,
    folder: &Path,
    server: &Server,
    title: &str,
    running: &dyn Fn() -> bool,
    known: &dyn Fn(bool),
) -> Result<(), String> {
    let mut have = BTreeMap::new();
    saved(game, folder, &mut have);
    let missing: Vec<u64> =
        game.pictures.iter().map(|known| known.fingerprint).filter(|picture| !have.contains_key(picture)).collect();
    if !missing.is_empty() {
        for picture in &missing {
            // One that isn't whole would be in the way.
            let _ = std::fs::remove_file(file_of(folder, *picture));
        }
        let list: Vec<String> = missing.iter().map(|picture| format!("{picture:016x}")).collect();
        ask(server, &format!("icons save {} {}", folder.display(), list.join(",")), running)?
            .map_err(|why| format!("Cemu couldn't save the game's pictures: {why}"))?;
    }
    if !have.is_empty() {
        send(plan, &have, folder, server, title, running)?;
    }
    let since = Instant::now();
    let mut told = false;
    while have.len() < game.pictures.len() && running() {
        std::thread::sleep(LOOK_AGAIN);
        if saved(game, folder, &mut have) {
            send(plan, &have, folder, server, title, running)?;
        }
        if have.is_empty() && !told && since.elapsed() >= SHOULD_BE_THERE {
            told = true;
            known(false);
            crate::omoio_log::line(&format!("{title} shows its own buttons: its pictures of them aren't the ones Omoio knows"));
        }
    }
    if !have.is_empty() {
        known(true);
    }
    Ok(())
}

fn send(
    plan: &Plan,
    have: &BTreeMap<u64, Texture>,
    folder: &Path,
    server: &Server,
    title: &str,
    running: &dyn Fn() -> bool,
) -> Result<(), String> {
    let began = Instant::now();
    let set = ready(plan, have, folder).map_err(|why| format!("the pictures couldn't be written: {why}"))?;
    let made = began.elapsed();
    ask(server, &format!("icons {}", set.display()), running)?.map_err(|why| format!("Cemu turned the pictures down: {why}"))?;
    crate::omoio_log::line(&format!("{title} shows the player's buttons in {} of its pictures, ready in {} ms", have.len(), made.as_millis()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::game_buttons::{pick, put_back, Kept, Picked};
    use crate::core::pad_layout::Pad;
    use std::io::{BufRead, Write};
    use std::sync::{Arc, Mutex};

    /// A picture with nothing in it of any game, of the size a known one has.
    fn made_up(known: &Known) -> Texture {
        let (tiling, image, mips) = match (known.width, known.height) {
            (1024, 862) => (4, 1_769_472, 0),
            (1024, 252) => (4, 524_288, 0),
            (43, 43) | (64, 64) => (2, 4096, 0),
            _ => (4, 8192, 2560),
        };
        let bytes = |many: usize| (0..many).map(|at| (at * 7 + at / 640) as u8).collect();
        Texture::new(known.format, known.width, known.height, known.levels as u32, tiling, 0, bytes(image), bytes(mips)).unwrap()
    }

    fn all_made_up() -> BTreeMap<u64, Texture> {
        TRAP_TEAM.pictures.iter().map(|known| (known.fingerprint, made_up(known))).collect()
    }

    fn us(_: &str) -> Option<char> {
        None
    }

    fn plan_for(player: &Player, stick_dpad: bool) -> Plan {
        plan(&TRAP_TEAM, &Names { player, family: &player.pad.family, prints: &us, stick_dpad })
    }

    fn name_at(plan: &Plan, spot: Spot) -> &str {
        &plan[0].1.iter().find(|(of, _)| *of == spot).unwrap().1
    }

    #[test]
    fn both_discs_of_trap_team_are_known_and_no_other_game() {
        assert!(actions("Skylanders Trap Team", None).is_some(), "a disc image Cemu hasn't run yet");
        assert!(actions("Anything", Some("0005000010181f00")).is_some());
        assert!(actions("Anything", Some("000500001017c600")).is_some());
        assert!(actions("Skylanders SWAP Force", None).is_none());
        assert!(actions("Skylanders Trap Team", Some("0005000010142d00")).is_none());
    }

    #[test]
    fn every_action_is_on_the_button_it_says() {
        for action in TRAP_TEAM.actions.list.iter().filter(|action| action.places.len() == 1) {
            let named = super::super::controllers::WII_U.iter().find(|(place, _)| *place == action.places[0]).unwrap().1;
            assert_eq!(action.button, named, "{}", action.id);
        }
        for (place, button) in TRAP_TEAM.actions.beside {
            assert!(super::super::controllers::WII_U.contains(&(*place, *button)));
        }
    }

    #[test]
    fn the_game_shows_what_the_player_presses() {
        let keyboard = plan_for(&Player::on(Pad::keyboard()), true);
        assert_eq!(name_at(&keyboard, Spot::Button("RT")), "key-G");
        // Of two, the first.
        assert_eq!(name_at(&keyboard, Spot::Button("East")), "key-E");
        // The game's d-pad comes from the stick.
        assert_eq!(name_at(&keyboard, Spot::Button("Up")), "key-W");
        assert_eq!(name_at(&keyboard, Spot::Stick(RIGHT_STICK)), "mouse-move");
        let pad = Player::on(crate::pads::xinput_slot(0));
        assert_eq!(name_at(&plan_for(&pad, true), Spot::Button("Up")), "stick-l-up");
        assert_eq!(name_at(&plan_for(&pad, false), Spot::Button("Up")), "dpad-up");
        // A button nothing is on keeps the game's own sign.
        let none = Player::with_buttons(Pad::keyboard(), [("RT".to_string(), String::new())].into());
        let none = plan_for(&none, true);
        assert!(none[0].1.iter().all(|(spot, _)| *spot != Spot::Button("RT")));
        assert!(none.last().unwrap().1.is_empty());
    }

    /// The signs are made of the very players the emulator is given, so the
    /// game shows what works wherever it was chosen.
    #[test]
    fn a_button_shows_wherever_it_was_chosen_on_every_kind_of_controller() {
        let family = |family: &str| Pad { family: family.to_string(), ..crate::pads::xinput_slot(0) };
        // Interact's own, one put there in the settings, one for this game,
        // and the sign of each.
        let pads = ["RT", "RB", "LS"];
        for (pad, [own, settings, game], signs) in [
            (Pad::keyboard(), ["KeyG", "KeyT", "KeyV"], ["key-G", "key-T", "key-V"]),
            (family("xbox"), pads, ["trigger-rt", "bumper-rb", "stick-ls"]),
            (family("playstation"), pads, ["trigger-r2", "bumper-r1", "stick-l3"]),
            (family("nintendo"), pads, ["trigger-zr", "bumper-r", "stick-ls"]),
            (family("generic"), pads, ["trigger-r2", "bumper-r1", "stick-l3"]),
        ] {
            let kind = pad.family.clone();
            let layout = |input: &str| Player::with_buttons(pad.clone(), [("RT".to_string(), input.to_string())].into());
            let shown = |layout: Player, kept: &Kept| {
                let plan = plan_for(&kept.on_top(vec![layout])[0], true);
                // The sign over a person is the same button's.
                assert_eq!(plan.last().unwrap().1[0].1, name_at(&plan, Spot::Button("RT")), "{kind}");
                name_at(&plan, Spot::Button("RT")).to_string()
            };
            let none = Kept::default();
            assert_eq!(shown(Player::on(pad.clone()), &none), signs[0], "{kind}: nothing changed");
            assert_eq!(shown(layout(settings), &none), signs[1], "{kind}: in the settings only");

            let mut kept = Kept::default();
            let (picked, _) = pick(&TRAP_TEAM.actions, &layout(own), &Picked::new(), "RT", game).unwrap();
            kept.pick(1, &kind, picked.clone());
            assert_eq!(shown(layout(own), &kept), signs[2], "{kind}: for this game only");
            assert_eq!(shown(layout(settings), &kept), signs[2], "{kind}: the settings changed after it");
            // Another action, changed in the settings later, still follows them.
            let other = if pad.is_keyboard() { "KeyB" } else { "RS" };
            let later = Player::with_buttons(pad.clone(), [("West".to_string(), other.to_string())].into());
            let plan = plan_for(&kept.on_top(vec![later])[0], true);
            assert_eq!(name_at(&plan, Spot::Button("RT")), signs[2], "{kind}");
            let wanted = if pad.is_keyboard() { "key-B".to_string() } else { signs[2].replace("-l", "-r") };
            assert_eq!(name_at(&plan, Spot::Button("West")), wanted, "{kind}");

            let (picked, _) = put_back(&TRAP_TEAM.actions, &layout(settings), &picked, "RT").unwrap();
            kept.pick(1, &kind, picked);
            assert_eq!(shown(layout(settings), &kept), signs[1], "{kind}: put back on the settings");
        }
    }

    #[test]
    fn only_the_buttons_boxes_change_in_the_letters() {
        let own = all_made_up();
        let painted: BTreeMap<u64, Texture> = paint(&plan_for(&Player::on(Pad::keyboard()), true), &own).into_iter().collect();
        assert_eq!(painted.len(), TRAP_TEAM.pictures.len());
        let Drawn::Letters { lower, buttons, .. } = &TRAP_TEAM.drawn[0] else { panic!() };
        for (picture, down) in [(SHAPES, *lower), (COLOURS, 0)] {
            let (before, after) = (own[&picture].rows(0), painted[&picture].rows(0));
            let boxed = |x: usize, y: usize| {
                buttons.iter().any(|(_, [l, t, r, b])| (*l..*r).contains(&x) && (t + down..b + down).contains(&y))
            };
            let mut changed = 0;
            for at in 0..before.len() / 2 {
                if before[at * 2..][..2] != after[at * 2..][..2] {
                    assert!(boxed(at % 1024, at / 1024), "{picture:x} at {} {}", at % 1024, at / 1024);
                    changed += 1;
                }
            }
            assert!(changed > 50_000, "{picture:x}: {changed}");
        }
    }

    #[test]
    fn the_sign_over_a_person_is_mirrored_and_the_rest_of_its_plate_stays() {
        let own = all_made_up();
        let keys = Player::with_buttons(Pad::keyboard(), [("RT".to_string(), "KeyL".to_string())].into());
        let painted: BTreeMap<u64, Texture> = paint(&plan_for(&keys, true), &own).into_iter().collect();
        for level in 0..3 {
            let (before, after) = (own[&SIGN_ZR].rows(level), painted[&SIGN_ZR].rows(level));
            let across = 32 >> level;
            for (at, (had, has)) in before.as_chunks::<8>().0.iter().zip(after.as_chunks::<8>().0).enumerate() {
                let (x, y) = ((at % across * 4) << level, (at / across * 4) << level);
                let side = 4 << level;
                if x + side <= 39 || x >= 91 || y + side <= 44 || y >= 108 {
                    assert_eq!(had, has, "level {level} at {x} {y}");
                }
            }
        }
        // An L's upright is on its left, and so on the right in the picture.
        let rows = painted[&SIGN_ZR].rows(0);
        let dark = |x: usize, y: usize| {
            let block = rows.as_chunks::<8>().0[y / 4 * 32 + x / 4];
            gx2::from_bc1(block)[y % 4 * 4 + x % 4][0] < 100
        };
        let row = |y| (39..91).filter(|x| dark(*x, y)).collect::<Vec<_>>();
        let (upright, foot) = (row(60), row(89));
        assert!(!upright.is_empty() && upright.len() < 14, "{upright:?}");
        assert!(foot.len() > 20 && foot[foot.len() - 1] >= upright[0], "{foot:?}");
        assert!(upright[0] > foot[foot.len() / 2], "{upright:?} {foot:?}");
    }

    #[test]
    fn the_same_buttons_make_the_same_set_and_others_another() {
        let own = all_made_up();
        let keys = Player::on(Pad::keyboard());
        let other = Player::with_buttons(Pad::keyboard(), [("RT".to_string(), "KeyT".to_string())].into());
        assert_eq!(set_name(&plan_for(&keys, true), &own), set_name(&plan_for(&keys, true), &own));
        assert_ne!(set_name(&plan_for(&keys, true), &own), set_name(&plan_for(&other, true), &own));
        let some = own.into_iter().take(2).collect();
        assert_ne!(set_name(&plan_for(&keys, true), &some), set_name(&plan_for(&keys, true), &all_made_up()));
    }

    fn file(picture: &Texture, tiling: u32, mips: usize) -> Vec<u8> {
        let mut file = b"OTEX".to_vec();
        for value in [1, picture.width, picture.height, picture.format, tiling, 0, picture.levels.len() as u32, picture.image.len() as u32, mips as u32] {
            file.extend_from_slice(&value.to_le_bytes());
        }
        file.extend_from_slice(&picture.image);
        file.extend((0..mips).map(|at| (at * 7 + at / 640) as u8));
        file
    }

    /// Plays a game's first start and its second with a Cemu that saves what
    /// it is asked for, one of them late.
    #[test]
    fn the_first_start_shows_what_cemu_saves_and_the_next_has_it_at_once() {
        let dir = std::env::temp_dir().join(format!("omoio button pictures {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (title, sign) = (made_up(&TRAP_TEAM.pictures[2]), made_up(&TRAP_TEAM.pictures[4]));
        let (of_title, of_sign) = (gx2::fingerprint(&title.image), gx2::fingerprint(&sign.image));
        let game: &Game = Box::leak(Box::new(Game {
            title_ids: &[],
            actions: Actions { players: 2, list: &[], beside: &[] },
            pictures: Box::leak(Box::new([
                Known { fingerprint: of_title, width: 43, height: 43, format: gx2::BC3, levels: 1 },
                Known { fingerprint: of_sign, width: 128, height: 128, format: gx2::BC1, levels: 3 },
            ])),
            drawn: Box::leak(Box::new([
                Drawn::Button { picture: of_title, place: "East" },
                Drawn::Plate { picture: of_sign, place: "RT", cleared: [39, 44, 91, 108], written: [42, 47, 88, 93] },
            ])),
        }));
        let (title, sign) = (file(&title, 2, 0), file(&sign, 4, 2560));

        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let server = Server::new(listener.local_addr().unwrap().port(), 16);
        let heard = Arc::new(Mutex::new(Vec::<String>::new()));
        let (hears, into) = (heard.clone(), dir.clone());
        let mut missed = BTreeSet::new();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                std::io::BufReader::new(&stream).read_line(&mut line).unwrap();
                let line = line.trim_end().to_string();
                // Closed without an answer the first time each is asked, as
                // when something else has the server.
                if missed.insert(line.clone()) {
                    continue;
                }
                if line.starts_with("icons save ") {
                    std::fs::write(into.join(format!("{of_title:016x}.tex")), &title).unwrap();
                    // Half of it first, as if it were still being written.
                    std::fs::write(into.join(format!("{of_sign:016x}.tex")), &sign[..4000]).unwrap();
                    let (into, sign) = (into.clone(), sign.clone());
                    std::thread::spawn(move || {
                        std::thread::sleep(LOOK_AGAIN * 3);
                        std::fs::write(into.join(format!("{of_sign:016x}.tex")), sign).unwrap();
                    });
                } else {
                    assert!(Path::new(&line["icons ".len()..]).is_file(), "{line}");
                }
                hears.lock().unwrap().push(line);
                stream.write_all(b"ok\n").unwrap();
            }
        });
        let keys = Player::on(Pad::keyboard());
        let plan = plan(game, &Names { player: &keys, family: "keyboard", prints: &us, stick_dpad: true });
        let known = Mutex::new(Vec::new());
        serve(game, &plan, &dir, &server, "A game", &|| true, &|has| known.lock().unwrap().push(has)).unwrap();
        let first = std::mem::take(&mut *heard.lock().unwrap());
        assert_eq!(first[0], format!("icons save {} {of_title:016x},{of_sign:016x}", dir.display()));
        assert_eq!(first.len(), 3, "the title's, then both: {first:?}");
        assert_ne!(first[1], first[2]);

        serve(game, &plan, &dir, &server, "A game", &|| true, &|has| known.lock().unwrap().push(has)).unwrap();
        assert_eq!(*heard.lock().unwrap(), [first[2].clone()], "nothing to save, and the same set");
        assert_eq!(*known.lock().unwrap(), [true, true]);
        let sets = std::fs::read_dir(&dir).unwrap().flatten().filter(|one| one.path().extension().is_some_and(|end| end == "oicn"));
        assert_eq!(sets.count(), 1, "only the last set is kept");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_cemu_that_cant_or_a_game_that_ends_is_left_alone() {
        let answers = |answer: &'static [u8]| {
            let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let server = Server::new(listener.local_addr().unwrap().port(), 16);
            std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                std::io::BufReader::new(&stream).read_line(&mut String::new()).unwrap();
                stream.write_all(answer).unwrap();
            });
            server
        };
        assert_eq!(can_show(&answers(b"error unknown command\n"), &|| true), Ok(false));
        assert_eq!(can_show(&answers(b"ok own textures 0 meshes 0\n"), &|| true), Ok(true));
        let gone = Server::new(1, 16);
        assert!(can_show(&gone, &|| false).is_err());
    }

    #[test]
    fn what_the_next_start_shows_goes_by_the_cemu_installed_and_what_was_seen() {
        let seen = Seen::default();
        let says = |seen: &Seen, installed, letters| foreseen(seen, installed, letters, "0005000010181f00");
        assert_eq!(says(&seen, Some("2.6-8"), true), ButtonPictures::Yours);
        assert_eq!(says(&seen, Some("2.6-8"), false), ButtonPictures::FirstStart);
        assert_eq!(says(&seen, Some("2.6-7"), true), ButtonPictures::OtherEmulator);
        assert_eq!(says(&seen, Some("2.6"), true), ButtonPictures::OtherEmulator);
        assert_eq!(says(&seen, None, true), ButtonPictures::OtherEmulator);
        // What a Cemu answered goes before its number, until it is another.
        let seen = Seen { cemu: Some(("2.6-7".into(), true)), ..Seen::default() };
        assert_eq!(says(&seen, Some("2.6-7"), true), ButtonPictures::Yours);
        assert_eq!(says(&seen, Some("2.6"), true), ButtonPictures::OtherEmulator);
        let seen = Seen { unknown: BTreeSet::from(["0005000010181f00".to_string()]), ..Seen::default() };
        assert_eq!(says(&seen, Some("2.6-8"), false), ButtonPictures::OtherEdition);
    }

    /// Paints the pictures a real game's Cemu saved, for looking at: give the
    /// folder with them in `OMOIO_PICTURES` and an empty one in `OMOIO_SETS`.
    /// What comes out has the game's own pictures in it and stays on this PC.
    #[test]
    #[ignore = "needs the pictures of a real game"]
    fn the_pictures_of_a_real_game() {
        let folder = |name| PathBuf::from(std::env::var_os(name).expect(name));
        let (from, to) = (folder("OMOIO_PICTURES"), folder("OMOIO_SETS"));
        let mut own = BTreeMap::new();
        assert!(saved(&TRAP_TEAM, &from, &mut own));
        assert_eq!(own.len(), TRAP_TEAM.pictures.len());
        let pad = |family: &str| Player::on(Pad { family: family.into(), ..crate::pads::xinput_slot(0) });
        let trial = [("South", "KeyE"), ("West", "MouseLeft"), ("East", "Space"), ("North", "KeyQ"), ("RT", "KeyT"), ("LT", "KeyF"), ("Start", "Enter"), ("Back", "Backspace")];
        let trial = trial.map(|(place, key)| (place.to_string(), key.to_string())).into();
        let players = [
            ("keyboard", Player::on(Pad::keyboard())),
            ("trial", Player::with_buttons(Pad::keyboard(), trial)),
            ("xbox", pad("xbox")),
            ("playstation", pad("playstation")),
            ("nintendo", pad("nintendo")),
            ("generic", pad("generic")),
        ];
        for (name, player) in players {
            let began = Instant::now();
            let set = gx2::set(&paint(&plan_for(&player, true), &own));
            println!("{name}: {} bytes in {} ms", set.len(), began.elapsed().as_millis());
            std::fs::write(to.join(format!("{name}.oicn")), set).unwrap();
        }
    }
}
