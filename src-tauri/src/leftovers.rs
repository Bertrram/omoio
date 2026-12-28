//! Folders Omoio fills with gigabytes and means to take away again, or to
//! rename once whole: a game being unpacked, a copy made to read pictures
//! from. Each is noted in Omoio's data folder while it is there, one to a
//! line, so one Omoio was closed in the middle of goes at a later start. The
//! note stays until the folder is known to be gone: its drive may not be
//! plugged in at the next start, or another program may hold a file in it.

use std::path::{Path, PathBuf};

fn write(note: &Path, places: &[PathBuf]) {
    if places.is_empty() {
        let _ = std::fs::remove_file(note);
        return;
    }
    let lines: Vec<String> = places.iter().map(|place| place.to_string_lossy().into_owned()).collect();
    let _ = crate::core::files::replace(note, lines.join("\n"));
}

pub fn noted(note: &Path) -> Vec<PathBuf> {
    let text = std::fs::read_to_string(note).unwrap_or_default();
    text.lines().filter(|line| !line.is_empty()).map(PathBuf::from).collect()
}

pub fn add(note: &Path, place: &Path) {
    let mut places = noted(note);
    if !places.iter().any(|known| known == place) {
        places.push(place.to_path_buf());
        write(note, &places);
    }
}

pub fn forget(note: &Path, place: &Path) {
    let mut places = noted(note);
    places.retain(|known| known != place);
    write(note, &places);
}

/// Deletes the folder, and forgets it once it is gone.
pub fn remove(note: &Path, place: &Path) {
    let _ = std::fs::remove_dir_all(crate::archive::extended_length(place));
    if !crate::core::types::drive_is_away(place) && !place.exists() {
        forget(note, place);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn a_folder_on_a_drive_that_is_out_stays_noted_until_the_drive_is_back() {
        let dir = std::env::temp_dir().join(format!("omoio-leftovers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (note, there) = (dir.join("note.txt"), dir.join("there"));
        std::fs::create_dir_all(&there).unwrap();
        // Nothing is mounted under this name.
        let away = PathBuf::from(format!("/media/omoio-test-{}/stick/copy", std::process::id()));
        add(&note, &there);
        add(&note, &away);
        for place in noted(&note) {
            remove(&note, &place);
        }
        assert_eq!(noted(&note), [away]);
        assert!(!there.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_is_forgotten_only_once_it_is_gone() {
        let dir = std::env::temp_dir().join(format!("omoio-leftovers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (note, held, free) = (dir.join("note.txt"), dir.join("held"), dir.join("free"));
        for folder in [&held, &free] {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join("game.bin"), b"part").unwrap();
            add(&note, folder);
            add(&note, folder);
        }
        // A drive that isn't plugged in.
        let unplugged = ('D'..='Z')
            .map(|letter| PathBuf::from(format!("{letter}:\\")))
            .find(|drive| !drive.exists())
            .unwrap()
            .join("copy");
        add(&note, &unplugged);

        // Held open without leave to delete it, as an emulator holds a file.
        use std::os::windows::fs::OpenOptionsExt;
        let holder = std::fs::OpenOptions::new().read(true).share_mode(1).open(held.join("game.bin")).unwrap();
        for place in noted(&note) {
            remove(&note, &place);
        }
        assert_eq!(noted(&note), [held.clone(), unplugged.clone()]);
        drop(holder);
        remove(&note, &held);
        assert_eq!(noted(&note), [unplugged.clone()]);
        forget(&note, &unplugged);
        assert!(!note.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
