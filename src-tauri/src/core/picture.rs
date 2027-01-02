//! How large a game is drawn, as one choice in words: as it was made, as
//! large as the screen, or larger still for smoother edges.
//!
//! Every emulator has a setting of its own for it, in a unit of its own.
//! Each says which sizes it can draw and what it has now; what the choices
//! are called, which are left out and what is said of them is the same for
//! all.

use super::community::PackChange;
use serde::Serialize;

/// The screen Omoio is on, which is the one a game opens on, and the
/// graphics card's own memory.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub width: u32,
    pub height: u32,
    pub graphics_memory: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Picture {
    /// The setting further down that this is, by its key. `None` where it
    /// isn't one of the game's settings, and is set on its own.
    pub key: Option<String>,
    /// What that setting is worth while the game has none of its own.
    pub standard: String,
    /// What it is worth now. One of the choices' values, or something else
    /// the player set.
    pub now: String,
    /// How large that is.
    pub now_size: String,
    /// The game's own size first. That one alone where the screen and the
    /// card leave nothing larger, and then there is nothing to choose.
    pub choices: Vec<PictureChoice>,
    /// Where a community pack sets it and draws larger than the game's own
    /// size: the pack as it is now, and as it is at that size.
    #[serde(skip)]
    pub to_original: Option<(PackChange, PackChange)>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PictureChoice {
    /// original, fits or best.
    pub id: &'static str,
    pub value: String,
    /// "1280 x 720".
    pub size: String,
    pub hint: String,
    /// The emulator's own words for what is set.
    pub what: String,
}

/// Running a game at more frames a second than its own: with a community pack
/// on the Wii U, with codes and settings of Dolphin's on the Wii.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Smooth {
    /// What it runs at now, `None` at the game's own rate.
    pub now: Option<u32>,
    /// The game's own rate, where that is known for certain.
    pub own: Option<u32>,
    /// The rates to choose from above the game's own, lowest first.
    pub rates: Vec<u32>,
    /// The most the screen Omoio is on shows. `None` when Windows doesn't say.
    pub screen: Option<u32>,
    /// What in the game goes wrong with it: a pack's makers' own words about
    /// it, whole, or Omoio's where theirs are more than a row holds.
    pub about: String,
}

/// One size an emulator can draw at: the value it is set by, and the picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Size {
    pub value: String,
    pub width: u32,
    pub height: u32,
    /// The emulator's own words for it, "Resolution scale 200%".
    pub what: String,
}

impl Size {
    fn words(&self) -> String {
        format!("{} x {}", self.width, self.height)
    }
}

/// The three sizes for one game on one screen.
pub struct Sizes {
    pub original: Size,
    /// Whose size the original is: "as on the console".
    pub original_is: &'static str,
    pub fits: Size,
    pub best: Size,
    /// Whether the graphics card's memory keeps the last of them smaller than
    /// the screen alone would have it.
    pub held: bool,
}

impl Sizes {
    /// The choices, each size once: a card or a screen too small for a
    /// larger picture leaves out the choice that would change nothing. The
    /// original is always there.
    pub fn choices(self) -> Vec<PictureChoice> {
        let mut choices: Vec<(&'static str, Size, String)> = Vec::new();
        let hints = [
            format!("{}, {}. Lightest on the PC.", self.original.words(), self.original_is),
            format!("{}, sharp on this screen.", self.fits.words()),
            format!("{}, smoother edges and more work for the graphics card.", self.best.words()),
        ];
        let sizes = [("original", self.original), ("fits", self.fits), ("best", self.best)];
        for ((id, size), about) in sizes.into_iter().zip(hints) {
            if !choices.iter().any(|(_, had, _)| had.value == size.value) {
                choices.push((id, size, about));
            }
        }
        let last = choices.len() - 1;
        let held = |at: usize, size: &Size| {
            if self.held && at == last { format!(" Held at {} for this graphics card.", size.words()) } else { String::new() }
        };
        choices
            .into_iter()
            .enumerate()
            .map(|(at, (id, size, about))| PictureChoice {
                id,
                size: size.words(),
                hint: about + &held(at, &size),
                value: size.value,
                what: size.what,
            })
            .collect()
    }
}

/// The largest of an emulator's steps a card of this memory should draw.
/// The limits are Omoio's own judgement (backends/rpcs3/graphics.rs), the
/// same three for every emulator.
pub fn card_limit(graphics_memory: u64, steps: [u32; 4]) -> u32 {
    const GIB: u64 = 1 << 30;
    match graphics_memory {
        m if m < 3 * GIB => steps[0],
        m if m < 6 * GIB => steps[1],
        m if m < 10 * GIB => steps[2],
        _ => steps[3],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(value: u32) -> Size {
        Size { value: value.to_string(), width: value * 16, height: value * 9, what: format!("Lines {value}") }
    }

    fn ids(original: u32, fits: u32, best: u32) -> Vec<&'static str> {
        let sizes = Sizes {
            original: size(original),
            original_is: "as on the console",
            fits: size(fits),
            best: size(best),
            held: false,
        };
        sizes.choices().into_iter().map(|choice| choice.id).collect()
    }

    #[test]
    fn a_size_is_offered_once() {
        assert_eq!(ids(1, 2, 3), ["original", "fits", "best"]);
        assert_eq!(ids(1, 2, 2), ["original", "fits"]);
        assert_eq!(ids(1, 1, 2), ["original", "best"]);
        assert_eq!(ids(1, 1, 1), ["original"], "nothing to choose");
    }

    #[test]
    fn the_card_is_named_where_it_holds_the_picture_back() {
        let choices = Sizes {
            original: size(80),
            original_is: "as on the console",
            fits: size(120),
            best: size(120),
            held: true,
        }
        .choices();
        assert_eq!(choices[0].hint, "1280 x 720, as on the console. Lightest on the PC.");
        assert_eq!(choices[1].hint, "1920 x 1080, sharp on this screen. Held at 1920 x 1080 for this graphics card.");
    }

    #[test]
    fn the_cards_limits_are_by_its_memory() {
        let limit = |gib: u64| card_limit(gib << 30, [1, 2, 3, 4]);
        assert_eq!([2, 3, 5, 6, 9, 10, 24].map(limit), [1, 2, 2, 3, 3, 4, 4]);
    }
}
