//! Texture files of the player's own, which Dolphin draws in place of a
//! game's. Omoio opens the folder they go in and counts what is there, and
//! brings none of its own.
//!
//! Dolphin looks in `User/Load/Textures/<the game's id>`, or, only where that
//! isn't there, in the folder named by the id's first three characters, which
//! every region shares (`GetTextureDirectoriesWithGameId`). It takes the
//! `.png` and `.dds` files whose names begin with `tex1_`, in any folder below
//! (`HiresTexture::Update`). VideoCommon/HiresTextures.cpp, Dolphin 2609a, read
//! 25 December 2026.

use std::path::{Path, PathBuf};

/// The folder Dolphin reads for this game, there yet or not. A new one for the
/// whole id would hide one the player made for every region.
pub fn folder(user: &Path, id: &str) -> PathBuf {
    let all = user.join("Load").join("Textures");
    let every_region = all.join(id.get(..3).unwrap_or(id));
    let own = all.join(id);
    if !own.exists() && every_region.exists() { every_region } else { own }
}

pub fn count(folder: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => count(&entry.path()),
            Ok(_) => usize::from(is_texture(&entry.file_name().to_string_lossy())),
            Err(_) => 0,
        })
        .sum()
}

fn is_texture(name: &str) -> bool {
    let ending = name.rsplit_once('.').map(|(_, ending)| ending.to_ascii_lowercase());
    name.starts_with("tex1_") && matches!(ending.as_deref(), Some("png" | "dds"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_is_the_one_dolphin_reads() {
        let user = std::env::temp_dir().join(format!("omoio-textures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&user);
        let all = user.join("Load").join("Textures");
        assert_eq!(folder(&user, "SSPP52"), all.join("SSPP52"));
        assert_eq!(count(&all.join("SSPP52")), 0, "not made yet");

        std::fs::create_dir_all(all.join("SSP").join("levels")).unwrap();
        assert_eq!(folder(&user, "SSPP52"), all.join("SSP"));
        for name in ["tex1_64x64_a_14.png", "tex1_64x64_b_14.DDS", "readme.txt", "cover.png", "tex1_c.jpg"] {
            std::fs::write(all.join("SSP").join("levels").join(name), "").unwrap();
        }
        assert_eq!(count(&folder(&user, "SSPP52")), 2);

        std::fs::create_dir_all(all.join("SSPP52")).unwrap();
        assert_eq!(folder(&user, "SSPP52"), all.join("SSPP52"));
        let _ = std::fs::remove_dir_all(&user);
    }
}
