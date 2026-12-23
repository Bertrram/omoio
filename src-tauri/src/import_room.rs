//! How much room several archives need unpacked, told before the first of
//! them is, since the last one may be hours away.

use crate::archive;
use crate::commands::{settings_path, InstallState};
use crate::core::files::free_space;
use crate::core::settings::Settings;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, State};

#[derive(Debug, PartialEq, serde::Serialize)]
pub struct Room {
    /// Bytes, from each archive's own list of what is in it. An archive
    /// inside one can take more, which its own import checks.
    needed: u64,
    /// `None` when Windows doesn't say, as for some network drives.
    free: Option<u64>,
    /// Archives that couldn't be read. Their import says what is wrong.
    unknown: usize,
}

/// `None` with no archive among them: everything else is played where it is.
fn room(paths: &[PathBuf], free: Option<u64>, cancelled: impl Fn() -> bool) -> Option<Room> {
    let mut found = Room { needed: 0, free, unknown: 0 };
    let mut archives = 0;
    for path in paths {
        if cancelled() {
            break;
        }
        let Some(kind) = archive::detect_kind(path) else {
            continue;
        };
        archives += 1;
        match archive::unpacked_size(path, kind) {
            Ok(size) => found.needed += size,
            Err(_) => found.unknown += 1,
        }
    }
    (archives > 0).then_some(found)
}

/// Off the window's thread: an archive's list can take a moment to read from
/// a slow drive.
#[tauri::command]
pub async fn import_room(app: AppHandle, paths: Vec<PathBuf>, state: State<'_, InstallState>) -> Result<Option<Room>, String> {
    let cancel = state.cancel_import.clone();
    let folder = Settings::load(&settings_path(&app)?).games_folder;
    tauri::async_runtime::spawn_blocking(move || {
        room(&paths, folder.and_then(|folder| free_space(&folder)), || cancel.load(Ordering::Relaxed))
    })
    .await
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn the_archives_are_added_up_and_an_unreadable_one_is_counted() {
        let dir = std::env::temp_dir().join(format!("omoio-room-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let zip = |name: &str, size: usize| {
            let path = dir.join(name);
            let mut made = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            made.start_file("a.bin", zip::write::SimpleFileOptions::default()).unwrap();
            made.write_all(&vec![0; size]).unwrap();
            made.finish().unwrap();
            path
        };
        let (one, two) = (zip("one.zip", 70_000), zip("two.zip", 5_000));
        // The start of a zip, and nothing more of it.
        let broken = dir.join("broken.zip");
        std::fs::write(&broken, &std::fs::read(&one).unwrap()[..40]).unwrap();
        let image = dir.join("game.wua");
        std::fs::write(&image, b"not an archive").unwrap();

        let go = || false;
        let all = [one.clone(), image.clone(), broken, two];
        assert_eq!(room(&all, Some(80_000), go), Some(Room { needed: 75_000, free: Some(80_000), unknown: 1 }));
        assert_eq!(room(&[one], None, go), Some(Room { needed: 70_000, free: None, unknown: 0 }));
        assert_eq!(room(&[image, dir.clone()], Some(1), go), None, "nothing to unpack");
        assert_eq!(room(&all, Some(1), || true), None, "cancelled");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
