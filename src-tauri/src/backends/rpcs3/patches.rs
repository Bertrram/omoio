//! The community patches RPCS3 publishes, per game, and Omoio's own few.
//!
//! Two files, both RPCS3's, both in its install:
//!
//! - `patches/patch.yml` is the catalogue. It is real YAML, with anchors and
//!   aliases and the same key repeated at the top level, which is why this is
//!   the one place Omoio uses a YAML parser rather than reading lines.
//! - `config/patch_config.yml` is what is switched on. RPCS3 writes only the
//!   patches that are enabled or have values of their own chosen, so switching
//!   one off means removing `Enabled`, not writing `false`, and the entry too
//!   once nothing else is in it.
//!
//! Omoio's own patches (`OWN`) are one file for each game beside `patch.yml`,
//! `patches/<title id>_patch.yml`. RPCS3 reads it as it starts the game, and
//! nothing downloads over it: its own download and Omoio's write only
//! `patch.yml`, and patches imported in RPCS3 go in `imported_patch.yml`. The
//! name has to be the game's: until a3ec620b3 of 17 December 2026 RPCS3 read
//! no other when a game started, and any `*_patch.yml` since
//! (Utilities/bin_patch.cpp, `load_patches`, read 26 December 2026). They are
//! switched in `patch_config.yml` as the others are.
//!
//! Both shapes were read out of RPCS3's bin_patch.cpp rather than guessed, and
//! a test loads the real published file to check this still reads it.
//!
//! Only patches on Omoio's own list of fixes (`fixes.rs`) are switched on
//! without being asked, once, with the reason shown. Every other patch waits
//! for the user.

use crate::backends::old_places::counted;
use crate::backends::{Holds, OldPack};
use crate::core::community::Pack;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tauri::AppHandle;
use yaml_rust2::{yaml::Hash, Yaml, YamlEmitter, YamlLoader};

/// From RPCS3's patch_manager_dialog.cpp. The version is the patch engine's,
/// declared in bin_patch.h, and the server returns a file for that version.
const PATCH_ENGINE_VERSION: &str = "1.2";

fn patch_url() -> String {
    format!("https://rpcs3.net/compatibility?patch&api=v1&v={PATCH_ENGINE_VERSION}")
}

/// Both discs of Giants have one program, so they share one file. RPCS3 reads
/// every file there and skips a patch it has already read under that name,
/// unless its version is higher (Utilities/bin_patch.cpp, `patch_engine::load`,
/// 127867be), so of two files that name one disc each, only one would count.
const GIANTS: &str = include_str!("own_patches/BLES01689_patch.yml");

/// The patches Omoio made itself, by the game each file is for.
const OWN: &[(&str, &str)] = &[
    ("BLES01689", GIANTS),
    ("BLUS30968", GIANTS),
    ("BLES02055", include_str!("own_patches/BLES02055_patch.yml")),
];

/// Those of them that fix nothing, by serial and name, so they stay off until
/// the player switches them on, and what to know before that.
///
/// Trap Team's was tried on the European disc on 27 December 2026. The menus
/// went from 30 to 60, the opening film to 60 in one run and 31 to 43 in
/// another. The first level kept to about 24 with it on and off, all eight
/// threads of that processor being busy, so 60 in play has never been seen.
const ASKED_FOR: &[(&str, &str, &str)] = &[(
    "BLES02055",
    "60 FPS",
    "It needs a fast processor. When we tried it, only menus and films reached 60. The first level ran at about 24 with it and without it.",
)];

fn asked_for(patch: &Patch) -> Option<&'static str> {
    let (_, _, know) = ASKED_FOR.iter().find(|(serial, name, _)| *serial == patch.serial && *name == patch.name)?;
    is_own(&patch.serial, &patch.hash, &patch.name).then_some(*know)
}

/// Keys as RPCS3 spells them, from patch_key in bin_patch.h.
const K_GAMES: &str = "Games";
const K_AUTHOR: &str = "Author";
const K_NOTES: &str = "Notes";
const K_GROUP: &str = "Group";
const K_PATCH_VERSION: &str = "Patch Version";
const K_ENABLED: &str = "Enabled";
const K_ALL: &str = "All";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Patch {
    /// RPCS3 keys everything on the hash of the executable, so it travels with
    /// these values and is not ours to shorten.
    pub hash: String,
    pub name: String,
    pub game: String,
    /// The serial the patch list files it under for this game: the game's own
    /// title id, or "All" for a patch written for every game. RPCS3 reads the
    /// switch from under the same key, so it has to be written there.
    #[serde(default)]
    pub serial: String,
    pub author: String,
    pub notes: String,
    pub version: String,
    /// The game versions this patch was written for.
    pub versions: Vec<String>,
    /// Whether it covers the copy of the game actually installed.
    pub applies: bool,
    pub enabled: bool,
    /// RPCS3 applies only one patch of a group and passes over the rest
    /// (Utilities/bin_patch.cpp, `patch_engine::apply`, read 24 December
    /// 2026).
    #[serde(default)]
    pub group: String,
    /// The names of the patches here of which RPCS3 runs only one, this one
    /// among them. Empty when it has no such others.
    #[serde(default)]
    pub one_of: Vec<String>,
    /// Those of them that are on while this one is, as Omoio 0.5.0 let them be.
    #[serde(default)]
    pub on_beside: Vec<String>,
    /// Why Omoio switches it on, when it is one of Omoio's own fixes, or
    /// what that waits for while the patch doesn't apply.
    #[serde(default)]
    pub fix: Option<String>,
}

/// How a patch is known to the interface: its serial, the executable's hash
/// and its name, which together pick out one patch.
pub fn pack_id(patch: &Patch) -> String {
    format!("{}|{}|{}", patch.serial, patch.hash, patch.name)
}

/// A patch in the shape every emulator's community packs share.
pub fn as_pack(patch: Patch) -> Pack {
    let by = [
        (!patch.author.is_empty()).then(|| format!("by {}", patch.author)),
        (!patch.version.is_empty()).then(|| format!("v{}", patch.version)),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    let one_of = if !patch.on_beside.is_empty() {
        format!("Also on: {}. RPCS3 runs only one of them, so leave on the one you want and switch off the rest.", patch.on_beside.join(", "))
    } else if !patch.one_of.is_empty() {
        format!("RPCS3 runs only one of these at a time: {}. Switching one on switches any other off.", patch.one_of.join(", "))
    } else {
        String::new()
    };
    let warning = asked_for(&patch).map(str::to_string);
    Pack {
        id: pack_id(&patch),
        kind: "Patches".to_string(),
        about: [patch.notes.trim(), one_of.as_str()].join(" ").trim().to_string(),
        by,
        on: patch.enabled,
        applies: patch.applies,
        // A patch written for another release of the game would not be
        // applied, so it says which one it wants, and for one of Omoio's own
        // fixes how the game gets there.
        needs: (!patch.applies).then(|| {
            let waits = patch.fix.as_deref().unwrap_or_default();
            format!("Written for version {}. {waits}", patch.versions.join(", ")).trim_end().to_string()
        }),
        on_because: patch.fix.filter(|_| patch.applies),
        warning,
        added: false,
        choices: Vec::new(),
        name: patch.name,
    }
}

pub fn catalogue_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(super::install_dir(app)?.join("patches").join("patch.yml"))
}

/// `config/patch_config.yml`, next to RPCS3's other settings. On Windows
/// RPCS3 asks for its config subdirectory here, which its own File.cpp
/// resolves to `config/` beside the executable.
pub fn config_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(super::install_dir(app)?.join("config").join("patch_config.yml"))
}

pub fn have_catalogue(app: &AppHandle) -> bool {
    catalogue_path(app).is_ok_and(|p| p.exists())
}

fn own_text(title_id: &str) -> Option<&'static str> {
    OWN.iter().find(|(serial, _)| *serial == title_id).map(|(_, text)| *text)
}

/// Whether Omoio may write its own patches at `path`: nothing is there, or an
/// earlier copy of Omoio's, told by its first line. The name is one players
/// use for patches of their own too, and theirs stays.
fn is_ours_to_write(path: &Path, text: &str) -> bool {
    let first = |text: &str| text.lines().next().map(str::to_string);
    crate::core::files::read_text(path).is_ok_and(|held| held.is_empty() || first(&held) == first(text))
}

/// Omoio's own patches for this game and where they go. None where the player
/// has a file of their own there, so none is offered that RPCS3 can't read.
fn own_file(app: &AppHandle, title_id: &str) -> Option<(PathBuf, &'static str)> {
    let text = own_text(title_id)?;
    let path = catalogue_path(app).ok()?.with_file_name(format!("{title_id}_patch.yml"));
    is_ours_to_write(&path, text).then_some((path, text))
}

/// Puts Omoio's own patches for this game where RPCS3 reads them, as this
/// version of Omoio has them.
pub fn put_own(app: &AppHandle, title_id: &str) -> Result<(), String> {
    match own_file(app, title_id) {
        Some((path, text)) if !std::fs::read(&path).is_ok_and(|held| held == text.as_bytes()) => {
            crate::core::files::replace(&path, text).map_err(|why| crate::backends::not_written("Omoio's own patches", &why))
        }
        _ => Ok(()),
    }
}

/// Whether this patch is one Omoio made itself, which needs no download.
pub fn is_own(title_id: &str, hash: &str, name: &str) -> bool {
    own_text(title_id).is_some_and(|text| in_text(text, title_id, "", &[]).iter().any(|patch| patch.hash == hash && patch.name == name))
}

fn in_text(text: &str, title_id: &str, app_version: &str, switched_on: &[[String; 5]]) -> Vec<Patch> {
    let root = parse(text).ok();
    let top = root.as_ref().and_then(Yaml::as_hash);
    top.map(|top| match_title(top, title_id, app_version, switched_on)).unwrap_or_default()
}

/// A scalar as it was written. Version numbers like `01.33` would come back
/// from a number-aware reader as 1.33, and RPCS3 matches these as text, so the
/// original spelling is the only safe thing to keep.
fn scalar(value: &Yaml) -> Option<String> {
    match value {
        Yaml::String(s) => Some(s.clone()),
        Yaml::Real(s) => Some(s.clone()),
        Yaml::Integer(i) => Some(i.to_string()),
        Yaml::Boolean(b) => Some(b.to_string()),
        _ => None,
    }
}

/// Looks a key up the way yaml-cpp resolves it: the last one written wins.
///
/// Keys repeated inside a mapping have been padded apart so the document parses
/// (see `make_keys_unique`), and one patch in the published file really does
/// name `Notes` twice. Reading the last match keeps us agreeing with RPCS3
/// about what the file says.
fn last<'a>(map: &'a Hash, key: &str) -> Option<&'a Yaml> {
    map.iter()
        .filter(|(k, _)| k.as_str().is_some_and(|k| k.trim_end() == key))
        .next_back()
        .map(|(_, value)| value)
}

fn text(map: &Hash, key: &str) -> String {
    last(map, key).and_then(scalar).unwrap_or_default()
}

/// The published file names the same key twice in the same mapping, in two
/// places: 166 times at the top level, once for every `Anchors` block and for
/// ten real entries, and inside patches too, where one names `Notes` twice.
/// yaml-cpp, which RPCS3 reads it with, keeps the last and carries on. Our
/// parser refuses the document outright.
///
/// Dropping the earlier ones is not the same thing, because yaml-cpp still
/// reads them and every anchor they define stays defined. So the repeats are
/// padded apart with trailing spaces instead. Everything parses, every anchor
/// survives, and `last` then reads the one RPCS3 would have used.
///
/// This is safe to do by line because the file has no block scalars, so no
/// indented text can be mistaken for a key.
fn make_keys_unique(text: &str) -> String {
    // One counter per nesting level, dropped as soon as that level closes.
    let mut levels: Vec<(usize, std::collections::HashMap<String, usize>)> = Vec::new();
    let mut out = String::with_capacity(text.len() + 8192);

    for line in text.lines() {
        let Some((indent, key, rest)) = split_key(line) else {
            out.push_str(line);
            out.push('\n');
            continue;
        };

        while levels.last().is_some_and(|(at, _)| *at > indent) {
            levels.pop();
        }
        if levels.last().map(|(at, _)| *at) != Some(indent) {
            levels.push((indent, std::collections::HashMap::new()));
        }

        let seen = &mut levels.last_mut().expect("just pushed").1;
        let count = seen.entry(key.to_string()).or_insert(0);
        *count += 1;

        out.push_str(&" ".repeat(indent));
        if *count > 1 {
            out.push_str(&format!("\"{}{}\"", key, " ".repeat(*count - 1)));
        } else {
            out.push_str(&format!("\"{key}\""));
        }
        out.push_str(rest);
        out.push('\n');
    }
    out
}

/// Splits a mapping line into its indent, the key's text, and everything from
/// the colon onwards. `None` for anything that is not a key: list items,
/// comments, and blank lines.
fn split_key(line: &str) -> Option<(usize, &str, &str)> {
    let indent = line.len() - line.trim_start().len();
    let body = &line[indent..];
    if body.is_empty() || body.starts_with('#') || body.starts_with('-') {
        return None;
    }

    // A key may be quoted, and one of them really is "32:9", so the colon
    // inside it must not be mistaken for the separator.
    if let Some(unquoted) = body.strip_prefix('"') {
        let end = unquoted.find('"')?;
        let rest = &unquoted[end + 1..];
        if !rest.starts_with(':') {
            return None;
        }
        return Some((indent, &unquoted[..end], rest));
    }

    let colon = body.find(':')?;
    let key = &body[..colon];
    if key.is_empty() || key.contains('\'') {
        return None;
    }
    Some((indent, key, &body[colon..]))
}

fn load(path: &PathBuf) -> Result<Yaml, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    parse(&raw)
}

fn parse(raw: &str) -> Result<Yaml, String> {
    let mut docs = YamlLoader::load_from_str(&make_keys_unique(raw))
        .map_err(|_| "Couldn't read the patch list.".to_string())?;
    if docs.is_empty() {
        return Err("The patch list is empty.".into());
    }
    Ok(docs.remove(0))
}

/// Every patch published for this game and Omoio's own, whether or not it fits
/// the copy installed. One that needs another version is still worth showing, because
/// otherwise it looks like no patch exists.
pub fn for_title(app: &AppHandle, title_id: &str, app_version: &str) -> Vec<Patch> {
    let on = read_enabled(app);
    let own = own_file(app, title_id).map(|(_, text)| in_text(text, title_id, app_version, &on));
    let published = catalogue_path(app).and_then(|p| load(&p)).ok();
    let published = published.as_ref().and_then(Yaml::as_hash).map(|top| match_title(top, title_id, app_version, &on));
    let mut found: Vec<Patch> = published.into_iter().chain(own).flatten().collect();
    in_order(&mut found);
    found
}

/// Ones that fit first, then by name, so the list does not reshuffle.
fn in_order(found: &mut [Patch]) {
    found.sort_by(|a, b| b.applies.cmp(&a.applies).then_with(|| a.name.cmp(&b.name)));
}

/// The patches in the list for one game.
///
/// A patch names its games by serial, or with "All" for every game, and RPCS3
/// looks for the game's own serial first and falls back to "All". An "All"
/// patch is only listed when it is on Omoio's list of fixes for this game:
/// the list holds hundreds of them, and most do nothing for a given game.
///
/// A patch shows as on only where RPCS3 applies it to the version it runs:
/// its switch sits under the keys `entry_keys` gives for that version. A
/// switch left under another version is that version's alone, so it shows
/// as off, and switching the patch on writes the running version's.
fn match_title(
    top: &Hash,
    title_id: &str,
    app_version: &str,
    switched_on: &[[String; 5]],
) -> Vec<Patch> {
    let mut found = Vec::new();

    for (hash, entries) in patch_entries(top) {
        for (name, info) in entries_last_wins(entries) {
            let Some(info) = info.as_hash() else { continue };
            let Some(games) = last(info, K_GAMES).and_then(Yaml::as_hash) else {
                continue;
            };
            let fix = |applies| super::fixes::patch_reason(title_id, &hash, &name, applies);

            for (game, serials) in entries_last_wins(games) {
                let Some(serials) = serials.as_hash() else { continue };
                let (serial, versions) = match last(serials, title_id).and_then(Yaml::as_vec) {
                    Some(versions) => (title_id, versions),
                    None => match (fix(true), last(serials, K_ALL).and_then(Yaml::as_vec)) {
                        (Some(_), Some(versions)) => (K_ALL, versions),
                        _ => continue,
                    },
                };
                let versions: Vec<String> = versions.iter().filter_map(scalar).collect();
                let applies = versions.iter().any(|v| v == K_ALL || v == app_version);

                let mut patch = Patch {
                    applies,
                    enabled: false,
                    group: text(info, K_GROUP),
                    one_of: Vec::new(),
                    on_beside: Vec::new(),
                    hash: hash.clone(),
                    name: name.clone(),
                    game: game.clone(),
                    serial: serial.to_string(),
                    author: text(info, K_AUTHOR),
                    notes: text(info, K_NOTES),
                    version: text(info, K_PATCH_VERSION),
                    versions,
                    fix: fix(applies).map(str::to_string),
                };
                patch.enabled = switched_on.contains(&entry_keys(&patch, title_id, app_version));
                found.push(patch);
            }
        }
    }

    let others: Vec<_> = found.iter().map(|patch| ruled_out(&found, patch, title_id, app_version)).collect();
    for (patch, others) in found.iter_mut().zip(others).filter(|(patch, others)| patch.applies && !others.is_empty()) {
        if patch.enabled {
            patch.on_beside = names(others.iter().filter(|keys| switched_on.contains(*keys)).map(|keys| keys[1].clone()));
        }
        patch.one_of = names(others.iter().map(|keys| keys[1].clone()).chain([patch.name.clone()]));
    }

    in_order(&mut found);
    found
}

/// Each name once, since the same patch can be there for two executables.
fn names(all: impl Iterator<Item = String>) -> Vec<String> {
    all.collect::<std::collections::BTreeSet<_>>().into_iter().collect()
}

/// Where the switches sit of the patches that can't be on beside `patch`:
/// the same group for the same serial and version, whatever executable they
/// are for, as RPCS3's own patch window unticks them. A patch for every game
/// is left out for one of this game's, since its switch is every game's. So
/// is the same patch for another executable, which that window unticks too:
/// RPCS3 runs only the one for the player's, and nothing here says which it is.
fn ruled_out(all: &[Patch], patch: &Patch, title_id: &str, app_version: &str) -> Vec<[String; 5]> {
    let own = entry_keys(patch, title_id, app_version);
    all.iter()
        .filter(|other| other.applies && !patch.group.is_empty() && other.group == patch.group && other.name != patch.name)
        .map(|other| entry_keys(other, title_id, app_version))
        .filter(|keys| keys[3..] == own[3..])
        .collect()
}

/// The top-level entries that actually hold patches, keyed by hash with the
/// padding stripped back off.
///
/// Which prefixes RPCS3 uses is not worth guessing at: the file has PPU, SPU,
/// OVL and PRX today and could gain another. An entry is a patch entry when it
/// contains something that names the games it is for, which is what makes it
/// usable at all. Repeats keep the last, as yaml-cpp does.
fn patch_entries(top: &Hash) -> Vec<(String, &Hash)> {
    entries_last_wins(top)
        .into_iter()
        .filter_map(|(hash, value)| Some((hash, value.as_hash()?)))
        .filter(|(_, entries)| {
            entries
                .values()
                .any(|info| info.as_hash().is_some_and(|i| last(i, K_GAMES).is_some()))
        })
        .collect()
}

/// A mapping's entries with repeats collapsed to the last one written, and the
/// padding that kept them apart stripped back off.
fn entries_last_wins(map: &Hash) -> Vec<(String, &Yaml)> {
    let mut out: Vec<(String, &Yaml)> = Vec::new();
    for (key, value) in map {
        let Some(key) = key.as_str() else { continue };
        let key = key.trim_end().to_string();
        match out.iter_mut().find(|(seen, _)| *seen == key) {
            Some(slot) => slot.1 = value,
            None => out.push((key, value)),
        }
    }
    out
}

/// The switches in RPCS3's patch_config.yml that are on (`switched_on`).
fn read_enabled(app: &AppHandle) -> Vec<[String; 5]> {
    let Ok(root) = config_path(app).and_then(|p| load(&p)) else {
        return Vec::new();
    };
    root.as_hash().map(switched_on).unwrap_or_default()
}

/// Every switch that is on, by where it sits: hash, name, game, serial and
/// version, the keys RPCS3 reads it by (`entry_keys`). RPCS3 keeps a patch
/// switched off only when its own values were changed, as an entry without
/// `Enabled`, which it reads as off, and an entry in RPCS3's older form is
/// the switch alone (Utilities/bin_patch.cpp, `save_config` and
/// `load_config`, RPCS3/rpcs3 b2e52d6, read 4 November 2026).
fn switched_on(top: &Hash) -> Vec<[String; 5]> {
    fn maps(map: &Hash) -> impl Iterator<Item = (String, &Hash)> {
        entries_last_wins(map).into_iter().filter_map(|(key, value)| Some((key, value.as_hash()?)))
    }
    let mut on = Vec::new();
    for (hash, names) in maps(top) {
        for (name, games) in maps(names) {
            for (game, serials) in maps(games) {
                for (serial, versions) in maps(serials) {
                    for (version, values) in entries_last_wins(versions) {
                        let enabled = match values {
                            Yaml::Hash(values) => last(values, K_ENABLED) == Some(&Yaml::Boolean(true)),
                            legacy => *legacy == Yaml::Boolean(true),
                        };
                        if enabled {
                            on.push([hash.clone(), name.clone(), game.clone(), serial.clone(), version]);
                        }
                    }
                }
            }
        }
    }
    on
}

/// A patch that was on elsewhere for one game: its name, the game's id, and
/// each switch with where it sits.
type OnElsewhere = (String, String, Vec<([String; 5], Hash)>);

/// The switches on in another RPCS3 that Omoio's list has and that aren't on
/// in Omoio's, and how many of its patches Omoio's list hasn't. A switch keeps
/// the values the player chose in it (`Configurable Values`), which RPCS3
/// saves beside `Enabled` (Utilities/bin_patch.cpp, `save_config`). Omoio's
/// own fixes are left to Omoio, which has its own say in them.
fn on_elsewhere(theirs: &Hash, list: &Hash, ours: &[[String; 5]]) -> (Vec<OnElsewhere>, usize) {
    fn under<'a>(map: &'a Hash, path: &[&String]) -> Option<&'a Yaml> {
        let (key, rest) = path.split_first()?;
        let found = last(map, key)?;
        if rest.is_empty() { Some(found) } else { under(found.as_hash()?, rest) }
    }
    let mut found: BTreeMap<(String, String), Vec<([String; 5], Hash)>> = BTreeMap::new();
    let mut unknown = std::collections::BTreeSet::new();
    for keys in switched_on(theirs) {
        let [hash, name, game, serial, version] = &keys;
        if super::fixes::patch_reason(serial, hash, name, true).is_some() {
            continue;
        }
        let games = K_GAMES.to_string();
        let versions = under(list, &[hash, name, &games, game, serial]).and_then(Yaml::as_vec);
        let listed = versions.is_some_and(|all| all.iter().filter_map(scalar).any(|one| one == *version));
        if serial == K_ALL || !listed {
            unknown.insert((name.clone(), serial.clone()));
        } else if !ours.contains(&keys) {
            let mut switch = under(theirs, &[hash, name, game, serial, version]).and_then(Yaml::as_hash).cloned().unwrap_or_default();
            switch.insert(Yaml::String(K_ENABLED.into()), Yaml::Boolean(true));
            found.entry((name.clone(), serial.clone())).or_default().push((keys, switch));
        }
    }
    (found.into_iter().map(|((name, serial), switches)| (name, serial, switches)).collect(), unknown.len())
}

/// How many patches are on, each counted once for a game however many of its
/// versions it is on for.
fn patches_on(config: &Hash) -> usize {
    let named = switched_on(config).into_iter().map(|[_, name, _, serial, _]| (name, serial));
    named.collect::<std::collections::BTreeSet<_>>().len()
}

/// Those on in Omoio that can't be on beside the patch at `keys`
/// (`ruled_out`), by the group each has in Omoio's list.
fn rivals(list: &Hash, ours: &[[String; 5]], keys: &[String; 5]) -> Vec<[String; 5]> {
    let group = |[hash, name, ..]: &[String; 5]| {
        let info = last(list, hash).and_then(Yaml::as_hash).and_then(|patches| last(patches, name)).and_then(Yaml::as_hash);
        info.map(|info| text(info, K_GROUP)).unwrap_or_default()
    };
    let own = group(keys);
    let beside = |on: &&[String; 5]| on[3..] == keys[3..] && on[1] != keys[1] && group(on) == own;
    if own.is_empty() { Vec::new() } else { ours.iter().filter(beside).cloned().collect() }
}

/// The patches that were on in an old RPCS3, whose data is in `old`.
pub fn from_old(app: &AppHandle, old: &Path, holds: &mut Holds) {
    let Ok(Yaml::Hash(theirs)) = load(&old.join("config").join("patch_config.yml")) else { return };
    let on = patches_on(&theirs);
    let Ok(path) = config_path(app) else { return };
    let Ok(Yaml::Hash(list)) = catalogue_path(app).and_then(|list| load(&list)) else {
        holds.left.extend(counted(
            on,
            "1 patch was on in RPCS3. Download the packs under Community packs on a PS3 game's page, then look again.",
            "{n} patches were on in RPCS3. Download the packs under Community packs on a PS3 game's page, then look again.",
        ));
        return;
    };
    let ours = read_enabled(app);
    let (packs, unknown) = on_elsewhere(&theirs, &list, &ours);
    holds.packs = packs
        .into_iter()
        .map(|(name, serial, switches)| {
            let path = path.clone();
            let off: Vec<_> = switches.iter().flat_map(|(keys, _)| rivals(&list, &ours, keys)).collect();
            let switch_on = move |_: &AppHandle| {
                change_file(&path, |root| {
                    for keys in &off {
                        switch(root, keys, false);
                    }
                    for (keys, switch) in &switches {
                        *leaf(root, keys) = switch.clone();
                    }
                })
            };
            OldPack { id: format!("{serial}|{name}"), name, games: vec![serial], unsure: true, switch_on: Box::new(switch_on) }
        })
        .collect();
    holds.stays.extend(counted(
        unknown,
        "1 patch that isn't in the list Omoio offers for a game.",
        "{n} patches that aren't in the list Omoio offers for a game.",
    ));
}

fn nested<'a>(map: &'a mut Hash, key: &str) -> &'a mut Hash {
    let key = Yaml::String(key.into());
    if !matches!(map.get(&key), Some(Yaml::Hash(_))) {
        map.insert(key.clone(), Yaml::Hash(Hash::new()));
    }
    match map.get_mut(&key) {
        Some(Yaml::Hash(inner)) => inner,
        _ => unreachable!("just inserted a map"),
    }
}

/// Where RPCS3 looks for a patch's switch: hash, name, game, serial, version.
///
/// RPCS3's `patch_engine::apply` walks the patch's own games, serials and
/// versions, trying the game's serial and version first and "All" after, so
/// the switch has to sit under the same keys the patch list uses.
fn entry_keys(patch: &Patch, title_id: &str, app_version: &str) -> [String; 5] {
    let serial = if patch.serial.is_empty() { title_id } else { patch.serial.as_str() };
    // A patch written for "All" versions has no version of its own, so the
    // game's is only used when the patch names it.
    let version = if patch.versions.iter().any(|v| v == K_ALL)
        && !patch.versions.iter().any(|v| v == app_version)
    {
        K_ALL
    } else {
        app_version
    };
    [
        patch.hash.clone(),
        patch.name.clone(),
        patch.game.clone(),
        serial.to_string(),
        version.to_string(),
    ]
}

/// Switches one patch on or off for one game, leaving every other entry in
/// RPCS3's file alone, but for the ones among `all` it can't be on beside.
/// One of Omoio's own is put where RPCS3 reads it first.
pub fn set_enabled(
    app: &AppHandle,
    all: &[Patch],
    patch: &Patch,
    title_id: &str,
    app_version: &str,
    on: bool,
) -> Result<(), String> {
    if on && is_own(title_id, &patch.hash, &patch.name) {
        put_own(app, title_id)?;
    }
    let off = if on { ruled_out(all, patch, title_id, app_version) } else { Vec::new() };
    set_in_file(&config_path(app)?, &entry_keys(patch, title_id, app_version), on, &off)
}

fn set_in_file(path: &Path, keys: &[String; 5], on: bool, off: &[[String; 5]]) -> Result<(), String> {
    change_file(path, |root| {
        for other in off {
            switch(root, other, false);
        }
        switch(root, keys, on);
    })
}

/// A file that is there but can't be read is an error rather than no
/// switches, or the new ones would be written over all the others.
fn change_file(path: &Path, change: impl FnOnce(&mut Hash)) -> Result<(), String> {
    let cant_read = || {
        "Couldn't read which patches are on in RPCS3, so nothing was changed. Close RPCS3 and try again.".to_string()
    };
    let text = crate::core::files::read_text(path).map_err(|_| cant_read())?;
    let mut root = if text.trim().is_empty() {
        Hash::new()
    } else {
        match parse(&text) {
            Ok(Yaml::Hash(hash)) => hash,
            Ok(Yaml::Null) => Hash::new(),
            _ => return Err(cant_read()),
        }
    };

    change(&mut root);

    let not_written = |why: std::io::Error| crate::backends::not_written("RPCS3's list of patches", &why);
    if root.is_empty() {
        if path.exists() {
            std::fs::remove_file(path).map_err(not_written)?;
        }
        return Ok(());
    }

    let mut out = String::new();
    YamlEmitter::new(&mut out)
        .dump(&Yaml::Hash(root))
        .map_err(|e| e.to_string())?;
    crate::core::files::replace(path, out).map_err(not_written)
}

fn leaf<'a>(root: &'a mut Hash, [hash, name, game, serial, version]: &[String; 5]) -> &'a mut Hash {
    nested(nested(nested(nested(nested(root, hash), name), game), serial), version)
}

/// Puts one patch's switch in under `keys` (`entry_keys`), or takes it out.
fn switch(root: &mut Hash, keys: &[String; 5], on: bool) {
    let [hash, name, game, serial, version] = keys;
    if on {
        leaf(root, keys).insert(Yaml::String(K_ENABLED.into()), Yaml::Boolean(true));
    } else {
        let mut leaf = Some(&mut *root);
        for key in keys {
            leaf = leaf.and_then(|map| map.get_mut(&Yaml::String(key.clone()))).and_then(Yaml::as_mut_hash);
        }
        // Values the player chose for the patch in RPCS3 stay for when it is
        // switched on again, as RPCS3 keeps them.
        if let Some(values) = leaf {
            values.remove(&Yaml::String(K_ENABLED.into()));
            if !values.is_empty() {
                return;
            }
        }
        remove(root, &[hash.as_str(), name.as_str(), game.as_str(), serial.as_str(), version.as_str()]);
    }
}

/// Takes one entry out and tidies up behind it, so switching a patch off does
/// not leave a trail of empty maps RPCS3 has to wade through.
fn remove(map: &mut Hash, path: &[&str]) {
    let Some((head, rest)) = path.split_first() else {
        return;
    };
    let key = Yaml::String((*head).into());
    if rest.is_empty() {
        map.remove(&key);
        return;
    }
    if let Some(Yaml::Hash(inner)) = map.get_mut(&key) {
        remove(inner, rest);
        if inner.is_empty() {
            map.remove(&key);
        }
    }
}

/// Downloads the catalogue into RPCS3's own patches folder, where RPCS3 reads
/// it from. Returns how many patch entries it holds.
pub async fn refresh(app: &AppHandle) -> Result<usize, String> {
    let response = crate::net::client()
        .get(patch_url())
        .header("User-Agent", super::USER_AGENT)
        .send()
        .await
        .map_err(|_| "Couldn't reach the patch list.".to_string())?;

    if !response.status().is_success() {
        return Err("The patch list isn't available right now.".into());
    }

    // The file arrives wrapped in JSON, with its own checksum beside it.
    let body: serde_json::Value = response
        .json()
        .await
        .map_err(|_| "The patch list came back in a form we don't understand.".to_string())?;

    if body.get("return_code").and_then(|c| c.as_i64()).unwrap_or(-255) != 0 {
        return Err("The patch list isn't available right now.".into());
    }
    let yaml = body
        .get("patch")
        .and_then(|p| p.as_str())
        .ok_or("The patch list came back empty.")?;

    if let Some(expected) = body.get("sha256").and_then(|s| s.as_str()) {
        if !matches_checksum(yaml, expected) {
            return Err("The patch list arrived damaged. Try again.".into());
        }
    }

    let path = catalogue_path(app)?;
    // Whole or not at all: half a list would lose the patches it had.
    crate::core::files::replace(&path, yaml).map_err(|why| crate::backends::not_written("The patch list", &why))?;

    Ok(count_entries(yaml))
}

fn matches_checksum(text: &str, expected: &str) -> bool {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    got.eq_ignore_ascii_case(expected)
}

fn count_entries(yaml: &str) -> usize {
    yaml.lines()
        .filter(|line| line.starts_with("PPU") || line.starts_with("SPU"))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_version_spelled_the_way_it_was_written() {
        // Read as a number, 01.33 comes back 1.33 and stops matching.
        let docs = YamlLoader::load_from_str("v: [ 01.33, 1.00, All ]").unwrap();
        let list = docs[0]["v"].as_vec().unwrap();
        let versions: Vec<String> = list.iter().filter_map(scalar).collect();
        assert_eq!(versions, vec!["01.33", "1.00", "All"]);
    }

    #[test]
    fn resolves_the_aliases_the_patch_file_is_built_from() {
        // Every real entry names its games through an anchor like this one.
        let text = "\
Anchors:
  lbp: &lbp
    \"LittleBigPlanet 2\":
      BCES00850: [ 01.33 ]
PPU-abc:
  \"Unlock FPS\":
    Games: *lbp
    Author: \"someone\"
";
        let docs = YamlLoader::load_from_str(text).unwrap();
        let games = &docs[0]["PPU-abc"]["Unlock FPS"][K_GAMES];
        assert!(games.as_hash().is_some(), "alias was not resolved");
        assert!(games["LittleBigPlanet 2"]["BCES00850"].as_vec().is_some());
    }

    #[test]
    fn switching_a_patch_off_leaves_nothing_behind() {
        let mut root = Hash::new();
        {
            let a = nested(&mut root, "PPU-abc");
            let b = nested(a, "Unlock FPS");
            let c = nested(b, "LittleBigPlanet 2");
            let d = nested(c, "BCES00850");
            let leaf = nested(d, "01.33");
            leaf.insert(Yaml::String(K_ENABLED.into()), Yaml::Boolean(true));
        }
        remove(
            &mut root,
            &["PPU-abc", "Unlock FPS", "LittleBigPlanet 2", "BCES00850", "01.33"],
        );
        assert!(root.is_empty(), "empty maps were left behind");
    }

    #[test]
    fn switching_one_off_leaves_the_others_alone() {
        let mut root = Hash::new();
        {
            let leaf = nested(
                nested(nested(nested(nested(&mut root, "PPU-abc"), "One"), "Game"), "SER"),
                "01.00",
            );
            leaf.insert(Yaml::String(K_ENABLED.into()), Yaml::Boolean(true));
            let other = nested(
                nested(nested(nested(nested(&mut root, "PPU-abc"), "Two"), "Game"), "SER"),
                "01.00",
            );
            other.insert(Yaml::String(K_ENABLED.into()), Yaml::Boolean(true));
        }
        remove(&mut root, &["PPU-abc", "One", "Game", "SER", "01.00"]);
        assert!(root.get(&Yaml::String("PPU-abc".into())).is_some());
        let kept = root[&Yaml::String("PPU-abc".into())].as_hash().unwrap();
        assert!(kept.get(&Yaml::String("Two".into())).is_some());
        assert!(kept.get(&Yaml::String("One".into())).is_none());
    }

    #[test]
    fn a_damaged_download_is_refused() {
        // sha256 of "hello"
        let good = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        assert!(matches_checksum("hello", good));
        assert!(!matches_checksum("hello world", good));
    }

    /// Reads the file RPCS3 actually publishes. Set OMOIO_PATCH_YML to a copy
    /// of it to run this.
    #[test]
    #[ignore]
    fn reads_the_published_patch_file() {
        let path = std::env::var("OMOIO_PATCH_YML").expect("set OMOIO_PATCH_YML");
        let root = load(&PathBuf::from(path)).expect("parsed");
        let top = root.as_hash().expect("a map at the top");
        let entries = patch_entries(top);
        assert!(entries.len() > 100, "only found {} patch entries", entries.len());

        // A repeated hash must appear once, not twice, or a patch RPCS3 never
        // applies would be offered as though it did.
        let mut names: Vec<&String> = entries.iter().map(|(hash, _)| hash).collect();
        let before = names.len();
        names.sort();
        names.dedup();
        assert_eq!(before, names.len(), "the same hash was kept twice");

        // No key should still be carrying the padding used to make it unique.
        assert!(!names.iter().any(|hash| hash.ends_with(' ')));

        // Nearly every patch names its games through an alias, so this fails
        // loudly if alias support ever goes away.
        let with_games: usize = entries
            .iter()
            .map(|(_, entry)| {
                entry
                    .values()
                    .filter(|info| {
                        info.as_hash()
                            .and_then(|i| i.get(&Yaml::String(K_GAMES.into())))
                            .and_then(Yaml::as_hash)
                            .is_some()
                    })
                    .count()
            })
            .sum();
        assert!(with_games > 100, "only {with_games} patches named their games");
    }

    #[test]
    fn a_repeated_key_parses_and_the_last_one_wins() {
        // Both halves of what the published file does: repeated Anchors blocks
        // whose anchors must all survive, and a repeated entry.
        let text = "\
Anchors:
  first: &first
    \"Game One\":
      SER00001: [ 01.00 ]
Anchors:
  second: &second
    \"Game Two\":
      SER00002: [ 01.00 ]
PPU-abc:
  \"Old\":
    Games: *first
PPU-abc:
  \"New\":
    Games: *second
";
        let root = parse(text).expect("a repeated key should not stop the file being read");
        let entries = patch_entries(root.as_hash().unwrap());

        assert_eq!(entries.len(), 1, "the repeated hash should appear once");
        let (hash, patches) = &entries[0];
        assert_eq!(hash, "PPU-abc", "the padding should be gone");
        // yaml-cpp keeps the last, so RPCS3 only ever applies "New".
        assert!(patches.contains_key(&Yaml::String("New".into())));
        assert!(!patches.contains_key(&Yaml::String("Old".into())));
        // The anchor from the first block still resolved, which is why the
        // blocks are renamed rather than dropped.
        assert!(root["Anchors"]["first"].as_hash().is_some());
    }

    /// One patch for one game by serial, the real MLAA fix written for every
    /// game, and another "All" patch that is not one of Omoio's fixes.
    const LIST: &str = "\
PPU-abc:
  \"Unlock FPS\":
    Games:
      \"LittleBigPlanet 3\":
        BCES01663: [ 01.26 ]
SPU-702d0205a89d445d15dc0f96548546c4e2e7a59f:
  \"Disable SPU MLAA - LittleBigPlanet 2, LittleBigPlanet 3, LittleBigPlanet Hub\":
    Games:
      All:
        All: [ All ]
SPU-def:
  \"Some other patch for every game\":
    Games:
      All:
        All: [ All ]
";

    #[test]
    fn an_all_patch_on_the_fix_list_is_offered_and_switched_on_under_all() {
        let root = parse(LIST).unwrap();
        let found = match_title(root.as_hash().unwrap(), "BCES01663", "01.26", &[]);
        let mlaa = found
            .iter()
            .find(|p| p.name.starts_with("Disable SPU MLAA"))
            .expect("the MLAA fix is offered for LittleBigPlanet 3");
        assert_eq!(mlaa.serial, "All");
        assert!(mlaa.applies);
        assert!(mlaa.fix.is_some(), "the reason travels with it");
        // Where RPCS3 looks for it. The game's own serial here is what made it
        // look switched on while RPCS3 never applied it.
        let keys = entry_keys(mlaa, "BCES01663", "01.26");
        assert_eq!(keys[2..], ["All".to_string(), "All".to_string(), "All".to_string()]);
    }

    #[test]
    fn an_all_patch_off_the_fix_list_is_not_offered() {
        let root = parse(LIST).unwrap();
        let found = match_title(root.as_hash().unwrap(), "BCES01663", "01.26", &[]);
        assert!(!found.iter().any(|p| p.name.starts_with("Some other patch")));
        let lbp1 = match_title(root.as_hash().unwrap(), "BCES00141", "01.30", &[]);
        assert!(lbp1.is_empty(), "nothing in this list is for LittleBigPlanet 1");
    }

    /// A patch written for two versions of one game, as an update leaves a
    /// game with a choice of two.
    const TWO_VERSIONS: &str = "\
PPU-sf:
  \"60 FPS\":
    Games:
      \"Skylanders SWAP Force\":
        BLES01860: [ 01.00, 01.01 ]
";

    #[test]
    fn a_patch_shows_as_on_only_for_the_version_its_switch_was_written_for() {
        let list = parse(TWO_VERSIONS).unwrap();
        let shown = |config: &Hash, version: &str| {
            let found = match_title(list.as_hash().unwrap(), "BLES01860", version, &switched_on(config));
            found.into_iter().find(|p| p.name == "60 FPS").unwrap()
        };
        let mut config = Hash::new();
        // Switched on while the disc's 01.00 ran.
        let on_disc = shown(&config, "01.00");
        switch(&mut config, &entry_keys(&on_disc, "BLES01860", "01.00"), true);
        assert!(shown(&config, "01.00").enabled);
        // Updated to 01.01, which RPCS3 reads its own switch for.
        let updated = shown(&config, "01.01");
        assert!(updated.applies && !updated.enabled, "01.00's switch isn't 01.01's");
        // On, and off again, for the version that runs.
        switch(&mut config, &entry_keys(&updated, "BLES01860", "01.01"), true);
        assert!(shown(&config, "01.01").enabled);
        switch(&mut config, &entry_keys(&updated, "BLES01860", "01.01"), false);
        assert!(!shown(&config, "01.01").enabled, "not stuck on");
        assert!(shown(&config, "01.00").enabled, "01.00's own is left as it was");
    }

    /// SWAP Force's entry as RPCS3's list has it, less what it changes.
    const MESH: &str = "\
PPU-e4996b3dde924372f97b4f928771a2896aadf3b4:
  Disable mesh trimming:
    Games:
      \"Skylanders SWAP Force\":
        BLES01860: [ \"01.01\" ]
";

    #[test]
    fn patches_on_in_another_rpcs3_come_with_the_values_chosen_in_them() {
        let list = "PPU-1:\n  60 FPS:\n    Games:\n      A Game:\n        BLES00001: [ \"01.00\", \"01.01\" ]\n";
        let theirs = "PPU-1:\n  60 FPS:\n    A Game:\n      BLES00001:\n        \"01.00\":\n          Enabled: true\n          \
                      Configurable Values:\n            Speed: 2\n        \"01.01\": true\n  Mine:\n    A Game:\n      \
                      BLES00001:\n        \"01.00\":\n          Enabled: true\n";
        let (list, theirs) = (parse(list).unwrap(), parse(theirs).unwrap());
        let (list, theirs) = (list.as_hash().unwrap(), theirs.as_hash().unwrap());
        let (found, unknown) = on_elsewhere(theirs, list, &[]);
        assert_eq!((found.len(), unknown, patches_on(theirs)), (1, 1, 2));
        let (name, serial, switches) = &found[0];
        assert_eq!((name.as_str(), serial.as_str(), switches.len()), ("60 FPS", "BLES00001", 2));

        let mut ours = Hash::new();
        for (keys, switch) in switches {
            *leaf(&mut ours, keys) = switch.clone();
        }
        assert_eq!(switched_on(&ours).len(), 2);
        let first = leaf(&mut ours, &switches[0].0);
        assert!(last(first, "Configurable Values").is_some());
        assert!(on_elsewhere(theirs, list, &switched_on(&ours)).0.is_empty(), "on in Omoio already");
        for (keys, _) in switches {
            switch(&mut ours, keys, false);
        }
        assert_eq!(on_elsewhere(theirs, list, &switched_on(&ours)).0.len(), 1, "switched off by hand leaves no trace, hence `unsure`");

        let mlaa = format!("{MESH_ON}      BLES01860:\n        \"01.01\":\n          Enabled: true\n");
        let (mesh, on) = (parse(MESH).unwrap(), parse(&mlaa).unwrap());
        let (found, unknown) = on_elsewhere(on.as_hash().unwrap(), mesh.as_hash().unwrap(), &[]);
        assert_eq!((found.len(), unknown), (0, 0), "Omoio's own fix is Omoio's to switch");
    }

    const MESH_ON: &str = "PPU-e4996b3dde924372f97b4f928771a2896aadf3b4:\n  Disable mesh trimming:\n    Skylanders SWAP Force:\n";

    #[test]
    fn a_fix_waiting_for_an_update_says_where_it_comes_from() {
        let list = parse(MESH).unwrap();
        let pack = |version: &str| as_pack(match_title(list.as_hash().unwrap(), "BLES01860", version, &[]).remove(0));
        let waiting = pack("01.00");
        assert!(!waiting.applies && waiting.on_because.is_none());
        let needs = waiting.needs.unwrap();
        assert!(needs.starts_with("Written for version 01.01. That update is on the game's disc"), "{needs}");
        let ready = pack("01.01");
        assert!(ready.applies && ready.needs.is_none());
        // Both show at 100% too, where Omoio leaves the patch off.
        assert!(needs.contains("Above 100% resolution, Omoio turns this on"), "{needs}");
        assert!(ready.on_because.unwrap().starts_with("Omoio turns this on once the game is drawn above 100%"));
    }

    #[test]
    fn a_switch_for_every_version_holds_whatever_version_runs() {
        let list = parse(LIST).unwrap();
        let mlaa = |config: &Hash, version: &str| {
            match_title(list.as_hash().unwrap(), "BCES01663", version, &switched_on(config))
                .into_iter()
                .find(|p| p.name.starts_with("Disable SPU MLAA"))
                .unwrap()
        };
        let mut config = Hash::new();
        let keys = entry_keys(&mlaa(&config, "01.26"), "BCES01663", "01.26");
        switch(&mut config, &keys, true);
        // Written out and read back, as set_enabled and for_title do.
        let mut out = String::new();
        YamlEmitter::new(&mut out).dump(&Yaml::Hash(config)).unwrap();
        let config = parse(&out).unwrap();
        let config = config.as_hash().unwrap();
        assert!(mlaa(config, "01.26").enabled);
        assert!(mlaa(config, "01.30").enabled, "an update keeps it on");
    }

    #[test]
    fn a_switch_keeps_the_others_even_when_the_file_cant_be_read() {
        let folder = std::env::temp_dir().join(format!("omoio-patch-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("patch_config.yml");
        let keys = |name: &str| ["PPU-abc", name, "A game", "BLES00001", "01.00"].map(str::to_string);
        let on = |file: &Path| switched_on(load(&file.to_path_buf()).unwrap().as_hash().unwrap()).len();
        set_in_file(&file, &keys("First"), true, &[]).unwrap();
        set_in_file(&file, &keys("Second"), true, &[]).unwrap();
        assert_eq!(on(&file), 2);
        set_in_file(&file, &keys("Third"), true, &[keys("First")]).unwrap();
        assert_eq!(on(&file), 2, "one on and one off");
        // A file RPCS3 was still writing, or one edited by hand.
        let damaged = "PPU-abc:\n  \"First\": {\n";
        std::fs::write(&file, damaged).unwrap();
        for switched in [true, false] {
            assert!(set_in_file(&file, &keys("Third"), switched, &[]).is_err());
            assert_eq!(std::fs::read_to_string(&file).unwrap(), damaged);
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn reads_the_switches_rpcs3_writes() {
        // Switched on; switched off with a value of its own changed, which
        // RPCS3 keeps without Enabled; and switched on in RPCS3's older form.
        let text = "\
PPU-abc:
  \"Unlock FPS\":
    \"LittleBigPlanet 3\":
      BCES01663:
        01.26:
          Enabled: true
SPU-def:
  \"Changed, then switched off\":
    All:
      All:
        All:
          Configurable Values:
            Speed: 2
PPU-old:
  \"From before values\":
    \"LittleBigPlanet 2\":
      BCES00850:
        01.33: true
";
        let root = parse(text).unwrap();
        let keys = |keys: [&str; 5]| keys.map(str::to_string);
        assert_eq!(
            switched_on(root.as_hash().unwrap()),
            [
                keys(["PPU-abc", "Unlock FPS", "LittleBigPlanet 3", "BCES01663", "01.26"]),
                keys(["PPU-old", "From before values", "LittleBigPlanet 2", "BCES00850", "01.33"]),
            ]
        );
    }

    #[test]
    fn only_one_patch_of_a_group_is_on() {
        let list = "\
PPU-abc:
  \"50 FPS\":
    Group: FPS
    Games:
      \"A game\":
        BLUS30847: [ 01.00, 01.01 ]
  \"No blur\":
    Games:
      \"A game\":
        BLUS30847: [ 01.00 ]
  \"No fog\":
    Group: Fog
    Games:
      \"A game\":
        BLUS30847: [ 01.00 ]
PPU-def:
  \"30 FPS\":
    Group: FPS
    Games:
      \"A game\":
        BLUS30847: [ 01.00 ]
  \"50 FPS\":
    Group: FPS
    Games:
      \"A game\":
        BLUS30847: [ 01.00 ]
";
        let list = parse(list).unwrap();
        let patches = |version: &str| match_title(list.as_hash().unwrap(), "BLUS30847", version, &[]);
        let out = |version: &str, name: &str| {
            let all = patches(version);
            let patch = all.iter().find(|patch| patch.name == name).unwrap();
            ruled_out(&all, patch, "BLUS30847", version).into_iter().map(|keys| keys[1].clone()).collect::<Vec<_>>()
        };
        assert_eq!(out("01.00", "50 FPS"), ["30 FPS"]);
        assert_eq!(out("01.00", "30 FPS"), ["50 FPS", "50 FPS"], "for either executable");
        for alone in ["No blur", "No fog"] {
            assert!(out("01.00", alone).is_empty());
        }
        assert!(out("01.01", "50 FPS").is_empty(), "30 FPS isn't for this version");
        let at = |hash: &str, name: &str| [hash, name, "A game", "BLUS30847", "01.00"].map(str::to_string);
        let ours = [at("PPU-def", "30 FPS"), at("PPU-abc", "No blur"), at("PPU-abc", "No fog")];
        let beside = |name: &str| rivals(list.as_hash().unwrap(), &ours, &at("PPU-abc", name));
        assert_eq!(beside("50 FPS"), ours[..1], "one from an old RPCS3 takes the other's place");
        assert!(beside("No blur").is_empty() && beside("No fog").is_empty());
        let says = |version: &str| {
            let packs = patches(version).into_iter().map(as_pack);
            packs.filter(|pack| pack.about.contains("only one")).map(|pack| pack.name).collect::<Vec<_>>()
        };
        assert_eq!(says("01.00"), ["30 FPS", "50 FPS", "50 FPS"]);
        assert!(says("01.01").is_empty());

        // Both on already, as Omoio 0.5.0 left them.
        let on = ["50 FPS", "30 FPS"].map(|name| {
            let hash = if name == "50 FPS" { "PPU-abc" } else { "PPU-def" };
            [hash, name, "A game", "BLUS30847", "01.00"].map(str::to_string)
        });
        let about = |on: &[[String; 5]], name: &str| {
            let found = match_title(list.as_hash().unwrap(), "BLUS30847", "01.00", on);
            let patch = found.into_iter().find(|patch| patch.name == name && patch.enabled).unwrap();
            as_pack(patch).about
        };
        assert!(about(&on, "50 FPS").starts_with("Also on: 30 FPS."));
        assert!(about(&on, "30 FPS").starts_with("Also on: 50 FPS."));
        assert!(about(&on[..1], "50 FPS").contains("at a time: 30 FPS, 50 FPS."));
    }

    #[test]
    fn a_patch_switched_off_keeps_the_values_chosen_in_rpcs3() {
        let text = "\
PPU-abc:
  \"Unlock FPS\":
    \"LittleBigPlanet 3\":
      BCES01663:
        01.26:
          Enabled: true
          Configurable Values:
            Speed: 2
";
        let mut root = parse(text).unwrap().into_hash().unwrap();
        let on = root.clone();
        let keys = ["PPU-abc", "Unlock FPS", "LittleBigPlanet 3", "BCES01663", "01.26"].map(str::to_string);
        switch(&mut root, &keys, false);
        assert!(switched_on(&root).is_empty());
        assert!(!root.is_empty(), "the values went with it");
        switch(&mut root, &keys, true);
        assert_eq!(switched_on(&root), switched_on(&on));
        let values = |root: Hash| Yaml::Hash(root)["PPU-abc"]["Unlock FPS"]["LittleBigPlanet 3"]["BCES01663"]["01.26"]["Configurable Values"].clone();
        assert_eq!(values(root)["Speed"].as_i64(), Some(2));
        // The older form is the switch alone, so all of it goes.
        let mut old = parse("PPU-abc:\n  \"Unlock FPS\":\n    \"LittleBigPlanet 3\":\n      BCES01663:\n        01.26: true\n").unwrap().into_hash().unwrap();
        switch(&mut old, &keys, false);
        assert!(old.is_empty());
    }

    const EUROPEAN: &str = "BLES01689";

    fn giants(version: &str, on: &[[String; 5]]) -> Vec<Patch> {
        in_text(own_text(EUROPEAN).unwrap(), EUROPEAN, version, on)
    }

    #[test]
    fn omoios_own_patches_are_whole_and_only_for_the_disc_they_were_made_for() {
        for (serial, text) in OWN {
            assert!(text.starts_with("# Omoio's own patches"), "says whose it is");
            assert_eq!(parse(text).unwrap()["Version"].as_f64(), PATCH_ENGINE_VERSION.parse().ok());
            let fixed = super::super::fixes::for_game(serial).len();
            let patches = in_text(text, serial, "", &[]);
            let waiting = ASKED_FOR.iter().filter(|(of, ..)| of == serial).count();
            assert_eq!(patches.len(), fixed + waiting, "each is on the list of fixes or waits for the player");
            for patch in &patches {
                assert_eq!((patch.serial.as_str(), patch.author.as_str()), (*serial, "Omoio"));
                assert!(patch.fix.is_some() != asked_for(patch).is_some() && patch.group.is_empty(), "{}", patch.name);
                assert!(is_own(serial, &patch.hash, &patch.name));
            }
        }
        let root = parse(own_text(EUROPEAN).unwrap()).unwrap();
        let changes = |name: &str| root["PPU-0ba976e132c1f2625dbe2202a4bcabbf5d6d3639"][name]["Patch"].as_vec().unwrap().len();
        assert_eq!(changes("Mark a load as running before it starts"), 10);
        assert_eq!(changes("Wake the SPUs again while waiting"), 1);
        assert_eq!(changes("Read every new figure from the start"), 8);
    }

    #[test]
    fn both_discs_of_giants_get_the_same_file_so_one_never_keeps_the_other_from_its_patches() {
        // RPCS3 reads every file there and skips a patch it has already read
        // under that name, unless its version is higher. For a player with
        // both discs, the file read first has to name both.
        let text = own_text(EUROPEAN).unwrap();
        assert_eq!(own_text("BLUS30968"), Some(text));
        for disc in [EUROPEAN, "BLUS30968"] {
            let patches = in_text(text, disc, "01.00", &[]);
            assert_eq!(patches.len(), 3, "{disc}");
            // Omoio 0.6.0 left a file with 1.0 of them, for one disc only.
            assert!(patches.iter().all(|patch| patch.applies), "{disc}");
            let older = patches.iter().filter(|patch| patch.name != "Read every new figure from the start");
            assert!(older.map(|patch| patch.version.as_str()).eq(["1.1", "1.1"]), "{disc}");
        }
        // Its first line, by which Omoio knows that file as its own to replace.
        assert_eq!(text.lines().next(), Some("# Omoio's own patches for Skylanders Giants, BLES01689 01.00."));
    }

    #[test]
    fn trap_teams_60_fps_waits_for_the_player_and_says_what_was_seen() {
        const TRAP_TEAM: &str = "BLES02055";
        let there = |serial: &str, version: &str, on: &[[String; 5]]| in_text(own_text(TRAP_TEAM).unwrap(), serial, version, on);
        assert!(super::super::fixes::for_game(TRAP_TEAM).is_empty(), "Omoio never switches it on");
        let [patch] = &there(TRAP_TEAM, "01.00", &[])[..] else { panic!("one patch, and no other") };
        let pack = as_pack(patch.clone());
        assert!(pack.applies && !pack.on && pack.on_because.is_none());
        let warning = pack.warning.unwrap();
        assert!(warning.contains("fast processor") && warning.contains("only menus and films"), "{warning}");

        let mut config = Hash::new();
        switch(&mut config, &entry_keys(patch, TRAP_TEAM, "01.00"), true);
        assert!(there(TRAP_TEAM, "01.00", &switched_on(&config))[0].enabled);
        // Another version, or another disc, is another program.
        assert!(!there(TRAP_TEAM, "01.01", &switched_on(&config))[0].applies);
        assert!(there("BLUS00001", "01.00", &[]).is_empty());
        // One of the same name in RPCS3's own list is not ours to speak for.
        assert_eq!(as_pack(Patch { hash: "PPU-other".into(), ..patch.clone() }).warning, None);
    }

    #[test]
    fn omoios_own_patches_switch_apart_and_only_for_their_version() {
        let on = |config: &Hash, version: &str| {
            giants(version, &switched_on(config)).into_iter().filter(|patch| patch.enabled).map(|patch| patch.name).collect::<Vec<_>>()
        };
        let mut config = Hash::new();
        let all = giants("01.00", &[]);
        assert!(all.iter().all(|patch| patch.applies && !patch.enabled));
        for patch in &all {
            switch(&mut config, &entry_keys(patch, EUROPEAN, "01.00"), true);
        }
        assert_eq!(on(&config, "01.00").len(), 3);
        // An update is another program, so none fits it or shows as on.
        assert!(on(&config, "01.01").is_empty());
        let updated = as_pack(giants("01.01", &switched_on(&config)).remove(0));
        assert!(!updated.applies && updated.on_because.is_none());
        assert_eq!(updated.needs.as_deref(), Some("Written for version 01.00."));

        switch(&mut config, &entry_keys(&all[0], EUROPEAN, "01.00"), false);
        assert_eq!(on(&config, "01.00"), [all[1].name.clone(), all[2].name.clone()]);
        let packs: Vec<_> = giants("01.00", &switched_on(&config)).into_iter().map(as_pack).collect();
        assert!(packs.iter().all(|pack| pack.on_because.is_some() && pack.by.starts_with("by Omoio · v1.")));
    }

    #[test]
    fn a_players_own_patch_file_is_never_written_over() {
        let folder = std::env::temp_dir().join(format!("omoio-own-patches-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("BLES01689_patch.yml");
        let text = own_text(EUROPEAN).unwrap();
        assert!(is_ours_to_write(&file, text), "nothing there");
        std::fs::write(&file, format!("{}\nVersion: 1.2\n", text.lines().next().unwrap())).unwrap();
        assert!(is_ours_to_write(&file, text), "from an earlier Omoio");
        std::fs::write(&file, "Version: 1.2\n").unwrap();
        assert!(!is_ours_to_write(&file, text));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_patch_for_one_game_keeps_that_games_serial_and_version() {
        let root = parse(LIST).unwrap();
        let found = match_title(root.as_hash().unwrap(), "BCES01663", "01.26", &[]);
        let fps = found.iter().find(|p| p.name == "Unlock FPS").unwrap();
        assert_eq!(fps.serial, "BCES01663");
        assert!(fps.fix.is_none(), "not one of Omoio's fixes, so it waits for the user");
        let keys = entry_keys(fps, "BCES01663", "01.26");
        assert_eq!(
            keys[2..],
            ["LittleBigPlanet 3".to_string(), "BCES01663".to_string(), "01.26".to_string()]
        );
    }
}
