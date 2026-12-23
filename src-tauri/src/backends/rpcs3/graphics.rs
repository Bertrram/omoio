//! The picture, sized for the machine it runs on.
//!
//! RPCS3 draws every game at the PS3's own 1280x720 and multiplies that by
//! `Resolution Scale`, a percentage that ships at 100. On a 1440p screen that
//! means a 720p picture stretched to twice its size, which is the blur most
//! people blame on emulation. Omoio sets the scale once, from the display and
//! the graphics card, and never again: a value the user picks is theirs.
//!
//! Two numbers go into it, and only one is arithmetic:
//!
//! - **The display** decides what fills the screen: its height over 720. That
//!   part is exact.
//! - **Graphics memory** decides what the card can carry. Drawing at twice the
//!   resolution needs four times the pixels, and RPCS3 keeps several buffers of
//!   that size. The limits below are our judgement, not a published table;
//!   they are cautious on purpose, since a picture that is slightly soft is
//!   better than a game that stutters.

use crate::core::picture::{card_limit, Screen, Size, Sizes};
use tauri::AppHandle;

const KEY: &str = "Resolution Scale";
/// What RPCS3 ships with. Anything else was chosen by someone and is left.
const SHIPPED: u32 = 100;

/// The most a card of this memory should draw at.
fn most(graphics_memory: u64) -> u32 {
    card_limit(graphics_memory, [100, 150, 200, 300])
}

/// What fills the screen, to the nearest of RPCS3's steps of 50: 1080p is
/// 150, 1440p is 200, 2160p is 300.
fn fill(display_height: u32) -> u32 {
    ((display_height as f64 / 720.0 * 2.0).round() as u32 * 50).clamp(100, 300)
}

/// The scale that fills this display without asking more of the card than it
/// has.
pub fn recommended_scale(display_height: u32, graphics_memory: u64) -> u32 {
    fill(display_height).min(most(graphics_memory))
}

/// How large RPCS3 draws at a scale, from the 1280x720 nearly every game asks
/// for.
pub fn size(scale: u32) -> Size {
    Size {
        value: scale.to_string(),
        width: 1280 * scale / 100,
        height: 720 * scale / 100,
        what: format!("Resolution scale {scale}%"),
    }
}

/// Larger than the screen is up to twice what fills it, and never past 300,
/// the most the Resolution setting offers.
pub fn sizes(screen: &Screen) -> Sizes {
    let larger = (fill(screen.height) * 2).min(300);
    Sizes {
        original: size(SHIPPED),
        original_is: "as on the console",
        fits: size(recommended_scale(screen.height, screen.graphics_memory)),
        best: size(larger.min(most(screen.graphics_memory))),
        held: most(screen.graphics_memory) < larger,
    }
}

/// The scale currently in RPCS3's settings, if it has written them yet.
fn current(config: &str) -> Option<u32> {
    config
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with(KEY) && line[KEY.len()..].starts_with(':'))
        .and_then(|line| line[KEY.len() + 1..].trim().parse().ok())
}

/// Sets the scale for this machine if it is still at RPCS3's own default.
/// Returns the scale this machine should run at, or `None` when the user had
/// already chosen one of their own.
///
/// An error means RPCS3 has not written its settings yet, which it does on
/// first launch. The caller tries again next time rather than marking this as
/// done.
pub fn apply(app: &AppHandle, display_height: u32, graphics_memory: u64) -> Result<Option<u32>, String> {
    let path = super::install_dir(app)?.join("config").join("config.yml");
    let config = std::fs::read_to_string(&path)
        .map_err(|_| "RPCS3 hasn't written its settings yet.".to_string())?;
    if current(&config) != Some(SHIPPED) {
        return Ok(None);
    }

    let scale = recommended_scale(display_height, graphics_memory);
    if scale == SHIPPED {
        // Already right for this machine; nothing to write.
        return Ok(Some(scale));
    }
    let updated = super::account::replace_setting(&config, KEY, &scale.to_string());
    crate::core::files::replace(&path, updated).map_err(|e| e.to_string())?;
    Ok(Some(scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn the_display_decides_what_fills_it() {
        assert_eq!(recommended_scale(720, 16 * GIB), 100);
        assert_eq!(recommended_scale(1080, 16 * GIB), 150);
        assert_eq!(recommended_scale(1440, 16 * GIB), 200);
        assert_eq!(recommended_scale(2160, 16 * GIB), 300);
    }

    #[test]
    fn a_small_card_holds_it_back() {
        assert_eq!(recommended_scale(2160, 2 * GIB), 100);
        assert_eq!(recommended_scale(2160, 4 * GIB), 150);
        assert_eq!(recommended_scale(2160, 8 * GIB), 200);
        assert_eq!(recommended_scale(1440, 4 * GIB), 150);
    }

    #[test]
    fn the_three_sizes_go_by_the_screen_and_the_card() {
        let at = |height, gib: u64| {
            let screen = Screen { width: height * 16 / 9, height, graphics_memory: gib * GIB };
            let values: Vec<String> =
                sizes(&screen).choices().unwrap_or_default().into_iter().map(|choice| choice.value).collect();
            values.join(" ")
        };
        assert_eq!(at(720, 16), "100 200");
        assert_eq!(at(1080, 16), "100 150 300");
        assert_eq!(at(1440, 20), "100 200 300");
        assert_eq!(at(2160, 16), "100 300", "twice a 4K screen is past what RPCS3 offers");
        assert_eq!(at(1440, 8), "100 200");
        assert_eq!(at(1440, 4), "100 150");
        assert_eq!(at(1080, 8), "100 150 200");
        assert_eq!(at(2160, 2), "", "nothing larger for this card");
    }

    #[test]
    fn an_odd_display_rounds_to_a_step_and_stays_in_range() {
        assert_eq!(recommended_scale(1200, 16 * GIB), 150);
        assert_eq!(recommended_scale(1600, 16 * GIB), 200);
        assert_eq!(recommended_scale(480, 16 * GIB), 100);
        assert_eq!(recommended_scale(4320, 16 * GIB), 300);
    }

    #[test]
    fn only_the_scale_line_is_read() {
        // "Resolution" sits right above it and starts the same way.
        let config = "Video:\n  Resolution: 1280x720\n  Resolution Scale: 100\n";
        assert_eq!(current(config), Some(100));
        assert_eq!(current("Video:\n  Resolution: 1280x720\n"), None);
    }
}
