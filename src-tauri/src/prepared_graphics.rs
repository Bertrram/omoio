//! The graphics an emulator prepared for one game, which can be thrown away:
//! the emulator makes them again as the game is played. They are what to
//! clear when a game draws wrong, or crashes while it loads, after the
//! emulator or the graphics driver changed.
//!
//! Which files they are is each emulator's own business
//! (`EmulatorBackend::prepared_graphics`). Measuring and removing them is
//! the same for all, and nothing outside the folder the emulator keeps them
//! in is ever removed.

use crate::core::files::in_use;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// `folder` is where the emulator keeps them for every game, `parts` the
/// files and folders in it that are this game's. A part may not be there.
#[derive(Default)]
pub struct Prepared {
    pub folder: PathBuf,
    pub parts: Vec<PathBuf>,
}

impl Prepared {
    /// The parts that are there and really are inside the folder, however
    /// their paths were put together.
    fn there(&self) -> impl Iterator<Item = &Path> {
        let folder = self.folder.canonicalize().ok();
        self.parts.iter().map(PathBuf::as_path).filter(move |part| {
            let (Some(folder), Ok(part)) = (&folder, part.canonicalize()) else {
                return false;
            };
            part != *folder && part.starts_with(folder)
        })
    }

    pub fn size(&self) -> u64 {
        self.there().map(crate::saves::size).sum()
    }

    /// Removes them, and says how much that was. The error is whether
    /// something still has one of them open.
    pub fn clear(&self) -> Result<u64, bool> {
        let before = self.size();
        for part in self.there() {
            let gone = if part.is_dir() { std::fs::remove_dir_all(part) } else { std::fs::remove_file(part) };
            match gone {
                Err(error) if error.kind() != ErrorKind::NotFound => {
                    crate::omoio_log::line(&format!("couldn't clear {}: {error}", part.display()));
                    return Err(in_use(&error));
                }
                _ => {}
            }
        }
        Ok(before)
    }
}

/// Every folder of this name in `dir`, not looking further inside one.
pub fn folders_named(dir: &Path, name: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        // Not through a link to somewhere else.
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        if entry.file_name().eq_ignore_ascii_case(name) {
            found.push(entry.path());
        } else {
            found.extend(folders_named(&entry.path(), name));
        }
    }
    found
}

/// Every file in `dir` whose name `is_ours` takes.
pub fn files_where(dir: &Path, is_ours: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter(|entry| entry.file_name().to_str().is_some_and(&is_ours))
        .map(|entry| entry.path())
        .collect()
}

/// A folder of files for the emulators' tests, each four bytes long, and
/// what is left of them.
#[cfg(test)]
pub mod testing {
    use std::path::{Path, PathBuf};

    pub struct Tree(pub PathBuf);

    impl Tree {
        pub fn new(name: &str, files: &[&str]) -> Self {
            let root = std::env::temp_dir().join(format!("omoio-prepared-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            for file in files {
                let path = root.join(file);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, b"made").unwrap();
            }
            Tree(root)
        }

        pub fn left(&self) -> Vec<String> {
            fn inside(root: &Path, dir: &Path, found: &mut Vec<String>) {
                for entry in std::fs::read_dir(dir).unwrap().flatten() {
                    if entry.path().is_dir() {
                        inside(root, &entry.path(), found);
                    } else {
                        found.push(entry.path().strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
                    }
                }
            }
            let mut found = Vec::new();
            inside(&self.0, &self.0, &mut found);
            found.sort();
            found
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::Tree;
    use super::*;

    #[test]
    fn nothing_outside_the_folder_is_ever_removed() {
        let tree = Tree::new("outside", &["cache/A/one.bin", "saves/save.dat"]);
        let folder = tree.0.join("cache");
        let parts = [
            folder.clone(),
            folder.join(""),
            folder.join(".."),
            folder.join("..").join("saves"),
            folder.join("A").join("..").join("..").join("saves").join("save.dat"),
            tree.0.join("saves"),
            folder.join("not there"),
        ];
        let prepared = Prepared { folder, parts: parts.to_vec() };
        assert_eq!(prepared.size(), 0);
        assert_eq!(prepared.clear(), Ok(0));
        assert_eq!(tree.left(), ["cache/A/one.bin", "saves/save.dat"]);
        // None at all, as for a game without a known id.
        assert_eq!(Prepared::default().clear(), Ok(0));
    }

    #[test]
    fn what_is_cleared_is_counted() {
        let tree = Tree::new("counted", &["cache/A/one.bin", "cache/A/deep/two.bin", "cache/B.bin", "cache/C.bin"]);
        let folder = tree.0.join("cache");
        let prepared = Prepared { parts: vec![folder.join("A"), folder.join("B.bin")], folder };
        assert_eq!(prepared.size(), 12);
        assert_eq!(prepared.clear(), Ok(12));
        assert_eq!(tree.left(), ["cache/C.bin"]);
        assert_eq!(prepared.size(), 0);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_something_holds_open_is_said_so() {
        use std::os::windows::fs::OpenOptionsExt;
        let tree = Tree::new("held", &["cache/A.bin"]);
        let file = tree.0.join("cache/A.bin");
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&file).unwrap();
        let prepared = Prepared { folder: tree.0.join("cache"), parts: vec![file] };
        assert_eq!(prepared.clear(), Err(true));
        drop(held);
        assert_eq!(prepared.clear(), Ok(4));
    }
}
