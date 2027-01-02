//! A Wii U picture as the console's graphics chip keeps it in memory: where
//! each pixel or block lies, and the formats Trap Team's buttons are in. The
//! chip has 2 pipes and 4 banks and takes 256 bytes at a time, and only its
//! thin 1D and 2D tilings are here. Checked against Cemu's own calculation in
//! 180 sizes, 1 January 2027. Also the file our Cemu saves one in and the set
//! of pictures it takes. No I/O.

use crate::core::button_symbols::Colour;

/// 5 bits of red, 6 of green and 5 of blue, red lowest.
pub const RGB565: u32 = 0x08;
/// Blocks of 4 by 4 pixels in 8 bytes, without transparency.
pub const BC1: u32 = 0x31;
/// Blocks of 4 by 4 pixels in 16 bytes, with transparency.
pub const BC3: u32 = 0x33;

/// 1D tiling, which small pictures and the small levels of larger ones have.
const THIN_1D: u32 = 2;
/// 2D tiling.
const THIN_2D: u32 = 4;

/// The bytes of one pixel or block, and how many pixels its side is.
fn unit(format: u32) -> Option<(usize, usize)> {
    Some(match format {
        RGB565 => (2, 1),
        BC1 => (8, 4),
        BC3 => (16, 4),
        _ => return None,
    })
}

/// One size of a picture. The largest has the image to itself, and the
/// others lie one after another in the mips.
#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    /// In pixels.
    pub width: usize,
    pub height: usize,
    /// In pixels or blocks.
    pub across: usize,
    pub down: usize,
    tiling: u32,
    pitch: usize,
    at: usize,
    size: usize,
}

/// A picture as it lies in the game's memory.
#[derive(Debug, Clone, PartialEq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub format: u32,
    pub image: Vec<u8>,
    mips: Vec<u8>,
    swizzle: u32,
    unit: usize,
    pub levels: Vec<Level>,
}

/// The largest side and the most levels a picture on a Wii U has.
const LARGEST: u32 = 8192;
const MOST_LEVELS: u32 = 14;

fn levels(format: u32, width: u32, height: u32, count: u32, tiling: u32, swizzle: u32) -> Option<Vec<Level>> {
    let (bytes, side) = unit(format)?;
    let sizes = (1..=LARGEST).contains(&width) && (1..=LARGEST).contains(&height) && (1..=MOST_LEVELS).contains(&count);
    if !sizes || !matches!(tiling, THIN_1D | THIN_2D) {
        return None;
    }
    let (width, height) = (width as usize, height as usize);
    // How many units a row of tiles is a multiple of, 2D and 1D.
    let wide = (4 * (256 / bytes / 8)).max(32);
    let flat = (256 / bytes / 8).max(8);
    let mut out: Vec<Level> = Vec::new();
    let (mut end, mut now) = (0usize, tiling);
    for level in 0..count as usize {
        let (w, h) = ((width >> level).max(1), (height >> level).max(1));
        // The smaller levels are laid out as if their sides were powers of 2.
        let (pw, ph) = if level == 0 { (w, h) } else { (w.next_power_of_two(), h.next_power_of_two()) };
        let (pw, ph) = (pw.div_ceil(side), ph.div_ceil(side));
        if now == THIN_2D && level > 0 && (pw < wide || ph < 16) {
            now = THIN_1D;
        }
        let (pitch, rows, align) = match now {
            THIN_2D => (pw.next_multiple_of(wide), ph.next_multiple_of(16), (wide * 16 * bytes).max(2048)),
            _ => (pw.next_multiple_of(flat), ph.next_multiple_of(8), 256),
        };
        let size = pitch * rows * bytes;
        let mut at = 0;
        if level > 0 {
            at = end.next_multiple_of(align);
            end = at + size;
            // A 2D tiled picture keeps its swizzle in its address, and its 1D
            // tiled levels begin that much later for it.
            if now != tiling {
                at += swizzle as usize;
            }
        }
        out.push(Level { width: w, height: h, across: w.div_ceil(side), down: h.div_ceil(side), tiling: now, pitch, at, size });
    }
    Some(out)
}

/// Which bits of x and y a unit's place inside its 8 by 8 tile is made of,
/// lowest first. True is x.
fn tile_bits(bytes: usize) -> [(bool, u32); 6] {
    const X: bool = true;
    const Y: bool = false;
    match bytes {
        2 => [(X, 0), (X, 1), (X, 2), (Y, 0), (Y, 1), (Y, 2)],
        8 => [(X, 0), (Y, 0), (X, 1), (X, 2), (Y, 1), (Y, 2)],
        _ => [(Y, 0), (X, 0), (X, 1), (X, 2), (Y, 1), (Y, 2)],
    }
}

impl Level {
    /// Where the unit in column `x` and row `y` begins.
    fn offset(&self, bytes: usize, swizzle: u32, x: usize, y: usize) -> usize {
        let in_tile = tile_bits(bytes)
            .iter()
            .enumerate()
            .map(|(bit, &(of_x, which))| ((if of_x { x } else { y } >> which) & 1) << bit)
            .sum::<usize>()
            * bytes;
        if self.tiling == THIN_1D {
            return ((y >> 3) * (self.pitch >> 3) + (x >> 3)) * 64 * bytes + in_tile;
        }
        let swizzle = swizzle as usize;
        let pipe = (((y >> 3) ^ (x >> 3)) & 1) ^ ((swizzle >> 8) & 1);
        let bank = ((((y >> 5) ^ (x >> 3)) & 1) | ((((y >> 4) ^ (x >> 4)) & 1) << 1)) ^ ((swizzle >> 9) & 3);
        let in_bank = in_tile + (((x / 32 + self.pitch / 32 * (y / 16)) * 512 * bytes) >> 3);
        ((in_bank & !255) << 3) | (bank << 9) | (pipe << 8) | (in_bank & 255)
    }
}

impl Texture {
    /// `None` for a picture of a kind that isn't here, or whose bytes aren't
    /// as many as its size says.
    #[allow(clippy::too_many_arguments)]
    pub fn new(format: u32, width: u32, height: u32, count: u32, tiling: u32, swizzle: u32, image: Vec<u8>, mips: Vec<u8>) -> Option<Texture> {
        let (unit, _) = unit(format)?;
        let levels = levels(format, width, height, count, tiling, swizzle)?;
        let fits = levels[1..].iter().all(|level| level.at + level.size <= mips.len()) && image.len() == levels[0].size;
        fits.then_some(Texture { width, height, format, image, mips, swizzle, unit, levels })
    }

    /// From a file our Cemu saved: "OTEX", then as u32 the version, width,
    /// height, format, tiling, swizzle, number of levels, and the sizes of
    /// the image and the mips, which follow. All little-endian.
    pub fn read(file: &[u8]) -> Option<Texture> {
        const HEADER: usize = 40;
        let number = |at: usize| Some(u32::from_le_bytes(file.get(4 + at * 4..8 + at * 4)?.try_into().ok()?));
        if file.get(..4)? != b"OTEX" || number(0)? != 1 {
            return None;
        }
        let (image, mips) = (number(7)? as usize, number(8)? as usize);
        let end = HEADER.checked_add(image)?;
        if file.len() != end.checked_add(mips)? {
            return None;
        }
        Texture::new(number(3)?, number(1)?, number(2)?, number(6)?, number(4)?, number(5)?, file[HEADER..end].to_vec(), file[end..].to_vec())
    }

    /// A level's units row by row.
    pub fn rows(&self, level: usize) -> Vec<u8> {
        let of = &self.levels[level];
        let from = if level == 0 { &self.image[..] } else { &self.mips[of.at..][..of.size] };
        let mut out = Vec::with_capacity(of.across * of.down * self.unit);
        for y in 0..of.down {
            for x in 0..of.across {
                out.extend_from_slice(&from[of.offset(self.unit, self.swizzle, x, y)..][..self.unit]);
            }
        }
        out
    }

    /// Puts a level's units back where they lie. What lies between is left
    /// alone.
    pub fn set_rows(&mut self, level: usize, rows: &[u8]) {
        let of = &self.levels[level];
        let into = if level == 0 { &mut self.image[..] } else { &mut self.mips[of.at..][..of.size] };
        for (at, unit) in rows.chunks_exact(self.unit).enumerate().take(of.across * of.down) {
            let offset = of.offset(self.unit, self.swizzle, at % of.across, at / of.across);
            into[offset..][..self.unit].copy_from_slice(unit);
        }
    }
}

/// A picture's fingerprint, as our Cemu makes it of the image in the game's
/// memory (`ButtonIconSet::Hash`).
pub fn fingerprint(image: &[u8]) -> u64 {
    const PRIME: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut hash = (image.len() as u64).wrapping_mul(PRIME);
    let (words, rest) = image.as_chunks::<8>();
    for word in words {
        hash = (hash ^ u64::from_le_bytes(*word)).rotate_left(29).wrapping_mul(PRIME);
    }
    for byte in rest {
        hash = (hash ^ u64::from(*byte)).rotate_left(29).wrapping_mul(PRIME);
    }
    hash ^ (hash >> 32)
}

/// The set of pictures our Cemu shows in place of the game's own, each with
/// the fingerprint of the one it takes the place of (`ButtonIconSet`, its
/// "OICN" version 1).
pub fn set(pictures: &[(u64, Texture)]) -> Vec<u8> {
    let mut out = b"OICN".to_vec();
    let number = |value: u32, out: &mut Vec<u8>| out.extend_from_slice(&value.to_le_bytes());
    number(1, &mut out);
    number(pictures.len() as u32, &mut out);
    // No models.
    number(0, &mut out);
    for (own, new) in pictures {
        for value in [new.width, new.height, new.format, new.image.len() as u32, new.mips.len() as u32] {
            number(value, &mut out);
        }
        out.extend_from_slice(&own.to_le_bytes());
        out.extend_from_slice(&new.image);
        out.extend_from_slice(&new.mips);
    }
    out
}

pub fn to_565([r, g, b]: Colour) -> [u8; 2] {
    (u16::from(r >> 3) | (u16::from(g >> 2) << 5) | (u16::from(b >> 3) << 11)).to_le_bytes()
}

/// A block's colours have red highest, unlike a 5_6_5 picture's.
fn block_colour([r, g, b]: Colour) -> u16 {
    (u16::from(r >> 3) << 11) | (u16::from(g >> 2) << 5) | u16::from(b >> 3)
}

fn from_block_colour(colour: u16) -> [u32; 3] {
    let colour = u32::from(colour);
    [(colour >> 11) * 255 / 31, ((colour >> 5) & 63) * 255 / 63, (colour & 31) * 255 / 31]
}

/// The four colours a BC1 block picks from. The fourth is black, and
/// transparent, when the two it gives aren't in order.
fn palette(block: [u8; 8]) -> ([Colour; 4], u32) {
    let [a, b] = [u16::from_le_bytes([block[0], block[1]]), u16::from_le_bytes([block[2], block[3]])];
    let (x, y) = (from_block_colour(a), from_block_colour(b));
    let mix = |p: u32, q: u32| std::array::from_fn(|at| ((p * x[at] + q * y[at]) / (p + q)) as u8);
    let colours = match a > b {
        true => [mix(1, 0), mix(0, 1), mix(2, 1), mix(1, 2)],
        false => [mix(1, 0), mix(0, 1), mix(1, 1), [0; 3]],
    };
    (colours, u32::from_le_bytes([block[4], block[5], block[6], block[7]]))
}

pub fn from_bc1(block: [u8; 8]) -> [Colour; 16] {
    let (colours, picks) = palette(block);
    std::array::from_fn(|at| colours[((picks >> (at * 2)) & 3) as usize])
}

/// The lightest and the darkest of the pixels `counts` says matter are the
/// two colours of the block, which is exact for a sign of two.
pub fn to_bc1(pixels: &[Colour; 16], counts: impl Fn(usize) -> bool) -> [u8; 8] {
    let light = |pixel: &Colour| pixel.iter().map(|value| u32::from(*value)).sum::<u32>();
    let mattering = || pixels.iter().enumerate().filter(|(at, _)| counts(*at)).map(|(_, pixel)| pixel);
    let (Some(high), Some(low)) = (mattering().max_by_key(|p| light(p)), mattering().min_by_key(|p| light(p))) else {
        return [0; 8];
    };
    let (a, b) = (block_colour(*high), block_colour(*low));
    let (a, b) = (a.max(b), a.min(b));
    let mut block = [0u8; 8];
    block[..2].copy_from_slice(&a.to_le_bytes());
    block[2..4].copy_from_slice(&b.to_le_bytes());
    if a != b {
        let (colours, _) = palette(block);
        let far = |from: &Colour, to: &Colour| (0..3).map(|at| (i32::from(from[at]) - i32::from(to[at])).pow(2)).sum::<i32>();
        let picks = pixels.iter().enumerate().fold(0u32, |picks, (at, pixel)| {
            let nearest = (0..4).min_by_key(|pick| far(&colours[*pick], pixel)).unwrap_or(0);
            picks | ((nearest as u32) << (at * 2))
        });
        block[4..].copy_from_slice(&picks.to_le_bytes());
    }
    block
}

/// Colours and how solid each pixel is.
pub fn to_bc3(pixels: &[Colour; 16], solid: &[u8; 16]) -> [u8; 16] {
    let (high, low) = (solid.iter().copied().fold(0, u8::max), solid.iter().copied().fold(255, u8::min));
    let mut block = [0u8; 16];
    block[..2].copy_from_slice(&[high, low]);
    if high > low {
        let (h, l) = (u32::from(high), u32::from(low));
        let steps: [u32; 8] = std::array::from_fn(|at| match at as u32 {
            0 => h,
            1 => l,
            at => ((8 - at) * h + (at - 1) * l) / 7,
        });
        let picks = solid.iter().enumerate().fold(0u64, |picks, (at, solid)| {
            let nearest = (0..8).min_by_key(|pick| steps[*pick].abs_diff(u32::from(*solid))).unwrap_or(0);
            picks | ((nearest as u64) << (at * 3))
        });
        block[2..8].copy_from_slice(&picks.to_le_bytes()[..6]);
    }
    block[8..].copy_from_slice(&to_bc1(pixels, |at| solid[at] > 8));
    block
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture whose every byte says where it is.
    fn made_up(format: u32, width: u32, height: u32, count: u32, tiling: u32, swizzle: u32) -> Texture {
        let levels = levels(format, width, height, count, tiling, swizzle).unwrap();
        let bytes = |many: usize| (0..many).map(|at| (at * 31 + at / 256) as u8).collect::<Vec<u8>>();
        let mips = levels[1..].iter().map(|level| level.at + level.size).max().unwrap_or(0);
        Texture::new(format, width, height, count, tiling, swizzle, bytes(levels[0].size), bytes(mips)).unwrap()
    }

    #[test]
    fn a_picture_comes_back_as_it_lay() {
        for (format, width, height, count) in
            [(RGB565, 1024, 862, 1), (RGB565, 1024, 252, 1), (BC1, 128, 128, 3), (BC3, 43, 43, 1), (RGB565, 512, 256, 5), (BC3, 1024, 1024, 11), (BC1, 300, 200, 4)]
        {
            for (tiling, swizzle) in [(THIN_2D, 0), (THIN_2D, 0x500), (THIN_1D, 0)] {
                let own = made_up(format, width, height, count, tiling, swizzle);
                let mut again = own.clone();
                for level in 0..own.levels.len() {
                    let of = &own.levels[level];
                    // No two units lie in the same place.
                    let mut places: Vec<usize> = (0..of.across * of.down)
                        .map(|at| of.offset(own.unit, swizzle, at % of.across, at / of.across))
                        .collect();
                    places.sort_unstable();
                    places.dedup();
                    assert_eq!(places.len(), of.across * of.down, "{format:#x} {width}x{height} level {level}");
                    let rows = own.rows(level);
                    again.set_rows(level, &vec![0; rows.len()]);
                    assert_ne!(again.rows(level), rows);
                    again.set_rows(level, &rows);
                }
                assert_eq!(again, own, "{format:#x} {width}x{height} tiling {tiling}");
            }
        }
    }

    #[test]
    fn the_sizes_are_the_ones_seen_in_the_game() {
        let sizes = |format, width, height, count, tiling| -> Vec<usize> {
            levels(format, width, height, count, tiling, 0).unwrap().iter().map(|level| level.size).collect()
        };
        assert_eq!(sizes(RGB565, 1024, 862, 1, THIN_2D), [1_769_472]);
        assert_eq!(sizes(RGB565, 1024, 252, 1, THIN_2D), [524_288]);
        assert_eq!(sizes(BC3, 43, 43, 1, THIN_1D), [4096]);
        assert_eq!(sizes(BC1, 128, 128, 3, THIN_2D), [8192, 2048, 512]);
    }

    #[test]
    fn a_saved_picture_is_read_whole_or_not_at_all() {
        let own = made_up(BC1, 128, 128, 3, THIN_2D, 0);
        let mut file = b"OTEX".to_vec();
        for value in [1, 128, 128, BC1, THIN_2D, 0, 3, own.image.len() as u32, own.mips.len() as u32] {
            file.extend_from_slice(&value.to_le_bytes());
        }
        file.extend_from_slice(&own.image);
        file.extend_from_slice(&own.mips);
        assert_eq!(Texture::read(&file), Some(own));
        for cut in [0, 3, 20, 40, file.len() - 1] {
            assert_eq!(Texture::read(&file[..cut]), None, "{cut}");
        }
        let mut odd = file.clone();
        odd[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(Texture::read(&odd), None, "a size no picture has");
        odd = file;
        odd[32..36].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(Texture::read(&odd), None, "more bytes than there are");
    }

    #[test]
    fn two_colours_survive_a_block() {
        let (dark, white) = ([0, 0, 0], [255, 255, 255]);
        let pixels: [Colour; 16] = std::array::from_fn(|at| if at % 3 == 0 { dark } else { white });
        assert_eq!(from_bc1(to_bc1(&pixels, |_| true)), pixels);
        assert_eq!(from_bc1(to_bc1(&[white; 16], |_| true)), [white; 16]);
        let solid = std::array::from_fn(|at| if at < 8 { 255 } else { 0 });
        let block = to_bc3(&pixels, &solid);
        assert_eq!(block[..2], [255, 0]);
        assert_eq!(block[2..8], [0, 0, 0, 0b0100_1001, 0b1001_0010, 0b0010_0100]);
    }

    /// Worked out with the prototype, which Cemu agreed with.
    #[test]
    fn a_fingerprint_is_cemus() {
        assert_eq!(fingerprint(b""), 0);
        assert_eq!(fingerprint(b"Omoio's own buttons"), FINGERPRINT_OF_WORDS);
    }

    const FINGERPRINT_OF_WORDS: u64 = 0x045f_b645_2b07_4052;
}
