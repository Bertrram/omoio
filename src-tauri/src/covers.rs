//! Real box art from RAWG, for people who switch it on.
//!
//! Off by default. The generated tile always works; this is extra. RAWG's
//! terms, read on 11 September 2026:
//!
//! - Every request carries an API key, and a key needs an account. Omoio uses
//!   the key the user gives it, so nothing is shipped in the app or the repo.
//! - Free for personal use up to 20,000 requests a month, non-commercial only.
//! - RAWG must be credited with an active link on every screen its images
//!   appear on. The interface does that wherever a RAWG cover is shown.
//!
//! RAWG knows games by name, not by title id, so a game is looked up by the
//! name its own metadata gives, and a result only counts when RAWG lists it
//! for the game's own console. Each game is asked about once and the answer kept, found
//! or not, so the monthly allowance lasts.
//!
//! The game's own picture is kept in the same folder, by `keep_own`. It needs
//! no key and nothing from the internet.

use crate::core::catalogue::same_game;
use crate::core::console::Console;
use crate::core::library::is_plain_id;
use std::path::{Path, PathBuf};

const SEARCH: &str = "https://api.rawg.io/api/games";
/// RAWG's name for each console's platform, as it appears in its results.
/// The PS3's was read off real results. The Wii U's has not been seen in one
/// yet. The Wii's and the GameCube's are as RAWG's own platform pages name
/// them (rawg.io/games/wii and rawg.io/games/gamecube, 8 October 2026).
fn platform(console: Console) -> &'static str {
    match console {
        Console::Ps3 => "PlayStation 3",
        Console::WiiU => "Wii U",
        Console::Wii => "Wii",
        Console::GameCube => "GameCube",
        Console::N3ds => "Nintendo 3DS",
    }
}

/// Where a RAWG cover for a title is kept, beside but apart from the dump's
/// own ICON0, so switching RAWG off goes straight back to that.
pub fn cached_path(covers: &Path, title_id: &str) -> PathBuf {
    covers.join(format!("{title_id}.rawg.jpg"))
}

/// RAWG's cover for a title, once there is one. A full disk once left an
/// empty file here, which is no cover.
pub fn cached(covers: &Path, title_id: &str) -> Option<PathBuf> {
    let cover = cached_path(covers, title_id);
    std::fs::metadata(&cover).is_ok_and(|held| held.is_file() && held.len() > 0).then_some(cover)
}

/// Keeps the game's own picture in `covers`, made by `picture` the first time
/// there is one, so the library keeps it after the drive goes away. Until
/// then `picture` is asked on every call, because one can turn up later:
/// Cemu writes a Wii U game's icon beside its first save. Once kept, it is
/// never made again.
pub fn keep_own(covers: &Path, title_id: &str, picture: impl FnOnce() -> Option<Vec<u8>>) -> Option<PathBuf> {
    if !is_plain_id(title_id) {
        return None;
    }
    let kept = covers.join(format!("{title_id}.png"));
    // Two lists read at once would write the same part over each other.
    static KEEPING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = KEEPING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !kept.is_file() {
        let picture = picture()?;
        std::fs::create_dir_all(covers).ok()?;
        // Written beside it and then renamed, so a write cut short never
        // leaves a broken picture that would be kept from then on.
        let part = kept.with_extension("png.part");
        std::fs::write(&part, picture).ok()?;
        std::fs::rename(&part, &kept).ok()?;
    }
    Some(kept)
}

/// Marks a title RAWG had nothing for, so it is not asked again.
fn miss_path(covers: &Path, title_id: &str) -> PathBuf {
    covers.join(format!("{title_id}.rawg.none"))
}

/// The name a cover was found by. One without it is from before another
/// game's could no longer be taken for it, and is asked about once more.
fn name_path(covers: &Path, title_id: &str) -> PathBuf {
    covers.join(format!("{title_id}.rawg.name"))
}

/// What is known of a title already: that it has a cover or that RAWG has
/// none. `None` when it is still to be asked about.
pub fn known(covers: &Path, title_id: &str) -> Option<bool> {
    if cached(covers, title_id).is_some() {
        return name_path(covers, title_id).is_file().then_some(true);
    }
    miss_path(covers, title_id).is_file().then_some(false)
}

/// Downloads an image, or nothing if what comes back is not one.
async fn download_image(client: &reqwest::Client, url: &str) -> Option<Vec<u8>> {
    let response = client.get(url).header("User-Agent", "Omoio").send().await.ok()?;
    let is_image = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|kind| kind.starts_with("image/"));
    if !response.status().is_success() || !is_image {
        return None;
    }
    response.bytes().await.ok().map(|bytes| bytes.to_vec())
}

/// Folds a name down to what two spellings of the same game share: case goes,
/// a trailing note like "(EU)" goes, and trademark signs and punctuation become
/// spaces, so "LittleBigPlanet™2" and "LittleBigPlanet 2" meet.
fn simplify(name: &str) -> String {
    without_note(name)
        .chars()
        .map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The name without a trailing bracketed note such as "(EU)", which says which
/// release it is rather than which game.
fn without_note(name: &str) -> &str {
    let trimmed = name.trim_end();
    match (trimmed.ends_with(')'), trimmed.rfind('(')) {
        (true, Some(open)) if open > 0 => trimmed[..open].trim_end(),
        _ => trimmed,
    }
}

/// Whether a result under another name is still the same game: a different
/// spelling or edition of it, or a numbered name with a subtitle after it, as
/// "Uncharted 2" and "Uncharted 2: Among Thieves" are. Without a number the
/// name is a whole series', and what comes after it makes another game, as
/// in "God of War: Ascension". So does a number after it, and one word is
/// too little to go by.
fn near(ours: &str, theirs: &str) -> bool {
    let (ours_key, theirs_key) = (same_game(ours), same_game(theirs));
    if !ours_key.is_empty() && ours_key == theirs_key {
        return true;
    }
    let is_number = |word: &str| word.contains(|c: char| c.is_ascii_digit()) || word.chars().all(|c| "ivx".contains(c));
    let (ours, theirs) = (simplify(ours), simplify(theirs));
    let (short, long) = if ours.len() < theirs.len() { (&ours, &theirs) } else { (&theirs, &ours) };
    short.contains(' ')
        && short.split(' ').next_back().is_some_and(is_number)
        && long
            .strip_prefix(short.as_str())
            .is_some_and(|rest| rest.starts_with(' ') && !rest.split_whitespace().any(is_number))
}

/// The image of the best match on the right platform: the one whose name is
/// the same as ours once both are simplified, or else one `near` it. RAWG
/// always answers with something, so any other result is another game.
fn pick(results: &[serde_json::Value], name: &str, platform: &str) -> Option<String> {
    let wanted = simplify(name);
    let on_ps3 = |game: &&serde_json::Value| {
        game.get("platforms")
            .and_then(|p| p.as_array())
            .is_some_and(|platforms| {
                platforms.iter().any(|p| {
                    p.pointer("/platform/name").and_then(|n| n.as_str()) == Some(platform)
                })
            })
    };
    let image = |game: &serde_json::Value| {
        game.get("background_image")
            .and_then(|i| i.as_str())
            .filter(|url| url.starts_with("https://"))
            .map(str::to_string)
    };

    let candidates: Vec<&serde_json::Value> = results.iter().filter(on_ps3).collect();
    let called = |game: &serde_json::Value, is: &dyn Fn(&str) -> bool| game.get("name").and_then(|n| n.as_str()).is_some_and(is);
    candidates
        .iter()
        .find(|game| called(game, &|theirs| simplify(theirs) == wanted))
        .or_else(|| candidates.iter().find(|game| called(game, &|theirs| near(name, theirs))))
        .and_then(|game| image(game))
}

const TOLD_EVERY: usize = 10;

const UNREACHABLE: &str = "Couldn't reach RAWG.";
const KEY_REFUSED: &str = "RAWG didn't accept that key.";

/// Asks about each game in turn and counts the covers there are. One game's
/// failure is passed over, so a picture that won't download never keeps the
/// games after it without theirs, and is said only when nothing came of the
/// rest. Without RAWG or a key it takes, every game would fail alike, so the
/// rest are left for another time.
///
/// `known` says what is known of a game without asking (`known`). `changed`
/// is told every few games asked about and at the end, however it ends, so
/// the covers there are show while the rest of a large library is looked up.
pub async fn each<T, F>(
    games: Vec<T>,
    known: impl Fn(&T) -> Option<bool>,
    ask: impl Fn(T) -> F,
    changed: impl Fn(),
) -> Result<usize, String>
where
    F: std::future::Future<Output = Result<bool, String>>,
{
    let mut found = 0;
    let mut untold = 0;
    let mut stopped = None;
    let mut failed = None;
    for game in games {
        if let Some(there) = known(&game) {
            found += usize::from(there);
            continue;
        }
        match ask(game).await {
            Ok(there) => {
                found += usize::from(there);
                untold += 1;
                if untold == TOLD_EVERY {
                    untold = 0;
                    changed();
                }
            }
            Err(why) if why == UNREACHABLE || why == KEY_REFUSED => {
                stopped = Some(why);
                break;
            }
            Err(why) => {
                crate::omoio_log::line(&format!("Covers: passed over a game: {why}"));
                failed.get_or_insert(why);
            }
        }
    }
    if untold > 0 {
        changed();
    }
    match (stopped, failed) {
        (Some(why), _) => Err(why),
        (None, Some(why)) if found == 0 => Err(why),
        _ => Ok(found),
    }
}

/// Fetches and keeps the cover for one title. Returns whether there is one
/// now. A title already asked about is not asked again.
pub async fn fetch(
    client: &reqwest::Client,
    key: &str,
    covers: &Path,
    title_id: &str,
    name: &str,
    console: Console,
) -> Result<bool, String> {
    if !is_plain_id(title_id) {
        return Err("Couldn't look up that cover.".to_string());
    }
    let dest = cached_path(covers, title_id);
    if let Some(there) = known(covers, title_id) {
        return Ok(there);
    }

    // Searched by the folded name, so a note like "(EU)" or a trademark sign
    // does not get in the way. The URL is built by hand because reqwest's
    // query helper sits behind a feature this build does not switch on.
    let search = simplify(name);
    let url = reqwest::Url::parse_with_params(
        SEARCH,
        &[("key", key), ("search", search.as_str()), ("page_size", "8")],
    )
    .map_err(|e| e.to_string())?;
    let response = client
        .get(url)
        .header("User-Agent", "Omoio")
        .send()
        .await
        .map_err(|_| UNREACHABLE.to_string())?;
    match response.status().as_u16() {
        200 => {}
        401 | 403 => return Err(KEY_REFUSED.to_string()),
        _ => return Err("RAWG isn't answering right now.".to_string()),
    }
    let body: serde_json::Value = response
        .json()
        .await
        .map_err(|_| "RAWG answered in a form Omoio doesn't understand.".to_string())?;
    let results = body
        .get("results")
        .and_then(|r| r.as_array())
        .cloned()
        .unwrap_or_default();

    std::fs::create_dir_all(covers).map_err(|e| e.to_string())?;
    let Some(url) = pick(&results, name, platform(console)) else {
        let _ = std::fs::write(miss_path(covers, title_id), b"");
        let _ = std::fs::remove_file(&dest);
        return Ok(false);
    };

    // A full image is around 200 KB and a catalogue page shows sixty. RAWG's
    // image host also answers a resize path, /media/resize/640/-/, but that is
    // not in their API documentation, so it is tried first and the original is
    // used whenever it does not come back as an image.
    let small = url.replacen("/media/", "/media/resize/640/-/", 1);
    let bytes = match download_image(client, &small).await {
        Some(bytes) => bytes,
        None => download_image(client, &url)
            .await
            .ok_or("Couldn't download the cover.")?,
    };
    crate::core::files::replace(&dest, &bytes).map_err(|e| e.to_string())?;
    let _ = std::fs::write(name_path(covers, title_id), search);
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn game(name: &str, platform: &str, image: &str) -> serde_json::Value {
        json!({
            "name": name,
            "background_image": image,
            "platforms": [{ "platform": { "name": platform } }]
        })
    }

    #[test]
    fn the_own_picture_is_asked_for_until_there_is_one_and_then_kept() {
        let covers = std::env::temp_dir().join(format!("omoio-covers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&covers);

        assert_eq!(keep_own(&covers, "WUD87E51FD0F7F95", || None), None, "not played yet");
        assert!(!covers.join("WUD87E51FD0F7F95.png").exists());

        let kept = keep_own(&covers, "WUD87E51FD0F7F95", || Some(b"first".to_vec())).unwrap();
        assert_eq!(kept, covers.join("WUD87E51FD0F7F95.png"));
        assert_eq!(std::fs::read(&kept).unwrap(), b"first");

        let again = keep_own(&covers, "WUD87E51FD0F7F95", || panic!("made again")).unwrap();
        assert_eq!(std::fs::read(again).unwrap(), b"first");
        assert!(!covers.join("WUD87E51FD0F7F95.png.part").exists());

        assert_eq!(keep_own(&covers, "../outside", || Some(b"x".to_vec())), None);
        let _ = std::fs::remove_dir_all(&covers);
    }

    #[test]
    fn a_cover_that_was_never_written_whole_is_no_cover() {
        let covers = std::env::temp_dir().join(format!("omoio-empty-cover-{}", std::process::id()));
        std::fs::create_dir_all(&covers).unwrap();
        assert_eq!(cached(&covers, "BLES01689"), None);
        std::fs::write(cached_path(&covers, "BLES01689"), b"").unwrap();
        assert_eq!(cached(&covers, "BLES01689"), None);
        std::fs::write(cached_path(&covers, "BLES01689"), b"jpg").unwrap();
        assert_eq!(cached(&covers, "BLES01689"), Some(cached_path(&covers, "BLES01689")));
        let _ = std::fs::remove_dir_all(&covers);
    }

    #[test]
    fn one_cover_that_fails_leaves_the_rest_theirs() {
        let ask = |answers: Vec<Result<bool, &'static str>>| {
            let asked = std::cell::Cell::new(0);
            let ask = |answer: Result<bool, &'static str>| {
                asked.set(asked.get() + 1);
                async move { answer.map_err(str::to_string) }
            };
            let done = tauri::async_runtime::block_on(each(answers, |_| None, ask, || {}));
            (done, asked.get())
        };
        assert_eq!(ask(vec![Ok(true), Err("no picture"), Ok(false), Ok(true)]), (Ok(2), 4));
        assert_eq!(ask(vec![Err("no picture"), Ok(false)]), (Err("no picture".to_string()), 2));
        assert_eq!(ask(vec![Ok(true), Err(KEY_REFUSED), Ok(true)]), (Err(KEY_REFUSED.to_string()), 2));
    }

    #[test]
    fn covers_show_before_the_whole_library_has_been_asked_about() {
        let told = |games: std::ops::Range<usize>, breaks_at: usize| {
            let (asked, told) = (std::cell::RefCell::new(Vec::new()), std::cell::RefCell::new(Vec::new()));
            let ask = |game: usize| {
                asked.borrow_mut().push(game);
                async move { if game == breaks_at { Err(UNREACHABLE.to_string()) } else { Ok(true) } }
            };
            // The first two have theirs from before.
            let known = |game: &usize| (*game < 2).then_some(true);
            let changed = || told.borrow_mut().push(asked.borrow().len());
            let done = tauri::async_runtime::block_on(each(games.collect(), known, ask, changed));
            (done, told.into_inner())
        };
        assert_eq!(told(0..27, 99), (Ok(27), vec![10, 20, 25]));
        assert_eq!(told(0..10, 6), (Err(UNREACHABLE.to_string()), vec![5]), "those fetched before the break show");
        assert_eq!(told(0..2, 99), (Ok(2), vec![]), "nothing new, nothing to draw again");
    }

    #[test]
    fn two_spellings_of_one_name_simplify_to_the_same() {
        assert_eq!(simplify("LittleBigPlanet™2 (EU)"), "littlebigplanet 2");
        assert_eq!(simplify("LittleBigPlanet™2 (EU)"), simplify("LittleBigPlanet 2"));
        assert_eq!(simplify("Demon's Souls™"), simplify("Demon s Souls"));
    }

    #[test]
    fn only_a_ps3_release_is_taken() {
        let results = [
            game("Demon's Souls", "PlayStation 5", "https://a/ps5.jpg"),
            game("Demon's Souls", "PlayStation 3", "https://a/ps3.jpg"),
        ];
        assert_eq!(pick(&results, "Demon's Souls™", "PlayStation 3").as_deref(), Some("https://a/ps3.jpg"));
    }

    #[test]
    fn the_same_name_wins_over_a_closer_rank() {
        let results = [
            game("LittleBigPlanet Karting", "PlayStation 3", "https://a/karting.jpg"),
            game("LittleBigPlanet 2", "PlayStation 3", "https://a/lbp2.jpg"),
        ];
        assert_eq!(pick(&results, "LittleBigPlanet 2", "PlayStation 3").as_deref(), Some("https://a/lbp2.jpg"));
    }

    #[test]
    fn another_games_cover_is_never_taken() {
        let picked = |ours: &str, theirs: &str| pick(&[game(theirs, "PlayStation 3", "https://a/x.jpg")], ours, "PlayStation 3").is_some();
        for (ours, theirs) in [
            ("game", "Uncharted 2: Among Thieves"),
            ("LittleBigPlanet", "LittleBigPlanet 2"),
            ("LittleBigPlanet", "LittleBigPlanet Karting"),
            ("Final Fantasy", "Final Fantasy XIII"),
            ("Dead Space 2", "Dead Space"),
            ("Dead Space 2", "Dead Space 3"),
            ("God of War", "God of War: Ascension"),
            ("Need for Speed Rivals", "Need for Speed"),
            ("Dead Space", "Dead Space Extraction"),
        ] {
            assert!(!picked(ours, theirs), "{ours} got the cover of {theirs}");
        }
        for (ours, theirs) in [
            ("Uncharted 2", "Uncharted 2: Among Thieves"),
            ("Ratchet & Clank: Into the Nexus", "Ratchet and Clank: Into the Nexus"),
            ("Skylanders SuperChargers", "Skylanders: Super Chargers"),
        ] {
            assert!(picked(ours, theirs), "{ours} lost the cover of {theirs}");
        }
    }

    #[test]
    fn a_cover_from_before_names_were_checked_is_asked_about_once_more() {
        let covers = std::env::temp_dir().join(format!("omoio-named-cover-{}", std::process::id()));
        std::fs::create_dir_all(&covers).unwrap();
        assert_eq!(known(&covers, "BLES01689"), None);
        std::fs::write(cached_path(&covers, "BLES01689"), b"jpg").unwrap();
        assert_eq!(known(&covers, "BLES01689"), None);
        assert!(cached(&covers, "BLES01689").is_some(), "it shows until RAWG has answered");
        std::fs::write(name_path(&covers, "BLES01689"), b"skylanders giants").unwrap();
        assert_eq!(known(&covers, "BLES01689"), Some(true));
        std::fs::write(miss_path(&covers, "BLES00002"), b"").unwrap();
        assert_eq!(known(&covers, "BLES00002"), Some(false));
        let _ = std::fs::remove_dir_all(&covers);
    }

    #[test]
    fn nothing_on_ps3_means_no_cover() {
        let results = [game("Halo 3", "Xbox 360", "https://a/halo.jpg")];
        assert_eq!(pick(&results, "Halo 3", "PlayStation 3"), None);
    }

    #[test]
    fn an_image_that_is_not_https_is_refused() {
        let results = [game("Flower", "PlayStation 3", "http://a/flower.jpg")];
        assert_eq!(pick(&results, "Flower", "PlayStation 3"), None);
    }
}
