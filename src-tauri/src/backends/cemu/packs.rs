//! Cemu's community graphic packs: resolution, frame rate and other changes
//! made per game by the people around Cemu, published under CC0 at
//! github.com/cemu-project/cemu_graphic_packs.
//!
//! Fetched the way Cemu's own "Download latest community graphic packs" does
//! (`DownloadGraphicPacksWindow.cpp`, v2.6): the latest release's zip,
//! unpacked into `graphicPacks/downloadedGraphicPacks` in Cemu's data folder,
//! with the release's name in `version.txt` there, so Cemu sees them as its
//! own. Omoio also checks the zip against the SHA-256 GitHub publishes.
//!
//! A pack is a folder with a `rules.txt`, read as Cemu reads it
//! (`GraphicPack2.cpp`, `IniParser.cpp`). Which packs are on is in Cemu's
//! settings.xml under `GraphicPack`: an `Entry` per pack, named by the path
//! of its rules.txt, with a `Preset` for each choice made in it. A pack with
//! no entry is off, unless its makers wrote `default = 1`; Cemu then has it
//! on until an entry says `disabled`. Omoio keeps the packs the user changed
//! in its own file as well and writes them in again before every game,
//! since Cemu writes its settings back and would undo a change made while
//! it ran.
//!
//! The player's own packs are never deleted with the download: what they put
//! in its folder by hand is carried over (pack_folders.rs), and what they add
//! through Omoio has a folder of its own (added_packs.rs) and is off until
//! they switch it on.
//!
//! Omoio switches on by itself only the packs on its own short list
//! (`OWN_PACKS`), each tied to a named game with its reason written down.
//! Every other pack waits for the user, and one of Omoio's own that the user
//! switches off in Omoio stays off.

use super::added_packs;
use super::pack_folders::{self, downloaded};
use crate::archive;
use crate::backends::old_places::counted;
use crate::backends::{Holds, OldPack};
use crate::core::community::{is_more_frames, Check, DroppedPack, MadeFigures, Pack, PackChange, PackChoice, Packs};
use crate::core::library::Game;
use crate::core::picture::{card_limit, Picture, Screen, Size, Sizes, Smooth};
use crate::core::types::Progress;
use crate::net::{answer, or_cancelled, stopped};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};

const RELEASES_API: &str = "https://api.github.com/repos/cemu-project/cemu_graphic_packs/releases/latest";

/// Cemu reads no pack older than this (`GP_LEGACY_VERSION` in GraphicPack2.cpp).
const OLDEST_VERSION: i32 = 3;

/// From version 5 a pack's presets are grouped into choices, may depend on
/// one another, and one of each is always picked.
const GROUPED_PRESETS: i32 = 5;

pub const SOURCE: &str = "the Cemu community";

#[derive(Deserialize)]
struct Release {
    name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

pub fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(super::install_dir(app)?.join("portable"))
}

/// The release the downloaded packs came from, `None` before any were.
pub fn installed(app: &AppHandle) -> Option<String> {
    release_in(&data_dir(app).ok()?)
}

fn release_in(data: &Path) -> Option<String> {
    let text = std::fs::read_to_string(downloaded(data).join("version.txt")).ok()?;
    Some(text.trim().to_string()).filter(|name| !name.is_empty())
}

fn emit(app: &AppHandle, stage: &str, bytes: u64, total: u64) {
    let _ = app.emit(
        "community-progress",
        Progress {
            stage: stage.to_string(),
            bytes,
            total,
        },
    );
}

/// Downloads the newest packs and puts them where Cemu keeps them. Returns
/// how many packs there are.
pub async fn download(app: &AppHandle, cancel: &AtomicBool) -> Result<usize, String> {
    let data = data_dir(app)?;
    download_into(&data, cancel, |stage, bytes, total| emit(app, stage, bytes, total)).await
}

async fn download_into(data: &Path, cancel: &AtomicBool, emit: impl Fn(&str, u64, u64)) -> Result<usize, String> {
    let client = crate::net::client();
    emit("checking", 0, 0);
    let request = client.get(RELEASES_API).header("User-Agent", super::USER_AGENT);
    let release: Release = answer("GitHub", "the graphic packs", request)
        .await?
        .json()
        .await
        .map_err(|why| {
            crate::net::log("The graphic packs", why);
            "GitHub answered in a form Omoio doesn't understand.".to_string()
        })?;
    let asset = release
        .assets
        .iter()
        .find(|asset| asset.name.ends_with(".zip"))
        .ok_or("The newest graphic packs have no download.")?;
    let expected = asset
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .ok_or("GitHub gave no checksum for the graphic packs, so Omoio won't use them.")?
        .to_ascii_lowercase();

    let request = client.get(&asset.browser_download_url).header("User-Agent", super::USER_AGENT);
    let response = or_cancelled(cancel, answer("GitHub", "the graphic packs", request)).await.ok_or("cancelled")??;
    let total = response.content_length().unwrap_or(0);
    let mut zip = Vec::with_capacity(total as usize);
    let mut stream = response.bytes_stream();
    while let Some(chunk) = or_cancelled(cancel, stream.next()).await.ok_or("cancelled")? {
        let chunk = chunk.map_err(|why| stopped("The graphic packs", why))?;
        zip.extend_from_slice(&chunk);
        emit("downloading", zip.len() as u64, total);
    }

    emit("verifying", 0, 0);
    let got: String = Sha256::digest(&zip).iter().map(|byte| format!("{byte:02x}")).collect();
    if got != expected {
        return Err("The graphic packs didn't download whole. Try again.".to_string());
    }

    emit("extracting", 0, 0);
    let (data, name) = (data.to_path_buf(), release.name.clone());
    let count = tauri::async_runtime::spawn_blocking(move || put_in_place(&zip, &data, &name))
        .await
        .map_err(|e| e.to_string())??;
    emit("done", 1, 1);
    Ok(count)
}

/// Unpacks beside the old packs and swaps them over, so a failure part way
/// leaves the old ones as they were. What the player put among them comes
/// along.
fn put_in_place(zip: &[u8], data: &Path, release: &str) -> Result<usize, String> {
    let placed = unpack_and_swap(zip, data, release);
    if placed.is_err() {
        pack_folders::drop_fresh(data);
    }
    placed
}

fn unpack_and_swap(zip: &[u8], data: &Path, release: &str) -> Result<usize, String> {
    const HELD: &str = "Couldn't replace the old graphic packs. Close Cemu and try again.";
    const DAMAGED: &str = "The graphic packs download is damaged. Try again.";
    let not_written = |why: std::io::Error| crate::backends::not_written("The graphic packs", &why);
    let fresh = pack_folders::fresh(data).map_err(not_written)?;
    // Where versions up to 0.5.1 unpacked, and Cemu would read it.
    let _ = std::fs::remove_dir_all(downloaded(data).with_extension("new"));
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip))
        .map_err(|_| DAMAGED.to_string())?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|_| DAMAGED.to_string())?;
        // enclosed_name already refuses anything that climbs out of the folder.
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        let target = fresh.join(name);
        if entry.is_dir() {
            std::fs::create_dir_all(&target).map_err(not_written)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(not_written)?;
        }
        let mut out = std::fs::File::create(&target).map_err(not_written)?;
        std::io::copy(&mut entry, &mut out).map_err(not_written)?;
    }
    // Nobody reads the packs while they change places.
    let mut read = READ.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    *read = None;
    pack_folders::swap(data, release).map_err(|why| {
        if why.kind() == std::io::ErrorKind::StorageFull {
            return not_written(why);
        }
        crate::omoio_log::line(&format!("Packs: couldn't put the new ones in place: {why}"));
        if why.kind() == std::io::ErrorKind::CrossesDevices { added_packs::ON_ANOTHER_DRIVE } else { HELD }.to_string()
    })?;
    let mut found = Vec::new();
    walk(&downloaded(data), &mut found);
    Ok(found.len())
}

// ---- reading a pack ----

/// Who put a pack where it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PutBy {
    /// It came with the community's download.
    Download,
    /// Somebody put it in the download's folder.
    Hand,
    /// The player added it through Omoio.
    Omoio,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rules {
    from: PutBy,
    /// Whether an added pack has changes to the game's code in it.
    changes_code: bool,
    pub name: String,
    /// The pack's place in Cemu's list, "Game/Mods/FPS", which says its kind.
    pub path: String,
    description: String,
    version: i32,
    default_on: bool,
    pub title_ids: Vec<String>,
    defaults: Vec<(String, f64)>,
    pub presets: Vec<Preset>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    name: String,
    category: String,
    condition: Option<String>,
    is_default: bool,
    vars: Vec<(String, f64)>,
}

/// Cuts a comment off: from `#` or `;`, unless inside quotes.
fn without_comment(line: &str) -> &str {
    let mut quoted = false;
    for (at, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '#' | ';' if !quoted => return &line[..at],
            _ => {}
        }
    }
    line
}

/// The sections of an ini file in order, each with its options in order.
fn sections(text: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut found: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for raw in text.lines() {
        let line = without_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            found.push((name.trim().to_string(), Vec::new()));
            continue;
        }
        let (Some((key, value)), Some(section)) = (line.split_once('='), found.last_mut()) else {
            continue;
        };
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|inner| inner.strip_suffix('"'))
            .unwrap_or(value);
        section.1.push((key.trim().to_string(), value.to_string()));
    }
    found
}

fn option<'a>(options: &'a [(String, String)], name: &str) -> Option<&'a str> {
    options
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

fn is_on(value: &str) -> bool {
    value.eq_ignore_ascii_case("true") || value.trim().parse::<i64>().is_ok_and(|n| n != 0)
}

/// A section's `$name = value` lines, each worked out with the ones before
/// it, as `ParsePresetVars` does. A type after a colon, `$fps:int`, is not
/// part of the name.
fn vars(options: &[(String, String)]) -> Vec<(String, f64)> {
    let mut known: HashMap<String, f64> = HashMap::new();
    let mut found = Vec::new();
    for (key, value) in options {
        if !key.starts_with('$') {
            continue;
        }
        let name = key.split(':').next().unwrap_or(key).trim().to_string();
        if let Some(number) = evaluate(value, &known, false) {
            known.insert(name.clone(), number);
            found.push((name, number));
        }
    }
    found
}

pub fn parse_rules(text: &str) -> Option<Rules> {
    // Notepad may have put a mark first, which Cemu reads past too.
    let all = sections(text.trim_start_matches('\u{feff}'));
    let (first, definition) = all.first()?;
    if !first.eq_ignore_ascii_case("Definition") {
        return None;
    }
    let version = option(definition, "version")?.trim().parse::<i32>().ok()?;
    if version < OLDEST_VERSION {
        return None;
    }
    let title_ids: Vec<String> = option(definition, "titleIds")?
        .split(',')
        .map(|id| id.trim().to_ascii_lowercase())
        .filter(|id| !id.is_empty())
        // Cemu reads each as a number (`ParseTitleIds`), so one written
        // without its leading zeros, as LEGO Dimensions' size pack has, is
        // the same title.
        .map(|id| format!("{id:0>16}"))
        .collect();
    if title_ids.is_empty() {
        return None;
    }
    let mut rules = Rules {
        from: PutBy::Download,
        changes_code: false,
        name: option(definition, "name").unwrap_or_default().to_string(),
        path: option(definition, "path")?.to_string(),
        description: option(definition, "description").unwrap_or_default().to_string(),
        version,
        default_on: option(definition, "default").is_some_and(is_on),
        title_ids,
        defaults: Vec::new(),
        presets: Vec::new(),
    };
    for (name, options) in &all[1..] {
        if name.eq_ignore_ascii_case("Default") {
            rules.defaults = vars(options);
        } else if name.eq_ignore_ascii_case("Preset") {
            let Some(preset) = option(options, "name") else {
                continue;
            };
            rules.presets.push(Preset {
                name: preset.to_string(),
                category: option(options, "category").unwrap_or_default().to_string(),
                condition: option(options, "condition").map(str::to_string),
                is_default: option(options, "default").is_some_and(is_on),
                vars: vars(options),
            });
        }
    }
    Some(rules)
}

/// Every folder under `dir` with a rules.txt. A pack's own folders are not
/// looked inside, as in Cemu's `LoadAll`.
fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
    if dir.join("rules.txt").is_file() {
        found.push(dir.to_path_buf());
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut inside: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).filter(|path| path.is_dir()).collect();
    inside.sort();
    for sub in inside {
        walk(&sub, found);
    }
}

/// The name settings.xml gives a pack: the path of its rules.txt from Cemu's
/// data folder, with Windows' separators, as Cemu writes it.
fn key_for(pack: &Path, data: &Path) -> Option<String> {
    let inside = pack.strip_prefix(data).ok()?;
    let mut parts: Vec<String> = inside.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect();
    parts.push("rules.txt".to_string());
    Some(parts.join("\\"))
}

/// Every pack there is, by its settings.xml name, read again only when
/// they have changed: reading them all takes over half a second,
/// and the game panel asks each time a game is picked. Held while packs
/// change places, too.
type AllPacks = (Seen, Vec<(String, Rules)>);
static READ: Mutex<Option<AllPacks>> = Mutex::new(None);

/// What tells that the packs are the ones read last: the release, and when
/// something was last put in or taken out of the two folders. A pack copied
/// in by hand shows without starting Omoio again, unless it goes deeper than
/// the folder itself.
type Seen = (Option<String>, [Option<std::time::SystemTime>; 2]);

fn seen_in(data: &Path) -> Seen {
    let changed = |folder: PathBuf| std::fs::metadata(folder).and_then(|about| about.modified()).ok();
    (release_in(data), [changed(downloaded(data)), changed(added_packs::added(data))])
}

fn read_again() {
    *READ.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
}

fn all_packs(app: &AppHandle) -> Vec<(String, Rules)> {
    let Ok(data) = data_dir(app) else {
        return Vec::new();
    };
    let mut read = READ.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // A download Omoio was closed in the middle of is put right first.
    if pack_folders::halfway(&data) {
        *read = None;
        if let Err(why) = pack_folders::finish(&data, std::time::Duration::ZERO) {
            crate::omoio_log::line(&format!("Packs: couldn't finish putting the new ones in place: {why}"));
        }
    }
    let now = seen_in(&data);
    if let Some((seen, all)) = read.as_ref() {
        if *seen == now {
            return all.clone();
        }
    }
    let all = read_all(&data, now.0.is_some());
    *read = Some((now, all.clone()));
    all
}

/// Reads the packs of both folders. The download's is left out while Cemu
/// hasn't got a whole one.
fn read_all(data: &Path, with_download: bool) -> Vec<(String, Rules)> {
    let mut all = Vec::new();
    let mut read = |folder: &Path, from: &dyn Fn(&Path) -> PutBy| {
        let mut found = Vec::new();
        walk(folder, &mut found);
        all.extend(found.iter().filter_map(|dir| {
            // Cemu reads it as bytes, so a name in an older alphabet is no
            // reason to leave the pack out.
            let mut rules = parse_rules(&String::from_utf8_lossy(&std::fs::read(dir.join("rules.txt")).ok()?))?;
            rules.from = from(dir);
            rules.changes_code = rules.from != PutBy::Download && added_packs::changes_code(dir);
            Some((key_for(dir, data)?, rules))
        }));
    };
    if with_download {
        let packs = downloaded(data);
        // Without the list nobody can tell, so all count as the download's.
        let listed = pack_folders::listed(&packs).ok().flatten();
        read(&packs, &|dir: &Path| {
            let rules = dir.join("rules.txt");
            let own = rules.strip_prefix(&packs).ok().zip(listed.as_ref());
            match own.is_some_and(|(rules, listed)| !listed.contains_key(&pack_folders::plain(rules))) {
                true => PutBy::Hand,
                false => PutBy::Download,
            }
        });
    }
    read(&added_packs::added(data), &|_| PutBy::Omoio);
    all
}

/// The packs written for this title, by their settings.xml name.
fn packs_for(app: &AppHandle, title: &str) -> Vec<(String, Rules)> {
    all_packs(app)
        .into_iter()
        .filter(|(_, rules)| rules.title_ids.iter().any(|id| id == title))
        .collect()
}

// ---- conditions and choices ----

/// Works out one of Cemu's expressions: numbers, `$names`, `+ - * / % ^`
/// and the comparisons, which give 1 or 0, with the precedence of Cemu's
/// `ExpressionParser`. `whole` works in whole numbers, as a preset's
/// condition is worked out (`TExpressionParser<int>`). `None` for anything
/// it can't read, which Cemu also treats as false.
fn evaluate(text: &str, constants: &HashMap<String, f64>, whole: bool) -> Option<f64> {
    let mut parser = Expression {
        text: text.as_bytes(),
        at: 0,
        constants,
        whole,
        depth: 0,
    };
    let value = parser.comparison()?;
    parser.space();
    (parser.at == parser.text.len()).then_some(value)
}

struct Expression<'a> {
    text: &'a [u8],
    at: usize,
    constants: &'a HashMap<String, f64>,
    whole: bool,
    /// How many brackets, signs and powers are open. A pack's maker writes a
    /// few, and one that came from anywhere could end Omoio with thousands.
    depth: usize,
}

impl Expression<'_> {
    fn space(&mut self) {
        while self.text.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }

    fn take(&mut self, symbol: &str) -> bool {
        self.space();
        if self.text[self.at..].starts_with(symbol.as_bytes()) {
            self.at += symbol.len();
            true
        } else {
            false
        }
    }

    fn fit(&self, value: f64) -> f64 {
        if self.whole {
            value.trunc()
        } else {
            value
        }
    }

    fn comparison(&mut self) -> Option<f64> {
        let mut left = self.sum()?;
        loop {
            let op = ["==", "!=", "<=", ">=", "<", ">"].into_iter().find(|op| self.take(op));
            let Some(op) = op else {
                return Some(left);
            };
            let right = self.sum()?;
            let holds = match op {
                "==" => left == right,
                "!=" => left != right,
                "<=" => left <= right,
                ">=" => left >= right,
                "<" => left < right,
                _ => left > right,
            };
            left = if holds { 1.0 } else { 0.0 };
        }
    }

    fn sum(&mut self) -> Option<f64> {
        let mut left = self.product()?;
        loop {
            if self.take("+") {
                let right = self.product()?;
                left = self.fit(left + right);
            } else if self.take("-") {
                let right = self.product()?;
                left = self.fit(left - right);
            } else {
                return Some(left);
            }
        }
    }

    fn product(&mut self) -> Option<f64> {
        let mut left = self.power()?;
        loop {
            if self.take("*") {
                let right = self.power()?;
                left = self.fit(left * right);
            } else if self.take("/") {
                let right = self.power()?;
                if right == 0.0 {
                    return None;
                }
                left = self.fit(left / right);
            } else if self.take("%") {
                let right = self.power()?;
                if right == 0.0 {
                    return None;
                }
                left = self.fit(left % right);
            } else {
                return Some(left);
            }
        }
    }

    /// `^` groups from the right, as in Cemu.
    fn power(&mut self) -> Option<f64> {
        self.deeper(Self::power_inside)
    }

    fn deeper(&mut self, part: fn(&mut Self) -> Option<f64>) -> Option<f64> {
        const DEEPEST: usize = 64;
        self.depth += 1;
        let value = if self.depth > DEEPEST { None } else { part(self) };
        self.depth -= 1;
        value
    }

    fn power_inside(&mut self) -> Option<f64> {
        let base = self.unary()?;
        if self.take("^") {
            let exponent = self.power()?;
            return Some(self.fit(base.powf(exponent)));
        }
        Some(base)
    }

    fn unary(&mut self) -> Option<f64> {
        if self.take("-") {
            return Some(-self.deeper(Self::unary)?);
        }
        if self.take("+") {
            return self.deeper(Self::unary);
        }
        self.atom()
    }

    fn atom(&mut self) -> Option<f64> {
        if self.take("(") {
            let value = self.comparison()?;
            return self.take(")").then_some(value);
        }
        self.space();
        let start = self.at;
        let first = *self.text.get(start)?;
        if first.is_ascii_digit() || first == b'.' {
            while self.text.get(self.at).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'.') {
                self.at += 1;
            }
            let word = std::str::from_utf8(&self.text[start..self.at]).ok()?;
            let number = match word.strip_prefix("0x").or_else(|| word.strip_prefix("0X")) {
                Some(hex) => i64::from_str_radix(hex, 16).ok()? as f64,
                None => word.parse::<f64>().ok()?,
            };
            return Some(self.fit(number));
        }
        if first == b'$' || first.is_ascii_alphabetic() || first == b'_' {
            self.at += 1;
            while self.text.get(self.at).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') {
                self.at += 1;
            }
            let name = std::str::from_utf8(&self.text[start..self.at]).ok()?;
            return self.constants.get(name).map(|value| self.fit(*value));
        }
        None
    }
}

/// What Cemu ends up using for each choice in a pack and which of its
/// presets it shows, worked out as `UpdatePresetVisibility` and
/// `ValidatePresetSelections` do: a preset whose condition fails is hidden,
/// and a choice with nothing picked, or with a hidden preset picked, takes
/// the one marked default or else the first shown.
fn settle(rules: &Rules, asked: &BTreeMap<String, String>) -> (BTreeMap<String, String>, Vec<bool>) {
    let presets = &rules.presets;
    let mut active: Vec<bool> = presets.iter().map(|p| asked.get(&p.category) == Some(&p.name)).collect();
    let mut visible = vec![true; presets.len()];
    let mut categories: Vec<&str> = Vec::new();
    for preset in presets {
        if !categories.contains(&preset.category.as_str()) {
            categories.push(&preset.category);
        }
    }
    // Showing a preset can change what the others depend on, so it is worked
    // out again until nothing moves, as Cemu does after each change.
    for _ in 0..8 {
        if rules.version >= GROUPED_PRESETS {
            let constants = constants(rules, &active, &visible);
            visible = presets
                .iter()
                .map(|p| {
                    p.condition
                        .as_deref()
                        .is_none_or(|condition| evaluate(condition, &constants, true).is_some_and(|v| v != 0.0))
                })
                .collect();
        }
        let mut moved = false;
        for category in &categories {
            let mine: Vec<usize> = (0..presets.len()).filter(|&i| presets[i].category == *category).collect();
            let shown: Vec<usize> = mine.iter().copied().filter(|&i| visible[i]).collect();
            let Some(&first) = shown.first() else {
                continue;
            };
            let fallback = shown.iter().copied().find(|&i| presets[i].is_default).unwrap_or(first);
            match mine.iter().copied().find(|&i| active[i]) {
                None => {
                    active[fallback] = true;
                    moved = true;
                }
                Some(picked) if !visible[picked] => {
                    active[picked] = false;
                    active[fallback] = true;
                    moved = true;
                }
                Some(_) => {}
            }
        }
        if !moved {
            break;
        }
    }
    let chosen = (0..presets.len())
        .filter(|&i| active[i])
        .map(|i| (presets[i].category.clone(), presets[i].name.clone()))
        .collect();
    (chosen, visible)
}

/// The values a condition can see: the picked presets' own, those shown
/// first, then the pack's defaults (`FillPresetConstants`).
fn constants(rules: &Rules, active: &[bool], visible: &[bool]) -> HashMap<String, f64> {
    let mut known = HashMap::new();
    for shown in [true, false] {
        for (i, preset) in rules.presets.iter().enumerate() {
            if active[i] && visible[i] == shown {
                for (name, value) in &preset.vars {
                    known.entry(name.clone()).or_insert(*value);
                }
            }
        }
    }
    for (name, value) in &rules.defaults {
        known.entry(name.clone()).or_insert(*value);
    }
    known
}

/// The choices as the interface shows them, in the pack's own order, each
/// with the presets that are shown.
fn choices(rules: &Rules, chosen: &BTreeMap<String, String>, visible: &[bool]) -> Vec<PackChoice> {
    let mut found: Vec<PackChoice> = Vec::new();
    for (i, preset) in rules.presets.iter().enumerate() {
        if !visible[i] {
            continue;
        }
        match found.iter_mut().find(|choice| choice.name == preset.category) {
            Some(choice) => choice.options.push(preset.name.clone()),
            None => found.push(PackChoice {
                name: preset.category.clone(),
                options: vec![preset.name.clone()],
                chosen: chosen.get(&preset.category).cloned().unwrap_or_default(),
            }),
        }
    }
    found
}

/// The kind of pack, from the second part of its place in Cemu's list.
fn kind(path: &str) -> &'static str {
    match path.split('/').nth(1).map(str::trim) {
        Some("Graphics") => "Graphics",
        Some("Enhancements") => "Enhancements",
        Some("Workarounds" | "Workaround") => "Fixes",
        Some("Cheats") => "Cheats",
        Some("Debug") => "Debug",
        _ => "Mods",
    }
}

/// What a pack does, and who made it. Cemu shows `|` as a line break, and
/// the makers' names follow a blank line.
fn about(description: &str) -> (String, String) {
    let mut parts = description.split("||");
    let what = parts.next().unwrap_or_default().replace('|', " ").trim().to_string();
    let who = parts.collect::<Vec<_>>().join(" ").replace('|', " ").trim().to_string();
    (what, who)
}

// ---- Omoio's own ----

/// A pack Omoio switches on by itself, found by the `path` its rules.txt
/// gives: the name its makers give it and the place Cemu's own list shows
/// it. Its folder, which settings.xml names it by, is only where the
/// download keeps it today, and a reshuffle of the repository's folders
/// would lose a match on that while the pack stayed the same.
struct OwnPack {
    path: &'static str,
    /// Shown while it is on, so nobody has to wonder why.
    reason: &'static str,
    /// Shown once the user has switched it off: what that costs.
    when_off: &'static str,
}

/// Skylanders Imaginators checks a factory signature on the figures
/// released for it, Senseis and Creation Crystals, and won't take one
/// without. A figure Cemu's figure maker makes carries none, and a UID of
/// its own, so the portal menu's Senseis and crystals need this pack, by
/// Winner Nombre with MusicDisc, MoltenLavaCore and NefariousTechSupport. It
/// removes the check in game versions 1.0.0 and 1.1.0 and the demo, and its
/// makers leave it off (rules.txt and patch_sigpatch.asm in the graphic
/// packs' v987, read 7 October 2026). Figures from the older games carry no
/// such signature, so no other game needs it.
const SIGNATURE_PATCH: &str = "Skylanders Imaginators/Mods/Signature Patch";

const OWN_PACKS: &[OwnPack] = &[OwnPack {
    path: SIGNATURE_PATCH,
    reason: "On so Imaginators takes the Senseis and Creation Crystals the portal menu makes. The game checks a factory signature those figures can't carry.",
    when_off: "Off, so Imaginators won't take the Senseis and Creation Crystals the portal menu makes.",
}];

/// Omoio's own entry for a pack, `None` for one that waits for the user. Only
/// the community's own counts: any pack can write that path in its rules.txt.
fn own(rules: &Rules) -> Option<&'static OwnPack> {
    OWN_PACKS.iter().find(|own| rules.from == PutBy::Download && rules.path.eq_ignore_ascii_case(own.path))
}

// ---- which are on ----

/// A pack as the user left it in Omoio.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Kept {
    on: bool,
    #[serde(default)]
    choices: BTreeMap<String, String>,
}

impl Kept {
    /// Every choice is written out, picked or not, so Cemu uses exactly what
    /// Omoio shows rather than working out its own. One switched off keeps
    /// them for when it is on again.
    fn of(rules: &Rules, change: &PackChange) -> Self {
        Self { on: change.on, choices: settle(rules, &change.choices).0 }
    }
}

fn kept_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().data_dir().map_err(|e| e.to_string())?.join("Omoio").join("cemu-packs.json"))
}

fn load_kept(app: &AppHandle) -> BTreeMap<String, Kept> {
    kept_path(app)
        .ok()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn unescape(text: &str) -> String {
    quick_xml::escape::unescape(text).map(|t| t.into_owned()).unwrap_or_else(|_| text.to_string())
}

/// One pack's entry in settings.xml, where it sits and what it says.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    start: usize,
    end: usize,
    filename: String,
    disabled: bool,
    choices: BTreeMap<String, String>,
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let at = tag.find(&format!("{name}=\""))? + name.len() + 2;
    let length = tag[at..].find('"')?;
    Some(unescape(&tag[at..at + length]))
}

fn inner(text: &str, name: &str) -> Option<String> {
    let (open, close) = (format!("<{name}>"), format!("</{name}>"));
    let from = text.find(&open)? + open.len();
    let length = text[from..].find(&close)?;
    Some(unescape(text[from..from + length].trim()))
}

/// The entries under `GraphicPack`, as Cemu writes them (`CemuConfig.cpp`).
fn entries(text: &str) -> Vec<Entry> {
    let Ok((start, end)) = super::section(text, &["GraphicPack"]) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut at = start;
    while let Some(offset) = text[at..end].find("<Entry") {
        let open = at + offset;
        let Some(tag_length) = text[open..end].find('>') else {
            break;
        };
        let tag = &text[open..open + tag_length + 1];
        let (body, close) = if tag.ends_with("/>") {
            ("", open + tag.len())
        } else {
            let from = open + tag.len();
            let Some(length) = text[from..end].find("</Entry>") else {
                break;
            };
            (&text[from..from + length], from + length + "</Entry>".len())
        };
        let mut choices = BTreeMap::new();
        for preset in body.split("<Preset>").skip(1) {
            let preset = preset.split("</Preset>").next().unwrap_or_default();
            if let Some(name) = inner(preset, "preset") {
                choices.insert(inner(preset, "category").unwrap_or_default(), name);
            }
        }
        found.push(Entry {
            start: open,
            end: close,
            filename: attribute(tag, "filename").unwrap_or_default(),
            disabled: attribute(tag, "disabled").is_some_and(|value| is_on(&value)),
            choices,
        });
        at = close;
    }
    found
}

fn same_file(a: &str, b: &str) -> bool {
    a.replace('/', "\\").eq_ignore_ascii_case(&b.replace('/', "\\"))
}

/// settings.xml with one pack's entry as kept: on with its choices, off with
/// `disabled` for a pack Cemu would otherwise have on, or no entry at all for
/// one it wouldn't. Everything else in the file is left as it is.
fn with_entry(text: &str, key: &str, default_on: bool, kept: &Kept) -> String {
    let presets: String = kept
        .choices
        .iter()
        .map(|(category, preset)| {
            let category = if category.is_empty() {
                String::new()
            } else {
                format!("<category>{}</category>", escape(category))
            };
            format!("<Preset>{category}<preset>{}</preset></Preset>", escape(preset))
        })
        .collect();
    let entry = if kept.on {
        format!("<Entry filename=\"{}\">{presets}</Entry>", escape(key))
    } else if default_on {
        format!("<Entry filename=\"{}\" disabled=\"true\"/>", escape(key))
    } else {
        String::new()
    };
    if let Some(old) = entries(text).into_iter().find(|old| same_file(&old.filename, key)) {
        return format!("{}{entry}{}", &text[..old.start], &text[old.end..]);
    }
    if entry.is_empty() {
        return text.to_string();
    }
    match super::section(text, &["GraphicPack"]) {
        Ok((_, end)) => format!("{}{entry}\n{}", &text[..end], &text[end..]),
        Err(_) => {
            if let Some(at) = text.find("<GraphicPack/>") {
                return format!("{}<GraphicPack>{entry}</GraphicPack>{}", &text[..at], &text[at + "<GraphicPack/>".len()..]);
            }
            match text.rfind("</content>") {
                Some(at) => format!("{}<GraphicPack>{entry}</GraphicPack>\n{}", &text[..at], &text[at..]),
                None => text.to_string(),
            }
        }
    }
}

/// Whether Cemu has a pack on: as its entry says, or as its makers set it
/// when it has none.
fn cemu_has_on(rules: &Rules, entry: Option<&Entry>) -> bool {
    entry.map_or(rules.default_on, |entry| !entry.disabled)
}

/// How Omoio has a pack written into settings.xml: as the user left it in
/// Omoio, or, for one of Omoio's own the user hasn't touched there, on with
/// its default choices. `None` leaves the pack to Cemu, as it does one of
/// Omoio's own that Cemu already has on, so that entry isn't rewritten
/// before every game.
fn wanted(rules: &Rules, kept: Option<&Kept>, entry: Option<&Entry>) -> Option<Kept> {
    if let Some(kept) = kept {
        return Some(kept.clone());
    }
    // One the player added is off until they switch it on in Omoio, whatever
    // its rules.txt says.
    if rules.from == PutBy::Omoio {
        return Some(Kept::default());
    }
    if own(rules).is_none() || cemu_has_on(rules, entry) {
        return None;
    }
    Some(Kept {
        on: true,
        choices: settle(rules, &BTreeMap::new()).0,
    })
}

/// The user's choice for a pack, kept under its settings.xml name; for one
/// of Omoio's own also under its path, so switching it off outlasts its
/// folder moving in a later download.
fn kept_for<'a>(kept: &'a BTreeMap<String, Kept>, key: &str, rules: &Rules) -> Option<&'a Kept> {
    kept.get(key).or_else(|| own(rules).and_then(|own| kept.get(own.path)))
}

/// settings.xml with every pack Omoio has a say in written in. A kept pack
/// no longer in the download is left alone, as is everything else in the
/// file.
fn settings_with(text: &str, packs: &[(String, Rules)], kept: &BTreeMap<String, Kept>) -> String {
    let before = entries(text);
    let mut text = text.to_string();
    for (key, rules) in packs {
        let entry = before.iter().find(|entry| same_file(&entry.filename, key));
        if let Some(wanted) = wanted(rules, kept_for(kept, key, rules), entry) {
            // Without an entry Cemu goes by its own reading of the pack's
            // rules.txt, which could differ from Omoio's on one written to.
            text = with_entry(&text, key, rules.default_on || rules.from == PutBy::Omoio, &wanted);
        }
    }
    text
}

/// settings.xml as the latest game started with it. Cemu reads its packs
/// only as a game starts, so a pack switched on or downloaded while the game
/// runs is in the file for the next start but not in this one.
static STARTED_WITH: Mutex<Option<String>> = Mutex::new(None);

/// Writes the packs Omoio has a say in into Cemu's settings.xml as a game
/// is about to start, and keeps what that game starts with. Called only
/// then; a change made in Omoio is written by `set`.
pub fn apply(app: &AppHandle) {
    let started_with = write(app);
    *STARTED_WITH.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = started_with;
}

/// Held while settings.xml is read, changed and written back.
static WRITING: Mutex<()> = Mutex::new(());

/// Writes the packs the user changed in Omoio and Omoio's own into Cemu's
/// settings.xml. Returns the file as it now is, `None` when there is none.
fn write(app: &AppHandle) -> Option<String> {
    let _turn = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let settings = data_dir(app).ok()?.join("settings.xml");
    let before = std::fs::read_to_string(&settings).ok()?;
    let text = settings_with(&before, &all_packs(app), &load_kept(app));
    if text == before {
        return Some(before);
    }
    match crate::core::files::replace(&settings, &text) {
        Ok(()) => Some(text),
        Err(_) => Some(before),
    }
}

/// Whether a pack is on, with the choices made in it, and whether anyone
/// changed it: in Omoio, as kept there, or else in Cemu, as its entry says.
/// One of Omoio's own the user hasn't touched in Omoio is on, since it is
/// written on before the next game.
fn state(rules: &Rules, kept: Option<&Kept>, entry: Option<&Entry>) -> (bool, BTreeMap<String, String>, bool) {
    if let Some(kept) = kept {
        return (kept.on, kept.choices.clone(), true);
    }
    if let Some(wanted) = wanted(rules, None, entry) {
        return (wanted.on, wanted.choices, false);
    }
    match entry {
        Some(entry) => (!entry.disabled, entry.choices.clone(), true),
        None => (rules.default_on, BTreeMap::new(), false),
    }
}

/// The packs that open the game's own debug menu, by their `path`, which "lets
/// you access a bunch of features like [...] upgrade the Skylanders for free"
/// (their maker, cemu_graphic_packs pull request 711). Cemu keeps whatever
/// the game writes on a figure. Not Trap Team's: its discs lack the menu's
/// files, so "most of the debug features are missing" there.
const DEBUG_MENUS: [&str; 2] =
    ["Skylanders: Spyro's Adventure/Cheats/Enable Debug Menu", "Skylanders: Giants/Cheats/Enable Debug Menu"];
const DEBUG_MENU_WARNING: &str = "The debug menu can upgrade a Skylander for free, and that can stay on the figure for good.";

/// Why a pack is on without being asked. One of Omoio's own says why while
/// it is on, and what that costs once the user has switched it off.
fn on_because(rules: &Rules, on: bool, changed: bool) -> Option<String> {
    if let Some(own) = own(rules) {
        return Some(if on { own.reason } else { own.when_off }.to_string());
    }
    (on && rules.default_on && !changed).then(|| "On unless you turn it off, as its makers advise for this game.".to_string())
}

pub const NOT_PLAYED: &str = "Play this game once, and its community packs can be chosen here.";

/// What a pack the community's download didn't bring stands under, whatever
/// kind it says it is.
const ADDED_BY_YOU: &str = "Added by you";

const CODE_WARNING: &str = "This pack changes the game's code. Omoio can't tell what it does, so turn it on only if you trust who made it.";

fn warning(rules: &Rules) -> Option<&'static str> {
    if DEBUG_MENUS.contains(&rules.path.as_str()) {
        return Some(DEBUG_MENU_WARNING);
    }
    rules.changes_code.then_some(CODE_WARNING)
}

/// The packs for a game whose Cemu title id is `title`, `None` when it is
/// not known until the game has been played once.
pub fn view(app: &AppHandle, title: Option<&str>) -> Packs {
    // Read first, since that also puts right a download that was cut short.
    let packs = title.map(|title| packs_for(app, title));
    let have_list = installed(app).is_some();
    let mut answer = Packs {
        have_list,
        source: SOURCE.to_string(),
        waiting: None,
        with_emulator: false,
        can_add: packs.is_some(),
        kept_aside: data_dir(app).is_ok_and(|data| pack_folders::untold(&data)),
        packs: Vec::new(),
    };
    let Some(packs) = packs else {
        answer.waiting = have_list.then(|| NOT_PLAYED.to_string());
        return answer;
    };
    let kept = load_kept(app);
    let in_settings = data_dir(app)
        .ok()
        .and_then(|data| std::fs::read_to_string(data.join("settings.xml")).ok())
        .map(|text| entries(&text))
        .unwrap_or_default();
    for (key, rules) in packs {
        let entry = in_settings.iter().find(|entry| same_file(&entry.filename, &key));
        let (on, asked, changed) = state(&rules, kept_for(&kept, &key, &rules), entry);
        let (chosen, visible) = settle(&rules, &asked);
        let (what, who) = about(&rules.description);
        answer.packs.push(Pack {
            id: key,
            name: rules.name.clone(),
            kind: if rules.from != PutBy::Download { ADDED_BY_YOU } else { kind(&rules.path) }.to_string(),
            about: what,
            by: who,
            on,
            applies: true,
            needs: None,
            on_because: on_because(&rules, on, changed),
            warning: warning(&rules).map(str::to_string),
            added: rules.from == PutBy::Omoio,
            choices: choices(&rules, &chosen, &visible),
        });
    }
    const ORDER: [&str; 7] = ["Fixes", "Graphics", "Enhancements", "Mods", "Cheats", "Debug", ADDED_BY_YOU];
    answer.packs.sort_by_key(|pack| (ORDER.iter().position(|kind| *kind == pack.kind), pack.name.to_lowercase()));
    answer
}

// ---- how large the picture is ----

/// Which of a pack's choices sets the size the game is drawn at: the one
/// whose presets set both `$width` and `$height`, under the names the
/// community's packs give it. An older pack has one list of presets for
/// everything, and counts only if all of them are sizes.
fn size_choice(rules: &Rules) -> Option<&str> {
    let sized = |preset: &Preset| ["$width", "$height"].iter().all(|name| preset.vars.iter().any(|(var, _)| var == name));
    let mut sizes = rules.presets.iter().filter(|preset| sized(preset)).map(|preset| preset.category.as_str());
    let category = sizes.next().filter(|first| sizes.all(|other| other == *first))?;
    let mut same = rules.presets.iter().filter(|preset| preset.category == category);
    let known = match category {
        "Resolution" | "TV Resolution" => true,
        // The default one may leave its size to the pack's defaults.
        "" => same.all(|preset| sized(preset) || preset.is_default),
        _ => false,
    };
    known.then_some(category)
}

/// The size a preset draws at, in whole lines.
fn preset_size(rules: &Rules, preset: &Preset) -> Option<(u32, u32)> {
    let var = |name: &str| {
        let own = preset.vars.iter().find(|(var, _)| var == name);
        own.or_else(|| rules.defaults.iter().find(|(var, _)| var == name)).map(|(_, value)| *value as u32)
    };
    Some((var("$width")?, var("$height")?)).filter(|(width, height)| *width > 0 && *height > 0)
}

/// 16:9, which every console game here is, to the line or two that packs
/// round by.
fn is_wide(width: u32, height: u32) -> bool {
    (width as f64 / height as f64 - 16.0 / 9.0).abs() < 0.02
}

/// The one pack that sets how large this game is drawn, by its settings.xml
/// name. `None` when there is none, and when there are several, since which
/// of them the player means isn't known.
fn size_pack(packs: Vec<(String, Rules)>) -> Option<(String, Rules)> {
    let mut packs = packs.into_iter().filter(|(_, rules)| size_choice(rules).is_some());
    packs.next().filter(|_| packs.next().is_none())
}

fn drawn(width: u32, height: u32) -> Size {
    Size { value: height.to_string(), width, height, what: format!("Graphics pack, {width} x {height}") }
}

/// The preset a size stands for: 16:9, and shown with the choices made.
fn preset_of<'a>(rules: &'a Rules, category: &str, visible: &[bool], height: u32) -> Option<&'a Preset> {
    let mut shown = rules.presets.iter().zip(visible).filter(|(preset, shown)| **shown && preset.category == category);
    shown.find(|(p, _)| preset_size(rules, p).is_some_and(|(w, h)| h == height && is_wide(w, h))).map(|(preset, _)| preset)
}

/// How large this game is drawn, as one choice over the pack that sets it,
/// with the pack `on` or not and with these choices made in it. `None` when
/// the picture isn't 16:9, which is the player's own to change.
fn picture_of(rules: &Rules, on: bool, asked: &BTreeMap<String, String>, screen: &Screen) -> Option<Picture> {
    let category = size_choice(rules)?;
    let picked = |chosen: &BTreeMap<String, String>| {
        let name = chosen.get(category)?;
        preset_size(rules, rules.presets.iter().find(|p| p.category == category && p.name == *name)?)
    };
    let (chosen, visible) = settle(rules, asked);
    // The pack's own default is the size the game was made at, which is
    // what it draws at with the pack off as well.
    let made = picked(&settle(rules, &BTreeMap::new()).0)?;
    let now = if on { picked(&chosen)? } else { made };
    if !is_wide(now.0, now.1) || !is_wide(made.0, made.1) {
        return None;
    }

    let mut sizes: Vec<(u32, u32)> = rules
        .presets
        .iter()
        .zip(&visible)
        .filter(|(preset, shown)| **shown && preset.category == category)
        .filter_map(|(preset, _)| preset_size(rules, preset))
        .filter(|(width, height)| is_wide(*width, *height) && *height > made.1)
        .collect();
    sizes.sort();
    let up_to = |most: u32| sizes.iter().copied().rfind(|(_, height)| *height <= most).unwrap_or(made);
    let limit = card_limit(screen.graphics_memory, [720, 1080, 1440, 2160]);
    let best = up_to((screen.height * 2).min(limit));
    let sized = |(width, height): (u32, u32)| drawn(width, height);
    let choices = Sizes {
        original: sized(made),
        original_is: "the game's own size",
        fits: sized(up_to(screen.height.min(limit))),
        best: sized(best),
        held: up_to(screen.height * 2) != best,
    }
    .choices();
    Some(Picture {
        key: None,
        standard: made.1.to_string(),
        now: now.1.to_string(),
        now_size: format!("{} x {}", now.0, now.1),
        choices,
        to_original: None,
    })
}

/// The size pack as it is, and as it is at the game's own size. The whole
/// pack rather than its height, since several presets can share one: ZombiU's
/// has "3840x2160" and "3840x2160 Experimental (Format, Res, Shaders)".
/// `None` when the pack is off, which is that size already.
fn to_original(id: &str, rules: &Rules, on: bool, asked: &BTreeMap<String, String>, made: u32) -> Option<(PackChange, PackChange)> {
    let choices = resized(rules, on, asked, made).ok()??;
    let pack = |choices| PackChange { id: id.to_string(), on: true, choices: settle(rules, choices).0 };
    Some((pack(asked), pack(&choices)))
}

/// What switching to this size changes in the pack: only its size, with
/// every other choice as it was. `None` when there is nothing to change: the
/// game's own size is what it has with the pack off.
fn resized(rules: &Rules, on: bool, asked: &BTreeMap<String, String>, height: u32) -> Result<Option<BTreeMap<String, String>>, String> {
    const GONE: &str = "That size isn't in the graphics pack any more. Open the settings again.";
    let category = size_choice(rules).ok_or(GONE)?;
    let made = settle(rules, &BTreeMap::new()).0;
    let is_made = made
        .get(category)
        .and_then(|name| rules.presets.iter().find(|p| p.category == category && p.name == *name))
        .and_then(|preset| Some((preset, preset_size(rules, preset)?.1)))
        .filter(|(_, own)| *own == height);
    if is_made.is_some() && !on {
        return Ok(None);
    }
    let (mut chosen, visible) = settle(rules, asked);
    let preset = is_made.map(|(preset, _)| preset).or_else(|| preset_of(rules, category, &visible, height)).ok_or(GONE)?;
    chosen.insert(category.to_string(), preset.name.clone());
    Ok(Some(chosen))
}

/// The pack that sets how large this title is drawn, whether it is on and
/// what was chosen in it.
fn size_pack_now(app: &AppHandle, title: &str) -> Option<(String, Rules, bool, BTreeMap<String, String>)> {
    as_it_is(app, size_pack(that_count(app, title))?)
}

/// The packs that a choice of Omoio's own can stand for: the community's, and
/// one of the player's only while it is on. Off, it would hide that choice.
fn that_count(app: &AppHandle, title: &str) -> Vec<(String, Rules)> {
    let is_on = |pack: &(String, Rules)| as_it_is(app, pack.clone()).is_some_and(|(_, _, on, _)| on);
    packs_for(app, title).into_iter().filter(|pack| pack.1.from == PutBy::Download || is_on(pack)).collect()
}

fn as_it_is(app: &AppHandle, (key, rules): (String, Rules)) -> Option<(String, Rules, bool, BTreeMap<String, String>)> {
    let text = data_dir(app).ok().and_then(|data| std::fs::read_to_string(data.join("settings.xml")).ok());
    let in_settings = text.map(|text| entries(&text)).unwrap_or_default();
    let entry = in_settings.iter().find(|entry| same_file(&entry.filename, &key));
    let (on, asked, _) = state(&rules, kept_for(&load_kept(app), &key, &rules), entry);
    Some((key, rules, on, asked))
}

/// How large this title is drawn. `None` without a pack for it.
pub fn picture(app: &AppHandle, title: &str, screen: &Screen) -> Option<Picture> {
    let (id, rules, on, asked) = size_pack_now(app, title)?;
    let picture = picture_of(&rules, on, &asked, screen)?;
    let to_original = to_original(&id, &rules, on, &asked, picture.standard.parse().ok()?);
    Some(Picture { to_original, ..picture })
}

/// Draws this title at one of the sizes `picture` offers, by its value.
/// Picking one is the player switching the pack on; Omoio never does by
/// itself.
pub fn set_picture(app: &AppHandle, title: &str, value: &str) -> Result<(), String> {
    let (id, rules, on, asked) =
        size_pack_now(app, title).ok_or("That pack isn't in the download any more. Download the packs again.")?;
    let height = value.parse().map_err(|_| "Couldn't set that picture size.")?;
    match resized(&rules, on, &asked, height)? {
        Some(choices) => set(app, Some(title), &PackChange { id, on: true, choices }),
        None => Ok(()),
    }
}

// ---- frames a second ----

const FRAMES: &str = "$targetFPS";

/// The rates offered, where a pack has them. The packs have 244 in place of
/// 240 (v987 and v991), and it is offered as that.
const STEPS: [u32; 5] = [60, 120, 144, 165, 240];

const IMAGINATORS_STOPS: &str = "Above Original, three parts can't be finished: the wrecking ball in Sky Fortress, target shooting in Golden Arcade, and the water cannon near the end of Enchanted Elven Forest. For those, pick Original and start the game again. Jumps are a little lower too.";
const SPEEDS_FOLLOW: &str = "The speed of some things in the game follows the frame rate.";
const SWAP_FORCE_FAULTS: &str = "It can have faults, most of all above 120. One player found the raft in Mudwater Hollow too fast.";
const SUPERCHARGERS_GLITCH: &str = "The game can glitch at high frame rates.";

/// What goes wrong in the Skylanders games, by the pack, and the words in its
/// makers' description that say so. Gone from there, that is mended, and the
/// description itself is shown as it is for any other pack. The raft is from
/// a player's report to the packs' makers, still open on 25 December 2026.
/// The rate each of these packs calls its default is the game's own: at it
/// their `vsyncFrequency` comes to the console's 60 refreshes a second, one
/// for each picture at 60 and two at 30 (read 2 January 2027).
const FAULTS: [(&str, &str, &str); 6] = [
    ("Skylanders: Spyro's Adventure/Mods/FPS", "tied to the frame rate", SPEEDS_FOLLOW),
    ("Skylanders: Giants/Mods/FPS", "tied to the frame rate", SPEEDS_FOLLOW),
    ("Skylanders Swap Force/Mods/FPS", "above 120 FPS", SWAP_FORCE_FAULTS),
    ("Skylanders Trap Team/Mods/FPS", "tied to the frame rate", SPEEDS_FOLLOW),
    ("Skylanders: Superchargers/Mods/FPS", "high FPS limit can result in glitches", SUPERCHARGERS_GLITCH),
    ("Skylanders Imaginators/Mods/FPS", "Sky Fortress", IMAGINATORS_STOPS),
];

/// The frame rate a preset's name gives, as "30 FPS (Default)" does. SWAP
/// Force's and Imaginators' packs name the game's own rate that way and set
/// no number for it, and Cemu then runs the 60 in their defaults (v987 and
/// v991, read 25 December 2026).
fn named_rate(name: &str) -> Option<f64> {
    let name = name.trim();
    let digits = name.find(|c: char| !c.is_ascii_digit())?;
    let rate = name[..digits].parse().ok()?;
    name[digits..].trim_start().to_ascii_lowercase().starts_with("fps").then_some(rate)
}

fn own_rate(vars: &[(String, f64)]) -> Option<f64> {
    vars.iter().find(|(var, _)| var == FRAMES).map(|(_, value)| *value)
}

/// The choice in a pack that sets the frame rate, and the rate the game has
/// without the pack, which is what the pack's own default stands for.
fn rate_choice(rules: &Rules) -> Option<(&str, f64)> {
    let category = &rules.presets.iter().find(|preset| own_rate(&preset.vars).is_some())?.category;
    let made = settle(rules, &BTreeMap::new()).0;
    let default = rules.presets.iter().find(|p| p.category == *category && made.get(category) == Some(&p.name))?;
    let rate = own_rate(&default.vars).or_else(|| named_rate(&default.name)).or_else(|| own_rate(&rules.defaults))?;
    Some((category.as_str(), rate))
}

/// The pack's choices with the game at this rate, and every other choice as
/// it was. `None` where the pack doesn't have it, or hides it behind another
/// choice.
fn at_rate(rules: &Rules, asked: &BTreeMap<String, String>, rate: u32) -> Option<BTreeMap<String, String>> {
    let (category, _) = rate_choice(rules)?;
    let has = |preset: &&Preset| preset.category == category && own_rate(&preset.vars) == Some(f64::from(rate));
    let preset = rules.presets.iter().find(has)?;
    let mut chosen = settle(rules, asked).0;
    chosen.insert(category.to_string(), preset.name.clone());
    let chosen = settle(rules, &chosen).0;
    (chosen.get(category) == Some(&preset.name)).then_some(chosen)
}

/// `None` for a pack with no rate above the game's own.
fn smooth_of(rules: &Rules, on: bool, asked: &BTreeMap<String, String>) -> Option<Smooth> {
    let (category, made) = rate_choice(rules)?;
    let offered = |step: &u32| (*step..=step + 4).find(|&rate| f64::from(rate) > made && at_rate(rules, asked, rate).is_some());
    let mut rates: Vec<u32> = STEPS.iter().filter_map(offered).collect();
    if rates.is_empty() {
        return None;
    }
    // What Cemu runs it at, whatever the preset is called: one without a
    // number of its own leaves the pack's.
    let chosen = settle(rules, asked).0;
    let picked = rules.presets.iter().find(|p| p.category == category && chosen.get(category) == Some(&p.name));
    let running = picked.and_then(|preset| own_rate(&preset.vars)).or_else(|| own_rate(&rules.defaults));
    let now = running.filter(|&rate| on && rate != made).map(|rate| rate.round() as u32);
    // One picked in Community packs is shown among them.
    if let Some(now) = now.filter(|now| !rates.contains(now)) {
        rates.push(now);
        rates.sort_unstable();
    }
    let known = FAULTS.iter().find(|(path, says, _)| rules.path == *path && rules.description.contains(says));
    let about = known.map_or_else(
        || {
            let (what, who) = about(&rules.description);
            format!("{what} {who}").trim().to_string()
        },
        |(_, _, fault)| fault.to_string(),
    );
    // Another pack's default can be a rate its makers chose over the game's.
    let own = FAULTS.iter().any(|(path, ..)| rules.path == *path).then_some(made.round() as u32);
    Some(Smooth { now, own, rates, screen: None, about })
}

/// The one pack with such a choice, as it is now. `None` with several.
fn smooth_pack_now(app: &AppHandle, title: &str) -> Option<(String, Rules, bool, BTreeMap<String, String>)> {
    let mut packs = that_count(app, title).into_iter().filter(|(_, rules)| smooth_of(rules, false, &BTreeMap::new()).is_some());
    let pack = packs.next().filter(|_| packs.next().is_none())?;
    as_it_is(app, pack)
}

pub fn smooth(app: &AppHandle, title: &str) -> Option<Smooth> {
    let (_, rules, on, asked) = smooth_pack_now(app, title)?;
    smooth_of(&rules, on, &asked)
}

/// Switches that pack on at this rate, or off for the game's own.
pub fn set_smooth(app: &AppHandle, title: &str, rate: Option<u32>) -> Result<(), String> {
    const GONE: &str = "That pack isn't in the download any more. Download the packs again.";
    let (id, rules, _, asked) = smooth_pack_now(app, title).ok_or(GONE)?;
    let choices = match rate {
        Some(rate) => at_rate(&rules, &asked, rate).ok_or(GONE)?,
        None => asked,
    };
    set(app, Some(title), &PackChange { id, on: rate.is_some(), choices })
}

/// Whether a pack that is on runs the game faster than the pack's own
/// default does, which is as the game was made. One that says nothing of a
/// frame rate, or has only the one, goes by its name.
///
/// The FPS++ packs, for Breath of the Wild and Xenoblade Chronicles X, are at
/// 60 by default and put it in place of "the normal static 30.0 float" those
/// games use (Breath of the Wild's patch_GameSpeed.asm, v991, read 25
/// December 2026), so theirs is measured from 30.
fn is_faster(rules: &Rules, asked: &BTreeMap<String, String>) -> bool {
    const RATES: [&str; 3] = [FRAMES, "$fpsLimitNormal", "$fpsLimit"];
    let frames = |asked: &BTreeMap<String, String>| {
        let chosen = settle(rules, asked).0;
        let var = |name: &str| {
            let picked = rules.presets.iter().filter(|preset| chosen.get(&preset.category) == Some(&preset.name));
            let mut vars = picked.flat_map(|preset| &preset.vars).chain(&rules.defaults);
            vars.find(|(var, _)| var == name).map(|(_, value)| *value)
        };
        match var("$advancedMode") {
            Some(1.0) => var("$fpsLimitAdvanced"),
            _ => RATES.into_iter().find_map(var),
        }
    };
    let named = || {
        let default = settle(rules, &BTreeMap::new()).0;
        let mut picked = rules.presets.iter().filter(|preset| default.get(&preset.category) == Some(&preset.name));
        picked.find(|preset| !preset.vars.iter().any(|(var, _)| RATES.contains(&var.as_str())) && named_rate(&preset.name).is_some())
    };
    let made = match named() {
        _ if rules.name.starts_with("FPS++") => Some(30.0),
        Some(preset) => named_rate(&preset.name),
        None => frames(&BTreeMap::new()),
    };
    match (frames(asked), made) {
        (Some(now), Some(made)) if now != made => now > made,
        _ => is_more_frames(&rules.name),
    }
}

/// The first such pack that is on for this title, by its name, and as it is.
pub fn faster(app: &AppHandle, title: &str) -> Option<(String, PackChange)> {
    packs_for(app, title).into_iter().find_map(|pack| {
        let (id, rules, on, choices) = as_it_is(app, pack)?;
        (on && is_faster(&rules, &choices)).then(|| (rules.name, PackChange { id, on, choices }))
    })
}

/// Switches a pack on or off with the choices made in it, keeps that, and
/// writes it into Cemu's settings.
pub fn set(app: &AppHandle, title: Option<&str>, change: &PackChange) -> Result<(), String> {
    let title = title.ok_or(NOT_PLAYED)?;
    let (key, rules) = packs_for(app, title)
        .into_iter()
        .find(|(key, _)| *key == change.id)
        .ok_or("That pack isn't in the download any more. Download the packs again.")?;
    let chosen = Kept::of(&rules, change);
    crate::core::files::change_list(&kept_path(app)?, |kept: &mut BTreeMap<String, Kept>| {
        if let Some(own) = own(&rules) {
            kept.insert(own.path.to_string(), chosen.clone());
        }
        kept.insert(key, chosen);
        true
    })
    .map_err(|_| "Couldn't save that choice.".to_string())?;
    write(app);
    Ok(())
}

/// Adds a pack the player picked to those Cemu reads, switched off, when it is
/// for one of `titles`, or else says `refusal` of it. Gives its name and every
/// title it is for.
pub fn add(
    app: &AppHandle,
    titles: &[String],
    refusal: &dyn Fn(&Rules) -> String,
    from: &Path,
    cancel: &Arc<AtomicBool>,
) -> Result<(String, Vec<String>), String> {
    emit(app, "checking", 0, 0);
    let data = data_dir(app)?;
    if added_packs::already_there(from, &data) {
        return Err(added_packs::ALREADY_THERE.to_string());
    }
    let found = added_packs::survey(from, titles, cancel)?;
    let not_written = |why: std::io::Error| {
        crate::omoio_log::line(&format!("Packs: couldn't add one: {why}"));
        let another = why.kind() == std::io::ErrorKind::CrossesDevices;
        if another { added_packs::ON_ANOTHER_DRIVE } else { added_packs::NOT_WRITTEN }.to_string()
    };
    std::fs::create_dir_all(&data).map_err(not_written)?;
    // Noted while it is there, so one Omoio is closed in the middle of goes
    // at the next start (`tidy_unpacking`).
    let note = crate::commands::unpacking_note(app)?;
    let part = part_in(&data);
    crate::leftovers::add(&note, &part);
    let stage = if from.is_dir() { "copying" } else { "extracting" };
    let fits = |rules: &Rules| added_packs::check_game(rules, titles, refusal);
    let added = added_packs::bring(from, &found, &fits, &part, cancel, &mut |done, total| emit(app, stage, done, total))
        .and_then(|rules| {
            let folder = added_packs::added(&data);
            std::fs::create_dir_all(&folder).map_err(not_written)?;
            let name = added_packs::folder_name(from);
            // Off before it is there, also where one of that name was on once.
            let place = archive::free_folder(&folder, &name);
            let key = key_for(&place, &data).ok_or(added_packs::NOT_WRITTEN)?;
            // In Cemu's settings too, should a game start this very moment.
            set_entry(&data, &key, true);
            keep(app, |kept| {
                kept.insert(key, Kept::default());
            })?;
            // A virus scanner may still be reading what was only now written.
            let started = std::time::Instant::now();
            let stopped = || cancel.load(Ordering::Relaxed);
            let patient = || !stopped() && started.elapsed() < archive::PATIENCE;
            match crate::core::files::move_folder_while(&part, &place, patient) {
                Ok(()) => Ok((rules.name, rules.title_ids)),
                Err(_) if stopped() => Err("cancelled".to_string()),
                Err(why) => Err(not_written(why)),
            }
        });
    crate::leftovers::remove(&note, &part);
    read_again();
    write(app);
    added
}

/// A name no other pack on its way in or out has, so the clean-up at the
/// start never takes one for another.
fn part_in(data: &Path) -> PathBuf {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    archive::partial(&data.join(format!("pack-{}", now.as_nanos())))
}

/// Has Cemu's settings say a pack is off, or nothing of it.
fn set_entry(data: &Path, key: &str, said: bool) {
    let _turn = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let settings = data.join("settings.xml");
    if let Ok(before) = std::fs::read_to_string(&settings) {
        let text = with_entry(&before, key, said, &Kept::default());
        if text != before {
            let _ = crate::core::files::replace(&settings, &text);
        }
    }
}

fn keep(app: &AppHandle, change: impl FnOnce(&mut BTreeMap<String, Kept>)) -> Result<(), String> {
    crate::core::files::change_list(&kept_path(app)?, |kept: &mut BTreeMap<String, Kept>| {
        change(kept);
        true
    })
    .map_err(|_| "Couldn't save that choice.".to_string())
}

/// Deletes a pack the player added, and nothing else: one that came any other
/// way isn't Omoio's to delete.
pub fn remove(app: &AppHandle, id: &str) -> Result<(), String> {
    const HELD: &str = "Couldn't remove that pack. Close Cemu and try again.";
    let data = data_dir(app)?;
    let there = all_packs(app).into_iter().any(|(key, rules)| key == id && rules.from == PutBy::Omoio);
    let pack = data.join(id).parent().map(Path::to_path_buf).filter(|_| there).ok_or("That pack isn't there any more.")?;
    if !added_packs::is_ours(&pack, &added_packs::added(&data)) {
        return Err(HELD.to_string());
    }
    let note = crate::commands::unpacking_note(app)?;
    let gone = part_in(&data);
    // Out of Cemu's sight whole, and only then deleted.
    crate::leftovers::add(&note, &gone);
    let moved = crate::core::files::move_folder(&pack, &gone);
    crate::leftovers::remove(&note, &gone);
    moved.map_err(|why| {
        crate::omoio_log::line(&format!("Packs: couldn't remove one: {why}"));
        HELD.to_string()
    })?;
    read_again();
    let _ = keep(app, |kept| {
        kept.remove(id);
    });
    set_entry(&data, id, false);
    Ok(())
}

/// What a file or folder dropped on the window is, when it is a pack: for
/// which of `games`, each with its Cemu title id, or why it can't go in.
/// Asked once it looks like one (`added_packs::looks_like_one`).
/// `unknown` says that some game's id isn't known until it is played.
pub fn dropped(app: &AppHandle, from: &Path, games: &[(Game, String)], unknown: bool) -> Option<DroppedPack> {
    let titles: Vec<String> = games.iter().map(|(_, title)| title.clone()).collect();
    let mut answer = DroppedPack::default();
    if data_dir(app).is_ok_and(|data| added_packs::already_there(from, &data)) {
        answer.why = Some(added_packs::ALREADY_THERE.to_string());
        return Some(answer);
    }
    match added_packs::survey(from, &titles, &AtomicBool::new(false)) {
        // Somebody's rules.txt, and no pack's: the import says what it is.
        // So for a game with a pack beside it.
        Err(why) if why == added_packs::NOT_A_PACK || why == added_packs::WHOLE_GAME => return None,
        // What can't be read may be a game's, whatever else is wrong with it
        // as a pack.
        Err(why) => {
            answer.game_unknown = added_packs::none_says_a_pack(from);
            answer.why = Some(why);
        }
        Ok(found) => match found.rules {
            None => answer.game_unknown = true,
            Some(rules) => {
                let fits = |title: &String| rules.title_ids.contains(title);
                answer.games = games.iter().filter(|(_, title)| fits(title)).map(|(game, _)| game.title.clone()).collect();
                answer.why = answer.games.is_empty().then(|| no_game(&rules, unknown));
                answer.name = rules.name;
            }
        },
    }
    Some(answer)
}

/// Which game a pack is for, when the library has none it fits: the first
/// part of its place in Cemu's list, where its makers put the game's name.
pub fn no_game(rules: &Rules, unknown: bool) -> String {
    let game = rules.path.split_once('/').map_or("", |(game, _)| game.trim());
    let game: String = if game.is_empty() { rules.title_ids[0].as_str() } else { game }.chars().take(80).collect();
    let mut said = format!(
        "This pack is for {game}, and no game in your library fits it. A pack is made for a game from one region, and doesn't work with another's."
    );
    if unknown {
        said.push_str(" If you have it as a disc image, play it once first, so Omoio knows which one it is.");
    }
    said
}

/// The packs on in another Cemu, by its settings.xml, that Omoio has in its
/// download and nobody has had a say in there, each with the choices made in
/// it, and how many Omoio's download hasn't. Older Cemus name a pack by its
/// whole path (Cafe/GraphicPack/GraphicPack2.cpp lines 90 to 97).
fn on_elsewhere<'a>(
    theirs: &str,
    packs: &'a [(String, Rules)],
    kept: &BTreeMap<String, Kept>,
    ours: &str,
) -> (Vec<(&'a str, &'a Rules, BTreeMap<String, String>)>, usize) {
    let ours = entries(ours);
    let (mut found, mut unknown) = (Vec::new(), 0);
    for entry in entries(theirs).into_iter().filter(|entry| !entry.disabled) {
        let name = entry.filename.replace('/', "\\");
        let inside = |key: &str| {
            let start = name.len().checked_sub(key.len()).filter(|start| *start == 0 || name[..*start].ends_with('\\'));
            start.is_some_and(|start| name[start..].eq_ignore_ascii_case(key))
        };
        let Some((key, rules)) = packs.iter().find(|(key, _)| inside(key)) else {
            unknown += 1;
            continue;
        };
        let touched = kept_for(kept, key, rules).is_some() || ours.iter().any(|entry| same_file(&entry.filename, key));
        if own(rules).is_none() && !rules.default_on && !touched {
            found.push((key.as_str(), rules, entry.choices));
        }
    }
    (found, unknown)
}

/// The packs that were on in an old Cemu, whose data is in `old`.
pub fn from_old(app: &AppHandle, old: &Path, holds: &mut Holds) {
    let theirs = std::fs::read_to_string(old.join("settings.xml")).unwrap_or_default();
    if installed(app).is_none() {
        holds.left.extend(counted(
            entries(&theirs).iter().filter(|entry| !entry.disabled).count(),
            "1 community pack was on in Cemu. Download the packs under Community packs on a Wii U game's page, then look again.",
            "{n} community packs were on in Cemu. Download the packs under Community packs on a Wii U game's page, then look again.",
        ));
        return;
    }
    let ours = data_dir(app).and_then(|data| std::fs::read_to_string(data.join("settings.xml")).map_err(|e| e.to_string()));
    let packs = all_packs(app);
    let (found, unknown) = on_elsewhere(&theirs, &packs, &load_kept(app), &ours.unwrap_or_default());
    for (key, rules, choices) in found {
        let Some(title) = rules.title_ids.first().cloned() else { continue };
        let change = PackChange { id: key.to_string(), on: true, choices };
        holds.packs.push(OldPack {
            id: key.to_string(),
            name: rules.name.clone(),
            games: rules.title_ids.clone(),
            unsure: false,
            switch_on: Box::new(move |app: &AppHandle| set(app, Some(&title), &change)),
        });
    }
    holds.stays.extend(counted(
        unknown,
        "1 community pack that isn't in the download Omoio uses.",
        "{n} community packs that aren't in the download Omoio uses.",
    ));
}

/// Whether Skylanders Imaginators takes the figures Cemu's figure maker
/// makes, which needs the Signature Patch on in the game that runs.
pub fn signature_patch(app: &AppHandle) -> MadeFigures {
    let started_with = STARTED_WITH
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
        // Omoio started after the game did, so the file is the best guide.
        .or_else(|| data_dir(app).ok().and_then(|data| std::fs::read_to_string(data.join("settings.xml")).ok()))
        .unwrap_or_default();
    made_figures(&all_packs(app), &load_kept(app), &started_with)
}

/// What `signature_patch` answers, from every pack in the download (none
/// before there is one), the packs as the user left them in Omoio, and the
/// settings.xml the game started with.
fn made_figures(packs: &[(String, Rules)], kept: &BTreeMap<String, Kept>, started_with: &str) -> MadeFigures {
    // The community's own before a copy of it the player put there.
    let named = |(_, rules): &&(String, Rules)| rules.path.eq_ignore_ascii_case(SIGNATURE_PATCH);
    let found = packs.iter().filter(named).find(|(_, rules)| own(rules).is_some()).or_else(|| packs.iter().find(named));
    let check = match found {
        None if !packs.iter().any(|(_, rules)| rules.from == PutBy::Download) => Check::NotDownloaded,
        None => Check::Missing,
        Some((key, rules)) if kept_for(kept, key, rules).map_or(rules.from == PutBy::Omoio, |kept| !kept.on) => Check::Off,
        Some((key, rules)) => {
            let entry = entries(started_with).into_iter().find(|entry| same_file(&entry.filename, key));
            if cemu_has_on(rules, entry.as_ref()) {
                Check::Passed
            } else {
                Check::NextStart
            }
        }
    };
    // Without the download, the last part of its path, which is also the
    // name its rules.txt gives.
    let pack = found.map_or_else(
        || SIGNATURE_PATCH.rsplit('/').next().unwrap_or(SIGNATURE_PATCH).to_string(),
        |(_, rules)| rules.name.clone(),
    );
    MadeFigures { check, pack }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Packs as their makers wrote them, CC0 like the rest. The Skylanders
    /// ones are the same in v987 and v991.
    const SPYRO: &str = include_str!("real_packs/spyros_adventure_fps.txt");
    const GIANTS: &str = include_str!("real_packs/giants_fps.txt");
    const FPS: &str = include_str!("real_packs/swap_force_fps.txt");
    const TRAP_TEAM: &str = include_str!("real_packs/trap_team_fps.txt");
    const SUPERCHARGERS: &str = include_str!("real_packs/superchargers_fps.txt");
    const IMAGINATORS: &str = include_str!("real_packs/imaginators_fps.txt");

    #[test]
    fn a_pack_is_read_as_cemu_reads_it() {
        let rules = parse_rules(FPS).unwrap();
        assert_eq!(rules.name, "FPS");
        assert_eq!(rules.path, "Skylanders Swap Force/Mods/FPS");
        assert_eq!(rules.title_ids, ["0005000010139200", "0005000010140400"]);
        assert_eq!(rules.version, 6);
        assert!(!rules.default_on);
        assert_eq!(rules.defaults, [("$targetFPS".to_string(), 60.0)]);
        assert_eq!(rules.presets.len(), 12);
        assert!(rules.presets[10].is_default);
        assert_eq!(kind(&rules.path), "Mods");
        assert_eq!(about(&rules.description).0, "Changes the game's FPS limit. Might have bugs, especially when going above 120 FPS.");
        // A `;` in a description that isn't quoted ends the line, as in Cemu.
        let cut = parse_rules(&FPS.replace("for Imaginators, added", "; added")).unwrap();
        assert_eq!(about(&cut.description).1, "Made by Mew00");
    }

    #[test]
    fn an_old_pack_or_one_without_titles_is_not_read() {
        assert!(parse_rules("[Definition]\ntitleIds = 1\npath = a/b\nversion = 2\n").is_none());
        assert!(parse_rules("[Definition]\npath = a/b\nversion = 6\n").is_none());
        assert!(parse_rules("[Preset]\nname = x\n[Definition]\ntitleIds = 1\npath = a\nversion = 6\n").is_none());
    }

    #[test]
    fn nothing_picked_takes_the_preset_marked_default() {
        let rules = parse_rules(FPS).unwrap();
        let (chosen, _) = settle(&rules, &BTreeMap::new());
        assert_eq!(chosen["FPS Limit"], "30 FPS (Default)");
        let asked = BTreeMap::from([("FPS Limit".to_string(), "60 FPS".to_string())]);
        assert_eq!(settle(&rules, &asked).0["FPS Limit"], "60 FPS");
        // A name the pack doesn't have falls back the same way.
        let asked = BTreeMap::from([("FPS Limit".to_string(), "999 FPS".to_string())]);
        assert_eq!(settle(&rules, &asked).0["FPS Limit"], "30 FPS (Default)");
    }

    #[test]
    fn presets_hide_and_show_with_what_else_is_picked() {
        let rules = parse_rules(
            r#"[Definition]
titleIds = 0005000010101c00
path = "Game/Graphics"
version = 6
[Preset]
name = 16:9
category = Aspect Ratio
$aspectRatioWidth = 16
$aspectRatioHeight = 9
[Preset]
name = 21:9
category = Aspect Ratio
$aspectRatioWidth = 21
$aspectRatioHeight = 9
[Preset]
name = 1920x1080
category = Resolution
condition = ((($aspectRatioWidth - 16) == 0) + (($aspectRatioHeight - 9) == 0)) == 2
[Preset]
name = 2560x1080
category = Resolution
condition = ((($aspectRatioWidth - 21) == 0) + (($aspectRatioHeight - 9) == 0)) == 2
"#,
        )
        .unwrap();
        let (chosen, visible) = settle(&rules, &BTreeMap::new());
        assert_eq!(chosen["Aspect Ratio"], "16:9");
        assert_eq!(chosen["Resolution"], "1920x1080");
        assert_eq!(visible, [true, true, true, false]);

        // Picking the wider screen hides the resolution picked before and
        // moves to the one that fits.
        let asked = BTreeMap::from([
            ("Aspect Ratio".to_string(), "21:9".to_string()),
            ("Resolution".to_string(), "1920x1080".to_string()),
        ]);
        let (chosen, visible) = settle(&rules, &asked);
        assert_eq!(chosen["Resolution"], "2560x1080");
        assert_eq!(visible, [true, true, false, true]);
        let shown = choices(&rules, &chosen, &visible);
        assert_eq!(shown[1].options, ["2560x1080"]);
    }

    #[test]
    fn expressions_follow_cemus_rules() {
        let constants = HashMap::from([("$a".to_string(), 7.0), ("$b".to_string(), 2.0)]);
        let whole = |text: &str| evaluate(text, &constants, true);
        let real = |text: &str| evaluate(text, &constants, false);
        assert_eq!(whole("$a / $b"), Some(3.0));
        assert_eq!(real("$a / $b"), Some(3.5));
        assert_eq!(whole("1 + 2 * 3"), Some(7.0));
        assert_eq!(whole("2 ^ 3 ^ 2"), Some(512.0));
        assert_eq!(whole("$a % $b == 1"), Some(1.0));
        assert_eq!(whole("-$b <= 0"), Some(1.0));
        assert_eq!(whole("$optionsshown <= 1"), None);
        assert_eq!(whole("(1 + 2"), None);
        assert_eq!(whole("1 / 0"), None);
        assert_eq!(real("0x10 + 0.5"), Some(16.5));
    }

    #[test]
    fn an_endless_expression_is_given_up_on() {
        let none = HashMap::new();
        for endless in ["(".repeat(100_000), "-".repeat(100_000), "2^".repeat(100_000)] {
            assert_eq!(evaluate(&endless, &none, false), None);
        }
        assert_eq!(evaluate(&format!("{}1{}", "(".repeat(20), ")".repeat(20)), &none, false), Some(1.0));
        assert_eq!(evaluate(&format!("{}1", "1+".repeat(500)), &none, false), Some(501.0));
    }

    #[test]
    fn a_vars_value_can_use_the_ones_before_it() {
        let found = vars(&[
            ("$width".to_string(), "1280".to_string()),
            ("$height:int".to_string(), "$width * 9 / 16".to_string()),
        ]);
        assert_eq!(found, [("$width".to_string(), 1280.0), ("$height".to_string(), 720.0)]);
    }

    #[test]
    fn a_pack_is_faster_only_above_its_own_default() {
        for (pack, by_default) in [(FPS, true), (IMAGINATORS, true), (TRAP_TEAM, false), (SUPERCHARGERS, false)] {
            let rules = parse_rules(pack).unwrap();
            assert!(is_faster(&rules, &picks(&[("FPS Limit", "60 FPS")])), "{}", rules.path);
            assert!(!is_faster(&rules, &picks(&[("FPS Limit", "20 FPS")])), "{}", rules.path);
            // Where the preset for 30 sets no number, Cemu runs the pack's 60.
            assert_eq!(is_faster(&rules, &BTreeMap::new()), by_default, "{}", rules.path);
        }
        // One whose default is 60 changes nothing at 60.
        for pack in [SPYRO, GIANTS] {
            let rules = parse_rules(pack).unwrap();
            assert!(!is_faster(&rules, &BTreeMap::new()), "{}", rules.path);
            assert!(is_faster(&rules, &picks(&[("FPS Limit", "120 FPS")])), "{}", rules.path);
        }
        // One without a frame rate of its own goes by its name.
        let named = |name: &str| parse_rules(&SIZES.replacen("name = ", &format!("name = {name} "), 1)).unwrap();
        assert!(is_faster(&named("60FPS"), &BTreeMap::new()));
        assert!(!is_faster(&named("High FPS Fixes"), &BTreeMap::new()));
    }

    #[test]
    fn a_pack_with_a_frame_limit_is_faster_above_what_the_game_was_made_for() {
        // Sonic Boom's, shortened.
        let uncapped = "[Definition]\ntitleIds = 1\nname = Uncapped Framerate\npath = a/Mods\nversion = 6\n\
            [Default]\n$fpsLimit = 60\n\
            [Preset]\nname = 120FPS Limit\ncategory = FPS Limit\n$fpsLimit = 120\n\
            [Preset]\nname = 60FPS Limit (Default)\ncategory = FPS Limit\ndefault = 1\n\
            [Preset]\nname = 30FPS Limit\ncategory = FPS Limit\n$fpsLimit = 30\n";
        let limit = |name: &str| picks(&[("FPS Limit", name)]);
        let rules = parse_rules(uncapped).unwrap();
        assert!(is_faster(&rules, &limit("120FPS Limit")));
        assert!(!is_faster(&rules, &limit("30FPS Limit")));
        // Breath of the Wild's, shortened, with the limit of its other mode.
        let zelda = "[Definition]\ntitleIds = 1\nname = FPS++\npath = a/Mods\nversion = 6\n\
            [Default]\n$advancedMode:int = 0\n$fpsLimitNormal = 60\n$fpsLimitAdvanced = 60\n\
            [Preset]\nname = Normal Settings\ncategory = Mode\ndefault = 1\n$advancedMode:int = 0\n\
            [Preset]\nname = Advanced Settings\ncategory = Mode\n$advancedMode:int = 1\n\
            [Preset]\nname = 60FPS Limit (Default)\ncategory = FPS Limit\ncondition = $advancedMode == 0\ndefault = 1\n$fpsLimitNormal = 60\n\
            [Preset]\nname = 30FPS Limit\ncategory = FPS Limit\ncondition = $advancedMode == 0\n$fpsLimitNormal = 30\n\
            [Preset]\nname = 120FPS\ncategory = Framerate Limit\ncondition = $advancedMode == 1\n$fpsLimitAdvanced = 120\n\
            [Preset]\nname = 30FPS\ncategory = Framerate Limit\ncondition = $advancedMode == 1\n$fpsLimitAdvanced = 30\n";
        let rules = parse_rules(zelda).unwrap();
        assert!(is_faster(&rules, &BTreeMap::new()), "its default is twice the game's own");
        assert!(!is_faster(&rules, &limit("30FPS Limit")));
        let advanced = |name: &str| picks(&[("Mode", "Advanced Settings"), ("Framerate Limit", name), ("FPS Limit", "30FPS Limit")]);
        assert!(is_faster(&rules, &advanced("120FPS")));
        assert!(!is_faster(&rules, &advanced("30FPS")));
    }

    #[test]
    fn the_size_pack_goes_to_original_and_back_to_the_very_preset_it_was_on() {
        // Two of the same height, as ZombiU's has.
        let second = "\n[Preset]\nname = 3840x2160 Experimental\ncategory = TV Resolution\n$width = 3840\n$height = 2160\n";
        let rules = parse_rules(&format!("{SIZES}{second}")).unwrap();
        let asked = picks(&[("TV Resolution", "3840x2160 Experimental"), ("Shadows", "High")]);
        let (had, put) = to_original("A", &rules, true, &asked, 720).unwrap();
        assert_eq!((had.on, &had.choices), (true, &asked));
        assert_eq!(put.choices, picks(&[("TV Resolution", "1280x720 (Default)"), ("Shadows", "High")]));
        assert_eq!(to_original("A", &rules, false, &asked, 720), None, "off is that size already");
    }

    #[test]
    fn the_rates_offered_are_the_packs_own_above_the_games() {
        let none = BTreeMap::new();
        let rates = |pack: &str| smooth_of(&parse_rules(pack).unwrap(), false, &none).map(|smooth| smooth.rates);
        for pack in [FPS, TRAP_TEAM, SUPERCHARGERS, IMAGINATORS] {
            assert_eq!(rates(pack), Some(vec![60, 120, 144, 165, 244]));
        }
        // At 60 by default: a game that runs at it by itself.
        for pack in [SPYRO, GIANTS] {
            assert_eq!(rates(pack), Some(vec![120, 144, 165, 244]));
        }
        assert_eq!(rates(SIZES), None, "a pack without a frame rate");
        let own = |pack: &str| smooth_of(&parse_rules(pack).unwrap(), true, &none).unwrap().own;
        assert_eq!([SPYRO, GIANTS, FPS, TRAP_TEAM, SUPERCHARGERS, IMAGINATORS].map(own), [60, 60, 30, 30, 30, 30].map(Some));
        assert_eq!(own(&TRAP_TEAM.replace("Skylanders Trap Team/", "Another game/")), None, "a pack whose default may not be the game's");
        let only = |rate: &str| {
            let rest = "[Definition]\ntitleIds = 1\nname = FPS\npath = a/Mods\nversion = 6\n[Default]\n$targetFPS = 30\n";
            rates(&format!("{rest}[Preset]\nname = 30 FPS\ndefault = 1\n[Preset]\nname = More\n$targetFPS = {rate}\n"))
        };
        assert_eq!(only("60"), Some(vec![60]));
        assert_eq!(only("20"), None, "nothing above the game's own");
    }

    #[test]
    fn a_rate_picked_before_or_in_community_packs_is_the_one_shown() {
        let limit = |name: &str| picks(&[("FPS Limit", name)]);
        for pack in [FPS, TRAP_TEAM, SUPERCHARGERS, IMAGINATORS] {
            let rules = parse_rules(pack).unwrap();
            let smooth = |on, asked: &BTreeMap<String, String>| smooth_of(&rules, on, asked).unwrap();
            assert_eq!(smooth(false, &limit("60 FPS")).now, None, "off is the game's own");
            assert_eq!(smooth(true, &limit("60 FPS")).now, Some(60));
            assert_eq!(smooth(true, &limit("244 FPS")).now, Some(244));
            let between = smooth(true, &limit("75 FPS"));
            assert_eq!((between.now, between.rates), (Some(75), vec![60, 75, 120, 144, 165, 244]));
        }
        // On without a choice made: Trap Team's is at 30, and SWAP Force's at
        // 60, whatever its preset is called.
        let untouched = |pack: &str| smooth_of(&parse_rules(pack).unwrap(), true, &BTreeMap::new()).unwrap().now;
        assert_eq!((untouched(TRAP_TEAM), untouched(FPS), untouched(GIANTS)), (None, Some(60), None));
    }

    #[test]
    fn a_new_rate_leaves_every_other_choice_as_it_was() {
        let more = "\n[Preset]\nname = Off\ncategory = Blur\ndefault = 1\n[Preset]\nname = On\ncategory = Blur\n";
        let rules = parse_rules(&TRAP_TEAM.replacen("[Control]", &format!("{more}\n[Control]"), 1)).unwrap();
        let asked = picks(&[("Blur", "On"), ("FPS Limit", "60 FPS")]);
        assert_eq!(at_rate(&rules, &asked, 144), Some(picks(&[("Blur", "On"), ("FPS Limit", "144 FPS")])));
        assert_eq!(at_rate(&rules, &asked, 240), None, "the pack has 244");
    }

    #[test]
    fn a_pack_switched_off_keeps_its_choices_and_cemu_is_told_only_that_it_is_off() {
        let more = "[Preset]\nname = Off\ncategory = Blur\ndefault = 1\n[Preset]\nname = On\ncategory = Blur\n\n[Control]";
        let rules = parse_rules(&TRAP_TEAM.replacen("[Control]", more, 1)).unwrap();
        let change = |on, choices| PackChange { id: "fps".to_string(), on, choices };
        let off = Kept::of(&rules, &change(false, picks(&[("Blur", "On"), ("FPS Limit", "144 FPS")])));
        let (on, asked, _) = state(&rules, Some(&off), None);
        assert_eq!(smooth_of(&rules, on, &asked).unwrap().now, None, "at the game's own rate");
        let again = Kept::of(&rules, &change(true, at_rate(&rules, &asked, 120).unwrap()));
        assert_eq!(again, Kept { on: true, choices: picks(&[("Blur", "On"), ("FPS Limit", "120 FPS")]) });
        assert!(with_entry(SETTINGS, "fps", true, &off).contains(r#"<Entry filename="fps" disabled="true"/>"#));
        assert_eq!(with_entry(SETTINGS, "fps", false, &off), SETTINGS);
    }

    #[test]
    fn a_name_gives_a_rate_only_when_it_starts_with_one() {
        assert_eq!(named_rate("30 FPS (Default)"), Some(30.0));
        assert_eq!(named_rate(" 60FPS Limit"), Some(60.0));
        for name in ["Normal Settings", "1280x720 (Default)", "Static FPS", "30", ""] {
            assert_eq!(named_rate(name), None, "{name}");
        }
    }

    #[test]
    fn every_skylanders_game_says_what_goes_wrong() {
        let about = |pack: &str| smooth_of(&parse_rules(pack).unwrap(), false, &BTreeMap::new()).unwrap().about;
        for (pack, says) in [
            (SPYRO, SPEEDS_FOLLOW),
            (GIANTS, SPEEDS_FOLLOW),
            (FPS, SWAP_FORCE_FAULTS),
            (TRAP_TEAM, SPEEDS_FOLLOW),
            (SUPERCHARGERS, SUPERCHARGERS_GLITCH),
            (IMAGINATORS, IMAGINATORS_STOPS),
        ] {
            assert_eq!(about(pack), says);
        }
        // A pack that no longer names them has its makers' own words, whole.
        let mended = about(&FPS.replace("above 120 FPS", ""));
        assert!(mended.starts_with("Changes the game's FPS limit."), "{mended}");
        assert!(mended.ends_with("Infinite fall fix by SuperSamus and Winner Nombre."), "{mended}");
    }

    #[test]
    fn only_the_debug_menus_that_upgrade_a_skylander_warn() {
        let warns = |pack: &str| DEBUG_MENUS.contains(&parse_rules(pack).unwrap().path.as_str());
        assert!(warns(include_str!("real_packs/spyros_adventure_debug_menu.txt")));
        assert!(warns(include_str!("real_packs/giants_debug_menu.txt")));
        assert!(!warns(include_str!("real_packs/trap_team_debug_menu.txt")));
        assert!(!warns(GIANTS));
    }

    #[test]
    fn a_title_id_without_its_leading_zeros_is_the_same_title() {
        let rules = parse_rules(include_str!("real_packs/lego_dimensions_resolution.txt")).unwrap();
        assert_eq!(rules.title_ids, ["0005000010194200", "0005000010195d00"]);
        // An older pack, one list of sizes, wide ones among them.
        let picture = picture_of(&rules, false, &BTreeMap::new(), &screen(1440, 20)).unwrap();
        let sizes: Vec<&str> = picture.choices.iter().map(|choice| choice.value.as_str()).collect();
        assert_eq!(sizes, ["720", "1440", "2160"]);
    }

    /// A resolution pack as the community writes them for the Wii U.
    const SIZES: &str = r#"[Definition]
titleIds = 0005000010140400
name = Resolution
path = "A Game/Graphics"
description = Changes the size.||Made for this test.
version = 6
[Default]
$width = 1280
$height = 720
$shadows = 1
[Preset]
name = 1280x720 (Default)
category = TV Resolution
default = 1
[Preset]
name = 640x360
category = TV Resolution
$width = 640
$height = 360
[Preset]
name = 1920x1080
category = TV Resolution
$width = 1920
$height = 1080
[Preset]
name = 2560x1440
category = TV Resolution
$width = 2560
$height = 1440
[Preset]
name = 3200x1800
category = TV Resolution
$width = 3200
$height = 1800
[Preset]
name = 3840x2160 (4K)
category = TV Resolution
$width = 3840
$height = 2160
[Preset]
name = 5120x2880
category = TV Resolution
$width = 5120
$height = 2880
[Preset]
name = 3440x1440
category = TV Resolution
$width = 3440
$height = 1440
[Preset]
name = Medium
category = Shadows
default = 1
$shadows = 1
[Preset]
name = High
category = Shadows
$shadows = 2
"#;

    fn screen(height: u32, gib: u64) -> Screen {
        Screen { width: height * 16 / 9, height, graphics_memory: gib << 30 }
    }

    fn picks(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(category, preset)| (category.to_string(), preset.to_string())).collect()
    }

    #[test]
    fn a_games_sizes_go_by_the_screen_the_card_and_the_pack() {
        let rules = parse_rules(SIZES).unwrap();
        let at = |height, gib| {
            let picture = picture_of(&rules, false, &BTreeMap::new(), &screen(height, gib));
            picture.unwrap().choices.into_iter().map(|choice| choice.value).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(at(720, 16), "720 1440");
        assert_eq!(at(1080, 16), "720 1080 2160");
        assert_eq!(at(1440, 20), "720 1440 2160");
        assert_eq!(at(2160, 16), "720 2160");
        assert_eq!(at(1080, 4), "720 1080");
        assert_eq!(at(1440, 8), "720 1440");
        assert_eq!(at(1440, 2), "720", "nothing larger for this card");
        // Set larger all the same, it is still said how large.
        let large = picture_of(&rules, true, &picks(&[("TV Resolution", "1920x1080")]), &screen(1440, 0)).unwrap();
        assert_eq!((large.now_size.as_str(), large.standard.as_str()), ("1920 x 1080", "720"));
        let choices = picture_of(&rules, false, &BTreeMap::new(), &screen(1440, 20)).unwrap().choices;
        assert_eq!(choices[2].what, "Graphics pack, 3840 x 2160");
    }

    #[test]
    fn a_new_size_leaves_every_other_choice_as_it_was() {
        let rules = parse_rules(SIZES).unwrap();
        let screen = screen(1440, 20);
        let asked = picks(&[("TV Resolution", "1920x1080"), ("Shadows", "High")]);
        // One the player set that is none of the three.
        let before = picture_of(&rules, true, &asked, &screen).unwrap();
        assert_eq!((before.now.as_str(), before.now_size.as_str()), ("1080", "1920 x 1080"));
        assert!(before.choices.iter().all(|choice| choice.value != before.now));
        for choice in &before.choices {
            let chosen = resized(&rules, true, &asked, choice.value.parse().unwrap()).unwrap().unwrap();
            assert_eq!(chosen["Shadows"], "High");
            assert_eq!(picture_of(&rules, true, &chosen, &screen).unwrap().now, choice.value, "reads back as it was set");
        }
        assert_eq!(resized(&rules, true, &asked, 2160).unwrap().unwrap()["TV Resolution"], "3840x2160 (4K)");
        assert_eq!(resized(&rules, true, &asked, 720).unwrap().unwrap()["TV Resolution"], "1280x720 (Default)");
        assert!(resized(&rules, true, &asked, 999).is_err());
    }

    #[test]
    fn the_games_own_size_switches_no_pack_on() {
        let rules = parse_rules(SIZES).unwrap();
        let none = BTreeMap::new();
        assert_eq!(resized(&rules, false, &none, 720), Ok(None));
        assert_eq!(resized(&rules, false, &none, 1440).unwrap().unwrap()["TV Resolution"], "2560x1440");
        assert_eq!(picture_of(&rules, false, &none, &screen(1440, 20)).unwrap().now, "720");
    }

    #[test]
    fn a_picture_of_another_shape_is_left_to_the_player() {
        let rules = parse_rules(SIZES).unwrap();
        let asked = picks(&[("TV Resolution", "3440x1440")]);
        assert_eq!(picture_of(&rules, true, &asked, &screen(1440, 20)), None);
    }

    #[test]
    fn only_one_clear_pack_of_sizes_counts() {
        let rules = parse_rules(SIZES).unwrap();
        assert_eq!(size_choice(&rules), Some("TV Resolution"));
        assert_eq!(size_choice(&parse_rules(&SIZES.replace("TV Resolution", "Mirror")).unwrap()), None);
        let one = ("A".to_string(), rules.clone());
        assert_eq!(size_pack(vec![one.clone()]).unwrap().0, "A");
        assert_eq!(size_pack(vec![one.clone(), ("B".to_string(), rules)]), None);

        // An older pack, without categories: every preset has to be a size.
        let old = |last: &str| {
            parse_rules(&format!(
                "[Definition]\ntitleIds = 1\nname = a\npath = \"a/Graphics\"\nversion = 4\n\
                 [Preset]\nname = 720p\n$width = 1280\n$height = 720\n[Preset]\nname = 1080p\n$width = 1920\n$height = 1080\n{last}"
            ))
            .unwrap()
        };
        assert_eq!(size_choice(&old("")), Some(""));
        assert_eq!(size_choice(&old("[Preset]\nname = High shadows\n$shadows = 2\n")), None);
    }

    const SETTINGS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<content>\n\t<GraphicPack>\n\t\t<Entry filename=\"graphicPacks\\downloadedGraphicPacks\\A\\rules.txt\">\n\t\t\t<Preset>\n\t\t\t\t<category>FPS Limit</category>\n\t\t\t\t<preset>60 FPS</preset>\n\t\t\t</Preset>\n\t\t</Entry>\n\t\t<Entry filename=\"graphicPacks\\downloadedGraphicPacks\\B\\rules.txt\" disabled=\"true\"/>\n\t</GraphicPack>\n</content>\n";

    #[test]
    fn entries_are_read_as_cemu_writes_them() {
        let found = entries(SETTINGS);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].filename, r"graphicPacks\downloadedGraphicPacks\A\rules.txt");
        assert!(!found[0].disabled);
        assert_eq!(found[0].choices["FPS Limit"], "60 FPS");
        assert!(found[1].disabled);
        assert!(found[1].choices.is_empty());
    }

    #[test]
    fn an_entry_is_replaced_added_or_taken_away() {
        let on = Kept {
            on: true,
            choices: BTreeMap::from([("FPS Limit".to_string(), "30 FPS (Default)".to_string())]),
        };
        let a = r"graphicPacks\downloadedGraphicPacks\A\rules.txt";
        let b = r"graphicPacks\downloadedGraphicPacks\B\rules.txt";
        let text = with_entry(SETTINGS, a, false, &on);
        assert_eq!(entries(&text)[0].choices["FPS Limit"], "30 FPS (Default)");
        assert_eq!(entries(&text).len(), 2);

        // Off, a pack that is off without an entry loses it; one Cemu has on
        // by default is marked disabled.
        let off = Kept::default();
        let text = with_entry(SETTINGS, a, false, &off);
        assert_eq!(entries(&text).len(), 1);
        let text = with_entry(SETTINGS, a, true, &off);
        assert!(entries(&text).iter().any(|e| same_file(&e.filename, a) && e.disabled));

        // Turning the disabled one on.
        let text = with_entry(SETTINGS, b, true, &Kept { on: true, choices: BTreeMap::new() });
        assert!(entries(&text).iter().all(|e| !e.disabled));

        // Added to an empty list, and to a file without one.
        let empty = "<content>\n\t<GraphicPack/>\n</content>\n";
        assert_eq!(entries(&with_entry(empty, a, false, &on)).len(), 1);
        let none = "<content>\n\t<check_update>false</check_update>\n</content>\n";
        let text = with_entry(none, a, false, &on);
        assert_eq!(entries(&text).len(), 1);
        assert!(text.contains("<check_update>false</check_update>"));
    }

    #[test]
    fn a_packs_settings_name_is_its_path_from_cemus_data_folder() {
        let data = Path::new("C:/x/portable");
        assert_eq!(
            key_for(&downloaded(data).join("SkylandersSwapForce").join("Mods").join("FPS"), data).unwrap(),
            r"graphicPacks\downloadedGraphicPacks\SkylandersSwapForce\Mods\FPS\rules.txt"
        );
    }

    /// The Signature Patch's rules.txt as the graphic packs' v987 has it,
    /// read 7 October 2026.
    const SIGNATURE: &str = "[Definition]\ntitleIds =  00050000101F4D00,00050000101FB100,0005000010205E00\nname = Signature Patch\npath = \"Skylanders Imaginators/Mods/Signature Patch\"\ndescription = This patch removes the check for a factory's signature on dumps of characters released for Skylanders Imaginators, allowing for unique UIDs and unreleased characters to be generated.||Made by Winner Nombre with help from MusicDisc, MoltenLavaCore, and NefariousTechSupport.\nversion = 7";

    const SIGNATURE_KEY: &str = r"graphicPacks\downloadedGraphicPacks\SkylandersImaginators\Mods\SignaturePatch\rules.txt";
    const A: &str = r"graphicPacks\downloadedGraphicPacks\A\rules.txt";
    const B: &str = r"graphicPacks\downloadedGraphicPacks\B\rules.txt";

    /// The two packs SETTINGS names, A the FPS pack and B one its makers
    /// have on, beside the Signature Patch.
    fn three_packs() -> Vec<(String, Rules)> {
        let mut on_by_default = parse_rules(FPS).unwrap();
        on_by_default.default_on = true;
        vec![
            (A.to_string(), parse_rules(FPS).unwrap()),
            (B.to_string(), on_by_default),
            (SIGNATURE_KEY.to_string(), parse_rules(SIGNATURE).unwrap()),
        ]
    }

    fn has_on(text: &str, key: &str) -> bool {
        entries(text).iter().any(|entry| same_file(&entry.filename, key) && !entry.disabled)
    }

    #[test]
    fn packs_on_in_another_cemu_come_unless_somebody_chose_in_omoio() {
        let packs = three_packs();
        let entry = |key: &str, rest: &str| format!("<Entry filename=\"{key}\"{rest}");
        let theirs = |entries: &[String]| format!("<content><GraphicPack>{}</GraphicPack></content>", entries.concat());
        let chosen = "><Preset><category>Speed</category><preset>60</preset></Preset></Entry>";
        // An older Cemu's whole path, with the other separators.
        let all = theirs(&[
            entry(&format!("D:/Cemu/{}", A.replace('\\', "/")), chosen),
            entry(B, "/>"),
            entry(SIGNATURE_KEY, "/>"),
            entry("graphicPacks\\Mine\\rules.txt", "/>"),
        ]);
        let mut kept = BTreeMap::new();
        let found = |theirs: &str, kept: &BTreeMap<String, Kept>, ours: &str| {
            let (found, unknown) = on_elsewhere(theirs, &packs, kept, ours);
            (found.into_iter().map(|(key, _, choices)| (key.to_string(), choices)).collect::<Vec<_>>(), unknown)
        };
        let speed = BTreeMap::from([("Speed".to_string(), "60".to_string())]);
        assert_eq!(found(&all, &kept, ""), (vec![(A.to_string(), speed)], 1));
        assert_eq!(found(&theirs(&[entry(A, " disabled=\"true\"/>")]), &kept, ""), (vec![], 0));
        assert!(found(&all, &kept, &theirs(&[entry(A, " disabled=\"true\"/>")])).0.is_empty());
        kept.insert(A.to_string(), Kept::default());
        assert!(found(&all, &kept, "").0.is_empty(), "switched off in Omoio");
    }

    #[test]
    fn the_signature_patch_is_omoios_own_and_the_rest_are_not() {
        let signature = parse_rules(SIGNATURE).unwrap();
        assert!(own(&signature).is_some());
        assert!(!signature.default_on, "its makers leave it off");
        assert_eq!(kind(&signature.path), "Mods");
        assert!(own(&parse_rules(FPS).unwrap()).is_none());
        // Its path is matched whatever its case.
        let lower = SIGNATURE.replace("Skylanders Imaginators/Mods", "skylanders imaginators/mods");
        assert!(own(&parse_rules(&lower).unwrap()).is_some());
    }

    #[test]
    fn omoios_own_pack_is_written_on_and_the_others_are_left_as_they_were() {
        let text = settings_with(SETTINGS, &three_packs(), &BTreeMap::new());
        let found = entries(&text);
        assert_eq!(found.len(), 3);
        assert!(has_on(&text, SIGNATURE_KEY));
        assert_eq!(found[0].choices["FPS Limit"], "60 FPS");
        assert!(found[1].disabled);
        assert!(text.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<content>\n"));

        // Written once: the next game finds nothing to change, nor in the
        // shape Cemu writes the entry back in.
        assert_eq!(settings_with(&text, &three_packs(), &BTreeMap::new()), text);
        let cemu = SETTINGS.replace("</GraphicPack>", &format!("<Entry filename=\"{SIGNATURE_KEY}\"/>\n\t</GraphicPack>"));
        assert_eq!(settings_with(&cemu, &three_packs(), &BTreeMap::new()), cemu);

        // Off in Cemu alone, Omoio writes it on again.
        let disabled = SETTINGS.replace("</GraphicPack>", &format!("<Entry filename=\"{SIGNATURE_KEY}\" disabled=\"true\"/>\n\t</GraphicPack>"));
        assert!(has_on(&settings_with(&disabled, &three_packs(), &BTreeMap::new()), SIGNATURE_KEY));

        // Added to a file with no packs on yet.
        let empty = "<content>\n\t<GraphicPack/>\n</content>\n";
        let text = settings_with(empty, &three_packs(), &BTreeMap::new());
        assert_eq!(entries(&text).len(), 1);
        assert!(has_on(&text, SIGNATURE_KEY));
    }

    #[test]
    fn omoios_own_pack_switched_off_in_omoio_stays_off() {
        let off = BTreeMap::from([(SIGNATURE_KEY.to_string(), Kept::default())]);
        assert_eq!(settings_with(SETTINGS, &three_packs(), &off), SETTINGS, "never written");
        let written = settings_with(SETTINGS, &three_packs(), &BTreeMap::new());
        let text = settings_with(&written, &three_packs(), &off);
        assert!(!entries(&text).iter().any(|entry| same_file(&entry.filename, SIGNATURE_KEY)));
        assert_eq!(entries(&text).len(), 2);

        // Switched on again, it is written as kept.
        let on = BTreeMap::from([(SIGNATURE_KEY.to_string(), Kept { on: true, choices: BTreeMap::new() })]);
        assert!(has_on(&settings_with(&text, &three_packs(), &on), SIGNATURE_KEY));

        // Off is kept under the pack's path too, so it stays off when a later
        // download moves its folder.
        let moved = r"graphicPacks\downloadedGraphicPacks\Imaginators\SignaturePatch\rules.txt";
        let packs = vec![(moved.to_string(), parse_rules(SIGNATURE).unwrap())];
        let off_by_path = BTreeMap::from([(SIGNATURE_PATCH.to_string(), Kept::default())]);
        assert_eq!(settings_with(SETTINGS, &packs, &off_by_path), SETTINGS, "never written");
        assert_eq!(made_figures(&packs, &off_by_path, SETTINGS).check, Check::Off);
        assert!(has_on(&settings_with(SETTINGS, &packs, &BTreeMap::new()), moved));
    }

    #[test]
    fn a_pack_the_player_added_is_off_until_they_switch_it_on() {
        let key = r"graphicPacks\omoioAdded\Mine\rules.txt";
        // One that asks to be on, and copies the path of Omoio's own.
        let mut rules = parse_rules(&format!("{SIGNATURE}\ndefault = 1")).unwrap();
        assert!(own(&rules).is_some() && rules.default_on);
        rules.from = PutBy::Omoio;
        assert!(own(&rules).is_none(), "only the community's is Omoio's own");
        assert_eq!(state(&rules, None, None), (false, BTreeMap::new(), false));
        let packs = [(key.to_string(), rules)];
        let empty = "<content>\n\t<GraphicPack/>\n</content>\n";
        let text = settings_with(empty, &packs, &BTreeMap::new());
        assert!(text.contains(&format!("filename=\"{key}\" disabled=\"true\"")), "{text}");
        // Cemu ends a line at a lone carriage return and skips a value with
        // half a quote, so it has either of these on.
        for hidden in ["\ndescription = x\rdefault = 1", "\ndefault = \"0\ndefault = 1"] {
            let mut rules = parse_rules(&format!("{SIGNATURE}{hidden}")).unwrap();
            assert!(!rules.default_on);
            rules.from = PutBy::Omoio;
            let text = settings_with(empty, &[(key.to_string(), rules)], &BTreeMap::new());
            assert!(text.contains("disabled=\"true\""), "{text}");
        }
        assert!(parse_rules(&format!("\u{feff}{SIGNATURE}")).is_some());
        let on = BTreeMap::from([(key.to_string(), Kept { on: true, choices: BTreeMap::new() })]);
        assert!(has_on(&settings_with(&text, &packs, &on), key));
        assert_eq!(made_figures(&packs, &BTreeMap::new(), "").check, Check::Off);
        assert_eq!(made_figures(&[], &BTreeMap::new(), "").check, Check::NotDownloaded);
    }

    #[test]
    fn a_new_download_leaves_added_packs_and_tells_whose_the_others_are() {
        use std::io::Write;
        let data = std::env::temp_dir().join(format!("omoio-packs-both-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let zipped = |names: &[&str]| {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            for name in names {
                zip.start_file(format!("{name}/rules.txt"), zip::write::SimpleFileOptions::default()).unwrap();
                zip.write_all(FPS.as_bytes()).unwrap();
            }
            zip.finish().unwrap().into_inner()
        };
        assert_eq!(put_in_place(&zipped(&["Game/FPS"]), &data, "v1").unwrap(), 1);
        for mine in [downloaded(&data).join("Game").join("Mine"), added_packs::added(&data).join("Added")] {
            std::fs::create_dir_all(&mine).unwrap();
            std::fs::write(mine.join("rules.txt"), FPS).unwrap();
            std::fs::write(mine.join("patch_fps.asm"), "x").unwrap();
        }
        assert_eq!(put_in_place(&zipped(&["Game/FPS", "Game/New"]), &data, "v2").unwrap(), 3);
        assert_eq!(release_in(&data).as_deref(), Some("v2"));
        let found: Vec<(String, PutBy, bool)> =
            read_all(&data, true).into_iter().map(|(key, rules)| (key, rules.from, rules.changes_code)).collect();
        assert_eq!(
            found,
            [
                (r"graphicPacks\downloadedGraphicPacks\Game\FPS\rules.txt".to_string(), PutBy::Download, false),
                (r"graphicPacks\downloadedGraphicPacks\Game\Mine\rules.txt".to_string(), PutBy::Hand, true),
                (r"graphicPacks\downloadedGraphicPacks\Game\New\rules.txt".to_string(), PutBy::Download, false),
                (r"graphicPacks\omoioAdded\Added\rules.txt".to_string(), PutBy::Omoio, true),
            ]
        );
        assert_eq!(read_all(&data, false).len(), 1, "added ones are there without the download");
        let _ = std::fs::remove_dir_all(&data);
    }

    /// As a mod's own guide has players put it there, before Omoio kept a list.
    #[test]
    fn a_mod_put_among_the_downloads_long_ago_is_still_on_after_the_first_update() {
        use std::io::Write;
        let data = std::env::temp_dir().join(format!("omoio-packs-first-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let mods = downloaded(&data).join("SkylandersImaginators").join("Mods");
        for (name, rules) in [("SignaturePatch", SIGNATURE), ("Some Mod", FPS)] {
            std::fs::create_dir_all(mods.join(name)).unwrap();
            std::fs::write(mods.join(name).join("rules.txt"), rules).unwrap();
        }
        std::fs::create_dir_all(mods.join("Some Mod/content/audio")).unwrap();
        std::fs::write(mods.join("Some Mod/content/audio/a.pak"), "voices").unwrap();
        std::fs::write(downloaded(&data).join("version.txt"), "v1").unwrap();
        let key = r"graphicPacks\downloadedGraphicPacks\SkylandersImaginators\Mods\Some Mod\rules.txt";
        let settings = format!("<content><GraphicPack><Entry filename=\"{key}\"/></GraphicPack></content>");

        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("SkylandersImaginators/Mods/SignaturePatch/rules.txt", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(format!("{SIGNATURE}\n# newer").as_bytes()).unwrap();
        put_in_place(&zip.finish().unwrap().into_inner(), &data, "v2").unwrap();

        assert_eq!(std::fs::read_to_string(mods.join("Some Mod/content/audio/a.pak")).unwrap(), "voices");
        let all = read_all(&data, true);
        let (_, rules) = all.iter().find(|(found, _)| found == key).expect("it is still shown");
        assert_eq!(rules.from, PutBy::Hand);
        let on = |text: &str| state(rules, None, entries(text).iter().find(|entry| same_file(&entry.filename, key))).0;
        assert!(on(&settings));
        let written = settings_with(&settings, &all, &BTreeMap::new());
        assert!(on(&written) && has_on(&written, key), "{written}");
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_pack_copied_in_by_hand_means_reading_them_again() {
        let data = std::env::temp_dir().join(format!("omoio-packs-by-hand-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(downloaded(&data)).unwrap();
        std::fs::write(downloaded(&data).join("version.txt"), "v1").unwrap();
        let before = seen_in(&data);
        assert_eq!(seen_in(&data), before);
        std::thread::sleep(std::time::Duration::from_millis(50));
        std::fs::create_dir(downloaded(&data).join("My mod")).unwrap();
        assert_ne!(seen_in(&data), before);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn packs_the_user_changed_are_still_written_as_they_left_them() {
        let thirty = BTreeMap::from([("FPS Limit".to_string(), "30 FPS (Default)".to_string())]);
        let kept = BTreeMap::from([
            (A.to_string(), Kept { on: true, choices: thirty }),
            (B.to_string(), Kept { on: true, choices: BTreeMap::new() }),
            (r"graphicPacks\downloadedGraphicPacks\Gone\rules.txt".to_string(), Kept { on: true, choices: BTreeMap::new() }),
        ]);
        let text = settings_with(SETTINGS, &three_packs(), &kept);
        let found = entries(&text);
        assert_eq!(found[0].choices["FPS Limit"], "30 FPS (Default)");
        assert!(has_on(&text, B));
        assert!(has_on(&text, SIGNATURE_KEY));
        // A pack no longer in the download is left alone.
        assert!(!found.iter().any(|entry| entry.filename.contains("Gone")));
        assert_eq!(found.len(), 3);
    }

    #[test]
    fn the_list_says_why_omoios_own_pack_is_on_and_what_off_costs() {
        let signature = parse_rules(SIGNATURE).unwrap();
        let (on, chosen, changed) = state(&signature, None, None);
        assert!(on && chosen.is_empty() && !changed);
        assert_eq!(on_because(&signature, on, changed).as_deref(), Some(OWN_PACKS[0].reason));

        let (on, _, changed) = state(&signature, Some(&Kept::default()), None);
        assert!(!on);
        assert_eq!(on_because(&signature, on, changed).as_deref(), Some(OWN_PACKS[0].when_off));

        // Off in Cemu alone, the list shows it on, as it will be next game.
        let disabled = Entry {
            start: 0,
            end: 0,
            filename: SIGNATURE_KEY.to_string(),
            disabled: true,
            choices: BTreeMap::new(),
        };
        assert!(state(&signature, None, Some(&disabled)).0);

        // A pack that waits for the user says nothing, and one its makers
        // have on says so until someone changes it.
        let fps = parse_rules(FPS).unwrap();
        assert_eq!(state(&fps, None, None), (false, BTreeMap::new(), false));
        assert_eq!(on_because(&fps, false, false), None);
        let mut advised = fps.clone();
        advised.default_on = true;
        assert!(on_because(&advised, true, false).is_some());
        assert!(on_because(&advised, true, true).is_none());
    }

    #[test]
    fn omoios_own_packs_say_why_in_plain_sentences() {
        const BANNED: [&str; 9] = ["seamless", "effortless", "powerful", "robust", "elevate", "unlock", "simply", "just", "leverage"];
        for own in OWN_PACKS {
            for line in [own.reason, own.when_off] {
                assert!(line.ends_with('.'), "{line}");
                assert!(!line.contains('\u{2014}') && !line.contains('!'), "{line}");
                let lower = line.to_lowercase();
                let mut words = lower.split(|c: char| !c.is_alphabetic());
                assert!(!words.any(|word| BANNED.contains(&word)), "{line}");
            }
        }
    }

    #[test]
    fn imaginators_takes_made_figures_only_with_the_patch_in_the_game_that_runs() {
        let none = BTreeMap::new();
        let written = settings_with(SETTINGS, &three_packs(), &none);
        let check = |packs: &[(String, Rules)], kept: &BTreeMap<String, Kept>, started_with: &str| {
            made_figures(packs, kept, started_with).check
        };

        // Not downloaded, or not in the download.
        assert_eq!(check(&[], &none, &written), Check::NotDownloaded);
        assert_eq!(check(&three_packs()[..2], &none, &written), Check::Missing);
        assert_eq!(made_figures(&[], &none, "").pack, "Signature Patch");

        assert_eq!(check(&three_packs(), &none, &written), Check::Passed);
        assert_eq!(made_figures(&three_packs(), &none, &written).pack, "Signature Patch");

        // On, but the game started before it was written in, as when the
        // packs were downloaded or it was switched on while the game ran.
        assert_eq!(check(&three_packs(), &none, SETTINGS), Check::NextStart);
        let on = BTreeMap::from([(SIGNATURE_KEY.to_string(), Kept { on: true, choices: BTreeMap::new() })]);
        assert_eq!(check(&three_packs(), &on, SETTINGS), Check::NextStart);
        assert_eq!(check(&three_packs(), &on, &written), Check::Passed);

        // Switched off in Omoio, whatever the game started with.
        let off = BTreeMap::from([(SIGNATURE_KEY.to_string(), Kept::default())]);
        assert_eq!(check(&three_packs(), &off, &written), Check::Off);
        assert_eq!(check(&three_packs(), &off, SETTINGS), Check::Off);
    }

    /// The Signature Patch in the download Omoio's Cemu has on this machine,
    /// found by its path. Skipped where the packs aren't downloaded.
    #[test]
    fn the_downloaded_signature_patch_is_found_by_its_path() {
        let Some(local) = std::env::var_os("LOCALAPPDATA") else {
            return;
        };
        let data = Path::new(&local).join("Omoio").join("cemu").join("portable");
        let packs = downloaded(&data);
        if !packs.is_dir() {
            return;
        }
        let mut found = Vec::new();
        walk(&packs, &mut found);
        let all: Vec<(String, Rules)> = found
            .iter()
            .filter_map(|dir| Some((key_for(dir, &data)?, parse_rules(&std::fs::read_to_string(dir.join("rules.txt")).ok()?)?)))
            .collect();
        let ours: Vec<&(String, Rules)> = all.iter().filter(|(_, rules)| own(rules).is_some()).collect();
        assert_eq!(ours.len(), 1, "one pack is Omoio's own");
        let (key, rules) = ours[0];
        assert_eq!(rules.name, "Signature Patch");
        assert!(!rules.default_on);
        assert!(rules.title_ids.iter().any(|id| id == "00050000101f4d00"));
        println!("{key}");

        let none = BTreeMap::new();
        assert_eq!(
            made_figures(&all, &none, ""),
            MadeFigures {
                check: Check::NextStart,
                pack: "Signature Patch".to_string()
            }
        );
        // Written into settings with no packs on, it is the only entry.
        let text = settings_with("<content>\n\t<GraphicPack/>\n</content>\n", &all, &none);
        assert_eq!(entries(&text).len(), 1);
        assert_eq!(made_figures(&all, &none, &text).check, Check::Passed);
    }

    /// Reads every pack in a real download of the graphic packs, unpacked
    /// into a folder:
    ///   OMOIO_GRAPHIC_PACKS=<folder> cargo test real_graphic_packs -- --ignored --nocapture
    #[test]
    #[ignore = "needs OMOIO_GRAPHIC_PACKS pointing at unpacked graphic packs"]
    fn reads_every_pack_in_real_graphic_packs() {
        let root = std::env::var("OMOIO_GRAPHIC_PACKS").expect("set OMOIO_GRAPHIC_PACKS");
        let mut found = Vec::new();
        walk(Path::new(&root), &mut found);
        let mut unread = Vec::new();
        let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
        for dir in &found {
            let text = std::fs::read_to_string(dir.join("rules.txt")).unwrap();
            match parse_rules(&text) {
                Some(rules) => {
                    let (chosen, visible) = settle(&rules, &BTreeMap::new());
                    let shown = choices(&rules, &chosen, &visible);
                    // Every choice shown has its pick among what is shown.
                    for choice in &shown {
                        assert!(choice.options.contains(&choice.chosen), "{}: {} has {:?}", dir.display(), choice.name, choice.chosen);
                    }
                    *kinds.entry(kind(&rules.path)).or_default() += 1;
                    if dir.ends_with("SkylandersSwapForce/Mods/FPS") || dir.ends_with("SkylandersSwapForce/Workarounds/PortalStabilityFix") {
                        println!("{}: on by default {}, choices {:?}", rules.name, rules.default_on, shown);
                    }
                }
                None => unread.push(dir.display().to_string()),
            }
        }
        println!("{} packs, {} not read: {:?}", found.len(), unread.len(), unread);
        println!("{kinds:?}");
        assert!(found.len() > 300);
    }

    #[test]
    fn packs_that_cant_be_unpacked_leave_nothing_behind_and_say_so_plainly() {
        use std::io::Write;
        let data = std::env::temp_dir().join(format!("omoio-packs-stopped-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let zipped = |names: &[&str]| {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            for name in names {
                zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
                zip.write_all(FPS.as_bytes()).unwrap();
            }
            zip.finish().unwrap().into_inner()
        };
        put_in_place(&zipped(&["Game/FPS/rules.txt"]), &data, "v1").unwrap();
        // Unpacks its first pack, and then a file stands where a folder goes.
        let broken = zipped(&["Game/New/rules.txt", "Game/New/rules.txt/rules.txt"]);
        let said = put_in_place(&broken, &data, "v2").unwrap_err();
        assert!(said.starts_with("Couldn't write the files."), "{said}");
        let left: Vec<_> = std::fs::read_dir(&data).unwrap().flatten().map(|entry| entry.file_name()).collect();
        assert_eq!(left, ["graphicPacks"]);
        assert!(downloaded(&data).join("Game/FPS/rules.txt").is_file(), "the old ones stay");
        let _ = std::fs::remove_dir_all(&data);
    }

    /// Downloads the real packs from GitHub into a scratch folder, checked
    /// against GitHub's checksum, and reads them back:
    ///   cargo test real_download -- --ignored --nocapture
    #[test]
    #[ignore = "downloads the graphic packs from GitHub"]
    fn a_real_download_is_checked_and_put_in_place() {
        let data = std::env::temp_dir().join("omoio-graphic-packs-test");
        let _ = std::fs::remove_dir_all(&data);
        let into = downloaded(&data);
        let cancel = AtomicBool::new(false);
        let stages = std::sync::Mutex::new(Vec::new());
        let count = tauri::async_runtime::block_on(download_into(&data, &cancel, |stage, _, _| {
            let mut seen = stages.lock().unwrap();
            if seen.last() != Some(&stage.to_string()) {
                seen.push(stage.to_string());
            }
        }))
        .unwrap();
        println!("{count} packs, release {:?}, stages {:?}", std::fs::read_to_string(into.join("version.txt")).unwrap(), stages.lock().unwrap());
        assert!(count > 300);
        assert!(into.join("SkylandersSwapForce").join("Mods").join("FPS").join("rules.txt").is_file());
        // A second download replaces the first rather than mixing with it.
        let again = tauri::async_runtime::block_on(download_into(&data, &cancel, |_, _, _| {})).unwrap();
        assert_eq!(again, count);
        assert_eq!(std::fs::read_dir(&data).unwrap().count(), 1, "nothing is left beside them");
    }
}
